import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Loader2, RefreshCw, Search, Server, ShieldCheck, Sparkles } from "lucide-react";
import type {
  ExecutionStepLog,
  ManagedServiceEntry,
  ToastTone,
} from "../../types/winutility";
import {
  applyRecommendedServicesPreset,
  listManagedServices,
  setManagedServiceStartup,
} from "../../lib/tauriBridge";
import { tr, type LocaleDict } from "../../lib/i18n";
import { getContrastInk } from "../../lib/themeColor";

interface ServicesManagerPanelProps {
  dryRun: boolean;
  lang?: "es" | "en";
  dict: LocaleDict;
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

type CategoryFilter = "all" | "telemetry" | "printing" | "bluetooth" | "xbox" | "remote_misc";

const CATEGORIES: CategoryFilter[] = [
  "all",
  "telemetry",
  "printing",
  "bluetooth",
  "xbox",
  "remote_misc",
];

export function ServicesManagerPanel({
  dryRun,
  lang = "es",
  dict,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: ServicesManagerPanelProps) {
  const [services, setServices] = useState<ManagedServiceEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyService, setBusyService] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<CategoryFilter>("all");
  const dictRef = useRef(dict);
  dictRef.current = dict;

  const loadServices = useCallback(() => {
    setLoading(true);
    listManagedServices()
      .then(setServices)
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setLoading(false));
  }, [onNotify]);

