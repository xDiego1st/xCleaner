import { useCallback, useEffect, useState } from 'react';
import {
  FolderGit2,
  HardDrive,
  LayoutDashboard,
  Moon,
  PieChart,
  Settings,
  Sparkles,
  Sun,
} from 'lucide-react';
import { CleanSummaryModal } from './components/CleanSummaryModal';
import { LaravelView } from './components/LaravelView';
import { OverviewView } from './components/OverviewView';
import { SettingsView } from './components/SettingsView';
import { SmartCleanView } from './components/SmartCleanView';
import { SpaceLensView } from './components/SpaceLensView';
import { api, formatBytes } from './lib/tauri';
import type {
  AppConfig,
  CleanProgressEvent,
  CleanSummary,
  HistoryEntry,
  LaravelProjectSummary,
  RiskTier,
  ScanProgressEvent,
  ScanReport,
  ScheduleConfig,
  SpaceLensReport,
  SystemOverview,
} from './lib/types';

type NavTab = 'overview' | 'smart-clean' | 'laravel' | 'space-lens' | 'settings';

export function App() {
  const [activeTab, setActiveTab] = useState<NavTab>('overview');
  const [darkMode, setDarkMode] = useState<boolean>(() =>
    window.matchMedia('(prefers-color-scheme: dark)').matches
  );

  const [overview, setOverview] = useState<SystemOverview | null>(null);
  const [scanReport, setScanReport] = useState<ScanReport | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [activeTier, setActiveTier] = useState<RiskTier>('safe');
  const [laravelProjects, setLaravelProjects] = useState<LaravelProjectSummary[]>([]);
  const [spaceReport, setSpaceReport] = useState<SpaceLensReport | null>(null);
  const [history, setHistory] = useState<HistoryEntry[]>([]);

  const [scanning, setScanning] = useState(false);
  const [scanProgress, setScanProgress] = useState<ScanProgressEvent | null>(null);
  const [loadingLaravel, setLoadingLaravel] = useState(false);
  const [loadingSpace, setLoadingSpace] = useState(false);

  const [modalOpen, setModalOpen] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [cleanProgress, setCleanProgress] = useState<CleanProgressEvent | null>(null);
  const [cleanSummary, setCleanSummary] = useState<CleanSummary | null>(null);

  const [toast, setToast] = useState<string | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast(null), 4000);
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle('dark', darkMode);
  }, [darkMode]);

  const loadOverviewAndHistory = useCallback(async () => {
    try {
      const [ov, hist] = await Promise.all([
        api.getSystemOverview(),
        api.getCleanupHistory(50),
      ]);
      setOverview(ov);
      setHistory(hist);
    } catch (e) {
      showToast(`Gagal memuat status sistem: ${String(e)}`);
    }
  }, [showToast]);

  const loadLaravel = useCallback(async () => {
    setLoadingLaravel(true);
    try {
      const projs = await api.getLaravelProjects();
      setLaravelProjects(projs);
    } catch (e) {
      showToast(`Gagal memuat project Laravel: ${String(e)}`);
    } finally {
      setLoadingLaravel(false);
    }
  }, [showToast]);

  useEffect(() => {
    void loadOverviewAndHistory();
    void loadLaravel();

    let unlistenScan: (() => void) | undefined;
    let unlistenClean: (() => void) | undefined;
    let unlistenTray: (() => void) | undefined;

    void api.onScanProgress((evt) => setScanProgress(evt)).then((fn) => (unlistenScan = fn));
    void api.onCleanProgress((evt) => setCleanProgress(evt)).then((fn) => (unlistenClean = fn));
    void api
      .onTrayCleanDone((sum) => {
        showToast(
          `Quick Safe Clean selesai: membebaskan ${formatBytes(sum.total_freed_logical_bytes)}`
        );
        void loadOverviewAndHistory();
      })
      .then((fn) => (unlistenTray = fn));

    return () => {
      unlistenScan?.();
      unlistenClean?.();
      unlistenTray?.();
    };
  }, [loadLaravel, loadOverviewAndHistory, showToast]);

  const handleStartScan = async () => {
    setScanning(true);
    setScanProgress(null);
    try {
      const report = await api.runSmartScan();
      setScanReport(report);
      setLaravelProjects(report.laravel_projects);
      const defaults = new Set<string>(
        report.candidates
          .filter((c) => c.selected_by_default && c.action !== 'report_only')
          .map((c) => c.id)
      );
      setSelectedIds(defaults);
      showToast(
        `Scan selesai: ${formatBytes(report.totals.safe_logical_bytes)} aman dibersihkan (${report.totals.safe_count} item).`
      );
    } catch (e) {
      showToast(`Scan gagal: ${String(e)}`);
    } finally {
      setScanning(false);
      setScanProgress(null);
    }
  };

  const handleRunCleanup = async (dryRun: boolean, overrideIds?: string[]) => {
    if (!scanReport) return;
    const ids = overrideIds ?? Array.from(selectedIds);
    const hasPrivileged = scanReport.candidates.some(
      (c) => ids.includes(c.id) && c.risk === 'privileged'
    );

    setModalOpen(true);
    setCleaning(true);
    setCleanProgress(null);
    setCleanSummary(null);

    try {
      const summary = await api.executeSelectedCleanup(ids, dryRun, hasPrivileged);
      setCleanSummary(summary);
      if (!dryRun) {
        await loadOverviewAndHistory();
        const refreshed = await api.runSmartScan();
        setScanReport(refreshed);
        setLaravelProjects(refreshed.laravel_projects);
        setSelectedIds(
          new Set(
            refreshed.candidates
              .filter((c) => c.selected_by_default && c.action !== 'report_only')
              .map((c) => c.id)
          )
        );
      }
    } catch (e) {
      showToast(`Pembersihan gagal: ${String(e)}`);
      setModalOpen(false);
    } finally {
      setCleaning(false);
    }
  };

  const handleQuickSafeClean = async () => {
    if (!scanReport) return;
    const safeIds = scanReport.candidates
      .filter((c) => c.risk === 'safe' && c.action !== 'report_only')
      .map((c) => c.id);
    if (safeIds.length === 0) {
      showToast('Tidak ada item Tier 1 Aman untuk dibersihkan.');
      return;
    }
    await handleRunCleanup(false, safeIds);
  };

  const handleCleanSingleLaravel = async (projectPath: string) => {
    try {
      const sum = await api.cleanLaravelProject(projectPath, false);
      showToast(
        `Project dibersihkan: membebaskan ${formatBytes(sum.total_freed_logical_bytes)} (${sum.cleaned_count} item).`
      );
      await Promise.all([loadLaravel(), loadOverviewAndHistory()]);
    } catch (e) {
      showToast(`Gagal membersihkan project: ${String(e)}`);
    }
  };

  const handleScanSpace = async (path: string) => {
    setLoadingSpace(true);
    try {
      const rep = await api.scanSpaceLens(path, 2);
      setSpaceReport(rep);
    } catch (e) {
      showToast(`Space Lens gagal: ${String(e)}`);
    } finally {
      setLoadingSpace(false);
    }
  };

  const handleTrashSpaceItem = async (path: string) => {
    try {
      const msg = await api.trashSpaceItem(path);
      showToast(msg);
      if (spaceReport) {
        await handleScanSpace(spaceReport.root_path);
      }
      await loadOverviewAndHistory();
    } catch (e) {
      showToast(`Ditolak oleh Safety Guard: ${String(e)}`);
    }
  };

  const handleToggleId = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleSelectAllInTier = (tier: RiskTier, checked: boolean) => {
    if (!scanReport) return;
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const c of scanReport.candidates) {
        if (c.risk === tier && c.action !== 'report_only') {
          if (checked) next.add(c.id);
          else next.delete(c.id);
        }
      }
      return next;
    });
  };

  const handleWhitelist = async (path: string) => {
    try {
      await api.addWhitelist(path);
      showToast(`Ditambahkan ke Whitelist permanen: ${path}`);
      await loadOverviewAndHistory();
      if (scanReport) {
        await handleStartScan();
      }
    } catch (e) {
      showToast(`Gagal menyimpan whitelist: ${String(e)}`);
    }
  };

  const handleRemoveWhitelist = async (path: string) => {
    try {
      await api.removeWhitelist(path);
      showToast(`Dihapus dari Whitelist: ${path}`);
      await loadOverviewAndHistory();
    } catch (e) {
      showToast(`Gagal menghapus whitelist: ${String(e)}`);
    }
  };

  const handleSaveConfig = async (cfg: AppConfig) => {
    try {
      await api.saveConfig(cfg);
      showToast('Pengaturan disimpan.');
      await loadOverviewAndHistory();
    } catch (e) {
      showToast(`Gagal menyimpan pengaturan: ${String(e)}`);
    }
  };

  const handleSaveSchedule = async (sched: ScheduleConfig) => {
    try {
      const st = await api.setSchedule(sched);
      showToast(
        st.loaded_in_launchd
          ? 'Jadwal launchd Safe Auto-Clean berhasil diaktifkan.'
          : 'Jadwal launchd dinonaktifkan.'
      );
      await loadOverviewAndHistory();
    } catch (e) {
      showToast(`Gagal mengatur launchd: ${String(e)}`);
    }
  };

  const handleReveal = (path: string) => {
    void api.revealInFinder(path).catch((e) => showToast(`Gagal membuka Finder: ${String(e)}`));
  };

  return (
    <div className="flex h-screen w-screen overflow-hidden">
      {/* macOS Sidebar */}
      <aside className="flex w-56 shrink-0 flex-col border-r border-slate-200/80 bg-[#eceef2]/90 dark:border-white/[0.07] dark:bg-[#161920]">
        {/* Native macOS Traffic-Light Drag Region */}
        <div
          data-tauri-drag-region
          className="flex h-12 items-end justify-between px-4 pb-1.5 pt-6"
        >
          <div className="flex items-center gap-2">
            <div className="flex h-6 w-6 items-center justify-center rounded-md bg-gradient-to-br from-slate-900 to-cyan-600 text-white shadow-sm">
              <Sparkles className="h-3.5 w-3.5" />
            </div>
            <span className="text-sm font-bold tracking-tight text-slate-900 dark:text-white">
              xCleaner
            </span>
          </div>
          <button
            type="button"
            onClick={() => setDarkMode((d) => !d)}
            title="Ganti Tema Light/Dark"
            className="rounded-md p-1 text-slate-500 hover:bg-black/5 dark:text-slate-400 dark:hover:bg-white/10"
          >
            {darkMode ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
          </button>
        </div>

        <nav className="mt-3 flex-1 space-y-0.5 px-2.5">
          <NavItem
            active={activeTab === 'overview'}
            onClick={() => setActiveTab('overview')}
            icon={<LayoutDashboard className="h-4 w-4" />}
            label="Overview"
          />
          <NavItem
            active={activeTab === 'smart-clean'}
            onClick={() => setActiveTab('smart-clean')}
            icon={<Sparkles className="h-4 w-4" />}
            label="Smart Clean"
            badge={
              scanReport && scanReport.totals.safe_count > 0
                ? formatBytes(scanReport.totals.safe_logical_bytes)
                : undefined
            }
          />
          <NavItem
            active={activeTab === 'laravel'}
            onClick={() => setActiveTab('laravel')}
            icon={<FolderGit2 className="h-4 w-4" />}
            label="Laravel & Herd"
            badge={laravelProjects.length > 0 ? String(laravelProjects.length) : undefined}
          />
          <NavItem
            active={activeTab === 'space-lens'}
            onClick={() => {
              setActiveTab('space-lens');
              if (!spaceReport && overview) {
                void handleScanSpace(overview.home_dir);
              }
            }}
            icon={<PieChart className="h-4 w-4" />}
            label="Space Lens"
          />
          <NavItem
            active={activeTab === 'settings'}
            onClick={() => setActiveTab('settings')}
            icon={<Settings className="h-4 w-4" />}
            label="Automasi & Aturan"
          />
        </nav>

        {/* Bottom Compact Disk Pill */}
        {overview && (
          <div className="m-2.5 rounded-lg border border-slate-200/80 bg-white/80 p-2.5 text-[11px] dark:border-white/[0.06] dark:bg-white/[0.04]">
            <div className="flex items-center justify-between text-slate-600 dark:text-slate-300">
              <span className="inline-flex items-center gap-1 font-medium">
                <HardDrive className="h-3 w-3 text-cyan-500" />
                Tersedia
              </span>
              <span className="font-semibold tabular-nums">
                {formatBytes(scanReport?.disk.available_bytes ?? overview.disk.available_bytes)}
              </span>
            </div>
            <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
              <div
                className="h-full bg-cyan-500"
                style={{
                  width: `${Math.min(100, scanReport?.disk.capacity_percent ?? overview.disk.capacity_percent)}%`,
                }}
              />
            </div>
          </div>
        )}
      </aside>

      {/* Main Content Area */}
      <main className="relative flex flex-1 flex-col overflow-hidden">
        <div data-tauri-drag-region className="h-8 shrink-0" />
        <div className="flex-1 overflow-y-auto px-6 pb-6">
          {activeTab === 'overview' && (
            <OverviewView
              overview={overview}
              scanReport={scanReport}
              scanning={scanning}
              scanProgress={scanProgress}
              onStartScan={handleStartScan}
              onOpenSmartClean={(tier) => {
                if (tier) setActiveTier(tier);
                setActiveTab('smart-clean');
              }}
              onQuickSafeClean={handleQuickSafeClean}
              onOpenLaravel={() => setActiveTab('laravel')}
              onRefreshOverview={loadOverviewAndHistory}
            />
          )}

          {activeTab === 'smart-clean' && (
            <SmartCleanView
              report={scanReport}
              selectedIds={selectedIds}
              activeTier={activeTier}
              onChangeTier={setActiveTier}
              onToggleId={handleToggleId}
              onSelectAllInTier={handleSelectAllInTier}
              onStartScan={handleStartScan}
              onReveal={handleReveal}
              onWhitelist={handleWhitelist}
              onRunCleanup={(dryRun) => void handleRunCleanup(dryRun)}
              scanning={scanning}
            />
          )}

          {activeTab === 'laravel' && (
            <LaravelView
              projects={laravelProjects}
              loading={loadingLaravel}
              onRefresh={() => void loadLaravel()}
              onCleanProject={handleCleanSingleLaravel}
              onReveal={handleReveal}
            />
          )}

          {activeTab === 'space-lens' && (
            <SpaceLensView
              report={spaceReport}
              loading={loadingSpace}
              homeDir={overview?.home_dir ?? '/'}
              onScanPath={(p) => void handleScanSpace(p)}
              onReveal={handleReveal}
              onTrashItem={handleTrashSpaceItem}
            />
          )}

          {activeTab === 'settings' && overview && (
            <SettingsView
              config={overview.config}
              schedule={overview.schedule}
              history={history}
              onSaveConfig={handleSaveConfig}
              onSaveSchedule={handleSaveSchedule}
              onRemoveWhitelist={handleRemoveWhitelist}
              onAddWhitelist={handleWhitelist}
            />
          )}
        </div>

        {toast && (
          <div className="pointer-events-none fixed bottom-5 right-5 z-40 rounded-lg border border-slate-700 bg-slate-900/95 px-3.5 py-2 text-xs font-medium text-white shadow-lg dark:border-white/15 dark:bg-slate-800">
            {toast}
          </div>
        )}
      </main>

      <CleanSummaryModal
        open={modalOpen}
        running={cleaning}
        progress={cleanProgress}
        summary={cleanSummary}
        onClose={() => setModalOpen(false)}
        onExecuteAfterDryRun={() => void handleRunCleanup(false)}
      />
    </div>
  );
}

function NavItem({
  active,
  onClick,
  icon,
  label,
  badge,
}: {
  active: boolean;
  onClick: () => void;
  icon: React.ReactNode;
  label: string;
  badge?: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-xs font-medium transition ${
        active
          ? 'bg-cyan-600/12 text-cyan-700 dark:bg-cyan-500/15 dark:text-cyan-300'
          : 'text-slate-600 hover:bg-black/5 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-white/[0.05] dark:hover:text-slate-100'
      }`}
    >
      <span className="flex items-center gap-2.5">
        {icon}
        {label}
      </span>
      {badge && (
        <span className="rounded bg-slate-200/80 px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-slate-700 dark:bg-white/10 dark:text-slate-300">
          {badge}
        </span>
      )}
    </button>
  );
}

export default App;
