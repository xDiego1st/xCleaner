pub mod app_updaters;
pub mod dev_tools;
pub mod heavy_dev;
pub mod herd_services;
pub mod laravel;
pub mod macos_system;
pub mod space_lens;

use crate::disk::get_disk_status;
use crate::models::{
    AppConfig, CandidateItem, RiskTier, ScanOptions, ScanProgressEvent, ScanReport, TierTotals,
};
use crate::safety::open_files::snapshot_running_processes;
use chrono::Utc;
use std::time::Instant;

pub fn run_full_scan<F>(
    config: &AppConfig,
    options: &ScanOptions,
    mut on_progress: F,
) -> ScanReport
where
    F: FnMut(ScanProgressEvent),
{
    let started = Instant::now();
    let total_stages = if options.include_heavy_dev { 6 } else { 5 };
    let mut completed = 0usize;

    let mut report_stage = |stage: &str, done: usize| {
        on_progress(ScanProgressEvent {
            stage: stage.to_string(),
            completed_stages: done,
            total_stages,
        });
    };

    report_stage("Memeriksa status disk APFS & proses layanan...", completed);
    let disk = get_disk_status();
    let processes = snapshot_running_processes();
    let services = herd_services::check_services_health(&processes);

    // Stage 1: Laravel projects
    report_stage("Memindai seluruh project Laravel & storage/logs...", completed);
    let (mut candidates, laravel_projects) = laravel::scan_laravel(config, options.include_caution);
    completed += 1;

    // Stage 2: Herd & DB services
    report_stage("Memindai log Laravel Herd, PostgreSQL, MySQL, Redis, & PM2...", completed);
    candidates.extend(herd_services::scan_herd_and_services(
        config,
        options.include_privileged,
    ));
    completed += 1;

    // Stage 3: Orphaned app updaters
    report_stage("Memindai sisa installer updater (Sparkle, ShipIt, Mozilla)...", completed);
    candidates.extend(app_updaters::scan_app_updaters(config, &processes));
    completed += 1;

    // Stage 4: Dev tools & headless browser caches
    report_stage("Memindai log IDE, CachedData usang, npm, & browser headless...", completed);
    candidates.extend(dev_tools::scan_dev_tools(config, &processes));
    completed += 1;

    // Stage 5: macOS system logs & Homebrew
    report_stage("Memindai ~/Library/Logs & estimasi Homebrew cleanup...", completed);
    candidates.extend(macos_system::scan_macos_system(
        config,
        &processes,
        &disk,
        options.include_caution,
        options.include_privileged,
    ));
    completed += 1;

    // Stage 6: Opt-in heavy dev artifacts
    if options.include_heavy_dev && options.include_caution {
        report_stage("Memindai artefak build project dormant & cache paket...", completed);
        candidates.extend(heavy_dev::scan_heavy_dev(config, options.dormant_days));
        completed += 1;
    }

    report_stage("Menyusun hasil audit...", completed);

    // Sort candidates: Safe first, then Caution, then Privileged; within tier by physical bytes desc.
    candidates.sort_by(|a, b| {
        tier_rank(a.risk)
            .cmp(&tier_rank(b.risk))
            .then_with(|| b.physical_bytes.cmp(&a.physical_bytes))
            .then_with(|| b.logical_bytes.cmp(&a.logical_bytes))
    });

    let totals = compute_totals(&candidates);

    ScanReport {
        scanned_at: Utc::now().timestamp(),
        duration_ms: started.elapsed().as_millis() as u64,
        disk,
        candidates,
        laravel_projects,
        services,
        totals,
    }
}

fn tier_rank(risk: RiskTier) -> u8 {
    match risk {
        RiskTier::Safe => 0,
        RiskTier::Caution => 1,
        RiskTier::Privileged => 2,
    }
}

pub fn compute_totals(candidates: &[CandidateItem]) -> TierTotals {
    let mut t = TierTotals {
        safe_logical_bytes: 0,
        safe_physical_bytes: 0,
        safe_count: 0,
        caution_logical_bytes: 0,
        caution_physical_bytes: 0,
        caution_count: 0,
        privileged_logical_bytes: 0,
        privileged_physical_bytes: 0,
        privileged_count: 0,
    };
    for c in candidates {
        match c.risk {
            RiskTier::Safe => {
                t.safe_logical_bytes = t.safe_logical_bytes.saturating_add(c.logical_bytes);
                t.safe_physical_bytes = t.safe_physical_bytes.saturating_add(c.physical_bytes);
                t.safe_count += 1;
            }
            RiskTier::Caution => {
                t.caution_logical_bytes = t.caution_logical_bytes.saturating_add(c.logical_bytes);
                t.caution_physical_bytes = t.caution_physical_bytes.saturating_add(c.physical_bytes);
                t.caution_count += 1;
            }
            RiskTier::Privileged => {
                t.privileged_logical_bytes =
                    t.privileged_logical_bytes.saturating_add(c.logical_bytes);
                t.privileged_physical_bytes =
                    t.privileged_physical_bytes.saturating_add(c.physical_bytes);
                t.privileged_count += 1;
            }
        }
    }
    t
}
