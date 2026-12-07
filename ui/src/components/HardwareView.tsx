import { useCallback, useEffect, useRef, useState } from "react";
import { Check, Cpu, Info, Laptop, Loader2, ShieldAlert, Sliders, Sparkles } from "lucide-react";
import type {
  AutoSwitchConfig,
  BcdTimerStatus,
  DisplayTimeoutStatus,
  EnrichedPowerPlan,
  EvaluatedTweak,
  ExecutionStepLog,
  GpuPreferenceEntry,
  MpoState,
  PciMsiDevice,
  PowerEngineStatus,
  SvcHostSplitStatus,
  SystemProfile,
  ToastTone,
  TweakDefinition,
} from "../types/winutility";
import {
  applyOledTimeoutGuardrail,
  getCpuBoostModes,
  getDisplayTimeout,
  getPciMsiDevices,
  getSvchostSplitStatus,
  listGpuPreferences,
  powerApplyPlan,
  powerCleanupOrphans,
  powerGetStatus,
  powerRollback,
  powerSetAutoSwitch,
  probeBcdTimer,
  runRepair,
  setAmdUlpsTask,
  setCpuBoostMode,
  setGpuPreference,
  setMpoMode,
  setPciMsiMode,
  setSvchostSplit,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk, mixAccentInk } from "../lib/themeColor";
import { HoverTooltip } from "./HoverTooltip";
import { PowerPlansSection } from "./hardware/PowerPlansSection";
import { SystemGuardrailsSection } from "./hardware/SystemGuardrailsSection";
import { PciMsiSection } from "./hardware/PciMsiSection";
import { StorageHealthSection } from "./hardware/StorageHealthSection";
import { DisplayAudioSection } from "./hardware/DisplayAudioSection";
import { TopProcessesSection } from "./hardware/TopProcessesSection";

interface HardwareViewProps {
  system: SystemProfile;
  selectedProfileId: string;
  lang: "es" | "en";
  tweaks: TweakDefinition[];
  evaluatedMap: Record<string, EvaluatedTweak>;
  selectedIds: string[];
  onToggleId: (id: string) => void;
  onApplySelected: () => void;
  onInspect: (tweak: TweakDefinition) => void;
  dryRun: boolean;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean, snapshotId?: string | null) => void;
  dict: LocaleDict;
}

