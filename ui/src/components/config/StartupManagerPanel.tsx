import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Loader2, Lock, Power, RefreshCw, Search, ShieldCheck } from "lucide-react";
import type { ExecutionStepLog, StartupItem, ToastTone } from "../../types/winutility";
import { listStartupItems, toggleStartupItem } from "../../lib/tauriBridge";
import { tr, type LocaleDict } from "../../lib/i18n";

interface StartupManagerPanelProps {
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

type ScopeFilter =
  | "all"
  | "hkcu"
  | "hklm"
  | "hklm_wow64"
  | "startup_folder_user"
  | "startup_folder_common"
  | "scheduled_task";

const SCOPE_LABELS: Record<string, string> = {
  hkcu: "HKCU",
  hklm: "HKLM",
  hklm_wow64: "WOW64",
  startup_folder_user: "Folder (User)",
  startup_folder_common: "Folder (All)",
  scheduled_task: "Logon Task",
};

export function StartupManagerPanel({
  dryRun,
  dict,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: StartupManagerPanelProps) {
  const [items, setItems] = useState<StartupItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [scopeFilter, setScopeFilter] = useState<ScopeFilter>("all");
  const dictRef = useRef(dict);
  dictRef.current = dict;

  const loadItems = useCallback(() => {
    setLoading(true);
    listStartupItems()
      .then(setItems)
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setLoading(false));
  }, [onNotify]);

  useEffect(() => {
    loadItems();
  }, [loadItems]);

  const counts = useMemo(() => {
    const enabled = items.filter((i) => i.enabled).length;
    return {
      total: items.length,
      enabled,
      disabled: items.length - enabled,
    };
  }, [items]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter((item) => {
      if (scopeFilter !== "all" && item.scope !== scopeFilter) return false;
      if (!q) return true;
      return (
        item.name.toLowerCase().includes(q) ||
        item.command.toLowerCase().includes(q) ||
        item.publisher_hint.toLowerCase().includes(q)
      );
    });
  }, [items, query, scopeFilter]);

