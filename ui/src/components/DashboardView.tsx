import { useMemo } from "react";
import { motion } from "motion/react";
import {
  BatteryCharging,
  CheckCircle2,
  Cpu,
  HardDrive,
  Laptop,
  Monitor,
  Play,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import type { ProfileDefinition, ProfilePreview, SystemProfile } from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";
import { HoverTooltip } from "./HoverTooltip";

interface DashboardViewProps {
  system: SystemProfile;
  profiles: ProfileDefinition[];
  selectedProfileId: string;
  onSelectProfile: (id: string) => void;
  preview: ProfilePreview | null;
  onApplyProfile: (profile: ProfileDefinition) => void;
  onOpenHardware?: () => void;
  scanPulseKey: number;
  lang: "es" | "en";
  dict: LocaleDict;
}

export function DashboardView({
  system,
  profiles,
  selectedProfileId,
  onSelectProfile,
  preview,
  onApplyProfile,
  onOpenHardware,
  scanPulseKey,
  lang,
  dict,
}: DashboardViewProps) {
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

  const primaryGpu =
    system.graphics.adapters.find((g) => !g.is_integrated) ||
    system.graphics.adapters[0];
  const integratedGpu = system.graphics.adapters.find((g) => g.is_integrated);

  const cards = [
    {
      title: tr(dict, "dashboard.os_card"),
      icon: Monitor,
      value: `${system.os.family === "windows11" ? "Windows 11" : "Windows 10"} ${
        system.os.is_ltsc ? "LTSC" : ""
      }`,
      sub: `Build ${system.os.build}.${system.os.ubr} (${system.os.display_version})`,
    },
    {
      title: tr(dict, "dashboard.cpu_card"),
      icon: Cpu,
      value: system.cpu.brand,
      sub: system.cpu.is_hybrid
        ? `${system.cpu.p_cores} P-Cores / ${system.cpu.e_cores} E-Cores`
        : `${system.cpu.physical_cores}C / ${system.cpu.logical_cores}T${
            system.cpu.x3d_tier !== "none" ? ` • ${system.cpu.x3d_tier}` : ""
          }`,
    },
    {
      title: tr(dict, "dashboard.gpu_card"),
      icon: Sparkles,
      value: primaryGpu ? primaryGpu.name : "N/A",
      sub: `${
        primaryGpu ? `${(primaryGpu.vram_mb / 1024).toFixed(1)} GB VRAM` : ""
      }${integratedGpu && integratedGpu !== primaryGpu ? ` + iGPU` : ""} • ReBAR: ${
        system.graphics.rebar_status === "enabled"
          ? system.graphics.rebar_bar_mb
            ? `ON (${system.graphics.rebar_bar_mb} MB)`
            : "ON"
          : system.graphics.rebar_status
      }`,
    },
    {
      title: tr(dict, "dashboard.ram_card"),
      icon: HardDrive,
      value: `${system.memory.total_gb.toFixed(1)} GB RAM`,
      sub: `${system.memory.channel_mode.replace("_", " ")} (${
        system.memory.populated_dimms
      }/${system.memory.total_slots} DIMMs)`,
    },
    {
      title: tr(dict, "dashboard.chassis_card"),
      icon: system.power.form_factor === "laptop" ? Laptop : BatteryCharging,
      value:
        system.power.form_factor === "laptop"
          ? `Laptop (${system.power.battery_percent ?? "?"}%)`
          : "Desktop PC",
      sub: `S3 ACPI: ${
        system.power.s3_sleep_supported === true
          ? "Supported"
          : system.power.s3_sleep_supported === false
          ? "S0ix Only"
          : "Unknown"
      }`,
    },
    {
      title: tr(dict, "dashboard.security_card"),
      icon: ShieldCheck,
      value: `VBS: ${system.security.vbs_enabled ? "ON" : "OFF"} • HVCI: ${
        system.security.hvci_enabled ? "ON" : "OFF"
      }`,
      sub:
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

  return (
    <div className="space-y-6">
      {/* Hardware scan grid */}
      <section className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-sm font-semibold uppercase tracking-wider" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "dashboard.hardware_scan_title")}
          </h2>
          <div className="flex flex-wrap gap-2">
            {system.power.laptop_shield_active && (
              <HoverTooltip
                title={tr(dict, "dashboard.guards.laptop_shield")}
                content={tr(dict, "dashboard.guards.laptop_shield_tip")}
                tone="emerald"
                preferredPlacement="bottom"
              >
                <span className="text-[11px] font-mono-tech px-2.5 py-0.5 rounded-full bg-emerald-500/15 text-emerald-400 border border-emerald-500/30 cursor-help">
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
                <span className="text-[11px] font-mono-tech px-2.5 py-0.5 rounded-full bg-emerald-500/15 text-emerald-400 border border-emerald-500/30 cursor-help">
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
                <span className="text-[11px] font-mono-tech px-2.5 py-0.5 rounded-full bg-cyan-500/15 text-cyan-300 border border-cyan-500/30 cursor-help">
                  {tr(dict, "dashboard.guards.intel_hybrid")}
                </span>
              </HoverTooltip>
            )}
          </div>
        </div>

        <div
          key={scanPulseKey}
          className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(230px,1fr))]"
        >
          {cards.map((card, i) => {
            const Icon = card.icon;
            return (
              <motion.div
                key={card.title}
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.2, delay: i * 0.04 }}
                className="panel-surface shimmer-sweep p-4 rounded-xl border"
              >
                <div className="flex items-center justify-between mb-2">
                  <span className="text-xs font-medium" style={{ color: "var(--text-secondary)" }}>
                    {card.title}
                  </span>
                  <Icon
                    className="w-4 h-4 shrink-0"
                    style={{ color: selectedProfile?.accent_color }}
                    aria-hidden="true"
                  />
                </div>
                <div className="text-sm font-semibold truncate" title={card.value}>
                  {card.value}
                </div>
                <div
                  className="text-xs font-mono-tech tabular-nums mt-1 truncate"
                  title={card.sub}
                  style={{ color: "var(--text-secondary)" }}
                >
                  {card.sub}
                </div>
              </motion.div>
            );
          })}
        </div>

        {/* Cross-hardware synergy box */}
        <div className="panel-surface p-4 rounded-xl border flex flex-col md:flex-row md:items-center justify-between gap-3">
          <div>
            <div className="text-xs font-mono-tech uppercase" style={{ color: selectedProfile?.accent_color }}>
              {tr(dict, "dashboard.synergy_title")}
            </div>
            <div className="text-sm font-semibold mt-0.5">
              {lang === "es" ? system.combo.title_es : system.combo.title_en}
            </div>
          </div>
          <div className="flex flex-wrap gap-2">
            {recommendations.map((rec) => (
              <span
                key={rec}
                className="text-xs px-2.5 py-1 rounded-lg border"
                style={{
                  backgroundColor: "var(--bg-base)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                {rec}
              </span>
            ))}
          </div>
        </div>
      </section>

      {/* 10 Profiles Matrix */}
      <section className="space-y-4">
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-semibold uppercase tracking-wider" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "dashboard.profiles_title")}
          </h2>
        </div>

        <div className="space-y-2">
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "dashboard.progressive_tier")}
          </div>
          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(270px,1fr))]">
            {progressive.map((p) => {
              const active = p.id === selectedProfileId;
              return (
                <motion.button
                  key={p.id}
                  whileTap={{ scale: 0.985 }}
                  onClick={() => onSelectProfile(p.id)}
                  className="p-4 rounded-xl border text-left cursor-pointer transition-colors flex flex-col items-stretch justify-start h-full"
                  style={{
                    backgroundColor: active ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                    borderColor: active ? p.accent_color : "var(--border-subtle)",
                    boxShadow: active ? `0 0 24px -10px ${p.accent_color}` : undefined,
                  }}
                >
                  <div className="flex items-start justify-between gap-2 mb-2">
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
                          color: p.accent_color,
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
                </motion.button>
              );
            })}
          </div>
        </div>

        <div className="space-y-2">
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "dashboard.specialized_tier")}
          </div>
          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(270px,1fr))]">
            {specialized.map((p) => {
              const active = p.id === selectedProfileId;
              return (
                <motion.button
                  key={p.id}
                  whileTap={{ scale: 0.985 }}
                  onClick={() => onSelectProfile(p.id)}
                  className="p-4 rounded-xl border text-left cursor-pointer transition-colors flex flex-col items-stretch justify-start h-full"
                  style={{
                    backgroundColor: active ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                    borderColor: active ? p.accent_color : "var(--border-subtle)",
                    boxShadow: active ? `0 0 24px -10px ${p.accent_color}` : undefined,
                  }}
                >
                  <div className="flex items-start justify-between gap-2 mb-2">
                    <span className="font-semibold text-sm leading-snug">
                      {tr(dict, `${p.i18n_key}.name`, p.id)}
                    </span>
                    <span
                      className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded shrink-0"
                      style={{
                        backgroundColor: `${p.accent_color}22`,
                        color: p.accent_color,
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
                </motion.button>
              );
            })}
          </div>
        </div>

        {/* Live Profile Preview Bar */}
        {selectedProfile && !preview && (
          <div
            className="h-24 rounded-xl border skeleton-shimmer"
            style={{ borderColor: selectedProfile.accent_color }}
          />
        )}
        {selectedProfile && preview && (
          <div
            className="p-5 rounded-xl border flex flex-col lg:flex-row lg:items-center justify-between gap-4"
            style={{
              backgroundColor: "var(--bg-panel)",
              borderColor: selectedProfile.accent_color,
            }}
          >
            <div className="space-y-1.5 min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-base font-semibold">
                  {tr(dict, `${selectedProfile.i18n_key}.name`)}
                </h3>
                {preview.laptop_variant_applied && (
                  <span className="text-[11px] font-mono-tech px-2 py-0.5 rounded bg-emerald-500/15 text-emerald-400">
                    {tr(dict, "dashboard.laptop_variant_note")}
                  </span>
                )}
              </div>
              <p
                className="text-xs leading-relaxed whitespace-normal break-words"
                style={{ color: "var(--text-secondary)" }}
              >
                {tr(dict, `${selectedProfile.i18n_key}.description`)}
              </p>
              <div className="flex flex-wrap items-center gap-4 text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                <span className="flex items-center gap-1.5">
                  <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />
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
                {onOpenHardware && (
                  <button
                    type="button"
                    onClick={onOpenHardware}
                    className="text-cyan-400 hover:underline cursor-pointer"
                  >
                    • {tr(dict, "power_ui.dashboard_link")}
                  </button>
                )}
              </div>
            </div>

            <motion.button
              whileTap={{ scale: 0.97 }}
              onClick={() => onApplyProfile(selectedProfile)}
              className="px-5 py-2.5 rounded-xl text-sm font-semibold text-black flex items-center gap-2 cursor-pointer shrink-0"
              style={{ backgroundColor: selectedProfile.accent_color }}
            >
              <Play className="w-4 h-4 fill-current" />
              {tr(dict, "dashboard.apply_profile")}
            </motion.button>
          </div>
        )}
      </section>
    </div>
  );
}
