import { useCallback, useEffect, useState } from "react";
import { Activity, Lock, RefreshCw, XCircle } from "lucide-react";
import type { ProcessEntry, ToastTone } from "../../types/winutility";
import { getTopProcesses, terminateProcessSafe } from "../../lib/tauriBridge";

interface TopProcessesSectionProps {
  lang: "es" | "en";
  dryRun: boolean;
  accentColor: string;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
}

export function TopProcessesSection({
  lang,
  dryRun,
  accentColor,
  onNotify,
}: TopProcessesSectionProps) {
  const [sortBy, setSortBy] = useState<"memory" | "cpu">("memory");
  const [autoPoll, setAutoPoll] = useState(false);
  const [processes, setProcesses] = useState<ProcessEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyPid, setBusyPid] = useState<number | null>(null);

  const loadProcesses = useCallback(() => {
    setLoading(true);
    getTopProcesses(sortBy, 15)
      .then(setProcesses)
      .catch((err) => onNotify("error", lang === "es" ? "Error de procesos" : "Process error", String(err)))
      .finally(() => setLoading(false));
  }, [sortBy, lang, onNotify]);

  useEffect(() => {
    loadProcesses();
  }, [loadProcesses]);

  useEffect(() => {
    if (!autoPoll) return;
    const t = window.setInterval(loadProcesses, 3000);
    return () => window.clearInterval(t);
  }, [autoPoll, loadProcesses]);

  return (
    <section
      className="p-4 rounded-xl border space-y-3"
      style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="text-sm font-semibold flex items-center gap-2">
            <Activity className="w-4 h-4" style={{ color: accentColor }} aria-hidden="true" />
            <span>
              {lang === "es"
                ? "Monitor Top 15 Procesos en Vivo (RAM / CPU)"
                : "Live Top 15 Processes Monitor (RAM / CPU)"}
            </span>
          </div>
          <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
            {lang === "es"
              ? "Procesos críticos de Windows y seguridad permanecen bloqueados contra cierre accidental."
              : "Critical Windows kernel and security processes remain protected against accidental termination."}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div
            className="inline-flex p-0.5 rounded-lg border text-xs font-mono-tech"
            style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
          >
            {(["memory", "cpu"] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                onClick={() => setSortBy(mode)}
                className="px-2.5 py-1 rounded-md cursor-pointer"
                style={{
                  backgroundColor: sortBy === mode ? `${accentColor}22` : "transparent",
                  color: sortBy === mode ? "var(--accent-ink)" : "var(--text-secondary)",
                }}
              >
                {mode === "memory" ? "RAM" : "CPU"}
              </button>
            ))}
          </div>

          <label className="flex items-center gap-1.5 text-xs cursor-pointer">
            <input
              type="checkbox"
              checked={autoPoll}
              onChange={(e) => setAutoPoll(e.target.checked)}
            />
            <span>{lang === "es" ? "Auto 3s" : "Live 3s"}</span>
          </label>

          <button
            type="button"
            onClick={loadProcesses}
            aria-label={lang === "es" ? "Actualizar procesos" : "Refresh processes"}
            className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
          </button>
        </div>
      </div>

      <div className="space-y-1.5 max-h-80 overflow-y-auto pr-1">
        {processes.map((p) => (
          <div
            key={p.pid}
            className="px-3 py-2 rounded-xl border flex items-center justify-between gap-3 text-xs"
            style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
          >
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <span className="font-semibold truncate">{p.name}</span>
                <span className="text-[10px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                  PID {p.pid}
                </span>
                {p.is_critical && (
                  <span className="inline-flex items-center gap-1 text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-400">
                    <Lock className="w-2.5 h-2.5" aria-hidden="true" />
                    Core
                  </span>
                )}
              </div>
            </div>

            <div className="flex items-center gap-3 font-mono-tech shrink-0">
              <span>{p.cpu_percent.toFixed(1)}% CPU</span>
              <span className="font-semibold" style={{ color: "var(--accent-ink)" }}>
                {p.memory_mb.toFixed(0)} MB
              </span>
              <button
                type="button"
                disabled={p.is_critical || busyPid === p.pid}
                onClick={async () => {
                  setBusyPid(p.pid);
                  try {
                    const msg = await terminateProcessSafe(p.pid, dryRun);
                    onNotify(dryRun ? "info" : "success", msg);
                    if (!dryRun) loadProcesses();
                  } catch (err) {
                    onNotify("error", lang === "es" ? "No se pudo cerrar" : "Kill failed", String(err));
                  } finally {
                    setBusyPid(null);
                  }
                }}
                aria-label={`End ${p.name}`}
                className="px-2 py-1 rounded-lg border border-rose-500/35 text-rose-400 text-[11px] flex items-center gap-1 cursor-pointer hover:bg-rose-500/10 disabled:opacity-40 disabled:cursor-not-allowed"
              >
                <XCircle className="w-3 h-3" aria-hidden="true" />
                {lang === "es" ? "Cerrar" : "End"}
              </button>
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}