  const handleToggle = async (item: StartupItem) => {
    const nextEnabled = !item.enabled;
    setBusyId(item.id);
    onStartTask(`${item.name} (${nextEnabled ? "ON" : "OFF"})`);
    try {
      const res = await toggleStartupItem(item.scope, item.name, nextEnabled, dryRun);
      onReportLogs(
        (res.logs.length > 0 ? res.logs : [res.summary]).map((l) => ({
          tweak_id: item.id,
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false
      );
      if (!dryRun && res.success) {
        loadItems();
      }
    } catch (err) {
      onReportLogs(
        [{ tweak_id: item.id, action_summary: String(err), success: false, dry_run: dryRun }],
        false
      );
    } finally {
      setBusyId(null);
    }
  };

  return (
    <section className="panel-surface p-4 rounded-xl border space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="text-sm font-semibold flex items-center gap-2">
            <Power className="w-4 h-4 shrink-0" style={{ color: "var(--accent-ink)" }} aria-hidden="true" />
            <span>{tr(dict, "config_ui.startup.title")}</span>
          </div>
          <p className="text-xs mt-1 leading-relaxed" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "config_ui.startup.desc")}
          </p>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <div className="flex items-center gap-1.5 text-[11px] font-mono-tech tabular-nums">
            <span
              className="px-2 py-1 rounded-md border"
              style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
            >
              {tr(dict, "config_ui.startup.total")}: {counts.total}
            </span>
            <span className="px-2 py-1 rounded-md border border-emerald-500/35 bg-emerald-500/10 text-emerald-400">
              {tr(dict, "config_ui.startup.enabled")}: {counts.enabled}
            </span>
            <span
              className="px-2 py-1 rounded-md border"
              style={{
                backgroundColor: "var(--bg-inset)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              {tr(dict, "config_ui.startup.disabled")}: {counts.disabled}
            </span>
          </div>
          <button
            type="button"
            onClick={loadItems}
            aria-label={tr(dict, "app.refresh_probe", "Refresh")}
            className="p-2 rounded-lg border cursor-pointer transition-colors hover:bg-white/5"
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
            aria-label={tr(dict, "config_ui.startup.search_placeholder")}
            placeholder={tr(dict, "config_ui.startup.search_placeholder")}
            autoComplete="off"
            spellCheck={false}
            className="w-full pl-9 pr-3 py-1.5 rounded-lg border text-xs"
            style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
          />
        </div>
        <div className="flex flex-wrap items-center gap-1" role="group" aria-label="Registry scope filter">
          {(
            [
              "all",
              "hkcu",
              "hklm",
              "hklm_wow64",
              "startup_folder_user",
              "startup_folder_common",
              "scheduled_task",
            ] as ScopeFilter[]
          ).map((sc) => {
            const active = scopeFilter === sc;
            return (
              <button
                key={sc}
                type="button"
                onClick={() => setScopeFilter(sc)}
                className="px-2.5 py-1.5 rounded-lg border text-[11px] font-mono-tech cursor-pointer transition-colors hover:bg-white/5"
                style={{
                  backgroundColor: active ? `${accentColor}1E` : "var(--bg-inset)",
                  borderColor: active ? accentColor : "var(--border-subtle)",
                  color: active ? "var(--accent-ink)" : "var(--text-secondary)",
                }}
              >
                {sc === "all" ? tr(dict, "config_ui.startup.filter_all") : SCOPE_LABELS[sc]}
              </button>
            );
          })}
        </div>
      </div>

      {loading && items.length === 0 ? (
        <div className="space-y-2">
          {Array.from({ length: 4 }).map((_, idx) => (
            <div
              key={idx}
              className="h-14 rounded-lg border skeleton-shimmer"
              style={{ borderColor: "var(--border-subtle)" }}
            />
          ))}
        </div>
      ) : filtered.length === 0 ? (
        <div
          className="p-6 rounded-xl border text-center text-xs"
          style={{
            backgroundColor: "var(--bg-inset)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          {tr(dict, "config_ui.startup.empty")}
        </div>
      ) : (
        <div className="space-y-2 max-h-[430px] overflow-y-auto pr-1">
          {filtered.map((item) => {
            const isBusy = busyId === item.id;
            const disableBlocked = item.protected && item.enabled;
            return (
              <div
                key={item.id}
                className="px-3.5 py-2.5 rounded-xl border flex flex-wrap sm:flex-nowrap items-center justify-between gap-3 transition-colors"
                style={{
                  backgroundColor: "var(--bg-inset)",
                  borderColor: "var(--border-subtle)",
                }}
              >
                <div className="min-w-0 flex-1 space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-semibold truncate">{item.name}</span>
                    <span
                      className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded border shrink-0"
                      style={{
                        borderColor: "var(--border-subtle)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      {SCOPE_LABELS[item.scope] ?? item.scope}
                    </span>
                    <span
                      className={`text-[10px] font-mono-tech px-1.5 py-0.5 rounded shrink-0 ${
                        item.enabled
                          ? "bg-emerald-500/15 text-emerald-400"
                          : "bg-white/5 text-slate-400"
                      }`}
                    >
                      {item.enabled
                        ? tr(dict, "config_ui.feature_on")
                        : tr(dict, "config_ui.feature_off")}
                    </span>
                    {item.protected && (
                      <span
                        title={tr(dict, "config_ui.startup.protected_tip")}
                        className="inline-flex items-center gap-1 text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-400 shrink-0"
                      >
                        <ShieldCheck className="w-3 h-3" aria-hidden="true" />
                        {tr(dict, "config_ui.startup.protected_badge")}
                      </span>
                    )}
                  </div>
                  <div
                    className="text-[11px] font-mono-tech truncate select-text"
                    title={item.command}
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {item.publisher_hint} • {item.command}
                  </div>
                </div>

                <button
                  type="button"
                  disabled={isBusy || disableBlocked}
                  onClick={() => void handleToggle(item)}
                  title={disableBlocked ? tr(dict, "config_ui.startup.protected_tip") : undefined}
                  className="px-3 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer transition-colors hover:bg-white/5 shrink-0 disabled:opacity-50 disabled:cursor-not-allowed"
                  style={{
                    borderColor: item.enabled ? "var(--border-subtle)" : accentColor,
                    color: item.enabled ? "var(--text-secondary)" : "var(--accent-ink)",
                  }}
                >
                  {isBusy ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                  ) : disableBlocked ? (
                    <Lock className="w-3.5 h-3.5" aria-hidden="true" />
                  ) : null}
                  {item.enabled
                    ? tr(dict, "config_ui.startup.disable_btn")
                    : tr(dict, "config_ui.startup.enable_btn")}
                </button>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
