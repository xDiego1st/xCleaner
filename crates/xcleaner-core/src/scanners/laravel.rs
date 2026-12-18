use crate::disk::{path_usage, physical_size};
use crate::models::{
    AppConfig, CandidateItem, CleanAction, CleanerCategory, LaravelProjectSummary, RiskTier,
};
use crate::safety::git_guard::is_git_tracked;
use crate::safety::is_whitelisted;
use chrono::Local;
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

#[derive(Debug, Deserialize)]
struct ValetConfig {
    paths: Option<Vec<String>>,
}

const PRUNE_DIRS: &[&str] = &[
    "vendor",
    "node_modules",
    ".git",
    "storage",
    "target",
    ".venv",
    "dist",
    "build",
    "__pycache__",
];

/// Discovers all Laravel projects from Herd config.json, ~/Herd, and custom user scan roots.
pub fn discover_laravel_projects(config: &AppConfig) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };

    // 1. Read Herd valet config.json parked paths.
    let valet_cfg = home.join("Library/Application Support/Herd/config/valet/config.json");
    if let Ok(raw) = fs::read_to_string(&valet_cfg) {
        if let Ok(parsed) = serde_json::from_str::<ValetConfig>(&raw) {
            if let Some(paths) = parsed.paths {
                for p in paths {
                    let pb = PathBuf::from(p);
                    if pb.is_dir() {
                        roots.push(pb);
                    }
                }
            }
        }
    }

    // 2. Ensure ~/Herd is included.
    let default_herd = home.join("Herd");
    if default_herd.is_dir() {
        roots.push(default_herd);
    }

    // 3. Add user custom project roots.
    for custom in &config.custom_project_roots {
        if custom.is_dir() {
            roots.push(custom.clone());
        }
    }

    let mut discovered: BTreeSet<PathBuf> = BTreeSet::new();

    for root in roots {
        // Resolve immediate symlinks inside Herd's valet/Sites directory as well.
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let ep = entry.path();
                if let Ok(meta) = fs::symlink_metadata(&ep) {
                    if meta.file_type().is_symlink() {
                        if let Ok(canon) = fs::canonicalize(&ep) {
                            if is_laravel_root(&canon) {
                                discovered.insert(canon);
                            }
                        }
                    }
                }
            }
        }

        let walker = WalkDir::new(&root)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 {
                    return true;
                }
                let name = e.file_name().to_string_lossy();
                !(e.file_type().is_dir()
                    && (PRUNE_DIRS.contains(&name.as_ref()) || name.starts_with('.')))
            });

        for entry in walker.flatten() {
            if entry.file_type().is_dir() && is_laravel_root(entry.path()) {
                if let Ok(canon) = fs::canonicalize(entry.path()) {
                    discovered.insert(canon);
                }
            }
        }
    }

    discovered.into_iter().collect()
}

pub fn is_laravel_root(dir: &Path) -> bool {
    dir.join("artisan").is_file() && (dir.join("composer.json").is_file() || dir.join("storage").is_dir())
}

pub fn scan_laravel(
    config: &AppConfig,
    include_caution: bool,
) -> (Vec<CandidateItem>, Vec<LaravelProjectSummary>) {
    let projects = discover_laravel_projects(config);
    scan_laravel_roots(&projects, config, include_caution)
}