export function HardwareView({
  system,
  selectedProfileId,
  lang,
  tweaks,
  evaluatedMap,
  selectedIds,
  onToggleId,
  onApplySelected,
  onInspect,
  dryRun,
  onStartTask,
  onNotify,
  onReportLogs,
  dict,
}: HardwareViewProps) {
  const [msiDevices, setMsiDevices] = useState<PciMsiDevice[]>([]);
  const [loadingMsi, setLoadingMsi] = useState(true);
  const [mpoTarget, setMpoTarget] = useState<MpoState>(system.graphics.mpo_state);
  const [acBoost, setAcBoost] = useState<number>(2);
  const [dcBoost, setDcBoost] = useState<number>(4);
  const [gpuPrefs, setGpuPrefs] = useState<GpuPreferenceEntry[]>([]);
  const [exeInput, setExeInput] = useState("");
  const [prefMode, setPrefMode] = useState<number>(2);
  const [busyMpo, setBusyMpo] = useState<MpoState | null>(null);
  const [busyBoost, setBusyBoost] = useState(false);
  const [busyMsiPath, setBusyMsiPath] = useState<string | null>(null);
  const [busyGpuPref, setBusyGpuPref] = useState(false);

  const [powerStatus, setPowerStatus] = useState<PowerEngineStatus | null>(null);
  const [loadingPower, setLoadingPower] = useState(true);
  const [busyPlanId, setBusyPlanId] = useState<string | null>(null);
  const [rollingBackPlan, setRollingBackPlan] = useState(false);
  const [cleaningOrphans, setCleaningOrphans] = useState(false);
  const [enableIdleDisable, setEnableIdleDisable] = useState(false);
  const [overrideIntelArcAspm, setOverrideIntelArcAspm] = useState(false);
  const [autoCfg, setAutoCfg] = useState<AutoSwitchConfig | null>(null);
  const [exesDraft, setExesDraft] = useState("");
  const [savingAutoSwitch, setSavingAutoSwitch] = useState(false);
  const [svchostStatus, setSvchostStatus] = useState<SvcHostSplitStatus | null>(null);
  const [busySvchost, setBusySvchost] = useState(false);
  const [displayTimeout, setDisplayTimeout] = useState<DisplayTimeoutStatus | null>(null);
  const [busyOled, setBusyOled] = useState(false);
  const [busyUlpsTask, setBusyUlpsTask] = useState(false);
  const [bcdTimer, setBcdTimer] = useState<BcdTimerStatus | null>(null);
  const [busyHpetClean, setBusyHpetClean] = useState(false);
  const dictRef = useRef(dict);
  dictRef.current = dict;

  const loadPowerStatus = useCallback(() => {
    setLoadingPower(true);
    powerGetStatus()
      .then((st) => {
        setPowerStatus(st);
        setAutoCfg(st.auto_switch);
        setExesDraft(st.auto_switch.game_executables.join(", "));
      })
      .catch(() => {})
      .finally(() => setLoadingPower(false));
    getCpuBoostModes()
      .then(([ac, dc]) => {
        setAcBoost(ac);
        setDcBoost(dc);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    setMpoTarget(system.graphics.mpo_state);
  }, [system.graphics.mpo_state]);

  useEffect(() => {
    loadPowerStatus();
    setLoadingMsi(true);
    getPciMsiDevices()
      .then(setMsiDevices)
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setLoadingMsi(false));
    listGpuPreferences().then(setGpuPrefs).catch(() => {});
    getSvchostSplitStatus().then(setSvchostStatus).catch(() => {});
    getDisplayTimeout().then(setDisplayTimeout).catch(() => {});
    probeBcdTimer().then(setBcdTimer).catch(() => {});
  }, [onNotify, loadPowerStatus]);

  const handleCleanBcdHpet = async () => {
    setBusyHpetClean(true);
    onStartTask(tr(dict, "hardware_ui.hpet_title"));
    try {
      const res = await runRepair("hpet_cleanup", dryRun);
      onReportLogs(
        res.logs.map((l) => ({
          tweak_id: "hpet_cleanup",
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false,
        null
      );
      if (!dryRun) setBcdTimer(await probeBcdTimer());
    } catch (err) {
      onReportLogs(
        [{ tweak_id: "hpet_cleanup", action_summary: String(err), success: false, dry_run: dryRun }],
        false,
        null
      );
    } finally {
      setBusyHpetClean(false);
    }
  };

  const hasAmdGpu = system.graphics.adapters.some((g) => g.vendor === "amd");
  const hasAmdIgpu = system.graphics.adapters.some((g) => g.vendor === "amd" && g.is_integrated);
  const hasIntelArc = system.graphics.adapters.some(
    (g) => g.vendor === "intel" && !g.is_integrated
  );

  const handleSvchostApply = async (mergeForRam: boolean) => {
    setBusySvchost(true);
    onStartTask(tr(dict, "hardware_ui.svchost_title"));
    try {
      const res = await setSvchostSplit(mergeForRam, dryRun, true);
      onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
      if (!dryRun) setSvchostStatus(await getSvchostSplitStatus());
    } catch (err) {
      onReportLogs([{ tweak_id: "svchost_split_threshold", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusySvchost(false);
    }
  };

  const handleOledGuardrail = async (secs: number) => {
    setBusyOled(true);
    onStartTask(tr(dict, "hardware_ui.oled_title"));
    try {
      const res = await applyOledTimeoutGuardrail(secs, dryRun);
      onReportLogs(
        res.logs.map((l) => ({ tweak_id: "oled_timeout_guardrail", action_summary: l, success: res.success, dry_run: res.dry_run })),
        false,
        null
      );
      if (!dryRun) setDisplayTimeout(await getDisplayTimeout());
    } catch (err) {
      onReportLogs([{ tweak_id: "oled_timeout_guardrail", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyOled(false);
    }
  };

  const handleUlpsTask = async (enable: boolean) => {
    setBusyUlpsTask(true);
    onStartTask(tr(dict, "hardware_ui.ulps_task_title"));
    try {
      const res = await setAmdUlpsTask(enable, dryRun);
      onReportLogs(
        res.logs.map((l) => ({ tweak_id: "amd_ulps_task", action_summary: l, success: res.success, dry_run: res.dry_run })),
        false,
        null
      );
    } catch (err) {
      onReportLogs([{ tweak_id: "amd_ulps_task", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyUlpsTask(false);
    }
  };

  const handleApplyMpo = async (target: MpoState) => {
    setBusyMpo(target);
    onStartTask(tr(dict, "hardware_ui.mpo_title"));
    try {
      const res = await setMpoMode(target, dryRun, true);
      if (!dryRun) setMpoTarget(target);
      onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
    } catch (err) {
      onReportLogs([{ tweak_id: "hardware_mpo", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyMpo(null);
    }
  };

  const handleApplyBoost = async () => {
    setBusyBoost(true);
    onStartTask(tr(dict, "hardware_ui.boost_title"));
    try {
      const res = await setCpuBoostMode(acBoost, dcBoost, dryRun, true);
      onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
    } catch (err) {
      onReportLogs([{ tweak_id: "cpu_boost_mode", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyBoost(false);
    }
  };

  const handleToggleMsi = async (dev: PciMsiDevice) => {
    const next = !(dev.msi_supported ?? false);
    setBusyMsiPath(dev.reg_path);
    onStartTask(`MSI Mode: ${dev.name}`);
    try {
      const res = await setPciMsiMode(dev.reg_path, next, dryRun, true);
      onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
      if (!dryRun) setMsiDevices(await getPciMsiDevices());
    } catch (err) {
      onReportLogs([{ tweak_id: "pci_msi_mode", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyMsiPath(null);
    }
  };

  const handleSaveGpuPref = async () => {
    const path = exeInput.trim();
    if (!path) return;
    setBusyGpuPref(true);
    onStartTask(tr(dict, "hardware_ui.hybrid_gpu_title"));
    try {
      const res = await setGpuPreference(path, prefMode, dryRun, true);
      onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
      setExeInput("");
      if (!dryRun) setGpuPrefs(await listGpuPreferences());
    } catch (err) {
      onReportLogs([{ tweak_id: "hybrid_gpu_pref", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyGpuPref(false);
    }
  };

  const handleActivatePowerPlan = async (plan: EnrichedPowerPlan) => {
    setBusyPlanId(plan.id);
    onStartTask(plan.display_name);
    try {
      const res = await powerApplyPlan(plan.id, {
        dry_run: dryRun,
        enable_idle_disable: plan.id === "plan_zero_latency_overdrive" && enableIdleDisable,
        allow_intel_arc_aspm_override: overrideIntelArcAspm,
      });
      onReportLogs(res.logs, false, null);
      if (!dryRun) loadPowerStatus();
    } catch (err) {
      onReportLogs([{ tweak_id: plan.id, action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyPlanId(null);
    }
  };

  const handlePowerRollback = async () => {
    setRollingBackPlan(true);
    onStartTask(tr(dict, "power_ui.rollback_btn"));
    try {
      const res = await powerRollback(dryRun);
      onReportLogs(res.logs, false, null);
      if (!dryRun) loadPowerStatus();
    } catch (err) {
      onReportLogs([{ tweak_id: "power_rollback", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setRollingBackPlan(false);
    }
  };

  const handleCleanupOrphanPlans = async () => {
    setCleaningOrphans(true);
    onStartTask(tr(dict, "power_ui.cleanup_orphans_btn"));
    try {
      const removed = await powerCleanupOrphans(dryRun);
      onReportLogs(
        removed.length > 0
          ? removed.map((r) => ({ tweak_id: "power_cleanup", action_summary: `${dryRun ? "[DRY-RUN] " : "Deleted "} ${r}`, success: true, dry_run: dryRun }))
          : [{ tweak_id: "power_cleanup", action_summary: "No orphan [WinUtility DB] power plans found", success: true, dry_run: dryRun }],
        false,
        null
      );
      if (!dryRun) loadPowerStatus();
    } catch (err) {
      onReportLogs([{ tweak_id: "power_cleanup", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setCleaningOrphans(false);
    }
  };

  const handleSaveAutoSwitch = async () => {
    if (!autoCfg) return;
    setSavingAutoSwitch(true);
    try {
      const parsedExes = exesDraft.split(",").map((s) => s.trim()).filter(Boolean);
      const saved = await powerSetAutoSwitch({ ...autoCfg, dry_run: dryRun, game_executables: parsedExes });
      setAutoCfg(saved);
      onNotify("success", tr(dict, "toasts.apply_ok"), tr(dict, "power_ui.autoswitch_title"));
    } catch (err) {
      onNotify("error", tr(dict, "toasts.apply_err"), String(err));
    } finally {
      setSavingAutoSwitch(false);
    }
  };

  const hwTweaks = tweaks.filter(
    (t) =>
      t.tags.includes("hardware") ||
      t.tags.includes("gpu") ||
      t.tags.includes("laptop") ||
      t.tags.includes("cpu")
  );

  const cpuAccent =
    system.cpu.vendor === "amd"
      ? "#EF4444"
      : system.cpu.vendor === "intel"
      ? "#3B82F6"
      : "#06B6D4";

  const primaryGpu =
    system.graphics.adapters.find((g) => !g.is_integrated) || system.graphics.adapters[0];
  const gpuAccent =
    primaryGpu?.vendor === "nvidia"
      ? "#22C55E"
      : primaryGpu?.vendor === "amd"
      ? "#EF4444"
      : "#3B82F6";

  return (
    <div className="space-y-6">
      <div>
        <h2 className="text-lg font-semibold">{tr(dict, "hardware_ui.title")}</h2>
        <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "hardware_ui.subtitle")}
        </p>
      </div>

      {/* Hardware Topology Cards */}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        <div className="p-4 rounded-xl border space-y-2" style={{ backgroundColor: "var(--bg-panel)", borderColor: `${cpuAccent}55` }}>
          <div className="flex items-center gap-2 text-xs font-mono-tech" style={{ color: mixAccentInk(cpuAccent) }}>
            <Cpu className="w-4 h-4" />
            CPU TOPOLOGY
          </div>
          <div className="font-semibold text-sm">{system.cpu.brand}</div>
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            Physical: {system.cpu.physical_cores} • Logical: {system.cpu.logical_cores}
            {system.cpu.is_hybrid ? ` • Hybrid (${system.cpu.p_cores}P+${system.cpu.e_cores}E)` : ""}
          </div>
        </div>

        <div className="p-4 rounded-xl border space-y-2" style={{ backgroundColor: "var(--bg-panel)", borderColor: `${gpuAccent}55` }}>
          <div className="flex items-center gap-2 text-xs font-mono-tech" style={{ color: mixAccentInk(gpuAccent) }}>
            <Sparkles className="w-4 h-4" />
            GPU SUBSYSTEM
          </div>
          <div className="font-semibold text-sm">{primaryGpu?.name ?? "Unknown GPU"}</div>
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            HAGS: {system.graphics.hags_enabled === null ? "N/A" : system.graphics.hags_enabled ? "ON" : "OFF"} •
            MPO: {system.graphics.mpo_state} • ReBAR:{" "}
            {system.graphics.rebar_status === "enabled"
              ? system.graphics.rebar_bar_mb
                ? `enabled (${system.graphics.rebar_bar_mb} MB)`
                : "enabled"
              : system.graphics.rebar_status}
          </div>
        </div>

        <div
          className="p-4 rounded-xl border space-y-2"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: system.power.laptop_shield_active ? "#10B98155" : "var(--border-subtle)",
          }}
        >
          <div className="flex items-center gap-2 text-xs font-mono-tech text-emerald-400">
            <Laptop className="w-4 h-4" />
            CHASSIS & POWER
          </div>
          <div className="font-semibold text-sm uppercase">{system.power.form_factor}</div>
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            Shield: {system.power.laptop_shield_active ? "ACTIVE" : "OFF"} • Power: {system.power.power_source}
          </div>
        </div>
      </div>

      <PowerPlansSection
        powerStatus={powerStatus}
        loadingPower={loadingPower}
        selectedProfileId={selectedProfileId}
        lang={lang}
        cpuAccent={cpuAccent}
        busyPlanId={busyPlanId}
        rollingBackPlan={rollingBackPlan}
        cleaningOrphans={cleaningOrphans}
        enableIdleDisable={enableIdleDisable}
        onChangeEnableIdleDisable={setEnableIdleDisable}
        overrideIntelArcAspm={overrideIntelArcAspm}
        onChangeOverrideIntelArcAspm={setOverrideIntelArcAspm}
        onActivatePlan={(p) => void handleActivatePowerPlan(p)}
        onRollback={() => void handlePowerRollback()}
        onCleanupOrphans={() => void handleCleanupOrphanPlans()}
        autoCfg={autoCfg}
        onChangeAutoCfg={setAutoCfg}
        exesDraft={exesDraft}
        onChangeExesDraft={setExesDraft}
        savingAutoSwitch={savingAutoSwitch}
        onSaveAutoSwitch={() => void handleSaveAutoSwitch()}
        dict={dict}
      />

      {/* Expert MPO 3-Mode & CPU Boost Mode Controls */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-sm font-semibold">
              <Sliders className="w-4 h-4" style={{ color: gpuAccent }} />
              {tr(dict, "hardware_ui.mpo_title")}
            </div>
            <HoverTooltip content={tr(dict, "hardware_ui.mpo_tip")} tone="cyan">
              <span className="text-xs cursor-help" style={{ color: "var(--text-secondary)" }}>
                <Info className="w-4 h-4" />
              </span>
            </HoverTooltip>
          </div>
          <div className="grid grid-cols-3 gap-2">
            {(["default", "smart_fix", "disabled"] as MpoState[]).map((mode) => {
              const active = mpoTarget === mode;
              return (
                <button
                  key={mode}
                  disabled={busyMpo !== null}
                  onClick={() => void handleApplyMpo(mode)}
                  className="px-3 py-2 rounded-lg border text-xs font-medium flex items-center justify-center gap-1.5 cursor-pointer transition-colors disabled:opacity-60"
                  style={{
                    backgroundColor: active ? `${gpuAccent}22` : "var(--bg-inset)",
                    borderColor: active ? gpuAccent : "var(--border-subtle)",
                    color: active ? mixAccentInk(gpuAccent) : "var(--text-secondary)",
                  }}
                >
                  {busyMpo === mode && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                  {tr(dict, `hardware_ui.mpo_${mode}`)}
                </button>
              );
            })}
          </div>
        </div>

        <div className="p-4 rounded-xl border space-y-3" style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}>
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-sm font-semibold">
              <Cpu className="w-4 h-4" style={{ color: cpuAccent }} />
              {tr(dict, "hardware_ui.boost_title")}
            </div>
            <HoverTooltip content={tr(dict, "hardware_ui.boost_tip")} tone="amber">
              <span className="text-xs cursor-help" style={{ color: "var(--text-secondary)" }}>
                <Info className="w-4 h-4" />
              </span>
            </HoverTooltip>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 text-xs">
            <label className="space-y-1">
              <span className="font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "hardware_ui.boost_ac")}
              </span>
              <select
                value={acBoost}
                onChange={(e) => setAcBoost(Number(e.target.value))}
                className="w-full px-2.5 py-1.5 rounded-lg border outline-none"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              >
                <option value={0}>{tr(dict, "hardware_ui.boost_disabled")}</option>
                <option value={4}>{tr(dict, "hardware_ui.boost_efficient")}</option>
                <option value={2}>{tr(dict, "hardware_ui.boost_aggressive")}</option>
              </select>
            </label>
            <label className="space-y-1">
              <span className="font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "hardware_ui.boost_dc")}
              </span>
              <select
                value={dcBoost}
                onChange={(e) => setDcBoost(Number(e.target.value))}
                className="w-full px-2.5 py-1.5 rounded-lg border outline-none"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              >
                <option value={0}>{tr(dict, "hardware_ui.boost_disabled")}</option>
                <option value={4}>{tr(dict, "hardware_ui.boost_efficient")}</option>
                <option value={2}>{tr(dict, "hardware_ui.boost_aggressive")}</option>
              </select>
            </label>
          </div>
          <div className="flex justify-end">
            <button
              disabled={busyBoost}
              onClick={() => void handleApplyBoost()}
              className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: cpuAccent, color: getContrastInk(cpuAccent) }}
            >
              {busyBoost && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              {tr(dict, "hardware_ui.apply_boost")}
            </button>
          </div>
        </div>
      </div>

      <SystemGuardrailsSection
        system={system}
        gpuAccent={gpuAccent}
        displayTimeout={displayTimeout}
        busyOled={busyOled}
        onApplyOledGuardrail={(secs) => void handleOledGuardrail(secs)}
        svchostStatus={svchostStatus}
        busySvchost={busySvchost}
        onApplySvchost={(m) => void handleSvchostApply(m)}
        hasAmdGpu={hasAmdGpu}
        hasAmdIgpu={hasAmdIgpu}
        hasIntelArc={hasIntelArc}
        busyUlpsTask={busyUlpsTask}
        onToggleUlpsTask={(en) => void handleUlpsTask(en)}
        bcdTimer={bcdTimer}
        busyHpetClean={busyHpetClean}
        onCleanBcdHpet={() => void handleCleanBcdHpet()}
        dict={dict}
      />

      <PciMsiSection
        gpuAccent={gpuAccent}
        exeInput={exeInput}
        onChangeExeInput={setExeInput}
        prefMode={prefMode}
        onChangePrefMode={setPrefMode}
        busyGpuPref={busyGpuPref}
        onSaveGpuPref={() => void handleSaveGpuPref()}
        gpuPrefs={gpuPrefs}
        loadingMsi={loadingMsi}
        msiDevices={msiDevices}
        busyMsiPath={busyMsiPath}
        onToggleMsi={(dev) => void handleToggleMsi(dev)}
        onNotify={onNotify}
        dict={dict}
      />

      {/* M2 Disk & NVMe SMART Health, M6 Monitor Hz & Audio APO, M7 Live Top Processes */}
      <StorageHealthSection lang={lang} accentColor={gpuAccent} onNotify={onNotify} />
      <DisplayAudioSection lang={lang} dryRun={dryRun} accentColor={gpuAccent} onNotify={onNotify} />
      <TopProcessesSection lang={lang} dryRun={dryRun} accentColor={gpuAccent} onNotify={onNotify} />

      {/* Hardware-specific Tweaks */}
      <div className="space-y-2">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "hardware_ui.applicable_tweaks")}
          </h3>
          {selectedIds.length > 0 && (
            <button
              onClick={onApplySelected}
              className="px-3 py-1 rounded-lg text-xs font-semibold cursor-pointer"
              style={{ backgroundColor: gpuAccent, color: getContrastInk(gpuAccent) }}
            >
              {tr(dict, "tweaks_ui.apply_selected")} ({selectedIds.length})
            </button>
          )}
        </div>
        {hwTweaks.map((t) => {
          const ev = evaluatedMap[t.id];
          const blocked = ev && ev.compatibility !== "applicable";
          const selected = selectedIds.includes(t.id);
          return (
            <div
              key={t.id}
              className="px-4 py-3 rounded-xl border flex items-center justify-between gap-3"
              style={{
                backgroundColor: "var(--bg-panel)",
                borderColor: selected ? gpuAccent : "var(--border-subtle)",
                opacity: blocked ? 0.55 : 1,
              }}
            >
              <div className="flex items-center gap-3 min-w-0">
                <button
                  type="button"
                  disabled={blocked}
                  onClick={() => onToggleId(t.id)}
                  aria-label={tr(dict, `${t.i18n_key}.title`, t.id)}
                  aria-pressed={selected}
                  className="w-5 h-5 rounded-md border flex items-center justify-center shrink-0 cursor-pointer disabled:cursor-not-allowed"
                  style={{
                    backgroundColor: selected ? gpuAccent : "var(--bg-inset)",
                    borderColor: selected ? gpuAccent : "var(--border-subtle)",
                  }}
                >
                  {selected && (
                    <Check
                      className="w-3.5 h-3.5 stroke-[3]"
                      style={{ color: getContrastInk(gpuAccent) }}
                    />
                  )}
                </button>
                <div className="text-sm font-medium truncate">
                  {tr(dict, `${t.i18n_key}.title`, t.id)}
                </div>
              </div>
              <div className="flex items-center gap-2 shrink-0">
                {ev?.active_warning && (
                  <HoverTooltip
                    title={tr(dict, "tweaks_ui.inspector.what_it_affects")}
                    content={tr(dict, `${t.i18n_key}.tradeoffs`)}
                    tone="amber"
                  >
                    <span className="p-1 text-amber-400 cursor-help">
                      <ShieldAlert className="w-4 h-4" />
                    </span>
                  </HoverTooltip>
                )}
                <span className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                  {blocked
                    ? ev.compatibility === "blocked_by_guard"
                      ? tr(dict, "tweaks_ui.status.blocked_guard")
                      : ev.compatibility === "not_applicable_os"
                      ? tr(dict, "tweaks_ui.status.incompatible_os")
                      : tr(dict, "tweaks_ui.status.incompatible_hw")
                    : ev?.live_state === "applied"
                    ? tr(dict, "tweaks_ui.status.applied")
                    : ev?.live_state === "partially_applied"
                    ? tr(dict, "tweaks_ui.status.partially_applied")
                    : ev?.live_state === "unknown"
                    ? tr(dict, "tweaks_ui.status.unknown")
                    : tr(dict, "tweaks_ui.status.not_applied")}
                </span>
                <button
                  type="button"
                  onClick={() => onInspect(t)}
                  aria-label={`Inspect ${tr(dict, `${t.i18n_key}.title`, t.id)}`}
                  className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)", color: mixAccentInk(gpuAccent) }}
                >
                  <Info className="w-4 h-4" />
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
