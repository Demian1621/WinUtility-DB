import { useCallback, useEffect, useRef, useState } from "react";
import { CalendarClock, Loader2, RefreshCw, ShieldCheck, Sparkles } from "lucide-react";
import type { ExecutionStepLog, ManagedTaskEntry, ToastTone } from "../../types/winutility";
import {
  applyRecommendedTasksPreset,
  listManagedTasks,
  setManagedTaskEnabled,
} from "../../lib/tauriBridge";
import { getContrastInk } from "../../lib/themeColor";

interface ScheduledTasksPanelProps {
  dryRun: boolean;
  lang: "es" | "en";
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

export function ScheduledTasksPanel({
  dryRun,
  lang,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: ScheduledTasksPanelProps) {
  const [tasks, setTasks] = useState<ManagedTaskEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const langRef = useRef(lang);
  langRef.current = lang;

  const loadTasks = useCallback(() => {
    setLoading(true);
    listManagedTasks()
      .then(setTasks)
      .catch((err) => onNotify("error", langRef.current === "es" ? "Error al leer tareas" : "Tasks read error", String(err)))
      .finally(() => setLoading(false));
  }, [onNotify]);

  useEffect(() => {
    loadTasks();
  }, [loadTasks]);

  const handleToggle = async (t: ManagedTaskEntry, enable: boolean) => {
    setBusyId(t.id);
    onStartTask(`${t.id} (${enable ? "ON" : "OFF"})`, 1);
    try {
      const res = await setManagedTaskEnabled(t.id, enable, dryRun);
      onReportLogs(
        (res.logs.length > 0 ? res.logs : [res.summary]).map((l) => ({
          tweak_id: `task:${t.id}`,
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        }))
      );
      if (!dryRun) loadTasks();
    } catch (err) {
      onReportLogs([{ tweak_id: `task:${t.id}`, action_summary: String(err), success: false, dry_run: dryRun }]);
    } finally {
      setBusyId(null);
    }
  };

  const handleApplyPreset = async () => {
    setBusyId("preset");
    onStartTask(lang === "es" ? "Desactivando tareas de telemetría" : "Disabling telemetry tasks");
    try {
      const res = await applyRecommendedTasksPreset(dryRun);
      onReportLogs(
        (res.logs.length > 0 ? res.logs : [res.summary]).map((l) => ({
          tweak_id: "tasks_preset",
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        }))
      );
      if (!dryRun) loadTasks();
    } catch (err) {
      onReportLogs([{ tweak_id: "tasks_preset", action_summary: String(err), success: false, dry_run: dryRun }]);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <section className="panel-surface p-4 rounded-xl border space-y-4">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <div className="text-sm font-semibold flex items-center gap-2">
            <CalendarClock className="w-4 h-4" style={{ color: "var(--accent-ink)" }} aria-hidden="true" />
            <span>
              {lang === "es"
                ? "Gestor Curado de Tareas Programadas (Telemetría)"
                : "Curated Scheduled Tasks Manager (Telemetry)"}
            </span>
          </div>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {lang === "es"
              ? "Desactiva recolectores CEIP, CompatTelRunner y mapas en segundo plano con protección Ryzen X3D."
              : "Safely disables background CEIP, App Experience, and telemetry tasks with Ryzen X3D protection."}
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={busyId !== null}
            onClick={() => void handleApplyPreset()}
            className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
            style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
          >
            {busyId === "preset" ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <Sparkles className="w-3.5 h-3.5" />}
            {lang === "es" ? "Desactivar Telemetría Recomendada" : "Disable Recommended Telemetry"}
          </button>
          <button
            type="button"
            onClick={loadTasks}
            aria-label={lang === "es" ? "Actualizar tareas" : "Refresh tasks"}
            className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
          </button>
        </div>
      </div>

      {loading && tasks.length === 0 ? (
        <div className="h-28 rounded-xl border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
      ) : (
        <div className="space-y-2 max-h-[460px] overflow-y-auto pr-1">
          {tasks.map((t) => {
            const exists = t.state !== "not_found";
            const isDisabled = t.state === "disabled";
            const protectedLock = Boolean(t.protected_reason);
            return (
              <div
                key={t.id}
                className="p-3 rounded-xl border flex flex-wrap items-center justify-between gap-3"
                style={{
                  backgroundColor: "var(--bg-inset)",
                  borderColor: "var(--border-subtle)",
                  opacity: exists ? 1 : 0.6,
                }}
              >
                <div className="min-w-0 flex-1 space-y-0.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-semibold">
                      {lang === "es" ? t.name_es : t.name_en}
                    </span>
                    <span
                      className={`text-[10px] font-mono-tech px-1.5 py-0.5 rounded ${
                        t.state === "disabled"
                          ? "bg-emerald-500/15 text-emerald-400"
                          : exists
                          ? "bg-amber-500/15 text-amber-400"
                          : "bg-white/5 text-slate-400"
                      }`}
                    >
                      {t.state}
                    </span>
                    {protectedLock && (
                      <span className="inline-flex items-center gap-1 text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-400">
                        <ShieldCheck className="w-3 h-3" />
                        Ryzen X3D
                      </span>
                    )}
                  </div>
                  <div className="text-[11px] font-mono-tech truncate" style={{ color: "var(--text-secondary)" }}>
                    {t.task_path}
                  </div>
                  <p className="text-xs" style={{ color: "var(--text-secondary)" }}>
                    {lang === "es" ? t.desc_es : t.desc_en}
                  </p>
                </div>

                <button
                  type="button"
                  disabled={!exists || protectedLock || busyId !== null}
                  onClick={() => void handleToggle(t, isDisabled)}
                  className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5 disabled:opacity-45 disabled:cursor-not-allowed shrink-0"
                  style={{
                    borderColor: isDisabled ? accentColor : "var(--border-subtle)",
                    color: isDisabled ? "var(--accent-ink)" : "var(--text-secondary)",
                  }}
                >
                  {busyId === t.id
                    ? "..."
                    : isDisabled
                    ? lang === "es"
                      ? "Reactivar"
                      : "Enable"
                    : lang === "es"
                    ? "Desactivar"
                    : "Disable"}
                </button>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
