import { CheckCircle2, Eye, Loader2, ShieldAlert, X } from 'lucide-react';
import { formatBytes } from '../lib/tauri';
import type { CleanProgressEvent, CleanSummary } from '../lib/types';

interface CleanSummaryModalProps {
  open: boolean;
  running: boolean;
  progress: CleanProgressEvent | null;
  summary: CleanSummary | null;
  onClose: () => void;
  onExecuteAfterDryRun?: () => void;
}

export function CleanSummaryModal({
  open,
  running,
  progress,
  summary,
  onClose,
  onExecuteAfterDryRun,
}: CleanSummaryModalProps) {
  if (!open) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 backdrop-blur-sm">
      <div className="w-full max-w-lg overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-2xl dark:border-white/10 dark:bg-[#181b22]">
        <div className="flex items-center justify-between border-b border-slate-100 px-5 py-3.5 dark:border-white/[0.06]">
          <div className="flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-white">
            {running ? (
              <Loader2 className="h-4 w-4 animate-spin text-cyan-500" />
            ) : summary?.dry_run ? (
              <Eye className="h-4 w-4 text-cyan-500" />
            ) : (
              <CheckCircle2 className="h-4 w-4 text-emerald-500" />
            )}
            <span>
              {running
                ? 'Menjalankan Pembersihan Aman...'
                : summary?.dry_run
                  ? 'Hasil Dry-Run Preview (0 File Berubah)'
                  : 'Pembersihan Selesai'}
            </span>
          </div>

          {!running && (
            <button
              type="button"
              onClick={onClose}
              className="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-white/10"
            >
              <X className="h-4 w-4" />
            </button>
          )}
        </div>

        <div className="p-5">
          {running && (
            <div className="space-y-3">
              <div className="text-xs text-slate-600 dark:text-slate-300">
                Memproses: <span className="font-mono">{progress?.current_item ?? '...'}</span>
              </div>
              <div className="h-2 w-full overflow-hidden rounded-full bg-slate-100 dark:bg-white/10">
                <div
                  className="h-full bg-cyan-500 transition-all duration-200"
                  style={{
                    width: progress
                      ? `${Math.max(8, (progress.completed / Math.max(1, progress.total)) * 100)}%`
                      : '15%',
                  }}
                />
              </div>
              <div className="flex justify-between text-[11px] text-slate-500 dark:text-slate-400">
                <span>
                  {progress?.completed ?? 0}/{progress?.total ?? 0} item
                </span>
                <span>{formatBytes(progress?.freed_bytes_so_far ?? 0)}</span>
              </div>
            </div>
          )}

          {!running && summary && (
            <div className="space-y-4">
              <div className="grid grid-cols-2 gap-3">
                <div className="rounded-xl bg-slate-50 p-3 dark:bg-white/[0.04]">
                  <div className="text-[11px] text-slate-500 dark:text-slate-400">
                    {summary.dry_run ? 'Estimasi Ruang Dibebaskan' : 'Ruang Dibebaskan (Logis)'}
                  </div>
                  <div className="mt-1 text-xl font-semibold tabular-nums text-emerald-600 dark:text-emerald-400">
                    {formatBytes(summary.total_freed_logical_bytes)}
                  </div>
                  <div className="text-[10px] text-slate-400">
                    {summary.cleaned_count} bersih · {summary.skipped_count} dilewati ·{' '}
                    {summary.failed_count} gagal
                  </div>
                </div>

                <div className="rounded-xl bg-slate-50 p-3 dark:bg-white/[0.04]">
                  <div className="text-[11px] text-slate-500 dark:text-slate-400">
                    APFS Tersedia Sekarang
                  </div>
                  <div className="mt-1 text-xl font-semibold tabular-nums text-slate-900 dark:text-white">
                    {formatBytes(summary.disk_after.available_bytes)}
                  </div>
                  <div className="text-[10px] text-slate-400">
                    Sebelum: {formatBytes(summary.disk_before.available_bytes)}
                  </div>
                </div>
              </div>

              {summary.failed_count > 0 && (
                <div className="rounded-lg border border-amber-500/30 bg-amber-50/70 p-3 text-xs text-amber-800 dark:bg-amber-950/30 dark:text-amber-300">
                  <div className="flex items-center gap-1.5 font-semibold">
                    <ShieldAlert className="h-4 w-4" />
                    Beberapa item tidak dapat diproses:
                  </div>
                  <ul className="mt-1.5 list-disc space-y-1 pl-4 text-[11px]">
                    {summary.results
                      .filter((r) => !r.success)
                      .slice(0, 5)
                      .map((r) => (
                        <li key={r.id}>
                          <span className="font-mono">{r.path}</span>: {r.message}
                        </li>
                      ))}
                  </ul>
                </div>
              )}

              <div className="max-h-48 overflow-y-auto rounded-lg border border-slate-100 divide-y divide-slate-100 text-[11px] dark:border-white/[0.06] dark:divide-white/[0.05]">
                {summary.results.slice(0, 25).map((r) => (
                  <div key={r.id} className="flex items-center justify-between gap-2 px-3 py-1.5">
                    <span className="truncate font-mono text-slate-700 dark:text-slate-300">
                      {r.path}
                    </span>
                    <span className="shrink-0 tabular-nums text-slate-500">
                      {r.skipped ? 'Dilewati' : formatBytes(r.freed_logical_bytes)}
                    </span>
                  </div>
                ))}
                {summary.results.length > 25 && (
                  <div className="px-3 py-1.5 text-center text-slate-400">
                    ...dan {summary.results.length - 25} item lainnya
                  </div>
                )}
              </div>

              <div className="flex justify-end gap-2 pt-1">
                <button
                  type="button"
                  onClick={onClose}
                  className="rounded-lg border border-slate-200 px-3.5 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 dark:border-white/10 dark:text-slate-200 dark:hover:bg-white/5"
                >
                  Tutup
                </button>
                {summary.dry_run && onExecuteAfterDryRun && summary.cleaned_count > 0 && (
                  <button
                    type="button"
                    onClick={onExecuteAfterDryRun}
                    className="rounded-lg bg-cyan-600 px-4 py-2 text-xs font-semibold text-white hover:bg-cyan-500"
                  >
                    Lanjutkan Bersihkan Sekarang
                  </button>
                )}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
