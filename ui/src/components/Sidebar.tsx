import { motion } from "motion/react";
import {
  Activity,
  Cpu,
  Disc,
  History,
  LayoutDashboard,
  Package,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
  Wrench,
} from "lucide-react";
import type { NavSection } from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";
import pkg from "../../package.json";

interface SidebarProps {
  active: NavSection;
  onSelect: (section: NavSection) => void;
  activeTaskSection?: NavSection | null;
  dict: LocaleDict;
  accentColor: string;
}

const NAV_GROUPS: {
  groupKey: string;
  items: { id: NavSection; icon: typeof LayoutDashboard; phase?: string }[];
}[] = [
  {
    groupKey: "nav_groups.overview",
    items: [
      { id: "dashboard", icon: LayoutDashboard },
      { id: "app_hub", icon: Package },
    ],
  },
  {
    groupKey: "nav_groups.optimize",
    items: [
      { id: "tweaks", icon: SlidersHorizontal },
      { id: "cleanup", icon: Sparkles },
      { id: "hardware", icon: Cpu },
    ],
  },
  {
    groupKey: "nav_groups.system",
    items: [
      { id: "config", icon: Wrench },
      { id: "updates", icon: RefreshCw },
      { id: "iso_studio", icon: Disc },
      { id: "rollback", icon: History },
    ],
  },
];

export function Sidebar({ active, onSelect, activeTaskSection, dict, accentColor }: SidebarProps) {
  return (
    <aside
      className="w-60 shrink-0 h-full flex flex-col border-r"
      style={{
        backgroundColor: "var(--bg-panel)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div
        data-tauri-drag-region
        className="h-12 shrink-0 px-4 flex items-center gap-3 border-b"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <div
          className="w-7 h-7 rounded-lg flex items-center justify-center border pointer-events-none"
          style={{
            backgroundColor: "var(--bg-panel-elevated)",
            borderColor: accentColor,
            boxShadow: `0 0 18px -6px ${accentColor}`,
          }}
        >
          <Activity className="w-3.5 h-3.5" style={{ color: accentColor }} aria-hidden="true" />
        </div>
        <div className="pointer-events-none">
          <div className="font-semibold tracking-tight text-sm leading-tight">
            {tr(dict, "app.name", "WinUtility DB")}
          </div>
          <div className="text-[10px] font-mono-tech tabular-nums" style={{ color: "var(--text-secondary)" }}>
            v{pkg.version} • RUST CORE
          </div>
        </div>
      </div>

      <nav className="flex-1 p-3 space-y-4 overflow-y-auto" aria-label="Main navigation">
        {NAV_GROUPS.map((group) => (
          <div key={group.groupKey} className="space-y-1">
            <div
              className="px-3 text-[10px] font-semibold tracking-wide"
              style={{ color: "var(--text-secondary)" }}
            >
              {tr(dict, group.groupKey, group.groupKey)}
            </div>
            {group.items.map((item) => {
              const Icon = item.icon;
              const isActive = active === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  aria-current={isActive ? "page" : undefined}
                  onClick={() => onSelect(item.id)}
                  className="relative w-full flex items-center gap-3 px-3 py-2 rounded-lg text-sm font-medium transition-colors text-left cursor-pointer hover:bg-white/5"
                  style={{
                    color: isActive ? "var(--text-primary)" : "var(--text-secondary)",
                  }}
                >
                  {isActive && (
                    <motion.div
                      layoutId="sidebar-active-pill"
                      transition={{ type: "spring", stiffness: 420, damping: 34 }}
                      className="absolute inset-0 rounded-lg border"
                      style={{
                        backgroundColor: "var(--bg-panel-elevated)",
                        borderColor: "var(--border-subtle)",
                      }}
                    />
                  )}
                  {isActive && (
                    <motion.div
                      layoutId="sidebar-accent-bar"
                      transition={{ type: "spring", stiffness: 420, damping: 34 }}
                      className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r"
                      style={{ backgroundColor: accentColor }}
                    />
                  )}
                  <Icon
                    className="w-4 h-4 relative z-10 shrink-0"
                    style={{ color: isActive ? accentColor : undefined }}
                    aria-hidden="true"
                  />
                  <span className="relative z-10 flex-1 truncate">
                    {tr(dict, `nav.${item.id}`, item.id)}
                  </span>
                  {activeTaskSection === item.id && (
                    <span
                      className="relative z-10 w-2 h-2 rounded-full animate-pulse shrink-0"
                      style={{ backgroundColor: accentColor }}
                    />
                  )}
                  {item.phase && (
                    <span
                      className="relative z-10 text-[10px] font-mono-tech px-1.5 py-0.5 rounded border"
                      style={{
                        borderColor: "var(--border-subtle)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      {item.phase}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        ))}
      </nav>
    </aside>
  );
}
