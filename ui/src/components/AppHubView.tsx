import { memo, useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowUpCircle,
  Check,
  Download,
  Gamepad2,
  Layers,
  LayoutGrid,
  Loader2,
  RefreshCw,
  RotateCcw,
  Search,
  ShieldCheck,
  Trash2,
  Upload,
  Zap,
} from "lucide-react";
import type {
  ActiveTaskInfo,
  AppEntry,
  AppHubCatalog,
  ExecutionStepLog,
  OutdatedPackageEntry,
  PackageActionKind,
  PackageManagerKind,
  PackageStepLog,
  PackTierKey,
  ToastTone,
} from "../types/winutility";
import {
  checkWingetUpgrades,
  detectInstalledApps,
  exportAppSelection,
  getAppHubCatalog,
  importAppSelection,
  requestSystemRestart,
  runPackageAction,
  upgradeWingetIds,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk } from "../lib/themeColor";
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
    color: "var(--tone-emerald, #34D399)",
    border: "rgba(16, 185, 129, 0.35)",
  },
  low: {
    bg: "rgba(6, 182, 212, 0.14)",
    color: "var(--tone-cyan, #22D3EE)",
    border: "rgba(6, 182, 212, 0.35)",
  },
  medium: {
    bg: "rgba(245, 158, 11, 0.14)",
    color: "var(--tone-amber, #FBBF24)",
    border: "rgba(245, 158, 11, 0.35)",
  },
  heavy: {
    bg: "rgba(244, 63, 94, 0.14)",
    color: "var(--tone-rose, #FB7185)",
    border: "rgba(244, 63, 94, 0.35)",
  },
};

function AppLogo({ app }: { app: AppEntry }) {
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
        backgroundColor: "var(--bg-inset)",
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
        <span className="text-[11px] font-mono-tech font-bold" style={{ color: "var(--accent-ink)" }}>
          {initials || "APP"}
        </span>
      )}
    </div>
  );
}

interface AppCardProps {
  app: AppEntry;
  selected: boolean;
  installed: boolean;
  manager: PackageManagerKind;
  lang: "es" | "en";
  dict: LocaleDict;
  accentColor: string;
  onToggle: (id: string) => void;
}

