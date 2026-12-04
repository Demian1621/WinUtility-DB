import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { listen } from "@tauri-apps/api/event";
import { AlertTriangle, ShieldAlert } from "lucide-react";
import type {
  ActiveTaskInfo,
  BootstrapPayload,
  EvaluatedTweak,
  ExecutionStepLog,
  NavSection,
  ProfileDefinition,
  ProfilePreview,
  TaskProgressEvent,
  ToastItem,
  ToastTone,
  TweakDefinition,
} from "./types/winutility";
import {
  EXPECTED_BACKEND_API_VERSION,
  applyTweaks,
  dismissPendingWal,
  exportConfig,
  fetchBootstrap,
  importConfig,
  isTauriRuntime,
  previewProfile,
  recoverPendingWal,
  refreshSystemProbe,
  relaunchAsAdmin,
  rollbackAllActive,
  rollbackSnapshot,
} from "./lib/tauriBridge";
import { mergeLocaleDict, tr, type LocaleDict } from "./lib/i18n";
import { Sidebar } from "./components/Sidebar";
import { TopBar } from "./components/TopBar";
import { DashboardView } from "./components/DashboardView";
const AppHubView = lazy(() =>
  import("./components/AppHubView").then((m) => ({ default: m.AppHubView }))
);
const TweaksView = lazy(() =>
  import("./components/TweaksView").then((m) => ({ default: m.TweaksView }))
);
const CleanupDebloatView = lazy(() =>
  import("./components/CleanupDebloatView").then((m) => ({ default: m.CleanupDebloatView }))
);
const HardwareView = lazy(() =>
  import("./components/HardwareView").then((m) => ({ default: m.HardwareView }))
);
const ConfigRepairView = lazy(() =>
  import("./components/ConfigRepairView").then((m) => ({ default: m.ConfigRepairView }))
);
const UpdatesView = lazy(() =>
  import("./components/UpdatesView").then((m) => ({ default: m.UpdatesView }))
);
const IsoStudioView = lazy(() =>
  import("./components/IsoStudioView").then((m) => ({ default: m.IsoStudioView }))
);
const RollbackView = lazy(() =>
  import("./components/RollbackView").then((m) => ({ default: m.RollbackView }))
);
import { InspectorDrawer } from "./components/InspectorDrawer";
import { ActionDock } from "./components/ActionDock";
import { CommandPalette } from "./components/CommandPalette";
import { ApplyBackupModal } from "./components/ApplyBackupModal";
import { GlobalRevertModal } from "./components/GlobalRevertModal";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { ToastCenter } from "./components/ToastCenter";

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
  const [dockExpanded, setDockExpanded] = useState(false);
  const [dockTaskTitle, setDockTaskTitle] = useState<string | null>(null);
  const [dockSourceSection, setDockSourceSection] = useState<NavSection | null>(null);
  const [dockProgress, setDockProgress] = useState<{
    current: number;
    total: number;
    currentLabel: string;
  } | null>(null);
  const [dockBackupCreated, setDockBackupCreated] = useState(true);
  const [dockLastSnapshotId, setDockLastSnapshotId] = useState<string | null>(null);
  const [dockLogs, setDockLogs] = useState<ExecutionStepLog[]>([]);
  const dockRunningRef = useRef(false);
  dockRunningRef.current = dockRunning;
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [elevating, setElevating] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [liveModalOpen, setLiveModalOpen] = useState(false);
  const [globalRevertOpen, setGlobalRevertOpen] = useState(false);
  const [pendingApply, setPendingApply] = useState<{
    ids: string[];
    label: string;
    requiresDoubleConfirm: boolean;
  } | null>(null);

  const dismissToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const pushToast = useCallback((tone: ToastTone, title: string, detail?: string) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    setToasts((prev) => [...prev.slice(-4), { id, tone, title, detail }]);
    const ttl = tone === "error" || tone === "warning" ? 7000 : 4500;
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, ttl);
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) {
      setErrorMsg(
        "WinUtility DB UI must be opened inside the Tauri desktop binary (`cargo run --bin winutility-db` or `winutility-db.exe`)."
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
      pushToast("info", tr(dict, "toasts.probe_refreshed"));
    } catch (err) {
      pushToast("error", tr(dict, "toasts.apply_err"), String(err));
      void fetchBootstrap().then(setBootstrap).catch(() => {});
    } finally {
      setRefreshing(false);
    }
  };

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    let active = true;
    listen<TaskProgressEvent>("task-progress", (event) => {
      if (!active) return;
      const ev = event.payload;
      setDockVisible(true);
      setDockProgress({
        current: ev.current,
        total: ev.total,
        currentLabel: ev.item_label,
      });
      if (ev.phase === "done") {
        setDockLogs((prev) => [
          ...prev,
          {
            tweak_id: ev.item_id,
            action_summary: ev.detail,
            success: ev.success ?? true,
            dry_run: ev.dry_run,
          },
        ]);
      } else if (ev.phase === "retrying") {
        setDockLogs((prev) => [
          ...prev,
          {
            tweak_id: ev.item_id,
            action_summary: ev.detail,
            success: true,
            dry_run: ev.dry_run,
          },
        ]);
      }
    })
      .then((fn) => {
        if (!active) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      active = false;
      if (unlisten) unlisten();
    };
  }, []);

  const startDockTask = useCallback(
    (title: string, sourceSection?: NavSection, totalSteps?: number) => {
      setDockVisible(true);
      setDockRunning(true);
      setDockExpanded(true);
      setDockTaskTitle(title);
      setDockSourceSection(sourceSection ?? null);
      setDockProgress(
        totalSteps && totalSteps > 0
          ? { current: 0, total: totalSteps, currentLabel: "" }
          : null
      );
      setDockBackupCreated(true);
      setDockLastSnapshotId(null);
      setDockLogs([]);
    },
    []
  );

  const finishDockTask = useCallback(
    (
      logs: ExecutionStepLog[],
      backupCreated = true,
      snapId: string | null = null,
      refreshBootstrap = false
    ) => {
      setDockVisible(true);
      setDockRunning(false);
      setDockTaskTitle(null);
      setDockSourceSection(null);
      setDockProgress(null);
      setDockBackupCreated(backupCreated);
      setDockLastSnapshotId(snapId);
      setDockLogs(logs);
      const hasFailures = logs.some((l) => !l.success);
      if (hasFailures) {
        pushToast("warning", tr(dict, "dock.done_with_errors"));
      } else {
        pushToast(
          dryRun ? "info" : "success",
          dryRun ? tr(dict, "toasts.apply_dry") : tr(dict, "toasts.apply_ok")
        );
      }
      if (refreshBootstrap) {
        void fetchBootstrap().then(setBootstrap).catch(() => {});
      }
    },
    [dict, dryRun, pushToast]
  );

  const activeTaskInfo: ActiveTaskInfo | null = useMemo(() => {
    if (!dockRunning) return null;
    return {
      title: dockTaskTitle ?? tr(dict, "dock.running"),
      sourceSection: dockSourceSection,
      current: dockProgress?.current ?? 0,
      total: dockProgress?.total ?? 0,
      currentLabel: dockProgress?.currentLabel ?? "",
    };
  }, [dockRunning, dockTaskTitle, dockSourceSection, dockProgress, dict]);

  const handleRelaunchAdmin = async () => {
    setElevating(true);
    try {
      await relaunchAsAdmin();
    } catch (err) {
      pushToast("warning", tr(dict, "toasts.admin_cancelled"), String(err));
      setElevating(false);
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
    setDockTaskTitle(label);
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
      const hasFailures = res.logs.some((l) => !l.success);
      if (hasFailures) {
        pushToast("warning", tr(dict, "dock.done_with_errors"), label);
      } else {
        pushToast(
          dryRun ? "info" : "success",
          dryRun ? tr(dict, "toasts.apply_dry") : tr(dict, "toasts.apply_ok"),
          label
        );
      }
    } catch (err) {
      setDockLogs([
        {
          tweak_id: "engine",
          action_summary: String(err),
          success: false,
          dry_run: dryRun,
        },
      ]);
      pushToast("error", tr(dict, "toasts.apply_err"), String(err));
      void fetchBootstrap().then(setBootstrap).catch(() => {});
    } finally {
      setDockRunning(false);
      setDockTaskTitle(null);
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
    setDockTaskTitle(tr(dict, "rollback_ui.revert_btn"));
    setDockBackupCreated(true);
    setDockLastSnapshotId(null);
    try {
      const res = await rollbackSnapshot(snapshotId);
      setDockLogs(res.logs);
      const updated = await fetchBootstrap();
      setBootstrap(updated);
      const hasFailures = res.logs.some((l) => !l.success);
      pushToast(
        hasFailures ? "warning" : "success",
        hasFailures ? tr(dict, "dock.done_with_errors") : tr(dict, "toasts.rollback_ok")
      );
    } catch (err) {
      setDockLogs([
        {
          tweak_id: "rollback",
          action_summary: String(err),
          success: false,
          dry_run: dryRun,
        },
      ]);
      pushToast("error", tr(dict, "toasts.apply_err"), String(err));
      void fetchBootstrap().then(setBootstrap).catch(() => {});
    } finally {
      setDockRunning(false);
      setDockTaskTitle(null);
    }
  };

  const handleRollbackAll = async () => {
    setDockVisible(true);
    setDockRunning(true);
    setDockTaskTitle(tr(dict, "modals.global_revert.revert_all_btn"));
    setDockBackupCreated(true);
    setDockLastSnapshotId(null);
    try {
      const res = await rollbackAllActive();
      setDockLogs(res.logs);
      const updated = await fetchBootstrap();
      setBootstrap(updated);
      const hasFailures = res.logs.some((l) => !l.success);
      pushToast(
        hasFailures ? "warning" : "success",
        hasFailures ? tr(dict, "dock.done_with_errors") : tr(dict, "toasts.rollback_ok")
      );
    } catch (err) {
      setDockLogs([
        {
          tweak_id: "rollback_all",
          action_summary: String(err),
          success: false,
          dry_run: dryRun,
        },
      ]);
      pushToast("error", tr(dict, "toasts.apply_err"), String(err));
      void fetchBootstrap().then(setBootstrap).catch(() => {});
    } finally {
      setDockRunning(false);
      setDockTaskTitle(null);
    }
  };

  const handleRecoverWal = async () => {
    setDockVisible(true);
    setDockRunning(true);
    setDockTaskTitle(tr(dict, "app.wal_recover_btn"));
    setDockBackupCreated(true);
    setDockLastSnapshotId(null);
    try {
      const res = await recoverPendingWal();
      if (res) {
        setDockLogs(res.logs);
      }
      const updated = await fetchBootstrap();
      setBootstrap(updated);
      pushToast("success", tr(dict, "app.wal_recovered_toast"));
    } catch (err) {
      pushToast("error", tr(dict, "toasts.apply_err"), String(err));
      void fetchBootstrap().then(setBootstrap).catch(() => {});
    } finally {
      setDockRunning(false);
      setDockTaskTitle(null);
    }
  };

  const handleDismissWal = async () => {
    try {
      await dismissPendingWal();
      const updated = await fetchBootstrap();
      setBootstrap(updated);
      pushToast("info", tr(dict, "app.wal_dismissed_toast"));
    } catch (err) {
      pushToast("error", tr(dict, "toasts.apply_err"), String(err));
    }
  };

  const handleExport = async () => {
    try {
      const ids =
        selectedTweakIds.length > 0
          ? selectedTweakIds
          : profilePreview?.applicable_tweak_ids ?? [];
      const json = await exportConfig(selectedProfileId, ids);
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `winutility-db-${selectedProfileId}.json`;
      a.click();
      URL.revokeObjectURL(url);
      pushToast("success", tr(dict, "toasts.export_ok"));
    } catch (err) {
      pushToast("error", tr(dict, "toasts.apply_err"), String(err));
    }
  };

  const handleImport = async (rawJson: string) => {
    try {
      const cfg = await importConfig(rawJson);
      setSelectedTweakIds(cfg.tweak_ids);
      if (cfg.profile_id) {
        setSelectedProfileId(cfg.profile_id);
      }
      setSection("tweaks");
      pushToast("success", tr(dict, "toasts.import_ok"));
    } catch (err) {
      pushToast("error", tr(dict, "toasts.apply_err"), String(err));
    }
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
            <span>WinUtility DB Runtime Notice</span>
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
        activeTaskSection={dockRunning ? dockSourceSection : null}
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
          elevating={elevating}
          onRelaunchAdmin={() => void handleRelaunchAdmin()}
          revertibleCount={revertibleCount}
          onOpenGlobalRevert={() => setGlobalRevertOpen(true)}
          onOpenSearch={() => setSearchOpen(true)}
          onRefreshProbe={handleRefreshProbe}
          refreshing={refreshing}
          dict={dict}
          accentColor={accentColor}
        />

        {bootstrap.backend_api_version !== EXPECTED_BACKEND_API_VERSION && (
          <div className="px-4 py-2.5 border-b border-rose-500/40 bg-rose-500/10 flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex items-center gap-2 text-rose-300">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <div>
                <span className="font-semibold">{tr(dict, "app.version_mismatch_title")}: </span>
                <span style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, "app.version_mismatch_desc")}
                </span>
              </div>
            </div>
          </div>
        )}

        {bootstrap.pending_wal && (
          <div className="px-4 py-2.5 border-b border-amber-500/40 bg-amber-500/10 flex flex-wrap items-center justify-between gap-3 text-xs">
            <div className="flex items-center gap-2 min-w-0">
              <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
              <div className="min-w-0">
                <span className="font-semibold text-amber-300">
                  {tr(dict, "app.wal_banner_title")}:{" "}
                </span>
                <span style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, "app.wal_banner_desc")} ({bootstrap.pending_wal.label} ·{" "}
                  {bootstrap.pending_wal.applied_count}/{bootstrap.pending_wal.planned_count})
                </span>
              </div>
            </div>
            <div className="flex items-center gap-2 shrink-0">
              <button
                onClick={() => void handleRecoverWal()}
                className="px-3 py-1 rounded-lg bg-amber-400 text-black font-semibold text-xs cursor-pointer hover:bg-amber-300"
              >
                {tr(dict, "app.wal_recover_btn")}
              </button>
              <button
                onClick={() => void handleDismissWal()}
                className="px-2.5 py-1 rounded-lg border text-xs cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
              >
                {tr(dict, "app.wal_dismiss_btn")}
              </button>
            </div>
          </div>
        )}

        <AnimatePresence>
          {!dryRun && !bootstrap.system.security.is_elevated && (
            <motion.div
              initial={{ height: 0, opacity: 0 }}
              animate={{ height: "auto", opacity: 1 }}
              exit={{ height: 0, opacity: 0 }}
              className="overflow-hidden border-b border-amber-500/40 bg-amber-500/10"
            >
              <div className="px-4 py-2 flex items-center justify-between gap-3 text-xs">
                <div className="flex items-center gap-2 min-w-0 flex-1">
                  <ShieldAlert className="w-4 h-4 text-amber-400 shrink-0" />
                  <div className="min-w-0">
                    <span className="font-semibold text-amber-300">
                      {tr(dict, "app.elevation_banner_title")}:{" "}
                    </span>
                    <span style={{ color: "var(--text-secondary)" }}>
                      {tr(dict, "app.elevation_banner_desc")}
                    </span>
                  </div>
                </div>
                <button
                  disabled={elevating}
                  onClick={() => void handleRelaunchAdmin()}
                  className="px-3 py-1 rounded-lg bg-amber-400 text-black font-semibold text-xs cursor-pointer shrink-0 whitespace-nowrap hover:bg-amber-300 disabled:opacity-60"
                >
                  {tr(dict, "app.relaunch_admin")}
                </button>
              </div>
            </motion.div>
          )}
        </AnimatePresence>

        <main className="flex-1 overflow-y-auto p-6 pb-24">
          <ErrorBoundary resetKey={section} dict={dict} accentColor={accentColor}>
            <AnimatePresence mode="wait">
              <motion.div
              key={section}
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              transition={{ duration: 0.16, ease: "easeOut" }}
            >
              <Suspense
                fallback={
                  <div className="py-12 text-center text-xs font-mono-tech text-cyan-400 animate-pulse">
                    {lang === "es" ? "Cargando módulo..." : "Loading module..."}
                  </div>
                }
              >
              {section === "dashboard" && (
                <DashboardView
                  system={bootstrap.system}
                  profiles={bootstrap.profiles}
                  selectedProfileId={selectedProfileId}
                  onSelectProfile={setSelectedProfileId}
                  preview={profilePreview}
                  onApplyProfile={handleApplyProfile}
                  onOpenHardware={() => setSection("hardware")}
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
                  activeTask={activeTaskInfo}
                  onStartTask={(title, total) => startDockTask(title, "app_hub", total)}
                  onNotify={pushToast}
                  onReportLogs={(logs) => finishDockTask(logs, true, null, false)}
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

              {section === "cleanup" && (
                <CleanupDebloatView
                  system={bootstrap.system}
                  profiles={bootstrap.profiles}
                  lang={lang}
                  dryRun={dryRun}
                  dict={dict}
                  accentColor={accentColor}
                  activeTask={activeTaskInfo}
                  onStartTask={(title, total) => startDockTask(title, "cleanup", total)}
                  onNotify={pushToast}
                  onReportLogs={(logs) => finishDockTask(logs, true, null, false)}
                />
              )}

              {section === "hardware" && (
                <HardwareView
                  system={bootstrap.system}
                  selectedProfileId={selectedProfileId}
                  lang={lang}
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
                  onStartTask={startDockTask}
                  onNotify={pushToast}
                  onReportLogs={(logs, backupCreated = true, snapId = null) =>
                    finishDockTask(logs, backupCreated, snapId, true)
                  }
                  dict={dict}
                />
              )}

              {section === "config" && (
                <ConfigRepairView
                  dryRun={dryRun}
                  dict={dict}
                  accentColor={accentColor}
                  onStartTask={startDockTask}
                  onNotify={pushToast}
                  onReportLogs={(logs, backupCreated = false) =>
                    finishDockTask(logs, backupCreated, null, false)
                  }
                />
              )}

              {section === "updates" && (
                <UpdatesView
                  dryRun={dryRun}
                  dict={dict}
                  accentColor={accentColor}
                  onStartTask={startDockTask}
                  onNotify={pushToast}
                  onReportLogs={(logs, backupCreated, snapId) =>
                    finishDockTask(logs, backupCreated, snapId, true)
                  }
                />
              )}

              {section === "rollback" && (
                <RollbackView
                  snapshots={bootstrap.snapshots}
                  backupDir={bootstrap.backup_dir}
                  dryRun={dryRun}
                  onRollback={(id) => void handleRollback(id)}
                  onExport={() => void handleExport()}
                  onImport={(raw) => void handleImport(raw)}
                  onNotify={pushToast}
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
                  onStartTask={startDockTask}
                  onNotify={pushToast}
                  onReportLogs={(logs) => finishDockTask(logs, true, null, false)}
                />
              )}
              </Suspense>
            </motion.div>
          </AnimatePresence>
          </ErrorBoundary>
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
        taskTitle={dockTaskTitle}
        progressCurrent={dockProgress?.current}
        progressTotal={dockProgress?.total}
        currentItemLabel={dockProgress?.currentLabel}
        sourceSection={dockSourceSection}
        activeSection={section}
        onJumpToSection={setSection}
        expanded={dockExpanded}
        onToggleExpanded={() => setDockExpanded((v) => !v)}
        hasErrors={dockLogs.some((l) => !l.success)}
        logs={dockLogs}
        onUndoLast={(id) => void handleRollback(id)}
        onClose={() => {
          if (!dockRunningRef.current) setDockVisible(false);
        }}
        dict={dict}
        accentColor={accentColor}
      />

      <ToastCenter toasts={toasts} onDismiss={dismissToast} />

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
        tweakIds={pendingApply?.ids ?? []}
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
