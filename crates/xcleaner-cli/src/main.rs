use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use std::process::Command;
use xcleaner_core::cleaner::audit_log::total_lifetime_recovered_bytes;
use xcleaner_core::cleaner::execute_cleanup;
use xcleaner_core::config::load_config;
use xcleaner_core::disk::{format_bytes, get_disk_status};
use xcleaner_core::models::{
    CandidateItem, CleanAction, RiskTier, ScanOptions, ScheduleConfig, ScheduleFrequency,
};
use xcleaner_core::safety::open_files::snapshot_running_processes;
use xcleaner_core::scanners::herd_services::check_services_health;
use xcleaner_core::scanners::laravel::scan_laravel;
use xcleaner_core::scanners::run_full_scan;
use xcleaner_core::scanners::space_lens::scan_space_lens;
use xcleaner_core::scheduler::launchd::{apply_schedule, get_schedule_status};

#[derive(Parser)]
#[command(
    name = "xcleaner",
    version,
    about = "xCleaner — macOS & Laravel Herd Storage Optimizer (Rust)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum TierFilter {
    Safe,
    Caution,
    All,
}

#[derive(Clone, Copy, ValueEnum)]
enum FreqArg {
    Daily,
    Weekly,
}

#[derive(Subcommand)]
enum Commands {
    /// Show APFS disk status, snapshots, and Herd/DB service health
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Audit all logs, safe caches, and dev artifacts without modifying disk
    Scan {
        #[arg(long, value_enum, default_value_t = TierFilter::All)]
        tier: TierFilter,
        #[arg(long)]
        json: bool,
    },
    /// Clean verified safe logs & caches (supports --dry-run and --auto for launchd)
    Clean {
        /// Restrict cleanup strictly to Tier 1 Safe items (default behavior)
        #[arg(long, default_value_t = true)]
        safe: bool,
        /// Preview what would be cleaned without mutating the filesystem
        #[arg(long)]
        dry_run: bool,
        /// Headless scheduled mode (strictly Tier 1 Safe, never prompts for Admin)
        #[arg(long)]
        auto: bool,
        /// Send native macOS notification on completion or low disk
        #[arg(long)]
        notify: bool,
        /// Allow opt-in macOS Admin prompt for root-owned logs (ignored under --auto)
        #[arg(long)]
        allow_privileged: bool,
        #[arg(long)]
        json: bool,
    },
    /// Detailed audit of all discovered Laravel projects & storage/logs
    Laravel {
        #[arg(long)]
        json: bool,
    },
    /// Parallel APFS Space Lens — find largest directories & files
    Space {
        /// Root path to analyze (defaults to $HOME)
        path: Option<PathBuf>,
        #[arg(long, default_value_t = 2)]
        depth: usize,
        #[arg(long)]
        json: bool,
    },
    /// Manage launchd Safe Auto-Clean schedule
    Schedule {
        #[command(subcommand)]
        action: ScheduleCmd,
    },
    /// Verify Herd, databases, Laravel log permissions, and schedule health
    Doctor,
}

#[derive(Subcommand)]
enum ScheduleCmd {
    Status,
    Enable {
        #[arg(long, value_enum, default_value_t = FreqArg::Daily)]
        frequency: FreqArg,
        #[arg(long, default_value_t = 3)]
        hour: u8,
        #[arg(long, default_value_t = 0)]
        minute: u8,
        #[arg(long, default_value_t = 0)]
        weekday: u8,
    },
    Disable,
}

