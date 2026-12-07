import { BatteryCharging, Clock, Gauge, Info, Layers, Loader2, Monitor, Zap } from "lucide-react";
import type { BcdTimerStatus, DisplayTimeoutStatus, SvcHostSplitStatus, SystemProfile } from "../../types/winutility";
import { tr, type LocaleDict } from "../../lib/i18n";
import { getContrastInk, mixAccentInk } from "../../lib/themeColor";

interface SystemGuardrailsSectionProps {
  system: SystemProfile;
  gpuAccent: string;
  displayTimeout: DisplayTimeoutStatus | null;
  busyOled: boolean;
  onApplyOledGuardrail: (secs: number) => void;
  svchostStatus: SvcHostSplitStatus | null;
  busySvchost: boolean;
  onApplySvchost: (mergeForRam: boolean) => void;
  hasAmdGpu: boolean;
  hasAmdIgpu: boolean;
  hasIntelArc: boolean;
  busyUlpsTask: boolean;
  onToggleUlpsTask: (enable: boolean) => void;
  bcdTimer: BcdTimerStatus | null;
  busyHpetClean: boolean;
  onCleanBcdHpet: () => void;
  dict: LocaleDict;
}

export function SystemGuardrailsSection({
  system,
  gpuAccent,
  displayTimeout,
  busyOled,
  onApplyOledGuardrail,
  svchostStatus,
  busySvchost,
  onApplySvchost,
  hasAmdGpu,
  hasAmdIgpu,
  hasIntelArc,
  busyUlpsTask,
  onToggleUlpsTask,
  bcdTimer,
  busyHpetClean,
  onCleanBcdHpet,
  dict,
}: SystemGuardrailsSectionProps) {
  return (
    <>
      {system.battery_health?.available && (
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
              <div>{system.battery_health?.designed_capacity_mwh ?? "N/A"} mWh</div>
            </div>
            <div>
              <div style={{ color: "var(--text-secondary)" }}>Full Charge</div>
              <div>{system.battery_health?.full_charged_capacity_mwh ?? "N/A"} mWh</div>
            </div>
            <div>
              <div style={{ color: "var(--text-secondary)" }}>Wear Level</div>
              <div>
                {system.battery_health?.wear_level_percent !== null &&
                system.battery_health?.wear_level_percent !== undefined
                  ? `${system.battery_health.wear_level_percent}%`
                  : "N/A"}
              </div>
            </div>
            <div>
              <div style={{ color: "var(--text-secondary)" }}>OEM 80% Limit</div>
              <div className="truncate">
                {system.battery_health?.recommended_charge_limit_tool ?? "OEM Utility"}
                {system.battery_health?.cycle_count ? ` • ${tr(dict, "hardware_ui.cycles_label")}: ${system.battery_health.cycle_count}` : ""}
              </div>
            </div>
          </div>
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        {/* OLED Burn-in Timeout Guardrail */}
        <div
          className="p-4 rounded-xl border space-y-3"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: displayTimeout?.oled_risk ? "rgba(245,158,11,0.5)" : "var(--border-subtle)" }}
        >
          <div className="flex items-start justify-between gap-2">
            <div>
              <div className="text-sm font-semibold flex items-center gap-2">
                <Monitor className="w-4 h-4" style={{ color: gpuAccent }} />
                {tr(dict, "hardware_ui.oled_title")}
              </div>
              <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "hardware_ui.oled_desc")}
              </p>
            </div>
            {displayTimeout && (
              <span
                className={`text-[10px] font-mono-tech px-2 py-0.5 rounded-full shrink-0 ${
                  displayTimeout.oled_risk
                    ? "bg-amber-500/15 text-amber-300 border border-amber-500/35"
                    : "bg-emerald-500/15 text-emerald-300 border border-emerald-500/35"
                }`}
              >
                {displayTimeout.oled_risk ? tr(dict, "hardware_ui.oled_risk_badge") : tr(dict, "hardware_ui.oled_ok_badge")}
              </span>
            )}
          </div>
          <div className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            AC: {displayTimeout?.ac_timeout_secs ?? "?"} s • DC: {displayTimeout?.dc_timeout_secs ?? "?"} s
          </div>
          <div className="flex flex-wrap gap-2">
            <button
              disabled={busyOled}
              onClick={() => onApplyOledGuardrail(180)}
              className="px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: gpuAccent, color: getContrastInk(gpuAccent) }}
            >
              {busyOled ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Clock className="w-3.5 h-3.5" />}
              {tr(dict, "hardware_ui.oled_preset_3m")}
            </button>
            <button
              disabled={busyOled}
              onClick={() => onApplyOledGuardrail(300)}
              className="px-3 py-1.5 rounded-lg border text-xs cursor-pointer hover:bg-white/5 disabled:opacity-60"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              {tr(dict, "hardware_ui.oled_preset_5m")}
            </button>
          </div>
        </div>

        {/* RAM-Aware SvcHost Grouping */}
        <div
          className="p-4 rounded-xl border space-y-3"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
        >
          <div>
            <div className="text-sm font-semibold flex items-center gap-2">
              <Layers className="w-4 h-4 text-cyan-400" />
              {tr(dict, "hardware_ui.svchost_title")}
            </div>
            <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "hardware_ui.svchost_desc")}
            </p>
          </div>
          <div className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            Current: {svchostStatus?.current_kb ? `${Math.round(svchostStatus.current_kb / 1024)} MB` : "Default (~3.5 GB)"} •
            Target ({Math.round(system.memory.total_gb)} GB RAM): {svchostStatus ? `${Math.round(svchostStatus.recommended_merge_kb / 1024)} MB` : "-"}
          </div>
          <div className="flex flex-wrap gap-2">
            <button
              disabled={busySvchost}
              onClick={() => onApplySvchost(true)}
              className="px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: "#06B6D4", color: getContrastInk("#06B6D4") }}
            >
              {busySvchost && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              {tr(dict, "hardware_ui.svchost_merge_btn")}
            </button>
            <button
              disabled={busySvchost}
              onClick={() => onApplySvchost(false)}
              className="px-3 py-1.5 rounded-lg border text-xs cursor-pointer hover:bg-white/5 disabled:opacity-60"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              {tr(dict, "hardware_ui.svchost_restore_btn")}
            </button>
          </div>
        </div>
      </div>

      {/* HPET / Invariant TSC BCD Clock Card */}
      <div
        className="p-4 rounded-xl border space-y-3"
        style={{
          backgroundColor: "var(--bg-panel)",
          borderColor: bcdTimer?.hpet_forced ? "rgba(245,158,11,0.55)" : "var(--border-subtle)",
        }}
      >
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div>
            <div className="text-sm font-semibold flex items-center gap-2">
              <Gauge className="w-4 h-4 text-cyan-400" />
              {tr(dict, "hardware_ui.hpet_title")}
            </div>
            <p className="text-xs mt-0.5 leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "hardware_ui.hpet_desc")}
            </p>
          </div>
          {bcdTimer && (
            <span
              className={`text-[10px] font-mono-tech px-2 py-0.5 rounded-full shrink-0 border ${
                bcdTimer.requires_elevation
                  ? "bg-slate-500/15 text-slate-300 border-slate-500/35"
                  : bcdTimer.hpet_forced
                  ? "bg-amber-500/15 text-amber-300 border-amber-500/40"
                  : "bg-emerald-500/15 text-emerald-300 border-emerald-500/35"
              }`}
            >
              {bcdTimer.requires_elevation
                ? tr(dict, "hardware_ui.hpet_admin_badge")
                : bcdTimer.hpet_forced
                ? tr(dict, "hardware_ui.hpet_forced_badge")
                : tr(dict, "hardware_ui.hpet_clean_badge")}
            </span>
          )}
        </div>
        {bcdTimer && !bcdTimer.requires_elevation && (
          <div className="flex flex-wrap gap-3 text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            <span>useplatformclock: {bcdTimer.use_platform_clock === null ? "Unset (TSC)" : String(bcdTimer.use_platform_clock)}</span>
            <span>• useplatformtick: {bcdTimer.use_platform_tick === null ? "Unset" : String(bcdTimer.use_platform_tick)}</span>
            <span>• disabledynamictick: {bcdTimer.disable_dynamic_tick === null ? "Unset" : String(bcdTimer.disable_dynamic_tick)}</span>
          </div>
        )}
        <div className="flex justify-end">
          <button
            disabled={busyHpetClean}
            onClick={onCleanBcdHpet}
            className="px-3.5 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-60"
            style={{
              borderColor: bcdTimer?.hpet_forced ? "#F59E0B" : gpuAccent,
              color: bcdTimer?.hpet_forced ? "var(--tone-amber)" : mixAccentInk(gpuAccent),
            }}
          >
            {busyHpetClean && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
            {tr(dict, "hardware_ui.hpet_clean_btn")}
          </button>
        </div>
      </div>

      {(hasAmdGpu || hasAmdIgpu || hasIntelArc) && (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
          {hasAmdGpu && (
            <div
              className="p-4 rounded-xl border space-y-3"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: "rgba(239,68,68,0.35)" }}
            >
              <div className="text-sm font-semibold flex items-center gap-2">
                <Zap className="w-4 h-4 text-rose-400" />
                {tr(dict, "hardware_ui.ulps_task_title")}
              </div>
              <p className="text-xs" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "hardware_ui.ulps_task_desc")}
              </p>
              <div className="flex flex-wrap gap-2">
                <button
                  disabled={busyUlpsTask || system.power.laptop_shield_active}
                  onClick={() => onToggleUlpsTask(true)}
                  className="px-3 py-1.5 rounded-lg bg-rose-500 text-white text-xs font-semibold cursor-pointer disabled:opacity-45"
                >
                  {tr(dict, "hardware_ui.ulps_task_enable")}
                </button>
                <button
                  disabled={busyUlpsTask}
                  onClick={() => onToggleUlpsTask(false)}
                  className="px-3 py-1.5 rounded-lg border text-xs cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  {tr(dict, "hardware_ui.ulps_task_remove")}
                </button>
              </div>
            </div>
          )}

          {(hasAmdIgpu || hasIntelArc) && (
            <div
              className="p-4 rounded-xl border space-y-2"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
            >
              <div className="text-sm font-semibold flex items-center gap-2">
                <Info className="w-4 h-4 text-cyan-400" />
                {hasIntelArc ? tr(dict, "hardware_ui.vendor_deeplink_title") : tr(dict, "hardware_ui.vendor_uma_title")}
              </div>
              <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                {hasIntelArc ? tr(dict, "hardware_ui.vendor_deeplink_desc") : tr(dict, "hardware_ui.vendor_uma_desc")}
              </p>
            </div>
          )}
        </div>
      )}
    </>
  );
}
