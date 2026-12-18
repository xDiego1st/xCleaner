import { useState } from 'react';
import { FolderOpen, Loader2, RefreshCw, ShieldCheck, Trash2 } from 'lucide-react';
import { formatBytes } from '../lib/tauri';
import type { LaravelProjectSummary } from '../lib/types';

interface LaravelViewProps {
  projects: LaravelProjectSummary[];
  loading: boolean;
  onRefresh: () => void;
  onCleanProject: (projectPath: string) => Promise<void>;
  onReveal: (path: string) => void;
}

export function LaravelView({
  projects,
  loading,
  onRefresh,
  onCleanProject,
  onReveal,
}: LaravelViewProps) {
  const [busyPath, setBusyPath] = useState<string | null>(null);

  const totalLogs = projects.reduce((acc, p) => acc + p.logs_bytes, 0);
  const totalDebugbar = projects.reduce(
    (acc, p) => acc + p.debugbar_bytes + p.inertia_devtools_bytes,
    0
  );

  const handleClean = async (path: string) => {
    setBusyPath(path);
    try {
      await onCleanProject(path);
    } finally {
      setBusyPath(null);
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight text-slate-900 dark:text-white">
            Laravel & Herd Projects ({projects.length})
          </h1>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Total <code>storage/logs</code>: <strong>{formatBytes(totalLogs)}</strong> ·
            Debugbar/Inertia: <strong>{formatBytes(totalDebugbar)}</strong> ·{' '}
            <code>storage/app</code> & <code>vendor</code> dilindungi penuh.
          </p>
        </div>

        <button
          type="button"
          onClick={onRefresh}
          disabled={loading}
          className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-50 dark:border-white/10 dark:bg-white/[0.05] dark:text-slate-200"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
          Segarkan Project
        </button>
      </div>

      <div className="overflow-hidden rounded-xl border border-slate-200/90 bg-white dark:border-white/[0.08] dark:bg-[#181b22]">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-slate-100 bg-slate-50/80 text-[11px] font-semibold text-slate-500 dark:border-white/[0.06] dark:bg-white/[0.02] dark:text-slate-400">
              <tr>
                <th className="px-4 py-2.5">Project</th>
                <th className="px-3 py-2.5 text-right">storage/logs</th>
                <th className="px-3 py-2.5 text-right">Debugbar / Inertia</th>
                <th className="px-3 py-2.5 text-right">storage/app (Aman)</th>
                <th className="px-3 py-2.5">Log Terbesar</th>
                <th className="px-4 py-2.5 text-right">Aksi</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-white/[0.05]">
              {projects.map((p) => {
                const cleanable = p.logs_bytes + p.debugbar_bytes + p.inertia_devtools_bytes;
                const isBusy = busyPath === p.path;

                return (
                  <tr
                    key={p.path}
                    className="hover:bg-slate-50/80 dark:hover:bg-white/[0.02]"
                  >
                    <td className="px-4 py-2.5">
                      <div className="font-semibold text-slate-900 dark:text-slate-100">
                        {p.name}
                      </div>
                      <div className="truncate font-mono text-[10px] text-slate-400 max-w-[260px]">
                        {p.path}
                      </div>
                    </td>
                    <td className="px-3 py-2.5 text-right tabular-nums">
                      <div className="font-medium text-slate-800 dark:text-slate-200">
                        {formatBytes(p.logs_bytes)}
                      </div>
                      <div className="text-[10px] text-slate-400">
                        {p.logs_file_count} file
                        {p.ambiguous_file_count > 0 && (
                          <span className="ml-1 text-amber-600 dark:text-amber-400">
                            ({p.ambiguous_file_count} ambigu)
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="px-3 py-2.5 text-right tabular-nums text-slate-700 dark:text-slate-300">
                      {formatBytes(p.debugbar_bytes + p.inertia_devtools_bytes)}
                    </td>
                    <td className="px-3 py-2.5 text-right tabular-nums text-slate-500 dark:text-slate-400">
                      <span className="inline-flex items-center gap-1">
                        <ShieldCheck className="h-3 w-3 text-emerald-500" />
                        {formatBytes(p.storage_app_bytes)}
                      </span>
                    </td>
                    <td className="px-3 py-2.5 text-slate-600 dark:text-slate-300">
                      {p.largest_log_name ? (
                        <div>
                          <span className="font-mono text-[11px]">{p.largest_log_name}</span>
                          <span className="ml-1.5 text-[10px] text-slate-400">
                            ({formatBytes(p.largest_log_bytes)})
                          </span>
                        </div>
                      ) : (
                        <span className="text-slate-400">Bersih</span>
                      )}
                    </td>
                    <td className="px-4 py-2.5 text-right">
                      <div className="inline-flex items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() => onReveal(`${p.path}/storage/logs`)}
                          title="Buka storage/logs di Finder"
                          className="rounded p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
                        >
                          <FolderOpen className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          disabled={cleanable === 0 || isBusy}
                          onClick={() => handleClean(p.path)}
                          className="inline-flex items-center gap-1 rounded-md bg-cyan-600/10 px-2.5 py-1 text-[11px] font-medium text-cyan-700 hover:bg-cyan-600 hover:text-white disabled:opacity-35 dark:bg-cyan-500/15 dark:text-cyan-300 dark:hover:bg-cyan-600 dark:hover:text-white"
                        >
                          {isBusy ? (
                            <Loader2 className="h-3 w-3 animate-spin" />
                          ) : (
                            <Trash2 className="h-3 w-3" />
                          )}
                          Truncate
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}