fn main() {
    let cli = Cli::parse();
    let cfg = load_config();

    match cli.command {
        Commands::Status { json } => {
            let disk = get_disk_status();
            let procs = snapshot_running_processes();
            let services = check_services_health(&procs);
            let lifetime = total_lifetime_recovered_bytes();

            if json {
                let payload = serde_json::json!({
                    "disk": disk,
                    "services": services,
                    "lifetime_recovered_bytes": lifetime,
                });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
                return;
            }

            println!("=== xCleaner System Status ===");
            println!(
                "Disk ({}): {} used / {} total | {} available ({:.1}% full)",
                disk.mount_point,
                format_bytes(disk.used_bytes),
                format_bytes(disk.total_bytes),
                format_bytes(disk.available_bytes),
                disk.capacity_percent
            );
            println!("Local APFS Snapshots: {}", disk.local_snapshots.len());
            println!("Lifetime Space Recovered: {}", format_bytes(lifetime));
            println!("\nServices:");
            for s in services {
                let badge = if s.running { "ACTIVE " } else { "STOPPED" };
                println!("  [{badge}] {:24} — {}", s.name, s.details);
            }
        }

        Commands::Scan { tier, json } => {
            let opts = ScanOptions {
                include_caution: !matches!(tier, TierFilter::Safe),
                include_privileged: matches!(tier, TierFilter::All),
                include_heavy_dev: !matches!(tier, TierFilter::Safe),
                dormant_days: cfg.dormant_project_days,
            };
            let report = run_full_scan(&cfg, &opts, |_| {});

            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
                return;
            }

            println!(
                "=== xCleaner Scan Report ({:.2}s) ===",
                report.duration_ms as f64 / 1000.0
            );
            println!(
                "APFS Available: {} ({:.1}% used) | Laravel Projects: {}",
                format_bytes(report.disk.available_bytes),
                report.disk.capacity_percent,
                report.laravel_projects.len()
            );
            println!(
                "  Tier 1 Safe       : {:>10} ({} items)",
                format_bytes(report.totals.safe_logical_bytes),
                report.totals.safe_count
            );
            println!(
                "  Tier 2 Caution    : {:>10} ({} items)",
                format_bytes(report.totals.caution_logical_bytes),
                report.totals.caution_count
            );
            println!(
                "  Tier 3 Privileged : {:>10} ({} items)",
                format_bytes(report.totals.privileged_logical_bytes),
                report.totals.privileged_count
            );

            println!("\nTop Candidates:");
            for item in report.candidates.iter().take(25) {
                let tier_tag = match item.risk {
                    RiskTier::Safe => "SAFE ",
                    RiskTier::Caution => "CAUT ",
                    RiskTier::Privileged => "ADMIN",
                };
                println!(
                    "  [{tier_tag}] {:>10}  {:18}  {} ({})",
                    format_bytes(item.logical_bytes),
                    format!("{:?}", item.action),
                    item.display_name,
                    item.group_label
                );
            }
        }

        Commands::Clean {
            safe: _,
            dry_run,
            auto,
            notify,
            allow_privileged,
            json,
        } => {
            let effective_privileged = allow_privileged && !auto;
            let opts = ScanOptions {
                include_caution: false,
                include_privileged: effective_privileged,
                include_heavy_dev: false,
                dormant_days: cfg.dormant_project_days,
            };
            let report = run_full_scan(&cfg, &opts, |_| {});
            let selected: Vec<CandidateItem> = report
                .candidates
                .into_iter()
                .filter(|c| {
                    c.risk == RiskTier::Safe
                        || (effective_privileged
                            && c.risk == RiskTier::Privileged
                            && c.action == CleanAction::PrivilegedTruncate)
                })
                .collect();

            let source = if auto { "launchd-auto" } else { "cli" };
            let summary = execute_cleanup(
                &selected,
                &cfg,
                dry_run,
                effective_privileged,
                source,
                |_| {},
            );

            if notify && !dry_run {
                let avail_gb = summary.disk_after.available_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                if summary.total_freed_logical_bytes > 0 {
                    send_macos_notification(
                        "xCleaner Auto-Clean Selesai",
                        &format!(
                            "Membebaskan {} ({} item). Ruang tersedia sekarang: {:.1} GB.",
                            format_bytes(summary.total_freed_logical_bytes),
                            summary.cleaned_count,
                            avail_gb
                        ),
                    );
                } else if avail_gb < cfg.low_disk_alert_gb {
                    send_macos_notification(
                        "xCleaner: Storage MacBook Menipis",
                        &format!(
                            "Ruang tersedia tinggal {:.1} GB (di bawah batas {:.0} GB). Buka xCleaner Space Lens untuk audit folder besar.",
                            avail_gb, cfg.low_disk_alert_gb
                        ),
                    );
                }
            }

            if json {
                println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_default());
                return;
            }

            let mode = if dry_run { "DRY RUN" } else { "EXECUTED" };
            println!("=== xCleaner Clean [{mode}] ===");
            println!(
                "Items cleaned: {} | Skipped: {} | Failed: {}",
                summary.cleaned_count, summary.skipped_count, summary.failed_count
            );
            println!(
                "Logical freed: {} | Physical freed: {}",
                format_bytes(summary.total_freed_logical_bytes),
                format_bytes(summary.total_freed_physical_bytes)
            );
            println!(
                "APFS Available: {} -> {} (delta: {:+} bytes)",
                format_bytes(summary.disk_before.available_bytes),
                format_bytes(summary.disk_after.available_bytes),
                summary.apfs_available_delta_bytes
            );
        }

        Commands::Laravel { json } => {
            let (_, projects) = scan_laravel(&cfg, true);
            if json {
                println!("{}", serde_json::to_string_pretty(&projects).unwrap_or_default());
                return;
            }
            println!("=== Laravel Projects ({}) ===", projects.len());
            println!(
                "{:<22} {:>10} {:>10} {:>10} {:>6}  Path",
                "Project", "Logs", "Debugbar", "AppData", "Files"
            );
            for p in projects {
                println!(
                    "{:<22} {:>10} {:>10} {:>10} {:>6}  {}",
                    p.name,
                    format_bytes(p.logs_bytes),
                    format_bytes(p.debugbar_bytes + p.inertia_devtools_bytes),
                    format_bytes(p.storage_app_bytes),
                    p.logs_file_count,
                    p.path.display()
                );
            }
        }

        Commands::Space { path, depth, json } => {
            let root = path.unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("/"))
            });
            let report = scan_space_lens(&root, depth.clamp(1, 4));
            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
                return;
            }
            println!(
                "=== xCleaner Space Lens: {} ({:.2}s) ===",
                report.root_path.display(),
                report.duration_ms as f64 / 1000.0
            );
            println!(
                "Total APFS Physical: {} (Logical: {})",
                format_bytes(report.total_physical_bytes),
                format_bytes(report.total_logical_bytes)
            );
            println!("\nLargest Subdirectories / Entries:");
            for c in report.tree.children.iter().take(15) {
                println!(
                    "  {:>10}  ({:>7} files)  {}",
                    format_bytes(c.physical_bytes),
                    c.file_count,
                    c.path.display()
                );
            }
            if !report.large_files.is_empty() {
                println!("\nTop Large Files (>= 50 MB):");
                for f in report.large_files.iter().take(10) {
                    println!("  {:>10}  {}", format_bytes(f.physical_bytes), f.path.display());
                }
            }
        }

        Commands::Schedule { action } => match action {
            ScheduleCmd::Status => {
                let st = get_schedule_status();
                println!("=== xCleaner launchd Schedule ===");
                println!("Enabled      : {}", st.config.enabled);
                println!("Frequency    : {:?}", st.config.frequency);
                println!("Time         : {:02}:{:02}", st.config.hour, st.config.minute);
                println!("Plist exists : {} ({})", st.plist_exists, st.plist_path.display());
                println!("Loaded       : {}", st.loaded_in_launchd);
                println!("CLI path     : {} (installed: {})", st.cli_path.display(), st.cli_installed);
            }
            ScheduleCmd::Enable {
                frequency,
                hour,
                minute,
                weekday,
            } => {
                let sched = ScheduleConfig {
                    enabled: true,
                    frequency: match frequency {
                        FreqArg::Daily => ScheduleFrequency::Daily,
                        FreqArg::Weekly => ScheduleFrequency::Weekly,
                    },
                    hour: hour.min(23),
                    minute: minute.min(59),
                    weekday: weekday.min(6),
                };
                match apply_schedule(sched) {
                    Ok(st) => println!(
                        "Schedule enabled and loaded ({:?} at {:02}:{:02}): {}",
                        st.config.frequency,
                        st.config.hour,
                        st.config.minute,
                        st.plist_path.display()
                    ),
                    Err(e) => {
                        eprintln!("Failed to enable schedule: {e}");
                        std::process::exit(1);
                    }
                }
            }
            ScheduleCmd::Disable => match apply_schedule(ScheduleConfig {
                enabled: false,
                ..cfg.schedule
            }) {
                Ok(_) => println!("Schedule disabled and unloaded from launchd."),
                Err(e) => {
                    eprintln!("Failed to disable schedule: {e}");
                    std::process::exit(1);
                }
            },
        },

        Commands::Doctor => {
            println!("=== xCleaner Doctor ===");
            let disk = get_disk_status();
            let procs = snapshot_running_processes();
            let services = check_services_health(&procs);
            let (_, projects) = scan_laravel(&cfg, false);
            let sched = get_schedule_status();

            println!(
                "[OK] APFS Volume {}: {} free ({:.1}% used)",
                disk.mount_point,
                format_bytes(disk.available_bytes),
                disk.capacity_percent
            );
            for s in services {
                let icon = if s.running { "OK  " } else { "WARN" };
                println!("[{icon}] Service {}: {}", s.name, if s.running { "running" } else { "not running" });
            }
            println!("[OK] Laravel projects discovered: {}", projects.len());
            let mut missing_gitignore = 0usize;
            for p in &projects {
                let logs = p.path.join("storage/logs");
                if logs.is_dir() && !logs.join(".gitignore").exists() {
                    missing_gitignore += 1;
                }
            }
            if missing_gitignore == 0 {
                println!("[OK] All Laravel storage/logs directories have .gitignore intact");
            } else {
                println!("[WARN] {missing_gitignore} project(s) missing storage/logs/.gitignore");
            }
            println!(
                "[{}] launchd auto-clean agent: enabled={}, loaded={}, cli_installed={}",
                if sched.cli_installed { "OK" } else { "INFO" },
                sched.config.enabled,
                sched.loaded_in_launchd,
                sched.cli_installed
            );
        }
    }
}

fn send_macos_notification(title: &str, body: &str) {
    let t = title.replace('\\', "\\\\").replace('"', "\\\"");
    let b = body.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("display notification \"{b}\" with title \"{t}\"");
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output();
}
