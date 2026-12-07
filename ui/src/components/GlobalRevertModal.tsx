import { useEffect } from "react";
import { AlertTriangle, CheckCircle2, History, RotateCcw, X } from "lucide-react";
import type { SessionSnapshot } from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk } from "../lib/themeColor";

interface GlobalRevertModalProps {
  open: boolean;
  busy?: boolean;
  snapshots: SessionSnapshot[];
  accentColor: string;
  dict: LocaleDict;
  onClose: () => void;
  onRevertSingle: (snapshotId: string) => void;
  onRevertAll: () => void;
  onOpenHistory: () => void;
}

export function GlobalRevertModal({
  open,
  busy = false,
  snapshots,
  accentColor,
  dict,
  onClose,
  onRevertSingle,
  onRevertAll,
  onOpenHistory,
}: GlobalRevertModalProps) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  const revertible = snapshots.filter(
    (s) => s.status === "active" || s.status === "dry_run_simulated"
  );
  const latest = revertible[0];

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-50 bg-black/65 backdrop-blur-[2px] flex items-center justify-center p-4"
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="global-revert-modal-title"
        onClick={(e) => e.stopPropagation()}
        className="max-w-2xl w-full p-6 rounded-2xl border space-y-5 shadow-2xl max-h-[88vh] flex flex-col"
        style={{
          backgroundColor: "var(--bg-panel)",
          borderColor: accentColor,
        }}
      >
        <div className="flex items-start justify-between gap-3 shrink-0">
          <div className="space-y-1">
            <div className="flex items-center gap-2">
              <RotateCcw className="w-5 h-5" style={{ color: accentColor }} />
              <h3 id="global-revert-modal-title" className="text-base font-semibold">
                {tr(dict, "modals.global_revert.title")}
              </h3>
            </div>
            <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "modals.global_revert.subtitle")}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={tr(dict, "modals.global_revert.close_btn", "Close")}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
            style={{ color: "var(--text-secondary)" }}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 shrink-0">
          <div
            className="p-3.5 rounded-xl border space-y-1"
            style={{
              backgroundColor: "var(--bg-inset)",
              borderColor: "rgba(16, 185, 129, 0.35)",
            }}
          >
            <div className="flex items-center gap-1.5 text-xs font-semibold text-emerald-400">
              <CheckCircle2 className="w-4 h-4 shrink-0" />
              <span>{tr(dict, "modals.global_revert.reversible_title")}</span>
            </div>
            <p className="text-[11px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "modals.global_revert.reversible_desc")}
            </p>
          </div>

          <div
            className="p-3.5 rounded-xl border space-y-1"
            style={{
              backgroundColor: "var(--bg-inset)",
              borderColor: "rgba(245, 158, 11, 0.35)",
            }}
          >
            <div className="flex items-center gap-1.5 text-xs font-semibold text-amber-400">
              <AlertTriangle className="w-4 h-4 shrink-0" />
              <span>{tr(dict, "modals.global_revert.non_reversible_title")}</span>
            </div>
            <p className="text-[11px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "modals.global_revert.non_reversible_desc")}
            </p>
          </div>
        </div>

        <div className="flex-1 overflow-y-auto space-y-2.5 min-h-[100px]">
          <div className="text-xs font-mono-tech uppercase" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "modals.global_revert.active_sessions_title")} ({revertible.length})
          </div>

          {revertible.length === 0 ? (
            <div
              className="p-5 rounded-xl border text-center space-y-1"
              style={{
                backgroundColor: "var(--bg-inset)",
                borderColor: "var(--border-subtle)",
              }}
            >
              <div className="text-xs font-medium">
                {tr(dict, "modals.global_revert.empty_active")}
              </div>
              <div className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "modals.global_revert.skipped_backup_reminder")}
              </div>
            </div>
          ) : (
            <div className="space-y-2">
              {revertible.map((snap) => (
                <div
                  key={snap.id}
                  className="px-3.5 py-2.5 rounded-xl border flex items-center justify-between gap-3"
                  style={{
                    backgroundColor: "var(--bg-inset)",
                    borderColor: "var(--border-subtle)",
                  }}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2 flex-wrap">
                      <span className="text-xs font-semibold truncate">{snap.label}</span>
                      <span
                        className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded"
                        style={{
                          backgroundColor: snap.dry_run
                            ? "rgba(6,182,212,0.16)"
                            : "rgba(244,63,94,0.16)",
                          color: snap.dry_run ? "var(--tone-cyan)" : "var(--tone-rose)",
                        }}
                      >
                        {snap.dry_run ? "DRY-RUN" : "LIVE"}
                      </span>
                    </div>
                    <div className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                      {new Date(snap.created_at).toLocaleString()} • {snap.tweak_ids.length} tweaks •{" "}
                      {snap.entries.length} entries
                    </div>
                  </div>
                  <button
                    disabled={busy}
                    onClick={() => {
                      onClose();
                      onRevertSingle(snap.id);
                    }}
                    className="px-3 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 shrink-0 cursor-pointer hover:bg-white/5 disabled:opacity-50 disabled:cursor-not-allowed"
                    style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                  >
                    <RotateCcw className="w-3.5 h-3.5" />
                    {tr(dict, "modals.global_revert.revert_single_btn")}
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t shrink-0" style={{ borderColor: "var(--border-subtle)" }}>
          <button
            onClick={() => {
              onClose();
              onOpenHistory();
            }}
            className="px-3 py-2 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            <History className="w-3.5 h-3.5" />
            {tr(dict, "modals.global_revert.open_history_btn")}
          </button>

          <div className="flex flex-wrap items-center gap-2">
            {latest && (
              <button
                disabled={busy}
                onClick={() => {
                  onClose();
                  onRevertSingle(latest.id);
                }}
                className="px-3.5 py-2 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5 disabled:opacity-50 disabled:cursor-not-allowed"
                style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
              >
                {tr(dict, "modals.global_revert.revert_latest_btn")}
              </button>
            )}

            {revertible.length > 1 && (
              <button
                disabled={busy}
                onClick={() => {
                  onClose();
                  onRevertAll();
                }}
                className="px-4 py-2 rounded-lg text-xs font-semibold cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed"
                style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
              >
                {tr(dict, "modals.global_revert.revert_all_btn")} ({revertible.length})
              </button>
            )}

            <button
              onClick={onClose}
              className="px-3 py-2 rounded-lg border text-xs cursor-pointer hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              {tr(dict, "modals.global_revert.close_btn")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
