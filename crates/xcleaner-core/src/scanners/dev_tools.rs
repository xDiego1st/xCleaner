use crate::disk::{path_usage, physical_size};
use crate::models::{AppConfig, CandidateItem, CleanAction, CleanerCategory, RiskTier};
use crate::safety::is_whitelisted;
use crate::safety::open_files::{any_process_matches, is_dir_in_use};
use chrono::Local;
use serde::Deserialize;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
struct ProductJson {
    commit: Option<String>,
}

struct IdeTarget<'a> {
    display: &'a str,
    support_subpath: &'a str,
    app_bundle: &'a str,
}

const IDE_TARGETS: &[IdeTarget<'_>] = &[
    IdeTarget {
        display: "Antigravity IDE",
        support_subpath: "Library/Application Support/Antigravity IDE",
        app_bundle: "/Applications/Antigravity IDE.app",
    },
    IdeTarget {
        display: "Visual Studio Code",
        support_subpath: "Library/Application Support/Code",
        app_bundle: "/Applications/Visual Studio Code.app",
    },
    IdeTarget {
        display: "Cursor",
        support_subpath: "Library/Application Support/Cursor",
        app_bundle: "/Applications/Cursor.app",
    },
];

pub fn scan_dev_tools(config: &AppConfig, processes: &[String]) -> Vec<CandidateItem> {
    let mut items = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return items;
    };

    // 1. ~/.npm/_logs (never touches _cacache!)
    let npm_logs = home.join(".npm/_logs");
    if npm_logs.is_dir() && !is_whitelisted(&npm_logs, &config.whitelist_paths) {
        let (logical, physical, count) = path_usage(&npm_logs);
        if logical > 0 {
            items.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::DevTools,
                group_label: "Node.js / npm".into(),
                display_name: "~/.npm/_logs".into(),
                path: npm_logs,
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: count,
                modified_at: None,
                risk: RiskTier::Safe,
                action: CleanAction::CleanDirContents,
                reason: "File debug log npm (cache paket _cacache tidak disentuh)".into(),
                selected_by_default: true,
                safety_notes: vec!["Cache paket npm (_cacache) tetap aman".into()],
                target_extensions: None,
            });
        }
    }

    // 2. Postman logs (when Postman is not running)
    let postman_logs = home.join("Library/Application Support/Postman/logs");
    if postman_logs.is_dir()
        && !any_process_matches(processes, &["/Postman.app"])
        && !is_whitelisted(&postman_logs, &config.whitelist_paths)
    {
        let (logical, physical, count) = path_usage(&postman_logs);
        if logical > 0 {
            items.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::DevTools,
                group_label: "Postman".into(),
                display_name: "Postman/logs".into(),
                path: postman_logs,
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: count,
                modified_at: None,
                risk: RiskTier::Safe,
                action: CleanAction::CleanDirContents,
                reason: "Log historis Postman (aplikasi tidak sedang berjalan)".into(),
                selected_by_default: true,
                safety_notes: vec!["Hanya menghapus file *.log".into()],
                target_extensions: Some(vec!["log".into()]),
            });
        }
    }

    // 3. Electron/VSCode-family IDEs: old session logs, Crashpad dumps, obsolete CachedData commits
    for ide in IDE_TARGETS {
        let base = home.join(ide.support_subpath);
        if !base.is_dir() {
            continue;
        }
        scan_ide_old_logs(&base.join("logs"), ide.display, config, &mut items);
        scan_ide_crashpad(&base.join("Crashpad/pending"), ide.display, config, &mut items);
        scan_ide_obsolete_cached_data(
            &base.join("CachedData"),
            Path::new(ide.app_bundle),
            ide.display,
            config,
            &mut items,
        );
    }

    // 4. Old Antigravity CLI logs (~/.gemini/antigravity/log/cli-*.log strictly older than today)
    let ag_cli_logs = home.join(".gemini/antigravity/log");
    if ag_cli_logs.is_dir() && !is_whitelisted(&ag_cli_logs, &config.whitelist_paths) {
        let today_tag = format!("cli-{}", Local::now().format("%Y%m%d"));
        if let Ok(entries) = fs::read_dir(&ag_cli_logs) {
            for entry in entries.flatten() {
                let fp = entry.path();
                let fname = entry.file_name().to_string_lossy().into_owned();
                if !(fname.starts_with("cli-") && fname.ends_with(".log")) || fname.starts_with(&today_tag) {
                    continue;
                }
                let Ok(meta) = fs::symlink_metadata(&fp) else {
                    continue;
                };
                if meta.file_type().is_symlink() || !meta.is_file() || meta.len() == 0 {
                    continue;
                }
                items.push(CandidateItem {
                    id: Uuid::new_v4().to_string(),
                    category: CleanerCategory::DevTools,
                    group_label: "Antigravity CLI Logs".into(),
                    display_name: fname,
                    path: fp,
                    logical_bytes: meta.len(),
                    physical_bytes: physical_size(&meta),
                    file_count: 1,
                    modified_at: Some(meta.mtime()),
                    risk: RiskTier::Safe,
                    action: CleanAction::DeleteFile,
                    reason: "Log CLI Antigravity sesi hari sebelumnya (percakapan & artifacts tidak disentuh)".into(),
                    selected_by_default: true,
                    safety_notes: vec!["Log sesi hari ini tetap dipertahankan".into()],
                    target_extensions: None,
                });
            }
        }
    }

    // 5. Orphaned headless Chrome test caches (Google/Chrome for Testing-headless/scoped_dir*)
    let chrome_headless = home.join("Library/Caches/Google/Chrome for Testing-headless");
    if chrome_headless.is_dir()
        && !any_process_matches(processes, &["Chrome for Testing"])
        && !is_whitelisted(&chrome_headless, &config.whitelist_paths)
    {
        if let Ok(entries) = fs::read_dir(&chrome_headless) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with("scoped_dir") || !p.is_dir() {
                    continue;
                }
                let (logical, physical, count) = path_usage(&p);
                if logical > 0 {
                    items.push(CandidateItem {
                        id: Uuid::new_v4().to_string(),
                        category: CleanerCategory::DevTools,
                        group_label: "Headless Browser Test Caches".into(),
                        display_name: format!("Chrome for Testing-headless/{name}"),
                        path: p,
                        logical_bytes: logical,
                        physical_bytes: physical,
                        file_count: count,
                        modified_at: entry.metadata().ok().map(|m| m.mtime()),
                        risk: RiskTier::Safe,
                        action: CleanAction::DeleteDir,
                        reason: "Direktori cache sementara Chrome for Testing yang tertinggal".into(),
                        selected_by_default: true,
                        safety_notes: vec!["Profil Chrome utama tidak disentuh".into()],
                        target_extensions: None,
                    });
                }
            }
        }
    }

    // 6. Orphaned Playwright MCP ephemeral browser profiles (never touches ms-playwright binaries!)
    let pw_mcp = home.join("Library/Caches/ms-playwright-mcp");
    if pw_mcp.is_dir()
        && !any_process_matches(processes, &["playwright-mcp"])
        && !is_whitelisted(&pw_mcp, &config.whitelist_paths)
    {
        if let Ok(entries) = fs::read_dir(&pw_mcp) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with("mcp-chrome-") || !p.is_dir() {
                    continue;
                }
                if is_dir_in_use(&p) {
                    continue;
                }
                let (logical, physical, count) = path_usage(&p);
                if logical > 0 {
                    items.push(CandidateItem {
                        id: Uuid::new_v4().to_string(),
                        category: CleanerCategory::DevTools,
                        group_label: "Headless Browser Test Caches".into(),
                        display_name: format!("ms-playwright-mcp/{name}"),
                        path: p,
                        logical_bytes: logical,
                        physical_bytes: physical,
                        file_count: count,
                        modified_at: entry.metadata().ok().map(|m| m.mtime()),
                        risk: RiskTier::Safe,
                        action: CleanAction::DeleteDir,
                        reason: "Cache profil ephemeral lama Playwright MCP (binary browser ms-playwright tetap aman)".into(),
                        selected_by_default: true,
                        safety_notes: vec!["Binary Playwright tidak disentuh".into()],
                        target_extensions: None,
                    });
                }
            }
        }
    }

    items
}

