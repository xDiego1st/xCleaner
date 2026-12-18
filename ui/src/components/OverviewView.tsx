import {
  AlertTriangle,
  CheckCircle2,
  FolderGit2,
  Loader2,
  RefreshCw,
  ShieldCheck,
  ShieldAlert,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { DiskGauge } from './DiskGauge';
import { formatBytes } from '../lib/tauri';
import type { ScanProgressEvent, ScanReport, SystemOverview } from '../lib/types';

interface OverviewViewProps {
  overview: SystemOverview | null;
  scanReport: ScanReport | null;
  scanning: boolean;
  scanProgress: ScanProgressEvent | null;
  onStartScan: () => void;
  onOpenSmartClean: (tier?: 'safe' | 'caution' | 'privileged') => void;
  onQuickSafeClean: () => void;
  onOpenLaravel: () => void;
  onRefreshOverview: () => void;
}

export function OverviewView({
  overview,
  scanReport,
  scanning,
  scanProgress,
  onStartScan,
  onOpenSmartClean,
  onQuickSafeClean,
  onOpenLaravel,
  onRefreshOverview,
}: OverviewViewProps) {
  const disk = scanReport?.disk ?? overview?.disk;
  const services = scanReport?.services ?? overview?.services ?? [];
  const totals = scanReport?.totals;

  return (
    <div className="space-y-5">
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight text-slate-900 dark:text-white">
            Storage & Environment Overview
          </h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Audit aman untuk Laravel Herd, layanan database lokal, dan cache macOS.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onRefreshOverview}
            disabled={scanning}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-white/10 dark:bg-white/[0.05] dark:text-slate-200 dark:hover:bg-white/[0.08]"
          >
            <RefreshCw className="h-3.5 w-3.5" />
            Segarkan
          </button>

          <button
            type="button"
            onClick={onStartScan}
            disabled={scanning}
            className="inline-flex items-center gap-2 rounded-lg bg-cyan-600 px-4 py-2 text-xs font-semibold text-white shadow-sm hover:bg-cyan-500 disabled:opacity-60"
          >
            {scanning ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <Sparkles className="h-4 w-4" />
            )}
            {scanning ? 'Memindai...' : 'Smart Scan'}
          </button>
        </div>
      </div>

      {/* Live Scan Progress Banner */}
      {scanning && (
        <div className="rounded-xl border border-cyan-500/30 bg-cyan-50/70 p-4 dark:bg-cyan-950/30">
          <div className="flex items-center justify-between text-xs font-medium text-cyan-800 dark:text-cyan-200">
            <span className="flex items-center gap-2">
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
              {scanProgress?.stage ?? 'Memulai pemindaian paralel...'}
            </span>
            {scanProgress && (
              <span className="tabular-nums">
                {scanProgress.completed_stages}/{scanProgress.total_stages}
              </span>
            )}
          </div>
          <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-cyan-200/70 dark:bg-cyan-900/60">
            <div
              className="h-full bg-cyan-600 transition-all duration-300 dark:bg-cyan-400"
              style={{
                width: scanProgress
                  ? `${Math.max(10, (scanProgress.completed_stages / Math.max(1, scanProgress.total_stages)) * 100)}%`
                  : '15%',
              }}
            />
          </div>
        </div>
      )}

      {/* Disk Gauge */}
      {disk && (
        <DiskGauge
          disk={disk}
          reclaimableSafeBytes={totals?.safe_logical_bytes ?? 0}
          lowDiskAlertGb={overview?.config.low_disk_alert_gb ?? 12}
        />
      )}

      {/* Key Metrics */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <button
          type="button"
          onClick={() => onOpenSmartClean('safe')}
          className="group rounded-xl border border-slate-200/90 bg-white p-4 text-left transition hover:border-cyan-500/50 dark:border-white/[0.08] dark:bg-[#181b22]"
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-slate-500 dark:text-slate-400">
              Tier 1 — Aman Dibersihkan
            </span>
            <ShieldCheck className="h-4 w-4 text-emerald-500" />
          </div>
          <div className="mt-2 text-2xl font-semibold tabular-nums text-slate-900 dark:text-white">
            {totals ? formatBytes(totals.safe_logical_bytes) : '—'}
          </div>
          <div className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            {totals ? `${totals.safe_count} kandidat terverifikasi` : 'Jalankan Smart Scan'}
          </div>
        </button>

        <button
          type="button"
          onClick={() => onOpenSmartClean('caution')}
          className="group rounded-xl border border-slate-200/90 bg-white p-4 text-left transition hover:border-amber-500/50 dark:border-white/[0.08] dark:bg-[#181b22]"
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-slate-500 dark:text-slate-400">
              Tier 2 — Perlu Tinjauan
            </span>
            <AlertTriangle className="h-4 w-4 text-amber-500" />
          </div>
          <div className="mt-2 text-2xl font-semibold tabular-nums text-slate-900 dark:text-white">
            {totals ? formatBytes(totals.caution_logical_bytes) : '—'}
          </div>
          <div className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            {totals ? `${totals.caution_count} item opt-in & info` : 'Dormant artifacts & caches'}
          </div>
        </button>

        <button
          type="button"
          onClick={() => onOpenSmartClean('privileged')}
          className="group rounded-xl border border-slate-200/90 bg-white p-4 text-left transition hover:border-indigo-500/50 dark:border-white/[0.08] dark:bg-[#181b22]"
        >
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-slate-500 dark:text-slate-400">
              Tier 3 — Log Milik Root
            </span>
            <ShieldAlert className="h-4 w-4 text-indigo-500" />
          </div>
          <div className="mt-2 text-2xl font-semibold tabular-nums text-slate-900 dark:text-white">
            {totals ? formatBytes(totals.privileged_logical_bytes) : '—'}
          </div>
          <div className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            {totals
              ? `${totals.privileged_count} log (opt-in Admin Prompt)`
              : 'Herd Nginx & log sistem root'}
          </div>
        </button>
      </div>

      {/* Quick Action Bar if Safe items exist */}
      {totals && totals.safe_count > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-emerald-500/25 bg-emerald-50/70 px-4 py-3 dark:bg-emerald-950/25">
          <div className="text-sm text-emerald-900 dark:text-emerald-200">
            Ditemukan <strong>{formatBytes(totals.safe_logical_bytes)}</strong> ({totals.safe_count}{' '}
            item) log & cache 100% aman untuk dibersihkan sekarang.
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => onOpenSmartClean('safe')}
              className="rounded-lg border border-emerald-600/30 bg-white px-3 py-1.5 text-xs font-medium text-emerald-800 hover:bg-emerald-50 dark:bg-transparent dark:text-emerald-200 dark:hover:bg-emerald-900/40"
            >
              Tinjau Daftar
            </button>
            <button
              type="button"
              onClick={onQuickSafeClean}
              className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-emerald-500"
            >
              <Trash2 className="h-3.5 w-3.5" />
              Quick Safe Clean
            </button>
          </div>
        </div>
      )}

      {/* Services & Environment Summary */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
        <div className="rounded-xl border border-slate-200/90 bg-white p-4 dark:border-white/[0.08] dark:bg-[#181b22] lg:col-span-2">
          <div className="mb-3 flex items-center justify-between">
            <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
              Kesehatan Layanan Laravel Herd & Database
            </h3>
            <span className="text-xs text-slate-500 dark:text-slate-400">
              {services.filter((s) => s.running).length}/{services.length} aktif
            </span>
          </div>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {services.map((svc) => (
              <div
                key={svc.name}
                className="flex items-center justify-between rounded-lg border border-slate-100 bg-slate-50/70 px-3 py-2 dark:border-white/[0.05] dark:bg-white/[0.02]"
              >
                <div>
                  <div className="text-xs font-medium text-slate-800 dark:text-slate-200">
                    {svc.name}
                  </div>
                  <div className="text-[11px] text-slate-500 dark:text-slate-400">
                    {svc.details}
                  </div>
                </div>
                <span
                  className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium ${
                    svc.running
                      ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-300'
                      : 'bg-slate-200 text-slate-600 dark:bg-white/10 dark:text-slate-400'
                  }`}
                >
                  <span
                    className={`h-1.5 w-1.5 rounded-full ${
                      svc.running ? 'bg-emerald-500' : 'bg-slate-400'
                    }`}
                  />
                  {svc.running ? 'Aktif' : 'Off'}
                </span>
              </div>
            ))}
          </div>
        </div>

        <div className="flex flex-col justify-between rounded-xl border border-slate-200/90 bg-white p-4 dark:border-white/[0.08] dark:bg-[#181b22]">
          <div>
            <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
              Ringkasan Lingkungan
            </h3>
            <div className="mt-3 space-y-3 text-xs">
              <div className="flex items-center justify-between">
                <span className="text-slate-500 dark:text-slate-400">Project Laravel Terdeteksi</span>
                <button
                  type="button"
                  onClick={onOpenLaravel}
                  className="inline-flex items-center gap-1 font-semibold text-cyan-600 hover:underline dark:text-cyan-400"
                >
                  <FolderGit2 className="h-3.5 w-3.5" />
                  {scanReport?.laravel_projects.length ?? overview?.laravel_project_count ?? 0}{' '}
                  project
                </button>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-slate-500 dark:text-slate-400">Total Ruang Dipulihkan</span>
                <span className="font-semibold tabular-nums text-emerald-600 dark:text-emerald-400">
                  {formatBytes(overview?.lifetime_recovered_bytes ?? 0)}
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-slate-500 dark:text-slate-400">Auto-Clean (launchd)</span>
                <span className="font-medium text-slate-800 dark:text-slate-200">
                  {overview?.schedule.loaded_in_launchd ? 'Aktif' : 'Nonaktif'}
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-slate-500 dark:text-slate-400">Batas Alert Disk Tipis</span>
                <span className="font-medium text-slate-800 dark:text-slate-200">
                  &lt; {overview?.config.low_disk_alert_gb ?? 12} GB
                </span>
              </div>
            </div>
          </div>

          <div className="mt-4 flex items-center gap-2 rounded-lg bg-slate-50 p-2.5 text-[11px] text-slate-600 dark:bg-white/[0.04] dark:text-slate-400">
            <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-500" />
            <span>
              Hardcoded Safety Guard aktif melindungi <code>.env</code>, <code>storage/app</code>,{' '}
              <code>vendor</code>, DB, SSH, dan config Herd.
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
