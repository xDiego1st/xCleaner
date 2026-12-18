import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppConfig,
  CleanProgressEvent,
  CleanSummary,
  HistoryEntry,
  LaravelProjectSummary,
  ScanOptions,
  ScanProgressEvent,
  ScanReport,
  ScheduleConfig,
  ScheduleStatus,
  SpaceLensReport,
  SystemOverview,
} from './types';

export const api = {
  getSystemOverview: () => invoke<SystemOverview>('get_system_overview'),
  runSmartScan: (options?: ScanOptions) => invoke<ScanReport>('run_smart_scan', { options }),
  executeSelectedCleanup: (
    selectedIds: string[],
    dryRun: boolean,
    allowPrivileged: boolean
  ) =>
    invoke<CleanSummary>('execute_selected_cleanup', {
      selectedIds,
      dryRun,
      allowPrivileged,
    }),
  getLaravelProjects: () => invoke<LaravelProjectSummary[]>('get_laravel_projects'),
  cleanLaravelProject: (projectPath: string, dryRun: boolean) =>
    invoke<CleanSummary>('clean_laravel_project', { projectPath, dryRun }),
  scanSpaceLens: (rootPath?: string, maxDepth = 2) =>
    invoke<SpaceLensReport>('scan_space_lens_cmd', { rootPath, maxDepth }),
  trashSpaceItem: (path: string) => invoke<string>('trash_space_item', { path }),
  getConfig: () => invoke<AppConfig>('get_config_cmd'),
  saveConfig: (config: AppConfig) => invoke<AppConfig>('save_config_cmd', { config }),
  addWhitelist: (path: string) => invoke<AppConfig>('add_whitelist_cmd', { path }),
  removeWhitelist: (path: string) => invoke<AppConfig>('remove_whitelist_cmd', { path }),
  getScheduleStatus: () => invoke<ScheduleStatus>('get_schedule_status_cmd'),
  setSchedule: (schedule: ScheduleConfig) =>
    invoke<ScheduleStatus>('set_schedule_cmd', { schedule }),
  getCleanupHistory: (limit = 50) => invoke<HistoryEntry[]>('get_cleanup_history_cmd', { limit }),
  revealInFinder: (path: string) => invoke<void>('reveal_in_finder', { path }),

  onScanProgress: (cb: (e: ScanProgressEvent) => void): Promise<UnlistenFn> =>
    listen<ScanProgressEvent>('scan-progress', (ev) => cb(ev.payload)),
  onCleanProgress: (cb: (e: CleanProgressEvent) => void): Promise<UnlistenFn> =>
    listen<CleanProgressEvent>('clean-progress', (ev) => cb(ev.payload)),
  onTrayCleanDone: (cb: (s: CleanSummary) => void): Promise<UnlistenFn> =>
    listen<CleanSummary>('tray-cleanup-completed', (ev) => cb(ev.payload)),
};

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return idx === 0 ? `${Math.round(val)} B` : `${val.toFixed(2)} ${units[idx]}`;
}

export function formatDate(epochSec: number | null | undefined): string {
  if (!epochSec) return '—';
  return new Date(epochSec * 1000).toLocaleString('id-ID', {
    day: '2-digit',
    month: 'short',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function actionLabel(action: string): string {
  switch (action) {
    case 'truncate_in_place':
      return 'Truncate';
    case 'delete_file':
      return 'Hapus File';
    case 'delete_dir':
      return 'Hapus Cache';
    case 'clean_dir_contents':
      return 'Bersihkan Isi';
    case 'move_to_trash':
      return 'Ke Trash';
    case 'brew_cleanup':
      return 'Brew Cleanup';
    case 'privileged_truncate':
      return 'Admin Truncate';
    case 'report_only':
      return 'Info Saja';
    default:
      return action;
  }
}
