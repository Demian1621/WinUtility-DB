import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { AlertTriangle, ArrowUpRight, CheckCircle2, ChevronUp, Loader2, RotateCcw, Terminal, X } from "lucide-react";
import type { DockBackupMode, ExecutionStepLog, NavSection } from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";

interface ActionDockProps {
  visible: boolean;
  running: boolean;
  dryRun: boolean;
  backupMode: DockBackupMode;
  lang: "es" | "en";
  lastSnapshotId: string | null;
  taskTitle?: string | null;
  progressCurrent?: number;
  progressTotal?: number;
  currentItemLabel?: string;
  sourceSection?: NavSection | null;
  activeSection?: NavSection;
  onJumpToSection?: (section: NavSection) => void;
  expanded?: boolean;
  onToggleExpanded?: () => void;
  hasErrors?: boolean;
  logs: ExecutionStepLog[];
  onUndoLast: (snapshotId: string) => void;
  onClose: () => void;
  dict: LocaleDict;
  accentColor: string;
}

export function ActionDock({
  visible,
  running,
  dryRun,
  backupMode,
  lang,
  lastSnapshotId,
  taskTitle,
  progressCurrent = 0,
  progressTotal = 0,
  currentItemLabel,
  sourceSection,
  activeSection,
  onJumpToSection,
  expanded: controlledExpanded,
  onToggleExpanded,
  hasErrors = false,
  logs,
  onUndoLast,
  onClose,
  dict,
  accentColor,
}: ActionDockProps) {
  const [internalExpanded, setInternalExpanded] = useState(false);
  const expanded = controlledExpanded ?? internalExpanded;
  const toggleExpanded = onToggleExpanded ?? (() => setInternalExpanded((v) => !v));
  const logEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (expanded && logEndRef.current) {
      logEndRef.current.scrollIntoView({ behavior: "smooth", block: "end" });
    }
  }, [expanded, logs.length]);

  const hasDeterminate = running && progressTotal > 0;
  const pct = hasDeterminate
    ? Math.min(100, Math.max(0, Math.round((progressCurrent / progressTotal) * 100)))
    : 0;
  const showDeterminateFill = hasDeterminate && progressCurrent > 0;
  const okCount = logs.filter((l) => l.success).length;
  const failCount = logs.length - okCount;

  return (
    <AnimatePresence>
      {visible && (
        <motion.div
          initial={{ y: 90, opacity: 0 }}
          animate={{ y: 0, opacity: 1 }}
          exit={{ y: 90, opacity: 0 }}
          transition={{ type: "spring", stiffness: 360, damping: 30 }}
          className="fixed bottom-4 left-64 right-6 z-30 rounded-xl border shadow-2xl overflow-hidden"
          style={{
            backgroundColor: "var(--bg-popover)",
            borderColor: !running && hasErrors ? "#F43F5E" : accentColor,
          }}
        >
          {running && (
            <div className="h-1.5 w-full bg-white/10 overflow-hidden">
              {showDeterminateFill ? (
                <div
                  className="h-full transition-all duration-300 ease-out"
                  style={{ width: `${pct}%`, backgroundColor: accentColor }}
                />
              ) : (
                <div
                  className="h-full progress-indeterminate-bar"
                  style={{ backgroundColor: accentColor }}
                />
              )}
            </div>
          )}
          <div className="px-4 py-3 flex flex-wrap items-center justify-between gap-3">
            <div
              role="status"
              aria-live="polite"
              className="flex items-center gap-2.5 text-sm font-medium min-w-0 flex-1"
            >
              {running ? (
                <Loader2 className="w-4 h-4 animate-spin shrink-0" style={{ color: accentColor }} />
              ) : hasErrors ? (
                <AlertTriangle className="w-4 h-4 text-rose-400 shrink-0" />
              ) : dryRun ? (
                <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
              ) : backupMode === "skipped" ? (
                <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
              ) : (
                <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
              )}
              <span className="truncate">
                {running
                  ? taskTitle || tr(dict, "dock.running")
                  : hasErrors
                  ? tr(dict, "dock.done_with_errors")
                  : dryRun
                  ? tr(dict, "dock.done_dry")
                  : backupMode === "skipped"
                  ? tr(dict, "dock.done_no_backup")
                  : backupMode === "snapshot"
                  ? tr(dict, "dock.done_live")
                  : tr(
                      dict,
                      "dock.done_direct",
                      lang === "es" ? "Operación completada" : "Operation completed"
                    )}
              </span>
              {hasDeterminate && (
                <span
                  className="text-[11px] font-mono-tech px-2 py-0.5 rounded shrink-0"
                  style={{ backgroundColor: `${accentColor}20`, color: "var(--accent-ink)" }}
                >
                  {progressCurrent}/{progressTotal} · {pct}%
                </span>
              )}
              {running && currentItemLabel && (
                <span
                  className="text-xs font-mono-tech truncate hidden sm:inline"
                  style={{ color: "var(--text-secondary)" }}
                >
                  — {currentItemLabel}
                </span>
              )}
              <span className="font-mono-tech text-xs shrink-0" style={{ color: "var(--text-secondary)" }}>
                {!running && logs.length > 0 && hasErrors
                  ? `(${okCount} OK · ${failCount} ${lang === "es" ? "errores" : "errors"})`
                  : `(${logs.length})`}
              </span>
            </div>

            <div className="flex items-center gap-2 shrink-0">
              {running && sourceSection && activeSection && sourceSection !== activeSection && onJumpToSection && (
                <button
                  onClick={() => onJumpToSection(sourceSection)}
                  className="px-2.5 py-1 rounded-md border text-xs font-medium flex items-center gap-1 cursor-pointer hover:bg-white/5"
                  style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                >
                  <span>{tr(dict, "dock.view_running_module")}</span>
                  <ArrowUpRight className="w-3.5 h-3.5" />
                </button>
              )}
              {!running && lastSnapshotId && (
                <button
                  onClick={() => onUndoLast(lastSnapshotId)}
                  className="px-2.5 py-1 rounded-md border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
                  style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                  {tr(dict, "dock.undo_now")}
                </button>
              )}
              <button
                onClick={toggleExpanded}
                className="px-2.5 py-1 rounded-md border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <Terminal className="w-3.5 h-3.5" />
                {tr(dict, "dock.toggle_logs")}
                <ChevronUp
                  className={`w-3.5 h-3.5 transition-transform ${expanded ? "rotate-180" : ""}`}
                />
              </button>
              {!running && (
                <button
                  type="button"
                  onClick={onClose}
                  aria-label={tr(dict, "modals.global_revert.close_btn", "Close")}
                  className="p-1 rounded-md hover:bg-white/10 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              )}
            </div>
          </div>

          {expanded && (
            <div
              className="p-3 border-t max-h-52 overflow-y-auto font-mono-tech text-[11px] space-y-1 select-text"
              style={{
                backgroundColor: "var(--bg-inset)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              {logs.length === 0 && running ? (
                <div className="flex items-center gap-2 text-xs py-1" style={{ color: "var(--accent-ink)" }}>
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  <span>{currentItemLabel || taskTitle || tr(dict, "dock.waiting_first_step")}</span>
                </div>
              ) : (
                logs.map((l, idx) => (
                  <div key={idx} className="whitespace-pre-wrap break-words leading-relaxed">
                    <span className={l.success ? "text-emerald-400" : "text-rose-400"}>
                      {l.success ? "✓" : "✗"}
                    </span>{" "}
                    [{l.tweak_id}] {l.action_summary}
                  </div>
                ))
              )}
              <div ref={logEndRef} />
            </div>
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
