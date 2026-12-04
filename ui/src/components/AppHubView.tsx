import { useCallback, useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Check,
  Download,
  Gamepad2,
  Layers,
  LayoutGrid,
  Loader2,
  RefreshCw,
  Search,
  ShieldCheck,
  Trash2,
  Zap,
} from "lucide-react";
import type {
  ActiveTaskInfo,
  AppEntry,
  AppHubCatalog,
  ExecutionStepLog,
  PackageActionKind,
  PackageManagerKind,
  PackTierKey,
  ToastTone,
} from "../types/winutility";
import {
  detectInstalledApps,
  getAppHubCatalog,
  runPackageAction,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { HoverTooltip } from "./HoverTooltip";
import { PackCard } from "./app-hub/PackCard";

interface AppHubViewProps {
  lang: "es" | "en";
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
  activeTask?: ActiveTaskInfo | null;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], label?: string) => void;
}

const CATEGORIES = [
  "all",
  "browsers",
  "communications",
  "development",
  "document",
  "games",
  "multimedia",
  "utilities",
  "drivers_hardware",
  "system_privacy",
  "runtimes_ms",
];

const TIER_KEYS: PackTierKey[] = ["lite", "base", "full"];

const FOOTPRINT_STYLES: Record<
  "minimal" | "low" | "medium" | "heavy",
  { bg: string; color: string; border: string }
> = {
  minimal: {
    bg: "rgba(16, 185, 129, 0.14)",
    color: "#34D399",
    border: "rgba(16, 185, 129, 0.35)",
  },
  low: {
    bg: "rgba(6, 182, 212, 0.14)",
    color: "#22D3EE",
    border: "rgba(6, 182, 212, 0.35)",
  },
  medium: {
    bg: "rgba(245, 158, 11, 0.14)",
    color: "#FBBF24",
    border: "rgba(245, 158, 11, 0.35)",
  },
  heavy: {
    bg: "rgba(244, 63, 94, 0.14)",
    color: "#FB7185",
    border: "rgba(244, 63, 94, 0.35)",
  },
};

function AppLogo({ app, accentColor }: { app: AppEntry; accentColor: string }) {
  const [imgFailed, setImgFailed] = useState(false);
  const initials = app.name
    .replace(/[^A-Za-z0-9 ]+/g, " ")
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((w) => w[0] ?? "")
    .join("")
    .toUpperCase();

  return (
    <div
      className="w-9 h-9 rounded-lg border flex items-center justify-center shrink-0 overflow-hidden"
      style={{
        backgroundColor: "var(--bg-base)",
        borderColor: "var(--border-subtle)",
      }}
    >
      {app.icon && !imgFailed ? (
        <img
          src={`/app-icons/${app.icon}`}
          alt={app.name}
          loading="lazy"
          decoding="async"
          onError={() => setImgFailed(true)}
          className="w-6 h-6 object-contain"
        />
      ) : (
        <span className="text-[11px] font-mono-tech font-bold" style={{ color: accentColor }}>
          {initials || "APP"}
        </span>
      )}
    </div>
  );
}

