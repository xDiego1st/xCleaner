export type RiskTier = 'safe' | 'caution' | 'privileged';

export type CleanAction =
  | 'truncate_in_place'
  | 'delete_file'
  | 'delete_dir'
  | 'clean_dir_contents'
  | 'move_to_trash'
  | 'brew_cleanup'
  | 'privileged_truncate'
  | 'report_only';

export type CleanerCategory =
  | 'laravel_logs'
  | 'laravel_profiler'
  | 'herd_services'
  | 'app_updaters'
  | 'dev_tools'
  | 'macos_system'
  | 'heavy_dev';

export interface CandidateItem {
  id: string;
  category: CleanerCategory;
  group_label: string;
  display_name: string;
  path: string;
  logical_bytes: number;
  physical_bytes: number;
  file_count: number;
  modified_at: number | null;
  risk: RiskTier;
  action: CleanAction;
  reason: string;
  selected_by_default: boolean;
  safety_notes: string[];
  target_extensions?: string[] | null;
}

export interface LaravelProjectSummary {
  name: string;
  path: string;
  logs_bytes: number;
  logs_file_count: number;
  debugbar_bytes: number;
  debugbar_file_count: number;
  inertia_devtools_bytes: number;
  framework_bytes: number;
  storage_app_bytes: number;
  largest_log_name: string | null;
  largest_log_bytes: number;
  oldest_log_mtime: number | null;
  ambiguous_file_count: number;
}

export interface ServiceHealth {
  name: string;
  running: boolean;
  details: string;
}

export interface DiskStatus {
  mount_point: string;
  total_bytes: number;
  used_bytes: number;
  available_bytes: number;
  capacity_percent: number;
  local_snapshots: string[];
}

export interface TierTotals {
  safe_logical_bytes: number;
  safe_physical_bytes: number;
  safe_count: number;
  caution_logical_bytes: number;
  caution_physical_bytes: number;
  caution_count: number;
  privileged_logical_bytes: number;
  privileged_physical_bytes: number;
  privileged_count: number;
}

export interface ScanOptions {
  include_caution: boolean;
  include_privileged: boolean;
  include_heavy_dev: boolean;
  dormant_days: number;
}

export interface ScanReport {
  scanned_at: number;
  duration_ms: number;
  disk: DiskStatus;
  candidates: CandidateItem[];
  laravel_projects: LaravelProjectSummary[];
  services: ServiceHealth[];
  totals: TierTotals;
}

export interface ScanProgressEvent {
  stage: string;
  completed_stages: number;
  total_stages: number;
}

export interface CleanProgressEvent {
  current_item: string;
  completed: number;
  total: number;
  freed_bytes_so_far: number;
}

export interface CleanItemResult {
  id: string;
  path: string;
  action: CleanAction;
  success: boolean;
  skipped: boolean;
  freed_logical_bytes: number;
  freed_physical_bytes: number;
  message: string;
}

export interface CleanSummary {
  dry_run: boolean;
  executed_at: number;
  duration_ms: number;
  disk_before: DiskStatus;
  disk_after: DiskStatus;
  total_freed_logical_bytes: number;
  total_freed_physical_bytes: number;
  apfs_available_delta_bytes: number;
  cleaned_count: number;
  skipped_count: number;
  failed_count: number;
  results: CleanItemResult[];
}

export interface SpaceNode {
  name: string;
  path: string;
  is_dir: boolean;
  physical_bytes: number;
  logical_bytes: number;
  file_count: number;
  children: SpaceNode[];
}

export interface LargeFileEntry {
  name: string;
  path: string;
  physical_bytes: number;
  logical_bytes: number;
  modified_at: number | null;
}

export interface SpaceLensReport {
  root_path: string;
  scanned_at: number;
  duration_ms: number;
  total_physical_bytes: number;
  total_logical_bytes: number;
  tree: SpaceNode;
  large_files: LargeFileEntry[];
}

export interface HistoryEntry {
  id: string;
  timestamp: number;
  source: string;
  dry_run: boolean;
  cleaned_count: number;
  failed_count: number;
  freed_logical_bytes: number;
  freed_physical_bytes: number;
  apfs_available_delta_bytes: number;
  categories: string[];
}

export type ScheduleFrequency = 'daily' | 'weekly';

export interface ScheduleConfig {
  enabled: boolean;
  frequency: ScheduleFrequency;
  hour: number;
  minute: number;
  weekday: number;
}

export interface ScheduleStatus {
  config: ScheduleConfig;
  plist_path: string;
  plist_exists: boolean;
  loaded_in_launchd: boolean;
  cli_path: string;
  cli_installed: boolean;
}

export interface AppConfig {
  custom_project_roots: string[];
  whitelist_paths: string[];
  low_disk_alert_gb: number;
  dormant_project_days: number;
  close_to_tray: boolean;
  notifications_enabled: boolean;
  schedule: ScheduleConfig;
}

export interface SystemOverview {
  disk: DiskStatus;
  services: ServiceHealth[];
  lifetime_recovered_bytes: number;
  config: AppConfig;
  schedule: ScheduleStatus;
  laravel_project_count: number;
  home_dir: string;
}
