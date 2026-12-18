import { HardDrive, Layers } from 'lucide-react';
import { formatBytes } from '../lib/tauri';
import type { DiskStatus } from '../lib/types';

interface DiskGaugeProps {
  disk: DiskStatus;
  reclaimableSafeBytes?: number;
  lowDiskAlertGb?: number;
}

export function DiskGauge({
  disk,
  reclaimableSafeBytes = 0,
  lowDiskAlertGb = 12,
}: DiskGaugeProps) {
  const total = Math.max(disk.total_bytes, 1);
  const availGb = disk.available_bytes / (1024 * 1024 * 1024);
  const isCritical = availGb < Math.min(8, lowDiskAlertGb);
  const isWarning = !isCritical && availGb < lowDiskAlertGb;

  const reclaimPct = Math.min((reclaimableSafeBytes / total) * 100, 100);
  const netUsedPct = Math.max(
    0,
    Math.min(((disk.used_bytes - reclaimableSafeBytes) / total) * 100, 100 - reclaimPct)
  );
  const availPct = Math.max(0, 100 - netUsedPct - reclaimPct);

  const availColor = isCritical
    ? 'text-rose-600 dark:text-rose-400'
    : isWarning
      ? 'text-amber-600 dark:text-amber-400'
      : 'text-emerald-600 dark:text-emerald-400';

  return (
    <div className="rounded-xl border border-slate-200/90 bg-white p-5 shadow-sm dark:border-white/[0.08] dark:bg-[#181b22]">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="flex h-10 w-10 items-center justify-center rounded-lg bg-slate-100 text-slate-700 dark:bg-white/[0.07] dark:text-slate-200">
            <HardDrive className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
              Macintosh HD ({disk.mount_point})
            </h2>
            <p className="text-xs text-slate-500 dark:text-slate-400">
              {formatBytes(disk.used_bytes)} terpakai dari {formatBytes(disk.total_bytes)} (
              {disk.capacity_percent.toFixed(1)}%)
            </p>
          </div>
        </div>

        <div className="text-right">
          <div className={`text-xl font-semibold tabular-nums ${availColor}`}>
            {formatBytes(disk.available_bytes)}
          </div>
          <div className="text-xs text-slate-500 dark:text-slate-400">Ruang APFS tersedia</div>
        </div>
      </div>

      {/* Stacked APFS Bar */}
      <div className="mt-4 h-3 w-full overflow-hidden rounded-full bg-slate-100 dark:bg-white/[0.08] flex">
        <div
          className="h-full bg-slate-700 transition-all duration-500 dark:bg-slate-400"
          style={{ width: `${netUsedPct}%` }}
          title={`Terpakai: ${formatBytes(Math.max(0, disk.used_bytes - reclaimableSafeBytes))}`}
        />
        {reclaimableSafeBytes > 0 && (
          <div
            className="h-full bg-cyan-500 transition-all duration-500"
            style={{ width: `${Math.max(reclaimPct, 0.8)}%` }}
            title={`Dapat dibebaskan (Aman): ${formatBytes(reclaimableSafeBytes)}`}
          />
        )}
        <div
          className="h-full bg-transparent"
          style={{ width: `${availPct}%` }}
        />
      </div>

      <div className="mt-3 flex flex-wrap items-center justify-between gap-3 text-xs text-slate-500 dark:text-slate-400">
        <div className="flex flex-wrap items-center gap-4">
          <span className="inline-flex items-center gap-1.5">
            <span className="h-2 w-2 rounded-full bg-slate-700 dark:bg-slate-400" />
            Terpakai
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span className="h-2 w-2 rounded-full bg-cyan-500" />
            Aman dibersihkan: <strong className="font-medium text-slate-800 dark:text-slate-200">{formatBytes(reclaimableSafeBytes)}</strong>
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span className="h-2 w-2 rounded-full bg-slate-200 dark:bg-white/15" />
            Tersedia
          </span>
        </div>

        <span className="inline-flex items-center gap-1.5">
          <Layers className="h-3.5 w-3.5" />
          APFS Snapshots: {disk.local_snapshots.length}
        </span>
      </div>
    </div>
  );
}
