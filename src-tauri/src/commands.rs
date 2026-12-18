use crate::tray::refresh_tray_title;
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};
use xcleaner_core::cleaner::audit_log::{load_history, total_lifetime_recovered_bytes};
use xcleaner_core::cleaner::{execute_cleanup, move_to_trash_safely};
use xcleaner_core::config::{
    add_whitelist_path, load_config, remove_whitelist_path, save_config,
};
use xcleaner_core::disk::get_disk_status;
use xcleaner_core::models::{
    AppConfig, CandidateItem, CleanSummary, DiskStatus, HistoryEntry,
    LaravelProjectSummary, RiskTier, ScanOptions, ScanReport, ScheduleConfig, ScheduleStatus,
    ServiceHealth, SpaceLensReport,
};
use xcleaner_core::safety::open_files::snapshot_running_processes;
use xcleaner_core::scanners::herd_services::check_services_health;
use xcleaner_core::scanners::laravel::{discover_laravel_projects, scan_laravel, scan_laravel_roots};
use xcleaner_core::scanners::run_full_scan;
use xcleaner_core::scanners::space_lens::scan_space_lens;
use xcleaner_core::scheduler::launchd::{apply_schedule, get_schedule_status};

pub struct AppState {
    pub last_scan: Mutex<Option<ScanReport>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            last_scan: Mutex::new(None),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SystemOverview {
    pub disk: DiskStatus,
    pub services: Vec<ServiceHealth>,
    pub lifetime_recovered_bytes: u64,
    pub config: AppConfig,
    pub schedule: ScheduleStatus,
    pub laravel_project_count: usize,
    pub home_dir: String,
}

#[tauri::command]
pub async fn get_system_overview() -> Result<SystemOverview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cfg = load_config();
        let disk = get_disk_status();
        let procs = snapshot_running_processes();
        let services = check_services_health(&procs);
        let lifetime_recovered_bytes = total_lifetime_recovered_bytes();
        let schedule = get_schedule_status();
        let laravel_project_count = discover_laravel_projects(&cfg).len();
        let home_dir = std::env::var("HOME").unwrap_or_else(|_| "/".into());

        SystemOverview {
            disk,
            services,
            lifetime_recovered_bytes,
            config: cfg,
            schedule,
            laravel_project_count,
            home_dir,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn run_smart_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    options: Option<ScanOptions>,
) -> Result<ScanReport, String> {
    let cfg = load_config();
    let opts = options.unwrap_or(ScanOptions {
        dormant_days: cfg.dormant_project_days,
        ..ScanOptions::default()
    });
    let app_for_progress = app.clone();

    let report = tauri::async_runtime::spawn_blocking(move || {
        run_full_scan(&cfg, &opts, |evt| {
            let _ = app_for_progress.emit("scan-progress", &evt);
        })
    })
    .await
    .map_err(|e| e.to_string())?;

    if let Ok(mut guard) = state.last_scan.lock() {
        *guard = Some(report.clone());
    }
    refresh_tray_title(&app);
    Ok(report)
}

#[tauri::command]
pub async fn execute_selected_cleanup(
    app: AppHandle,
    state: State<'_, AppState>,
    selected_ids: Vec<String>,
    dry_run: bool,
    allow_privileged: bool,
) -> Result<CleanSummary, String> {
    let id_set: HashSet<String> = selected_ids.into_iter().collect();

    // Only execute items that exist in the verified server-side scan cache (blocks path forging).
    let selected_candidates: Vec<CandidateItem> = {
        let guard = state
            .last_scan
            .lock()
            .map_err(|_| "Gagal membaca cache scan".to_string())?;
        let Some(report) = guard.as_ref() else {
            return Err("Belum ada hasil scan aktif. Jalankan Smart Scan terlebih dahulu.".into());
        };
        report
            .candidates
            .iter()
            .filter(|c| id_set.contains(&c.id))
            .cloned()
            .collect()
    };

    if selected_candidates.is_empty() {
        return Err("Tidak ada item yang dipilih untuk dibersihkan.".into());
    }

    let cfg = load_config();
    let app_for_progress = app.clone();

    let summary = tauri::async_runtime::spawn_blocking(move || {
        execute_cleanup(
            &selected_candidates,
            &cfg,
            dry_run,
            allow_privileged,
            "gui",
            |evt| {
                let _ = app_for_progress.emit("clean-progress", &evt);
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?;

    refresh_tray_title(&app);
    Ok(summary)
}

#[tauri::command]
pub async fn get_laravel_projects() -> Result<Vec<LaravelProjectSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cfg = load_config();
        let (_, projects) = scan_laravel(&cfg, true);
        projects
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clean_laravel_project(
    app: AppHandle,
    project_path: String,
    dry_run: bool,
) -> Result<CleanSummary, String> {
    let cfg = load_config();
    let target = PathBuf::from(&project_path);

    let summary = tauri::async_runtime::spawn_blocking(move || {
        let (candidates, _) = scan_laravel_roots(std::slice::from_ref(&target), &cfg, false);
        let safe_only: Vec<CandidateItem> = candidates
            .into_iter()
            .filter(|c| c.risk == RiskTier::Safe)
            .collect();
        execute_cleanup(&safe_only, &cfg, dry_run, false, "gui-laravel", |_| {})
    })
    .await
    .map_err(|e| e.to_string())?;

    refresh_tray_title(&app);
    Ok(summary)
}

#[tauri::command]
pub async fn scan_space_lens_cmd(
    root_path: Option<String>,
    max_depth: Option<usize>,
) -> Result<SpaceLensReport, String> {
    let root = root_path
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into())));
    let depth = max_depth.unwrap_or(2).clamp(1, 3);

    tauri::async_runtime::spawn_blocking(move || scan_space_lens(&root, depth))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn trash_space_item(app: AppHandle, path: String) -> Result<String, String> {
    let cfg = load_config();
    let pb = PathBuf::from(&path);

    let msg = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let canonical =
            move_to_trash_safely(&pb, &cfg.whitelist_paths).map_err(|e| e.to_string())?;
        Ok(format!("Dipindahkan ke macOS Trash: {}", canonical.display()))
    })
    .await
    .map_err(|e| e.to_string())??;

    refresh_tray_title(&app);
    Ok(msg)
}

#[tauri::command]
pub fn get_config_cmd() -> AppConfig {
    load_config()
}

#[tauri::command]
pub fn save_config_cmd(app: AppHandle, config: AppConfig) -> Result<AppConfig, String> {
    save_config(&config).map_err(|e| e.to_string())?;
    refresh_tray_title(&app);
    Ok(config)
}

#[tauri::command]
pub fn add_whitelist_cmd(path: String) -> Result<AppConfig, String> {
    add_whitelist_path(PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_whitelist_cmd(path: String) -> Result<AppConfig, String> {
    remove_whitelist_path(&PathBuf::from(path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_schedule_status_cmd() -> ScheduleStatus {
    get_schedule_status()
}

#[tauri::command]
pub fn set_schedule_cmd(schedule: ScheduleConfig) -> Result<ScheduleStatus, String> {
    apply_schedule(schedule).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_cleanup_history_cmd(limit: Option<usize>) -> Vec<HistoryEntry> {
    load_history(limit.unwrap_or(50))
}

#[tauri::command]
pub fn reveal_in_finder(path: String) -> Result<(), String> {
    let status = Command::new("/usr/bin/open")
        .args(["-R", "--", &path])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("Finder tidak dapat membuka path: {path}"));
    }
    Ok(())
}
