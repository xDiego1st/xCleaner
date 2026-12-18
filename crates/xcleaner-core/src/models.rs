use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum RiskTier {
    Safe,
    Caution,
    Privileged,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum CleanAction {
    TruncateInPlace,
    DeleteFile,
    DeleteDir,
    /// Removes files inside a directory (optionally filtered by extensions), preserving the directory itself and dotfiles like `.gitignore`.
    CleanDirContents,
    MoveToTrash,
    BrewCleanup,
    PrivilegedTruncate,
    ReportOnly,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum CleanerCategory {
    LaravelLogs,
    LaravelProfiler,
    HerdServices,
    AppUpdaters,
    DevTools,
    MacosSystem,
    HeavyDev,
}

impl CleanerCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::LaravelLogs => "Laravel Logs",
            Self::LaravelProfiler => "Laravel Debug & Profilers",
            Self::HerdServices => "Herd & Database Services",
            Self::AppUpdaters => "Orphaned App Updaters",
            Self::DevTools => "Dev Tools & Browser Caches",
            Self::MacosSystem => "macOS System & Homebrew",
            Self::HeavyDev => "Heavy Dev Artifacts (Opt-In)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateItem {
    pub id: String,
    pub category: CleanerCategory,
    pub group_label: String,
    pub display_name: String,
    pub path: PathBuf,
    pub logical_bytes: u64,
    pub physical_bytes: u64,
    pub file_count: u64,
    pub modified_at: Option<i64>,
    pub risk: RiskTier,
    pub action: CleanAction,
    pub reason: String,
    pub selected_by_default: bool,
    pub safety_notes: Vec<String>,
    /// Optional extension allowlist when action is `CleanDirContents` (e.g. `["json"]`, `["log", "dmp"]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_extensions: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaravelProjectSummary {
    pub name: String,
    pub path: PathBuf,
    pub logs_bytes: u64,
    pub logs_file_count: u64,
    pub debugbar_bytes: u64,
    pub debugbar_file_count: u64,
    pub inertia_devtools_bytes: u64,
    pub framework_bytes: u64,
    pub storage_app_bytes: u64,
    pub largest_log_name: Option<String>,
    pub largest_log_bytes: u64,
    pub oldest_log_mtime: Option<i64>,
    pub ambiguous_file_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceHealth {
    pub name: String,
    pub running: bool,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskStatus {
    pub mount_point: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub capacity_percent: f64,
    pub local_snapshots: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierTotals {
    pub safe_logical_bytes: u64,
    pub safe_physical_bytes: u64,
    pub safe_count: usize,
    pub caution_logical_bytes: u64,
    pub caution_physical_bytes: u64,
    pub caution_count: usize,
    pub privileged_logical_bytes: u64,
    pub privileged_physical_bytes: u64,
    pub privileged_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanOptions {
    pub include_caution: bool,
    pub include_privileged: bool,
    pub include_heavy_dev: bool,
    pub dormant_days: u64,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            include_caution: true,
            include_privileged: true,
            include_heavy_dev: true,
            dormant_days: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    pub scanned_at: i64,
    pub duration_ms: u64,
    pub disk: DiskStatus,
    pub candidates: Vec<CandidateItem>,
    pub laravel_projects: Vec<LaravelProjectSummary>,
    pub services: Vec<ServiceHealth>,
    pub totals: TierTotals,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProgressEvent {
    pub stage: String,
    pub completed_stages: usize,
    pub total_stages: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanProgressEvent {
    pub current_item: String,
    pub completed: usize,
    pub total: usize,
    pub freed_bytes_so_far: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanItemResult {
    pub id: String,
    pub path: PathBuf,
    pub action: CleanAction,
    pub success: bool,
    pub skipped: bool,
    pub freed_logical_bytes: u64,
    pub freed_physical_bytes: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanSummary {
    pub dry_run: bool,
    pub executed_at: i64,
    pub duration_ms: u64,
    pub disk_before: DiskStatus,
    pub disk_after: DiskStatus,
    pub total_freed_logical_bytes: u64,
    pub total_freed_physical_bytes: u64,
    pub apfs_available_delta_bytes: i64,
    pub cleaned_count: usize,
    pub skipped_count: usize,
    pub failed_count: usize,
    pub results: Vec<CleanItemResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceNode {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub physical_bytes: u64,
    pub logical_bytes: u64,
    pub file_count: u64,
    pub children: Vec<SpaceNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LargeFileEntry {
    pub name: String,
    pub path: PathBuf,
    pub physical_bytes: u64,
    pub logical_bytes: u64,
    pub modified_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceLensReport {
    pub root_path: PathBuf,
    pub scanned_at: i64,
    pub duration_ms: u64,
    pub total_physical_bytes: u64,
    pub total_logical_bytes: u64,
    pub tree: SpaceNode,
    pub large_files: Vec<LargeFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp: i64,
    pub source: String,
    pub dry_run: bool,
    pub cleaned_count: usize,
    pub failed_count: usize,
    pub freed_logical_bytes: u64,
    pub freed_physical_bytes: u64,
    pub apfs_available_delta_bytes: i64,
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleFrequency {
    Daily,
    Weekly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleConfig {
    pub enabled: bool,
    pub frequency: ScheduleFrequency,
    pub hour: u8,
    pub minute: u8,
    /// 0 = Sunday .. 6 = Saturday (only used for Weekly)
    pub weekday: u8,
}

impl Default for ScheduleConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            frequency: ScheduleFrequency::Daily,
            hour: 3,
            minute: 0,
            weekday: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleStatus {
    pub config: ScheduleConfig,
    pub plist_path: PathBuf,
    pub plist_exists: bool,
    pub loaded_in_launchd: bool,
    pub cli_path: PathBuf,
    pub cli_installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub custom_project_roots: Vec<PathBuf>,
    pub whitelist_paths: Vec<PathBuf>,
    pub low_disk_alert_gb: f64,
    pub dormant_project_days: u64,
    pub close_to_tray: bool,
    pub notifications_enabled: bool,
    pub schedule: ScheduleConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            custom_project_roots: Vec::new(),
            whitelist_paths: Vec::new(),
            low_disk_alert_gb: 12.0,
            dormant_project_days: 30,
            close_to_tray: true,
            notifications_enabled: true,
            schedule: ScheduleConfig::default(),
        }
    }
}
