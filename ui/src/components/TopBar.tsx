import { Moon, RefreshCcw, RotateCcw, Search, Shield, ShieldAlert, Sun, Zap } from "lucide-react";
import { tr, type LocaleDict } from "../lib/i18n";

interface TopBarProps {
  lang: "es" | "en";
  onToggleLang: () => void;
  theme: "dark" | "light";
  onToggleTheme: () => void;
  reduceMotion: boolean;
  onToggleReduceMotion: () => void;
  dryRun: boolean;
  onRequestModeToggle: () => void;
  isElevated: boolean;
  revertibleCount: number;
  onOpenGlobalRevert: () => void;
  onOpenSearch: () => void;
  onRefreshProbe: () => void;
  refreshing: boolean;
  dict: LocaleDict;
  accentColor: string;
}

export function TopBar({
  lang,
  onToggleLang,
  theme,
  onToggleTheme,
  reduceMotion,
  onToggleReduceMotion,
  dryRun,
  onRequestModeToggle,
  isElevated,
  revertibleCount,
  onOpenGlobalRevert,
  onOpenSearch,
  onRefreshProbe,
  refreshing,
  dict,
  accentColor,
}: TopBarProps) {
  return (
    <header
      className="h-14 shrink-0 px-4 flex items-center justify-between gap-3 border-b"
      style={{
        backgroundColor: "var(--bg-panel)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <button
        onClick={onOpenSearch}
        className="flex items-center gap-2 px-3 py-1.5 rounded-lg border text-xs flex-1 min-w-[140px] max-w-xs cursor-pointer transition-colors hover:border-white/20"
        style={{
          backgroundColor: "var(--bg-base)",
          borderColor: "var(--border-subtle)",
          color: "var(--text-secondary)",
        }}
      >
        <Search className="w-3.5 h-3.5 shrink-0" />
        <span className="truncate flex-1 text-left">
          {tr(dict, "app.search_placeholder")}
        </span>
        <kbd className="hidden sm:inline font-mono-tech text-[10px] px-1.5 py-0.5 rounded bg-white/5 shrink-0">
          Ctrl+K
        </kbd>
      </button>

      <div className="flex items-center gap-2 shrink-0">
        <button
          onClick={onOpenGlobalRevert}
          className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border text-xs font-medium cursor-pointer transition-colors hover:bg-white/5"
          style={{
            borderColor: revertibleCount > 0 ? accentColor : "var(--border-subtle)",
            color: revertibleCount > 0 ? "var(--text-primary)" : "var(--text-secondary)",
          }}
        >
          <RotateCcw
            className="w-3.5 h-3.5 shrink-0"
            style={{ color: revertibleCount > 0 ? accentColor : undefined }}
          />
          <span className="hidden md:inline">{tr(dict, "app.revert_changes")}</span>
          {revertibleCount > 0 && (
            <span
              className="text-[10px] font-mono-tech px-1.5 py-0.2 rounded-full"
              style={{ backgroundColor: `${accentColor}28`, color: accentColor }}
            >
              {revertibleCount}
            </span>
          )}
        </button>

        <button
          onClick={onRequestModeToggle}
          className="flex items-center gap-1.5 px-2.5 py-1 rounded-md text-[11px] font-mono-tech font-medium border cursor-pointer transition-transform active:scale-95"
          style={{
            borderColor: dryRun ? "rgba(6, 182, 212, 0.45)" : "rgba(244, 63, 94, 0.55)",
            backgroundColor: dryRun ? "rgba(6, 182, 212, 0.12)" : "rgba(244, 63, 94, 0.14)",
            color: dryRun ? "#22D3EE" : "#FB7185",
          }}
        >
          {dryRun ? <Shield className="w-3.5 h-3.5 shrink-0" /> : <ShieldAlert className="w-3.5 h-3.5 shrink-0" />}
          <span className="hidden sm:inline">
            {dryRun ? tr(dict, "app.dry_run_badge") : tr(dict, "app.live_badge")}
          </span>
        </button>

        <span
          className="hidden xl:inline-flex items-center px-2 py-1 rounded-md text-[11px] font-mono-tech border"
          style={{
            borderColor: "var(--border-subtle)",
            color: isElevated ? "#10B981" : "var(--text-secondary)",
          }}
        >
          {isElevated ? tr(dict, "app.elevated") : tr(dict, "app.non_elevated")}
        </span>

        <button
          onClick={onRefreshProbe}
          title={tr(dict, "app.refresh_probe")}
          className="p-2 rounded-lg border cursor-pointer transition-colors hover:bg-white/5"
          style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
        >
          <RefreshCcw className={`w-3.5 h-3.5 ${refreshing ? "animate-spin" : ""}`} />
        </button>

        <button
          onClick={onToggleLang}
          className="px-2.5 py-1.5 rounded-lg border text-xs font-mono-tech font-semibold cursor-pointer transition-colors hover:bg-white/5"
          style={{
            borderColor: "var(--border-subtle)",
            color: accentColor,
          }}
        >
          {lang.toUpperCase()}
        </button>

        <button
          onClick={onToggleTheme}
          title={theme === "dark" ? tr(dict, "app.theme_light") : tr(dict, "app.theme_dark")}
          className="p-2 rounded-lg border cursor-pointer transition-colors hover:bg-white/5"
          style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
        >
          {theme === "dark" ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
        </button>

        <button
          onClick={onToggleReduceMotion}
          title={tr(dict, "app.reduce_motion")}
          className="p-2 rounded-lg border cursor-pointer transition-colors hover:bg-white/5"
          style={{
            borderColor: reduceMotion ? accentColor : "var(--border-subtle)",
            color: reduceMotion ? accentColor : "var(--text-secondary)",
          }}
        >
          <Zap className="w-3.5 h-3.5" />
        </button>
      </div>
    </header>
  );
}
