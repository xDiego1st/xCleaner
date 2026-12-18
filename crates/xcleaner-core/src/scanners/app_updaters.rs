use crate::disk::{path_usage, physical_size};
use crate::models::{AppConfig, CandidateItem, CleanAction, CleanerCategory, RiskTier};
use crate::safety::is_whitelisted;
use crate::safety::open_files::any_process_matches;
use chrono::Utc;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub fn scan_app_updaters(config: &AppConfig, processes: &[String]) -> Vec<CandidateItem> {
    let mut items = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return items;
    };
    let caches_dir = home.join("Library/Caches");
    if !caches_dir.is_dir() {
        return items;
    }

    scan_sparkle_installations(&caches_dir, config, processes, &mut items);
    scan_shipit_updaters(&caches_dir, config, processes, &mut items);
    scan_mozilla_and_electron_updaters(&caches_dir, config, processes, &mut items);

    items
}

/// Scans `~/Library/Caches/*/org.sparkle-project.Sparkle/Installation/*`.
/// If a Sparkle updater process is active for that bundle, preserves the newest folder!
pub fn scan_sparkle_installations(
    caches_dir: &Path,
    config: &AppConfig,
    processes: &[String],
    out: &mut Vec<CandidateItem>,
) {
    let Ok(entries) = fs::read_dir(caches_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let app_cache = entry.path();
        if !app_cache.is_dir() {
            continue;
        }
        let bundle_id = entry.file_name().to_string_lossy().into_owned();
        let install_dir = app_cache.join("org.sparkle-project.Sparkle/Installation");
        if !install_dir.is_dir() {
            continue;
        }

        let mut staging_dirs: Vec<(PathBuf, i64, i64)> = Vec::new();
        if let Ok(subs) = fs::read_dir(&install_dir) {
            for sub in subs.flatten() {
                let sp = sub.path();
                if let Ok(meta) = fs::symlink_metadata(&sp) {
                    if !meta.file_type().is_symlink() && meta.is_dir() {
                        staging_dirs.push((sp, meta.mtime(), meta.mtime_nsec()));
                    }
                }
            }
        }

        if staging_dirs.is_empty() {
            continue;
        }

        // Sort newest first with nanosecond precision so we keep the latest when Sparkle updater is running.
        staging_dirs.sort_by_key(|a| std::cmp::Reverse((a.1, a.2)));

        let updater_active = any_process_matches(processes, &[&bundle_id])
            && any_process_matches(processes, &["Sparkle.framework", "Autoupdate", "Updater"]);

        let now = Utc::now().timestamp();
        for (idx, (dir_path, mtime, _)) in staging_dirs.into_iter().enumerate() {
            // If updater is active for this app, NEVER touch the newest staging folder.
            if idx == 0 && updater_active {
                continue;
            }
            // If only 1 folder exists and it's < 12 hours old, play it extra safe.
            if idx == 0 && (now - mtime) < 12 * 3600 {
                continue;
            }
            if is_whitelisted(&dir_path, &config.whitelist_paths) {
                continue;
            }

            let (logical, physical, count) = path_usage(&dir_path);
            if logical == 0 {
                continue;
            }

            let folder_name = dir_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("staging");

            out.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::AppUpdaters,
                group_label: format!("Sparkle Updater: {bundle_id}"),
                display_name: format!("Installation/{folder_name}"),
                path: dir_path,
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: count,
                modified_at: Some(mtime),
                risk: RiskTier::Safe,
                action: CleanAction::DeleteDir,
                reason: "Salinan installer lama Sparkle auto-updater yang tertinggal".into(),
                selected_by_default: true,
                safety_notes: vec![if updater_active {
                    "Folder staging terbaru yang aktif tetap dipertahankan".into()
                } else {
                    "Tidak ada proses instalasi Sparkle aktif".into()
                }],
                target_extensions: None,
            });
        }
    }
}

