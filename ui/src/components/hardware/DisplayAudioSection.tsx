import { useCallback, useEffect, useState } from "react";
import { Loader2, Monitor, RefreshCw, Volume2 } from "lucide-react";
import type { DisplayAudioReport, ToastTone } from "../../types/winutility";
import {
  probeDisplayAudio,
  setAudioEnhancements,
  setDisplayRefreshRate,
} from "../../lib/tauriBridge";
import { getContrastInk } from "../../lib/themeColor";

interface DisplayAudioSectionProps {
  lang: "es" | "en";
  dryRun: boolean;
  accentColor: string;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
}

export function DisplayAudioSection({
  lang,
  dryRun,
  accentColor,
  onNotify,
}: DisplayAudioSectionProps) {
  const [data, setData] = useState<DisplayAudioReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [selectedHz, setSelectedHz] = useState<Record<string, number>>({});

  const loadData = useCallback(() => {
    setLoading(true);
    probeDisplayAudio()
      .then((res) => {
        setData(res);
        setSelectedHz((prev) => {
          const next = { ...prev };
          for (const d of res.displays) {
            if (!next[d.device_name]) next[d.device_name] = d.max_hz;
          }
          return next;
        });
      })
      .catch((err) => onNotify("error", lang === "es" ? "Error Monitor/Audio" : "Display/Audio error", String(err)))
      .finally(() => setLoading(false));
  }, [lang, onNotify]);

  useEffect(() => {
    loadData();
  }, [loadData]);

  return (
    <section
      className="p-4 rounded-xl border space-y-4"
      style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-sm font-semibold flex items-center gap-2">
            <Monitor className="w-4 h-4" style={{ color: accentColor }} aria-hidden="true" />
            <span>
              {lang === "es"
                ? "Auditor de Monitores (Hz) y Audio APO (DPC)"
                : "Display Refresh Rate (Hz) & Audio APO Auditor"}
            </span>
          </div>
          <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
            {lang === "es"
              ? "Detecta monitores atascados a 60 Hz y desactiva efectos/enhancements APO pesados en salidas de audio."
              : "Detects monitors capped at 60 Hz and disables heavy APO audio enhancements on active render endpoints."}
          </p>
        </div>
        <button
          type="button"
          onClick={loadData}
          aria-label={lang === "es" ? "Actualizar monitores y audio" : "Refresh displays and audio"}
          className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
        </button>
      </div>

      {loading && !data ? (
        <div className="h-24 rounded-lg border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
      ) : (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-4">
          {/* Displays */}
          <div className="space-y-2">
            <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
              {lang === "es" ? "Monitores Activos" : "Active Monitors"}
            </div>
            {(data?.displays ?? []).map((d) => {
              const target = selectedHz[d.device_name] ?? d.max_hz;
              const isBusy = busyId === d.device_name;
              return (
                <div
                  key={d.device_name}
                  className="p-3 rounded-xl border flex flex-wrap items-center justify-between gap-2"
                  style={{
                    backgroundColor: "var(--bg-inset)",
                    borderColor: d.suboptimal_hz ? "rgba(245,158,11,0.45)" : "var(--border-subtle)",
                  }}
                >
                  <div className="min-w-0">
                    <div className="text-xs font-semibold truncate">{d.friendly_name}</div>
                    <div className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                      {d.width}x{d.height} · Actual:{" "}
                      <strong className={d.suboptimal_hz ? "text-amber-400" : "text-emerald-400"}>
                        {d.current_hz} Hz
                      </strong>{" "}
                      (Max {d.max_hz} Hz)
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <select
                      aria-label={`${d.friendly_name} Hz`}
                      value={target}
                      onChange={(e) =>
                        setSelectedHz((prev) => ({
                          ...prev,
                          [d.device_name]: Number(e.target.value),
                        }))
                      }
                      className="px-2 py-1 rounded-lg border text-xs font-mono-tech outline-none"
                      style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
                    >
                      {d.supported_hz.map((hz) => (
                        <option key={hz} value={hz}>
                          {hz} Hz
                        </option>
                      ))}
                    </select>
                    <button
                      type="button"
                      disabled={isBusy || target === d.current_hz}
                      onClick={async () => {
                        setBusyId(d.device_name);
                        try {
                          const msg = await setDisplayRefreshRate(d.device_name, target, dryRun);
                          onNotify(dryRun ? "info" : "success", msg);
                          if (!dryRun) loadData();
                        } catch (err) {
                          onNotify("error", lang === "es" ? "Error al cambiar Hz" : "Refresh change error", String(err));
                        } finally {
                          setBusyId(null);
                        }
                      }}
                      className="px-2.5 py-1 rounded-lg text-xs font-semibold flex items-center gap-1 cursor-pointer disabled:opacity-50"
                      style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
                    >
                      {isBusy && <Loader2 className="w-3 h-3 animate-spin" />}
                      {lang === "es" ? "Aplicar" : "Apply"}
                    </button>
                  </div>
                </div>
              );
            })}
          </div>

          {/* Audio Render Endpoints */}
          <div className="space-y-2">
            <div className="text-xs font-mono-tech uppercase flex items-center gap-1.5" style={{ color: "var(--text-secondary)" }}>
              <Volume2 className="w-3.5 h-3.5" aria-hidden="true" />
              <span>{lang === "es" ? "Salidas de Audio (MMDevices)" : "Audio Endpoints (MMDevices)"}</span>
            </div>
            <div className="space-y-1.5 max-h-56 overflow-y-auto pr-1">
              {(data?.audio_endpoints ?? []).map((ep) => {
                const disabledNow = ep.enhancements_disabled === true;
                const isBusy = busyId === ep.id;
                return (
                  <div
                    key={ep.id}
                    className="p-2.5 rounded-xl border flex items-center justify-between gap-2"
                    style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="min-w-0">
                      <div className="text-xs font-semibold truncate">{ep.name}</div>
                      <div className="flex items-center gap-1.5 text-[10px] font-mono-tech mt-0.5">
                        <span className={ep.state === "active" ? "text-emerald-400" : "text-slate-400"}>
                          {ep.state}
                        </span>
                        {ep.is_hdmi_or_dp && (
                          <span className="px-1.5 py-0.2 rounded bg-cyan-500/15 text-cyan-400">HDMI/DP</span>
                        )}
                        <span style={{ color: "var(--text-secondary)" }}>
                          APO: {disabledNow ? "OFF" : ep.enhancements_disabled === false ? "ON" : "Default"}
                        </span>
                      </div>
                    </div>
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={async () => {
                        setBusyId(ep.id);
                        try {
                          const msg = await setAudioEnhancements(ep.id, !disabledNow, dryRun);
                          onNotify(dryRun ? "info" : "success", msg);
                          if (!dryRun) loadData();
                        } catch (err) {
                          onNotify("error", lang === "es" ? "Error audio" : "Audio error", String(err));
                        } finally {
                          setBusyId(null);
                        }
                      }}
                      className="px-2.5 py-1 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/5 shrink-0 disabled:opacity-50"
                      style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                    >
                      {isBusy
                        ? "..."
                        : disabledNow
                        ? lang === "es"
                          ? "Reactivar APO"
                          : "Enable APO"
                        : lang === "es"
                        ? "Desactivar APO"
                        : "Disable APO"}
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
