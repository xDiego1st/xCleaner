import { useState } from 'react';
import {
  Bell,
  Clock,
  History,
  Plus,
  Save,
  ShieldCheck,
  Trash2,
} from 'lucide-react';
import { formatBytes, formatDate } from '../lib/tauri';
import type {
  AppConfig,
  HistoryEntry,
  ScheduleConfig,
  ScheduleFrequency,
  ScheduleStatus,
} from '../lib/types';

interface SettingsViewProps {
  config: AppConfig;
  schedule: ScheduleStatus;
  history: HistoryEntry[];
  onSaveConfig: (cfg: AppConfig) => Promise<void>;
  onSaveSchedule: (sched: ScheduleConfig) => Promise<void>;
  onRemoveWhitelist: (path: string) => Promise<void>;
  onAddWhitelist: (path: string) => Promise<void>;
}

const WEEKDAYS = ['Minggu', 'Senin', 'Selasa', 'Rabu', 'Kamis', 'Jumat', 'Sabtu'];

export function SettingsView({
  config,
  schedule,
  history,
  onSaveConfig,
  onSaveSchedule,
  onRemoveWhitelist,
  onAddWhitelist,
}: SettingsViewProps) {
  const [draft, setDraft] = useState<AppConfig>(config);
  const [schedDraft, setSchedDraft] = useState<ScheduleConfig>(schedule.config);
  const [newRoot, setNewRoot] = useState('');
  const [newWhitelist, setNewWhitelist] = useState('');
  const [saving, setSaving] = useState(false);

  const handleSaveGeneral = async () => {
    setSaving(true);
    try {
      await onSaveConfig(draft);
    } finally {
      setSaving(false);
    }
  };

  const handleSaveSchedule = async () => {
    setSaving(true);
    try {
      await onSaveSchedule(schedDraft);
    } finally {
      setSaving(false);
    }
  };

  const addCustomRoot = () => {
    const trimmed = newRoot.trim();
    if (!trimmed || draft.custom_project_roots.includes(trimmed)) return;
    setDraft({
      ...draft,
      custom_project_roots: [...draft.custom_project_roots, trimmed],
    });
    setNewRoot('');
  };

  const removeCustomRoot = (p: string) => {
    setDraft({
      ...draft,
      custom_project_roots: draft.custom_project_roots.filter((r) => r !== p),
    });
  };

  const handleAddWhitelist = async () => {
    const trimmed = newWhitelist.trim();
    if (!trimmed) return;
    await onAddWhitelist(trimmed);
    setNewWhitelist('');
  };

  return (
    <div className="space-y-5 pb-10">
      <div>
        <h1 className="text-xl font-semibold tracking-tight text-slate-900 dark:text-white">
          Automasi, Pengaturan & Riwayat Audit
        </h1>
        <p className="text-xs text-slate-500 dark:text-slate-400">
          Konfigurasi jadwal <code>launchd</code> Safe Auto-Clean, batas notifikasi disk tipis,
          folder scan kustom, dan daftar perlindungan permanen.
        </p>
      </div>

      {/* Scheduled Auto-Clean (launchd) */}
      <div className="rounded-xl border border-slate-200/90 bg-white p-5 dark:border-white/[0.08] dark:bg-[#181b22]">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Clock className="h-4 w-4 text-cyan-500" />
            <h2 className="text-sm font-semibold text-slate-900 dark:text-white">
              Safe Auto-Clean Terjadwal (macOS launchd)
            </h2>
          </div>

          <span
            className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
              schedule.loaded_in_launchd
                ? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-300'
                : 'bg-slate-100 text-slate-600 dark:bg-white/10 dark:text-slate-400'
            }`}
          >
            {schedule.loaded_in_launchd ? 'Aktif di launchd' : 'Nonaktif'}
          </span>
        </div>

        <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
          Menjalankan <code>xcleaner clean --safe --auto --notify</code> secara headless di latar
          belakang. Hanya menyentuh <strong>Tier 1 Aman</strong> (tidak pernah menghapus file Tier
          2 atau meminta password Admin).
        </p>

        <div className="mt-4 grid grid-cols-1 gap-4 sm:grid-cols-4">
          <label className="flex items-center gap-2 text-xs font-medium text-slate-800 dark:text-slate-200">
            <input
              type="checkbox"
              checked={schedDraft.enabled}
              onChange={(e) => setSchedDraft({ ...schedDraft, enabled: e.target.checked })}
              className="h-4 w-4 rounded border-slate-300 text-cyan-600"
            />
            Aktifkan Jadwal
          </label>

          <div>
            <label className="block text-[11px] text-slate-500 dark:text-slate-400">
              Frekuensi
            </label>
            <select
              value={schedDraft.frequency}
              onChange={(e) =>
                setSchedDraft({
                  ...schedDraft,
                  frequency: e.target.value as ScheduleFrequency,
                })
              }
              className="mt-1 w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs dark:border-white/10 dark:bg-[#111318]"
            >
              <option value="daily">Setiap Hari</option>
              <option value="weekly">Setiap Minggu</option>
            </select>
          </div>

          {schedDraft.frequency === 'weekly' && (
            <div>
              <label className="block text-[11px] text-slate-500 dark:text-slate-400">Hari</label>
              <select
                value={schedDraft.weekday}
                onChange={(e) =>
                  setSchedDraft({ ...schedDraft, weekday: Number(e.target.value) })
                }
                className="mt-1 w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs dark:border-white/10 dark:bg-[#111318]"
              >
                {WEEKDAYS.map((d, i) => (
                  <option key={d} value={i}>
                    {d}
                  </option>
                ))}
              </select>
            </div>
          )}

          <div className="flex items-end gap-2">
            <div className="flex-1">
              <label className="block text-[11px] text-slate-500 dark:text-slate-400">Jam</label>
              <input
                type="number"
                min={0}
                max={23}
                value={schedDraft.hour}
                onChange={(e) => setSchedDraft({ ...schedDraft, hour: Number(e.target.value) })}
                className="mt-1 w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs dark:border-white/10 dark:bg-[#111318]"
              />
            </div>
            <div className="flex-1">
              <label className="block text-[11px] text-slate-500 dark:text-slate-400">Menit</label>
              <input
                type="number"
                min={0}
                max={59}
                value={schedDraft.minute}
                onChange={(e) => setSchedDraft({ ...schedDraft, minute: Number(e.target.value) })}
                className="mt-1 w-full rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs dark:border-white/10 dark:bg-[#111318]"
              />
            </div>
          </div>
        </div>

        <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-slate-100 pt-3 text-[11px] text-slate-500 dark:border-white/[0.06] dark:text-slate-400">
          <div className="font-mono">
            CLI: {schedule.cli_path} ({schedule.cli_installed ? 'terpasang' : 'belum terpasang'})
          </div>
          <button
            type="button"
            disabled={saving}
            onClick={handleSaveSchedule}
            className="inline-flex items-center gap-1.5 rounded-lg bg-cyan-600 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-cyan-500 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5" />
            Terapkan Jadwal launchd
          </button>
        </div>
      </div>

      {/* Menu Bar, Alerts & Custom Roots */}
      <div className="rounded-xl border border-slate-200/90 bg-white p-5 dark:border-white/[0.08] dark:bg-[#181b22]">
        <div className="flex items-center gap-2">
          <Bell className="h-4 w-4 text-cyan-500" />
          <h2 className="text-sm font-semibold text-slate-900 dark:text-white">
            Menu Bar, Alert & Project Roots
          </h2>
        </div>

        <div className="mt-4 grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div>
            <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
              Batas Notifikasi Storage Tipis (GB)
            </label>
            <input
              type="number"
              min={3}
              max={100}
              step={1}
              value={draft.low_disk_alert_gb}
              onChange={(e) =>
                setDraft({ ...draft, low_disk_alert_gb: Number(e.target.value) || 12 })
              }
              className="mt-1 w-32 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs dark:border-white/10 dark:bg-[#111318]"
            />
          </div>

          <div>
            <label className="block text-xs font-medium text-slate-700 dark:text-slate-300">
              Batas Project Dormant (Hari idle untuk <code>node_modules</code>)
            </label>
            <input
              type="number"
              min={7}
              max={365}
              value={draft.dormant_project_days}
              onChange={(e) =>
                setDraft({ ...draft, dormant_project_days: Number(e.target.value) || 30 })
              }
              className="mt-1 w-32 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs dark:border-white/10 dark:bg-[#111318]"
            />
          </div>

          <label className="flex items-center gap-2 text-xs text-slate-700 dark:text-slate-300">
            <input
              type="checkbox"
              checked={draft.close_to_tray}
              onChange={(e) => setDraft({ ...draft, close_to_tray: e.target.checked })}
              className="h-4 w-4 rounded border-slate-300 text-cyan-600"
            />
            Sembunyikan ke macOS Menu Bar saat jendela ditutup
          </label>

          <label className="flex items-center gap-2 text-xs text-slate-700 dark:text-slate-300">
            <input
              type="checkbox"
              checked={draft.notifications_enabled}
              onChange={(e) => setDraft({ ...draft, notifications_enabled: e.target.checked })}
              className="h-4 w-4 rounded border-slate-300 text-cyan-600"
            />
            Aktifkan notifikasi macOS untuk alert disk tipis & auto-clean
          </label>
        </div>

        {/* Custom Project Roots */}
        <div className="mt-5 border-t border-slate-100 pt-4 dark:border-white/[0.06]">
          <div className="text-xs font-medium text-slate-700 dark:text-slate-300">
            Folder Project Tambahan (di luar <code>~/Herd</code>)
          </div>
          <div className="mt-2 flex gap-2">
            <input
              type="text"
              value={newRoot}
              onChange={(e) => setNewRoot(e.target.value)}
              placeholder="/Users/nama/Projects"
              className="flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs dark:border-white/10 dark:bg-[#111318]"
            />
            <button
              type="button"
              onClick={addCustomRoot}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium hover:bg-slate-50 dark:border-white/10 dark:hover:bg-white/5"
            >
              <Plus className="h-3.5 w-3.5" />
              Tambah
            </button>
          </div>
          {draft.custom_project_roots.length > 0 && (
            <div className="mt-2 flex flex-wrap gap-2">
              {draft.custom_project_roots.map((r) => (
                <span
                  key={r}
                  className="inline-flex items-center gap-1.5 rounded-md bg-slate-100 px-2 py-1 font-mono text-[11px] dark:bg-white/10"
                >
                  {r}
                  <button
                    type="button"
                    onClick={() => removeCustomRoot(r)}
                    className="text-slate-400 hover:text-rose-500"
                  >
                    ×
                  </button>
                </span>
              ))}
            </div>
          )}
        </div>

        <div className="mt-4 flex justify-end">
          <button
            type="button"
            disabled={saving}
            onClick={handleSaveGeneral}
            className="inline-flex items-center gap-1.5 rounded-lg bg-slate-900 px-3.5 py-1.5 text-xs font-semibold text-white hover:bg-slate-700 disabled:opacity-50 dark:bg-white dark:text-slate-900 dark:hover:bg-slate-200"
          >
            <Save className="h-3.5 w-3.5" />
            Simpan Pengaturan
          </button>
        </div>
      </div>

      {/* Permanent Whitelist */}
      <div className="rounded-xl border border-slate-200/90 bg-white p-5 dark:border-white/[0.08] dark:bg-[#181b22]">
        <div className="flex items-center gap-2">
          <ShieldCheck className="h-4 w-4 text-emerald-500" />
          <h2 className="text-sm font-semibold text-slate-900 dark:text-white">
            Daftar Whitelist Permanen ({config.whitelist_paths.length})
          </h2>
        </div>

        <div className="mt-3 flex gap-2">
          <input
            type="text"
            value={newWhitelist}
            onChange={(e) => setNewWhitelist(e.target.value)}
            placeholder="/Users/.../path-yang-selalu-dilindungi"
            className="flex-1 rounded-lg border border-slate-200 bg-white px-3 py-1.5 font-mono text-xs dark:border-white/10 dark:bg-[#111318]"
          />
          <button
            type="button"
            onClick={handleAddWhitelist}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium hover:bg-slate-50 dark:border-white/10 dark:hover:bg-white/5"
          >
            <Plus className="h-3.5 w-3.5" />
            Lindungi
          </button>
        </div>

        <div className="mt-3 space-y-1.5">
          {config.whitelist_paths.length === 0 ? (
            <p className="text-xs text-slate-400">
              Belum ada whitelist kustom (Immutable Safety Guard bawaan tetap selalu aktif).
            </p>
          ) : (
            config.whitelist_paths.map((wl) => (
              <div
                key={wl}
                className="flex items-center justify-between rounded-lg bg-slate-50 px-3 py-1.5 font-mono text-[11px] dark:bg-white/[0.03]"
              >
                <span className="truncate">{wl}</span>
                <button
                  type="button"
                  onClick={() => onRemoveWhitelist(wl)}
                  className="text-slate-400 hover:text-rose-500"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            ))
          )}
        </div>
      </div>

      {/* Audit History */}
      <div className="rounded-xl border border-slate-200/90 bg-white p-5 dark:border-white/[0.08] dark:bg-[#181b22]">
        <div className="flex items-center gap-2">
          <History className="h-4 w-4 text-cyan-500" />
          <h2 className="text-sm font-semibold text-slate-900 dark:text-white">
            Riwayat Pembersihan (Audit Log)
          </h2>
        </div>

        <div className="mt-3 overflow-x-auto">
          {history.length === 0 ? (
            <p className="text-xs text-slate-400">Belum ada riwayat eksekusi pembersihan.</p>
          ) : (
            <table className="w-full text-left text-xs">
              <thead className="border-b border-slate-100 text-[11px] text-slate-500 dark:border-white/[0.06] dark:text-slate-400">
                <tr>
                  <th className="py-2 pr-3">Waktu</th>
                  <th className="py-2 pr-3">Sumber</th>
                  <th className="py-2 pr-3 text-right">Item</th>
                  <th className="py-2 pr-3 text-right">Dibebaskan</th>
                  <th className="py-2">Kategori</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-white/[0.05]">
                {history.map((h) => (
                  <tr key={h.id}>
                    <td className="py-2 pr-3 tabular-nums text-slate-600 dark:text-slate-300">
                      {formatDate(h.timestamp)}
                    </td>
                    <td className="py-2 pr-3 font-mono text-[11px] text-slate-500">{h.source}</td>
                    <td className="py-2 pr-3 text-right tabular-nums">{h.cleaned_count}</td>
                    <td className="py-2 pr-3 text-right font-semibold tabular-nums text-emerald-600 dark:text-emerald-400">
                      {formatBytes(h.freed_logical_bytes)}
                    </td>
                    <td className="py-2 text-slate-500 dark:text-slate-400">
                      {h.categories.join(', ')}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
}
