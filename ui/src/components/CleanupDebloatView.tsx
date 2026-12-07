import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  CalendarClock,
  Check,
  ChevronDown,
  Copy,
  Download,
  ExternalLink,
  Flame,
  FolderOpen,
  FolderSearch,
  HardDrive,
  Info,
  Loader2,
  PackageMinus,
  Radar,
  RotateCcw,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
  X,
} from "lucide-react";
import type {
  ActiveTaskInfo,
  AppxScanResult,
  CleanupExecutionReport,
  CleanupScanResult,
  CleanupTargetScan,
  ExecutionStepLog,
  HeavyFoldersReport,
  OrphansServicingResult,
  ProfileDefinition,
  RestorableCoreApp,
  SystemProfile,
  ToastTone,
} from "../types/winutility";
import {
  cleanupExecute,
  cleanupGetProfilePreset,
  cleanupOrphanAction,
  cleanupRemoveAppx,
  cleanupScan,
  cleanupScanAppx,
  cleanupScanOrphans,
  cleanupServicing,
  listRestorableCoreApps,
  pickPath,
  restoreCoreApp,
  scanHeavyFolders,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk } from "../lib/themeColor";

interface CleanupDebloatViewProps {
  system: SystemProfile;
  profiles: ProfileDefinition[];
  lang: "es" | "en";
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
  activeTask?: ActiveTaskInfo | null;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[]) => void;
}

type SubTab = "scanner" | "debloat" | "orphans" | "heavy_folders";

