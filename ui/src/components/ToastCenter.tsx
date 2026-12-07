import { AnimatePresence, motion } from "motion/react";
import { AlertTriangle, CheckCircle2, Info, ShieldAlert, X } from "lucide-react";
import type { ToastItem, ToastTone } from "../types/winutility";

interface ToastCenterProps {
  toasts: ToastItem[];
  onDismiss: (id: string) => void;
}

const TONE_STYLES: Record<
  ToastTone,
  { border: string; iconColor: string; barColor: string; durationSec: number }
> = {
  success: {
    border: "rgba(16, 185, 129, 0.45)",
    iconColor: "var(--tone-emerald)",
    barColor: "#10B981",
    durationSec: 4.5,
  },
  info: {
    border: "rgba(6, 182, 212, 0.45)",
    iconColor: "var(--tone-cyan)",
    barColor: "#06B6D4",
    durationSec: 4.5,
  },
  warning: {
    border: "rgba(245, 158, 11, 0.5)",
    iconColor: "var(--tone-amber)",
    barColor: "#F59E0B",
    durationSec: 7.0,
  },
  error: {
    border: "rgba(244, 63, 94, 0.55)",
    iconColor: "var(--tone-rose)",
    barColor: "#F43F5E",
    durationSec: 7.0,
  },
};

function ToastIcon({ tone, color }: { tone: ToastTone; color: string }) {
  switch (tone) {
    case "success":
      return <CheckCircle2 className="w-4 h-4 shrink-0 mt-0.5" style={{ color }} />;
    case "warning":
      return <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" style={{ color }} />;
    case "error":
      return <ShieldAlert className="w-4 h-4 shrink-0 mt-0.5" style={{ color }} />;
    case "info":
      return <Info className="w-4 h-4 shrink-0 mt-0.5" style={{ color }} />;
  }
}

export function ToastCenter({ toasts, onDismiss }: ToastCenterProps) {
  return (
    <div
      role="region"
      aria-live="polite"
      aria-atomic="false"
      aria-label="Notifications"
      className="fixed top-16 right-5 z-50 w-80 max-w-[calc(100vw-2rem)] space-y-2 pointer-events-none"
    >
      <AnimatePresence initial={false}>
        {toasts.map((toast) => {
          const style = TONE_STYLES[toast.tone];
          return (
            <motion.div
              key={toast.id}
              layout
              initial={{ opacity: 0, x: 40, scale: 0.96 }}
              animate={{ opacity: 1, x: 0, scale: 1 }}
              exit={{ opacity: 0, x: 40, scale: 0.96 }}
              transition={{ type: "spring", stiffness: 380, damping: 28 }}
              className="pointer-events-auto rounded-xl border shadow-2xl overflow-hidden"
              style={{
                backgroundColor: "var(--bg-popover)",
                borderColor: style.border,
              }}
            >
              <div className="p-3 flex items-start gap-2.5">
                <ToastIcon tone={toast.tone} color={style.iconColor} />
                <div className="flex-1 min-w-0 space-y-0.5">
                  <div className="text-xs font-semibold leading-snug">{toast.title}</div>
                  {toast.detail && (
                    <div
                      className="text-[11px] font-mono-tech break-words leading-snug"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      {toast.detail}
                    </div>
                  )}
                </div>
                <button
                  type="button"
                  onClick={() => onDismiss(toast.id)}
                  aria-label="Close"
                  className="p-1 rounded-md hover:bg-white/10 cursor-pointer shrink-0"
                  style={{ color: "var(--text-secondary)" }}
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
              <div className="h-0.5 w-full bg-white/5 overflow-hidden">
                <motion.div
                  initial={{ scaleX: 1 }}
                  animate={{ scaleX: 0 }}
                  transition={{ duration: style.durationSec, ease: "linear" }}
                  style={{
                    transformOrigin: "left",
                    backgroundColor: style.barColor,
                  }}
                  className="h-full w-full"
                />
              </div>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
}
