import { useCallback, useEffect, useMemo, useState } from "react";
import { motion } from "motion/react";
import {
  Activity,
  AlertTriangle,
  ArrowUpRight,
  Camera,
  CheckCircle2,
  Cpu,
  HardDrive,
  Laptop,
  Loader2,
  Monitor,
  Play,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import type {
  EvaluatedTweak,
  HealthMetricSnapshot,
  LiveTelemetrySnapshot,
  ProfileDefinition,
  ProfilePreview,
  SystemProfile,
  ToastTone,
  TweakCategory,
  TweakDefinition,
} from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk, mixAccentInk } from "../lib/themeColor";
import {
  captureHealthSnapshot,
  deleteHealthSnapshot,
  getLiveTelemetry,
  isTauriRuntime,
  listHealthSnapshots,
  setDisplayRefreshRate,
} from "../lib/tauriBridge";
import { HoverTooltip } from "./HoverTooltip";

interface DashboardViewProps {
  system: SystemProfile;
  profiles: ProfileDefinition[];
  tweaks?: TweakDefinition[];
  evaluated?: EvaluatedTweak[];
  selectedProfileId: string;
  onSelectProfile: (id: string) => void;
  preview: ProfilePreview | null;
  onApplyProfile: (profile: ProfileDefinition) => void;
  onOpenHardware?: () => void;
  onRefreshSystem?: () => Promise<void> | void;
  onNotify?: (tone: ToastTone, title: string, detail?: string) => void;
  dryRun?: boolean;
  scanPulseKey: number;
  isActive?: boolean;
  lang: "es" | "en";
  dict: LocaleDict;
}

function formatUptime(secs: number): string {
  const days = Math.floor(secs / 86400);
  const hours = Math.floor((secs % 86400) / 3600);
  const mins = Math.floor((secs % 3600) / 60);
  if (days > 0) return `${days}d ${hours}h ${mins}m`;
  if (hours > 0) return `${hours}h ${mins}m`;
  return `${mins}m`;
}

