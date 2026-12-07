import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, HardDrive, RefreshCw } from "lucide-react";
import type { StorageHealthReport, ToastTone } from "../../types/winutility";
import { probeStorageHealth } from "../../lib/tauriBridge";

interface StorageHealthSectionProps {
  lang: "es" | "en";
  accentColor: string;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
}

export function StorageHealthSection({
  lang,
  accentColor,
  onNotify,
}: StorageHealthSectionProps) {
  const [report, setReport] = useState<StorageHealthReport | null>(null);
  const [loading, setLoading] = useState(true);

  const loadStorage = useCallback(() => {
    setLoading(true);
    probeStorageHealth()
      .then(setReport)
      .catch((err) => onNotify("error", lang === "es" ? "Error de almacenamiento" : "Storage error", String(err)))
      .finally(() => setLoading(false));
  }, [lang, onNotify]);

  useEffect(() => {
    loadStorage();
  }, [loadStorage]);

  return (
    <section
      className="p-4 rounded-xl border space-y-3"
      style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-sm font-semibold flex items-center gap-2">
            <HardDrive className="w-4 h-4" style={{ color: accentColor }} aria-hidden="true" />
            <span>
              {lang === "es" ? "Salud de Discos, NVMe SMART y Volúmenes" : "Disk Health, NVMe SMART & Volumes"}
            </span>
          </div>
          <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
            {lang === "es"
              ? "Temperatura, desgaste SSD, errores de lectura/escritura y espacio libre por partición."
              : "Drive temperature, SSD wear percentage, I/O errors, and free capacity per volume."}
          </p>
        </div>
        <button
          type="button"
          onClick={loadStorage}
          aria-label={lang === "es" ? "Actualizar salud de discos" : "Refresh disk health"}
          className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
        </button>
      </div>

      {report?.admin_required_note && (
        <div className="px-3 py-2 rounded-lg border border-amber-500/35 bg-amber-500/10 text-[11px] text-amber-400 flex items-center gap-2">
          <AlertTriangle className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
          <span>
            {lang === "es"
              ? "Algunos contadores SMART (temperatura/desgaste NVMe) requieren ejecutar WinUtility DB como Administrador."
              : "Some SMART counters (NVMe temp/wear) require running WinUtility DB as Administrator."}
          </span>
        </div>
      )}

      {loading && !report ? (
        <div className="h-20 rounded-lg border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
      ) : (
        <div className="space-y-3">
          {(report?.disks ?? []).length > 0 && (
            <div className="grid gap-2.5 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
              {report?.disks.map((d, idx) => {
                const healthy = d.health_status.toLowerCase() === "healthy";
                return (
                  <div
                    key={`${d.friendly_name}-${idx}`}
                    className="p-3 rounded-xl border space-y-2"
                    style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="text-xs font-semibold truncate">{d.friendly_name}</div>
                        <div className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                          {d.bus_type} · {d.media_type} · {d.size_gb.toFixed(0)} GB
                        </div>
                      </div>
                      <span
                        className={`text-[10px] font-mono-tech px-1.5 py-0.5 rounded shrink-0 ${
                          healthy ? "bg-emerald-500/15 text-emerald-400" : "bg-amber-500/15 text-amber-400"
                        }`}
                      >
                        {d.health_status}
                      </span>
                    </div>
                    <div className="flex flex-wrap gap-2 text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                      {d.temperature_c !== null && (
                        <span className={d.temperature_c >= 70 ? "text-amber-400" : ""}>
                          {d.temperature_c} °C
                        </span>
                      )}
                      {d.wear_percent !== null && (
                        <span>
                          {lang === "es" ? "Desgaste" : "Wear"}: {d.wear_percent}%
                        </span>
                      )}
                      {d.power_on_hours !== null && (
                        <span>{d.power_on_hours.toLocaleString()} h</span>
                      )}
                      {d.read_errors !== null && d.write_errors !== null && (
                        <span>
                          Err R/W: {d.read_errors}/{d.write_errors}
                        </span>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {(report?.volumes ?? []).length > 0 && (
            <div className="grid gap-2 grid-cols-[repeat(auto-fit,minmax(200px,1fr))]">
              {report?.volumes.map((v) => (
                <div
                  key={v.drive_letter}
                  className="p-2.5 rounded-xl border space-y-1.5"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="flex items-center justify-between text-xs font-mono-tech">
                    <span className="font-semibold">
                      {v.drive_letter}:\\ {v.label ? `(${v.label})` : ""}
                    </span>
                    <span style={{ color: "var(--text-secondary)" }}>
                      {v.free_gb.toFixed(1)} / {v.total_gb.toFixed(0)} GB {lang === "es" ? "libres" : "free"}
                    </span>
                  </div>
                  <div className="h-1.5 rounded-full bg-white/5 overflow-hidden">
                    <div
                      className="h-full rounded-full"
                      style={{
                        width: `${Math.min(100, v.used_percent)}%`,
                        backgroundColor: v.used_percent > 90 ? "#F43F5E" : accentColor,
                      }}
                    />
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