const AppCard = memo(function AppCard({
  app,
  selected,
  installed,
  manager,
  lang,
  dict,
  accentColor,
  onToggle,
}: AppCardProps) {
  const fp = app.footprint ?? "low";
  const fpStyle = FOOTPRINT_STYLES[fp];
  const fpLabel = tr(dict, `app_hub_ui.footprint_${fp}`, fp);

  return (
    <div
      role="button"
      tabIndex={0}
      onClick={() => onToggle(app.id)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onToggle(app.id);
        }
      }}
      className="p-4 rounded-xl border text-left flex flex-col justify-between gap-2.5 cursor-pointer transition-colors hover:border-white/20 [content-visibility:auto] [contain-intrinsic-size:185px]"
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
                backgroundColor: selected ? accentColor : "var(--bg-inset)",
                borderColor: selected ? accentColor : "var(--border-subtle)",
              }}
            >
              {selected && (
                <Check
                  className="w-3 h-3 stroke-[3]"
                  style={{ color: getContrastInk(accentColor) }}
                />
              )}
            </div>
            <AppLogo app={app} />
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
            <span
              title={tr(dict, "app_hub_ui.ram_tip")}
              className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded border inline-flex items-center gap-1"
              style={{
                backgroundColor: fpStyle.bg,
                color: fpStyle.color,
                borderColor: fpStyle.border,
              }}
            >
              RAM {app.ram_estimate} · {fpLabel}
            </span>
          )}
          {app.optimized && (
            <span
              title={tr(dict, "app_hub_ui.optimized_tip")}
              className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300 inline-flex items-center gap-0.5"
            >
              <Zap className="w-2.5 h-2.5" />
              {tr(dict, "app_hub_ui.optimized_badge")}
            </span>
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
      <div className="text-[10px] font-mono-tech truncate select-text" style={{ color: "var(--text-secondary)" }}>
        {manager === "winget"
          ? app.winget_id ?? "N/A"
          : manager === "choco"
          ? app.choco_id ?? "N/A"
          : app.scoop_id ?? "N/A"}
      </div>
    </div>
  );
});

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
  const [activeTab, setActiveTab] = useState<"catalog" | "packs" | "updates">("catalog");
  const [outdatedApps, setOutdatedApps] = useState<OutdatedPackageEntry[]>([]);
  const [selectedOutdatedIds, setSelectedOutdatedIds] = useState<string[]>([]);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [upgradingOutdated, setUpgradingOutdated] = useState(false);
  const importRef = useRef<HTMLInputElement | null>(null);
  const [packGroupFilter, setPackGroupFilter] = useState<"all" | "general" | "gamer">("all");
  const [packTier, setPackTier] = useState<PackTierKey>("base");
  const [category, setCategory] = useState("all");
  const [fossOnly, setFossOnly] = useState(false);
  const [optimizedOnly, setOptimizedOnly] = useState(false);
  const [installedOnly, setInstalledOnly] = useState(false);
  const [query, setQuery] = useState("");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [rebootPrompt, setRebootPrompt] = useState<{
    packages: string[];
    intercepted: boolean;
  } | null>(null);
  const [restartingNow, setRestartingNow] = useState(false);

  useEffect(() => {
    if (!rebootPrompt) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setRebootPrompt(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [rebootPrompt]);

  const formatStepSummary = useCallback(
    (l: PackageStepLog): string => {
      if (l.dry_run) {
        return `${l.command_line}${l.output ? ` — ${l.output}` : ""}`;
      }
      if (l.self_updater_noop && lang === "es") {
        const match = /\(([^)]+)\)/.exec(l.output);
        const verInfo = match ? ` (${match[1]})` : "";
        return `El instalador terminó sin errores pero no actualizó la versión registrada${verInfo}: esta app usa su propio actualizador interno (abrila para actualizar).`;
      }
      return l.output || (l.success ? "OK" : l.command_line);
    },
    [lang]
  );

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

  const deferredQuery = useDeferredValue(query);
  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);
  const installedSet = useMemo(() => new Set(installedIds), [installedIds]);

  const filteredApps = useMemo(() => {
    if (!catalog) return [];
    const q = deferredQuery.trim().toLowerCase();
    return catalog.apps.filter((app) => {
      if (category !== "all" && app.category !== category) return false;
      if (fossOnly && !app.foss) return false;
      if (optimizedOnly && !app.optimized) return false;
      if (installedOnly && !installedSet.has(app.id)) return false;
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
  }, [catalog, category, fossOnly, optimizedOnly, installedOnly, installedSet, deferredQuery]);

  const toggleId = useCallback((id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  }, []);

  const handleTogglePack = useCallback((ids: string[], allSelected: boolean) => {
    if (allSelected) {
      const removeSet = new Set(ids);
      setSelectedIds((prev) => prev.filter((id) => !removeSet.has(id)));
    } else {
      setSelectedIds((prev) => Array.from(new Set([...prev, ...ids])));
    }
  }, []);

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
          action_summary: formatStepSummary(l),
          success: l.success,
          dry_run: l.dry_run,
        }))
      );
      if (!dryRun) {
        const fresh = await detectInstalledApps();
        setInstalledIds(fresh);
      }
      if (res.reboot_required) {
        setRebootPrompt({
          packages: res.reboot_packages ?? [],
          intercepted: Boolean(res.reboot_intercepted),
        });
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
          style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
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
                color: "var(--accent-ink)",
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
                  color: active ? "var(--accent-ink)" : "var(--text-secondary)",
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

          <button
            type="button"
            disabled={selectedIds.length === 0}
            onClick={async () => {
              try {
                const raw = await exportAppSelection(selectedIds);
                const blob = new Blob([raw], { type: "application/json" });
                const url = URL.createObjectURL(blob);
                const a = document.createElement("a");
                a.href = url;
                a.download = "winutility-apps-selection.json";
                a.click();
                URL.revokeObjectURL(url);
                onNotify("success", lang === "es" ? "Lista de apps exportada" : "App list exported");
              } catch (err) {
                onNotify("error", tr(dict, "toasts.apply_err"), String(err));
              }
            }}
            className="px-2.5 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-50"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            <Download className="w-3.5 h-3.5" aria-hidden="true" />
            {lang === "es" ? "Exportar" : "Export"}
          </button>

          <button
            type="button"
            onClick={() => importRef.current?.click()}
            className="px-2.5 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            <Upload className="w-3.5 h-3.5" aria-hidden="true" />
            {lang === "es" ? "Importar" : "Import"}
          </button>
          <input
            ref={importRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={async (e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              try {
                const txt = await file.text();
                const ids = await importAppSelection(txt);
                setSelectedIds(ids);
                setActiveTab("catalog");
                onNotify(
                  "success",
                  lang === "es"
                    ? `${ids.length} apps cargadas desde JSON`
                    : `${ids.length} apps loaded from JSON`
                );
              } catch (err) {
                onNotify("error", tr(dict, "toasts.apply_err"), String(err));
              } finally {
                e.target.value = "";
              }
            }}
          />
        </div>
      </div>

      {/* Sub-Tabs + Sticky Queue Actions Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div
          role="tablist"
          aria-label={tr(dict, "app_hub_ui.title", "App Hub")}
          className="inline-flex items-center p-1 rounded-xl border gap-1"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "catalog"}
            onClick={() => setActiveTab("catalog")}
            className="px-3.5 py-1.5 rounded-lg text-xs font-medium inline-flex items-center gap-2 cursor-pointer transition-colors"
            style={{
              backgroundColor: activeTab === "catalog" ? "var(--bg-panel-elevated)" : "transparent",
              color: activeTab === "catalog" ? "var(--text-primary)" : "var(--text-secondary)",
              border: activeTab === "catalog" ? `1px solid ${accentColor}55` : "1px solid transparent",
            }}
          >
            <LayoutGrid className="w-3.5 h-3.5" style={{ color: activeTab === "catalog" ? "var(--accent-ink)" : undefined }} />
            <span>{tr(dict, "app_hub_ui.tab_catalog", "App Catalog")}</span>
            <span className="text-[10px] font-mono-tech opacity-75">({catalog.apps.length})</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "packs"}
            onClick={() => setActiveTab("packs")}
            className="px-3.5 py-1.5 rounded-lg text-xs font-medium inline-flex items-center gap-2 cursor-pointer transition-colors"
            style={{
              backgroundColor: activeTab === "packs" ? "var(--bg-panel-elevated)" : "transparent",
              color: activeTab === "packs" ? "var(--text-primary)" : "var(--text-secondary)",
              border: activeTab === "packs" ? `1px solid ${accentColor}55` : "1px solid transparent",
            }}
          >
            <Layers className="w-3.5 h-3.5" style={{ color: activeTab === "packs" ? "var(--accent-ink)" : undefined }} />
            <span>{tr(dict, "app_hub_ui.tab_packs", "Curated Packs")}</span>
            <span className="text-[10px] font-mono-tech opacity-75">({catalog.packs.length})</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "updates"}
            onClick={() => setActiveTab("updates")}
            className="px-3.5 py-1.5 rounded-lg text-xs font-medium inline-flex items-center gap-2 cursor-pointer transition-colors"
            style={{
              backgroundColor: activeTab === "updates" ? "var(--bg-panel-elevated)" : "transparent",
              color: activeTab === "updates" ? "var(--text-primary)" : "var(--text-secondary)",
              border: activeTab === "updates" ? `1px solid ${accentColor}55` : "1px solid transparent",
            }}
          >
            <ArrowUpCircle className="w-3.5 h-3.5" style={{ color: activeTab === "updates" ? "var(--accent-ink)" : undefined }} />
            <span>{lang === "es" ? "Actualizaciones WinGet" : "WinGet Updates"}</span>
            {outdatedApps.length > 0 && (
              <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-400">
                {outdatedApps.length}
              </span>
            )}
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
              className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {appHubRunning ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Download className="w-3.5 h-3.5" />}
              {tr(dict, "app_hub_ui.install_selected")} ({selectedIds.length})
            </button>
            <button
              disabled={appHubRunning}
              onClick={() => void runAction(selectedIds, "upgrade")}
              className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1 cursor-pointer hover:bg-white/5 disabled:opacity-60"
              style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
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
              <span className="font-mono-tech text-[11px] shrink-0" style={{ color: "var(--accent-ink)" }}>
                {activeTask.current}/{activeTask.total} ({Math.min(100, Math.round((activeTask.current / activeTask.total) * 100))}%)
              </span>
            )}
          </div>
          <div className="h-1.5 w-full rounded-full bg-white/10 overflow-hidden">
            {activeTask && activeTask.total > 0 && activeTask.current > 0 ? (
              <div
                className="h-full transition-all duration-300 ease-out"
                style={{
                  width: `${Math.min(100, Math.round((activeTask.current / activeTask.total) * 100))}%`,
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
                color: optimizedOnly ? "var(--tone-cyan)" : "var(--text-secondary)",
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
                color: fossOnly ? "var(--tone-emerald)" : "var(--text-secondary)",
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
                color: installedOnly ? "var(--accent-ink)" : "var(--text-secondary)",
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
            {filteredApps.map((app) => (
              <AppCard
                key={app.id}
                app={app}
                selected={selectedSet.has(app.id)}
                installed={installedSet.has(app.id)}
                manager={manager}
                lang={lang}
                dict={dict}
                accentColor={accentColor}
                onToggle={toggleId}
              />
            ))}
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
                      backgroundColor: active ? `${accentColor}20` : "var(--bg-inset)",
                      borderColor: active ? accentColor : "var(--border-subtle)",
                      color: active ? "var(--accent-ink)" : "var(--text-secondary)",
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
                  backgroundColor: "var(--bg-inset)",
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
                        color: active ? "var(--accent-ink)" : "var(--text-secondary)",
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
              <Gamepad2 className="w-4 h-4 shrink-0" style={{ color: "var(--accent-ink)" }} />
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
                selectedSet={selectedSet}
                installedSet={installedSet}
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

      {/* TAB 3: WinGet Updates Detector */}
      {activeTab === "updates" && (
        <section className="space-y-4">
          <div
            className="p-4 rounded-xl border flex flex-wrap items-center justify-between gap-3"
            style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
          >
            <div>
              <div className="text-sm font-semibold">
                {lang === "es"
                  ? "Detector de Aplicaciones Desactualizadas (WinGet)"
                  : "Outdated Applications Scanner (WinGet)"}
              </div>
              <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
                {lang === "es"
                  ? "Consulta tus programas instalados en Windows con versiones nuevas disponibles y actualizalos de forma selectiva."
                  : "Queries Windows installed apps with newer versions available via WinGet and upgrades selected packages."}
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                disabled={checkingUpdates || upgradingOutdated}
                onClick={async () => {
                  setCheckingUpdates(true);
                  try {
                    const list = await checkWingetUpgrades();
                    setOutdatedApps(list);
                    setSelectedOutdatedIds(list.map((x) => x.winget_id));
                  } catch (err) {
                    onNotify("error", tr(dict, "toasts.apply_err"), String(err));
                  } finally {
                    setCheckingUpdates(false);
                  }
                }}
                className="px-3.5 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-60"
                style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
              >
                <RefreshCw className={`w-3.5 h-3.5 ${checkingUpdates ? "animate-spin" : ""}`} />
                {lang === "es" ? "Buscar actualizaciones" : "Check for updates"}
              </button>

              {outdatedApps.length > 0 && (
                <button
                  type="button"
                  disabled={upgradingOutdated || selectedOutdatedIds.length === 0}
                  onClick={async () => {
                    setUpgradingOutdated(true);
                    onStartTask(
                      `${lang === "es" ? "Actualizando apps" : "Upgrading apps"} (${selectedOutdatedIds.length})`,
                      selectedOutdatedIds.length
                    );
                    try {
                      const res = await upgradeWingetIds(selectedOutdatedIds, dryRun);
                      onReportLogs(
                        res.logs.map((l) => ({
                          tweak_id: l.app_id,
                          action_summary: formatStepSummary(l),
                          success: l.success,
                          dry_run: l.dry_run,
                        }))
                      );
                      if (!dryRun) {
                        const fresh = Array.isArray(res.remaining_upgrades)
                          ? res.remaining_upgrades
                          : await checkWingetUpgrades();
                        setOutdatedApps(fresh);
                        setSelectedOutdatedIds(fresh.map((x) => x.winget_id));
                      }
                      if (res.reboot_required) {
                        setRebootPrompt({
                          packages: res.reboot_packages ?? [],
                          intercepted: Boolean(res.reboot_intercepted),
                        });
                      }
                    } catch (err) {
                      onReportLogs([
                        { tweak_id: "winget_upgrade", action_summary: String(err), success: false, dry_run: dryRun },
                      ]);
                    } finally {
                      setUpgradingOutdated(false);
                    }
                  }}
                  className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
                  style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
                >
                  {upgradingOutdated ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <ArrowUpCircle className="w-3.5 h-3.5" />}
                  {lang === "es"
                    ? `Actualizar (${selectedOutdatedIds.length})`
                    : `Upgrade (${selectedOutdatedIds.length})`}
                </button>
              )}
            </div>
          </div>

          {checkingUpdates ? (
            <div className="h-28 rounded-xl border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
          ) : outdatedApps.length === 0 ? (
            <div
              className="p-6 rounded-xl border text-center text-xs"
              style={{
                backgroundColor: "var(--bg-panel)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              {lang === "es"
                ? "Pulsá 'Buscar actualizaciones' para escanear versiones pendientes vía WinGet."
                : "Click 'Check for updates' to scan outdated installed packages via WinGet."}
            </div>
          ) : (
            <div className="space-y-1.5">
              {outdatedApps.map((pkg) => {
                const checked = selectedOutdatedIds.includes(pkg.winget_id);
                return (
                  <button
                    key={pkg.winget_id}
                    type="button"
                    onClick={() =>
                      setSelectedOutdatedIds((prev) =>
                        prev.includes(pkg.winget_id)
                          ? prev.filter((x) => x !== pkg.winget_id)
                          : [...prev, pkg.winget_id]
                      )
                    }
                    className="w-full p-3 rounded-xl border flex flex-wrap items-center justify-between gap-3 text-left cursor-pointer"
                    style={{
                      backgroundColor: checked ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                      borderColor: checked ? accentColor : "var(--border-subtle)",
                    }}
                  >
                    <div className="flex items-center gap-3 min-w-0">
                      <div
                        className="w-4 h-4 rounded border flex items-center justify-center shrink-0"
                        style={{
                          backgroundColor: checked ? accentColor : "var(--bg-inset)",
                          borderColor: checked ? accentColor : "var(--border-subtle)",
                        }}
                      >
                        {checked && (
                          <Check className="w-3 h-3 stroke-[3]" style={{ color: getContrastInk(accentColor) }} />
                        )}
                      </div>
                      <div className="min-w-0">
                        <div className="text-xs font-semibold truncate">{pkg.name}</div>
                        <div className="text-[11px] font-mono-tech truncate" style={{ color: "var(--text-secondary)" }}>
                          {pkg.winget_id}
                        </div>
                      </div>
                    </div>
                    <div className="text-[11px] font-mono-tech flex items-center gap-1.5 shrink-0">
                      <span className="px-2 py-0.5 rounded bg-white/5" style={{ color: "var(--text-secondary)" }}>
                        {pkg.installed_version}
                      </span>
                      <span>→</span>
                      <span className="px-2 py-0.5 rounded bg-emerald-500/15 text-emerald-400 font-semibold">
                        {pkg.available_version}
                      </span>
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </section>
      )}

      {rebootPrompt && (
        <div
          className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4"
          onClick={() => setRebootPrompt(null)}
        >
          <div
            role="dialog"
            aria-modal="true"
            aria-labelledby="app-hub-reboot-modal-title"
            onClick={(e) => e.stopPropagation()}
            className="max-w-lg w-full p-6 rounded-2xl border space-y-4 shadow-2xl"
            style={{ backgroundColor: "var(--bg-panel)", borderColor: accentColor }}
          >
            <div className="flex items-start justify-between gap-3">
              <div className="flex items-center gap-2.5">
                <RotateCcw className="w-5 h-5 shrink-0" style={{ color: accentColor }} />
                <h3 id="app-hub-reboot-modal-title" className="text-base font-semibold">
                  {lang === "es"
                    ? "Reinicio recomendado para completar actualizaciones"
                    : "Restart recommended to finish updates"}
                </h3>
              </div>
            </div>

            <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {lang === "es"
                ? "WinUtility DB pospuso los reinicios automáticos hasta terminar todo el lote de aplicaciones. Podés reiniciar Windows ahora o hacerlo más tarde."
                : "WinUtility DB deferred automatic restarts until the entire application batch finished. You can restart Windows now or do it later."}
            </p>

            {rebootPrompt.intercepted && (
              <div
                className="text-xs p-3 rounded-xl border border-amber-500/40 bg-amber-500/10 text-amber-200 leading-relaxed"
              >
                {lang === "es"
                  ? "Un instalador intentó reiniciar la PC automáticamente durante el proceso y fue bloqueado para que no se corten las demás actualizaciones."
                  : "An installer attempted an automatic PC restart mid-batch and was blocked so remaining updates could complete."}
              </div>
            )}

            {rebootPrompt.packages.length > 0 && (
              <div
                className="p-3 rounded-xl border space-y-1.5"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[11px] font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
                  {lang === "es" ? "Paquetes que solicitaron reinicio" : "Packages requesting restart"}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {rebootPrompt.packages.map((pkg) => (
                    <span
                      key={pkg}
                      className="text-[11px] font-mono-tech px-2 py-0.5 rounded border"
                      style={{
                        backgroundColor: `${accentColor}15`,
                        borderColor: `${accentColor}45`,
                        color: "var(--accent-ink)",
                      }}
                    >
                      {pkg}
                    </span>
                  ))}
                </div>
              </div>
            )}

            <div className="flex flex-wrap justify-end gap-2 pt-2">
              <button
                type="button"
                onClick={() => setRebootPrompt(null)}
                className="px-3.5 py-2 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
              >
                {lang === "es" ? "Reiniciar más tarde" : "Restart later"}
              </button>
              <button
                type="button"
                disabled={restartingNow}
                onClick={async () => {
                  setRestartingNow(true);
                  try {
                    const msg = await requestSystemRestart(dryRun);
                    setRebootPrompt(null);
                    onNotify(
                      "info",
                      lang === "es" ? "Reinicio programado" : "Restart scheduled",
                      msg
                    );
                  } catch (err) {
                    onNotify("error", tr(dict, "toasts.apply_err"), String(err));
                  } finally {
                    setRestartingNow(false);
                  }
                }}
                className="px-4 py-2 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
                style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
              >
                {restartingNow ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <RotateCcw className="w-3.5 h-3.5" />
                )}
                {lang === "es" ? "Reiniciar Windows ahora" : "Restart Windows now"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
