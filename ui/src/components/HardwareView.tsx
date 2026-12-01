import { useEffect, useState } from "react";
import {
  BatteryCharging,
  Check,
  Cpu,
  Info,
  Laptop,
  ShieldAlert,
  Sliders,
  Sparkles,
} from "lucide-react";
import type {
  EvaluatedTweak,
  ExecutionStepLog,
  GpuPreferenceEntry,
  MpoState,
  PciMsiDevice,
  SystemProfile,
  TweakDefinition,
} from "../types/winforge";
import {
  getPciMsiDevices,
  listGpuPreferences,
  setCpuBoostMode,
  setGpuPreference,
  setMpoMode,
  setPciMsiMode,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { HoverTooltip } from "./HoverTooltip";

interface HardwareViewProps {
  system: SystemProfile;
  tweaks: TweakDefinition[];
  evaluatedMap: Record<string, EvaluatedTweak>;
  selectedIds: string[];
  onToggleId: (id: string) => void;
  onApplySelected: () => void;
  onInspect: (tweak: TweakDefinition) => void;
  dryRun: boolean;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean, snapshotId?: string | null) => void;
  dict: LocaleDict;
}

export function HardwareView({
  system,
  tweaks,
  evaluatedMap,
  selectedIds,
  onToggleId,
  onApplySelected,
  onInspect,
  dryRun,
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

  useEffect(() => {
    setLoadingMsi(true);
    getPciMsiDevices()
      .then(setMsiDevices)
      .catch(() => {})
      .finally(() => setLoadingMsi(false));

    listGpuPreferences()
      .then(setGpuPrefs)
      .catch(() => {});
  }, []);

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
    system.graphics.adapters.find((g) => !g.is_integrated) ||
    system.graphics.adapters[0];
  const gpuAccent =
    primaryGpu?.vendor === "nvidia"
      ? "#22C55E"
      : primaryGpu?.vendor === "amd"
      ? "#EF4444"
      : "#3B82F6";

  const handleApplyMpo = async (target: MpoState) => {
    setMpoTarget(target);
    const res = await setMpoMode(target, dryRun, true);
    onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
  };

  const handleApplyBoost = async () => {
    const res = await setCpuBoostMode(acBoost, dcBoost, dryRun, true);
    onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
  };

  const handleToggleMsi = async (dev: PciMsiDevice) => {
    const next = !(dev.msi_supported ?? false);
    const res = await setPciMsiMode(dev.reg_path, next, dryRun, true);
    onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
    if (!dryRun) {
      const fresh = await getPciMsiDevices();
      setMsiDevices(fresh);
    }
  };

  const handleSaveGpuPref = async () => {
    const path = exeInput.trim();
    if (!path) return;
    const res = await setGpuPreference(path, prefMode, dryRun, true);
    onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
    setExeInput("");
    if (!dryRun) {
      setGpuPrefs(await listGpuPreferences());
    }
  };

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
        <div
          className="p-4 rounded-xl border space-y-2"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: `${cpuAccent}55`,
          }}
        >
          <div className="flex items-center gap-2 text-xs font-mono-tech" style={{ color: cpuAccent }}>
            <Cpu className="w-4 h-4" />
            CPU TOPOLOGY
          </div>
          <div className="font-semibold text-sm">{system.cpu.brand}</div>
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            Physical: {system.cpu.physical_cores} • Logical: {system.cpu.logical_cores}
            {system.cpu.is_hybrid ? ` • Hybrid (${system.cpu.p_cores}P+${system.cpu.e_cores}E)` : ""}
          </div>
        </div>

        <div
          className="p-4 rounded-xl border space-y-2"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: `${gpuAccent}55`,
          }}
        >
          <div className="flex items-center gap-2 text-xs font-mono-tech" style={{ color: gpuAccent }}>
            <Sparkles className="w-4 h-4" />
            GPU SUBSYSTEM
          </div>
          <div className="font-semibold text-sm">{primaryGpu?.name ?? "Unknown GPU"}</div>
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            HAGS: {system.graphics.hags_enabled === null ? "N/A" : system.graphics.hags_enabled ? "ON" : "OFF"} •
            MPO: {system.graphics.mpo_state} • ReBAR: {system.graphics.rebar_status}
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

      {/* Expert MPO 3-Mode & CPU Boost Mode Controls */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        <div
          className="p-4 rounded-xl border space-y-3"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
        >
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
                  onClick={() => void handleApplyMpo(mode)}
                  className="px-3 py-2 rounded-lg border text-xs font-medium cursor-pointer transition-colors"
                  style={{
                    backgroundColor: active ? `${gpuAccent}22` : "var(--bg-base)",
                    borderColor: active ? gpuAccent : "var(--border-subtle)",
                    color: active ? gpuAccent : "var(--text-secondary)",
                  }}
                >
                  {tr(dict, `hardware_ui.mpo_${mode}`)}
                </button>
              );
            })}
          </div>
        </div>

        <div
          className="p-4 rounded-xl border space-y-3"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
        >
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
                style={{ backgroundColor: "var(--bg-base)", borderColor: "var(--border-subtle)" }}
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
                style={{ backgroundColor: "var(--bg-base)", borderColor: "var(--border-subtle)" }}
              >
                <option value={0}>{tr(dict, "hardware_ui.boost_disabled")}</option>
                <option value={4}>{tr(dict, "hardware_ui.boost_efficient")}</option>
                <option value={2}>{tr(dict, "hardware_ui.boost_aggressive")}</option>
              </select>
            </label>
          </div>
          <div className="flex justify-end">
            <button
              onClick={() => void handleApplyBoost()}
              className="px-3.5 py-1.5 rounded-lg text-xs font-semibold text-black cursor-pointer"
              style={{ backgroundColor: cpuAccent }}
            >
              {tr(dict, "hardware_ui.apply_boost")}
            </button>
          </div>
        </div>
      </div>

      {/* Battery Health (if Laptop) */}
      {system.battery_health.available && (
        <div
          className="p-4 rounded-xl border space-y-2"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: "rgba(16,185,129,0.4)" }}
        >
          <div className="flex items-center gap-2 text-sm font-semibold text-emerald-400">
            <BatteryCharging className="w-4 h-4" />
            {tr(dict, "hardware_ui.battery_health_title")}
          </div>
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs font-mono-tech">
            <div>
              <div style={{ color: "var(--text-secondary)" }}>Design</div>
              <div>{system.battery_health.designed_capacity_mwh ?? "N/A"} mWh</div>
            </div>
            <div>
              <div style={{ color: "var(--text-secondary)" }}>Full Charge</div>
              <div>{system.battery_health.full_charged_capacity_mwh ?? "N/A"} mWh</div>
            </div>
            <div>
              <div style={{ color: "var(--text-secondary)" }}>Wear Level</div>
              <div>
                {system.battery_health.wear_level_percent !== null
                  ? `${system.battery_health.wear_level_percent}%`
                  : "N/A"}
              </div>
            </div>
            <div>
              <div style={{ color: "var(--text-secondary)" }}>OEM 80% Limit</div>
              <div className="truncate">{system.battery_health.recommended_charge_limit_tool}</div>
            </div>
          </div>
        </div>
      )}

      {/* Hybrid GPU App Preferences */}
      <div
        className="p-4 rounded-xl border space-y-3"
        style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center justify-between">
          <div className="text-sm font-semibold">{tr(dict, "hardware_ui.hybrid_gpu_title")}</div>
          <HoverTooltip content={tr(dict, "hardware_ui.hybrid_gpu_tip")} tone="cyan">
            <span className="cursor-help" style={{ color: "var(--text-secondary)" }}>
              <Info className="w-4 h-4" />
            </span>
          </HoverTooltip>
        </div>
        <div className="flex flex-wrap gap-2">
          <input
            value={exeInput}
            onChange={(e) => setExeInput(e.target.value)}
            placeholder="C:\Program Files\...\app.exe"
            className="flex-1 min-w-[200px] px-3 py-1.5 rounded-lg border text-xs font-mono-tech outline-none"
            style={{ backgroundColor: "var(--bg-base)", borderColor: "var(--border-subtle)" }}
          />
          <select
            value={prefMode}
            onChange={(e) => setPrefMode(Number(e.target.value))}
            className="px-3 py-1.5 rounded-lg border text-xs outline-none"
            style={{ backgroundColor: "var(--bg-base)", borderColor: "var(--border-subtle)" }}
          >
            <option value={1}>{tr(dict, "hardware_ui.pref_igpu")}</option>
            <option value={2}>{tr(dict, "hardware_ui.pref_dgpu")}</option>
          </select>
          <button
            onClick={() => void handleSaveGpuPref()}
            className="px-3.5 py-1.5 rounded-lg text-xs font-semibold text-black cursor-pointer"
            style={{ backgroundColor: gpuAccent }}
          >
            {tr(dict, "hardware_ui.save_pref")}
          </button>
        </div>
        {gpuPrefs.length > 0 && (
          <div className="text-[11px] font-mono-tech space-y-1 max-h-28 overflow-y-auto" style={{ color: "var(--text-secondary)" }}>
            {gpuPrefs.slice(0, 8).map((g) => (
              <div key={g.exe_path} className="flex justify-between gap-2">
                <span className="truncate">{g.exe_path}</span>
                <span className="uppercase shrink-0">{g.mode}</span>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* PCIe MSI Mode Table */}
      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <h3 className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "hardware_ui.msi_title")}
          </h3>
          <HoverTooltip content={tr(dict, "hardware_ui.msi_tip")} tone="amber">
            <span className="text-xs flex items-center gap-1 cursor-help text-amber-400">
              <ShieldAlert className="w-3.5 h-3.5" />
            </span>
          </HoverTooltip>
        </div>
        {loadingMsi ? (
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            Scanning PCIe interrupt tables...
          </div>
        ) : (
          <div className="space-y-1.5 max-h-64 overflow-y-auto pr-1">
            {msiDevices.map((dev) => (
              <div
                key={dev.reg_path}
                className="px-4 py-2.5 rounded-xl border flex items-center justify-between gap-3"
                style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
              >
                <div className="min-w-0">
                  <div className="text-xs font-semibold truncate">{dev.name}</div>
                  <div className="text-[10px] font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
                    {dev.kind}
                  </div>
                </div>
                <button
                  onClick={() => void handleToggleMsi(dev)}
                  className="px-3 py-1 rounded-lg border text-[11px] font-mono-tech cursor-pointer shrink-0"
                  style={{
                    borderColor: dev.msi_supported ? "#10B981" : "var(--border-subtle)",
                    color: dev.msi_supported ? "#34D399" : "var(--text-secondary)",
                    backgroundColor: dev.msi_supported ? "rgba(16,185,129,0.12)" : "var(--bg-base)",
                  }}
                >
                  {dev.msi_supported ? "MSI: ON" : "MSI: OFF"}
                </button>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Hardware-specific Tweaks */}
      <div className="space-y-2">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "hardware_ui.applicable_tweaks")}
          </h3>
          {selectedIds.length > 0 && (
            <button
              onClick={onApplySelected}
              className="px-3 py-1 rounded-lg text-xs font-semibold text-black cursor-pointer"
              style={{ backgroundColor: gpuAccent }}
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
                  disabled={blocked}
                  onClick={() => onToggleId(t.id)}
                  className="w-5 h-5 rounded-md border flex items-center justify-center shrink-0 cursor-pointer disabled:cursor-not-allowed"
                  style={{
                    backgroundColor: selected ? gpuAccent : "var(--bg-base)",
                    borderColor: selected ? gpuAccent : "var(--border-subtle)",
                  }}
                >
                  {selected && <Check className="w-3.5 h-3.5 text-black stroke-[3]" />}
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
                  {blocked ? ev.compatibility : ev?.live_state}
                </span>
                <button
                  onClick={() => onInspect(t)}
                  className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)", color: gpuAccent }}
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
