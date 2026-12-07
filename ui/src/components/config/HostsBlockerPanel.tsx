import { useCallback, useEffect, useRef, useState } from "react";
import { Check, Loader2, RefreshCw, RotateCcw, ShieldBan, ShieldCheck } from "lucide-react";
import type { ExecutionStepLog, HostsBlockerStatus, ToastTone } from "../../types/winutility";
import {
  applyHostsProfiles,
  getHostsBlockerStatus,
  restoreOriginalHosts,
} from "../../lib/tauriBridge";
import { getContrastInk } from "../../lib/themeColor";

interface HostsBlockerPanelProps {
  dryRun: boolean;
  lang: "es" | "en";
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

export function HostsBlockerPanel({
  dryRun,
  lang,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: HostsBlockerPanelProps) {
  const [status, setStatus] = useState<HostsBlockerStatus | null>(null);
  const [selected, setSelected] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const langRef = useRef(lang);
  langRef.current = lang;

  const loadStatus = useCallback(() => {
    setLoading(true);
    getHostsBlockerStatus()
      .then((st) => {
        setStatus(st);
        setSelected(st.active_profiles.length > 0 ? st.active_profiles : ["ms_telemetry", "gpu_telemetry", "windows_ads"]);
      })
      .catch((err) => onNotify("error", langRef.current === "es" ? "Error Hosts" : "Hosts error", String(err)))
      .finally(() => setLoading(false));
  }, [onNotify]);

  useEffect(() => {
    loadStatus();
  }, [loadStatus]);

  return (
    <section className="panel-surface p-4 rounded-xl border space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <div className="text-sm font-semibold flex items-center gap-2">
            <ShieldBan className="w-4 h-4" style={{ color: "var(--accent-ink)" }} aria-hidden="true" />
            <span>
              {lang === "es"
                ? "Bloqueador de Telemetría en Archivo Hosts (Zero-Breakage)"
                : "Windows Hosts Telemetry Blocker (Zero-Breakage)"}
            </span>
          </div>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {lang === "es"
              ? "Inyecta un bloque delimitado en drivers\\etc\\hosts con respaldo previo. Jamás bloquea Windows Update ni Microsoft Store."
              : "Appends a clean managed block to drivers\\etc\\hosts after backing up your original file. Never blocks Windows Update or Store."}
          </p>
        </div>

        <button
          type="button"
          onClick={loadStatus}
          aria-label={lang === "es" ? "Recargar estado de hosts" : "Reload hosts status"}
          className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
        </button>
      </div>

      {status && (
        <div
          className="px-3 py-2 rounded-xl border flex flex-wrap items-center justify-between gap-2 text-xs font-mono-tech"
          style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
        >
          <span className="truncate">{status.hosts_path}</span>
          <span className="flex items-center gap-2">
            <ShieldCheck className="w-3.5 h-3.5 text-emerald-400" aria-hidden="true" />
            {status.blocked_domain_count}{" "}
            {lang === "es" ? "dominios bloqueados actualmente" : "domains currently blocked"}
          </span>
        </div>
      )}

      <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(240px,1fr))]">
        {(status?.profiles ?? []).map((p) => {
          const checked = selected.includes(p.id);
          return (
            <button
              key={p.id}
              type="button"
              onClick={() =>
                setSelected((prev) =>
                  prev.includes(p.id) ? prev.filter((x) => x !== p.id) : [...prev, p.id]
                )
              }
              className="p-3.5 rounded-xl border text-left space-y-1.5 cursor-pointer"
              style={{
                backgroundColor: checked ? "var(--bg-panel-elevated)" : "var(--bg-inset)",
                borderColor: checked ? accentColor : "var(--border-subtle)",
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-semibold">
                  {lang === "es" ? p.name_es : p.name_en}
                </span>
                <div
                  className="w-4 h-4 rounded border flex items-center justify-center shrink-0"
                  style={{
                    backgroundColor: checked ? accentColor : "var(--bg-panel)",
                    borderColor: checked ? accentColor : "var(--border-subtle)",
                  }}
                >
                  {checked && <Check className="w-3 h-3 stroke-[3]" style={{ color: getContrastInk(accentColor) }} />}
                </div>
              </div>
              <p className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
                {lang === "es" ? p.desc_es : p.desc_en}
              </p>
              <div className="text-[10px] font-mono-tech" style={{ color: "var(--accent-ink)" }}>
                {p.domain_count} {lang === "es" ? "dominios" : "domains"} {p.active ? "• ACTIVE" : ""}
              </div>
            </button>
          );
        })}
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            onStartTask(lang === "es" ? "Actualizando archivo hosts" : "Updating hosts blocklist", 1);
            try {
              const res = await applyHostsProfiles(selected, dryRun);
              onReportLogs(
                res.logs.map((l) => ({
                  tweak_id: "hosts_blocker",
                  action_summary: l,
                  success: res.success,
                  dry_run: res.dry_run,
                }))
              );
              if (!dryRun) loadStatus();
            } catch (err) {
              onReportLogs([{ tweak_id: "hosts_blocker", action_summary: String(err), success: false, dry_run: dryRun }]);
            } finally {
              setBusy(false);
            }
          }}
          className="px-4 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
          style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
        >
          {busy && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
          {lang === "es" ? "Aplicar Listas Seleccionadas" : "Apply Selected Blocklists"}
        </button>

        <button
          type="button"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            onStartTask(lang === "es" ? "Restaurando hosts original" : "Restoring original hosts", 1);
            try {
              const res = await restoreOriginalHosts(dryRun);
              onReportLogs(
                res.logs.map((l) => ({
                  tweak_id: "hosts_restore",
                  action_summary: l,
                  success: res.success,
                  dry_run: res.dry_run,
                }))
              );
              if (!dryRun) loadStatus();
            } catch (err) {
              onReportLogs([{ tweak_id: "hosts_restore", action_summary: String(err), success: false, dry_run: dryRun }]);
            } finally {
              setBusy(false);
            }
          }}
          className="px-3.5 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-60"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <RotateCcw className="w-3.5 h-3.5" aria-hidden="true" />
          {lang === "es" ? "Restaurar Hosts Original" : "Restore Original Hosts"}
        </button>
      </div>
    </section>
  );
}
