import { useCallback, useEffect, useRef, useState } from "react";
import {
  CalendarClock,
  ExternalLink,
  Flame,
  FolderOpen,
  Globe,
  HardDrive,
  LayoutGrid,
  Loader2,
  Plus,
  Power,
  RefreshCw,
  Server,
  Shield,
  ShieldAlert,
  ShieldBan,
  ShieldCheck,
  Trash2,
  Wrench,
} from "lucide-react";
import type {
  ExecutionStepLog,
  ShaderCacheTarget,
  SsdTrimStatus,
  ToastTone,
  WindowsFeatureState,
} from "../types/winutility";
import {
  cleanShaderCaches,
  listDefenderExclusions,
  manageDefenderExclusion,
  openLegacyPanel,
  pickPath,
  probeSsdTrim,
  probeWindowsFeatures,
  runRepair,
  scanShaderCaches,
  toggleWindowsFeature,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk } from "../lib/themeColor";
import { StartupManagerPanel } from "./config/StartupManagerPanel";
import { NetworkDnsPanel } from "./config/NetworkDnsPanel";
import { ServicesManagerPanel } from "./config/ServicesManagerPanel";
import { ScheduledTasksPanel } from "./config/ScheduledTasksPanel";
import { HostsBlockerPanel } from "./config/HostsBlockerPanel";
import { GpoAuditPanel } from "./config/GpoAuditPanel";

