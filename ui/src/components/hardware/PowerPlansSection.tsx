import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { AlertTriangle, ChevronDown, Info, Loader2, RotateCcw, Trash2, X, Zap } from "lucide-react";
import type { AutoSwitchConfig, EnrichedPowerPlan, PowerEngineStatus } from "../../types/winutility";
import { tr, type LocaleDict } from "../../lib/i18n";
import { getContrastInk, mixAccentInk } from "../../lib/themeColor";

interface PowerPlansSectionProps {
  powerStatus: PowerEngineStatus | null;
  loadingPower: boolean;
  selectedProfileId: string;
  lang: "es" | "en";
  cpuAccent: string;
  busyPlanId: string | null;
  rollingBackPlan: boolean;
  cleaningOrphans: boolean;
  enableIdleDisable: boolean;
  onChangeEnableIdleDisable: (val: boolean) => void;
  overrideIntelArcAspm: boolean;
  onChangeOverrideIntelArcAspm: (val: boolean) => void;
  onActivatePlan: (plan: EnrichedPowerPlan) => void;
  onRollback: () => void;
  onCleanupOrphans: () => void;
  autoCfg: AutoSwitchConfig | null;
  onChangeAutoCfg: (cfg: AutoSwitchConfig) => void;
  exesDraft: string;
  onChangeExesDraft: (val: string) => void;
  savingAutoSwitch: boolean;
  onSaveAutoSwitch: () => void;
  dict: LocaleDict;
}

