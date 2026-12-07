import { useCallback, useEffect, useRef, useState } from "react";
import { Check, Loader2, RefreshCw, ShieldAlert, Trash2 } from "lucide-react";
import type { ExecutionStepLog, GpoPolicyEntry, ToastTone } from "../../types/winutility";
import { removeGpoPolicies, scanGpoPolicies } from "../../lib/tauriBridge";

interface GpoAuditPanelProps {
  dryRun: boolean;
  lang: "es" | "en";
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

export function GpoAuditPanel({
  dryRun,
  lang,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: GpoAuditPanelProps) {
  const [policies, setPolicies] = useState<GpoPolicyEntry[]>([]);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const langRef = useRef(lang);
  langRef.current = lang;

  const loadPolicies = useCallback(() => {
    setLoading(true);
    scanGpoPolicies()
      .then((list) => {
        setPolicies(list);
        setSelectedIds([]);
      })
      .catch((err) => onNotify("error", langRef.current === "es" ? "Error auditoría GPO" : "GPO scan error", String(err)))
      .finally(() => setLoading(false));
  }, [onNotify]);

  useEffect(() => {
    loadPolicies();
  }, [loadPolicies]);

  const orgBannerIds = policies.filter((p) => p.triggers_org_banner).map((p) => p.id);

  return (
    <section className="panel-surface p-4 rounded-xl border space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <div className="text-sm font-semibold flex items-center gap-2">
            <ShieldAlert className="w-4 h-4 text-amber-400" aria-hidden="true" />
            <span>
              {lang === "es"
                ? "Auditor GPO ('Administrado por tu organización')"
                : "GPO Policy Auditor ('Managed by your organization')"}
            </span>
          </div>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {lang === "es"
              ? "Inspecciona políticas activas en Windows Update, Chrome, Edge, Firefox y Copilot/IA. Cada eliminación guarda Snapshot reversible y nunca toca Windows Defender."
              : "Inspects active policies across Windows Update, Chrome, Edge, Firefox and Copilot/AI. Removal saves a reversible Snapshot and never touches Defender."}
          </p>
        </div>

        <div className="flex items-center gap-2">
          {orgBannerIds.length > 0 && (
            <button
              type="button"
              onClick={() => setSelectedIds(orgBannerIds)}
              className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5"
              style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
            >
              {lang === "es"
                ? `Seleccionar con aviso (${orgBannerIds.length})`
                : `Select org-banner (${orgBannerIds.length})`}
            </button>
          )}
          <button
            type="button"
            onClick={loadPolicies}
            aria-label={lang === "es" ? "Reescanear políticas GPO" : "Rescan GPO policies"}
            className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
          </button>
        </div>
      </div>

      {loading && policies.length === 0 ? (
        <div className="h-24 rounded-xl border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
      ) : policies.length === 0 ? (
        <div
          className="p-6 rounded-xl border text-center text-xs"
          style={{
            backgroundColor: "var(--bg-inset)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          {lang === "es"
            ? "No se detectaron políticas activas en las ramas auditadas."
            : "No active policies detected across audited GPO branches."}
        </div>
      ) : (
        <div className="space-y-2">
          <div className="space-y-1.5 max-h-80 overflow-y-auto pr-1">
            {policies.map((p) => {
              const checked = selectedIds.includes(p.id);
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() =>
                    setSelectedIds((prev) =>
                      prev.includes(p.id) ? prev.filter((x) => x !== p.id) : [...prev, p.id]
                    )
                  }
                  className="w-full p-2.5 rounded-xl border flex items-center justify-between gap-3 text-left cursor-pointer"
                  style={{
                    backgroundColor: checked ? "var(--bg-panel-elevated)" : "var(--bg-inset)",
                    borderColor: checked ? accentColor : "var(--border-subtle)",
                  }}
                >
                  <div className="flex items-center gap-2.5 min-w-0 flex-1">
                    <div
                      className="w-4 h-4 rounded border flex items-center justify-center shrink-0"
                      style={{
                        backgroundColor: checked ? accentColor : "var(--bg-panel)",
                        borderColor: checked ? accentColor : "var(--border-subtle)",
                      }}
                    >
                      {checked && <Check className="w-3 h-3 stroke-[3]" />}
                    </div>
                    <div className="min-w-0">
                      <div className="flex items-center gap-2 flex-wrap">
                        <span className="text-xs font-semibold">{p.value_name}</span>
                        {p.triggers_org_banner && (
                          <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-400">
                            Org Banner
                          </span>
                        )}
                      </div>
                      <div className="text-[11px] font-mono-tech truncate" style={{ color: "var(--text-secondary)" }}>
                        {p.hive}\{p.path}
                      </div>
                    </div>
                  </div>
                  <span className="text-[11px] font-mono-tech shrink-0" style={{ color: "var(--accent-ink)" }}>
                    {p.value_display}
                  </span>
                </button>
              );
            })}
          </div>

          {selectedIds.length > 0 && (
            <button
              type="button"
              disabled={busy}
              onClick={async () => {
                const targets = policies
                  .filter((p) => selectedIds.includes(p.id))
                  .map((p) => [p.hive, p.path, p.value_name] as ["HKLM" | "HKCU", string, string]);
                setBusy(true);
                onStartTask(lang === "es" ? "Limpiando políticas GPO" : "Removing GPO policies", targets.length);
                try {
                  const res = await removeGpoPolicies(targets, dryRun);
                  onReportLogs(res.logs, res.backup_created);
                  if (!dryRun) loadPolicies();
                } catch (err) {
                  onReportLogs([{ tweak_id: "gpo_audit", action_summary: String(err), success: false, dry_run: dryRun }]);
                } finally {
                  setBusy(false);
                }
              }}
              className="px-4 py-1.5 rounded-lg border border-rose-500/40 text-rose-400 text-xs font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-rose-500/10 disabled:opacity-50"
            >
              {busy ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Trash2 className="w-3.5 h-3.5" />}
              {lang === "es"
                ? `Eliminar seleccionadas (${selectedIds.length})`
                : `Remove selected (${selectedIds.length})`}
            </button>
          )}
        </div>
      )}
    </section>
  );
}
