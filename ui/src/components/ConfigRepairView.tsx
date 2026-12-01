import { useEffect, useState } from "react";
import { ExternalLink, Flame, RefreshCw, ShieldCheck, Wrench } from "lucide-react";
import type { ExecutionStepLog, ShaderCacheTarget } from "../types/winforge";
import {
  cleanShaderCaches,
  openLegacyPanel,
  runRepair,
  scanShaderCaches,
  toggleWindowsFeature,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";

interface ConfigRepairViewProps {
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

const REPAIRS = [
  "sfc_dism",
  "network_reset",
  "wu_reset",
  "ms_store_repair",
  "winget_reinstall",
  "winsxs_cleanup",
  "registry_daily_backup",
];

const FEATURES = [
  "wsl2",
  "sandbox",
  "hyper_v",
  "netfx3",
  "directplay",
  "nfs",
  "legacy_f8_boot",
];

const LEGACY_PANELS = [
  "control",
  "sound",
  "power",
  "mouse",
  "firewall",
  "system",
  "network",
  "programs",
  "comp_mgmt",
  "dev_mgmt",
  "sys_restore",
  "task_sched",
  "services",
  "event_viewer",
];

export function ConfigRepairView({
  dryRun,
  dict,
  accentColor,
  onReportLogs,
}: ConfigRepairViewProps) {
  const [caches, setCaches] = useState<ShaderCacheTarget[]>([]);
  const [scanning, setScanning] = useState(false);

  const loadCaches = () => {
    setScanning(true);
    scanShaderCaches()
      .then(setCaches)
      .catch(() => {})
      .finally(() => setScanning(false));
  };

  useEffect(() => {
    loadCaches();
  }, []);

  const handleCleanAllShaders = async () => {
    const ids = caches.filter((c) => c.exists && c.file_count > 0).map((c) => c.id);
    const res = await cleanShaderCaches(ids, dryRun);
    onReportLogs(
      res.logs.map((l) => ({
        tweak_id: "shader_cache",
        action_summary: l,
        success: res.success,
        dry_run: res.dry_run,
      })),
      false
    );
    if (!dryRun) loadCaches();
  };

  const handleRepair = async (id: string) => {
    const res = await runRepair(id, dryRun);
    onReportLogs(
      res.logs.map((l) => ({
        tweak_id: id,
        action_summary: l,
        success: res.success,
        dry_run: res.dry_run,
      })),
      false
    );
  };

  const handleFeature = async (id: string, enable: boolean) => {
    const res = await toggleWindowsFeature(id, enable, dryRun);
    onReportLogs(
      res.logs.map((l) => ({
        tweak_id: id,
        action_summary: l,
        success: res.success,
        dry_run: res.dry_run,
      })),
      false
    );
  };

  return (
    <div className="space-y-6">
      <div>
        <h2 className="text-lg font-semibold">{tr(dict, "config_ui.title")}</h2>
        <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "config_ui.subtitle")}
        </p>
      </div>

      {/* 1-Click Repairs */}
      <section className="space-y-2.5">
        <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "config_ui.repairs_title")}
        </div>
        <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(240px,1fr))]">
          {REPAIRS.map((id) => (
            <div
              key={id}
              className="p-4 rounded-xl border flex flex-col justify-between gap-3"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
            >
              <div className="space-y-1">
                <div className="text-sm font-semibold flex items-center gap-2">
                  <Wrench className="w-3.5 h-3.5" style={{ color: accentColor }} />
                  {tr(dict, `config_ui.repairs.${id}.title`, id)}
                </div>
                <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, `config_ui.repairs.${id}.desc`)}
                </p>
              </div>
              <button
                onClick={() => void handleRepair(id)}
                className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5 self-start"
                style={{ borderColor: accentColor, color: accentColor }}
              >
                {tr(dict, "config_ui.run_btn")}
              </button>
            </div>
          ))}
        </div>
      </section>

      {/* GPU Shader Cache Cleaner */}
      <section
        className="p-4 rounded-xl border space-y-3"
        style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div className="text-sm font-semibold flex items-center gap-2">
              <Flame className="w-4 h-4 text-amber-400" />
              {tr(dict, "config_ui.shader_title")}
            </div>
            <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "config_ui.shader_desc")}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={loadCaches}
              className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <RefreshCw className={`w-3.5 h-3.5 ${scanning ? "animate-spin" : ""}`} />
            </button>
            <button
              onClick={() => void handleCleanAllShaders()}
              className="px-3.5 py-1.5 rounded-lg text-xs font-semibold text-black cursor-pointer"
              style={{ backgroundColor: accentColor }}
            >
              {tr(dict, "config_ui.clean_shaders_btn")}
            </button>
          </div>
        </div>
        <div className="grid gap-2 grid-cols-[repeat(auto-fit,minmax(230px,1fr))]">
          {caches.map((c) => (
            <div
              key={c.id}
              className="p-3 rounded-lg border text-xs space-y-1"
              style={{ backgroundColor: "var(--bg-base)", borderColor: "var(--border-subtle)" }}
            >
              <div className="font-semibold">{c.name}</div>
              <div className="font-mono-tech text-[11px]" style={{ color: "var(--text-secondary)" }}>
                {c.exists
                  ? `${(c.bytes / (1024 * 1024)).toFixed(1)} MB (${c.file_count} files)`
                  : tr(dict, "config_ui.not_present")}
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* Optional Windows Features */}
      <section className="space-y-2.5">
        <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "config_ui.features_title")}
        </div>
        <div className="grid gap-2.5 grid-cols-[repeat(auto-fit,minmax(250px,1fr))]">
          {FEATURES.map((id) => (
            <div
              key={id}
              className="px-4 py-3 rounded-xl border flex items-center justify-between gap-2"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center gap-2 text-xs font-semibold">
                <ShieldCheck className="w-3.5 h-3.5" style={{ color: accentColor }} />
                {tr(dict, `config_ui.features.${id}`, id)}
              </div>
              <div className="flex items-center gap-1.5">
                <button
                  onClick={() => void handleFeature(id, true)}
                  className="px-2.5 py-1 rounded border text-[11px] cursor-pointer hover:bg-white/5"
                  style={{ borderColor: accentColor, color: accentColor }}
                >
                  ON
                </button>
                <button
                  onClick={() => void handleFeature(id, false)}
                  className="px-2.5 py-1 rounded border text-[11px] cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                >
                  OFF
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* 14 Legacy Panels */}
      <section className="space-y-2.5">
        <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
          {tr(dict, "config_ui.legacy_panels_title")}
        </div>
        <div className="grid gap-2 grid-cols-[repeat(auto-fit,minmax(190px,1fr))]">
          {LEGACY_PANELS.map((id) => (
            <button
              key={id}
              onClick={() => void openLegacyPanel(id)}
              className="px-3.5 py-2.5 rounded-xl border text-xs font-medium flex items-center justify-between gap-2 cursor-pointer hover:bg-white/5"
              style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
            >
              <span className="truncate">{tr(dict, `config_ui.panels.${id}`, id)}</span>
              <ExternalLink className="w-3.5 h-3.5 shrink-0" style={{ color: accentColor }} />
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
