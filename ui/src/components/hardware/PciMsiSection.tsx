import { FolderOpen, Info, Loader2, ShieldAlert } from "lucide-react";
import type { GpuPreferenceEntry, PciMsiDevice, ToastTone } from "../../types/winutility";
import { pickPath } from "../../lib/tauriBridge";
import { tr, type LocaleDict } from "../../lib/i18n";
import { HoverTooltip } from "../HoverTooltip";
import { getContrastInk, mixAccentInk } from "../../lib/themeColor";

interface PciMsiSectionProps {
  gpuAccent: string;
  exeInput: string;
  onChangeExeInput: (val: string) => void;
  prefMode: number;
  onChangePrefMode: (val: number) => void;
  busyGpuPref: boolean;
  onSaveGpuPref: () => void;
  gpuPrefs: GpuPreferenceEntry[];
  loadingMsi: boolean;
  msiDevices: PciMsiDevice[];
  busyMsiPath: string | null;
  onToggleMsi: (dev: PciMsiDevice) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  dict: LocaleDict;
}

export function PciMsiSection({
  gpuAccent,
  exeInput,
  onChangeExeInput,
  prefMode,
  onChangePrefMode,
  busyGpuPref,
  onSaveGpuPref,
  gpuPrefs,
  loadingMsi,
  msiDevices,
  busyMsiPath,
  onToggleMsi,
  onNotify,
  dict,
}: PciMsiSectionProps) {
  return (
    <>
      <div
        className="p-4 rounded-xl border space-y-3"
        style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center justify-between">
          <div className="text-sm font-semibold">{tr(dict, "hardware_ui.hybrid_gpu_title")}</div>
          <HoverTooltip content={tr(dict, "hardware_ui.hybrid_gpu_tip")} tone="cyan">
            <span className="cursor-help" style={{ color: "var(--text-secondary)" }}>
              <Info className="w-4 h-4" />
            </span>
          </HoverTooltip>
        </div>
        <div className="flex flex-wrap gap-2">
          <div className="flex-1 min-w-[200px] flex gap-1.5">
            <input
              value={exeInput}
              onChange={(e) => onChangeExeInput(e.target.value)}
              placeholder="C:\Program Files\...\app.exe"
              className="flex-1 min-w-0 px-3 py-1.5 rounded-lg border text-xs font-mono-tech outline-none"
              style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
            />
            <button
              type="button"
              onClick={() => {
                pickPath("open_file", "Applications (*.exe)|*.exe|All files (*.*)|*.*")
                  .then((p) => {
                    if (p) onChangeExeInput(p);
                  })
                  .catch((err) => onNotify("error", tr(dict, "toasts.apply_err"), String(err)));
              }}
              className="px-2.5 py-1.5 rounded-lg border text-xs flex items-center gap-1 cursor-pointer hover:bg-white/5 shrink-0"
              style={{ borderColor: "var(--border-subtle)" }}
              title={tr(dict, "iso_studio_ui.browse_btn")}
              aria-label={tr(dict, "iso_studio_ui.browse_btn")}
            >
              <FolderOpen className="w-3.5 h-3.5" style={{ color: mixAccentInk(gpuAccent) }} />
            </button>
          </div>
          <select
            value={prefMode}
            onChange={(e) => onChangePrefMode(Number(e.target.value))}
            className="px-3 py-1.5 rounded-lg border text-xs outline-none"
            style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
          >
            <option value={1}>{tr(dict, "hardware_ui.pref_igpu")}</option>
            <option value={2}>{tr(dict, "hardware_ui.pref_dgpu")}</option>
          </select>
          <button
            disabled={busyGpuPref || !exeInput.trim()}
            onClick={onSaveGpuPref}
            className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
            style={{ backgroundColor: gpuAccent, color: getContrastInk(gpuAccent) }}
          >
            {busyGpuPref && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
            {tr(dict, "hardware_ui.save_pref")}
          </button>
        </div>
        {gpuPrefs.length > 0 && (
          <div className="text-[11px] font-mono-tech space-y-1 max-h-28 overflow-y-auto" style={{ color: "var(--text-secondary)" }}>
            {gpuPrefs.slice(0, 8).map((g) => (
              <div key={g.exe_path} className="flex justify-between gap-2">
                <span className="truncate">{g.exe_path}</span>
                <span className="uppercase shrink-0">{g.mode}</span>
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <h3 className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "hardware_ui.msi_title")}
          </h3>
          <HoverTooltip content={tr(dict, "hardware_ui.msi_tip")} tone="amber">
            <span className="text-xs flex items-center gap-1 cursor-help text-amber-400">
              <ShieldAlert className="w-3.5 h-3.5" />
            </span>
          </HoverTooltip>
        </div>
        {loadingMsi ? (
          <div className="space-y-1.5">
            {Array.from({ length: 4 }).map((_, idx) => (
              <div
                key={idx}
                className="h-12 rounded-xl border skeleton-shimmer"
                style={{ borderColor: "var(--border-subtle)" }}
              />
            ))}
          </div>
        ) : (
          <div className="space-y-1.5 max-h-64 overflow-y-auto pr-1">
            {msiDevices.map((dev) => (
              <div
                key={dev.reg_path}
                className="px-4 py-2.5 rounded-xl border flex items-center justify-between gap-3"
                style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
              >
                <div className="min-w-0">
                  <div className="text-xs font-semibold truncate">{dev.name}</div>
                  <div className="text-[10px] font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
                    {dev.kind}
                  </div>
                </div>
                <button
                  disabled={busyMsiPath === dev.reg_path}
                  onClick={() => onToggleMsi(dev)}
                  className="px-3 py-1 rounded-lg border text-[11px] font-mono-tech flex items-center gap-1.5 cursor-pointer shrink-0 disabled:opacity-60"
                  style={{
                    borderColor: dev.msi_supported ? "#10B981" : "var(--border-subtle)",
                    color: dev.msi_supported ? "var(--tone-emerald)" : "var(--text-secondary)",
                    backgroundColor: dev.msi_supported ? "rgba(16,185,129,0.12)" : "var(--bg-inset)",
                  }}
                >
                  {busyMsiPath === dev.reg_path && <Loader2 className="w-3 h-3 animate-spin" />}
                  {dev.msi_supported ? "MSI: ON" : "MSI: OFF"}
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </>
  );
}
