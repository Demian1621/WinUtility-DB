import { useCallback, useEffect, useRef, useState } from "react";
import { AlertTriangle, Loader2, RefreshCw, ShieldCheck } from "lucide-react";
import type { ExecutionStepLog, ToastTone, UpdatesStatus } from "../types/winutility";
import {
  applyUpdateProfile,
  getUpdatesStatus,
  setWuGpuDriverBlock,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk, mixAccentInk } from "../lib/themeColor";
import { HoverTooltip } from "./HoverTooltip";

interface UpdatesViewProps {
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated: boolean, snapshotId: string | null) => void;
}

const UPDATE_PROFILES: {
  id: string;
  accent: string;
  warningKey?: string;
  warningColor?: string;
}[] = [
  { id: "recommended", accent: "#06B6D4" },
  { id: "security_no_gpu_drivers", accent: "#10B981" },
  { id: "controlled_pause_35d", accent: "#3B82F6" },
  {
    id: "extended_pause_100y",
    accent: "#F59E0B",
    warningKey: "updates_ui.pause_100y_warning",
    warningColor: "text-amber-400",
  },
  { id: "windows_default", accent: "#8B95A5" },
  {
    id: "disable_updates_tech",
    accent: "#F43F5E",
    warningKey: "updates_ui.disable_warning",
    warningColor: "text-rose-400",
  },
];

export function UpdatesView({
  dryRun,
  dict,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: UpdatesViewProps) {
  const [status, setStatus] = useState<UpdatesStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [busyGpuBlock, setBusyGpuBlock] = useState(false);
  const [busyProfileId, setBusyProfileId] = useState<string | null>(null);
  const dictRef = useRef(dict);
  dictRef.current = dict;

  const loadStatus = useCallback(() => {
    setLoading(true);
    getUpdatesStatus()
      .then(setStatus)
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setLoading(false));
  }, [onNotify]);

  useEffect(() => {
    loadStatus();
  }, [loadStatus]);

  const handleToggleGpuBlock = async () => {
    const next = !(status?.gpu_drivers_blocked ?? false);
    setBusyGpuBlock(true);
    onStartTask(tr(dict, "updates_ui.gpu_block_title"));
    try {
      const res = await setWuGpuDriverBlock(next, dryRun, true);
      onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
      if (!dryRun) loadStatus();
    } catch (err) {
      onReportLogs([{ tweak_id: "wu_gpu_driver_block", action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyGpuBlock(false);
    }
  };

  const handleApplyProfile = async (profileId: string) => {
    setBusyProfileId(profileId);
    onStartTask(tr(dict, `updates_ui.profiles.${profileId}.title`, profileId));
    try {
      const res = await applyUpdateProfile(profileId, dryRun, true);
      onReportLogs(res.logs, res.backup_created, res.snapshot?.id ?? null);
      if (!dryRun) loadStatus();
    } catch (err) {
      onReportLogs([{ tweak_id: `updates_${profileId}`, action_summary: String(err), success: false, dry_run: dryRun }], false, null);
    } finally {
      setBusyProfileId(null);
    }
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
          type="button"
          onClick={loadStatus}
          disabled={loading}
          aria-label={tr(dict, "app.refresh_probe", "Refresh")}
          className="p-2 rounded-lg border cursor-pointer hover:bg-white/5 disabled:opacity-60"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <RefreshCw className={`w-4 h-4 ${loading ? "animate-spin" : ""}`} />
        </button>
      </div>

      {loading && !status ? (
        <div className="space-y-4">
          <div className="h-20 rounded-xl border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
            {Array.from({ length: 6 }).map((_, i) => (
              <div key={i} className="h-36 rounded-xl border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
            ))}
          </div>
        </div>
      ) : (
        <>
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
              disabled={busyGpuBlock}
              onClick={() => void handleToggleGpuBlock()}
              className="px-4 py-2 rounded-xl border text-xs font-mono-tech font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
              style={{
                backgroundColor: status?.gpu_drivers_blocked ? "#10B981" : "var(--bg-inset)",
                borderColor: status?.gpu_drivers_blocked ? "#10B981" : accentColor,
                color: status?.gpu_drivers_blocked ? getContrastInk("#10B981") : "var(--accent-ink)",
              }}
            >
              {busyGpuBlock && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              {status?.gpu_drivers_blocked
                ? tr(dict, "updates_ui.gpu_block_on")
                : tr(dict, "updates_ui.gpu_block_off")}
            </button>
          </div>

          {/* 6 Update Profiles */}
          <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(260px,1fr))]">
            {UPDATE_PROFILES.map((p) => {
              const isActive = status?.active_profile === p.id;
              const isBusy = busyProfileId === p.id;
              const isPauseProfile =
                p.id === "controlled_pause_35d" || p.id === "extended_pause_100y";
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
                      {p.warningKey && (
                        <HoverTooltip content={tr(dict, p.warningKey)} tone="amber">
                          <span className={`${p.warningColor ?? "text-amber-400"} cursor-help shrink-0`}>
                            <AlertTriangle className="w-4 h-4" />
                          </span>
                        </HoverTooltip>
                      )}
                    </div>
                    <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                      {tr(dict, `updates_ui.profiles.${p.id}.desc`)}
                    </p>
                    {isActive && isPauseProfile && status?.pause_expiry && (
                      <div
                        className="inline-block text-[11px] font-mono-tech px-2 py-0.5 rounded border"
                        style={{
                          backgroundColor: `${p.accent}18`,
                          borderColor: `${p.accent}55`,
                          color: mixAccentInk(p.accent),
                        }}
                      >
                        {tr(dict, "updates_ui.paused_until")}: {status.pause_expiry.slice(0, 10)}
                      </div>
                    )}
                  </div>
                  <button
                    disabled={busyProfileId !== null}
                    onClick={() => void handleApplyProfile(p.id)}
                    className="px-3.5 py-1.5 rounded-lg border text-xs font-semibold flex items-center gap-1.5 cursor-pointer self-start disabled:opacity-60"
                    style={{
                      borderColor: p.accent,
                      color: isActive ? getContrastInk(p.accent) : mixAccentInk(p.accent),
                      backgroundColor: isActive ? p.accent : "transparent",
                    }}
                  >
                    {isBusy && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                    {isActive
                      ? tr(dict, "updates_ui.active_badge")
                      : tr(dict, "updates_ui.apply_btn")}
                  </button>
                </div>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}
