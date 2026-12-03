import { Disc, Package, RefreshCw, Wrench } from "lucide-react";
import type { NavSection } from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";

interface RoadmapPlaceholderViewProps {
  section: Extract<NavSection, "app_hub" | "config" | "updates" | "iso_studio">;
  dict: LocaleDict;
  accentColor: string;
}

const META: Record<
  RoadmapPlaceholderViewProps["section"],
  { icon: typeof Package; badgeKey: string; descKey: string }
> = {
  app_hub: {
    icon: Package,
    badgeKey: "roadmap.phase3_badge",
    descKey: "roadmap.app_hub_desc",
  },
  config: {
    icon: Wrench,
    badgeKey: "roadmap.phase3_badge",
    descKey: "roadmap.config_desc",
  },
  updates: {
    icon: RefreshCw,
    badgeKey: "roadmap.phase3_badge",
    descKey: "roadmap.updates_desc",
  },
  iso_studio: {
    icon: Disc,
    badgeKey: "roadmap.phase4_badge",
    descKey: "roadmap.iso_studio_desc",
  },
};

export function RoadmapPlaceholderView({
  section,
  dict,
  accentColor,
}: RoadmapPlaceholderViewProps) {
  const cfg = META[section];
  const Icon = cfg.icon;

  return (
    <div
      className="p-8 rounded-2xl border max-w-2xl mx-auto mt-10 space-y-4"
      style={{
        backgroundColor: "var(--bg-panel)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div className="flex items-center gap-3">
        <div
          className="w-11 h-11 rounded-xl border flex items-center justify-center"
          style={{ backgroundColor: "var(--bg-base)", borderColor: accentColor }}
        >
          <Icon className="w-5 h-5" style={{ color: accentColor }} />
        </div>
        <div>
          <span
            className="text-[11px] font-mono-tech px-2 py-0.5 rounded border"
            style={{ borderColor: accentColor, color: accentColor }}
          >
            {tr(dict, cfg.badgeKey)}
          </span>
          <h2 className="text-lg font-semibold mt-1">
            {tr(dict, `nav.${section}`)}
          </h2>
        </div>
      </div>

      <p className="text-sm leading-relaxed" style={{ color: "var(--text-secondary)" }}>
        {tr(dict, cfg.descKey)}
      </p>
    </div>
  );
}
