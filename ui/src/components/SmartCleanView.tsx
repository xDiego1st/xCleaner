import { useMemo, useState } from 'react';
import {
  Eye,
  FolderOpen,
  Search,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { actionLabel, formatBytes, formatDate } from '../lib/tauri';
import type { CandidateItem, RiskTier, ScanReport } from '../lib/types';

interface SmartCleanViewProps {
  report: ScanReport | null;
  selectedIds: Set<string>;
  activeTier: RiskTier;
  onChangeTier: (tier: RiskTier) => void;
  onToggleId: (id: string) => void;
  onSelectAllInTier: (tier: RiskTier, checked: boolean) => void;
  onStartScan: () => void;
  onReveal: (path: string) => void;
  onWhitelist: (path: string) => void;
  onRunCleanup: (dryRun: boolean) => void;
  scanning: boolean;
}

export function SmartCleanView({
  report,
  selectedIds,
  activeTier,
  onChangeTier,
  onToggleId,
  onSelectAllInTier,
  onStartScan,
  onReveal,
  onWhitelist,
  onRunCleanup,
  scanning,
}: SmartCleanViewProps) {
  const [query, setQuery] = useState('');

  const filtered = useMemo(() => {
    if (!report) return [];
    const q = query.trim().toLowerCase();
    return report.candidates.filter((c) => {
      if (c.risk !== activeTier) return false;
      if (!q) return true;
      return (
        c.display_name.toLowerCase().includes(q) ||
        c.group_label.toLowerCase().includes(q) ||
        c.path.toLowerCase().includes(q) ||
        c.reason.toLowerCase().includes(q)
      );
    });
  }, [report, activeTier, query]);

  const grouped = useMemo(() => {
    const map = new Map<string, CandidateItem[]>();
    for (const item of filtered) {
      const list = map.get(item.group_label) ?? [];
      list.push(item);
      map.set(item.group_label, list);
    }
    return Array.from(map.entries());
  }, [filtered]);

  const selectedItems = useMemo(() => {
    if (!report) return [];
    return report.candidates.filter(
      (c) => selectedIds.has(c.id) && c.action !== 'report_only'
    );
  }, [report, selectedIds]);

  const selectedLogical = selectedItems.reduce((acc, i) => acc + i.logical_bytes, 0);
  const selectedPrivilegedCount = selectedItems.filter((i) => i.risk === 'privileged').length;

  if (!report) {
    return (
      <div className="flex h-[70vh] flex-col items-center justify-center rounded-xl border border-dashed border-slate-300 bg-white/60 p-8 text-center dark:border-white/10 dark:bg-[#181b22]/60">
        <Sparkles className="h-10 w-10 text-cyan-500" />
        <h2 className="mt-3 text-base font-semibold text-slate-900 dark:text-white">
          Belum Ada Hasil Pemindaian
        </h2>
        <p className="mt-1 max-w-md text-xs text-slate-500 dark:text-slate-400">
          Jalankan Smart Scan untuk mengaudit seluruh log project Laravel, layanan Herd/DB,
          sisa installer updater, dan cache aman secara read-only.
        </p>
        <button
          type="button"
          onClick={onStartScan}
          disabled={scanning}
          className="mt-4 inline-flex items-center gap-2 rounded-lg bg-cyan-600 px-4 py-2 text-xs font-semibold text-white hover:bg-cyan-500 disabled:opacity-50"
        >
          <Sparkles className="h-4 w-4" />
          Mulai Smart Scan
        </button>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col gap-4">
      {/* Header + Tier Tabs */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight text-slate-900 dark:text-white">
            Smart Clean
          </h1>
          <p className="text-xs text-slate-500 dark:text-slate-400">
            Scan selesai dalam {(report.duration_ms / 1000).toFixed(2)} detik — pilih item lalu
            uji dengan Dry-Run atau bersihkan langsung.
          </p>
        </div>

        <div className="relative w-64">
          <Search className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5 text-slate-400" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Cari project, file, atau path..."
            className="w-full rounded-lg border border-slate-200 bg-white py-1.5 pl-8 pr-3 text-xs text-slate-800 outline-none focus:border-cyan-500 dark:border-white/10 dark:bg-[#181b22] dark:text-slate-200"
          />
        </div>
      </div>

      {/* Tier Switcher */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex rounded-lg border border-slate-200 bg-slate-100/80 p-1 dark:border-white/10 dark:bg-white/[0.04]">
          <TierTab
            active={activeTier === 'safe'}
            onClick={() => onChangeTier('safe')}
            icon={<ShieldCheck className="h-3.5 w-3.5 text-emerald-500" />}
            label="Aman (Tier 1)"
            count={report.totals.safe_count}
            size={report.totals.safe_logical_bytes}
          />
          <TierTab
            active={activeTier === 'caution'}
            onClick={() => onChangeTier('caution')}
            icon={<Shield className="h-3.5 w-3.5 text-amber-500" />}
            label="Tinjauan (Tier 2)"
            count={report.totals.caution_count}
            size={report.totals.caution_logical_bytes}
          />
          <TierTab
            active={activeTier === 'privileged'}
            onClick={() => onChangeTier('privileged')}
            icon={<ShieldAlert className="h-3.5 w-3.5 text-indigo-500" />}
            label="Izin Admin (Tier 3)"
            count={report.totals.privileged_count}
            size={report.totals.privileged_logical_bytes}
          />
        </div>

        <div className="flex items-center gap-2 text-xs">
          <button
            type="button"
            onClick={() => onSelectAllInTier(activeTier, true)}
            className="text-cyan-600 hover:underline dark:text-cyan-400"
          >
            Pilih semua yang dapat dibersihkan
          </button>
          <span className="text-slate-300 dark:text-slate-600">·</span>
          <button
            type="button"
            onClick={() => onSelectAllInTier(activeTier, false)}
            className="text-slate-500 hover:underline dark:text-slate-400"
          >
            Batal pilih tier ini
          </button>
        </div>
      </div>

      {/* Candidate Groups List */}
      <div className="flex-1 space-y-3 overflow-y-auto pr-1 pb-24">
        {grouped.length === 0 ? (
          <div className="rounded-xl border border-slate-200/80 bg-white p-8 text-center text-sm text-slate-500 dark:border-white/[0.08] dark:bg-[#181b22] dark:text-slate-400">
            Tidak ada kandidat pada tier ini.
          </div>
        ) : (
          grouped.map(([group, items]) => {
            const groupSize = items.reduce((a, b) => a + b.logical_bytes, 0);
            return (
              <div
                key={group}
                className="overflow-hidden rounded-xl border border-slate-200/90 bg-white dark:border-white/[0.08] dark:bg-[#181b22]"
              >
                <div className="flex items-center justify-between border-b border-slate-100 bg-slate-50/70 px-4 py-2.5 dark:border-white/[0.06] dark:bg-white/[0.02]">
                  <span className="text-xs font-semibold text-slate-800 dark:text-slate-200">
                    {group}
                  </span>
                  <span className="text-xs font-medium tabular-nums text-slate-500 dark:text-slate-400">
                    {items.length} item · {formatBytes(groupSize)}
                  </span>
                </div>

                <div className="divide-y divide-slate-100 dark:divide-white/[0.05]">
                  {items.map((item) => {
                    const isReportOnly = item.action === 'report_only';
                    const checked = selectedIds.has(item.id) && !isReportOnly;

                    return (
                      <div
                        key={item.id}
                        className="flex items-start justify-between gap-3 px-4 py-2.5 transition hover:bg-slate-50/80 dark:hover:bg-white/[0.02]"
                      >
                        <div className="flex min-w-0 items-start gap-3">
                          <input
                            type="checkbox"
                            checked={checked}
                            disabled={isReportOnly}
                            onChange={() => onToggleId(item.id)}
                            className="mt-1 h-4 w-4 rounded border-slate-300 text-cyan-600 focus:ring-cyan-500 disabled:opacity-30 dark:border-slate-600 dark:bg-slate-800"
                          />
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="truncate text-xs font-medium text-slate-900 dark:text-slate-100">
                                {item.display_name}
                              </span>
                              <span
                                className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                                  item.action === 'privileged_truncate'
                                    ? 'bg-indigo-100 text-indigo-700 dark:bg-indigo-500/20 dark:text-indigo-300'
                                    : item.action === 'move_to_trash'
                                      ? 'bg-amber-100 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300'
                                      : item.action === 'report_only'
                                        ? 'bg-slate-100 text-slate-600 dark:bg-white/10 dark:text-slate-400'
                                        : 'bg-cyan-100 text-cyan-800 dark:bg-cyan-500/20 dark:text-cyan-300'
                                }`}
                              >
                                {actionLabel(item.action)}
                              </span>
                            </div>
                            <p className="mt-0.5 text-[11px] text-slate-500 dark:text-slate-400">
                              {item.reason}
                            </p>
                            <div className="mt-1 flex flex-wrap items-center gap-2 text-[10px] text-slate-400 dark:text-slate-500">
                              <span className="truncate font-mono max-w-[420px]" title={item.path}>
                                {item.path}
                              </span>
                              {item.modified_at && <span>· {formatDate(item.modified_at)}</span>}
                            </div>
                          </div>
                        </div>

                        <div className="flex shrink-0 items-center gap-2">
                          <div className="text-right">
                            <div className="text-xs font-semibold tabular-nums text-slate-800 dark:text-slate-200">
                              {formatBytes(item.logical_bytes)}
                            </div>
                            {item.file_count > 1 && (
                              <div className="text-[10px] text-slate-400">
                                {item.file_count} file
                              </div>
                            )}
                          </div>

                          <button
                            type="button"
                            onClick={() => onReveal(item.path)}
                            title="Tampilkan di Finder"
                            className="rounded p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-white/10 dark:hover:text-slate-200"
                          >
                            <FolderOpen className="h-3.5 w-3.5" />
                          </button>

                          <button
                            type="button"
                            onClick={() => onWhitelist(item.path)}
                            title="Lindungi permanen (Whitelist)"
                            className="rounded p-1.5 text-slate-400 hover:bg-slate-100 hover:text-emerald-600 dark:hover:bg-white/10 dark:hover:text-emerald-400"
                          >
                            <ShieldCheck className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            );
          })
        )}
      </div>

      {/* Sticky Action Bar */}
      <div className="sticky bottom-0 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-white/95 px-4 py-3 shadow-lg backdrop-blur dark:border-white/10 dark:bg-[#1a1e26]/95">
        <div className="text-xs">
          <span className="font-semibold text-slate-900 dark:text-white">
            {selectedItems.length} item dipilih
          </span>{' '}
          <span className="text-slate-500 dark:text-slate-400">
            ({formatBytes(selectedLogical)})
          </span>
          {selectedPrivilegedCount > 0 && (
            <span className="ml-2 rounded bg-indigo-100 px-1.5 py-0.5 text-[11px] font-medium text-indigo-700 dark:bg-indigo-500/20 dark:text-indigo-300">
              +{selectedPrivilegedCount} butuh dialog Admin macOS
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={selectedItems.length === 0}
            onClick={() => onRunCleanup(true)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:opacity-40 dark:border-white/10 dark:bg-white/[0.05] dark:text-slate-200"
          >
            <Eye className="h-3.5 w-3.5" />
            Dry-Run Preview
          </button>

          <button
            type="button"
            disabled={selectedItems.length === 0}
            onClick={() => onRunCleanup(false)}
            className="inline-flex items-center gap-1.5 rounded-lg bg-cyan-600 px-4 py-2 text-xs font-semibold text-white hover:bg-cyan-500 disabled:opacity-40"
          >
            <Trash2 className="h-3.5 w-3.5" />
            Bersihkan Sekarang
          </button>
        </div>
      </div>
    </div>
  );
}

function TierTab({
  active,
  onClick,
  icon,
  label,
  count,
  size,
}: {
  active: boolean;
  onClick: () => void;
  icon: React.ReactNode;
  label: string;
  count: number;
  size: number;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`inline-flex items-center gap-2 rounded-md px-3 py-1.5 text-xs font-medium transition ${
        active
          ? 'bg-white text-slate-900 shadow-sm dark:bg-[#232834] dark:text-white'
          : 'text-slate-600 hover:text-slate-900 dark:text-slate-400 dark:hover:text-slate-200'
      }`}
    >
      {icon}
      <span>{label}</span>
      <span className="rounded bg-slate-100 px-1.5 py-0.5 text-[10px] tabular-nums text-slate-600 dark:bg-white/10 dark:text-slate-300">
        {count} · {formatBytes(size)}
      </span>
    </button>
  );
}
