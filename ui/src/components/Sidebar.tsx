import { useRef } from "react";
import { motion } from "motion/react";
import {
  Cpu,
  Disc,
  Download,
  History,
  LayoutDashboard,
  Package,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
  Upload,
  Wrench,
} from "lucide-react";
import type { NavSection } from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";
import pkg from "../../package.json";

interface SidebarProps {
  active: NavSection;
  onSelect: (section: NavSection) => void;
  activeTaskSection?: NavSection | null;
  onExport?: () => void;
  onImport?: (rawJson: string) => void;
  dict: LocaleDict;
  accentColor: string;
}

const NAV_GROUPS: {
  groupKey: string;
  items: { id: NavSection; icon: typeof LayoutDashboard }[];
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

function BrandMark({ accentColor }: { accentColor: string }) {
  return (
    <svg
      width="28"
      height="28"
      viewBox="0 0 28 28"
      fill="none"
      aria-hidden="true"
      className="shrink-0"
    >
      <rect
        x="1"
        y="1"
        width="26"
        height="26"
        rx="7"
        fill="var(--bg-popover)"
        stroke="var(--border-strong)"
        strokeWidth="1"
      />
      <rect x="6" y="7" width="6" height="6" rx="1.5" fill={accentColor} />
      <rect x="15" y="7" width="7" height="6" rx="1.5" fill="var(--text-primary)" fillOpacity="0.22" />
      <rect x="6" y="15" width="7" height="6" rx="1.5" fill="var(--text-primary)" fillOpacity="0.22" />
      <path
        d="M15 21L22 15"
        stroke={accentColor}
        strokeWidth="2.2"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function Sidebar({
  active,
  onSelect,
  activeTaskSection,
  onExport,
  onImport,
  dict,
  accentColor,
}: SidebarProps) {
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  return (
    <aside
      className="w-60 shrink-0 h-full flex flex-col border-r"
      style={{
        backgroundColor: "var(--bg-sidebar)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div
        data-tauri-drag-region
        className="h-12 shrink-0 px-4 flex items-center gap-2.5 border-b"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <div className="pointer-events-none flex items-center gap-2.5">
          <BrandMark accentColor={accentColor} />
          <div>
            <div className="font-semibold tracking-tight text-sm leading-tight">
              {tr(dict, "app.name", "WinUtility DB")}
            </div>
            <div
              className="text-[10px] font-mono-tech tabular-nums"
              style={{ color: "var(--text-secondary)" }}
            >
              v{pkg.version} • Rust Core
            </div>
          </div>
        </div>
      </div>

      <nav className="flex-1 p-3 space-y-3 overflow-y-auto" aria-label="Main navigation">
        {NAV_GROUPS.map((group, groupIdx) => (
          <div
            key={group.groupKey}
            className={groupIdx > 0 ? "pt-3 border-t space-y-1" : "space-y-1"}
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <div
              className="px-2.5 pb-1 text-[11px] font-medium tracking-tight"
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
                  className="relative w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-[13px] font-medium transition-colors text-left cursor-pointer hover:bg-white/5"
                  style={{
                    color: isActive ? "var(--text-primary)" : "var(--text-secondary)",
                  }}
                >
                  {isActive && (
                    <motion.div
                      layoutId="sidebar-active-pill"
                      transition={{ type: "spring", stiffness: 440, damping: 36 }}
                      className="absolute inset-0 rounded-lg border"
                      style={{
                        backgroundColor: "var(--bg-popover)",
                        borderColor: "var(--border-strong)",
                      }}
                    />
                  )}
                  {isActive && (
                    <motion.div
                      layoutId="sidebar-accent-bar"
                      transition={{ type: "spring", stiffness: 440, damping: 36 }}
                      className="absolute left-0 top-1.5 bottom-1.5 w-[2.5px] rounded-r"
                      style={{ backgroundColor: accentColor }}
                    />
                  )}
                  <Icon
                    className="w-4 h-4 relative z-10 shrink-0"
                    style={{ color: isActive ? "var(--accent-ink)" : undefined }}
                    aria-hidden="true"
                  />
                  <span className="relative z-10 flex-1 truncate">
                    {tr(dict, `nav.${item.id}`, item.id)}
                  </span>
                  {activeTaskSection === item.id && (
                    <span
                      className="relative z-10 led-dot animate-pulse"
                      style={{
                        backgroundColor: accentColor,
                        boxShadow: `0 0 8px ${accentColor}`,
                      }}
                    />
                  )}
                </button>
              );
            })}
          </div>
        ))}
      </nav>

      {(onExport || onImport) && (
        <div
          className="p-3 border-t flex items-center gap-2 shrink-0"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          {onExport && (
            <button
              type="button"
              onClick={onExport}
              className="flex-1 px-2.5 py-1.5 rounded-lg border text-xs font-medium flex items-center justify-center gap-1.5 cursor-pointer transition-colors hover:bg-white/5"
              style={{
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              <Download className="w-3.5 h-3.5" aria-hidden="true" />
              <span className="truncate">{tr(dict, "sidebar.export_cfg", "Export")}</span>
            </button>
          )}
          {onImport && (
            <>
              <input
                ref={fileInputRef}
                type="file"
                accept="application/json,.json"
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (!file) return;
                  const reader = new FileReader();
                  reader.onload = () => {
                    if (typeof reader.result === "string") {
                      onImport(reader.result);
                    }
                  };
                  reader.readAsText(file);
                  e.currentTarget.value = "";
                }}
              />
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                className="flex-1 px-2.5 py-1.5 rounded-lg border text-xs font-medium flex items-center justify-center gap-1.5 cursor-pointer transition-colors hover:bg-white/5"
                style={{
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                <Upload className="w-3.5 h-3.5" aria-hidden="true" />
                <span className="truncate">{tr(dict, "sidebar.import_cfg", "Import")}</span>
              </button>
            </>
          )}
        </div>
      )}
    </aside>
  );
}