function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function CleanupDebloatView({
  system,
  profiles,
  lang,
  dryRun,
  dict,
  accentColor,
  activeTask,
  onStartTask,
  onNotify,
  onReportLogs,
}: CleanupDebloatViewProps) {
  const [subTab, setSubTab] = useState<SubTab>("scanner");
  const [scanRes, setScanRes] = useState<CleanupScanResult | null>(null);
  const [appxRes, setAppxRes] = useState<AppxScanResult | null>(null);
  const [orphansRes, setOrphansRes] = useState<OrphansServicingResult | null>(null);
  const [scanningTargets, setScanningTargets] = useState(true);
  const [scanningAppx, setScanningAppx] = useState(true);
  const [scanningOrphans, setScanningOrphans] = useState(true);
  const scanning = scanningTargets || scanningAppx || scanningOrphans;
  const [selectedTargets, setSelectedTargets] = useState<string[]>([]);
  const [selectedAppx, setSelectedAppx] = useState<string[]>([]);
  const [selectedPreset, setSelectedPreset] = useState<string>("");
  const [scheduleReboot, setScheduleReboot] = useState(false);
  const [allowOneDriveFiles, setAllowOneDriveFiles] = useState(false);
  const [confirmResetBase, setConfirmResetBase] = useState(false);
  const [confirmYoungWinOld, setConfirmYoungWinOld] = useState(false);
  const [showBlacklist, setShowBlacklist] = useState(false);
  const [drawerTarget, setDrawerTarget] = useState<CleanupTargetScan | null>(null);
  const [confirmCleanModal, setConfirmCleanModal] = useState(false);
  const [executingClean, setExecutingClean] = useState(false);
  const [removingAppx, setRemovingAppx] = useState(false);
  const [busyServicing, setBusyServicing] = useState<string | null>(null);
  const [lastReport, setLastReport] = useState<CleanupExecutionReport | null>(null);
  const [coreApps, setCoreApps] = useState<RestorableCoreApp[]>([]);
  const [restoringAppId, setRestoringAppId] = useState<string | null>(null);
  const [heavyRoot, setHeavyRoot] = useState("C:\\Users");
  const [heavyReport, setHeavyReport] = useState<HeavyFoldersReport | null>(null);
  const [scanningHeavy, setScanningHeavy] = useState(false);
  const dictRef = useRef(dict);
  dictRef.current = dict;

  const runFullScan = useCallback(async () => {
    setScanningTargets(true);
    setScanningAppx(true);
    setScanningOrphans(true);

    const pTargets = cleanupScan()
      .then((s) => {
        setScanRes(s);
        setSelectedTargets((prev) =>
          prev.length > 0
            ? prev
            : s.targets
                .filter((t) => t.default_selected && !t.blocked_reason)
                .map((t) => t.id)
        );
      })
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setScanningTargets(false));

    const pAppx = cleanupScanAppx()
      .then((a) => {
        setAppxRes(a);
        setSelectedAppx((prev) =>
          prev.length > 0
            ? prev
            : a.items
                .filter((i) => i.default_selected && i.installed && !i.blocked_reason)
                .map((i) => i.id)
        );
      })
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setScanningAppx(false));

    const pOrphans = cleanupScanOrphans()
      .then(setOrphansRes)
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setScanningOrphans(false));

    const pCore = listRestorableCoreApps()
      .then(setCoreApps)
      .catch(() => {});

    await Promise.all([pTargets, pAppx, pOrphans, pCore]);
  }, [onNotify]);

  useEffect(() => {
    void runFullScan();
  }, [runFullScan]);

  useEffect(() => {
    if (!confirmCleanModal && !drawerTarget) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setConfirmCleanModal(false);
        setDrawerTarget(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [confirmCleanModal, drawerTarget]);

  const handleApplyPreset = async (profileId: string) => {
    setSelectedPreset(profileId);
    if (!profileId) return;
    try {
      const preset = await cleanupGetProfilePreset(profileId);
      const blockedSet = new Set(
        (scanRes?.targets ?? []).filter((t) => t.blocked_reason).map((t) => t.id)
      );
      setSelectedTargets(preset.target_ids.filter((id) => !blockedSet.has(id)));
      const selectableAppx = new Set(
        (appxRes?.items ?? [])
          .filter(
            (i) =>
              i.installed &&
              (!i.blocked_reason ||
                (i.blocked_reason === "onedrive_local_files" && allowOneDriveFiles))
          )
          .map((i) => i.id)
      );
      setSelectedAppx(preset.appx_ids.filter((id) => selectableAppx.has(id)));
      onNotify("info", `${tr(dict, "cleanup_ui.preset_label")} ${profileId}`);
    } catch (err) {
      onNotify("error", tr(dict, "toasts.apply_err"), String(err));
    }
  };

  const toggleTarget = (id: string) => {
    setSelectedPreset("");
    setSelectedTargets((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const toggleAppx = (id: string) => {
    setSelectedPreset("");
    setSelectedAppx((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const cleanupTaskRunning =
    executingClean ||
    removingAppx ||
    busyServicing !== null ||
    activeTask?.sourceSection === "cleanup";

  const handleExecuteCleanup = async () => {
    setConfirmCleanModal(false);
    setExecutingClean(true);
    onStartTask(`${tr(dict, "cleanup_ui.cleaning_btn")} (${selectedTargets.length})`, selectedTargets.length);
    try {
      const rep = await cleanupExecute(selectedTargets, dryRun, scheduleReboot);
      setLastReport(rep);
      onReportLogs(
        rep.steps.map((s) => ({
          tweak_id: s.target_id,
          action_summary: s.detail,
          success: s.success,
          dry_run: s.dry_run,
        }))
      );
      if (!dryRun) void runFullScan();
    } catch (err) {
      onReportLogs([{ tweak_id: "cleanup", action_summary: String(err), success: false, dry_run: dryRun }]);
    } finally {
      setExecutingClean(false);
    }
  };

  const handleRemoveAppx = async () => {
    if (selectedAppx.length === 0) return;
    setRemovingAppx(true);
    onStartTask(
      `${tr(dict, "cleanup_ui.appx_removing_btn")} (${selectedAppx.length})`,
      selectedAppx.length
    );
    try {
      const rep = await cleanupRemoveAppx(selectedAppx, allowOneDriveFiles, dryRun);
      setLastReport(rep);
      onReportLogs(
        rep.steps.map((s) => ({
          tweak_id: s.target_id,
          action_summary: s.detail,
          success: s.success,
          dry_run: s.dry_run,
        }))
      );
      if (!dryRun) {
        const fresh = await cleanupScanAppx();
        setAppxRes(fresh);
      }
    } catch (err) {
      onReportLogs([{ tweak_id: "appx_debloat", action_summary: String(err), success: false, dry_run: dryRun }]);
    } finally {
      setRemovingAppx(false);
    }
  };

  const handleServicing = async (actionId: string, confirmDestructive: boolean) => {
    setBusyServicing(actionId);
    onStartTask(`Servicing: ${actionId}`, 1);
    try {
      const res = await cleanupServicing(actionId, confirmDestructive, dryRun);
      onReportLogs([
        {
          tweak_id: res.action_id,
          action_summary: `${res.summary} ${res.detail}`.trim(),
          success: res.success,
          dry_run: res.dry_run,
        },
      ]);
      if (!dryRun) {
        setOrphansRes(await cleanupScanOrphans());
      }
    } catch (err) {
      onReportLogs([{ tweak_id: actionId, action_summary: String(err), success: false, dry_run: dryRun }]);
    } finally {
      setBusyServicing(null);
    }
  };

  const handleOrphanAction = async (path: string, action: "open" | "recycle") => {
    if (action === "recycle") {
      onStartTask(tr(dict, "cleanup_ui.send_recycle_btn"), 1);
    }
    try {
      const res = await cleanupOrphanAction(path, action, action === "open" ? false : dryRun);
      if (action === "recycle") {
        onReportLogs([
          {
            tweak_id: "orphan_recycle",
            action_summary: `${res.summary} ${res.detail}`.trim(),
            success: res.success,
            dry_run: res.dry_run,
          },
        ]);
      } else {
        onNotify(res.success ? "success" : "error", res.summary);
      }
      if (action === "recycle" && !dryRun) {
        setOrphansRes(await cleanupScanOrphans());
      }
    } catch (err) {
      if (action === "recycle") {
        onReportLogs([
          { tweak_id: "orphan_recycle", action_summary: String(err), success: false, dry_run: dryRun },
        ]);
      } else {
        onNotify("error", tr(dict, "toasts.apply_err"), String(err));
      }
    }
  };

  const handleExportReport = () => {
    const payload = lastReport ?? scanRes;
    if (!payload) return;
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `winutility-db-cleanup-report.json`;
    a.click();
    URL.revokeObjectURL(url);
    onNotify("success", tr(dict, "toasts.export_ok"));
  };

  const totals = useMemo(() => {
    const l1 = scanRes?.total_level1_bytes ?? 0;
    const l2 = scanRes?.total_level2_bytes ?? 0;
    const l3 = scanRes?.total_level3_bytes ?? 0;
    const rem = (orphansRes?.major_update_remnants ?? []).reduce((acc, r) => acc + r.bytes, 0);
    const total = Math.max(1, l1 + l2 + l3 + rem);
    return {
      l1,
      l2,
      l3,
      rem,
      sum: l1 + l2 + l3 + rem,
      p1: (l1 / total) * 100,
      p2: (l2 / total) * 100,
      p3: (l3 / total) * 100,
      prem: (rem / total) * 100,
    };
  }, [scanRes, orphansRes]);

  const level1Targets = (scanRes?.targets ?? []).filter((t) => t.level === 1);
  const level2Targets = (scanRes?.targets ?? []).filter((t) => t.level === 2);
  const level3Targets = (scanRes?.targets ?? []).filter((t) => t.level === 3);

  const renderTargetCard = (t: CleanupTargetScan) => {
    const checked = selectedTargets.includes(t.id);
    const text = t.i18n[lang] ?? t.i18n["en"] ?? { name: t.id, info_drawer: "" };
    const disabled = t.blocked_reason === "laptop_shield" || t.blocked_reason === "reboot_pending";
    return (
      <div
        key={t.id}
        className="p-3.5 rounded-xl border flex flex-col justify-between gap-3"
        style={{
          backgroundColor: checked ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
          borderColor: disabled ? "rgba(245,158,11,0.45)" : checked ? accentColor : "var(--border-subtle)",
          opacity: disabled ? 0.72 : 1,
        }}
      >
        <div className="flex items-start justify-between gap-2">
          <button
            type="button"
            disabled={disabled}
            onClick={() => toggleTarget(t.id)}
            className="flex items-start gap-2.5 text-left min-w-0 flex-1 cursor-pointer disabled:cursor-not-allowed"
          >
            <div
              className="w-4 h-4 mt-0.5 rounded border flex items-center justify-center shrink-0"
              style={{
                backgroundColor: checked && !disabled ? accentColor : "var(--bg-inset)",
                borderColor: checked && !disabled ? accentColor : "var(--border-subtle)",
              }}
            >
              {checked && !disabled && (
                <Check
                  className="w-3 h-3 stroke-[3]"
                  style={{ color: getContrastInk(accentColor) }}
                />
              )}
            </div>
            <div className="min-w-0">
              <div className="text-xs font-semibold leading-snug">{text.name}</div>
              <div className="text-[11px] font-mono-tech mt-0.5" style={{ color: "var(--text-secondary)" }}>
                {formatBytes(t.bytes)} · {t.file_count} files
              </div>
            </div>
          </button>

          <button
            type="button"
            onClick={() => setDrawerTarget(t)}
            aria-label={tr(dict, "cleanup_ui.drawer_title")}
            className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5 shrink-0"
            style={{ borderColor: "var(--border-subtle)", color: "var(--accent-ink)" }}
          >
            <Info className="w-3.5 h-3.5" />
          </button>
        </div>

        {(t.blocked_reason || t.extra_note) && (
          <div className="text-[10px] font-mono-tech px-2 py-1 rounded bg-white/5 text-amber-300 truncate">
            {t.blocked_reason === "laptop_shield"
              ? tr(dict, "cleanup_ui.blocked_laptop")
              : t.blocked_reason === "reboot_pending"
              ? tr(dict, "cleanup_ui.blocked_reboot")
              : t.extra_note}
          </div>
        )}
      </div>
    );
  };

  return (
    <div className="space-y-5">
      {/* Header + Hero Storage Bar */}
      <div
        className="p-5 rounded-2xl border space-y-4"
        style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div>
            <h2 className="text-lg font-semibold flex items-center gap-2">
              <Sparkles className="w-5 h-5" style={{ color: accentColor }} />
              {tr(dict, "cleanup_ui.title")}
            </h2>
            <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "cleanup_ui.subtitle")}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <select
              value={selectedPreset}
              onChange={(e) => void handleApplyPreset(e.target.value)}
              className="px-3 py-1.5 rounded-xl border text-xs outline-none"
              style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
            >
              <option value="">{tr(dict, "cleanup_ui.preset_label")} {tr(dict, "cleanup_ui.preset_none")}</option>
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {tr(dict, `${p.i18n_key}.name`, p.id)}
                </option>
              ))}
            </select>

            <button
              onClick={handleExportReport}
              disabled={!scanRes}
              className="px-3 py-1.5 rounded-xl border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-50"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <Download className="w-3.5 h-3.5" style={{ color: accentColor }} />
              {tr(dict, "cleanup_ui.export_report_btn")}
            </button>

            <button
              onClick={() => void runFullScan()}
              disabled={scanning}
              className="px-4 py-1.5 rounded-xl text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {scanning ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Radar className="w-3.5 h-3.5" />}
              {scanning ? tr(dict, "cleanup_ui.analyzing_btn") : tr(dict, "cleanup_ui.analyze_btn")}
            </button>
          </div>
        </div>

        {/* Animated GB Counter + Segmented Bar */}
        <div className="space-y-2">
          <div className="flex flex-wrap items-baseline justify-between gap-2">
            <span className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "cleanup_ui.recoverable_label")}
            </span>
            <motion.span
              key={totals.sum}
              initial={{ scale: 0.94, opacity: 0.6 }}
              animate={{ scale: 1, opacity: 1 }}
              className="text-xl font-bold font-mono-tech"
              style={{ color: "var(--accent-ink)" }}
            >
              {formatBytes(totals.sum)}
            </motion.span>
          </div>
          <div className="h-2.5 w-full rounded-full overflow-hidden flex bg-black/35 border border-white/10">
            <div style={{ width: `${totals.p1}%`, backgroundColor: "#10B981" }} title={`L1: ${formatBytes(totals.l1)}`} />
            <div style={{ width: `${totals.p2}%`, backgroundColor: "#F59E0B" }} title={`L2: ${formatBytes(totals.l2)}`} />
            <div style={{ width: `${totals.p3}%`, backgroundColor: "#06B6D4" }} title={`L3: ${formatBytes(totals.l3)}`} />
            <div style={{ width: `${totals.prem}%`, backgroundColor: "#F43F5E" }} title={`Remnants: ${formatBytes(totals.rem)}`} />
          </div>
          <div className="flex flex-wrap gap-4 text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            <span className="flex items-center gap-1.5"><span className="w-2 h-2 rounded-full bg-emerald-500" />L1: {formatBytes(totals.l1)}</span>
            <span className="flex items-center gap-1.5"><span className="w-2 h-2 rounded-full bg-amber-500" />L2: {formatBytes(totals.l2)}</span>
            <span className="flex items-center gap-1.5"><span className="w-2 h-2 rounded-full bg-cyan-500" />Shaders L3: {formatBytes(totals.l3)}</span>
            <span className="flex items-center gap-1.5"><span className="w-2 h-2 rounded-full bg-rose-500" />Windows.old: {formatBytes(totals.rem)}</span>
          </div>
        </div>

        <div className="px-3 py-2 rounded-xl border border-emerald-500/30 bg-emerald-500/10 flex items-center gap-2 text-[11px] text-emerald-300">
          <ShieldCheck className="w-4 h-4 shrink-0" />
          <span>{tr(dict, "cleanup_ui.never_deleted_banner")}</span>
        </div>
      </div>

      {/* 4 Sub-Tabs */}
      <div role="tablist" aria-label={tr(dict, "cleanup_ui.title")} className="flex flex-wrap gap-2">
        {(
          [
            ["scanner", tr(dict, "cleanup_ui.tab_scanner"), Trash2],
            ["debloat", tr(dict, "cleanup_ui.tab_debloat"), PackageMinus],
            ["orphans", tr(dict, "cleanup_ui.tab_orphans"), FolderSearch],
            ["heavy_folders", lang === "es" ? "Carpetas Pesadas" : "Heavy Folders", HardDrive],
          ] as const
        ).map(([id, label, Icon]) => {
          const active = subTab === id;
          return (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => setSubTab(id)}
              className="px-4 py-2 rounded-xl border text-xs font-medium flex items-center gap-2 cursor-pointer"
              style={{
                backgroundColor: active ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                borderColor: active ? accentColor : "var(--border-subtle)",
                color: active ? "var(--text-primary)" : "var(--text-secondary)",
              }}
            >
              <Icon className="w-3.5 h-3.5" style={{ color: active ? accentColor : undefined }} />
              {label}
            </button>
          );
        })}
      </div>

      {/* Live Task Progress Banner across all Cleanup/Debloat sub-tabs */}
      {cleanupTaskRunning && (
        <div
          className="p-3.5 rounded-xl border space-y-2"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: accentColor }}
        >
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex items-center gap-2 font-medium min-w-0">
              <Loader2 className="w-4 h-4 animate-spin shrink-0" style={{ color: accentColor }} />
              <span className="truncate">{activeTask?.title || tr(dict, "cleanup_ui.appx_removing_btn")}</span>
              {activeTask?.currentLabel && (
                <span className="font-mono-tech truncate" style={{ color: "var(--text-secondary)" }}>
                  — {activeTask.currentLabel}
                </span>
              )}
            </div>
            {activeTask && activeTask.total > 0 && (
              <span className="font-mono-tech text-[11px] shrink-0" style={{ color: "var(--accent-ink)" }}>
                {activeTask.current}/{activeTask.total} ({Math.min(100, Math.round((activeTask.current / activeTask.total) * 100))}%)
              </span>
            )}
          </div>
          <div className="h-1.5 w-full rounded-full bg-white/10 overflow-hidden">
            {activeTask && activeTask.total > 0 && activeTask.current > 0 ? (
              <div
                className="h-full transition-all duration-300 ease-out"
                style={{
                  width: `${Math.min(100, Math.round((activeTask.current / activeTask.total) * 100))}%`,
                  backgroundColor: accentColor,
                }}
              />
            ) : (
              <div className="h-full progress-indeterminate-bar" style={{ backgroundColor: accentColor }} />
            )}
          </div>
        </div>
      )}

      {/* Sub-view 1: Scanner */}
      {subTab === "scanner" && (
        <div className="space-y-5">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <label className="flex items-center gap-2 text-xs cursor-pointer">
              <input
                type="checkbox"
                checked={scheduleReboot}
                onChange={(e) => setScheduleReboot(e.target.checked)}
              />
              <span>{tr(dict, "cleanup_ui.schedule_reboot_label")}</span>
            </label>

            <button
              disabled={executingClean || selectedTargets.length === 0}
              onClick={() => setConfirmCleanModal(true)}
              className="px-4 py-2 rounded-xl text-xs font-semibold flex items-center gap-2 cursor-pointer disabled:opacity-50"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {executingClean ? <Loader2 className="w-4 h-4 animate-spin" /> : <Trash2 className="w-4 h-4" />}
              {executingClean
                ? tr(dict, "cleanup_ui.cleaning_btn")
                : `${tr(dict, "cleanup_ui.clean_selected_btn")} (${selectedTargets.length})`}
            </button>
          </div>

          {scanningTargets && !scanRes ? (
            <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
              {Array.from({ length: 8 }).map((_, i) => (
                <div key={i} className="h-20 rounded-xl border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
              ))}
            </div>
          ) : (
            <>
              <section className="space-y-2">
                <h3 className="text-xs font-mono-tech uppercase text-emerald-400">
                  {tr(dict, "cleanup_ui.level1_title")}
                </h3>
                <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
                  {level1Targets.map(renderTargetCard)}
                </div>
              </section>

              <section className="space-y-2">
                <h3 className="text-xs font-mono-tech uppercase text-amber-400">
                  {tr(dict, "cleanup_ui.level2_title")}
                </h3>
                <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
                  {level2Targets.map(renderTargetCard)}
                </div>
              </section>

              <section className="space-y-2">
                <h3 className="text-xs font-mono-tech uppercase text-cyan-400 flex items-center gap-2">
                  <Flame className="w-3.5 h-3.5" />
                  {tr(dict, "cleanup_ui.level3_title")}
                </h3>
                <div className="grid gap-3 grid-cols-1">
                  {level3Targets.map(renderTargetCard)}
                </div>
              </section>
            </>
          )}
        </div>
      )}

      {/* Sub-view 2: AppX & OEM Debloater */}
      {subTab === "debloat" && (
        <div className="space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <label className="flex items-center gap-2 text-xs cursor-pointer">
              <input
                type="checkbox"
                checked={allowOneDriveFiles}
                onChange={(e) => {
                  const allow = e.target.checked;
                  setAllowOneDriveFiles(allow);
                  if (!allow && appxRes) {
                    const odBlocked = new Set(
                      appxRes.items
                        .filter((i) => i.blocked_reason === "onedrive_local_files")
                        .map((i) => i.id)
                    );
                    if (odBlocked.size > 0) {
                      setSelectedAppx((prev) => prev.filter((id) => !odBlocked.has(id)));
                    }
                  }
                }}
              />
              <span>{tr(dict, "cleanup_ui.appx_allow_onedrive")}</span>
            </label>

            <button
              disabled={cleanupTaskRunning || selectedAppx.length === 0}
              onClick={() => void handleRemoveAppx()}
              className="px-4 py-2 rounded-xl text-xs font-semibold flex items-center gap-2 cursor-pointer disabled:opacity-50"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {cleanupTaskRunning ? <Loader2 className="w-4 h-4 animate-spin" /> : <PackageMinus className="w-4 h-4" />}
              {cleanupTaskRunning
                ? tr(dict, "cleanup_ui.appx_removing_btn")
                : `${tr(dict, "cleanup_ui.appx_remove_btn")} (${selectedAppx.length})`}
            </button>
          </div>

          {system.cpu.ryzen_x3d_protection_active && (
            <div className="px-3 py-2 rounded-xl border border-amber-500/40 bg-amber-500/10 text-xs text-amber-300 flex items-center gap-2">
              <ShieldAlert className="w-4 h-4 shrink-0" />
              <span>{tr(dict, "cleanup_ui.appx_ryzen_x3d")}</span>
            </div>
          )}

          <div
            className="rounded-xl border overflow-hidden"
            style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
          >
            <button
              onClick={() => setShowBlacklist((v) => !v)}
              className="w-full px-4 py-2.5 flex items-center justify-between text-xs font-semibold cursor-pointer hover:bg-white/5"
            >
              <span className="flex items-center gap-2 text-emerald-400">
                <ShieldCheck className="w-4 h-4" />
                {tr(dict, "cleanup_ui.appx_blacklist_title")}
              </span>
              <ChevronDown className={`w-4 h-4 transition-transform ${showBlacklist ? "rotate-180" : ""}`} />
            </button>
            {showBlacklist && appxRes && (
              <div className="px-4 pb-3 flex flex-wrap gap-1.5 text-[11px] font-mono-tech">
                {appxRes.immutable_blacklist.map((b) => (
                  <span key={b} className="px-2 py-0.5 rounded bg-emerald-500/10 text-emerald-300 border border-emerald-500/25">
                    {b}
                  </span>
                ))}
              </div>
            )}
          </div>

          {[1, 2, 3].map((tier) => {
            const tierItems = (appxRes?.items ?? []).filter((i) => i.tier === tier);
            const titleKey =
              tier === 1
                ? "cleanup_ui.appx_tier1"
                : tier === 2
                ? "cleanup_ui.appx_tier2"
                : "cleanup_ui.appx_tier3";
            return (
              <section key={tier} className="space-y-2">
                <h3 className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, titleKey)}
                </h3>
                <div className="grid gap-2.5 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
                  {tierItems.map((item) => {
                    const checked = selectedAppx.includes(item.id);
                    const t = item.i18n[lang] ?? item.i18n["en"] ?? { name: item.id, desc: "" };
                    const lockedByOneDrive = item.blocked_reason === "onedrive_local_files" && !allowOneDriveFiles;
                    const lockedByGuard = Boolean(item.blocked_reason) && item.blocked_reason !== "onedrive_local_files";
                    const locked = lockedByOneDrive || lockedByGuard;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        disabled={locked}
                        onClick={() => toggleAppx(item.id)}
                        className="p-3.5 rounded-xl border text-left flex items-start gap-2.5 cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed"
                        style={{
                          backgroundColor: checked ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                          borderColor: lockedByGuard
                            ? "rgba(16, 185, 129, 0.4)"
                            : checked
                            ? accentColor
                            : "var(--border-subtle)",
                        }}
                      >
                        <div
                          className="w-4 h-4 mt-0.5 rounded border flex items-center justify-center shrink-0"
                          style={{
                            backgroundColor: checked && !locked ? accentColor : "var(--bg-inset)",
                            borderColor: checked && !locked ? accentColor : "var(--border-subtle)",
                          }}
                        >
                          {checked && !locked && (
                            <Check
                              className="w-3 h-3 stroke-[3]"
                              style={{ color: getContrastInk(accentColor) }}
                            />
                          )}
                        </div>
                        <div className="min-w-0 flex-1 space-y-1">
                          <div className="flex items-center justify-between gap-2">
                            <span className="text-xs font-semibold truncate">{t.name}</span>
                            <span
                              className={`text-[10px] font-mono-tech px-1.5 py-0.5 rounded shrink-0 ${
                                item.installed ? "bg-cyan-500/15 text-cyan-300" : "bg-white/5 text-slate-400"
                              }`}
                            >
                              {item.installed ? tr(dict, "cleanup_ui.appx_installed") : tr(dict, "cleanup_ui.appx_not_installed")}
                            </span>
                          </div>
                          <p className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
                            {t.desc}
                          </p>
                          {lockedByOneDrive && (
                            <div className="text-[10px] text-amber-400 font-mono-tech">
                              {tr(dict, "cleanup_ui.appx_blocked_onedrive")}
                            </div>
                          )}
                          {lockedByGuard && (
                            <div className="text-[10px] text-emerald-400 font-mono-tech">
                              {item.blocked_reason === "ryzen_x3d"
                                ? tr(dict, "cleanup_ui.appx_ryzen_x3d")
                                : tr(dict, "cleanup_ui.appx_blacklist_title")}
                            </div>
                          )}
                          {item.id === "edge_browser_safe" && item.installed && appxRes?.has_alternative_browser === false && (
                            <div className="text-[10px] text-amber-400 font-mono-tech">
                              {tr(dict, "cleanup_ui.edge_no_alt_browser_warn")}
                            </div>
                          )}
                        </div>
                      </button>
                    );
                  })}
                </div>
              </section>
            );
          })}

          {coreApps.length > 0 && (
            <section className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
              <div>
                <h3 className="text-xs font-semibold flex items-center gap-2">
                  <RotateCcw className="w-4 h-4" style={{ color: accentColor }} />
                  {lang === "es"
                    ? "Restaurar Apps Esenciales de Microsoft Store (1 Clic)"
                    : "Restore Core Microsoft Store Apps (1-Click)"}
                </h3>
                <p className="text-[11px] mt-0.5" style={{ color: "var(--text-secondary)" }}>
                  {lang === "es"
                    ? "Re-registra manifiestos locales o reinstala Store, Fotos, Calculadora, Recortes o Game Bar si faltan."
                    : "Re-registers local AppX manifests or reinstalls Store, Photos, Calculator, Snipping Tool or Game Bar if missing."}
                </p>
              </div>
              <div className="grid gap-2 grid-cols-[repeat(auto-fit,minmax(240px,1fr))]">
                {coreApps.map((app) => (
                  <div
                    key={app.id}
                    className="p-3 rounded-xl border flex items-center justify-between gap-2.5"
                    style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="min-w-0">
                      <div className="text-xs font-semibold truncate">
                        {lang === "es" ? app.name_es : app.name_en}
                      </div>
                      <div className="text-[10px] font-mono-tech mt-0.5">
                        <span className={app.installed ? "text-emerald-400" : "text-amber-400"}>
                          {app.installed
                            ? lang === "es"
                              ? "Instalada"
                              : "Installed"
                            : lang === "es"
                            ? "Faltante"
                            : "Missing"}
                        </span>
                      </div>
                    </div>
                    <button
                      type="button"
                      disabled={restoringAppId !== null}
                      onClick={async () => {
                        setRestoringAppId(app.id);
                        onStartTask(`Restore ${app.id}`, 1);
                        try {
                          const step = await restoreCoreApp(app.id, dryRun);
                          onReportLogs([
                            {
                              tweak_id: step.target_id,
                              action_summary: step.detail,
                              success: step.success,
                              dry_run: step.dry_run,
                            },
                          ]);
                          if (!dryRun) {
                            setCoreApps(await listRestorableCoreApps());
                          }
                        } catch (err) {
                          onReportLogs([
                            { tweak_id: app.id, action_summary: String(err), success: false, dry_run: dryRun },
                          ]);
                        } finally {
                          setRestoringAppId(null);
                        }
                      }}
                      className="px-2.5 py-1 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/5 disabled:opacity-50 shrink-0"
                      style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                    >
                      {restoringAppId === app.id
                        ? "..."
                        : lang === "es"
                        ? "Restaurar"
                        : "Restore"}
                    </button>
                  </div>
                ))}
              </div>
            </section>
          )}
        </div>
      )}

      {/* Sub-view 4: Top Heavy Folders Analyzer (Read-Only) */}
      {subTab === "heavy_folders" && (
        <div className="space-y-4">
          <div className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 className="text-sm font-semibold flex items-center gap-2">
                  <HardDrive className="w-4 h-4" style={{ color: accentColor }} />
                  {lang === "es"
                    ? "Analizador de Carpetas Más Pesadas (Solo Lectura)"
                    : "Top Heavy Folders Disk Analyzer (Read-Only)"}
                </h3>
                <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
                  {lang === "es"
                    ? "Detecta en segundos qué subcarpetas ocupan más espacio en tu unidad sin modificar ni borrar archivos."
                    : "Quickly identifies the largest folders under a root path without modifying or deleting files."}
                </p>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {["C:\\Users", "C:\\Program Files", "C:\\Program Files (x86)", "C:\\"].map((preset) => (
                <button
                  key={preset}
                  type="button"
                  onClick={() => setHeavyRoot(preset)}
                  className="px-2.5 py-1 rounded-lg border text-[11px] font-mono-tech cursor-pointer"
                  style={{
                    backgroundColor: heavyRoot === preset ? `${accentColor}20` : "var(--bg-inset)",
                    borderColor: heavyRoot === preset ? accentColor : "var(--border-subtle)",
                    color: heavyRoot === preset ? "var(--accent-ink)" : "var(--text-secondary)",
                  }}
                >
                  {preset}
                </button>
              ))}
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <input
                value={heavyRoot}
                onChange={(e) => setHeavyRoot(e.target.value)}
                className="flex-1 min-w-[220px] px-3 py-1.5 rounded-lg border text-xs font-mono-tech outline-none"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              />
              <button
                type="button"
                onClick={async () => {
                  try {
                    const p = await pickPath("folder");
                    if (p) setHeavyRoot(p);
                  } catch {
                    // ignore
                  }
                }}
                className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <FolderOpen className="w-3.5 h-3.5" style={{ color: accentColor }} />
                {lang === "es" ? "Elegir..." : "Browse..."}
              </button>
              <button
                type="button"
                disabled={scanningHeavy}
                onClick={async () => {
                  setScanningHeavy(true);
                  try {
                    setHeavyReport(await scanHeavyFolders(heavyRoot, 15));
                  } catch (err) {
                    onNotify("error", tr(dict, "toasts.apply_err"), String(err));
                  } finally {
                    setScanningHeavy(false);
                  }
                }}
                className="px-4 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
                style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
              >
                {scanningHeavy ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Radar className="w-3.5 h-3.5" />}
                {lang === "es" ? "Analizar carpetas" : "Scan folders"}
              </button>
            </div>
          </div>

          {heavyReport && (
            <div className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs font-mono-tech">
                <span>
                  {formatBytes(heavyReport.total_scanned_bytes)} · {heavyReport.total_files.toLocaleString()} files · {heavyReport.elapsed_ms} ms
                </span>
                {heavyReport.truncated && (
                  <span className="text-amber-400">
                    {lang === "es" ? "Límite de seguridad alcanzado" : "Safety traversal cap reached"}
                  </span>
                )}
              </div>

              <div className="space-y-2">
                {heavyReport.folders.map((f) => (
                  <div
                    key={f.path}
                    className="p-3 rounded-lg border space-y-1.5"
                    style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-center justify-between gap-2 text-xs">
                      <span className="font-mono-tech truncate" title={f.path}>{f.name}</span>
                      <div className="flex items-center gap-2 shrink-0 font-mono-tech">
                        <span>{formatBytes(f.bytes)} ({f.percent_of_scanned.toFixed(1)}%)</span>
                        <button
                          type="button"
                          aria-label={`Copy ${f.path}`}
                          onClick={() => {
                            void navigator.clipboard.writeText(f.path);
                            onNotify("info", lang === "es" ? "Ruta copiada" : "Path copied", f.path);
                          }}
                          className="p-1 rounded hover:bg-white/10 cursor-pointer"
                        >
                          <Copy className="w-3 h-3" />
                        </button>
                      </div>
                    </div>
                    <div className="h-1.5 rounded-full bg-white/5 overflow-hidden">
                      <div
                        className="h-full rounded-full"
                        style={{
                          width: `${Math.min(100, Math.max(2, f.percent_of_scanned))}%`,
                          backgroundColor: accentColor,
                        }}
                      />
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Sub-view 3: Orphans & Servicing */}
      {subTab === "orphans" && (
        <div className="space-y-5">
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
            {/* WinSxS DISM */}
            <div className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
              <div className="text-sm font-semibold flex items-center gap-2">
                <HardDrive className="w-4 h-4" style={{ color: accentColor }} />
                {tr(dict, "cleanup_ui.winsxs_title")}
              </div>
              <div className="flex flex-wrap gap-2">
                <button
                  disabled={busyServicing !== null}
                  onClick={() => void handleServicing("winsxs_safe", false)}
                  className="px-3.5 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-60"
                  style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                >
                  {busyServicing === "winsxs_safe" && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                  {tr(dict, "cleanup_ui.winsxs_safe_btn")}
                </button>
                <button
                  disabled={busyServicing !== null || !confirmResetBase}
                  onClick={() => void handleServicing("winsxs_resetbase", true)}
                  className="px-3.5 py-1.5 rounded-lg border border-rose-500/60 text-rose-400 text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-rose-500/10 disabled:opacity-50"
                >
                  {busyServicing === "winsxs_resetbase" && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                  {tr(dict, "cleanup_ui.winsxs_reset_btn")}
                </button>
              </div>
              <label className="flex items-center gap-2 text-[11px] cursor-pointer text-amber-300">
                <input type="checkbox" checked={confirmResetBase} onChange={(e) => setConfirmResetBase(e.target.checked)} />
                <span>{tr(dict, "cleanup_ui.winsxs_reset_warn")}</span>
              </label>
            </div>

            {/* SSD-safe Monthly Task */}
            <div className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
              <div className="text-sm font-semibold flex items-center gap-2">
                <CalendarClock className="w-4 h-4 text-emerald-400" />
                {tr(dict, "cleanup_ui.monthly_task_title")}
              </div>
              <p className="text-xs" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "cleanup_ui.monthly_task_desc")}
              </p>
              <button
                disabled={busyServicing !== null}
                onClick={() =>
                  void handleServicing(
                    orphansRes?.monthly_task_enabled ? "toggle_monthly_task_off" : "toggle_monthly_task_on",
                    false
                  )
                }
                className="px-3.5 py-1.5 rounded-lg border text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
                style={{
                  borderColor: orphansRes?.monthly_task_enabled ? "#F43F5E" : "#10B981",
                  color: orphansRes?.monthly_task_enabled ? "var(--tone-rose)" : "var(--tone-emerald)",
                }}
              >
                {orphansRes?.monthly_task_enabled
                  ? tr(dict, "cleanup_ui.monthly_disable_btn")
                  : tr(dict, "cleanup_ui.monthly_enable_btn")}
              </button>
            </div>
          </div>

          {/* Windows.old Remnants */}
          {(orphansRes?.major_update_remnants ?? []).length > 0 && (
            <div className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-sm font-semibold">{tr(dict, "cleanup_ui.windows_old_title")}</span>
                <button
                  disabled={busyServicing !== null}
                  onClick={() => void handleServicing("windows_old", confirmYoungWinOld)}
                  className="px-3.5 py-1.5 rounded-lg text-xs font-semibold bg-rose-500 text-white cursor-pointer"
                >
                  {tr(dict, "cleanup_ui.windows_old_btn")}
                </button>
              </div>
              <div className="space-y-1 text-xs font-mono-tech">
                {orphansRes?.major_update_remnants.map((r) => (
                  <div key={r.path} className="flex justify-between gap-2">
                    <span>{r.path} ({formatBytes(r.bytes)})</span>
                    <span className={r.safe_age_reached ? "text-emerald-400" : "text-amber-400"}>
                      {r.age_days ?? 0}d — {r.safe_age_reached ? tr(dict, "cleanup_ui.windows_old_age_ok") : tr(dict, "cleanup_ui.windows_old_age_young")}
                    </span>
                  </div>
                ))}
              </div>
              {orphansRes?.major_update_remnants.some((r) => !r.safe_age_reached) && (
                <label className="flex items-center gap-2 text-xs text-amber-300 cursor-pointer">
                  <input type="checkbox" checked={confirmYoungWinOld} onChange={(e) => setConfirmYoungWinOld(e.target.checked)} />
                  <span>{tr(dict, "cleanup_ui.windows_old_age_young")}</span>
                </label>
              )}
            </div>
          )}

          {/* Passive Orphan Scanner */}
          <section className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
            <div>
              <div className="text-sm font-semibold">{tr(dict, "cleanup_ui.orphans_list_title")}</div>
              <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "cleanup_ui.orphans_list_desc")}
              </p>
            </div>
            <div className="space-y-1.5 max-h-64 overflow-y-auto">
              {(orphansRes?.orphan_candidates ?? []).length === 0 ? (
                <div className="text-xs px-3 py-3 rounded-lg border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}>
                  {scanningOrphans
                    ? tr(dict, "cleanup_ui.analyzing_btn")
                    : tr(dict, "cleanup_ui.orphans_empty", "No stale orphan folders (>30 days) detected.")}
                </div>
              ) : (orphansRes?.orphan_candidates ?? []).map((o) => (
                <div
                  key={o.path}
                  className="px-3 py-2 rounded-lg border flex flex-wrap items-center justify-between gap-2 text-xs"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="min-w-0">
                    <div className="font-semibold truncate">{o.name} <span className="font-mono-tech opacity-70">({o.root_label})</span></div>
                    <div className="text-[11px] font-mono-tech truncate select-text" style={{ color: "var(--text-secondary)" }}>
                      {formatBytes(o.bytes)} · {o.last_modified} · {o.path}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    <button
                      onClick={() => void handleOrphanAction(o.path, "open")}
                      className="px-2.5 py-1 rounded border text-[11px] flex items-center gap-1 cursor-pointer hover:bg-white/5"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <ExternalLink className="w-3 h-3" />
                      {tr(dict, "cleanup_ui.open_folder_btn")}
                    </button>
                    <button
                      onClick={() => void handleOrphanAction(o.path, "recycle")}
                      className="px-2.5 py-1 rounded border border-rose-500/50 text-rose-400 text-[11px] flex items-center gap-1 cursor-pointer hover:bg-rose-500/10"
                    >
                      <Trash2 className="w-3 h-3" />
                      {tr(dict, "cleanup_ui.send_recycle_btn")}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </section>

          {/* OEM Drivers pnputil */}
          <section className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
            <div className="text-sm font-semibold">{tr(dict, "cleanup_ui.oem_drivers_title")}</div>
            <div className="space-y-1.5 max-h-56 overflow-y-auto">
              {(orphansRes?.oem_drivers ?? []).length === 0 ? (
                <div className="text-xs px-3 py-3 rounded-lg border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}>
                  {scanningOrphans
                    ? tr(dict, "cleanup_ui.analyzing_btn")
                    : tr(dict, "cleanup_ui.oem_empty", "No duplicate superseded OEM drivers detected.")}
                </div>
              ) : (orphansRes?.oem_drivers ?? []).map((d) => (
                <div
                  key={d.published_name}
                  className="px-3 py-2 rounded-lg border flex items-center justify-between gap-2 text-xs"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="min-w-0 font-mono-tech">
                    <span className="font-semibold text-cyan-300">{d.published_name}</span> · {d.provider_name} · {d.original_name} ({d.class_name})
                  </div>
                  <button
                    disabled={busyServicing !== null}
                    onClick={() => void handleServicing(`delete_oem_driver:${d.published_name}`, false)}
                    className="px-2.5 py-1 rounded border border-amber-500/40 text-amber-300 text-[11px] cursor-pointer hover:bg-amber-500/10 shrink-0"
                  >
                    {tr(dict, "cleanup_ui.oem_delete_btn")}
                  </button>
                </div>
              ))}
            </div>
          </section>
        </div>
      )}

      {/* Confirmation Modal */}
      {confirmCleanModal && (
        <div
          onClick={() => setConfirmCleanModal(false)}
          className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="cleanup-confirm-title"
            onClick={(e) => e.stopPropagation()}
            className="max-w-md w-full p-6 rounded-2xl border space-y-4"
            style={{ backgroundColor: "var(--bg-panel)", borderColor: accentColor }}
          >
            <div className="flex items-center gap-2 font-semibold" style={{ color: "var(--accent-ink)" }}>
              <AlertTriangle className="w-5 h-5" />
              <span id="cleanup-confirm-title">{tr(dict, "cleanup_ui.confirm_title")} ({selectedTargets.length})</span>
            </div>
            <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {dryRun ? tr(dict, "cleanup_ui.confirm_body_dry") : tr(dict, "cleanup_ui.confirm_body_live")}
            </p>
            <div className="flex justify-end gap-2">
              <button
                onClick={() => setConfirmCleanModal(false)}
                className="px-4 py-2 rounded-lg border text-xs cursor-pointer"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                {tr(dict, "cleanup_ui.cancel")}
              </button>
              <button
                onClick={() => void handleExecuteCleanup()}
                className="px-4 py-2 rounded-lg text-xs font-semibold cursor-pointer"
                style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
              >
                {tr(dict, "cleanup_ui.confirm_run")}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Slide-over Info Drawer */}
      <AnimatePresence>
        {drawerTarget && (
          <>
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              onClick={() => setDrawerTarget(null)}
              className="fixed inset-0 z-40 bg-black/50"
            />
            <motion.aside
              role="dialog"
              aria-modal="true"
              initial={{ x: "100%" }}
              animate={{ x: 0 }}
              exit={{ x: "100%" }}
              transition={{ type: "spring", stiffness: 360, damping: 32 }}
              className="fixed top-0 right-0 bottom-0 z-50 w-full max-w-md border-l p-6 overflow-y-auto space-y-4 shadow-2xl"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: accentColor }}
            >
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="text-[11px] font-mono-tech uppercase" style={{ color: "var(--accent-ink)" }}>
                    {tr(dict, "cleanup_ui.drawer_title")}
                  </div>
                  <h3 className="text-base font-semibold mt-0.5">
                    {(drawerTarget.i18n[lang] ?? drawerTarget.i18n["en"])?.name ?? drawerTarget.id}
                  </h3>
                </div>
                <button
                  type="button"
                  onClick={() => setDrawerTarget(null)}
                  aria-label={tr(dict, "modals.global_revert.close_btn", "Close")}
                  className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <X className="w-4 h-4" />
                </button>
              </div>
              <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                {(drawerTarget.i18n[lang] ?? drawerTarget.i18n["en"])?.info_drawer}
              </p>
              {drawerTarget.requires_service_stop.length > 0 && (
                <div className="space-y-1">
                  <div className="text-[11px] font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
                    {tr(dict, "cleanup_ui.drawer_services")}
                  </div>
                  <div className="flex gap-1.5 flex-wrap font-mono-tech text-xs">
                    {drawerTarget.requires_service_stop.map((s) => (
                      <span key={s} className="px-2 py-0.5 rounded bg-white/5 border border-white/10">
                        {s}
                      </span>
                    ))}
                  </div>
                </div>
              )}
              <div className="space-y-1">
                <div className="text-[11px] font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, "cleanup_ui.drawer_paths")}
                </div>
                <div className="space-y-1 font-mono-tech text-[11px] select-text" style={{ color: "var(--text-secondary)" }}>
                  {drawerTarget.resolved_paths.map((p) => (
                    <div key={p} className="p-2 rounded border break-all" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                      {p}
                    </div>
                  ))}
                </div>
              </div>
            </motion.aside>
          </>
        )}
      </AnimatePresence>
    </div>
  );
}