fn scan_ide_old_logs(
    logs_dir: &Path,
    ide_name: &str,
    config: &AppConfig,
    out: &mut Vec<CandidateItem>,
) {
    if !logs_dir.is_dir() {
        return;
    }
    let mut sessions: Vec<(PathBuf, i64)> = Vec::new();
    if let Ok(entries) = fs::read_dir(logs_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(meta) = fs::symlink_metadata(&p) {
                if !meta.file_type().is_symlink() && meta.is_dir() {
                    sessions.push((p, meta.mtime()));
                }
            }
        }
    }
    if sessions.len() <= 1 {
        return;
    }
    // Always preserve the newest session directory (index 0) and any dir in use.
    sessions.sort_by_key(|a| std::cmp::Reverse(a.1));
    for (p, mtime) in sessions.into_iter().skip(1) {
        if is_whitelisted(&p, &config.whitelist_paths) || is_dir_in_use(&p) {
            continue;
        }
        let (logical, physical, count) = path_usage(&p);
        if logical == 0 {
            continue;
        }
        let sname = p.file_name().and_then(|n| n.to_str()).unwrap_or("session");
        out.push(CandidateItem {
            id: Uuid::new_v4().to_string(),
            category: CleanerCategory::DevTools,
            group_label: format!("{ide_name} Logs"),
            display_name: format!("logs/{sname}"),
            path: p,
            logical_bytes: logical,
            physical_bytes: physical,
            file_count: count,
            modified_at: Some(mtime),
            risk: RiskTier::Safe,
            action: CleanAction::DeleteDir,
            reason: "Log sesi lama IDE (sesi aktif saat ini tetap dipertahankan)".into(),
            selected_by_default: true,
            safety_notes: vec!["Sesi IDE terbaru tidak disentuh".into()],
            target_extensions: None,
        });
    }
}

