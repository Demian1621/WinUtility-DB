import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { AlertTriangle, CheckCircle2, ChevronUp, Loader2, RotateCcw, Terminal, X } from "lucide-react";
import type { ExecutionStepLog } from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";

interface ActionDockProps {
  visible: boolean;
  running: boolean;
  dryRun: boolean;
  backupCreated: boolean;
  lastSnapshotId: string | null;
  taskTitle?: string | null;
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
  backupCreated,
  lastSnapshotId,
  taskTitle,
  hasErrors = false,
  logs,
  onUndoLast,
  onClose,
  dict,
  accentColor,
}: ActionDockProps) {
  const [expanded, setExpanded] = useState(false);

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
            backgroundColor: "var(--bg-panel-elevated)",
            borderColor: !running && hasErrors ? "#F43F5E" : accentColor,
          }}
        >
          {running && (
            <div className="h-1 w-full bg-white/5 overflow-hidden">
              <div
                className="h-full progress-indeterminate-bar"
                style={{ backgroundColor: accentColor }}
              />
            </div>
          )}
          <div className="px-4 py-3 flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2.5 text-sm font-medium min-w-0">
              {running ? (
                <Loader2 className="w-4 h-4 animate-spin shrink-0" style={{ color: accentColor }} />
              ) : hasErrors ? (
                <AlertTriangle className="w-4 h-4 text-rose-400 shrink-0" />
              ) : !backupCreated ? (
                <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
              ) : (
                <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
              )}
              <span className="truncate">
                {running
                  ? taskTitle || tr(dict, "dock.running")
                  : hasErrors
                  ? tr(dict, "dock.done_with_errors")
                  : !backupCreated
                  ? tr(dict, "dock.done_no_backup")
                  : dryRun
                  ? tr(dict, "dock.done_dry")
                  : tr(dict, "dock.done_live")}
              </span>
              <span className="font-mono-tech text-xs shrink-0" style={{ color: "var(--text-secondary)" }}>
                ({logs.length})
              </span>
            </div>

            <div className="flex items-center gap-2 shrink-0">
              {!running && lastSnapshotId && (
                <button
                  onClick={() => onUndoLast(lastSnapshotId)}
                  className="px-2.5 py-1 rounded-md border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
                  style={{ borderColor: accentColor, color: accentColor }}
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                  {tr(dict, "dock.undo_now")}
                </button>
              )}
              <button
                onClick={() => setExpanded((v) => !v)}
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
                  onClick={onClose}
                  className="p-1 rounded-md hover:bg-white/10 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              )}
            </div>
          </div>

          {expanded && (
            <div
              className="p-3 border-t max-h-52 overflow-y-auto font-mono-tech text-[11px] space-y-1"
              style={{
                backgroundColor: "var(--bg-base)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              {logs.map((l, idx) => (
                <div key={idx} className="truncate">
                  <span className={l.success ? "text-emerald-400" : "text-rose-400"}>
                    {l.success ? "✓" : "✗"}
                  </span>{" "}
                  [{l.tweak_id}] {l.action_summary}
                </div>
              ))}
            </div>
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
}
