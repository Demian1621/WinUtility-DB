import { useEffect, useState } from "react";
import { AlertTriangle, Check, ChevronDown, Code2, Loader2, ShieldCheck, SkipForward, X } from "lucide-react";
import type { TweakDiffPreview } from "../types/winutility";
import { previewTweakDiff } from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk } from "../lib/themeColor";

interface ApplyBackupModalProps {
  open: boolean;
  label: string;
  tweakIds: string[];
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
  tweakIds,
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
  const [diffOpen, setDiffOpen] = useState(false);
  const [diffLoading, setDiffLoading] = useState(false);
  const [diffPreview, setDiffPreview] = useState<TweakDiffPreview | null>(null);

  useEffect(() => {
    if (open) {
      setCreateRestorePoint(true);
      setCreateBackup(true);
      setExtremeAck(false);
      setDiffOpen(false);
      setDiffPreview(null);
    }
  }, [open, label]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onCancel]);

  const handleToggleDiff = () => {
    const next = !diffOpen;
    setDiffOpen(next);
    if (next && !diffPreview && !diffLoading && tweakIds.length > 0) {
      setDiffLoading(true);
      previewTweakDiff(tweakIds)
        .then(setDiffPreview)
        .catch(() => {})
        .finally(() => setDiffLoading(false));
    }
  };

  if (!open) return null;

  const canProceed = !requiresDoubleConfirm || extremeAck;
  const anyBackup = createRestorePoint || createBackup;

  return (
    <div
      onClick={onCancel}
      className="fixed inset-0 z-50 bg-black/65 backdrop-blur-[2px] flex items-center justify-center p-4"
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="apply-backup-modal-title"
        onClick={(e) => e.stopPropagation()}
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
              <h3 id="apply-backup-modal-title" className="text-base font-semibold">
                {tr(dict, "modals.backup_apply.title")}
              </h3>
            </div>
            <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "modals.backup_apply.subtitle")}
            </p>
          </div>
          <button
            type="button"
            onClick={onCancel}
            aria-label={tr(dict, "modals.cancel", "Close")}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div
          className="px-3.5 py-2.5 rounded-xl border flex flex-wrap items-center justify-between gap-2 text-xs"
          style={{
            backgroundColor: "var(--bg-inset)",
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
                color: dryRun ? "var(--tone-cyan)" : "var(--tone-rose)",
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
              backgroundColor: "var(--bg-inset)",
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
              {createRestorePoint && (
                <Check
                  className="w-3.5 h-3.5 stroke-[3]"
                  style={{ color: getContrastInk("#10B981") }}
                />
              )}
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

          {/* Option 2: WinUtility DB Quick 1-Click Undo Backup */}
          <button
            type="button"
            onClick={() => setCreateBackup((v) => !v)}
            className="w-full p-3.5 rounded-xl border text-left flex items-start gap-3 cursor-pointer transition-colors"
            style={{
              backgroundColor: "var(--bg-inset)",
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
              {createBackup && (
                <Check
                  className="w-3.5 h-3.5 stroke-[3]"
                  style={{ color: getContrastInk(accentColor) }}
                />
              )}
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

          {/* Collapsible technical git-diff preview */}
          <div
            className="rounded-xl border overflow-hidden"
            style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
          >
            <button
              type="button"
              onClick={handleToggleDiff}
              className="w-full px-3.5 py-2 text-xs font-mono-tech flex items-center justify-between cursor-pointer hover:bg-white/5"
              style={{ color: "var(--text-secondary)" }}
            >
              <span className="flex items-center gap-2">
                <Code2 className="w-3.5 h-3.5" style={{ color: accentColor }} />
                {tr(dict, "modals.backup_apply.diff_toggle")}
                {diffPreview && (
                  <span className="text-[10px] px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300">
                    +{diffPreview.changed_count} / ={diffPreview.unchanged_count}
                  </span>
                )}
              </span>
              <ChevronDown
                className={`w-3.5 h-3.5 transition-transform ${diffOpen ? "rotate-180" : ""}`}
              />
            </button>
            {diffOpen && (
              <div
                className="border-t p-3 max-h-44 overflow-y-auto font-mono-tech text-[11px] space-y-2 select-text"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                {diffLoading ? (
                  <div className="flex items-center gap-2 text-cyan-400">
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    <span>{tr(dict, "modals.backup_apply.diff_loading")}</span>
                  </div>
                ) : !diffPreview || diffPreview.entries.filter((e) => e.will_change).length === 0 ? (
                  <div style={{ color: "var(--text-secondary)" }}>
                    {tr(dict, "modals.backup_apply.diff_empty")}
                  </div>
                ) : (
                  <>
                    {diffPreview.entries
                      .filter((e) => e.will_change)
                      .slice(0, 40)
                      .map((entry, idx) => (
                        <div key={`${entry.tweak_id}-${idx}`} className="space-y-0.5">
                          <div className="text-[10px] opacity-75 truncate">{entry.target_path}</div>
                          <div className="text-rose-400 truncate">- {entry.current_value}</div>
                          <div className="text-emerald-400 truncate">+ {entry.proposed_value}</div>
                        </div>
                      ))}
                    {diffPreview.entries.filter((e) => e.will_change).length > 40 && (
                      <div className="text-[10px] opacity-75 pt-1">
                        ... +{diffPreview.entries.filter((e) => e.will_change).length - 40}
                      </div>
                    )}
                  </>
                )}
              </div>
            )}
          </div>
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
            className="px-4 py-2 rounded-lg text-xs font-semibold cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
            style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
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