export function DashboardView({
  system,
  profiles,
  tweaks = [],
  evaluated = [],
  selectedProfileId,
  onSelectProfile,
  preview,
  onApplyProfile,
  onOpenHardware,
  onRefreshSystem,
  onNotify,
  dryRun = true,
  scanPulseKey,
  isActive = true,
  lang,
  dict,
}: DashboardViewProps) {
  const [telemetry, setTelemetry] = useState<LiveTelemetrySnapshot | null>(null);
  const [healthSnaps, setHealthSnaps] = useState<HealthMetricSnapshot[]>([]);
  const [snapLabel, setSnapLabel] = useState("");
  const [savingSnap, setSavingSnap] = useState(false);
  const [fixingHzDev, setFixingHzDev] = useState<string | null>(null);

  const loadHealthSnaps = useCallback(() => {
    if (!isTauriRuntime()) return;
    listHealthSnapshots()
      .then(setHealthSnaps)
      .catch(() => {});
  }, []);

  useEffect(() => {
    loadHealthSnaps();
  }, [loadHealthSnaps]);

  useEffect(() => {
    if (!isActive || !isTauriRuntime()) return;
    let cancelled = false;
    const poll = () => {
      getLiveTelemetry()
        .then((snap) => {
          if (!cancelled) setTelemetry(snap);
        })
        .catch(() => {});
    };
    poll();
    const timer = window.setInterval(poll, 2500);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [isActive]);

  const progressive = useMemo(
    () => profiles.filter((p) => p.tier === "progressive"),
    [profiles]
  );
  const specialized = useMemo(
    () => profiles.filter((p) => p.tier === "specialized"),
    [profiles]
  );
  const selectedProfile =
    profiles.find((p) => p.id === selectedProfileId) || profiles[0];
  const accentColor = selectedProfile?.accent_color ?? "#06B6D4";

  const primaryGpu =
    system.graphics.adapters.find((g) => !g.is_integrated) ||
    system.graphics.adapters[0];
  const integratedGpu = system.graphics.adapters.find((g) => g.is_integrated);

  const scoreMetrics = useMemo(() => {
    const catById: Record<string, TweakCategory> = {};
    for (const tw of tweaks) {
      catById[tw.id] = tw.category;
    }

    const applicable = evaluated.filter((e) => e.compatibility === "applicable");
    const appliedFull = applicable.filter((e) => e.live_state === "applied").length;
    const appliedPartial = applicable.filter(
      (e) => e.live_state === "partially_applied"
    ).length;
    const ratio =
      applicable.length > 0
        ? (appliedFull + appliedPartial * 0.5) / applicable.length
        : 0;
    const tweakPoints = Math.round(ratio * 75);
    const rebarBonus = system.graphics.rebar_status === "enabled" ? 15 : 5;
    const guardBonus = system.combo.active_guards.length > 0 ? 10 : 8;
    const score = Math.min(100, Math.max(10, tweakPoints + rebarBonus + guardBonus));

    const catOrder: TweakCategory[] = [
      "essentials",
      "gaming",
      "privacy_ai",
      "ui_ux",
      "network_latency",
      "debloat_appx",
      "advanced",
    ];
    const catStats: Record<string, { applied: number; total: number }> = {};
    for (const ev of applicable) {
      const cat = catById[ev.id];
      if (!cat) continue;
      if (!catStats[cat]) {
        catStats[cat] = { applied: 0, total: 0 };
      }
      catStats[cat].total += 1;
      if (ev.live_state === "applied") {
        catStats[cat].applied += 1;
      }
    }
    const categoryBreakdown = catOrder
      .map((category) => ({
        category,
        applied: catStats[category]?.applied ?? 0,
        total: catStats[category]?.total ?? 0,
      }))
      .filter((c) => c.total > 0);

    return {
      score,
      appliedFull,
      applicableCount: applicable.length,
      categoryBreakdown,
    };
  }, [evaluated, tweaks, system]);

  const specRows = [
    {
      label: tr(dict, "dashboard.cpu_card"),
      icon: Cpu,
      value: system.cpu.brand,
      meta: system.cpu.is_hybrid
        ? `${system.cpu.p_cores} P-Cores / ${system.cpu.e_cores} E-Cores`
        : `${system.cpu.physical_cores}C / ${system.cpu.logical_cores}T${
            system.cpu.x3d_tier !== "none" ? ` • ${system.cpu.x3d_tier}` : ""
          }`,
    },
    {
      label: tr(dict, "dashboard.gpu_card"),
      icon: Sparkles,
      value: primaryGpu ? primaryGpu.name : "N/A",
      meta: `${primaryGpu ? `${(primaryGpu.vram_mb / 1024).toFixed(1)} GB VRAM` : ""}${
        integratedGpu && integratedGpu !== primaryGpu ? " + iGPU" : ""
      } • ReBAR: ${
        system.graphics.rebar_status === "enabled"
          ? system.graphics.rebar_bar_mb
            ? `ON (${system.graphics.rebar_bar_mb} MB)`
            : "ON"
          : system.graphics.rebar_status
      }`,
    },
    {
      label: tr(dict, "dashboard.ram_card"),
      icon: HardDrive,
      value: `${system.memory.total_gb.toFixed(1)} GB${
        system.memory.memory_type && system.memory.memory_type !== "Unknown"
          ? ` ${system.memory.memory_type}`
          : " RAM"
      }`,
      meta: `${system.memory.channel_mode.replace("_", " ")} (${
        system.memory.populated_dimms
      }/${system.memory.total_slots} DIMMs)${
        system.memory.configured_speed_mhz
          ? ` • ${system.memory.configured_speed_mhz}${
              system.memory.rated_speed_mhz &&
              system.memory.rated_speed_mhz > system.memory.configured_speed_mhz
                ? ` / ${system.memory.rated_speed_mhz}`
                : ""
            } MHz`
          : ""
      }`,
      alertTag: system.memory.xmp_likely_disabled
        ? lang === "es"
          ? "XMP/EXPO OFF"
          : "XMP/EXPO OFF"
        : null,
    },
    {
      label: tr(dict, "dashboard.chassis_card"),
      icon: Laptop,
      value:
        system.power.form_factor === "laptop"
          ? `Laptop (${system.power.battery_percent ?? "?"}%)`
          : "Desktop PC",
      meta: `ACPI S3: ${
        system.power.s3_sleep_supported === true
          ? "Supported"
          : system.power.s3_sleep_supported === false
          ? "S0ix Only"
          : "Unknown"
      }`,
    },
    {
      label: tr(dict, "dashboard.security_card"),
      icon: ShieldCheck,
      value: `VBS: ${system.security.vbs_enabled ? "ON" : "OFF"} • HVCI: ${
        system.security.hvci_enabled ? "ON" : "OFF"
      }`,
      meta:
        system.security.vanguard_detected || system.security.faceit_detected
          ? tr(dict, "dashboard.guards.vanguard_alert")
          : system.security.is_elevated
          ? tr(dict, "app.elevated")
          : tr(dict, "app.non_elevated"),
    },
  ];

  const recommendations =
    lang === "es"
      ? system.combo.recommendations_es
      : system.combo.recommendations_en;

  const ringRadius = 62;
  const ringCirc = 2 * Math.PI * ringRadius;
  const ringOffset = ringCirc - (scoreMetrics.score / 100) * ringCirc;

  const impactAxes = selectedProfile
    ? [
        { key: "performance", val: selectedProfile.impact.performance },
        { key: "latency", val: selectedProfile.impact.latency },
        { key: "battery", val: selectedProfile.impact.battery },
        { key: "privacy", val: selectedProfile.impact.privacy },
      ]
    : [];

  return (
    <div className="space-y-6">
      {/* Cockpit OLED + Swiss Spec Sheet Bento (12-column asymmetric layout) */}
      <section
        key={scanPulseKey}
        className="grid grid-cols-1 lg:grid-cols-12 gap-4"
      >
        {/* Left: Live Telemetry & Optimization Cockpit (7 cols) */}
        <div className="lg:col-span-7 panel-surface rounded-2xl border p-5 flex flex-col justify-between gap-5">
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <div className="flex items-center gap-2 text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                <Monitor className="w-3.5 h-3.5" style={{ color: accentColor }} aria-hidden="true" />
                <span>{tr(dict, "dashboard.os_card")}</span>
              </div>
              <h1 className="text-2xl font-bold tracking-tight mt-1">
                {system.os.family === "windows11" ? "Windows 11" : "Windows 10"}{" "}
                {system.os.is_ltsc ? "LTSC" : ""}
              </h1>
              <div
                className="text-xs font-mono-tech tabular-nums mt-0.5"
                style={{ color: "var(--text-secondary)" }}
              >
                Build {system.os.build}.{system.os.ubr} • {system.os.display_version}
              </div>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {system.power.laptop_shield_active && (
                <HoverTooltip
                  title={tr(dict, "dashboard.guards.laptop_shield")}
                  content={tr(dict, "dashboard.guards.laptop_shield_tip")}
                  tone="emerald"
                  preferredPlacement="bottom"
                >
                  <span className="text-[11px] font-mono-tech px-2.5 py-0.5 rounded-full bg-emerald-500/12 text-emerald-400 border border-emerald-500/30 cursor-help">
                    {tr(dict, "dashboard.guards.laptop_shield")}
                  </span>
                </HoverTooltip>
              )}
              {system.cpu.ryzen_x3d_protection_active && (
                <HoverTooltip
                  title={tr(dict, "dashboard.guards.ryzen_x3d")}
                  content={tr(dict, "dashboard.guards.ryzen_x3d_tip")}
                  tone="emerald"
                  preferredPlacement="bottom"
                >
                  <span className="text-[11px] font-mono-tech px-2.5 py-0.5 rounded-full bg-emerald-500/12 text-emerald-400 border border-emerald-500/30 cursor-help">
                    {tr(dict, "dashboard.guards.ryzen_x3d")}
                  </span>
                </HoverTooltip>
              )}
              {system.cpu.is_hybrid && (
                <HoverTooltip
                  title={tr(dict, "dashboard.guards.intel_hybrid")}
                  content={tr(dict, "dashboard.guards.intel_hybrid_tip")}
                  tone="cyan"
                  preferredPlacement="bottom"
                >
                  <span className="text-[11px] font-mono-tech px-2.5 py-0.5 rounded-full bg-cyan-500/12 text-cyan-300 border border-cyan-500/30 cursor-help">
                    {tr(dict, "dashboard.guards.intel_hybrid")}
                  </span>
                </HoverTooltip>
              )}
            </div>
          </div>

          {/* Center: Precision Score Ring + Live Category Breakdown */}
          <div className="flex flex-col sm:flex-row sm:items-center gap-6 py-1">
            <div className="relative w-40 h-40 shrink-0 flex items-center justify-center self-center sm:self-auto">
              <svg width="156" height="156" viewBox="0 0 156 156" className="-rotate-90" aria-hidden="true">
                <circle
                  cx="78"
                  cy="78"
                  r={ringRadius}
                  fill="none"
                  stroke="var(--border-subtle)"
                  strokeWidth="10"
                />
                <motion.circle
                  cx="78"
                  cy="78"
                  r={ringRadius}
                  fill="none"
                  stroke={accentColor}
                  strokeWidth="10"
                  strokeLinecap="round"
                  strokeDasharray={ringCirc}
                  initial={{ strokeDashoffset: ringCirc }}
                  animate={{ strokeDashoffset: ringOffset }}
                  transition={{ duration: 0.65, ease: "easeOut" }}
                />
              </svg>
              <div className="absolute inset-0 flex flex-col items-center justify-center">
                <span className="text-4xl font-bold font-mono-tech tabular-nums leading-none">
                  {scoreMetrics.score}
                </span>
                <span className="text-xs font-mono-tech mt-1" style={{ color: "var(--text-secondary)" }}>
                  / 100
                </span>
              </div>
            </div>

            <div className="flex-1 min-w-[240px] space-y-3">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <div>
                  <div className="text-sm font-semibold">{tr(dict, "dashboard.score_title")}</div>
                  <p className="text-xs leading-relaxed mt-0.5" style={{ color: "var(--text-secondary)" }}>
                    {tr(dict, "dashboard.score_desc")}
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2 text-[11px] font-mono-tech tabular-nums shrink-0">
                  <span
                    className="px-2 py-0.5 rounded-md border"
                    style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                  >
                    Tweaks:{" "}
                    <strong style={{ color: "var(--accent-ink)" }}>
                      {scoreMetrics.appliedFull}/{scoreMetrics.applicableCount}
                    </strong>
                  </span>
                  <span
                    className="px-2 py-0.5 rounded-md border"
                    style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                  >
                    ReBAR:{" "}
                    <strong
                      className={
                        system.graphics.rebar_status === "enabled"
                          ? "text-emerald-400"
                          : "text-amber-400"
                      }
                    >
                      {system.graphics.rebar_status === "enabled" ? "ON" : system.graphics.rebar_status}
                    </strong>
                  </span>
                </div>
              </div>

              {scoreMetrics.categoryBreakdown.length > 0 && (
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-x-4 gap-y-2 pt-0.5">
                  {scoreMetrics.categoryBreakdown.map((item) => {
                    const pct = item.total > 0 ? Math.round((item.applied / item.total) * 100) : 0;
                    return (
                      <div key={item.category} className="space-y-1 min-w-0">
                        <div className="flex items-center justify-between gap-2 text-[11px]">
                          <span className="truncate" style={{ color: "var(--text-secondary)" }}>
                            {tr(dict, `tweaks_ui.categories.${item.category}`, item.category)}
                          </span>
                          <span className="font-mono-tech tabular-nums shrink-0">
                            {item.applied}/{item.total}
                          </span>
                        </div>
                        <div className="h-1 rounded-full bg-white/5 overflow-hidden">
                          <div
                            className="h-full rounded-full transition-[width] duration-300"
                            style={{
                              width: `${pct}%`,
                              backgroundColor: item.applied === item.total ? "var(--tone-emerald)" : accentColor,
                            }}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>

          {/* Footer: Real-Time Telemetry Strip */}
          <div
            className="pt-4 border-t grid grid-cols-2 sm:grid-cols-4 gap-3"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <div className="space-y-1">
              <div className="flex items-center gap-1.5 text-[11px]" style={{ color: "var(--text-secondary)" }}>
                <span
                  className="led-dot animate-pulse"
                  style={{ backgroundColor: accentColor, boxShadow: `0 0 6px ${accentColor}` }}
                />
                <span>{tr(dict, "dashboard.cpu_load")}</span>
              </div>
              <div className="text-sm font-semibold font-mono-tech tabular-nums">
                {telemetry ? `${telemetry.cpu_usage_percent.toFixed(0)}%` : "—"}
              </div>
              <div className="h-1 rounded-full overflow-hidden bg-white/5">
                <div
                  className="h-full rounded-full transition-[width] duration-300"
                  style={{
                    width: `${telemetry?.cpu_usage_percent ?? 0}%`,
                    backgroundColor: accentColor,
                  }}
                />
              </div>
            </div>

            <div className="space-y-1">
              <div className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "dashboard.ram_load")}
              </div>
              <div className="text-sm font-semibold font-mono-tech tabular-nums">
                {telemetry
                  ? `${telemetry.ram_used_gb.toFixed(1)} / ${telemetry.ram_total_gb.toFixed(0)} GB`
                  : `${system.memory.used_gb.toFixed(1)} / ${system.memory.total_gb.toFixed(0)} GB`}
              </div>
              <div className="h-1 rounded-full overflow-hidden bg-white/5">
                <div
                  className="h-full rounded-full transition-[width] duration-300"
                  style={{
                    width: `${
                      telemetry?.ram_usage_percent ??
                      (system.memory.total_gb > 0
                        ? (system.memory.used_gb / system.memory.total_gb) * 100
                        : 0)
                    }%`,
                    backgroundColor: "var(--tone-emerald, #10B981)",
                  }}
                />
              </div>
            </div>

            <div className="space-y-0.5">
              <div className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "dashboard.uptime")}
              </div>
              <div className="text-sm font-semibold font-mono-tech tabular-nums">
                {telemetry ? formatUptime(telemetry.uptime_secs) : "—"}
              </div>
              <div className="text-[10px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "dashboard.telemetry_live")}
              </div>
            </div>

            <div className="space-y-0.5">
              <div className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "dashboard.processes")}
              </div>
              <div className="text-sm font-semibold font-mono-tech tabular-nums">
                {telemetry ? telemetry.process_count : "—"}
              </div>
              <div className="text-[10px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                Active PIDs
              </div>
            </div>
          </div>
        </div>

        {/* Right: Swiss Industrial Hardware Spec Sheet (5 cols) */}
        <div className="lg:col-span-5 panel-surface rounded-2xl border p-5 flex flex-col justify-between gap-3">
          <div>
            <div className="flex items-center justify-between gap-2 pb-2.5 border-b swiss-divider">
              <span className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "dashboard.specs_title")}
              </span>
              {onOpenHardware && (
                <button
                  type="button"
                  onClick={onOpenHardware}
                  className="inline-flex items-center gap-1 text-xs font-medium cursor-pointer hover:underline"
                  style={{ color: "var(--accent-ink)" }}
                >
                  <span>{tr(dict, "nav.hardware")}</span>
                  <ArrowUpRight className="w-3.5 h-3.5" aria-hidden="true" />
                </button>
              )}
            </div>

            <div className="divide-y swiss-divider">
              {specRows.map((row) => {
                const Icon = row.icon;
                return (
                  <div key={row.label} className="py-2.5 flex items-start justify-between gap-3">
                    <div className="flex items-center gap-2 shrink-0 text-xs" style={{ color: "var(--text-secondary)" }}>
                      <Icon className="w-3.5 h-3.5" style={{ color: accentColor }} aria-hidden="true" />
                      <span>{row.label}</span>
                    </div>
                    <div className="text-right min-w-0">
                      <div className="text-xs font-semibold truncate flex items-center justify-end gap-1.5" title={row.value}>
                        {"alertTag" in row && row.alertTag && (
                          <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-400 border border-amber-500/35 shrink-0">
                            {row.alertTag}
                          </span>
                        )}
                        <span className="truncate">{row.value}</span>
                      </div>
                      <div
                        className="text-[11px] font-mono-tech tabular-nums truncate"
                        title={row.meta}
                        style={{ color: "var(--text-secondary)" }}
                      >
                        {row.meta}
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          <div
            className="pt-3 border-t space-y-2"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <div className="flex items-center justify-between gap-2 text-xs">
              <span className="font-mono-tech uppercase text-[10px]" style={{ color: "var(--accent-ink)" }}>
                <Activity className="w-3 h-3 inline mr-1" aria-hidden="true" />
                {tr(dict, "dashboard.synergy_title")}
              </span>
              <span className="font-semibold">
                {lang === "es" ? system.combo.title_es : system.combo.title_en}
              </span>
            </div>
            <div className="flex flex-wrap gap-1.5">
              {recommendations.map((rec) => (
                <span
                  key={rec}
                  className="text-[11px] px-2 py-0.5 rounded-md border"
                  style={{
                    backgroundColor: "var(--bg-inset)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  {rec}
                </span>
              ))}
            </div>
          </div>
        </div>
      </section>

      {/* Suboptimal Monitor Hz Alert + M5 Before/After Health Snapshot */}
      {(system.displays ?? []).some((d) => d.suboptimal_hz) && (
        <section
          className="rounded-xl border border-amber-500/40 bg-amber-500/10 p-3.5 flex flex-wrap items-center justify-between gap-3"
        >
          <div className="flex items-center gap-2.5 min-w-0">
            <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" aria-hidden="true" />
            <div className="text-xs min-w-0">
              <div className="font-semibold text-amber-300">
                {lang === "es"
                  ? "Monitor funcionando por debajo de su frecuencia máxima"
                  : "Monitor running below its maximum refresh rate"}
              </div>
              <div className="font-mono-tech text-[11px] truncate" style={{ color: "var(--text-secondary)" }}>
                {(system.displays ?? [])
                  .filter((d) => d.suboptimal_hz)
                  .map((d) => `${d.friendly_name}: ${d.current_hz} Hz → ${d.max_hz} Hz (${d.width}x${d.height})`)
                  .join(" • ")}
              </div>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {(system.displays ?? [])
              .filter((d) => d.suboptimal_hz)
              .map((d) => (
                <button
                  key={d.device_name}
                  type="button"
                  disabled={fixingHzDev !== null}
                  onClick={async () => {
                    setFixingHzDev(d.device_name);
                    try {
                      const msg = await setDisplayRefreshRate(d.device_name, d.max_hz, dryRun);
                      onNotify?.(dryRun ? "info" : "success", msg);
                      if (!dryRun && onRefreshSystem) await onRefreshSystem();
                    } catch (err) {
                      onNotify?.("error", tr(dict, "toasts.apply_err"), String(err));
                    } finally {
                      setFixingHzDev(null);
                    }
                  }}
                  className="px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
                  style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
                >
                  {fixingHzDev === d.device_name && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                  {lang === "es" ? `Aplicar ${d.max_hz} Hz` : `Apply ${d.max_hz} Hz`}
                </button>
              ))}
          </div>
        </section>
      )}

      <section className="panel-surface rounded-2xl border p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div className="text-xs font-semibold flex items-center gap-2">
              <Camera className="w-4 h-4" style={{ color: "var(--accent-ink)" }} aria-hidden="true" />
              <span>
                {lang === "es"
                  ? "Comparativa Antes vs Después (Snapshot de Salud)"
                  : "Before vs After Benchmark Snapshot"}
              </span>
            </div>
            <p className="text-[11px] mt-0.5" style={{ color: "var(--text-secondary)" }}>
              {lang === "es"
                ? "Guardá el estado base antes de optimizar y comparalo después para medir RAM, procesos y puntuación."
                : "Save a baseline before optimizing and compare afterward across Precision Score, RAM, and active PIDs."}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <input
              value={snapLabel}
              onChange={(e) => setSnapLabel(e.target.value)}
              placeholder={
                healthSnaps.length === 0
                  ? lang === "es"
                    ? "Ej: Antes (Stock)"
                    : "e.g. Before (Stock)"
                  : lang === "es"
                  ? "Ej: Después (Gaming)"
                  : "e.g. After (Gaming)"
              }
              className="px-2.5 py-1.5 rounded-lg border text-xs outline-none w-44"
              style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
            />
            <button
              type="button"
              disabled={savingSnap}
              onClick={async () => {
                setSavingSnap(true);
                try {
                  const fallbackLabel =
                    healthSnaps.length === 0
                      ? lang === "es"
                        ? "Antes"
                        : "Before"
                      : lang === "es"
                      ? "Después"
                      : "After";
                  const next = await captureHealthSnapshot(snapLabel.trim() || fallbackLabel, null);
                  setHealthSnaps(next);
                  setSnapLabel("");
                  onNotify?.(
                    "success",
                    lang === "es" ? "Snapshot de salud guardado" : "Health snapshot captured"
                  );
                } catch (err) {
                  onNotify?.("error", tr(dict, "toasts.apply_err"), String(err));
                } finally {
                  setSavingSnap(false);
                }
              }}
              className="px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {savingSnap ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Camera className="w-3.5 h-3.5" />}
              {lang === "es" ? "Capturar" : "Capture"}
            </button>
          </div>
        </div>

        {healthSnaps.length >= 2 && (() => {
          const latest = healthSnaps[0];
          const baseline = healthSnaps[healthSnaps.length - 1];
          const scoreDelta = latest.precision_score - baseline.precision_score;
          const tweaksDelta = latest.applied_tweaks - baseline.applied_tweaks;
          const ramDelta = latest.ram_used_gb - baseline.ram_used_gb;
          const pidsDelta = latest.process_count - baseline.process_count;
          const fmtSign = (n: number, suffix = "") => `${n > 0 ? "+" : ""}${n}${suffix}`;
          return (
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 text-xs font-mono-tech tabular-nums">
              <div className="p-2.5 rounded-lg border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px]" style={{ color: "var(--text-secondary)" }}>Score</div>
                <div className={scoreDelta >= 0 ? "text-emerald-400 font-bold" : "text-amber-400 font-bold"}>
                  {baseline.precision_score} → {latest.precision_score} ({fmtSign(scoreDelta)})
                </div>
              </div>
              <div className="p-2.5 rounded-lg border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px]" style={{ color: "var(--text-secondary)" }}>Tweaks</div>
                <div className={tweaksDelta >= 0 ? "text-emerald-400 font-bold" : "text-amber-400 font-bold"}>
                  {baseline.applied_tweaks} → {latest.applied_tweaks} ({fmtSign(tweaksDelta)})
                </div>
              </div>
              <div className="p-2.5 rounded-lg border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px]" style={{ color: "var(--text-secondary)" }}>RAM</div>
                <div className={ramDelta <= 0 ? "text-emerald-400 font-bold" : "text-amber-400 font-bold"}>
                  {baseline.ram_used_gb.toFixed(1)} → {latest.ram_used_gb.toFixed(1)} GB ({ramDelta > 0 ? "+" : ""}{ramDelta.toFixed(1)})
                </div>
              </div>
              <div className="p-2.5 rounded-lg border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px]" style={{ color: "var(--text-secondary)" }}>PIDs</div>
                <div className={pidsDelta <= 0 ? "text-emerald-400 font-bold" : "text-amber-400 font-bold"}>
                  {baseline.process_count} → {latest.process_count} ({fmtSign(pidsDelta)})
                </div>
              </div>
            </div>
          );
        })()}

        {healthSnaps.length > 0 && (
          <div className="flex flex-wrap gap-2">
            {healthSnaps.slice(0, 6).map((s) => (
              <div
                key={s.id}
                className="px-2.5 py-1 rounded-lg border text-[11px] font-mono-tech flex items-center gap-2"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              >
                <span className="font-semibold">{s.label}</span>
                <span style={{ color: "var(--text-secondary)" }}>
                  {s.precision_score}/100 · {s.ram_used_gb.toFixed(1)} GB · {s.process_count} PIDs
                </span>
                <button
                  type="button"
                  aria-label={`Delete ${s.label}`}
                  onClick={async () => {
                    try {
                      setHealthSnaps(await deleteHealthSnapshot(s.id));
                    } catch {
                      // ignore
                    }
                  }}
                  className="p-0.5 rounded hover:bg-white/10 text-rose-400 cursor-pointer"
                >
                  <Trash2 className="w-3 h-3" aria-hidden="true" />
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* Master Profiles Section */}
      <section className="space-y-4">
        <div className="flex items-center justify-between">
          <h2 className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "dashboard.profiles_title")}
          </h2>
        </div>

        {/* Hero Selected Profile Command Card */}
        {selectedProfile && !preview && (
          <div
            className="h-28 rounded-2xl border skeleton-shimmer"
            style={{ borderColor: accentColor }}
          />
        )}
        {selectedProfile && preview && (
          <div
            className="panel-surface rounded-2xl border p-5 relative overflow-hidden flex flex-col xl:flex-row xl:items-center justify-between gap-5"
            style={{
              borderColor: accentColor,
            }}
          >
            <div
              className="absolute left-0 top-0 bottom-0 w-1"
              style={{ backgroundColor: accentColor }}
            />
            <div className="space-y-2 min-w-0 pl-2 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-base font-bold tracking-tight">
                  {tr(dict, `${selectedProfile.i18n_key}.name`)}
                </h3>
                <span
                  className="text-[10px] font-mono-tech px-2 py-0.5 rounded"
                  style={{
                    backgroundColor: `${accentColor}22`,
                    color: "var(--accent-ink)",
                  }}
                >
                  L{selectedProfile.risk_level_num}
                </span>
                {preview.laptop_variant_applied && (
                  <span className="text-[11px] font-mono-tech px-2 py-0.5 rounded bg-emerald-500/15 text-emerald-400">
                    {tr(dict, "dashboard.laptop_variant_note")}
                  </span>
                )}
              </div>
              <p
                className="text-xs leading-relaxed whitespace-normal break-words max-w-3xl"
                style={{ color: "var(--text-secondary)" }}
              >
                {tr(dict, `${selectedProfile.i18n_key}.description`)}
              </p>

              <div className="flex flex-wrap items-center gap-4 text-xs font-mono-tech tabular-nums pt-0.5" style={{ color: "var(--text-secondary)" }}>
                <span className="flex items-center gap-1.5">
                  <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" aria-hidden="true" />
                  {preview.applicable_tweak_ids.length} {tr(dict, "dashboard.preview_tweaks_count")}
                </span>
                <span>
                  • {preview.already_applied_count} {tr(dict, "dashboard.preview_already_applied")}
                </span>
                {preview.blocked_tweak_ids.length > 0 && (
                  <span className="text-amber-400">
                    • {preview.blocked_tweak_ids.length} {tr(dict, "dashboard.preview_blocked_count")}
                  </span>
                )}
              </div>
            </div>

            <div className="flex flex-col sm:flex-row sm:items-center gap-4 shrink-0 pl-2 xl:pl-0">
              {/* 4 Compact 0..5 Impact Stepped Meters */}
              <div className="grid grid-cols-2 gap-x-4 gap-y-2 min-w-[216px]">
                {impactAxes.map((ax) => {
                  const clamped = Math.max(0, Math.min(5, ax.val));
                  return (
                    <div key={ax.key} className="space-y-1">
                      <div className="flex items-center justify-between text-[10px] font-mono-tech">
                        <span style={{ color: "var(--text-secondary)" }}>
                          {tr(dict, `dashboard.impact_labels.${ax.key}`, ax.key)}
                        </span>
                        <span className="tabular-nums font-semibold">
                          {clamped}/5
                        </span>
                      </div>
                      <div className="grid grid-cols-5 gap-1" aria-hidden="true">
                        {[1, 2, 3, 4, 5].map((step) => (
                          <div
                            key={step}
                            className={`h-1.5 rounded-full transition-colors ${
                              step <= clamped ? "" : "bg-white/10"
                            }`}
                            style={{
                              backgroundColor: step <= clamped ? accentColor : undefined,
                            }}
                          />
                        ))}
                      </div>
                    </div>
                  );
                })}
              </div>

              <motion.button
                type="button"
                whileTap={{ scale: 0.97 }}
                onClick={() => onApplyProfile(selectedProfile)}
                className="px-5 py-2.5 rounded-xl text-sm font-semibold flex items-center justify-center gap-2 cursor-pointer shrink-0"
                style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
              >
                <Play className="w-4 h-4 fill-current" aria-hidden="true" />
                {tr(dict, "dashboard.apply_profile")}
              </motion.button>
            </div>
          </div>
        )}

        {/* 6 Progressive Profiles */}
        <div className="space-y-2">
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "dashboard.progressive_tier")}
          </div>
          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(265px,1fr))]">
            {progressive.map((p) => {
              const active = p.id === selectedProfileId;
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => onSelectProfile(p.id)}
                  className="p-4 rounded-xl border text-left cursor-pointer transition-colors flex flex-col items-stretch justify-start h-full hover:bg-white/5"
                  style={{
                    backgroundColor: active ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                    borderColor: active ? p.accent_color : "var(--border-subtle)",
                    boxShadow: active ? `0 0 24px -12px ${p.accent_color}` : undefined,
                  }}
                >
                  <div className="flex items-start justify-between gap-2 mb-1.5">
                    <span className="font-semibold text-sm leading-snug">
                      {tr(dict, `${p.i18n_key}.name`, p.id)}
                    </span>
                    <div className="flex items-center gap-1.5 shrink-0">
                      {p.recommended && (
                        <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-cyan-500/20 text-cyan-300">
                          {tr(dict, "dashboard.recommended_badge")}
                        </span>
                      )}
                      <span
                        className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded"
                        style={{
                          backgroundColor: `${p.accent_color}22`,
                          color: mixAccentInk(p.accent_color),
                        }}
                      >
                        L{p.risk_level_num}
                      </span>
                    </div>
                  </div>
                  <p
                    className="text-xs leading-relaxed whitespace-normal break-words"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {tr(dict, `${p.i18n_key}.description`)}
                  </p>
                </button>
              );
            })}
          </div>
        </div>

        {/* 4 Specialized Profiles */}
        <div className="space-y-2">
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "dashboard.specialized_tier")}
          </div>
          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(265px,1fr))]">
            {specialized.map((p) => {
              const active = p.id === selectedProfileId;
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => onSelectProfile(p.id)}
                  className="p-4 rounded-xl border text-left cursor-pointer transition-colors flex flex-col items-stretch justify-start h-full hover:bg-white/5"
                  style={{
                    backgroundColor: active ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                    borderColor: active ? p.accent_color : "var(--border-subtle)",
                    boxShadow: active ? `0 0 24px -12px ${p.accent_color}` : undefined,
                  }}
                >
                  <div className="flex items-start justify-between gap-2 mb-1.5">
                    <span className="font-semibold text-sm leading-snug">
                      {tr(dict, `${p.i18n_key}.name`, p.id)}
                    </span>
                    <span
                      className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded shrink-0"
                      style={{
                        backgroundColor: `${p.accent_color}22`,
                        color: mixAccentInk(p.accent_color),
                      }}
                    >
                      L{p.risk_level_num}
                    </span>
                  </div>
                  <p
                    className="text-xs leading-relaxed whitespace-normal break-words"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {tr(dict, `${p.i18n_key}.description`)}
                  </p>
                </button>
              );
            })}
          </div>
        </div>
      </section>
    </div>
  );
}
