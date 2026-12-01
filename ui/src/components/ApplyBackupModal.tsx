import { useEffect, useState } from "react";
import { AlertTriangle, Check, ShieldCheck, SkipForward, X } from "lucide-react";
import { tr, type LocaleDict } from "../lib/i18n";

interface ApplyBackupModalProps {
  open: boolean;
  label: string;
  tweakCount: number;
  requiresDoubleConfirm: boolean;
  dryRun: boolean;
  accentColor: string;
  dict: LocaleDict;
  onCancel: () => void;
  onConfirm: (opts: { createBackup: boolean; createRestorePoint: boolean }) => void;
}

export function ApplyBackupModal({
  open,
  label,
  tweakCount,
  requiresDoubleConfirm,
  dryRun,
  accentColor,
  dict,
  onCancel,
  onConfirm,
}: ApplyBackupModalProps) {
  const [createRestorePoint, setCreateRestorePoint] = useState(true);
  const [createBackup, setCreateBackup] = useState(true);
  const [extremeAck, setExtremeAck] = useState(false);

  useEffect(() => {
    if (open) {
      setCreateRestorePoint(true);
      setCreateBackup(true);
      setExtremeAck(false);
    }
  }, [open, label]);

  if (!open) return null;

  const canProceed = !requiresDoubleConfirm || extremeAck;
  const anyBackup = createRestorePoint || createBackup;

  return (
    <div className="fixed inset-0 z-50 bg-black/65 backdrop-blur-[2px] flex items-center justify-center p-4">
      <div
        className="max-w-lg w-full p-6 rounded-2xl border space-y-5 shadow-2xl"
        style={{
          backgroundColor: "var(--bg-panel)",
          borderColor: requiresDoubleConfirm ? "#F43F5E" : accentColor,
        }}
      >
        <div className="flex items-start justify-between gap-3">
          <div className="space-y-1">
            <div className="flex items-center gap-2 flex-wrap">
              <ShieldCheck className="w-5 h-5" style={{ color: accentColor }} />
              <h3 className="text-base font-semibold">
                {tr(dict, "modals.backup_apply.title")}
              </h3>
            </div>
            <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "modals.backup_apply.subtitle")}
            </p>
          </div>
          <button
            onClick={onCancel}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div
          className="px-3.5 py-2.5 rounded-xl border flex flex-wrap items-center justify-between gap-2 text-xs"
          style={{
            backgroundColor: "var(--bg-base)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <span className="font-semibold">{label}</span>
          <div className="flex items-center gap-2 shrink-0 font-mono-tech">
            <span style={{ color: "var(--text-secondary)" }}>
              {tweakCount} {tr(dict, "modals.backup_apply.tweaks_label")}
            </span>
            <span
              className="px-1.5 py-0.5 rounded text-[10px]"
              style={{
                backgroundColor: dryRun ? "rgba(6,182,212,0.16)" : "rgba(244,63,94,0.16)",
                color: dryRun ? "#22D3EE" : "#FB7185",
              }}
            >
              {dryRun ? "DRY-RUN" : "LIVE"}
            </span>
          </div>
        </div>

        {requiresDoubleConfirm && (
          <div className="p-3.5 rounded-xl border border-rose-500/45 bg-rose-500/10 space-y-2.5">
            <div className="flex items-center gap-2 text-rose-400 text-xs font-semibold">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span>{tr(dict, "modals.extreme_title")}</span>
            </div>
            <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "modals.extreme_body")}
            </p>
            <label className="flex items-start gap-2.5 text-xs cursor-pointer">
              <input
                type="checkbox"
                checked={extremeAck}
                onChange={(e) => setExtremeAck(e.target.checked)}
                className="mt-0.5 accent-rose-500"
              />
              <span>{tr(dict, "modals.backup_apply.extreme_checkbox")}</span>
            </label>
          </div>
        )}

        <div className="space-y-2.5">
          {/* Option 1: Windows System Restore Point (Recommended) */}
          <button
            type="button"
            onClick={() => setCreateRestorePoint((v) => !v)}
            className="w-full p-3.5 rounded-xl border text-left flex items-start gap-3 cursor-pointer transition-colors"
            style={{
              backgroundColor: "var(--bg-base)",
              borderColor: createRestorePoint ? "#10B981" : "var(--border-subtle)",
            }}
          >
            <div
              className="w-5 h-5 rounded-md border flex items-center justify-center shrink-0 mt-0.5"
              style={{
                backgroundColor: createRestorePoint ? "#10B981" : "transparent",
                borderColor: createRestorePoint ? "#10B981" : "var(--border-subtle)",
              }}
            >
              {createRestorePoint && <Check className="w-3.5 h-3.5 text-black stroke-[3]" />}
            </div>
            <div className="space-y-1">
              <div className="flex items-center gap-2 flex-wrap">
                <span className="text-xs font-semibold">
                  {tr(dict, "modals.backup_apply.restore_point_title")}
                </span>
                <span className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-400">
                  {tr(dict, "modals.backup_apply.recommended_badge")}
                </span>
              </div>
              <p className="text-[11px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "modals.backup_apply.restore_point_desc")}
              </p>
              {dryRun && (
                <p className="text-[11px] font-mono-tech text-cyan-400">
                  {tr(dict, "modals.backup_apply.restore_point_dry_note")}
                </p>
              )}
            </div>
          </button>

          {/* Option 2: WinForge Quick 1-Click Undo Backup */}
          <button
            type="button"
            onClick={() => setCreateBackup((v) => !v)}
            className="w-full p-3.5 rounded-xl border text-left flex items-start gap-3 cursor-pointer transition-colors"
            style={{
              backgroundColor: "var(--bg-base)",
              borderColor: createBackup ? accentColor : "var(--border-subtle)",
            }}
          >
            <div
              className="w-5 h-5 rounded-md border flex items-center justify-center shrink-0 mt-0.5"
              style={{
                backgroundColor: createBackup ? accentColor : "transparent",
                borderColor: createBackup ? accentColor : "var(--border-subtle)",
              }}
            >
              {createBackup && <Check className="w-3.5 h-3.5 text-black stroke-[3]" />}
            </div>
            <div className="space-y-0.5">
              <div className="text-xs font-semibold">
                {tr(dict, "modals.backup_apply.json_backup_title")}
              </div>
              <p className="text-[11px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "modals.backup_apply.json_backup_desc")}
              </p>
            </div>
          </button>

          {!createBackup && (
            <div className="p-3 rounded-xl border border-amber-500/40 bg-amber-500/10 flex gap-2 text-xs text-amber-300">
              <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
              <span>{tr(dict, "modals.backup_apply.skip_warning")}</span>
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-end gap-2 pt-1">
          <button
            onClick={onCancel}
            className="px-3.5 py-2 rounded-lg border text-xs cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            {tr(dict, "modals.cancel")}
          </button>

          <button
            disabled={!canProceed}
            onClick={() => onConfirm({ createBackup: false, createRestorePoint: false })}
            className="px-3.5 py-2 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            <SkipForward className="w-3.5 h-3.5" />
            {tr(dict, "modals.backup_apply.skip_btn")}
          </button>

          <button
            disabled={!canProceed}
            onClick={() => onConfirm({ createBackup, createRestorePoint })}
            className="px-4 py-2 rounded-lg text-xs font-semibold text-black cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
            style={{ backgroundColor: accentColor }}
          >
            {anyBackup
              ? tr(dict, "modals.backup_apply.confirm_with_backup")
              : tr(dict, "modals.backup_apply.confirm_without_backup")}
          </button>
        </div>
      </div>
    </div>
  );
}