fn scan_shipit_updaters(
    caches_dir: &Path,
    config: &AppConfig,
    processes: &[String],
    out: &mut Vec<CandidateItem>,
) {
    let Ok(entries) = fs::read_dir(caches_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let dir = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !dir.is_dir() || !name.ends_with(".ShipIt") {
            continue;
        }
        // Check if ShipIt is actively running for this app.
        let shipit_active = any_process_matches(processes, &["ShipIt", &name]);
        if shipit_active {
            continue;
        }

        if let Ok(children) = fs::read_dir(&dir) {
            for child in children.flatten() {
                let cp = child.path();
                let cname = child.file_name().to_string_lossy().into_owned();
                if is_whitelisted(&cp, &config.whitelist_paths) {
                    continue;
                }
                if cname.starts_with("update.") && cp.is_dir() {
                    let (logical, physical, count) = path_usage(&cp);
                    if logical > 0 {
                        out.push(CandidateItem {
                            id: Uuid::new_v4().to_string(),
                            category: CleanerCategory::AppUpdaters,
                            group_label: format!("ShipIt Updater: {name}"),
                            display_name: cname,
                            path: cp,
                            logical_bytes: logical,
                            physical_bytes: physical,
                            file_count: count,
                            modified_at: child.metadata().ok().map(|m| m.mtime()),
                            risk: RiskTier::Safe,
                            action: CleanAction::DeleteDir,
                            reason: "Arsip staging pembaruan ShipIt yang sudah selesai/tertinggal".into(),
                            selected_by_default: true,
                            safety_notes: vec!["Proses ShipIt tidak aktif".into()],
                            target_extensions: None,
                        });
                    }
                } else if cname.ends_with(".log") && cp.is_file() {
                    if let Ok(meta) = fs::symlink_metadata(&cp) {
                        if !meta.file_type().is_symlink() && meta.len() > 0 {
                            out.push(CandidateItem {
                                id: Uuid::new_v4().to_string(),
                                category: CleanerCategory::AppUpdaters,
                                group_label: format!("ShipIt Updater: {name}"),
                                display_name: cname,
                                path: cp,
                                logical_bytes: meta.len(),
                                physical_bytes: physical_size(&meta),
                                file_count: 1,
                                modified_at: Some(meta.mtime()),
                                risk: RiskTier::Safe,
                                action: CleanAction::TruncateInPlace,
                                reason: "Log updater ShipIt".into(),
                                selected_by_default: true,
                                safety_notes: vec!["Truncate in-place".into()],
                                target_extensions: None,
                            });
                        }
                    }
                }
            }
        }
    }
}

fn scan_mozilla_and_electron_updaters(
    caches_dir: &Path,
    config: &AppConfig,
    processes: &[String],
    out: &mut Vec<CandidateItem>,
) {
    let now = Utc::now().timestamp();

    // Mozilla/Firefox old updater staging (> 7 days old, Firefox not running)
    let mozilla_updates = caches_dir.join("Mozilla/updates/Applications");
    if mozilla_updates.is_dir()
        && !any_process_matches(processes, &["/Firefox.app"])
        && !is_whitelisted(&mozilla_updates, &config.whitelist_paths)
    {
        if let Ok(meta) = fs::symlink_metadata(&mozilla_updates) {
            if (now - meta.mtime()) > 7 * 86400 {
                let (logical, physical, count) = path_usage(&mozilla_updates);
                if logical > 0 {
                    out.push(CandidateItem {
                        id: Uuid::new_v4().to_string(),
                        category: CleanerCategory::AppUpdaters,
                        group_label: "Browser Updater Staging".into(),
                        display_name: "Mozilla/updates/Applications".into(),
                        path: mozilla_updates,
                        logical_bytes: logical,
                        physical_bytes: physical,
                        file_count: count,
                        modified_at: Some(meta.mtime()),
                        risk: RiskTier::Safe,
                        action: CleanAction::DeleteDir,
                        reason: "Staging paket update lama Mozilla/Firefox (> 7 hari)".into(),
                        selected_by_default: true,
                        safety_notes: vec!["Firefox tidak sedang berjalan".into()],
                        target_extensions: None,
                    });
                }
            }
        }
    }

    // Electron *-updater caches (e.g. antigravity-updater) older than 7 days
    if let Ok(entries) = fs::read_dir(caches_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if !p.is_dir() || !name.ends_with("-updater") {
                continue;
            }
            if is_whitelisted(&p, &config.whitelist_paths) {
                continue;
            }
            if let Ok(children) = fs::read_dir(&p) {
                for child in children.flatten() {
                    let cp = child.path();
                    let Ok(meta) = fs::symlink_metadata(&cp) else {
                        continue;
                    };
                    if meta.file_type().is_symlink() || (now - meta.mtime()) < 7 * 86400 {
                        continue;
                    }
                    let (logical, physical, count) = path_usage(&cp);
                    if logical == 0 {
                        continue;
                    }
                    let cname = child.file_name().to_string_lossy().into_owned();
                    out.push(CandidateItem {
                        id: Uuid::new_v4().to_string(),
                        category: CleanerCategory::AppUpdaters,
                        group_label: format!("App Updater: {name}"),
                        display_name: cname,
                        path: cp.clone(),
                        logical_bytes: logical,
                        physical_bytes: physical,
                        file_count: count,
                        modified_at: Some(meta.mtime()),
                        risk: RiskTier::Safe,
                        action: if cp.is_dir() {
                            CleanAction::DeleteDir
                        } else {
                            CleanAction::DeleteFile
                        },
                        reason: "Arsip update Electron lama (> 7 hari)".into(),
                        selected_by_default: true,
                        safety_notes: vec!["Staging lama > 7 hari".into()],
                        target_extensions: None,
                    });
                }
            }
        }
    }
}