export function AppHubView({
  lang,
  dryRun,
  dict,
  accentColor,
  activeTask,
  onStartTask,
  onNotify,
  onReportLogs,
}: AppHubViewProps) {
  const [catalog, setCatalog] = useState<AppHubCatalog | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [installedIds, setInstalledIds] = useState<string[]>([]);
  const [detecting, setDetecting] = useState(false);
  const [manager, setManager] = useState<PackageManagerKind>("winget");
  const [activeTab, setActiveTab] = useState<"catalog" | "packs">("catalog");
  const [packGroupFilter, setPackGroupFilter] = useState<"all" | "general" | "gamer">("all");
  const [packTier, setPackTier] = useState<PackTierKey>("base");
  const [category, setCategory] = useState("all");
  const [fossOnly, setFossOnly] = useState(false);
  const [optimizedOnly, setOptimizedOnly] = useState(false);
  const [installedOnly, setInstalledOnly] = useState(false);
  const [query, setQuery] = useState("");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);

  const loadCatalog = useCallback(() => {
    setLoadError(null);
    getAppHubCatalog()
      .then((c) => {
        setCatalog(c);
        if (!c.managers.winget && c.managers.scoop) setManager("scoop");
        else if (!c.managers.winget && c.managers.choco) setManager("choco");
      })
      .catch((err) => setLoadError(String(err)));

    setDetecting(true);
    detectInstalledApps()
      .then(setInstalledIds)
      .catch(() => {})
      .finally(() => setDetecting(false));
  }, []);

  useEffect(() => {
    loadCatalog();
  }, [loadCatalog]);

  const categoryCounts = useMemo(() => {
    const counts: Record<string, number> = { all: catalog?.apps.length ?? 0 };
    for (const app of catalog?.apps ?? []) {
      counts[app.category] = (counts[app.category] ?? 0) + 1;
    }
    return counts;
  }, [catalog]);

  const optimizedCount = useMemo(
    () => (catalog?.apps ?? []).filter((app) => app.optimized).length,
    [catalog]
  );

  const appsById = useMemo(() => {
    const map: Record<string, AppEntry> = {};
    for (const app of catalog?.apps ?? []) {
      map[app.id] = app;
    }
    return map;
  }, [catalog]);

  const visiblePacks = useMemo(() => {
    const all = catalog?.packs ?? [];
    if (packGroupFilter === "gamer") return all.filter((p) => p.group === "gamer");
    if (packGroupFilter === "general") return all.filter((p) => p.group !== "gamer");
    return all;
  }, [catalog, packGroupFilter]);

  const filteredApps = useMemo(() => {
    if (!catalog) return [];
    const q = query.trim().toLowerCase();
    return catalog.apps.filter((app) => {
      if (category !== "all" && app.category !== category) return false;
      if (fossOnly && !app.foss) return false;
      if (optimizedOnly && !app.optimized) return false;
      if (installedOnly && !installedIds.includes(app.id)) return false;
      if (
        q &&
        !app.name.toLowerCase().includes(q) &&
        !app.description_es.toLowerCase().includes(q) &&
        !app.description_en.toLowerCase().includes(q) &&
        !(app.replaces ?? "").toLowerCase().includes(q) &&
        !(app.winget_id ?? "").toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [catalog, category, fossOnly, optimizedOnly, installedOnly, installedIds, query]);

  const toggleId = (id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const handleTogglePack = (ids: string[], allSelected: boolean) => {
    if (allSelected) {
      const removeSet = new Set(ids);
      setSelectedIds((prev) => prev.filter((id) => !removeSet.has(id)));
    } else {
      setSelectedIds((prev) => Array.from(new Set([...prev, ...ids])));
    }
  };

  const appHubRunning = busy || activeTask?.sourceSection === "app_hub";

  const runAction = async (ids: string[], action: PackageActionKind) => {
    if (ids.length === 0) return;
    if (!dryRun && catalog && !catalog.managers[manager]) {
      onNotify("warning", tr(dict, "app_hub_ui.manager_missing"), manager.toUpperCase());
      return;
    }
    setBusy(true);
    const titleKey =
      action === "install"
        ? "app_hub_ui.running_install"
        : action === "upgrade"
        ? "app_hub_ui.running_upgrade"
        : "app_hub_ui.running_uninstall";
    onStartTask(`${tr(dict, titleKey)} (${ids.length})`, ids.length);
    try {
      const res = await runPackageAction(ids, manager, action, dryRun);
      onReportLogs(
        res.logs.map((l) => ({
          tweak_id: l.app_id,
          action_summary: `${l.command_line}${l.output ? ` — ${l.output}` : ""}`,
          success: l.success,
          dry_run: l.dry_run,
        }))
      );
      if (!dryRun) {
        const fresh = await detectInstalledApps();
        setInstalledIds(fresh);
      }
    } catch (err) {
      onReportLogs([
        {
          tweak_id: "package_hub",
          action_summary: String(err),
          success: false,
          dry_run: dryRun,
        },
      ]);
      onNotify("error", tr(dict, "toasts.apply_err"), String(err));
    } finally {
      setBusy(false);
    }
  };

  if (loadError) {
    return (
      <div
        className="p-6 rounded-2xl border max-w-xl space-y-3"
        style={{ backgroundColor: "var(--bg-panel)", borderColor: "rgba(244,63,94,0.45)" }}
      >
        <div className="flex items-center gap-2 text-rose-400 text-sm font-semibold">
          <AlertTriangle className="w-4 h-4 shrink-0" />
          {tr(dict, "app_hub_ui.load_error")}
        </div>
        <div className="text-xs font-mono-tech break-words" style={{ color: "var(--text-secondary)" }}>
          {loadError}
        </div>
        <button
          onClick={loadCatalog}
          className="px-3.5 py-1.5 rounded-lg border text-xs font-semibold cursor-pointer hover:bg-white/5"
          style={{ borderColor: accentColor, color: accentColor }}
        >
          {tr(dict, "app_hub_ui.retry")}
        </button>
      </div>
    );
  }

  if (!catalog) {
    return (
      <div className="space-y-4">
        <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "app_hub_ui.loading")}
        </div>
        <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(265px,1fr))]">
          {Array.from({ length: 8 }).map((_, idx) => (
            <div
              key={idx}
              className="h-28 rounded-xl border skeleton-shimmer"
              style={{ borderColor: "var(--border-subtle)" }}
            />
          ))}
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-5">
      {/* Header + Package Manager switch */}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex items-center gap-2.5">
            <h2 className="text-lg font-semibold">{tr(dict, "app_hub_ui.title")}</h2>
            <span
              className="text-[11px] font-mono-tech px-2 py-0.5 rounded-md border"
              style={{
                borderColor: "var(--border-subtle)",
                color: accentColor,
                backgroundColor: `${accentColor}15`,
              }}
            >
              {catalog.apps.length} {tr(dict, "app_hub_ui.catalog_count")}
            </span>
          </div>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "app_hub_ui.subtitle")}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {(["winget", "choco", "scoop"] as PackageManagerKind[]).map((m) => {
            const avail = catalog.managers[m];
            const active = manager === m;
            return (
              <button
                key={m}
                onClick={() => setManager(m)}
                className="px-3 py-1.5 rounded-lg border text-xs font-mono-tech flex items-center gap-1.5 cursor-pointer"
                style={{
                  backgroundColor: active ? `${accentColor}20` : "var(--bg-panel)",
                  borderColor: active ? accentColor : "var(--border-subtle)",
                  color: active ? accentColor : "var(--text-secondary)",
                }}
              >
                <span className={`w-2 h-2 rounded-full ${avail ? "bg-emerald-400" : "bg-slate-500"}`} />
                {m.toUpperCase()}
              </button>
            );
          })}

          <button
            onClick={() => {
              setDetecting(true);
              detectInstalledApps()
                .then(setInstalledIds)
                .catch(() => {})
                .finally(() => setDetecting(false));
            }}
            className="px-2.5 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${detecting ? "animate-spin" : ""}`} />
            {tr(dict, "app_hub_ui.scan_installed")}
          </button>
        </div>
      </div>

      {/* Sub-Tabs + Sticky Queue Actions Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div
          className="inline-flex items-center p-1 rounded-xl border gap-1"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <button
            type="button"
            onClick={() => setActiveTab("catalog")}
            className="px-3.5 py-1.5 rounded-lg text-xs font-medium inline-flex items-center gap-2 cursor-pointer transition-colors"
            style={{
              backgroundColor: activeTab === "catalog" ? "var(--bg-panel-elevated)" : "transparent",
              color: activeTab === "catalog" ? "var(--text-primary)" : "var(--text-secondary)",
              border: activeTab === "catalog" ? `1px solid ${accentColor}55` : "1px solid transparent",
            }}
          >
            <LayoutGrid className="w-3.5 h-3.5" style={{ color: activeTab === "catalog" ? accentColor : undefined }} />
            <span>{tr(dict, "app_hub_ui.tab_catalog", "App Catalog")}</span>
            <span className="text-[10px] font-mono-tech opacity-75">({catalog.apps.length})</span>
          </button>

          <button
            type="button"
            onClick={() => setActiveTab("packs")}
            className="px-3.5 py-1.5 rounded-lg text-xs font-medium inline-flex items-center gap-2 cursor-pointer transition-colors"
            style={{
              backgroundColor: activeTab === "packs" ? "var(--bg-panel-elevated)" : "transparent",
              color: activeTab === "packs" ? "var(--text-primary)" : "var(--text-secondary)",
              border: activeTab === "packs" ? `1px solid ${accentColor}55` : "1px solid transparent",
            }}
          >
            <Layers className="w-3.5 h-3.5" style={{ color: activeTab === "packs" ? accentColor : undefined }} />
            <span>{tr(dict, "app_hub_ui.tab_packs", "Curated Packs")}</span>
            <span className="text-[10px] font-mono-tech opacity-75">({catalog.packs.length})</span>
          </button>
        </div>

        {selectedIds.length > 0 && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              disabled={appHubRunning}
              onClick={() => setSelectedIds([])}
              className="px-2.5 py-1.5 rounded-lg border text-xs cursor-pointer disabled:opacity-60"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            >
              {tr(dict, "tweaks_ui.select_none")} ({selectedIds.length})
            </button>
            <button
              disabled={appHubRunning}
              onClick={() => void runAction(selectedIds, "install")}
              className="px-3.5 py-1.5 rounded-lg text-xs font-semibold text-black flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: accentColor }}
            >
              {appHubRunning ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Download className="w-3.5 h-3.5" />}
              {tr(dict, "app_hub_ui.install_selected")} ({selectedIds.length})
            </button>
            <button
              disabled={appHubRunning}
              onClick={() => void runAction(selectedIds, "upgrade")}
              className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1 cursor-pointer hover:bg-white/5 disabled:opacity-60"
              style={{ borderColor: accentColor, color: accentColor }}
            >
              {appHubRunning && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              {tr(dict, "app_hub_ui.upgrade_selected")}
            </button>
            <button
              disabled={appHubRunning}
              onClick={() => void runAction(selectedIds, "uninstall")}
              className="px-3 py-1.5 rounded-lg border border-rose-500/40 text-rose-400 text-xs flex items-center gap-1 cursor-pointer hover:bg-rose-500/10 disabled:opacity-60"
            >
              {appHubRunning ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Trash2 className="w-3.5 h-3.5" />}
              {tr(dict, "app_hub_ui.uninstall_selected")}
            </button>
          </div>
        )}
      </div>

      {appHubRunning && (
        <div
          className="p-3.5 rounded-xl border space-y-2"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: accentColor }}
        >
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex items-center gap-2 font-medium min-w-0">
              <Loader2 className="w-4 h-4 animate-spin shrink-0" style={{ color: accentColor }} />
              <span className="truncate">{activeTask?.title || tr(dict, "app_hub_ui.running_task")}</span>
              {activeTask?.currentLabel && (
                <span className="font-mono-tech truncate" style={{ color: "var(--text-secondary)" }}>
                  — {activeTask.currentLabel}
                </span>
              )}
            </div>
            {activeTask && activeTask.total > 0 && (
              <span className="font-mono-tech text-[11px] shrink-0" style={{ color: accentColor }}>
                {activeTask.current}/{activeTask.total} ({Math.min(100, Math.round((activeTask.current / activeTask.total) * 100))}%)
              </span>
            )}
          </div>
          <div className="h-1.5 w-full rounded-full bg-white/10 overflow-hidden">
            {activeTask && activeTask.total > 0 ? (
              <div
                className="h-full transition-all duration-300 ease-out"
                style={{
                  width: `${Math.min(100, Math.max(5, Math.round((activeTask.current / activeTask.total) * 100)))}%`,
                  backgroundColor: accentColor,
                }}
              />
            ) : (
              <div className="h-full progress-indeterminate-bar" style={{ backgroundColor: accentColor }} />
            )}
          </div>
        </div>
      )}

      {/* TAB 1: Clean App Catalog */}
      {activeTab === "catalog" && (
        <div className="space-y-4">
          <div className="flex flex-wrap items-center gap-2">
            <div
              className="flex items-center gap-2 px-3 py-1.5 rounded-lg border text-xs w-72 max-w-full"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
            >
              <Search className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--text-secondary)" }} />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={tr(dict, "app_hub_ui.search_apps")}
                className="bg-transparent outline-none flex-1 text-xs"
              />
            </div>

            <button
              onClick={() => setOptimizedOnly((v) => !v)}
              className="px-2.5 py-1.5 rounded-lg border text-xs font-mono-tech flex items-center gap-1 cursor-pointer"
              style={{
                backgroundColor: optimizedOnly ? "rgba(6,182,212,0.16)" : "var(--bg-panel)",
                borderColor: optimizedOnly ? "#06B6D4" : "var(--border-subtle)",
                color: optimizedOnly ? "#22D3EE" : "var(--text-secondary)",
              }}
            >
              <Zap className="w-3 h-3" />
              {tr(dict, "app_hub_ui.optimized_filter")} ({optimizedCount})
            </button>

            <button
              onClick={() => setFossOnly((v) => !v)}
              className="px-2.5 py-1.5 rounded-lg border text-xs font-mono-tech cursor-pointer"
              style={{
                backgroundColor: fossOnly ? "rgba(16,185,129,0.15)" : "var(--bg-panel)",
                borderColor: fossOnly ? "#10B981" : "var(--border-subtle)",
                color: fossOnly ? "#34D399" : "var(--text-secondary)",
              }}
            >
              FOSS
            </button>

            <button
              onClick={() => setInstalledOnly((v) => !v)}
              className="px-2.5 py-1.5 rounded-lg border text-xs font-mono-tech cursor-pointer"
              style={{
                backgroundColor: installedOnly ? `${accentColor}20` : "var(--bg-panel)",
                borderColor: installedOnly ? accentColor : "var(--border-subtle)",
                color: installedOnly ? accentColor : "var(--text-secondary)",
              }}
            >
              {tr(dict, "app_hub_ui.installed_filter")} ({installedIds.length})
            </button>
          </div>

          <div className="flex flex-wrap gap-1.5">
            {CATEGORIES.map((cat) => {
              const active = cat === category;
              return (
                <button
                  key={cat}
                  onClick={() => setCategory(cat)}
                  className="px-2.5 py-1 rounded-md text-xs border cursor-pointer flex items-center gap-1.5"
                  style={{
                    backgroundColor: active ? `${accentColor}20` : "var(--bg-panel)",
                    borderColor: active ? accentColor : "var(--border-subtle)",
                    color: active ? accentColor : "var(--text-secondary)",
                  }}
                >
                  <span>{tr(dict, `app_hub_ui.categories.${cat}`, cat)}</span>
                  <span className="text-[10px] font-mono-tech opacity-75">
                    {categoryCounts[cat] ?? 0}
                  </span>
                </button>
              );
            })}
          </div>

          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(290px,1fr))]">
            {filteredApps.map((app) => {
              const selected = selectedIds.includes(app.id);
              const installed = installedIds.includes(app.id);
              const fp = app.footprint ?? "low";
              const fpStyle = FOOTPRINT_STYLES[fp];
              const fpLabel = tr(dict, `app_hub_ui.footprint_${fp}`, fp);

              return (
                <div
                  key={app.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => toggleId(app.id)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      toggleId(app.id);
                    }
                  }}
                  className="p-4 rounded-xl border text-left flex flex-col justify-between gap-2.5 cursor-pointer transition-colors hover:border-white/20"
                  style={{
                    backgroundColor: selected ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                    borderColor: selected ? accentColor : "var(--border-subtle)",
                  }}
                >
                  <div className="space-y-2">
                    <div className="flex items-start justify-between gap-2.5">
                      <div className="flex items-center gap-2.5 min-w-0 flex-1">
                        <div
                          className="w-4 h-4 rounded border flex items-center justify-center shrink-0"
                          style={{
                            backgroundColor: selected ? accentColor : "var(--bg-base)",
                            borderColor: selected ? accentColor : "var(--border-subtle)",
                          }}
                        >
                          {selected && <Check className="w-3 h-3 text-black stroke-[3]" />}
                        </div>
                        <AppLogo app={app} accentColor={accentColor} />
                        <div className="min-w-0 flex-1">
                          <div className="font-semibold text-sm leading-snug">{app.name}</div>
                          {app.replaces && (
                            <div className="text-[11px] font-mono-tech text-cyan-400/90 leading-snug">
                              {tr(dict, "app_hub_ui.replaces_prefix")}: {app.replaces}
                            </div>
                          )}
                        </div>
                      </div>
                      {installed && (
                        <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300 flex items-center gap-1 shrink-0">
                          <ShieldCheck className="w-3 h-3" />
                          {tr(dict, "app_hub_ui.installed_badge")}
                        </span>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5">
                      {app.ram_estimate && (
                        <HoverTooltip content={tr(dict, "app_hub_ui.ram_tip")} tone="cyan">
                          <span
                            className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded border inline-flex items-center gap-1"
                            style={{
                              backgroundColor: fpStyle.bg,
                              color: fpStyle.color,
                              borderColor: fpStyle.border,
                            }}
                          >
                            RAM {app.ram_estimate} · {fpLabel}
                          </span>
                        </HoverTooltip>
                      )}
                      {app.optimized && (
                        <HoverTooltip content={tr(dict, "app_hub_ui.optimized_tip")} tone="cyan">
                          <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300 inline-flex items-center gap-0.5">
                            <Zap className="w-2.5 h-2.5" />
                            {tr(dict, "app_hub_ui.optimized_badge")}
                          </span>
                        </HoverTooltip>
                      )}
                      {app.foss && (
                        <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-400">
                          FOSS
                        </span>
                      )}
                    </div>

                    <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                      {lang === "es" ? app.description_es : app.description_en}
                    </p>
                  </div>
                  <div className="text-[10px] font-mono-tech truncate" style={{ color: "var(--text-secondary)" }}>
                    {manager === "winget"
                      ? app.winget_id ?? "N/A"
                      : manager === "choco"
                      ? app.choco_id ?? "N/A"
                      : app.scoop_id ?? "N/A"}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}

      {/* TAB 2: Clean Curated Packs (Single Global Size Control + Category Filter) */}
      {activeTab === "packs" && (
        <section className="space-y-4">
          <div
            className="p-3 rounded-xl border flex flex-wrap items-center justify-between gap-3"
            style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex flex-wrap items-center gap-1.5">
              {(
                [
                  ["all", "app_hub_ui.pack_filter_all", "All"],
                  ["general", "app_hub_ui.pack_filter_general", "Everyday & Work"],
                  ["gamer", "app_hub_ui.pack_filter_gamer", "Gaming"],
                ] as const
              ).map(([gk, key, fb]) => {
                const active = packGroupFilter === gk;
                return (
                  <button
                    key={gk}
                    type="button"
                    onClick={() => setPackGroupFilter(gk)}
                    className="px-3 py-1.5 rounded-lg border text-xs font-medium inline-flex items-center gap-1.5 cursor-pointer"
                    style={{
                      backgroundColor: active ? `${accentColor}20` : "var(--bg-base)",
                      borderColor: active ? accentColor : "var(--border-subtle)",
                      color: active ? accentColor : "var(--text-secondary)",
                    }}
                  >
                    {gk === "gamer" && <Gamepad2 className="w-3.5 h-3.5" />}
                    <span>{tr(dict, key, fb)}</span>
                  </button>
                );
              })}
            </div>

            <div className="flex items-center gap-2">
              <span className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "app_hub_ui.pack_size_label", "Size:")}
              </span>
              <div
                className="inline-flex items-center p-0.5 rounded-lg border gap-0.5"
                style={{
                  backgroundColor: "var(--bg-base)",
                  borderColor: "var(--border-subtle)",
                }}
              >
                {TIER_KEYS.map((tk) => {
                  const active = packTier === tk;
                  return (
                    <button
                      key={tk}
                      type="button"
                      onClick={() => setPackTier(tk)}
                      className="px-2.5 py-1 rounded-md text-xs font-mono-tech cursor-pointer transition-colors"
                      style={{
                        backgroundColor: active ? `${accentColor}22` : "transparent",
                        color: active ? accentColor : "var(--text-secondary)",
                        fontWeight: active ? 600 : 400,
                      }}
                    >
                      {tr(dict, `app_hub_ui.tier_${tk}`, tk)}
                    </button>
                  );
                })}
              </div>
            </div>
          </div>

          {packGroupFilter === "gamer" && (
            <div
              className="px-3.5 py-2 rounded-xl border text-xs flex items-center gap-2"
              style={{
                backgroundColor: "var(--bg-panel)",
                borderColor: `${accentColor}40`,
                color: "var(--text-secondary)",
              }}
            >
              <Gamepad2 className="w-4 h-4 shrink-0" style={{ color: accentColor }} />
              <span>{tr(dict, "app_hub_ui.packs_gamer_subtitle")}</span>
            </div>
          )}

          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(300px,1fr))]">
            {visiblePacks.map((pack) => (
              <PackCard
                key={pack.id}
                pack={pack}
                tier={packTier}
                appsById={appsById}
                selectedIds={selectedIds}
                installedIds={installedIds}
                lang={lang}
                dict={dict}
                accentColor={accentColor}
                onTogglePack={handleTogglePack}
                onToggleSingleApp={toggleId}
              />
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
