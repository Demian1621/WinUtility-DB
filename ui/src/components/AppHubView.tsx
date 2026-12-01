import { useEffect, useMemo, useState } from "react";
import { Check, Download, RefreshCw, Search, ShieldCheck, Trash2 } from "lucide-react";
import type {
  AppHubCatalog,
  ExecutionStepLog,
  PackageActionKind,
  PackageManagerKind,
} from "../types/winforge";
import {
  detectInstalledApps,
  getAppHubCatalog,
  runPackageAction,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";

interface AppHubViewProps {
  lang: "es" | "en";
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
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
];

export function AppHubView({
  lang,
  dryRun,
  dict,
  accentColor,
  onReportLogs,
}: AppHubViewProps) {
  const [catalog, setCatalog] = useState<AppHubCatalog | null>(null);
  const [installedIds, setInstalledIds] = useState<string[]>([]);
  const [detecting, setDetecting] = useState(false);
  const [manager, setManager] = useState<PackageManagerKind>("winget");
  const [category, setCategory] = useState("all");
  const [fossOnly, setFossOnly] = useState(false);
  const [installedOnly, setInstalledOnly] = useState(false);
  const [query, setQuery] = useState("");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    getAppHubCatalog()
      .then((c) => {
        setCatalog(c);
        if (!c.managers.winget && c.managers.scoop) setManager("scoop");
        else if (!c.managers.winget && c.managers.choco) setManager("choco");
      })
      .catch(console.error);

    setDetecting(true);
    detectInstalledApps()
      .then(setInstalledIds)
      .catch(() => {})
      .finally(() => setDetecting(false));
  }, []);

  const filteredApps = useMemo(() => {
    if (!catalog) return [];
    const q = query.trim().toLowerCase();
    return catalog.apps.filter((app) => {
      if (category !== "all" && app.category !== category) return false;
      if (fossOnly && !app.foss) return false;
      if (installedOnly && !installedIds.includes(app.id)) return false;
      if (
        q &&
        !app.name.toLowerCase().includes(q) &&
        !app.description_es.toLowerCase().includes(q) &&
        !app.description_en.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [catalog, category, fossOnly, installedOnly, installedIds, query]);

  const toggleId = (id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const runAction = async (ids: string[], action: PackageActionKind) => {
    if (ids.length === 0) return;
    setBusy(true);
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
    } finally {
      setBusy(false);
    }
  };

  if (!catalog) {
    return (
      <div className="p-8 text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
        {tr(dict, "app_hub_ui.loading")}
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold">{tr(dict, "app_hub_ui.title")}</h2>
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

      {/* Quick 1-click packs */}
      <section className="space-y-2">
        <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "app_hub_ui.packs_title")}
        </div>
        <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(240px,1fr))]">
          {catalog.packs.map((pack) => (
            <div
              key={pack.id}
              className="p-4 rounded-xl border flex flex-col justify-between gap-3"
              style={{
                backgroundColor: "var(--bg-panel)",
                borderColor: "var(--border-subtle)",
              }}
            >
              <div className="space-y-1">
                <div className="text-sm font-semibold">
                  {lang === "es" ? pack.name_es : pack.name_en}
                </div>
                <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                  {lang === "es" ? pack.description_es : pack.description_en}
                </p>
              </div>
              <div className="flex items-center justify-between gap-2 pt-1">
                <span className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                  {pack.app_ids.length} apps
                </span>
                <button
                  onClick={() => setSelectedIds((prev) => Array.from(new Set([...prev, ...pack.app_ids])))}
                  className="px-3 py-1 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5"
                  style={{ borderColor: accentColor, color: accentColor }}
                >
                  {tr(dict, "app_hub_ui.select_pack")}
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* Filter & Queue bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <div
            className="flex items-center gap-2 px-3 py-1.5 rounded-lg border text-xs w-56"
            style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
          >
            <Search className="w-3.5 h-3.5" style={{ color: "var(--text-secondary)" }} />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={tr(dict, "app_hub_ui.search_apps")}
              className="bg-transparent outline-none flex-1 text-xs"
            />
          </div>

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

        {selectedIds.length > 0 && (
          <div className="flex flex-wrap items-center gap-2">
            <button
              disabled={busy}
              onClick={() => setSelectedIds([])}
              className="px-2.5 py-1.5 rounded-lg border text-xs cursor-pointer"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            >
              {tr(dict, "tweaks_ui.select_none")} ({selectedIds.length})
            </button>
            <button
              disabled={busy}
              onClick={() => void runAction(selectedIds, "install")}
              className="px-3.5 py-1.5 rounded-lg text-xs font-semibold text-black flex items-center gap-1.5 cursor-pointer"
              style={{ backgroundColor: accentColor }}
            >
              <Download className="w-3.5 h-3.5" />
              {tr(dict, "app_hub_ui.install_selected")} ({selectedIds.length})
            </button>
            <button
              disabled={busy}
              onClick={() => void runAction(selectedIds, "upgrade")}
              className="px-3 py-1.5 rounded-lg border text-xs cursor-pointer hover:bg-white/5"
              style={{ borderColor: accentColor, color: accentColor }}
            >
              {tr(dict, "app_hub_ui.upgrade_selected")}
            </button>
            <button
              disabled={busy}
              onClick={() => void runAction(selectedIds, "uninstall")}
              className="px-3 py-1.5 rounded-lg border border-rose-500/40 text-rose-400 text-xs flex items-center gap-1 cursor-pointer hover:bg-rose-500/10"
            >
              <Trash2 className="w-3.5 h-3.5" />
              {tr(dict, "app_hub_ui.uninstall_selected")}
            </button>
          </div>
        )}
      </div>

      {/* Categories */}
      <div className="flex flex-wrap gap-1.5">
        {CATEGORIES.map((cat) => {
          const active = cat === category;
          return (
            <button
              key={cat}
              onClick={() => setCategory(cat)}
              className="px-2.5 py-1 rounded-md text-xs border cursor-pointer"
              style={{
                backgroundColor: active ? `${accentColor}20` : "var(--bg-panel)",
                borderColor: active ? accentColor : "var(--border-subtle)",
                color: active ? accentColor : "var(--text-secondary)",
              }}
            >
              {tr(dict, `app_hub_ui.categories.${cat}`, cat)}
            </button>
          );
        })}
      </div>

      {/* App grid */}
      <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(265px,1fr))]">
        {filteredApps.map((app) => {
          const selected = selectedIds.includes(app.id);
          const installed = installedIds.includes(app.id);
          return (
            <button
              key={app.id}
              onClick={() => toggleId(app.id)}
              className="p-4 rounded-xl border text-left flex flex-col justify-between gap-2 cursor-pointer transition-colors"
              style={{
                backgroundColor: selected ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                borderColor: selected ? accentColor : "var(--border-subtle)",
              }}
            >
              <div className="space-y-1.5">
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <div
                      className="w-4 h-4 rounded border flex items-center justify-center shrink-0"
                      style={{
                        backgroundColor: selected ? accentColor : "var(--bg-base)",
                        borderColor: selected ? accentColor : "var(--border-subtle)",
                      }}
                    >
                      {selected && <Check className="w-3 h-3 text-black stroke-[3]" />}
                    </div>
                    <span className="font-semibold text-sm truncate">{app.name}</span>
                  </div>
                  <div className="flex items-center gap-1 shrink-0">
                    {app.foss && (
                      <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-400">
                        FOSS
                      </span>
                    )}
                    {installed && (
                      <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300 flex items-center gap-1">
                        <ShieldCheck className="w-3 h-3" />
                        {tr(dict, "app_hub_ui.installed_badge")}
                      </span>
                    )}
                  </div>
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
            </button>
          );
        })}
      </div>
    </div>
  );
}
