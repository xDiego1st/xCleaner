import { useState } from 'react';
import {
  ArrowLeft,
  File,
  Folder,
  FolderOpen,
  HardDrive,
  Loader2,
  RefreshCw,
  Trash2,
} from 'lucide-react';
import { formatBytes, formatDate } from '../lib/tauri';
import type { SpaceLensReport } from '../lib/types';

interface SpaceLensViewProps {
  report: SpaceLensReport | null;
  loading: boolean;
  homeDir: string;
  onScanPath: (path: string) => void;
  onReveal: (path: string) => void;
  onTrashItem: (path: string) => Promise<void>;
}

const BAR_COLORS = [
  'bg-cyan-500',
  'bg-indigo-500',
  'bg-emerald-500',
  'bg-amber-500',
  'bg-rose-500',
  'bg-sky-500',
  'bg-violet-500',
];

export function SpaceLensView({
  report,
  loading,
  homeDir,
  onScanPath,
  onReveal,
  onTrashItem,
}: SpaceLensViewProps) {
  const [trashingPath, setTrashingPath] = useState<string | null>(null);
  const [confirmPath, setConfirmPath] = useState<string | null>(null);

  const goParent = () => {
    if (!report) return;
    const parts = report.root_path.split('/').filter(Boolean);
    if (parts.length <= 1) return;
    parts.pop();
    onScanPath('/' + parts.join('/'));
  };

  const handleConfirmTrash = async (path: string) => {
    setTrashingPath(path);
    try {
      await onTrashItem(path);
    } finally {
      setTrashingPath(null);
      setConfirmPath(null);
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight text-slate-900 dark:text-white">
            Space Lens (APFS Physical Analyzer)
          </h1>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Analisis blok fisik APFS (<code>st_blocks × 512</code>) secara paralel untuk
            menemukan folder dan file terbesar di MacBook.
          </p>
        </div>

        <div className="flex items-center gap-2">
          {report && report.root_path !== '/' && (
            <button
              type="button"
              onClick={goParent}
              disabled={loading}
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-white/10 dark:bg-white/[0.05] dark:text-slate-200"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              Naik 1 Level
            </button>
          )}
          <button
            type="button"
            onClick={() => onScanPath(report?.root_path ?? homeDir)}
            disabled={loading}
            className="inline-flex items-center gap-1.5 rounded-lg bg-cyan-600 px-3.5 py-2 text-xs font-semibold text-white hover:bg-cyan-500 disabled:opacity-50"
          >
            {loading ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <RefreshCw className="h-3.5 w-3.5" />
            )}
            {report ? 'Pindai Ulang' : 'Pindai Home (~)'}
          </button>
        </div>
      </div>

      {/* Quick Roots */}
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <span className="text-slate-500 dark:text-slate-400">Pintasan:</span>
        {[
          { label: 'Home (~)', path: homeDir },
          { label: '~/Herd', path: `${homeDir}/Herd` },
          { label: '~/Library/Caches', path: `${homeDir}/Library/Caches` },
          { label: '~/Library/Application Support', path: `${homeDir}/Library/Application Support` },
          { label: '~/Downloads', path: `${homeDir}/Downloads` },
        ].map((q) => (
          <button
            key={q.path}
            type="button"
            onClick={() => onScanPath(q.path)}
            disabled={loading}
            className={`rounded-md border px-2.5 py-1 text-[11px] font-medium transition ${
              report?.root_path === q.path
                ? 'border-cyan-500 bg-cyan-50 text-cyan-700 dark:bg-cyan-500/15 dark:text-cyan-300'
                : 'border-slate-200 bg-white text-slate-600 hover:border-slate-300 dark:border-white/10 dark:bg-[#181b22] dark:text-slate-300'
            }`}
          >
            {q.label}
          </button>
        ))}
      </div>

      {!report && !loading && (
        <div className="flex h-64 flex-col items-center justify-center rounded-xl border border-dashed border-slate-300 bg-white/60 text-center dark:border-white/10 dark:bg-[#181b22]/60">
          <HardDrive className="h-9 w-9 text-cyan-500" />
          <p className="mt-2 text-sm font-medium text-slate-800 dark:text-slate-200">
            Klik "Pindai Home (~)" atau pilih pintasan folder di atas
          </p>
          <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            Tidak ada file yang dihapus otomatis; setiap pemindahan ke Trash melewati Safety Guard.
          </p>
        </div>
      )}

      {loading && (
        <div className="flex h-64 flex-col items-center justify-center rounded-xl border border-slate-200 bg-white dark:border-white/[0.08] dark:bg-[#181b22]">
          <Loader2 className="h-8 w-8 animate-spin text-cyan-500" />
          <p className="mt-3 text-xs font-medium text-slate-600 dark:text-slate-300">
            Menghitung ukuran blok fisik APFS secara paralel...
          </p>
        </div>
      )}

      {report && !loading && (
        <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
          {/* Directory Breakdown */}
          <div className="rounded-xl border border-slate-200/90 bg-white p-4 dark:border-white/[0.08] dark:bg-[#181b22] lg:col-span-2">
            <div className="mb-3 flex flex-wrap items-center justify-between gap-2 border-b border-slate-100 pb-2.5 dark:border-white/[0.06]">
              <div className="min-w-0">
                <div className="truncate font-mono text-xs font-semibold text-slate-900 dark:text-white">
                  {report.root_path}
                </div>
                <div className="text-[11px] text-slate-500 dark:text-slate-400">
                  Total APFS Fisik: <strong>{formatBytes(report.total_physical_bytes)}</strong> ·{' '}
                  {(report.duration_ms / 1000).toFixed(2)}s
                </div>
              </div>
            </div>

            <div className="space-y-2">
              {report.tree.children.map((node, idx) => {
                const pct =
                  report.total_physical_bytes > 0
                    ? (node.physical_bytes / report.total_physical_bytes) * 100
                    : 0;
                const barColor = BAR_COLORS[idx % BAR_COLORS.length];

                return (
                  <div
                    key={node.path}
                    className="group rounded-lg border border-slate-100 p-2.5 transition hover:border-slate-200 hover:bg-slate-50/70 dark:border-white/[0.05] dark:hover:border-white/15 dark:hover:bg-white/[0.02]"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <button
                        type="button"
                        disabled={!node.is_dir}
                        onClick={() => node.is_dir && onScanPath(node.path)}
                        className="flex min-w-0 items-center gap-2 text-left disabled:cursor-default"
                      >
                        {node.is_dir ? (
                          <Folder className="h-4 w-4 shrink-0 text-cyan-500" />
                        ) : (
                          <File className="h-4 w-4 shrink-0 text-slate-400" />
                        )}
                        <span className="truncate text-xs font-medium text-slate-900 group-hover:text-cyan-700 dark:text-slate-100 dark:group-hover:text-cyan-300">
                          {node.name}
                        </span>
                        <span className="shrink-0 text-[10px] text-slate-400">
                          ({node.file_count.toLocaleString('id-ID')} file)
                        </span>
                      </button>

                      <div className="flex shrink-0 items-center gap-2">
                        <span className="text-xs font-semibold tabular-nums text-slate-800 dark:text-slate-200">
                          {formatBytes(node.physical_bytes)}
                        </span>
                        <span className="w-10 text-right text-[10px] tabular-nums text-slate-400">
                          {pct.toFixed(1)}%
                        </span>
                        <button
                          type="button"
                          onClick={() => onReveal(node.path)}
                          title="Tampilkan di Finder"
                          className="rounded p-1 text-slate-400 hover:bg-slate-200/70 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                        </button>
                        {confirmPath === node.path ? (
                          <button
                            type="button"
                            disabled={trashingPath === node.path}
                            onClick={() => handleConfirmTrash(node.path)}
                            className="rounded bg-rose-600 px-2 py-0.5 text-[10px] font-semibold text-white hover:bg-rose-500"
                          >
                            {trashingPath === node.path ? '...' : 'Yakin Trash?'}
                          </button>
                        ) : (
                          <button
                            type="button"
                            onClick={() => setConfirmPath(node.path)}
                            title="Pindah ke macOS Trash"
                            className="rounded p-1 text-slate-400 hover:bg-rose-100 hover:text-rose-600 dark:hover:bg-rose-500/20 dark:hover:text-rose-400"
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        )}
                      </div>
                    </div>

                    <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-slate-100 dark:bg-white/[0.06]">
                      <div
                        className={`h-full rounded-full ${barColor}`}
                        style={{ width: `${Math.max(pct, 0.5)}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Top Large Files (>= 50 MB) */}
          <div className="rounded-xl border border-slate-200/90 bg-white p-4 dark:border-white/[0.08] dark:bg-[#181b22]">
            <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
              File Terbesar (&ge; 50 MB)
            </h3>
            <p className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
              {report.large_files.length} file ditemukan di direktori ini.
            </p>

            <div className="mt-3 max-h-[460px] space-y-2 overflow-y-auto pr-1">
              {report.large_files.length === 0 ? (
                <p className="text-xs text-slate-400">Tidak ada file &ge; 50 MB di sini.</p>
              ) : (
                report.large_files.map((lf) => (
                  <div
                    key={lf.path}
                    className="rounded-lg border border-slate-100 bg-slate-50/70 p-2.5 dark:border-white/[0.05] dark:bg-white/[0.02]"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <span className="truncate text-xs font-medium text-slate-800 dark:text-slate-200">
                        {lf.name}
                      </span>
                      <span className="shrink-0 text-xs font-semibold tabular-nums text-cyan-700 dark:text-cyan-400">
                        {formatBytes(lf.physical_bytes)}
                      </span>
                    </div>
                    <div
                      className="mt-0.5 truncate font-mono text-[10px] text-slate-400"
                      title={lf.path}
                    >
                      {lf.path}
                    </div>
                    <div className="mt-1.5 flex items-center justify-between text-[10px] text-slate-400">
                      <span>{formatDate(lf.modified_at)}</span>
                      <button
                        type="button"
                        onClick={() => onReveal(lf.path)}
                        className="font-medium text-cyan-600 hover:underline dark:text-cyan-400"
                      >
                        Reveal in Finder
                      </button>
                    </div>
                  </div>
                ))
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
