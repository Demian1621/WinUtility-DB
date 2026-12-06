import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Copy,
  Loader2,
  Minus,
  Moon,
  RefreshCcw,
  RotateCcw,
  Search,
  Shield,
  ShieldAlert,
  Square,
  Sun,
  X,
  Zap,
} from "lucide-react";
import { tr, type LocaleDict } from "../lib/i18n";
import { isTauriRuntime } from "../lib/tauriBridge";
import { HoverTooltip } from "./HoverTooltip";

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
  elevating?: boolean;
  onRelaunchAdmin: () => void;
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
  elevating = false,
  onRelaunchAdmin,
  revertibleCount,
  onOpenGlobalRevert,
  onOpenSearch,
  onRefreshProbe,
  refreshing,
  dict,
  accentColor,
}: TopBarProps) {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    const win = getCurrentWindow();

    win
      .isMaximized()
      .then((val) => {
        if (!disposed) setMaximized(val);
      })
      .catch(() => {});

    win
      .onResized(() => {
        win
          .isMaximized()
          .then((val) => {
            if (!disposed) setMaximized(val);
          })
          .catch(() => {});
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {});

    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  const handleMinimize = () => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow().minimize();
  };

  const handleToggleMaximize = () => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow().toggleMaximize();
  };

  const handleClose = () => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow().close();
  };

  const minLabel = lang === "es" ? "Minimizar" : "Minimize";
  const maxLabel = maximized
    ? lang === "es"
      ? "Restaurar"
      : "Restore"
    : lang === "es"
      ? "Maximizar"
      : "Maximize";
  const closeLabel = lang === "es" ? "Cerrar" : "Close";

  return (
    <header
      data-tauri-drag-region
      className="h-12 shrink-0 pl-3 pr-0 flex items-center gap-1.5 border-b select-none overflow-hidden"
      style={{
        backgroundColor: "var(--bg-panel)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <button
        type="button"
        onClick={onOpenSearch}
        className="flex items-center gap-2 px-2.5 py-1 rounded-lg border text-xs w-40 lg:w-52 xl:w-60 shrink min-w-[110px] cursor-pointer transition-colors hover:border-white/20"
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
        <kbd className="hidden lg:inline font-mono-tech text-[10px] px-1 py-0.5 rounded bg-white/5 shrink-0">
          Ctrl+K
        </kbd>
      </button>

      <div data-tauri-drag-region className="flex-1 h-full min-w-[16px]" />

      <div className="flex items-center gap-1.5 shrink-0 h-full">
        <button
          type="button"
          onClick={onOpenGlobalRevert}
          title={tr(dict, "app.revert_changes")}
          className="flex items-center gap-1.5 px-2 py-1 rounded-md border text-[11px] font-medium cursor-pointer transition-colors hover:bg-white/5"
          style={{
            borderColor: revertibleCount > 0 ? accentColor : "var(--border-subtle)",
            color: revertibleCount > 0 ? "var(--text-primary)" : "var(--text-secondary)",
          }}
        >
          <RotateCcw
            className="w-3.5 h-3.5 shrink-0"
            style={{ color: revertibleCount > 0 ? accentColor : undefined }}
          />
          <span className="hidden 2xl:inline">{tr(dict, "app.revert_changes")}</span>
          {revertibleCount > 0 && (
            <span
              className="text-[10px] font-mono-tech px-1.5 rounded-full"
              style={{ backgroundColor: `${accentColor}28`, color: accentColor }}
            >
              {revertibleCount}
            </span>
          )}
        </button>

        <button
          type="button"
          onClick={onRequestModeToggle}
          title={dryRun ? tr(dict, "app.dry_run_badge") : tr(dict, "app.live_badge")}
          className="flex items-center gap-1 px-2 py-1 rounded-md text-[11px] font-mono-tech font-medium border cursor-pointer transition-transform active:scale-95"
          style={{
            borderColor: dryRun ? "rgba(6, 182, 212, 0.45)" : "rgba(244, 63, 94, 0.55)",
            backgroundColor: dryRun ? "rgba(6, 182, 212, 0.12)" : "rgba(244, 63, 94, 0.14)",
            color: dryRun ? "var(--tone-cyan, #22D3EE)" : "var(--tone-rose, #FB7185)",
          }}
        >
          {dryRun ? (
            <Shield className="w-3 h-3 shrink-0" />
          ) : (
            <ShieldAlert className="w-3 h-3 shrink-0" />
          )}
          <span className="2xl:hidden">{dryRun ? "DRY-RUN" : "LIVE"}</span>
          <span className="hidden 2xl:inline">
            {dryRun ? tr(dict, "app.dry_run_badge") : tr(dict, "app.live_badge")}
          </span>
        </button>

        {isElevated ? (
          <span
            title={tr(dict, "app.elevated")}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] font-mono-tech border"
            style={{
              borderColor: "var(--border-subtle)",
              color: "var(--tone-emerald, #10B981)",
            }}
          >
            <Shield className="w-3 h-3 shrink-0" />
            <span className="hidden 2xl:inline">{tr(dict, "app.elevated")}</span>
          </span>
        ) : (
          <HoverTooltip content={tr(dict, "app.relaunch_admin_tip")} tone="amber" preferredPlacement="bottom">
            <button
              type="button"
              disabled={elevating}
              onClick={onRelaunchAdmin}
              title={tr(dict, "app.non_elevated")}
              className="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] font-mono-tech border cursor-pointer transition-colors hover:bg-amber-500/15 disabled:opacity-60"
              style={{
                borderColor: "rgba(245, 158, 11, 0.45)",
                color: "var(--tone-amber, #FBBF24)",
              }}
            >
              {elevating ? (
                <Loader2 className="w-3 h-3 animate-spin" />
              ) : (
                <ShieldAlert className="w-3 h-3" />
              )}
              <span className="hidden xl:inline">Admin</span>
            </button>
          </HoverTooltip>
        )}

        <div
          className="flex items-center rounded-lg border p-0.5 gap-0.5 shrink-0"
          style={{
            backgroundColor: "var(--bg-base)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <button
            type="button"
            onClick={onRefreshProbe}
            title={tr(dict, "app.refresh_probe")}
            aria-label={tr(dict, "app.refresh_probe")}
            className="p-1.5 rounded-md cursor-pointer transition-colors hover:bg-white/10"
            style={{ color: "var(--text-secondary)" }}
          >
            <RefreshCcw className={`w-3.5 h-3.5 ${refreshing ? "animate-spin" : ""}`} aria-hidden="true" />
          </button>

          <button
            type="button"
            onClick={onToggleLang}
            title="ES / EN"
            aria-label={lang === "es" ? "Switch language to English" : "Cambiar idioma a Español"}
            className="px-1.5 py-0.5 rounded-md text-[11px] font-mono-tech font-semibold cursor-pointer transition-colors hover:bg-white/10"
            style={{ color: accentColor }}
          >
            {lang.toUpperCase()}
          </button>

          <button
            type="button"
            onClick={onToggleTheme}
            title={theme === "dark" ? tr(dict, "app.theme_light") : tr(dict, "app.theme_dark")}
            aria-label={theme === "dark" ? tr(dict, "app.theme_light") : tr(dict, "app.theme_dark")}
            className="p-1.5 rounded-md cursor-pointer transition-colors hover:bg-white/10"
            style={{ color: "var(--text-secondary)" }}
          >
            {theme === "dark" ? (
              <Sun className="w-3.5 h-3.5" aria-hidden="true" />
            ) : (
              <Moon className="w-3.5 h-3.5" aria-hidden="true" />
            )}
          </button>

          <button
            type="button"
            onClick={onToggleReduceMotion}
            title={tr(dict, "app.reduce_motion")}
            aria-label={tr(dict, "app.reduce_motion")}
            aria-pressed={reduceMotion}
            className="p-1.5 rounded-md cursor-pointer transition-colors hover:bg-white/10"
            style={{
              backgroundColor: reduceMotion ? `${accentColor}22` : "transparent",
              color: reduceMotion ? accentColor : "var(--text-secondary)",
            }}
          >
            <Zap className="w-3.5 h-3.5" aria-hidden="true" />
          </button>
        </div>

        <div
          className="flex items-stretch h-full shrink-0 ml-1 border-l"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <button
            type="button"
            onClick={handleMinimize}
            title={minLabel}
            aria-label={minLabel}
            className="w-10 h-full flex items-center justify-center transition-colors cursor-pointer hover:bg-white/10 hover:text-[var(--text-primary)]"
            style={{ color: "var(--text-secondary)" }}
          >
            <Minus className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={handleToggleMaximize}
            title={maxLabel}
            aria-label={maxLabel}
            className="w-10 h-full flex items-center justify-center transition-colors cursor-pointer hover:bg-white/10 hover:text-[var(--text-primary)]"
            style={{ color: "var(--text-secondary)" }}
          >
            {maximized ? (
              <Copy className="w-3 h-3" />
            ) : (
              <Square className="w-3 h-3" />
            )}
          </button>
          <button
            type="button"
            onClick={handleClose}
            title={closeLabel}
            aria-label={closeLabel}
            className="w-10 h-full flex items-center justify-center transition-colors cursor-pointer hover:bg-rose-500 hover:text-white"
            style={{ color: "var(--text-secondary)" }}
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
    </header>
  );
}