interface ConfigRepairViewProps {
  dryRun: boolean;
  lang?: "es" | "en";
  dict: LocaleDict;
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

const REPAIRS = [
  "sfc_dism",
  "network_reset",
  "wu_reset",
  "ms_store_repair",
  "winget_reinstall",
  "winsxs_cleanup",
  "registry_daily_backup",
  "hpet_cleanup",
];

const FEATURES = [
  "wsl2",
  "sandbox",
  "hyper_v",
  "netfx3",
  "directplay",
  "nfs",
  "legacy_f8_boot",
  "openssh_server",
];

const LEGACY_PANELS = [
  "control",
  "sound",
  "power",
  "mouse",
  "firewall",
  "system",
  "network",
  "programs",
  "comp_mgmt",
  "dev_mgmt",
  "sys_restore",
  "task_sched",
  "services",
  "event_viewer",
];

type ConfigSubTab =
  | "startup"
  | "network"
  | "services"
  | "tasks"
  | "hosts"
  | "gpo"
  | "repairs"
  | "features";

export function ConfigRepairView({
  dryRun,
  lang = "es",
  dict,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: ConfigRepairViewProps) {
  const [subTab, setSubTab] = useState<ConfigSubTab>("startup");
  const [caches, setCaches] = useState<ShaderCacheTarget[]>([]);
  const [featureStates, setFeatureStates] = useState<Record<string, boolean | null>>({});
  const [scanning, setScanning] = useState(false);
  const [busyRepairId, setBusyRepairId] = useState<string | null>(null);
  const [cleaningShaders, setCleaningShaders] = useState(false);
  const [busyFeatureId, setBusyFeatureId] = useState<string | null>(null);
  const [openingPanelId, setOpeningPanelId] = useState<string | null>(null);
  const [trimStatus, setTrimStatus] = useState<SsdTrimStatus | null>(null);
  const [defenderPaths, setDefenderPaths] = useState<string[]>([]);
  const [defenderInput, setDefenderInput] = useState("");
  const [busyDefender, setBusyDefender] = useState(false);
  const dictRef = useRef(dict);
  dictRef.current = dict;

  const loadCaches = useCallback(() => {
    setScanning(true);
    scanShaderCaches()
      .then(setCaches)
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setScanning(false));
  }, [onNotify]);

  const loadFeatureStates = useCallback(() => {
    probeWindowsFeatures()
      .then((list: WindowsFeatureState[]) => {
        const map: Record<string, boolean | null> = {};
        for (const f of list) map[f.id] = f.enabled;
        setFeatureStates(map);
      })
      .catch(() => {});
  }, []);

  const loadStorageAndDefender = useCallback(() => {
    probeSsdTrim().then(setTrimStatus).catch(() => {});
    listDefenderExclusions().then(setDefenderPaths).catch(() => {});
  }, []);

  useEffect(() => {
    loadCaches();
    loadFeatureStates();
    loadStorageAndDefender();
  }, [loadCaches, loadFeatureStates, loadStorageAndDefender]);

  const handleDefenderAction = async (folder: string, add: boolean) => {
    if (!folder.trim()) return;
    setBusyDefender(true);
    onStartTask(tr(dict, "config_ui.defender_title"));
    try {
      const res = await manageDefenderExclusion(folder, add, dryRun);
      onReportLogs(
        res.logs.map((l) => ({
          tweak_id: "defender_exclusion",
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false
      );
      if (res.success && add) setDefenderInput("");
      if (!dryRun) loadStorageAndDefender();
    } catch (err) {
      onReportLogs(
        [{ tweak_id: "defender_exclusion", action_summary: String(err), success: false, dry_run: dryRun }],
        false
      );
    } finally {
      setBusyDefender(false);
    }
  };

  const handleCleanAllShaders = async () => {
    const ids = caches.filter((c) => c.exists && c.file_count > 0).map((c) => c.id);
    setCleaningShaders(true);
    onStartTask(tr(dict, "config_ui.shader_title"));
    try {
      const res = await cleanShaderCaches(ids, dryRun);
      onReportLogs(
        res.logs.map((l) => ({
          tweak_id: "shader_cache",
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false
      );
      if (!dryRun) loadCaches();
    } catch (err) {
      onReportLogs([{ tweak_id: "shader_cache", action_summary: String(err), success: false, dry_run: dryRun }], false);
    } finally {
      setCleaningShaders(false);
    }
  };

  const handleRepair = async (id: string) => {
    setBusyRepairId(id);
    onStartTask(tr(dict, `config_ui.repairs.${id}.title`, id));
    try {
      const res = await runRepair(id, dryRun);
      onReportLogs(
        res.logs.map((l) => ({
          tweak_id: id,
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false
      );
      if (!dryRun && id === "enable_ssd_trim") {
        loadStorageAndDefender();
      }
    } catch (err) {
      onReportLogs([{ tweak_id: id, action_summary: String(err), success: false, dry_run: dryRun }], false);
    } finally {
      setBusyRepairId(null);
    }
  };

  const handleFeature = async (id: string, enable: boolean) => {
    setBusyFeatureId(id);
    onStartTask(`${tr(dict, `config_ui.features.${id}`, id)} (${enable ? "ON" : "OFF"})`);
    try {
      const res = await toggleWindowsFeature(id, enable, dryRun);
      onReportLogs(
        res.logs.map((l) => ({
          tweak_id: id,
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false
      );
      if (!dryRun) loadFeatureStates();
    } catch (err) {
      onReportLogs([{ tweak_id: id, action_summary: String(err), success: false, dry_run: dryRun }], false);
    } finally {
      setBusyFeatureId(null);
    }
  };

  const handleOpenPanel = async (id: string) => {
    setOpeningPanelId(id);
    try {
      await openLegacyPanel(id);
      onNotify("info", tr(dict, "config_ui.panel_opened"), tr(dict, `config_ui.panels.${id}`, id));
    } catch (err) {
      onNotify("error", tr(dict, "toasts.apply_err"), String(err));
    } finally {
      setOpeningPanelId(null);
    }
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold text-balance">{tr(dict, "config_ui.title")}</h2>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "config_ui.subtitle")}
          </p>
        </div>

        <div
          role="tablist"
          aria-label={tr(dict, "config_ui.title")}
          className="inline-flex flex-wrap items-center gap-1 p-1 rounded-xl border"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: "var(--border-subtle)",
          }}
        >
          {(
            [
              { id: "startup", icon: Power, fallback: "Startup" },
              { id: "network", icon: Globe, fallback: "Network" },
              { id: "services", icon: Server, fallback: "Services" },
              { id: "tasks", icon: CalendarClock, fallback: lang === "es" ? "Tareas" : "Tasks" },
              { id: "hosts", icon: ShieldBan, fallback: "Hosts" },
              { id: "gpo", icon: ShieldAlert, fallback: lang === "es" ? "Auditor GPO" : "GPO Audit" },
              { id: "repairs", icon: Wrench, fallback: "Repairs" },
              { id: "features", icon: LayoutGrid, fallback: "Features" },
            ] as const
          ).map((tab) => {
            const Icon = tab.icon;
            const active = subTab === tab.id;
            const tabLabel =
              tab.id === "tasks" || tab.id === "hosts" || tab.id === "gpo"
                ? tab.fallback
                : tr(dict, `config_ui.tabs.${tab.id}`, tab.fallback);
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => setSubTab(tab.id)}
                className="px-3 py-1.5 rounded-lg text-xs font-medium flex items-center gap-1.5 cursor-pointer transition-colors hover:bg-white/5"
                style={{
                  backgroundColor: active ? `${accentColor}22` : "transparent",
                  color: active ? "var(--accent-ink)" : "var(--text-secondary)",
                }}
              >
                <Icon className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
                {tabLabel}
              </button>
            );
          })}
        </div>
      </div>

      {subTab === "startup" && (
        <StartupManagerPanel
          dryRun={dryRun}
          dict={dict}
          accentColor={accentColor}
          onStartTask={onStartTask}
          onNotify={onNotify}
          onReportLogs={onReportLogs}
        />
      )}

      {subTab === "network" && (
        <NetworkDnsPanel
          dryRun={dryRun}
          lang={lang}
          dict={dict}
          accentColor={accentColor}
          onStartTask={onStartTask}
          onNotify={onNotify}
          onReportLogs={onReportLogs}
        />
      )}

      {subTab === "services" && (
        <ServicesManagerPanel
          dryRun={dryRun}
          lang={lang}
          dict={dict}
          accentColor={accentColor}
          onStartTask={onStartTask}
          onNotify={onNotify}
          onReportLogs={onReportLogs}
        />
      )}

      {subTab === "tasks" && (
        <ScheduledTasksPanel
          dryRun={dryRun}
          lang={lang}
          accentColor={accentColor}
          onStartTask={onStartTask}
          onNotify={onNotify}
          onReportLogs={onReportLogs}
        />
      )}

      {subTab === "hosts" && (
        <HostsBlockerPanel
          dryRun={dryRun}
          lang={lang}
          accentColor={accentColor}
          onStartTask={onStartTask}
          onNotify={onNotify}
          onReportLogs={onReportLogs}
        />
      )}

      {subTab === "gpo" && (
        <GpoAuditPanel
          dryRun={dryRun}
          lang={lang}
          accentColor={accentColor}
          onStartTask={onStartTask}
          onNotify={onNotify}
          onReportLogs={onReportLogs}
        />
      )}

      {subTab === "repairs" && (
        <div className="space-y-6">
      {/* 1-Click Repairs */}
      <section className="space-y-2.5">
        <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "config_ui.repairs_title")}
        </div>
        <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(240px,1fr))]">
          {REPAIRS.map((id) => (
            <div
              key={id}
              className="p-4 rounded-xl border flex flex-col justify-between gap-3"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
            >
              <div className="space-y-1">
                <div className="text-sm font-semibold flex items-center gap-2">
                  <Wrench className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
                  {tr(dict, `config_ui.repairs.${id}.title`, id)}
                </div>
                <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, `config_ui.repairs.${id}.desc`)}
                </p>
              </div>
              <button
                disabled={busyRepairId === id}
                onClick={() => void handleRepair(id)}
                className="px-3 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5 self-start disabled:opacity-60"
                style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
              >
                {busyRepairId === id && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                {busyRepairId === id ? tr(dict, "config_ui.running_btn") : tr(dict, "config_ui.run_btn")}
              </button>
            </div>
          ))}
        </div>
      </section>

      {/* GPU Shader Cache Cleaner */}
      <section
        className="p-4 rounded-xl border space-y-3"
        style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div className="text-sm font-semibold flex items-center gap-2">
              <Flame className="w-4 h-4 text-amber-400" />
              {tr(dict, "config_ui.shader_title")}
            </div>
            <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "config_ui.shader_desc")}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={loadCaches}
              aria-label={tr(dict, "app.refresh_probe", "Refresh")}
              className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <RefreshCw className={`w-3.5 h-3.5 ${scanning ? "animate-spin" : ""}`} />
            </button>
            <button
              disabled={cleaningShaders || scanning}
              onClick={() => void handleCleanAllShaders()}
              className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {cleaningShaders && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              {tr(dict, "config_ui.clean_shaders_btn")}
            </button>
          </div>
        </div>
        <div className="grid gap-2 grid-cols-[repeat(auto-fit,minmax(230px,1fr))]">
          {scanning && caches.length === 0
            ? Array.from({ length: 4 }).map((_, idx) => (
                <div
                  key={idx}
                  className="h-14 rounded-lg border skeleton-shimmer"
                  style={{ borderColor: "var(--border-subtle)" }}
                />
              ))
            : caches.map((c) => (
                <div
                  key={c.id}
                  className="p-3 rounded-lg border text-xs space-y-1"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="font-semibold">{c.name}</div>
                  <div className="font-mono-tech text-[11px]" style={{ color: "var(--text-secondary)" }}>
                    {c.exists
                      ? `${(c.bytes / (1024 * 1024)).toFixed(1)} MB (${c.file_count} files)`
                      : tr(dict, "config_ui.not_present")}
                  </div>
                </div>
              ))}
        </div>
      </section>

      {/* Phase F: SSD TRIM Validator & Safe Defender Game Exclusions */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <section
          className="p-4 rounded-xl border space-y-3"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-start justify-between gap-2">
            <div>
              <div className="text-sm font-semibold flex items-center gap-2">
                <HardDrive className="w-4 h-4" style={{ color: "var(--accent-ink)" }} />
                {tr(dict, "config_ui.trim_title")}
              </div>
              <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "config_ui.trim_desc")}
              </p>
            </div>
            <button
              type="button"
              onClick={loadStorageAndDefender}
              aria-label={tr(dict, "app.refresh_probe", "Refresh")}
              className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5 shrink-0"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <RefreshCw className="w-3.5 h-3.5" />
            </button>
          </div>
          <div className="flex flex-wrap items-center gap-2 text-xs font-mono-tech">
            <span
              className={`px-2.5 py-1 rounded-lg border ${
                trimStatus?.ntfs_trim_enabled
                  ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
                  : "border-rose-500/40 bg-rose-500/10 text-rose-300"
              }`}
            >
              NTFS:{" "}
              {trimStatus?.ntfs_trim_enabled === true
                ? tr(dict, "config_ui.trim_active")
                : trimStatus?.ntfs_trim_enabled === false
                ? tr(dict, "config_ui.trim_disabled")
                : "N/A"}
            </span>
            <span
              className={`px-2.5 py-1 rounded-lg border ${
                trimStatus?.refs_trim_enabled
                  ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
                  : "border-slate-500/30 bg-white/5 text-slate-300"
              }`}
            >
              ReFS:{" "}
              {trimStatus?.refs_trim_enabled === true
                ? tr(dict, "config_ui.trim_active")
                : trimStatus?.refs_trim_enabled === false
                ? tr(dict, "config_ui.trim_disabled")
                : "N/A"}
            </span>
            {trimStatus?.ntfs_trim_enabled === false && (
              <button
                disabled={busyRepairId === "enable_ssd_trim"}
                onClick={() => void handleRepair("enable_ssd_trim")}
                className="px-3 py-1 rounded-lg text-xs font-semibold cursor-pointer"
                style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
              >
                {tr(dict, "config_ui.trim_repair_btn")}
              </button>
            )}
          </div>
        </section>

        <section
          className="p-4 rounded-xl border space-y-3"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
        >
          <div>
            <div className="text-sm font-semibold flex items-center gap-2">
              <Shield className="w-4 h-4 text-emerald-400" />
              {tr(dict, "config_ui.defender_title")}
            </div>
            <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "config_ui.defender_desc")}
            </p>
          </div>
          <div className="flex gap-1.5">
            <input
              value={defenderInput}
              onChange={(e) => setDefenderInput(e.target.value)}
              placeholder={tr(dict, "config_ui.defender_placeholder")}
              className="flex-1 min-w-0 px-3 py-1.5 rounded-lg border text-xs font-mono-tech outline-none"
              style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
            />
            <button
              type="button"
              onClick={() => {
                pickPath("folder")
                  .then((p) => {
                    if (p) setDefenderInput(p);
                  })
                  .catch(() => {});
              }}
              className="px-2.5 py-1.5 rounded-lg border text-xs cursor-pointer hover:bg-white/5 shrink-0"
              style={{ borderColor: "var(--border-subtle)" }}
              title={tr(dict, "iso_studio_ui.browse_btn")}
              aria-label={tr(dict, "iso_studio_ui.browse_btn")}
            >
              <FolderOpen className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
            </button>
            <button
              disabled={busyDefender || !defenderInput.trim()}
              onClick={() => void handleDefenderAction(defenderInput, true)}
              className="px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1 cursor-pointer shrink-0 disabled:opacity-55"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {busyDefender ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Plus className="w-3.5 h-3.5" />}
              {tr(dict, "config_ui.defender_add_btn")}
            </button>
          </div>
          {defenderPaths.length === 0 ? (
            <div className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "config_ui.defender_empty")}
            </div>
          ) : (
            <div className="space-y-1 max-h-24 overflow-y-auto">
              {defenderPaths.map((p) => (
                <div
                  key={p}
                  className="px-2.5 py-1 rounded border flex items-center justify-between gap-2 text-[11px] font-mono-tech"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                >
                  <span className="truncate select-text">{p}</span>
                  <button
                    type="button"
                    disabled={busyDefender}
                    onClick={() => void handleDefenderAction(p, false)}
                    aria-label={p}
                    className="text-rose-400 hover:text-rose-300 cursor-pointer shrink-0"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              ))}
            </div>
          )}
        </section>
      </div>
        </div>
      )}

      {subTab === "features" && (
        <div className="space-y-6">
      {/* Optional Windows Features */}
      <section className="space-y-2.5">
        <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "config_ui.features_title")}
        </div>
        <div className="grid gap-2.5 grid-cols-[repeat(auto-fit,minmax(250px,1fr))]">
          {FEATURES.map((id) => {
            const st = featureStates[id];
            return (
              <div
                key={id}
                className="px-4 py-3 rounded-xl border flex items-center justify-between gap-2"
                style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-2 text-xs font-semibold">
                    <ShieldCheck className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--accent-ink)" }} />
                    <span className="truncate">{tr(dict, `config_ui.features.${id}`, id)}</span>
                  </div>
                  {st !== undefined && st !== null && (
                    <span
                      className={`inline-block mt-1 text-[10px] font-mono-tech px-1.5 py-0.5 rounded ${
                        st ? "bg-emerald-500/15 text-emerald-400" : "bg-white/5 text-slate-400"
                      }`}
                    >
                      {st ? tr(dict, "config_ui.feature_on") : tr(dict, "config_ui.feature_off")}
                    </span>
                  )}
                </div>
                <div className="flex items-center gap-1.5 shrink-0">
                  {busyFeatureId === id && <Loader2 className="w-3.5 h-3.5 animate-spin" style={{ color: "var(--accent-ink)" }} />}
                  <button
                    disabled={busyFeatureId === id}
                    onClick={() => void handleFeature(id, true)}
                    className="px-2.5 py-1 rounded border text-[11px] cursor-pointer hover:bg-white/5 disabled:opacity-60"
                    style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                  >
                    ON
                  </button>
                  <button
                    disabled={busyFeatureId === id}
                    onClick={() => void handleFeature(id, false)}
                    className="px-2.5 py-1 rounded border text-[11px] cursor-pointer hover:bg-white/5 disabled:opacity-60"
                    style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                  >
                    OFF
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </section>

      {/* 14 Legacy Panels */}
      <section className="space-y-2.5">
        <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "config_ui.legacy_panels_title")}
        </div>
        <div className="grid gap-2 grid-cols-[repeat(auto-fit,minmax(190px,1fr))]">
          {LEGACY_PANELS.map((id) => (
            <button
              key={id}
              disabled={openingPanelId === id}
              onClick={() => void handleOpenPanel(id)}
              className="px-3.5 py-2.5 rounded-xl border text-xs font-medium flex items-center justify-between gap-2 cursor-pointer hover:bg-white/5 disabled:opacity-60"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
            >
              <span className="truncate">{tr(dict, `config_ui.panels.${id}`, id)}</span>
              {openingPanelId === id ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin shrink-0" style={{ color: "var(--accent-ink)" }} />
              ) : (
                <ExternalLink className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--accent-ink)" }} />
              )}
            </button>
          ))}
        </div>
      </section>
        </div>
      )}
    </div>
  );
}
