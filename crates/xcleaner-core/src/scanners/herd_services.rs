use crate::disk::{path_usage, physical_size};
use crate::models::{
    AppConfig, CandidateItem, CleanAction, CleanerCategory, RiskTier, ServiceHealth,
};
use crate::safety::is_whitelisted;
use crate::safety::open_files::{
    any_process_matches, check_open_file_status, is_dir_in_use, OpenFileStatus,
};
use crate::safety::privilege::is_owned_by_current_user;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

pub fn check_services_health(processes: &[String]) -> Vec<ServiceHealth> {
    vec![
        ServiceHealth {
            name: "Laravel Herd".into(),
            running: any_process_matches(processes, &["/Applications/Herd.app/Contents/MacOS/Herd"]),
            details: "GUI & runtime manager".into(),
        },
        ServiceHealth {
            name: "Nginx (Herd)".into(),
            running: any_process_matches(processes, &["nginx: master process", "nginx-arm64"]),
            details: "Local .test reverse proxy".into(),
        },
        ServiceHealth {
            name: "PHP-FPM (Herd)".into(),
            running: any_process_matches(processes, &["php-fpm: master process", "php-fpm: pool herd"]),
            details: "Herd PHP workers".into(),
        },
        ServiceHealth {
            name: "dnsmasq (Herd)".into(),
            running: any_process_matches(processes, &["dnsmasq-arm64", "dnsmasq"]),
            details: "Local *.test DNS resolver".into(),
        },
        ServiceHealth {
            name: "PostgreSQL".into(),
            running: any_process_matches(processes, &["/bin/postgres", "postgresql"]),
            details: "Homebrew / local PostgreSQL".into(),
        },
        ServiceHealth {
            name: "MySQL (DBngin / Local)".into(),
            running: any_process_matches(processes, &["/mysqld", "mysqld "]),
            details: "DBngin / local MySQL server".into(),
        },
        ServiceHealth {
            name: "Redis".into(),
            running: any_process_matches(processes, &["redis-server"]),
            details: "Local Redis cache/queue".into(),
        },
    ]
}

pub fn scan_herd_and_services(
    config: &AppConfig,
    include_privileged: bool,
) -> Vec<CandidateItem> {
    let mut items = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return items;
    };

    // 1. ~/Herd/logs/*.log (custom Herd sync scripts, etc.)
    scan_log_dir(
        &home.join("Herd/logs"),
        "Herd Script Logs",
        config,
        include_privileged,
        &mut items,
    );

    // 2. ~/Library/Application Support/Herd/Log/*.log & Herd/bin/access.log
    scan_log_dir(
        &home.join("Library/Application Support/Herd/Log"),
        "Laravel Herd Nginx/PHP Logs",
        config,
        include_privileged,
        &mut items,
    );
    let herd_access_log = home.join("Library/Application Support/Herd/bin/access.log");
    if herd_access_log.is_file() {
        inspect_single_service_log(
            &herd_access_log,
            "Laravel Herd Nginx/PHP Logs",
            "Herd/bin/access.log",
            config,
            include_privileged,
            &mut items,
        );
    }

    // 3. Herd WebKit NetworkCache (verified NOT open; never touches Cache.db*)
    let herd_webkit_nc = home.join("Library/Caches/de.beyondco.herd/WebKit/NetworkCache");
    if herd_webkit_nc.is_dir() && !is_whitelisted(&herd_webkit_nc, &config.whitelist_paths) {
        let (logical, physical, count) = path_usage(&herd_webkit_nc);
        if logical > 0 && !is_dir_in_use(&herd_webkit_nc) {
            items.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::HerdServices,
                group_label: "Laravel Herd Cache".into(),
                display_name: "Herd WebKit NetworkCache".into(),
                path: herd_webkit_nc,
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: count,
                modified_at: None,
                risk: RiskTier::Safe,
                action: CleanAction::CleanDirContents,
                reason: "Cache HTTP WebKit UI Herd (terverifikasi tidak sedang dibuka; Cache.db tetap aman)".into(),
                selected_by_default: true,
                safety_notes: vec![
                    "Terverifikasi bebas lock via lsof".into(),
                    "Konfigurasi & runtime Herd tidak disentuh".into(),
                ],
                target_extensions: None,
            });
        }
    }

    // 4. Homebrew service logs (/opt/homebrew/var/log & /usr/local/var/log)
    for brew_log_dir in [
        PathBuf::from("/opt/homebrew/var/log"),
        PathBuf::from("/usr/local/var/log"),
    ] {
        scan_log_dir(
            &brew_log_dir,
            "Homebrew DB & Service Logs",
            config,
            include_privileged,
            &mut items,
        );
    }

    // 5. DBngin Engine error logs (*.err / *.log inside com.tinyapp.DBngin/Engines)
    let dbngin_engines = home.join("Library/Application Support/com.tinyapp.DBngin/Engines");
    if dbngin_engines.is_dir() {
        for entry in WalkDir::new(&dbngin_engines)
            .max_depth(4)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let fp = entry.path();
            let is_err_or_log = fp
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("err") || e.eq_ignore_ascii_case("log"));
            if is_err_or_log {
                let name = fp
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("mysqld.local.err");
                inspect_single_service_log(
                    fp,
                    "DBngin Database Logs",
                    &format!("DBngin/{name}"),
                    config,
                    include_privileged,
                    &mut items,
                );
            }
        }
    }

    // 6. PM2 logs (~/.pm2/logs/*.log)
    scan_log_dir(
        &home.join(".pm2/logs"),
        "PM2 Process Logs",
        config,
        include_privileged,
        &mut items,
    );

    items
}

