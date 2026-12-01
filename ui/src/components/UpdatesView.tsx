import { useEffect, useState } from "react";
import { AlertTriangle, RefreshCw, ShieldCheck } from "lucide-react";
import type { ExecutionStepLog, UpdatesStatus } from "../types/winforge";
import {
  applyUpdateProfile,
  getUpdatesStatus,
  setWuGpuDriverBlock,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { HoverTooltip } from "./HoverTooltip";

interface UpdatesViewProps {
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated: boolean, snapshotId: string | null) => void;
}

const UPDATE_PROFILES = [
  { id: "recommended", accent: "#06B6D4", dangerous: false },
  { id: "security_no_gpu_drivers", accent: "#10B981", dangerous: false },
  { id: "controlled_pause_35d", accent: "#3B82F6", dangerous: false },
  { id: "windows_default", accent: "#8B95A5", dangerous: false },
  { id: "disable_updates_tech", accent: "#F43F5E", dangerous: true },
];

export function UpdatesView({
  dryRun,
  dict,
  accentColor,
  onReportLogs,
}: UpdatesViewProps) {
  const [status, setStatus] = useState<UpdatesStatus | null>(null);

  const loadStatus = () => {
    getUpdatesStatus().then(setStatus).catch(console.error);
  };

  useEffect(() => {
    loadStatus();
  }, []);

  const handleToggleGpuBlock = async () => {
    const next = !(status?.gpu_drivers_blocked ?? false);
    const res = await setWuGpuDriverBlock(next, dryRun, true);
    onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
    if (!dryRun) loadStatus();
  };

  const handleApplyProfile = async (profileId: string) => {
    const res = await applyUpdateProfile(profileId, dryRun, true);
    onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
    if (!dryRun) loadStatus();
  };

  return (
    <div className="space-y-6">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold">{tr(dict, "updates_ui.title")}</h2>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "updates_ui.subtitle")}
          </p>
        </div>
        <button
          onClick={loadStatus}
          className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <RefreshCw className="w-4 h-4" />
        </button>
      </div>

      {/* Independent GPU Driver Block Switch */}
      <div
        className="p-5 rounded-xl border flex flex-wrap items-center justify-between gap-4"
        style={{
          backgroundColor: "var(--bg-panel)",
          borderColor: status?.gpu_drivers_blocked ? "#10B981" : "var(--border-subtle)",
        }}
      >
        <div className="space-y-1 max-w-2xl">
          <div className="flex items-center gap-2 text-sm font-semibold">
            <ShieldCheck className="w-4 h-4 text-emerald-400" />
            {tr(dict, "updates_ui.gpu_block_title")}
          </div>
          <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "updates_ui.gpu_block_desc")}
          </p>
        </div>
        <button
          onClick={() => void handleToggleGpuBlock()}
          className="px-4 py-2 rounded-xl border text-xs font-mono-tech font-semibold cursor-pointer"
          style={{
            backgroundColor: status?.gpu_drivers_blocked ? "#10B981" : "var(--bg-base)",
            borderColor: status?.gpu_drivers_blocked ? "#10B981" : accentColor,
            color: status?.gpu_drivers_blocked ? "#000000" : accentColor,
          }}
        >
          {status?.gpu_drivers_blocked
            ? tr(dict, "updates_ui.gpu_block_on")
            : tr(dict, "updates_ui.gpu_block_off")}
        </button>
      </div>

      {/* 5 Update Profiles */}
      <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
        {UPDATE_PROFILES.map((p) => {
          const isActive = status?.active_profile === p.id;
          return (
            <div
              key={p.id}
              className="p-4 rounded-xl border flex flex-col justify-between gap-4"
              style={{
                backgroundColor: isActive ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                borderColor: isActive ? p.accent : "var(--border-subtle)",
              }}
            >
              <div className="space-y-1.5">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-sm font-semibold">
                    {tr(dict, `updates_ui.profiles.${p.id}.title`, p.id)}
                  </span>
                  {p.dangerous && (
                    <HoverTooltip content={tr(dict, "updates_ui.disable_warning")} tone="amber">
                      <span className="text-rose-400 cursor-help">
                        <AlertTriangle className="w-4 h-4" />
                      </span>
                    </HoverTooltip>
                  )}
                </div>
                <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, `updates_ui.profiles.${p.id}.desc`)}
                </p>
              </div>
              <button
                onClick={() => void handleApplyProfile(p.id)}
                className="px-3.5 py-1.5 rounded-lg border text-xs font-semibold cursor-pointer self-start"
                style={{
                  borderColor: p.accent,
                  color: isActive ? "#000" : p.accent,
                  backgroundColor: isActive ? p.accent : "transparent",
                }}
              >
                {isActive
                  ? tr(dict, "updates_ui.active_badge")
                  : tr(dict, "updates_ui.apply_btn")}
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
