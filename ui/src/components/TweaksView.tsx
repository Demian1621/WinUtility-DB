import { useMemo, useState } from "react";
import { motion } from "motion/react";
import { Check, Info, Play, ShieldAlert } from "lucide-react";
import type {
  EvaluatedTweak,
  TweakCategory,
  TweakDefinition,
} from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";
import { HoverTooltip } from "./HoverTooltip";

interface TweaksViewProps {
  tweaks: TweakDefinition[];
  evaluatedMap: Record<string, EvaluatedTweak>;
  selectedIds: string[];
  onToggleId: (id: string) => void;
  onClearSelection: () => void;
  onApplySelected: () => void;
  onInspect: (tweak: TweakDefinition) => void;
  dict: LocaleDict;
  accentColor: string;
}

const CATEGORIES: TweakCategory[] = [
  "essentials",
  "gaming",
  "privacy_ai",
  "ui_ux",
  "network_latency",
  "debloat_appx",
  "advanced",
];

type QuickFilter = "all" | "safe" | "gaming" | "laptop" | "win10" | "win11" | "applied";

const FILTERS: QuickFilter[] = [
  "all",
  "safe",
  "gaming",
  "laptop",
  "win10",
  "win11",
  "applied",
];

export function TweaksView({
  tweaks,
  evaluatedMap,
  selectedIds,
  onToggleId,
  onClearSelection,
  onApplySelected,
  onInspect,
  dict,
  accentColor,
}: TweaksViewProps) {
  const [category, setCategory] = useState<TweakCategory>("essentials");
  const [filter, setFilter] = useState<QuickFilter>("all");

  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  const visibleTweaks = useMemo(() => {
    return tweaks.filter((t) => {
      if (t.category !== category) return false;
      const ev = evaluatedMap[t.id];
      switch (filter) {
        case "safe":
          return t.risk_level === "none" || t.risk_level === "very_low";
        case "gaming":
          return t.tags.includes("gaming");
        case "laptop":
          return t.tags.includes("laptop") || t.hardware_filter.form_factor?.includes("laptop");
        case "win10":
          return t.os_support.includes("win10");
        case "win11":
          return t.os_support.includes("win11");
        case "applied":
          return ev?.live_state === "applied" || ev?.live_state === "partially_applied";
        default:
          return true;
      }
    });
  }, [tweaks, category, filter, evaluatedMap]);

  return (
    <div className="space-y-4">
      {/* 7 Sub-tabs */}
      <div
        className="flex flex-wrap gap-1.5 p-1.5 rounded-xl border"
        style={{
          backgroundColor: "var(--bg-panel)",
          borderColor: "var(--border-subtle)",
        }}
      >
        {CATEGORIES.map((cat) => {
          const active = cat === category;
          return (
            <button
              key={cat}
              onClick={() => setCategory(cat)}
              className="relative px-3 py-1.5 rounded-lg text-xs font-medium cursor-pointer transition-colors"
              style={{
                color: active ? "var(--text-primary)" : "var(--text-secondary)",
              }}
            >
              {active && (
                <motion.div
                  layoutId="tweaks-subtab-pill"
                  transition={{ type: "spring", stiffness: 400, damping: 32 }}
                  className="absolute inset-0 rounded-lg border"
                  style={{
                    backgroundColor: "var(--bg-panel-elevated)",
                    borderColor: accentColor,
                  }}
                />
              )}
              <span className="relative z-10">
                {tr(dict, `tweaks_ui.categories.${cat}`, cat)}
              </span>
            </button>
          );
        })}
      </div>

      {/* Filters & Batch Actions */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap gap-1.5">
          {FILTERS.map((f) => {
            const active = f === filter;
            return (
              <button
                key={f}
                onClick={() => setFilter(f)}
                className="px-2.5 py-1 rounded-md text-xs font-mono-tech border cursor-pointer transition-colors"
                style={{
                  backgroundColor: active ? `${accentColor}20` : "var(--bg-panel)",
                  borderColor: active ? accentColor : "var(--border-subtle)",
                  color: active ? accentColor : "var(--text-secondary)",
                }}
              >
                {tr(dict, `tweaks_ui.filters.${f}`, f)}
              </button>
            );
          })}
        </div>

        {selectedIds.length > 0 && (
          <div className="flex items-center gap-2">
            <button
              onClick={onClearSelection}
              className="px-3 py-1.5 rounded-lg border text-xs cursor-pointer"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            >
              {tr(dict, "tweaks_ui.select_none")} ({selectedIds.length})
            </button>
            <button
              onClick={onApplySelected}
              className="px-3.5 py-1.5 rounded-lg text-xs font-semibold text-black flex items-center gap-1.5 cursor-pointer"
              style={{ backgroundColor: accentColor }}
            >
              <Play className="w-3.5 h-3.5 fill-current" />
              {tr(dict, "tweaks_ui.apply_selected")} ({selectedIds.length})
            </button>
          </div>
        )}
      </div>

      {/* Clean Tweak Rows */}
      <div className="space-y-2">
        {visibleTweaks.map((t) => {
          const ev = evaluatedMap[t.id];
          const isSelected = selectedSet.has(t.id);
          const isBlocked =
            ev && ev.compatibility !== "applicable";
          const liveState = ev?.live_state ?? "unknown";
          const isApplied = liveState === "applied";
          const isPartial = liveState === "partially_applied";

          const statusLabel = isBlocked
            ? ev.compatibility === "blocked_by_guard"
              ? tr(dict, "tweaks_ui.status.blocked_guard")
              : ev.compatibility === "not_applicable_os"
              ? tr(dict, "tweaks_ui.status.incompatible_os")
              : tr(dict, "tweaks_ui.status.incompatible_hw")
            : liveState === "applied"
            ? tr(dict, "tweaks_ui.status.applied")
            : liveState === "partially_applied"
            ? tr(dict, "tweaks_ui.status.partially_applied")
            : liveState === "unknown"
            ? tr(dict, "tweaks_ui.status.unknown")
            : tr(dict, "tweaks_ui.status.not_applied");

          return (
            <div
              key={t.id}
              className="group px-4 py-3 rounded-xl border flex items-center justify-between gap-3 transition-colors"
              style={{
                backgroundColor: "var(--bg-panel)",
                borderColor: isSelected ? accentColor : "var(--border-subtle)",
                opacity: isBlocked ? 0.6 : 1,
              }}
            >
              <div className="flex items-center gap-3.5 min-w-0">
                <button
                  disabled={isBlocked}
                  onClick={() => onToggleId(t.id)}
                  className="w-5 h-5 rounded-md border flex items-center justify-center shrink-0 cursor-pointer disabled:cursor-not-allowed transition-colors"
                  style={{
                    backgroundColor: isSelected ? accentColor : "var(--bg-base)",
                    borderColor: isSelected ? accentColor : "var(--border-subtle)",
                  }}
                >
                  {isSelected && <Check className="w-3.5 h-3.5 text-black stroke-[3]" />}
                </button>

                <div className="min-w-0">
                  <div className="flex items-center gap-2 flex-wrap">
                    <span className="text-sm font-medium truncate">
                      {tr(dict, `${t.i18n_key}.title`, t.id)}
                    </span>
                    <span
                      className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded border"
                      style={{
                        borderColor: "var(--border-subtle)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      {tr(dict, `${t.i18n_key}.risk_badge`)}
                    </span>
                    {t.requires_reboot && (
                      <HoverTooltip
                        content={tr(dict, "tweaks_ui.badges.requires_reboot_tip")}
                        tone="amber"
                      >
                        <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-400">
                          {tr(dict, "tweaks_ui.badges.requires_reboot")}
                        </span>
                      </HoverTooltip>
                    )}
                  </div>
                </div>
              </div>

              <div className="flex items-center gap-2 shrink-0">
                {ev?.active_warning && (
                  <HoverTooltip
                    title={tr(dict, "tweaks_ui.inspector.what_it_affects")}
                    content={tr(dict, `${t.i18n_key}.tradeoffs`)}
                    tone="amber"
                  >
                    <span
                      tabIndex={0}
                      aria-label={tr(dict, `${t.i18n_key}.tradeoffs`)}
                      className="p-1 rounded-md text-amber-400 hover:bg-amber-500/10 cursor-help outline-none"
                    >
                      <ShieldAlert className="w-4 h-4" />
                    </span>
                  </HoverTooltip>
                )}
                {ev?.compatibility === "blocked_by_guard" ? (
                  <HoverTooltip
                    title={tr(
                      dict,
                      ev.guard_reason === "ryzen_x3d"
                        ? "dashboard.guards.ryzen_x3d"
                        : "dashboard.guards.laptop_shield"
                    )}
                    content={tr(dict, `${t.i18n_key}.tradeoffs`)}
                    tone="emerald"
                  >
                    <span
                      className="text-[11px] font-mono-tech px-2 py-0.5 rounded cursor-help"
                      style={{
                        backgroundColor: "rgba(16, 185, 129, 0.14)",
                        color: "#34D399",
                      }}
                    >
                      {statusLabel}
                    </span>
                  </HoverTooltip>
                ) : (
                  <span
                    className="text-[11px] font-mono-tech px-2 py-0.5 rounded"
                    style={{
                      backgroundColor: isApplied
                        ? "rgba(16, 185, 129, 0.14)"
                        : isPartial
                        ? "rgba(245, 158, 11, 0.14)"
                        : "var(--bg-base)",
                      color: isApplied
                        ? "var(--tone-emerald, #10B981)"
                        : isPartial
                        ? "var(--tone-amber, #FBBF24)"
                        : "var(--text-secondary)",
                    }}
                  >
                    {statusLabel}
                  </span>
                )}
                <button
                  onClick={() => onInspect(t)}
                  aria-label="Inspect tweak"
                  className="p-1.5 rounded-lg border opacity-75 group-hover:opacity-100 cursor-pointer transition-all hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)", color: accentColor }}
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
