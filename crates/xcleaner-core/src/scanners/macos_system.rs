use crate::disk::{path_usage, physical_size};
use crate::models::{AppConfig, CandidateItem, CleanAction, CleanerCategory, DiskStatus, RiskTier};
use crate::safety::is_whitelisted;
use crate::safety::open_files::{any_process_matches, check_open_file_status, OpenFileStatus};
use crate::safety::privilege::is_owned_by_current_user;
use regex::Regex;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use uuid::Uuid;
use walkdir::WalkDir;

const SAFE_LOG_EXTS: &[&str] = &["log", "zenc", "ips", "diag", "crash"];

pub fn find_brew_binary() -> Option<PathBuf> {
    for candidate in ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn scan_macos_system(
    config: &AppConfig,
    processes: &[String],
    disk: &DiskStatus,
    include_caution: bool,
    include_privileged: bool,
) -> Vec<CandidateItem> {
    let mut items = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return items;
    };

    // 1. User ~/Library/Logs safe app logs (excluding running daemons like Cloudflare WARP & non-log .db/.json)
    let lib_logs = home.join("Library/Logs");
    if lib_logs.is_dir() {
        let managed_subdirs: &[(&str, &[&str])] = &[
            ("CreativeCloud", &["Creative Cloud", "Adobe Desktop Service"]),
            ("Adobe", &["Adobe"]),
            ("zoom.us", &["zoom.us"]),
            ("OneDrive", &["OneDrive"]),
            ("DiagnosticReports", &[]),
        ];

        for (sub, proc_needles) in managed_subdirs {
            let dir = lib_logs.join(sub);
            if !dir.is_dir() || is_whitelisted(&dir, &config.whitelist_paths) {
                continue;
            }
            let app_running = !proc_needles.is_empty() && any_process_matches(processes, proc_needles);

            for entry in WalkDir::new(&dir)
                .max_depth(5)
                .follow_links(false)
                .into_iter()
                .flatten()
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let fp = entry.path();
                if is_whitelisted(fp, &config.whitelist_paths) {
                    continue;
                }
                let ext_ok = fp
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| SAFE_LOG_EXTS.contains(&e.to_ascii_lowercase().as_str()));
                if !ext_ok {
                    continue;
                }
                let Ok(meta) = fs::symlink_metadata(fp) else {
                    continue;
                };
                if meta.file_type().is_symlink() || meta.len() == 0 {
                    continue;
                }

                let rel = fp
                    .strip_prefix(&lib_logs)
                    .map(|r| r.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| fp.to_string_lossy().into_owned());

                if !is_owned_by_current_user(fp) {
                    if include_privileged && fp.extension().and_then(|e| e.to_str()) == Some("log") {
                        items.push(CandidateItem {
                            id: Uuid::new_v4().to_string(),
                            category: CleanerCategory::MacosSystem,
                            group_label: format!("macOS Logs: {sub}"),
                            display_name: rel,
                            path: fp.to_path_buf(),
                            logical_bytes: meta.len(),
                            physical_bytes: physical_size(&meta),
                            file_count: 1,
                            modified_at: Some(meta.mtime()),
                            risk: RiskTier::Privileged,
                            action: CleanAction::PrivilegedTruncate,
                            reason: "Log aplikasi milik root di ~/Library/Logs".into(),
                            selected_by_default: false,
                            safety_notes: vec!["Admin Required (truncate -s 0)".into()],
                            target_extensions: None,
                        });
                    }
                    continue;
                }

                if app_running && check_open_file_status(fp) != OpenFileStatus::NotOpen {
                    continue;
                }

                items.push(CandidateItem {
                    id: Uuid::new_v4().to_string(),
                    category: CleanerCategory::MacosSystem,
                    group_label: format!("macOS Logs: {sub}"),
                    display_name: rel,
                    path: fp.to_path_buf(),
                    logical_bytes: meta.len(),
                    physical_bytes: physical_size(&meta),
                    file_count: 1,
                    modified_at: Some(meta.mtime()),
                    risk: RiskTier::Safe,
                    action: CleanAction::DeleteFile,
                    reason: "File log lama aplikasi di ~/Library/Logs (file .db/.json tidak disentuh)".into(),
                    selected_by_default: true,
                    safety_notes: vec!["Milik user & tidak sedang dikunci".into()],
                    target_extensions: None,
                });
            }
        }

        // CoreSimulator.log & n8n logs -> truncate in-place
        for single in [
            lib_logs.join("CoreSimulator/CoreSimulator.log"),
            lib_logs.join("n8n.out.log"),
            lib_logs.join("n8n.err.log"),
        ] {
            if single.is_file()
                && is_owned_by_current_user(&single)
                && !is_whitelisted(&single, &config.whitelist_paths)
            {
                if let Ok(meta) = fs::symlink_metadata(&single) {
                    if !meta.file_type().is_symlink() && meta.len() > 0 {
                        let name = single
                            .strip_prefix(&lib_logs)
                            .map(|r| r.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        items.push(CandidateItem {
                            id: Uuid::new_v4().to_string(),
                            category: CleanerCategory::MacosSystem,
                            group_label: "macOS Service Logs".into(),
                            display_name: name,
                            path: single,
                            logical_bytes: meta.len(),
                            physical_bytes: physical_size(&meta),
                            file_count: 1,
                            modified_at: Some(meta.mtime()),
                            risk: RiskTier::Safe,
                            action: CleanAction::TruncateInPlace,
                            reason: "Log layanan lokal di ~/Library/Logs (truncate in-place)".into(),
                            selected_by_default: true,
                            safety_notes: vec!["Truncate in-place".into()],
                            target_extensions: None,
                        });
                    }
                }
            }
        }
    }

    // 2. Homebrew safe cleanup (`brew cleanup --prune=all -n`)
    if let Some(brew_bin) = find_brew_binary() {
        let brew_cache = home.join("Library/Caches/Homebrew");
        if !is_whitelisted(&brew_cache, &config.whitelist_paths) {
            if let Some(est_bytes) = estimate_brew_cleanup(&brew_bin) {
                if est_bytes >= 1024 * 1024 {
                    items.push(CandidateItem {
                        id: Uuid::new_v4().to_string(),
                        category: CleanerCategory::MacosSystem,
                        group_label: "Homebrew Cleanup".into(),
                        display_name: "brew cleanup --prune=all".into(),
                        path: brew_cache,
                        logical_bytes: est_bytes,
                        physical_bytes: est_bytes,
                        file_count: 1,
                        modified_at: None,
                        risk: RiskTier::Safe,
                        action: CleanAction::BrewCleanup,
                        reason: "Membersihkan arsip download formula/cask lama & portable-ruby usang via perintah resmi Homebrew".into(),
                        selected_by_default: true,
                        safety_notes: vec!["Perintah resmi Homebrew; tidak menghapus paket terpasang".into()],
                        target_extensions: None,
                    });
                }
            }
        }
    }

    // 3. macOS Trash & Time Machine Local Snapshots (Tier 2 Caution / Info)
    if include_caution {
        let trash_dir = home.join(".Trash");
        if trash_dir.is_dir() {
            let (logical, physical, count) = path_usage(&trash_dir);
            if logical >= 1024 * 1024 {
                items.push(CandidateItem {
                    id: Uuid::new_v4().to_string(),
                    category: CleanerCategory::MacosSystem,
                    group_label: "macOS Trash".into(),
                    display_name: format!("~/.Trash ({count} item)"),
                    path: trash_dir,
                    logical_bytes: logical,
                    physical_bytes: physical,
                    file_count: count,
                    modified_at: None,
                    risk: RiskTier::Caution,
                    action: CleanAction::ReportOnly,
                    reason: "File di macOS Trash masih memakan ruang disk — kosongkan melalui Finder bila tidak dibutuhkan".into(),
                    selected_by_default: false,
                    safety_notes: vec!["Laporan informasi (tidak dikosongkan otomatis)".into()],
                    target_extensions: None,
                });
            }
        }

        if !disk.local_snapshots.is_empty() {
            items.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::MacosSystem,
                group_label: "APFS Time Machine Snapshots".into(),
                display_name: format!("{} Local Snapshot(s)", disk.local_snapshots.len()),
                path: PathBuf::from("/"),
                logical_bytes: 0,
                physical_bytes: 0,
                file_count: disk.local_snapshots.len() as u64,
                modified_at: None,
                risk: RiskTier::Caution,
                action: CleanAction::ReportOnly,
                reason: "Time Machine local snapshots dapat menahan ruang APFS yang sudah dihapus; pertimbangkan `tmutil thinlocalsnapshots / 10000000000 4`".into(),
                selected_by_default: false,
                safety_notes: vec!["Laporan informasi".into()],
                target_extensions: None,
            });
        }
    }

    items
}

fn estimate_brew_cleanup(brew_bin: &Path) -> Option<u64> {
    let output = Command::new(brew_bin)
        .args(["cleanup", "--prune=all", "-n"])
        .output()
        .ok()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let re = Regex::new(r"would free approximately\s+([0-9]+(?:\.[0-9]+)?)\s*(B|KB|MB|GB)").ok()?;
    let caps = re.captures(&combined)?;
    let num: f64 = caps.get(1)?.as_str().parse().ok()?;
    let unit = caps.get(2)?.as_str();
    let mult: f64 = match unit {
        "B" => 1.0,
        "KB" => 1024.0,
        "MB" => 1024.0 * 1024.0,
        "GB" => 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    Some((num * mult) as u64)
}