fn scan_log_dir(
    dir: &Path,
    group_label: &str,
    config: &AppConfig,
    include_privileged: bool,
    out: &mut Vec<CandidateItem>,
) {
    if !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let fp = entry.path();
        let Ok(meta) = fs::symlink_metadata(&fp) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().into_owned();
        if !(fname.ends_with(".log") || fname.ends_with(".err")) {
            continue;
        }
        inspect_single_service_log(&fp, group_label, &fname, config, include_privileged, out);
    }
}

fn inspect_single_service_log(
    fp: &Path,
    group_label: &str,
    display_name: &str,
    config: &AppConfig,
    include_privileged: bool,
    out: &mut Vec<CandidateItem>,
) {
    if is_whitelisted(fp, &config.whitelist_paths) {
        return;
    }
    let Ok(meta) = fs::symlink_metadata(fp) else {
        return;
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() == 0 {
        return;
    }

    let logical = meta.len();
    let physical = physical_size(&meta);
    let mtime = meta.mtime();

    if !is_owned_by_current_user(fp) {
        if include_privileged {
            out.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::HerdServices,
                group_label: group_label.into(),
                display_name: display_name.into(),
                path: fp.to_path_buf(),
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: 1,
                modified_at: Some(mtime),
                risk: RiskTier::Privileged,
                action: CleanAction::PrivilegedTruncate,
                reason: "File log dimiliki oleh root — membutuhkan izin Admin macOS untuk truncate aman".into(),
                selected_by_default: false,
                safety_notes: vec![
                    "Admin Required (hanya menjalankan truncate -s 0)".into(),
                    "Tidak dijalankan pada auto-clean terjadwal".into(),
                ],
                target_extensions: None,
            });
        }
        return;
    }

    let fd_status = check_open_file_status(fp);
    match fd_status {
        OpenFileStatus::OpenUnsafe => {
            // Actively opened without O_APPEND — skip to avoid creating sparse file or breaking writer.
        }
        OpenFileStatus::OpenAppendSafe => {
            out.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::HerdServices,
                group_label: group_label.into(),
                display_name: display_name.into(),
                path: fp.to_path_buf(),
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: 1,
                modified_at: Some(mtime),
                risk: RiskTier::Safe,
                action: CleanAction::TruncateInPlace,
                reason: "Log layanan aktif dengan flag O_APPEND — aman di-truncate tanpa restart layanan".into(),
                selected_by_default: true,
                safety_notes: vec![
                    "Terverifikasi O_APPEND (AP) via lsof +fg".into(),
                    "Zero downtime & blok disk langsung pulih".into(),
                ],
                target_extensions: None,
            });
        }
        OpenFileStatus::NotOpen => {
            out.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::HerdServices,
                group_label: group_label.into(),
                display_name: display_name.into(),
                path: fp.to_path_buf(),
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: 1,
                modified_at: Some(mtime),
                risk: RiskTier::Safe,
                action: CleanAction::TruncateInPlace,
                reason: "Log layanan tidak sedang dikunci — aman di-truncate in-place".into(),
                selected_by_default: true,
                safety_notes: vec!["Inode & permission tetap utuh".into()],
                target_extensions: None,
            });
        }
    }
}