  useEffect(() => {
    loadServices();
  }, [loadServices]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return services.filter((s) => {
      if (category !== "all" && s.category !== category) return false;
      if (!q) return true;
      return (
        s.name.toLowerCase().includes(q) ||
        s.display_name_es.toLowerCase().includes(q) ||
        s.display_name_en.toLowerCase().includes(q) ||
        s.desc_es.toLowerCase().includes(q) ||
        s.desc_en.toLowerCase().includes(q)
      );
    });
  }, [services, category, query]);

  const handleSetStartup = async (
    svc: ManagedServiceEntry,
    target: "automatic" | "manual" | "disabled"
  ) => {
    setBusyService(`${svc.name}:${target}`);
    onStartTask(`${svc.name} -> ${target}`);
    try {
      const res = await setManagedServiceStartup(svc.name, target, dryRun);
      onReportLogs(res.logs, res.backup_created);
      if (!dryRun) {
        loadServices();
      }
    } catch (err) {
      onReportLogs(
        [
          {
            tweak_id: `svc:${svc.name}`,
            action_summary: String(err),
            success: false,
            dry_run: dryRun,
          },
        ],
        false
      );
    } finally {
      setBusyService(null);
    }
  };

  return (
    <section className="panel-surface p-4 rounded-xl border space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="text-sm font-semibold flex items-center gap-2">
            <Server className="w-4 h-4 shrink-0" style={{ color: "var(--accent-ink)" }} aria-hidden="true" />
            <span>{tr(dict, "config_ui.services.title")}</span>
          </div>
          <p className="text-xs mt-1 leading-relaxed" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "config_ui.services.desc")}
          </p>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <button
            type="button"
            disabled={busyService !== null}
            onClick={async () => {
              setBusyService("preset");
              onStartTask(
                lang === "es" ? "Aplicando preset seguro de servicios" : "Applying safe services preset"
              );
              try {
                const res = await applyRecommendedServicesPreset(dryRun);
                onReportLogs(res.logs, res.backup_created);
                if (!dryRun) loadServices();
              } catch (err) {
                onReportLogs([
                  { tweak_id: "services_preset", action_summary: String(err), success: false, dry_run: dryRun },
                ]);
              } finally {
                setBusyService(null);
              }
            }}
            className="px-3 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
            style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
          >
            {busyService === "preset" ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
            ) : (
              <Sparkles className="w-3.5 h-3.5" aria-hidden="true" />
            )}
            <span>
              {lang === "es" ? "Aplicar Preset Seguro" : "Apply Safe Preset"}
            </span>
          </button>

          <button
            type="button"
            onClick={loadServices}
            aria-label={tr(dict, "app.refresh_probe", "Refresh")}
            className="p-2 rounded-lg border cursor-pointer transition-colors hover:bg-white/5 shrink-0"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <div className="relative flex-1 min-w-[220px]">
          <Search
            className="w-3.5 h-3.5 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none"
            style={{ color: "var(--text-secondary)" }}
            aria-hidden="true"
          />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            aria-label={tr(dict, "config_ui.services.search_placeholder")}
            placeholder={tr(dict, "config_ui.services.search_placeholder")}
            autoComplete="off"
            spellCheck={false}
            className="w-full pl-9 pr-3 py-1.5 rounded-lg border text-xs"
            style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
          />
        </div>
        <div className="flex flex-wrap items-center gap-1">
          {CATEGORIES.map((cat) => {
            const active = category === cat;
            return (
              <button
                key={cat}
                type="button"
                onClick={() => setCategory(cat)}
                className="px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer transition-colors hover:bg-white/5"
                style={{
                  backgroundColor: active ? `${accentColor}1E` : "var(--bg-inset)",
                  borderColor: active ? accentColor : "var(--border-subtle)",
                  color: active ? "var(--accent-ink)" : "var(--text-secondary)",
                }}
              >
                {tr(dict, `config_ui.services.categories.${cat}`, cat)}
              </button>
            );
          })}
        </div>
      </div>

      {loading && services.length === 0 ? (
        <div className="space-y-2">
          {Array.from({ length: 5 }).map((_, idx) => (
            <div
              key={idx}
              className="h-16 rounded-lg border skeleton-shimmer"
              style={{ borderColor: "var(--border-subtle)" }}
            />
          ))}
        </div>
      ) : (
        <div className="space-y-2 max-h-[470px] overflow-y-auto pr-1">
          {filtered.map((svc) => {
            const title = lang === "es" ? svc.display_name_es : svc.display_name_en;
            const desc = lang === "es" ? svc.desc_es : svc.desc_en;
            const installed = svc.startup !== "not_installed";
            const protectedLocked = svc.protected_reason !== null;
            return (
              <div
                key={svc.name}
                className="p-3.5 rounded-xl border flex flex-wrap lg:flex-nowrap items-center justify-between gap-3"
                style={{
                  backgroundColor: "var(--bg-inset)",
                  borderColor: "var(--border-subtle)",
                  opacity: installed ? 1 : 0.6,
                }}
              >
                <div className="min-w-0 flex-1 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-semibold">{title}</span>
                    <span className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                      ({svc.name})
                    </span>
                    {installed ? (
                      <span
                        className={`text-[10px] font-mono-tech px-1.5 py-0.5 rounded ${
                          svc.running
                            ? "bg-emerald-500/15 text-emerald-400"
                            : "bg-white/5 text-slate-400"
                        }`}
                      >
                        {svc.running
                          ? tr(dict, "config_ui.services.running_badge")
                          : tr(dict, "config_ui.services.stopped_badge")}
                      </span>
                    ) : (
                      <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-white/5 text-slate-400">
                        {tr(dict, "config_ui.services.not_installed")}
                      </span>
                    )}
                    {protectedLocked && (
                      <span
                        title={svc.protected_reason ?? undefined}
                        className="inline-flex items-center gap-1 text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-400"
                      >
                        <ShieldCheck className="w-3 h-3" aria-hidden="true" />
                        {tr(dict, "config_ui.services.protected_badge")}
                      </span>
                    )}
                  </div>
                  <p className="text-xs" style={{ color: "var(--text-secondary)" }}>
                    {desc}
                  </p>
                </div>

                <div className="flex items-center gap-1.5 shrink-0">
                  {(["automatic", "manual", "disabled"] as const).map((mode) => {
                    const isCurrent = svc.startup === mode;
                    const isRec = svc.recommended_startup === mode;
                    const isBusy = busyService === `${svc.name}:${mode}`;
                    return (
                      <button
                        key={mode}
                        type="button"
                        disabled={!installed || protectedLocked || busyService !== null || isCurrent}
                        onClick={() => void handleSetStartup(svc, mode)}
                        className="px-2.5 py-1.5 rounded-lg border text-[11px] font-medium flex items-center gap-1 cursor-pointer transition-colors hover:bg-white/5 disabled:opacity-50 disabled:cursor-not-allowed"
                        style={{
                          backgroundColor: isCurrent ? `${accentColor}1E` : "var(--bg-panel)",
                          borderColor: isCurrent
                            ? accentColor
                            : isRec
                            ? "rgba(52, 211, 153, 0.35)"
                            : "var(--border-subtle)",
                          color: isCurrent ? "var(--accent-ink)" : "var(--text-secondary)",
                        }}
                      >
                        {isBusy && <Loader2 className="w-3 h-3 animate-spin" aria-hidden="true" />}
                        <span>{tr(dict, `config_ui.services.startup_labels.${mode}`, mode)}</span>
                      </button>
                    );
                  })}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