pub fn scan_laravel_roots(
    projects: &[PathBuf],
    config: &AppConfig,
    include_caution: bool,
) -> (Vec<CandidateItem>, Vec<LaravelProjectSummary>) {
    let today_prefix = format!("laravel-{}", Local::now().format("%Y-%m-%d"));
    let rotated_re =
        Regex::new(r"^laravel-\d{4}-\d{2}-\d{2}.*\.(log|log\.gz)$").expect("valid regex");

    let mut candidates = Vec::new();
    let mut summaries = Vec::new();

    for proj in projects {
        let proj_name = proj
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("laravel-app")
            .to_string();

        let logs_dir = proj.join("storage/logs");
        let debugbar_dir = proj.join("storage/debugbar");
        let inertia_dir = proj.join("storage/inertia-devtools");
        let framework_dir = proj.join("storage/framework");
        let app_dir = proj.join("storage/app");

        let mut logs_bytes = 0u64;
        let mut logs_file_count = 0u64;
        let mut largest_log_name: Option<String> = None;
        let mut largest_log_bytes = 0u64;
        let mut oldest_log_mtime: Option<i64> = None;
        let mut ambiguous_file_count = 0u64;

        if logs_dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&logs_dir) {
                for entry in entries.flatten() {
                    let fp = entry.path();
                    let Ok(meta) = fs::symlink_metadata(&fp) else {
                        continue;
                    };
                    if meta.file_type().is_symlink() || !meta.is_file() {
                        continue;
                    }
                    let fname = entry.file_name().to_string_lossy().into_owned();
                    if fname == ".gitignore" {
                        continue;
                    }
                    if is_whitelisted(&fp, &config.whitelist_paths) {
                        continue;
                    }

                    let logical = meta.len();
                    let physical = physical_size(&meta);
                    let mtime = meta.mtime();

                    logs_bytes = logs_bytes.saturating_add(logical);
                    logs_file_count += 1;

                    if logical >= largest_log_bytes {
                        largest_log_bytes = logical;
                        largest_log_name = Some(fname.clone());
                    }
                    oldest_log_mtime = Some(match oldest_log_mtime {
                        Some(prev) => prev.min(mtime),
                        None => mtime,
                    });

                    let is_log_ext = fname.ends_with(".log") || fname.ends_with(".log.gz");
                    if !is_log_ext {
                        ambiguous_file_count += 1;
                        if include_caution && logical > 0 {
                            candidates.push(CandidateItem {
                                id: Uuid::new_v4().to_string(),
                                category: CleanerCategory::LaravelLogs,
                                group_label: format!("Laravel: {proj_name}"),
                                display_name: format!("storage/logs/{fname}"),
                                path: fp,
                                logical_bytes: logical,
                                physical_bytes: physical,
                                file_count: 1,
                                modified_at: Some(mtime),
                                risk: RiskTier::Caution,
                                action: CleanAction::MoveToTrash,
                                reason: "File non-log/ambigu di storage/logs (kemungkinan snapshot HTML debug)".into(),
                                selected_by_default: false,
                                safety_notes: vec![
                                    "Bukan ekstensi .log/.log.gz".into(),
                                    "Dipindahkan ke Trash (dapat dipulihkan)".into(),
                                ],
                                target_extensions: None,
                            });
                        }
                        continue;
                    }

                    if rotated_re.is_match(&fname) && !fname.starts_with(&today_prefix) {
                        candidates.push(CandidateItem {
                            id: Uuid::new_v4().to_string(),
                            category: CleanerCategory::LaravelLogs,
                            group_label: format!("Laravel: {proj_name}"),
                            display_name: format!("storage/logs/{fname}"),
                            path: fp,
                            logical_bytes: logical,
                            physical_bytes: physical,
                            file_count: 1,
                            modified_at: Some(mtime),
                            risk: RiskTier::Safe,
                            action: CleanAction::DeleteFile,
                            reason: "Arsip/rotasi log harian Laravel lama".into(),
                            selected_by_default: true,
                            safety_notes: vec!["Rotasi log lama (bukan hari ini)".into()],
                            target_extensions: None,
                        });
                    } else if logical > 0 {
                        candidates.push(CandidateItem {
                            id: Uuid::new_v4().to_string(),
                            category: CleanerCategory::LaravelLogs,
                            group_label: format!("Laravel: {proj_name}"),
                            display_name: format!("storage/logs/{fname}"),
                            path: fp,
                            logical_bytes: logical,
                            physical_bytes: physical,
                            file_count: 1,
                            modified_at: Some(mtime),
                            risk: RiskTier::Safe,
                            action: CleanAction::TruncateInPlace,
                            reason: "Log aktif Laravel — dikosongkan in-place (inode & permission tetap utuh)".into(),
                            selected_by_default: true,
                            safety_notes: vec![
                                "Metode truncate in-place (permission & .gitignore aman)".into(),
                            ],
                            target_extensions: None,
                        });
                    }
                }
            }
        }

        // Scan storage/debugbar/*.json
        let (debugbar_bytes, debugbar_phys, debugbar_count) = count_ext_files(&debugbar_dir, "json");
        if debugbar_count > 0 && !is_whitelisted(&debugbar_dir, &config.whitelist_paths) {
            candidates.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::LaravelProfiler,
                group_label: format!("Laravel: {proj_name}"),
                display_name: format!("storage/debugbar ({debugbar_count} JSON)"),
                path: debugbar_dir.clone(),
                logical_bytes: debugbar_bytes,
                physical_bytes: debugbar_phys,
                file_count: debugbar_count,
                modified_at: dir_mtime(&debugbar_dir),
                risk: RiskTier::Safe,
                action: CleanAction::CleanDirContents,
                reason: "File JSON profiler Laravel Debugbar (dibuat ulang otomatis saat development)".into(),
                selected_by_default: true,
                safety_notes: vec!["Hanya menghapus *.json; .gitignore & folder tetap utuh".into()],
                target_extensions: Some(vec!["json".into()]),
            });
        }

        // Scan storage/inertia-devtools/*.json
        let (inertia_bytes, inertia_phys, inertia_count) = count_ext_files(&inertia_dir, "json");
        if inertia_count > 0 && !is_whitelisted(&inertia_dir, &config.whitelist_paths) {
            candidates.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::LaravelProfiler,
                group_label: format!("Laravel: {proj_name}"),
                display_name: format!("storage/inertia-devtools ({inertia_count} JSON)"),
                path: inertia_dir.clone(),
                logical_bytes: inertia_bytes,
                physical_bytes: inertia_phys,
                file_count: inertia_count,
                modified_at: dir_mtime(&inertia_dir),
                risk: RiskTier::Safe,
                action: CleanAction::CleanDirContents,
                reason: "Snapshot JSON profiler Inertia Devtools".into(),
                selected_by_default: true,
                safety_notes: vec!["Hanya menghapus *.json; .gitignore & folder tetap utuh".into()],
                target_extensions: Some(vec!["json".into()]),
            });
        }

        // Scan untracked .playwright-mcp/console-*.log
        let pw_dir = proj.join(".playwright-mcp");
        if pw_dir.is_dir() && !is_whitelisted(&pw_dir, &config.whitelist_paths) {
            if let Ok(entries) = fs::read_dir(&pw_dir) {
                for entry in entries.flatten() {
                    let fp = entry.path();
                    let fname = entry.file_name().to_string_lossy().into_owned();
                    if !(fname.starts_with("console-") && fname.ends_with(".log")) {
                        continue;
                    }
                    let Ok(meta) = fs::symlink_metadata(&fp) else {
                        continue;
                    };
                    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() == 0 {
                        continue;
                    }
                    if is_git_tracked(&fp) {
                        continue;
                    }
                    candidates.push(CandidateItem {
                        id: Uuid::new_v4().to_string(),
                        category: CleanerCategory::LaravelProfiler,
                        group_label: format!("Laravel: {proj_name}"),
                        display_name: format!(".playwright-mcp/{fname}"),
                        path: fp,
                        logical_bytes: meta.len(),
                        physical_bytes: physical_size(&meta),
                        file_count: 1,
                        modified_at: Some(meta.mtime()),
                        risk: RiskTier::Safe,
                        action: CleanAction::DeleteFile,
                        reason: "Log konsol Playwright MCP tidak ter-track Git".into(),
                        selected_by_default: true,
                        safety_notes: vec!["Terverifikasi untracked oleh Git guard".into()],
                        target_extensions: None,
                    });
                }
            }
        }

        let (framework_bytes, _, _) = if framework_dir.is_dir() {
            path_usage(&framework_dir)
        } else {
            (0, 0, 0)
        };
        let (storage_app_bytes, _, _) = if app_dir.is_dir() {
            path_usage(&app_dir)
        } else {
            (0, 0, 0)
        };

        summaries.push(LaravelProjectSummary {
            name: proj_name,
            path: proj.clone(),
            logs_bytes,
            logs_file_count,
            debugbar_bytes,
            debugbar_file_count: debugbar_count,
            inertia_devtools_bytes: inertia_bytes,
            framework_bytes,
            storage_app_bytes,
            largest_log_name,
            largest_log_bytes,
            oldest_log_mtime,
            ambiguous_file_count,
        });
    }

    summaries.sort_by(|a, b| {
        (b.logs_bytes + b.debugbar_bytes + b.inertia_devtools_bytes)
            .cmp(&(a.logs_bytes + a.debugbar_bytes + a.inertia_devtools_bytes))
            .then_with(|| a.name.cmp(&b.name))
    });

    (candidates, summaries)
}

fn count_ext_files(dir: &Path, ext: &str) -> (u64, u64, u64) {
    if !dir.is_dir() {
        return (0, 0, 0);
    }
    let mut logical = 0u64;
    let mut physical = 0u64;
    let mut count = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let fp = entry.path();
            let Ok(meta) = fs::symlink_metadata(&fp) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_file() {
                continue;
            }
            if fp
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(ext))
            {
                logical = logical.saturating_add(meta.len());
                physical = physical.saturating_add(physical_size(&meta));
                count += 1;
            }
        }
    }
    (logical, physical, count)
}

fn dir_mtime(dir: &Path) -> Option<i64> {
    fs::symlink_metadata(dir).ok().map(|m| m.mtime())
}
