use crate::disk::path_usage;
use crate::models::{AppConfig, CandidateItem, CleanAction, CleanerCategory, RiskTier};
use crate::safety::is_whitelisted;
use chrono::Utc;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const MIN_HEAVY_BYTES: u64 = 10 * 1024 * 1024; // 10 MB
const LARGE_GIT_BYTES: u64 = 500 * 1024 * 1024; // 500 MB

/// Scans opt-in Tier 2 (Caution) heavy developer artifacts.
/// Nothing here is selected by default or touched by auto-clean!
pub fn scan_heavy_dev(config: &AppConfig, dormant_days: u64) -> Vec<CandidateItem> {
    let mut items = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return items;
    };

    let now = Utc::now().timestamp();
    let dormant_secs = (dormant_days as i64) * 86400;

    // 1. Scan project directories under ~/Herd and custom roots for dormant node_modules, Rust target/, Flutter build/, and huge .git packs.
    let mut scan_roots = vec![home.join("Herd")];
    for r in &config.custom_project_roots {
        if r.is_dir() && !scan_roots.contains(r) {
            scan_roots.push(r.clone());
        }
    }

    for root in scan_roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let proj = entry.path();
            if !proj.is_dir() || is_whitelisted(&proj, &config.whitelist_paths) {
                continue;
            }
            let proj_name = entry.file_name().to_string_lossy().into_owned();
            // Never flag xCleaner's own active build folder unless dormant.
            let proj_mtime = latest_project_mtime(&proj);
            let age_days = ((now - proj_mtime).max(0) / 86400) as u64;
            let is_dormant = (now - proj_mtime) >= dormant_secs;

            // Dormant node_modules (> dormant_days) -> Caution + MoveToTrash
            let nm = proj.join("node_modules");
            if is_dormant && nm.is_dir() && !is_whitelisted(&nm, &config.whitelist_paths) {
                let (logical, physical, count) = path_usage(&nm);
                if physical >= MIN_HEAVY_BYTES {
                    items.push(CandidateItem {
                        id: Uuid::new_v4().to_string(),
                        category: CleanerCategory::HeavyDev,
                        group_label: format!("Dormant Dependencies (> {dormant_days} hari)"),
                        display_name: format!("{proj_name}/node_modules ({age_days} hari idle)"),
                        path: nm,
                        logical_bytes: logical,
                        physical_bytes: physical,
                        file_count: count,
                        modified_at: Some(proj_mtime),
                        risk: RiskTier::Caution,
                        action: CleanAction::MoveToTrash,
                        reason: format!(
                            "Project tidak aktif selama {age_days} hari — dapat dipulihkan lewat Trash atau `npm install`"
                        ),
                        selected_by_default: false,
                        safety_notes: vec![
                            "Opt-In (tidak dicentang default)".into(),
                            "Dipindahkan ke Trash (reversible)".into(),
                        ],
                        target_extensions: None,
                    });
                }
            }

            // Dormant Rust target/ or Flutter build/ -> Caution + MoveToTrash
            for build_dir_name in ["target", "build"] {
                let bd = proj.join(build_dir_name);
                let valid_project = (build_dir_name == "target" && proj.join("Cargo.toml").is_file())
                    || (build_dir_name == "build" && proj.join("pubspec.yaml").is_file());
                if valid_project && is_dormant && bd.is_dir() && !is_whitelisted(&bd, &config.whitelist_paths) {
                    let (logical, physical, count) = path_usage(&bd);
                    if physical >= MIN_HEAVY_BYTES {
                        items.push(CandidateItem {
                            id: Uuid::new_v4().to_string(),
                            category: CleanerCategory::HeavyDev,
                            group_label: "Dormant Build Artifacts".into(),
                            display_name: format!("{proj_name}/{build_dir_name}"),
                            path: bd,
                            logical_bytes: logical,
                            physical_bytes: physical,
                            file_count: count,
                            modified_at: Some(proj_mtime),
                            risk: RiskTier::Caution,
                            action: CleanAction::MoveToTrash,
                            reason: "Artefak kompilasi lama (dapat dibangun ulang kapan saja)".into(),
                            selected_by_default: false,
                            safety_notes: vec!["Dipindahkan ke Trash".into()],
                            target_extensions: None,
                        });
                    }
                }
            }

            // Large .git (> 500 MB) -> ReportOnly recommendation (`git gc`)
            let git_dir = proj.join(".git");
            if git_dir.is_dir() {
                let (logical, physical, count) = path_usage(&git_dir);
                if physical >= LARGE_GIT_BYTES {
                    items.push(CandidateItem {
                        id: Uuid::new_v4().to_string(),
                        category: CleanerCategory::HeavyDev,
                        group_label: "Large Git Repositories (Saran Optimasi)".into(),
                        display_name: format!("{proj_name}/.git"),
                        path: git_dir,
                        logical_bytes: logical,
                        physical_bytes: physical,
                        file_count: count,
                        modified_at: Some(proj_mtime),
                        risk: RiskTier::Caution,
                        action: CleanAction::ReportOnly,
                        reason: "Folder .git sangat besar — xCleaner TIDAK menyentuh .git; jalankan `git gc --aggressive` secara manual jika diperlukan".into(),
                        selected_by_default: false,
                        safety_notes: vec!["Dilindungi penuh (ReportOnly)".into()],
                        target_extensions: None,
                    });
                }
            }
        }
    }

    // 2. Xcode DerivedData (if present & >= 10 MB) -> Caution + MoveToTrash
    let derived_data = home.join("Library/Developer/Xcode/DerivedData");
    if derived_data.is_dir() && !is_whitelisted(&derived_data, &config.whitelist_paths) {
        let (logical, physical, count) = path_usage(&derived_data);
        if physical >= MIN_HEAVY_BYTES {
            items.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::HeavyDev,
                group_label: "Xcode Build Cache".into(),
                display_name: "Xcode/DerivedData".into(),
                path: derived_data,
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: count,
                modified_at: None,
                risk: RiskTier::Caution,
                action: CleanAction::MoveToTrash,
                reason: "Cache build Xcode (akan dibangun ulang otomatis oleh Xcode)".into(),
                selected_by_default: false,
                safety_notes: vec!["Dipindahkan ke Trash".into()],
                target_extensions: None,
            });
        }
    }

    // 3. Package manager download caches -> ReportOnly (avoid forcing blind redownloads!)
    let pkg_caches: &[(&str, PathBuf)] = &[
        ("npm package cache (~/.npm/_cacache)", home.join(".npm/_cacache")),
        ("pnpm store cache", home.join("Library/Caches/pnpm")),
        ("Composer package cache", home.join("Library/Caches/composer")),
        ("pip cache", home.join("Library/Caches/pip")),
        ("uv Python cache", home.join(".cache/uv")),
        ("Gradle caches (~/.gradle/caches)", home.join(".gradle/caches")),
    ];

    for (label, p) in pkg_caches {
        if !p.is_dir() {
            continue;
        }
        let (logical, physical, count) = path_usage(p);
        if physical >= 50 * 1024 * 1024 {
            items.push(CandidateItem {
                id: Uuid::new_v4().to_string(),
                category: CleanerCategory::HeavyDev,
                group_label: "Package Manager Caches (Info)".into(),
                display_name: (*label).into(),
                path: p.clone(),
                logical_bytes: logical,
                physical_bytes: physical,
                file_count: count,
                modified_at: None,
                risk: RiskTier::Caution,
                action: CleanAction::ReportOnly,
                reason: "Sengaja tidak dihapus otomatis agar tidak perlu mengunduh ulang seluruh dependency".into(),
                selected_by_default: false,
                safety_notes: vec!["Info & visibilitas storage saja".into()],
                target_extensions: None,
            });
        }
    }

    items
}

fn latest_project_mtime(proj: &Path) -> i64 {
    let mut latest = fs::symlink_metadata(proj).map(|m| m.mtime()).unwrap_or(0);
    // Check top-level entries & key files (fast heuristic without full recursive walk).
    if let Ok(entries) = fs::read_dir(proj) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s == "node_modules" || s == "vendor" || s == ".git" || s == "target" {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                latest = latest.max(meta.mtime());
            }
        }
    }
    latest
}