fn scan_ide_crashpad(
    pending_dir: &Path,
    ide_name: &str,
    config: &AppConfig,
    out: &mut Vec<CandidateItem>,
) {
    if !pending_dir.is_dir() || is_whitelisted(pending_dir, &config.whitelist_paths) {
        return;
    }
    let mut logical = 0u64;
    let mut physical = 0u64;
    let mut count = 0u64;
    if let Ok(entries) = fs::read_dir(pending_dir) {
        for entry in entries.flatten() {
            let fp = entry.path();
            if fp.extension().and_then(|e| e.to_str()) == Some("dmp") {
                if let Ok(meta) = fs::symlink_metadata(&fp) {
                    if !meta.file_type().is_symlink() && meta.is_file() {
                        logical = logical.saturating_add(meta.len());
                        physical = physical.saturating_add(physical_size(&meta));
                        count += 1;
                    }
                }
            }
        }
    }
    if count > 0 {
        out.push(CandidateItem {
            id: Uuid::new_v4().to_string(),
            category: CleanerCategory::DevTools,
            group_label: format!("{ide_name} Crashpad"),
            display_name: format!("Crashpad/pending ({count} .dmp)"),
            path: pending_dir.to_path_buf(),
            logical_bytes: logical,
            physical_bytes: physical,
            file_count: count,
            modified_at: None,
            risk: RiskTier::Safe,
            action: CleanAction::CleanDirContents,
            reason: "Dump crash lama (.dmp) — settings.dat & struktur Crashpad tetap aman".into(),
            selected_by_default: true,
            safety_notes: vec!["Hanya menghapus file *.dmp".into()],
            target_extensions: Some(vec!["dmp".into()]),
        });
    }
}

fn scan_ide_obsolete_cached_data(
    cached_data_dir: &Path,
    app_bundle: &Path,
    ide_name: &str,
    config: &AppConfig,
    out: &mut Vec<CandidateItem>,
) {
    if !cached_data_dir.is_dir() {
        return;
    }
    let product_json_path = app_bundle.join("Contents/Resources/app/product.json");
    let Ok(raw) = fs::read_to_string(&product_json_path) else {
        return;
    };
    let Ok(product) = serde_json::from_str::<ProductJson>(&raw) else {
        return;
    };
    let Some(active_commit) = product.commit else {
        return;
    };

    let Ok(entries) = fs::read_dir(cached_data_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !p.is_dir() || name == active_commit || is_whitelisted(&p, &config.whitelist_paths) {
            continue;
        }
        let (logical, physical, count) = path_usage(&p);
        if logical == 0 {
            continue;
        }
        out.push(CandidateItem {
            id: Uuid::new_v4().to_string(),
            category: CleanerCategory::DevTools,
            group_label: format!("{ide_name} Obsolete CachedData"),
            display_name: format!("CachedData/{}", &name[..name.len().min(12)]),
            path: p,
            logical_bytes: logical,
            physical_bytes: physical,
            file_count: count,
            modified_at: entry.metadata().ok().map(|m| m.mtime()),
            risk: RiskTier::Safe,
            action: CleanAction::DeleteDir,
            reason: format!(
                "Bytecode cache versi lama IDE (commit aktif {} tetap dipertahankan)",
                &active_commit[..active_commit.len().min(10)]
            ),
            selected_by_default: true,
            safety_notes: vec!["Terverifikasi bukan commit aktif dari product.json".into()],
            target_extensions: None,
        });
    }
}
