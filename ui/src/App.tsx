import { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { AlertTriangle, ShieldAlert } from "lucide-react";
import type {
  BootstrapPayload,
  EvaluatedTweak,
  ExecutionStepLog,
  NavSection,
  ProfileDefinition,
  ProfilePreview,
  TweakDefinition,
} from "./types/winforge";
import {
  applyTweaks,
  exportConfig,
  fetchBootstrap,
  importConfig,
  isTauriRuntime,
  previewProfile,
  refreshSystemProbe,
  rollbackAllActive,
  rollbackSnapshot,
} from "./lib/tauriBridge";
import { mergeLocaleDict, tr, type LocaleDict } from "./lib/i18n";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { DashboardView } from "./components/DashboardView";
import { AppHubView } from "./components/AppHubView";
import { TweaksView } from "./components/TweaksView";
import { HardwareView } from "./components/HardwareView";
import { ConfigRepairView } from "./components/ConfigRepairView";
import { UpdatesView } from "./components/UpdatesView";
import { IsoStudioView } from "./components/IsoStudioView";
import { RollbackView } from "./components/RollbackView";
import { InspectorDrawer } from "./components/InspectorDrawer";
import { ActionDock } from "./components/ActionDock";
import { CommandPalette } from "./components/CommandPalette";
import { ApplyBackupModal } from "./components/ApplyBackupModal";
import { GlobalRevertModal } from "./components/GlobalRevertModal";

export function App() {
  const [bootstrap, setBootstrap] = useState<BootstrapPayload | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [section, setSection] = useState<NavSection>("dashboard");
  const [lang, setLang] = useState<"es" | "en">("es");
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [reduceMotion, setReduceMotion] = useState(false);
  const [dryRun, setDryRun] = useState(true);
  const [selectedProfileId, setSelectedProfileId] = useState("standard");
  const [profilePreview, setProfilePreview] = useState<ProfilePreview | null>(null);
  const [selectedTweakIds, setSelectedTweakIds] = useState<string[]>([]);
  const [inspectedTweak, setInspectedTweak] = useState<TweakDefinition | null>(null);
  const [scanPulseKey, setScanPulseKey] = useState(1);
  const [refreshing, setRefreshing] = useState(false);

  const [dockVisible, setDockVisible] = useState(false);
  const [dockRunning, setDockRunning] = useState(false);
  const [dockBackupCreated, setDockBackupCreated] = useState(true);
  const [dockLastSnapshotId, setDockLastSnapshotId] = useState<string | null>(null);
  const [dockLogs, setDockLogs] = useState<ExecutionStepLog[]>([]);
  const [searchOpen, setSearchOpen] = useState(false);
  const [liveModalOpen, setLiveModalOpen] = useState(false);
  const [globalRevertOpen, setGlobalRevertOpen] = useState(false);
  const [pendingApply, setPendingApply] = useState<{
    ids: string[];
    label: string;
    requiresDoubleConfirm: boolean;
  } | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) {
      setErrorMsg(
        "WinForge UI must be opened inside the Tauri desktop binary (`cargo run --bin winforge` or `winforge.exe`)."
      );
      return;
    }
    fetchBootstrap()
      .then((data) => {
        setBootstrap(data);
        setLang(data.default_lang === "es" ? "es" : "en");
        setDryRun(data.default_dry_run);
      })
      .catch((err) => setErrorMsg(String(err)));
  }, []);

  useEffect(() => {
    const html = document.documentElement;
    html.classList.toggle("dark", theme === "dark");
    html.classList.toggle("light", theme === "light");
    html.classList.toggle("reduce-motion", reduceMotion);
  }, [theme, reduceMotion]);

  useEffect(() => {
    if (!bootstrap) return;
    previewProfile(selectedProfileId)
      .then(setProfilePreview)
      .catch((err) => console.error(err));
  }, [bootstrap, selectedProfileId]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setSearchOpen((v) => !v);
      }
      if (e.key === "Escape") {
        setSearchOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const dict: LocaleDict = useMemo(() => {
    return mergeLocaleDict(lang, bootstrap?.locales);
  }, [bootstrap, lang]);

  const evaluatedMap = useMemo(() => {
    const map: Record<string, EvaluatedTweak> = {};
    for (const ev of bootstrap?.evaluated ?? []) {
      map[ev.id] = ev;
    }
    return map;
  }, [bootstrap]);

  const activeProfile = bootstrap?.profiles.find((p) => p.id === selectedProfileId);
  const accentColor = activeProfile?.accent_color ?? "#06B6D4";
  const revertibleCount = useMemo(
    () =>
      (bootstrap?.snapshots ?? []).filter(
        (s) => s.status === "active" || s.status === "dry_run_simulated"
      ).length,
    [bootstrap]
  );

  const handleRefreshProbe = async () => {
    setRefreshing(true);
    try {
      const fresh = await refreshSystemProbe();
      setBootstrap(fresh);
      setScanPulseKey((k) => k + 1);
    } finally {
      setRefreshing(false);
    }
  };

  const runApply = async (
    ids: string[],
    label: string,
    createBackup: boolean,
    createRestorePoint: boolean
  ) => {
    setDockVisible(true);
    setDockRunning(true);
    setDockBackupCreated(createBackup);
    setDockLastSnapshotId(null);
    setDockLogs([]);
    try {
      const res = await applyTweaks(
        ids,
        label,
        dryRun,
        createBackup,
        createRestorePoint
      );
      setDockBackupCreated(res.backup_created);
      setDockLastSnapshotId(res.snapshot?.id ?? null);
      setDockLogs(res.logs);
      const updated = await fetchBootstrap();
      setBootstrap(updated);
    } catch (err) {
      setDockLogs([
        {
          tweak_id: "engine",
          action_summary: String(err),
          success: false,
          dry_run: dryRun,
        },
      ]);
    } finally {
      setDockRunning(false);
    }
  };

  const handleApplyProfile = (profile: ProfileDefinition) => {
    const ids = profilePreview?.applicable_tweak_ids ?? profile.tweak_ids;
    const label = tr(dict, `${profile.i18n_key}.name`, profile.id);
    setPendingApply({
      ids,
      label,
      requiresDoubleConfirm: profile.requires_double_confirm,
    });
  };

  const handleRollback = async (snapshotId: string) => {
    setDockVisible(true);
    setDockRunning(true);
    setDockBackupCreated(true);
    setDockLastSnapshotId(null);
    try {
      const res = await rollbackSnapshot(snapshotId);
      setDockLogs(res.logs);
      const updated = await fetchBootstrap();
      setBootstrap(updated);
    } finally {
      setDockRunning(false);
    }
  };

  const handleRollbackAll = async () => {
    setDockVisible(true);
    setDockRunning(true);
    setDockBackupCreated(true);
    setDockLastSnapshotId(null);
    try {
      const res = await rollbackAllActive();
      setDockLogs(res.logs);
      const updated = await fetchBootstrap();
      setBootstrap(updated);
    } finally {
      setDockRunning(false);
    }
  };

  const handleExport = async () => {
    const ids =
      selectedTweakIds.length > 0
        ? selectedTweakIds
        : profilePreview?.applicable_tweak_ids ?? [];
    const json = await exportConfig(selectedProfileId, ids);
    const blob = new Blob([json], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `winforge-${selectedProfileId}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const handleImport = async (rawJson: string) => {
    const cfg = await importConfig(rawJson);
    setSelectedTweakIds(cfg.tweak_ids);
    if (cfg.profile_id) {
      setSelectedProfileId(cfg.profile_id);
    }
    setSection("tweaks");
  };

  if (errorMsg) {
    return (
      <div className="h-screen w-screen flex items-center justify-center p-6">
        <div
          className="max-w-lg p-6 rounded-2xl border space-y-3"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <div className="flex items-center gap-2 text-amber-400 font-semibold">
            <AlertTriangle className="w-5 h-5" />
            <span>WinForge Runtime Notice</span>
          </div>
          <p className="text-sm font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            {errorMsg}
          </p>
        </div>
      </div>
    );
  }

  if (!bootstrap) {
    return (
      <div className="h-screen w-screen flex items-center justify-center">
        <div className="text-sm font-mono-tech text-cyan-400 animate-pulse">
          Probing hardware & loading manifests...
        </div>
      </div>
    );
  }

  return (
    <div className="h-screen w-screen flex overflow-hidden">
      <Sidebar
        active={section}
        onSelect={setSection}
        dict={dict}
        accentColor={accentColor}
      />

      <div className="flex-1 flex flex-col min-w-0">
        <TopBar
          lang={lang}
          onToggleLang={() => setLang((l) => (l === "es" ? "en" : "es"))}
          theme={theme}
          onToggleTheme={() => setTheme((t) => (t === "dark" ? "light" : "dark"))}
          reduceMotion={reduceMotion}
          onToggleReduceMotion={() => setReduceMotion((r) => !r)}
          dryRun={dryRun}
          onRequestModeToggle={() => {
            if (dryRun) {
              setLiveModalOpen(true);
            } else {
              setDryRun(true);
            }
          }}
          isElevated={bootstrap.system.security.is_elevated}
          revertibleCount={revertibleCount}
          onOpenGlobalRevert={() => setGlobalRevertOpen(true)}
          onOpenSearch={() => setSearchOpen(true)}
          onRefreshProbe={handleRefreshProbe}
          refreshing={refreshing}
          dict={dict}
          accentColor={accentColor}
        />

        <main className="flex-1 overflow-y-auto p-6 pb-24">
          <AnimatePresence mode="wait">
            <motion.div
              key={section}
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              transition={{ duration: 0.16, ease: "easeOut" }}
            >
              {section === "dashboard" && (
                <DashboardView
                  system={bootstrap.system}
                  profiles={bootstrap.profiles}
                  selectedProfileId={selectedProfileId}
                  onSelectProfile={setSelectedProfileId}
                  preview={profilePreview}
                  onApplyProfile={handleApplyProfile}
                  scanPulseKey={scanPulseKey}
                  lang={lang}
                  dict={dict}
                />
              )}

              {section === "app_hub" && (
                <AppHubView
                  lang={lang}
                  dryRun={dryRun}
                  dict={dict}
                  accentColor={accentColor}
                  onReportLogs={(logs) => {
                    setDockVisible(true);
                    setDockRunning(false);
                    setDockBackupCreated(true);
                    setDockLastSnapshotId(null);
                    setDockLogs(logs);
                  }}
                />
              )}

              {section === "tweaks" && (
                <TweaksView
                  tweaks={bootstrap.tweaks}
                  evaluatedMap={evaluatedMap}
                  selectedIds={selectedTweakIds}
                  onToggleId={(id) =>
                    setSelectedTweakIds((prev) =>
                      prev.includes(id)
                        ? prev.filter((x) => x !== id)
                        : [...prev, id]
                    )
                  }
                  onClearSelection={() => setSelectedTweakIds([])}
                  onApplySelected={() =>
                    setPendingApply({
                      ids: selectedTweakIds,
                      label: `Custom (${selectedTweakIds.length})`,
                      requiresDoubleConfirm: false,
                    })
                  }
                  onInspect={setInspectedTweak}
                  dict={dict}
                  accentColor={accentColor}
                />
              )}

              {section === "hardware" && (
                <HardwareView
                  system={bootstrap.system}
                  tweaks={bootstrap.tweaks}
                  evaluatedMap={evaluatedMap}
                  selectedIds={selectedTweakIds}
                  onToggleId={(id) =>
                    setSelectedTweakIds((prev) =>
                      prev.includes(id)
                        ? prev.filter((x) => x !== id)
                        : [...prev, id]
                    )
                  }
                  onApplySelected={() =>
                    setPendingApply({
                      ids: selectedTweakIds,
                      label: `Hardware (${selectedTweakIds.length})`,
                      requiresDoubleConfirm: false,
                    })
                  }
                  onInspect={setInspectedTweak}
                  dryRun={dryRun}
                  onReportLogs={(logs, backupCreated = true, snapId = null) => {
                    setDockVisible(true);
                    setDockRunning(false);
                    setDockBackupCreated(backupCreated);
                    setDockLastSnapshotId(snapId);
                    setDockLogs(logs);
                    void fetchBootstrap().then(setBootstrap);
                  }}
                  dict={dict}
                />
              )}

              {section === "config" && (
                <ConfigRepairView
                  dryRun={dryRun}
                  dict={dict}
                  accentColor={accentColor}
                  onReportLogs={(logs, backupCreated = false) => {
                    setDockVisible(true);
                    setDockRunning(false);
                    setDockBackupCreated(backupCreated);
                    setDockLastSnapshotId(null);
                    setDockLogs(logs);
                  }}
                />
              )}

              {section === "updates" && (
                <UpdatesView
                  dryRun={dryRun}
                  dict={dict}
                  accentColor={accentColor}
                  onReportLogs={(logs, backupCreated, snapId) => {
                    setDockVisible(true);
                    setDockRunning(false);
                    setDockBackupCreated(backupCreated);
                    setDockLastSnapshotId(snapId);
                    setDockLogs(logs);
                    void fetchBootstrap().then(setBootstrap);
                  }}
                />
              )}

              {section === "rollback" && (
                <RollbackView
                  snapshots={bootstrap.snapshots}
                  backupDir={bootstrap.backup_dir}
                  onRollback={(id) => void handleRollback(id)}
                  onExport={() => void handleExport()}
                  onImport={(raw) => void handleImport(raw)}
                  dict={dict}
                  accentColor={accentColor}
                />
              )}

              {section === "iso_studio" && (
                <IsoStudioView
                  lang={lang}
                  dryRun={dryRun}
                  dict={dict}
                  accentColor={accentColor}
                  onReportLogs={(logs) => {
                    setDockVisible(true);
                    setDockRunning(false);
                    setDockBackupCreated(true);
                    setDockLastSnapshotId(null);
                    setDockLogs(logs);
                  }}
                />
              )}
            </motion.div>
          </AnimatePresence>
        </main>
      </div>

      <InspectorDrawer
        tweak={inspectedTweak}
        evaluated={inspectedTweak ? evaluatedMap[inspectedTweak.id] : undefined}
        onClose={() => setInspectedTweak(null)}
        dict={dict}
        accentColor={accentColor}
      />

      <ActionDock
        visible={dockVisible}
        running={dockRunning}
        dryRun={dryRun}
        backupCreated={dockBackupCreated}
        lastSnapshotId={dockLastSnapshotId}
        logs={dockLogs}
        onUndoLast={(id) => void handleRollback(id)}
        onClose={() => setDockVisible(false)}
        dict={dict}
        accentColor={accentColor}
      />

      <CommandPalette
        open={searchOpen}
        onClose={() => setSearchOpen(false)}
        tweaks={bootstrap.tweaks}
        profiles={bootstrap.profiles}
        onSelectTweak={(t) => {
          setSection("tweaks");
          setInspectedTweak(t);
        }}
        onSelectProfile={setSelectedProfileId}
        onNavigate={setSection}
        dict={dict}
        accentColor={accentColor}
      />

      {/* Confirm LIVE mode modal */}
      {liveModalOpen && (
        <div className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4">
          <div
            className="max-w-md w-full p-6 rounded-2xl border space-y-4"
            style={{
              backgroundColor: "var(--bg-panel)",
              borderColor: "#F43F5E",
            }}
          >
            <div className="flex items-center gap-2 text-rose-400 font-semibold">
              <ShieldAlert className="w-5 h-5" />
              <span>{tr(dict, "modals.live_mode_title")}</span>
            </div>
            <p className="text-sm leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "modals.live_mode_body")}
            </p>
            <div className="flex justify-end gap-2">
              <button
                onClick={() => setLiveModalOpen(false)}
                className="px-4 py-2 rounded-lg border text-xs cursor-pointer"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                {tr(dict, "modals.cancel")}
              </button>
              <button
                onClick={() => {
                  setDryRun(false);
                  setLiveModalOpen(false);
                }}
                className="px-4 py-2 rounded-lg bg-rose-500 text-white text-xs font-semibold cursor-pointer"
              >
                {tr(dict, "modals.confirm")}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Backup & Apply Confirmation modal */}
      <ApplyBackupModal
        open={Boolean(pendingApply)}
        label={pendingApply?.label ?? ""}
        tweakCount={pendingApply?.ids.length ?? 0}
        requiresDoubleConfirm={pendingApply?.requiresDoubleConfirm ?? false}
        dryRun={dryRun}
        accentColor={accentColor}
        dict={dict}
        onCancel={() => setPendingApply(null)}
        onConfirm={({ createBackup, createRestorePoint }) => {
          if (!pendingApply) return;
          const target = pendingApply;
          setPendingApply(null);
          void runApply(target.ids, target.label, createBackup, createRestorePoint);
        }}
      />

      {/* Global Revert Changes modal */}
      <GlobalRevertModal
        open={globalRevertOpen}
        snapshots={bootstrap.snapshots}
        accentColor={accentColor}
        dict={dict}
        onClose={() => setGlobalRevertOpen(false)}
        onRevertSingle={(id) => void handleRollback(id)}
        onRevertAll={() => void handleRollbackAll()}
        onOpenHistory={() => setSection("rollback")}
      />
    </div>
  );
}

export default App;