export function PowerPlansSection({
  powerStatus,
  loadingPower,
  selectedProfileId,
  lang,
  cpuAccent,
  busyPlanId,
  rollingBackPlan,
  cleaningOrphans,
  enableIdleDisable,
  onChangeEnableIdleDisable,
  overrideIntelArcAspm,
  onChangeOverrideIntelArcAspm,
  onActivatePlan,
  onRollback,
  onCleanupOrphans,
  autoCfg,
  onChangeAutoCfg,
  exesDraft,
  onChangeExesDraft,
  savingAutoSwitch,
  onSaveAutoSwitch,
  dict,
}: PowerPlansSectionProps) {
  const [inspectedPlan, setInspectedPlan] = useState<EnrichedPowerPlan | null>(null);
  const [autoSwitchOpen, setAutoSwitchOpen] = useState(false);

  useEffect(() => {
    if (!inspectedPlan) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setInspectedPlan(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [inspectedPlan]);

  return (
    <>
      <section
        className="p-5 rounded-2xl border space-y-4"
        style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h3 className="text-base font-semibold flex items-center gap-2">
              <Zap className="w-4 h-4" style={{ color: cpuAccent }} />
              {tr(dict, "power_ui.title")}
            </h3>
            <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "power_ui.subtitle")}
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {powerStatus?.rollback_record && (
              <button
                disabled={rollingBackPlan}
                onClick={onRollback}
                className="px-3 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-60"
                style={{ borderColor: cpuAccent, color: mixAccentInk(cpuAccent) }}
              >
                {rollingBackPlan ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <RotateCcw className="w-3.5 h-3.5" />}
                {tr(dict, "power_ui.rollback_btn")}
              </button>
            )}
            <button
              disabled={cleaningOrphans}
              onClick={onCleanupOrphans}
              className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-60"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              {cleaningOrphans ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Trash2 className="w-3.5 h-3.5" />}
              {tr(dict, "power_ui.cleanup_orphans_btn")}
            </button>
          </div>
        </div>

        {powerStatus && (
          <div className="flex flex-wrap items-center gap-2 text-[11px] font-mono-tech">
            <span className="px-2.5 py-1 rounded-lg border bg-white/5" style={{ borderColor: "var(--border-subtle)" }}>
              {tr(dict, "power_ui.active_scheme")} <strong className="text-cyan-300">{powerStatus.active_name}</strong>
            </span>
            <span
              className={`px-2.5 py-1 rounded-lg border ${
                powerStatus.s3_supported
                  ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-300"
                  : "border-amber-500/35 bg-amber-500/10 text-amber-300"
              }`}
            >
              {powerStatus.s3_supported ? tr(dict, "power_ui.s3_supported") : tr(dict, "power_ui.s0_only")}
            </span>
            {powerStatus.intel_arc_detected && (
              <span className="px-2.5 py-1 rounded-lg border border-blue-500/35 bg-blue-500/10 text-blue-300">
                {tr(dict, "power_ui.arc_guard_badge")}
              </span>
            )}
          </div>
        )}

        {powerStatus?.intel_arc_detected && (
          <label className="flex items-center gap-2 text-xs text-amber-300 cursor-pointer">
            <input
              type="checkbox"
              checked={overrideIntelArcAspm}
              onChange={(e) => onChangeOverrideIntelArcAspm(e.target.checked)}
            />
            <span>{tr(dict, "power_ui.arc_override_optin")}</span>
          </label>
        )}

        {loadingPower && !powerStatus ? (
          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
            {Array.from({ length: 6 }).map((_, i) => (
              <div key={i} className="h-32 rounded-xl border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
            ))}
          </div>
        ) : (
          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(270px,1fr))]">
            {(powerStatus?.plans ?? []).map((plan) => {
              const linked = plan.profile_link === selectedProfileId;
              const blocked = Boolean(plan.blocked_reason);
              const t = plan.i18n[lang] ?? plan.i18n["en"] ?? { summary: "", calibration: "" };
              return (
                <div
                  key={plan.id}
                  className="p-4 rounded-xl border flex flex-col justify-between gap-3"
                  style={{
                    backgroundColor: plan.active_now || linked ? "var(--bg-panel-elevated)" : "var(--bg-inset)",
                    borderColor: plan.active_now
                      ? "#10B981"
                      : linked
                      ? cpuAccent
                      : blocked
                      ? "rgba(244,63,94,0.4)"
                      : "var(--border-subtle)",
                    opacity: blocked ? 0.72 : 1,
                  }}
                >
                  <div className="space-y-1.5">
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="text-xs font-semibold">{plan.display_name}</div>
                        <div className="flex flex-wrap gap-1 mt-1">
                          {linked && (
                            <span
                              className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded"
                              style={{ backgroundColor: `${cpuAccent}22`, color: mixAccentInk(cpuAccent) }}
                            >
                              {tr(dict, "power_ui.linked_badge")}
                            </span>
                          )}
                          {plan.active_now && (
                            <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300">
                              {tr(dict, "power_ui.active_badge")}
                            </span>
                          )}
                          {blocked && (
                            <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-rose-500/15 text-rose-300">
                              {tr(dict, "power_ui.blocked_laptop")}
                            </span>
                          )}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() => setInspectedPlan(plan)}
                        aria-label={plan.display_name}
                        className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5 shrink-0"
                        style={{ borderColor: "var(--border-subtle)", color: mixAccentInk(cpuAccent) }}
                      >
                        <Info className="w-3.5 h-3.5" />
                      </button>
                    </div>
                    <p className="text-[11px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                      {t.summary}
                    </p>
                    <div className="text-[10px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                      {tr(dict, "power_ui.base_label")} {plan.resolved_base_label} · AC {plan.cpu_min_max_ac} · DC {plan.cpu_min_max_dc}
                    </div>
                    {plan.id === "plan_zero_latency_overdrive" && !blocked && !powerStatus?.ryzen_x3d_active && (
                      <label className="flex items-start gap-2 pt-1 text-[10px] text-rose-300 cursor-pointer">
                        <input
                          type="checkbox"
                          checked={enableIdleDisable}
                          onChange={(e) => onChangeEnableIdleDisable(e.target.checked)}
                        />
                        <span>{tr(dict, "power_ui.idle_disable_optin")}</span>
                      </label>
                    )}
                  </div>

                  <button
                    disabled={blocked || busyPlanId !== null}
                    onClick={() => onActivatePlan(plan)}
                    className="px-3 py-1.5 rounded-lg border text-xs font-semibold flex items-center gap-1.5 self-start cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed"
                    style={{
                      borderColor: plan.active_now ? "#10B981" : cpuAccent,
                      backgroundColor: plan.active_now ? "#10B981" : "transparent",
                      color: plan.active_now ? getContrastInk("#10B981") : mixAccentInk(cpuAccent),
                    }}
                  >
                    {busyPlanId === plan.id && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                    {plan.active_now ? tr(dict, "power_ui.active_badge") : tr(dict, "power_ui.activate_btn")}
                  </button>
                </div>
              );
            })}
          </div>
        )}

        {autoCfg && (
          <div className="rounded-xl border overflow-hidden" style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-inset)" }}>
            <button
              type="button"
              onClick={() => setAutoSwitchOpen((v) => !v)}
              className="w-full px-4 py-3 flex items-center justify-between text-xs font-semibold cursor-pointer hover:bg-white/5"
            >
              <span className="flex items-center gap-2">
                <AlertTriangle className="w-4 h-4 text-cyan-400" />
                {tr(dict, "power_ui.autoswitch_title")}
              </span>
              <ChevronDown className={`w-4 h-4 transition-transform ${autoSwitchOpen ? "rotate-180" : ""}`} />
            </button>
            {autoSwitchOpen && (
              <div className="p-4 border-t space-y-3 text-xs" style={{ borderColor: "var(--border-subtle)" }}>
                <p style={{ color: "var(--text-secondary)" }}>{tr(dict, "power_ui.autoswitch_desc")}</p>
                <div className="flex flex-wrap gap-4">
                  <label className="flex items-center gap-2 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={autoCfg.enabled}
                      onChange={(e) => onChangeAutoCfg({ ...autoCfg, enabled: e.target.checked })}
                    />
                    <span className="font-semibold">{tr(dict, "power_ui.autoswitch_enable")}</span>
                  </label>
                  <label className="flex items-center gap-2 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={autoCfg.game_boost_enabled}
                      onChange={(e) => onChangeAutoCfg({ ...autoCfg, game_boost_enabled: e.target.checked })}
                    />
                    <span>{tr(dict, "power_ui.autoswitch_game_boost")}</span>
                  </label>
                  <label className="flex items-center gap-2 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={autoCfg.laptop_ac_dc_enabled}
                      onChange={(e) => onChangeAutoCfg({ ...autoCfg, laptop_ac_dc_enabled: e.target.checked })}
                    />
                    <span>{tr(dict, "power_ui.autoswitch_laptop_acdc")}</span>
                  </label>
                </div>
                <label className="block space-y-1">
                  <span style={{ color: "var(--text-secondary)" }}>{tr(dict, "power_ui.autoswitch_exes")}</span>
                  <input
                    value={exesDraft}
                    onChange={(e) => onChangeExesDraft(e.target.value)}
                    className="w-full px-3 py-1.5 rounded-lg border font-mono-tech outline-none"
                    style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
                  />
                </label>
                <button
                  disabled={savingAutoSwitch}
                  onClick={onSaveAutoSwitch}
                  className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
                  style={{ backgroundColor: cpuAccent, color: getContrastInk(cpuAccent) }}
                >
                  {savingAutoSwitch && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                  {tr(dict, "power_ui.autoswitch_save")}
                </button>
              </div>
            )}
          </div>
        )}
      </section>

      <AnimatePresence>
        {inspectedPlan && (
          <>
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              onClick={() => setInspectedPlan(null)}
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
              style={{ backgroundColor: "var(--bg-panel)", borderColor: cpuAccent }}
            >
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="text-[11px] font-mono-tech uppercase" style={{ color: mixAccentInk(cpuAccent) }}>
                    {tr(dict, "power_ui.drawer_title")}
                  </div>
                  <h3 className="text-base font-semibold mt-0.5">{inspectedPlan.display_name}</h3>
                </div>
                <button
                  type="button"
                  onClick={() => setInspectedPlan(null)}
                  aria-label={tr(dict, "modals.global_revert.close_btn", "Close")}
                  className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <X className="w-4 h-4" />
                </button>
              </div>
              <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                {(inspectedPlan.i18n[lang] ?? inspectedPlan.i18n["en"])?.summary}
              </p>
              <div className="p-3 rounded-xl border space-y-1.5 text-xs" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                <div className="font-mono-tech text-[11px]" style={{ color: mixAccentInk(cpuAccent) }}>
                  {tr(dict, "power_ui.drawer_calibration")}
                </div>
                <div>{(inspectedPlan.i18n[lang] ?? inspectedPlan.i18n["en"])?.calibration}</div>
                <div className="font-mono-tech text-[11px] select-text" style={{ color: "var(--text-secondary)" }}>
                  Base GUID: {inspectedPlan.resolved_base_guid}
                </div>
                <div className="font-mono-tech text-[11px]" style={{ color: "var(--text-secondary)" }}>
                  AC: {inspectedPlan.cpu_min_max_ac} · DC: {inspectedPlan.cpu_min_max_dc}
                </div>
              </div>
            </motion.aside>
          </>
        )}
      </AnimatePresence>
    </>
  );
}
