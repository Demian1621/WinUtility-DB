import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  Copy,
  ShieldAlert,
  Terminal,
  X,
} from "lucide-react";
import type { EvaluatedTweak, TweakDefinition } from "../types/winutility";
import { formatActionForDisplay, tr, type LocaleDict } from "../lib/i18n";

interface InspectorDrawerProps {
  tweak: TweakDefinition | null;
  evaluated?: EvaluatedTweak;
  onClose: () => void;
  dict: LocaleDict;
  accentColor: string;
}

function ImpactBar({ label, value }: { label: string; value: number }) {
  const abs = Math.min(3, Math.abs(value));
  const negative = value < 0;
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between text-xs">
        <span style={{ color: "var(--text-secondary)" }}>{label}</span>
        <span className="font-mono-tech text-[11px]">
          {value > 0 ? `+${value}` : value}
        </span>
      </div>
      <div className="grid grid-cols-3 gap-1">
        {[1, 2, 3].map((step) => {
          const active = step <= abs;
          return (
            <div
              key={step}
              className="h-1.5 rounded-full transition-colors"
              style={{
                backgroundColor: active
                  ? negative
                    ? "#F43F5E"
                    : "#10B981"
                  : "rgba(139,149,165,0.18)",
              }}
            />
          );
        })}
      </div>
    </div>
  );
}

export function InspectorDrawer({
  tweak,
  evaluated,
  onClose,
  dict,
  accentColor,
}: InspectorDrawerProps) {
  const [techOpen, setTechOpen] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    setTechOpen(false);
    setCopied(false);
  }, [tweak?.id]);

  useEffect(() => {
    if (!tweak) return;
    const handler = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [tweak, onClose]);

  const commands = tweak ? formatActionForDisplay(tweak) : [];

  const handleCopy = () => {
    navigator.clipboard.writeText(commands.join("\n"));
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  return (
    <AnimatePresence>
      {tweak && (
        <>
          <motion.div
            key="inspector-backdrop"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={onClose}
            className="fixed inset-0 z-40 bg-black/45 backdrop-blur-[2px]"
          />
          <motion.aside
            key="inspector-panel"
            role="dialog"
            aria-modal="true"
            initial={{ x: "100%" }}
            animate={{ x: 0 }}
            exit={{ x: "100%" }}
            transition={{ type: "spring", stiffness: 380, damping: 32 }}
            className="fixed top-0 right-0 bottom-0 z-50 w-full max-w-md border-l flex flex-col shadow-2xl"
            style={{
              backgroundColor: "var(--bg-panel)",
              borderColor: "var(--border-subtle)",
            }}
          >
            <div
              className="p-5 border-b flex items-start justify-between gap-3"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <div className="space-y-1.5">
                <div className="flex items-center gap-2 flex-wrap">
                  <span
                    className="text-[11px] font-mono-tech px-2 py-0.5 rounded border"
                    style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                  >
                    {tr(dict, `${tweak.i18n_key}.risk_badge`)}
                  </span>
                  <span
                    className={`text-[11px] font-mono-tech px-2 py-0.5 rounded ${
                      tweak.reversible !== false
                        ? "bg-emerald-500/15 text-emerald-400"
                        : "bg-amber-500/15 text-amber-400"
                    }`}
                  >
                    {tweak.reversible !== false
                      ? tr(dict, "tweaks_ui.inspector.reversible_badge")
                      : tr(dict, "tweaks_ui.inspector.non_reversible_badge")}
                  </span>
                  {tweak.requires_reboot && (
                    <span className="text-[11px] font-mono-tech px-2 py-0.5 rounded bg-amber-500/15 text-amber-400">
                      {tr(dict, "tweaks_ui.badges.requires_reboot")}
                    </span>
                  )}
                </div>
                <h3 className="text-base font-semibold leading-snug">
                  {tr(dict, `${tweak.i18n_key}.title`, tweak.id)}
                </h3>
                <div className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                  ID: {tweak.id}
                </div>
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

            <div className="flex-1 overflow-y-auto p-5 space-y-5">
              {evaluated?.active_warning && (
                <div className="p-3.5 rounded-lg border border-amber-500/35 bg-amber-500/10 flex gap-2.5 text-xs text-amber-300">
                  <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" />
                  <span>{tr(dict, `${tweak.i18n_key}.tradeoffs`)}</span>
                </div>
              )}

              {evaluated?.compatibility === "blocked_by_guard" && (
                <div className="p-3.5 rounded-lg border border-emerald-500/35 bg-emerald-500/10 flex gap-2.5 text-xs text-emerald-300">
                  <ShieldAlert className="w-4 h-4 shrink-0 mt-0.5" />
                  <span>
                    {tr(
                      dict,
                      evaluated.guard_reason === "ryzen_x3d"
                        ? "dashboard.guards.ryzen_x3d"
                        : "dashboard.guards.laptop_shield"
                    )}
                  </span>
                </div>
              )}

              {/* Block 1: What does it do */}
              <section className="space-y-1.5">
                <h4 className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--accent-ink)" }}>
                  1. {tr(dict, "tweaks_ui.inspector.what_it_does")}
                </h4>
                <p className="text-sm leading-relaxed" style={{ color: "var(--text-primary)" }}>
                  {tr(dict, `${tweak.i18n_key}.simple`)}
                </p>
              </section>

              {/* Block 2: Impact meters */}
              <section
                className="p-4 rounded-xl border space-y-3"
                style={{
                  backgroundColor: "var(--bg-inset)",
                  borderColor: "var(--border-subtle)",
                }}
              >
                <h4 className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--accent-ink)" }}>
                  2. {tr(dict, "tweaks_ui.inspector.impact_meters")}
                </h4>
                <div className="grid grid-cols-2 gap-3">
                  <ImpactBar
                    label={tr(dict, "tweaks_ui.inspector.metrics.performance")}
                    value={tweak.impact.performance}
                  />
                  <ImpactBar
                    label={tr(dict, "tweaks_ui.inspector.metrics.latency")}
                    value={tweak.impact.latency}
                  />
                  <ImpactBar
                    label={tr(dict, "tweaks_ui.inspector.metrics.battery")}
                    value={tweak.impact.battery}
                  />
                  <ImpactBar
                    label={tr(dict, "tweaks_ui.inspector.metrics.privacy")}
                    value={tweak.impact.privacy}
                  />
                </div>
              </section>

              {/* Block 3: What could it affect */}
              <section className="space-y-1.5">
                <h4 className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--accent-ink)" }}>
                  3. {tr(dict, "tweaks_ui.inspector.what_it_affects")}
                </h4>
                <p className="text-sm leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, `${tweak.i18n_key}.tradeoffs`) ||
                    tr(dict, "tweaks_ui.inspector.no_tradeoffs")}
                </p>
              </section>

              {/* Block 4: Technical accordion */}
              <section
                className="rounded-xl border overflow-hidden"
                style={{
                  backgroundColor: "var(--bg-inset)",
                  borderColor: "var(--border-subtle)",
                }}
              >
                <button
                  onClick={() => setTechOpen((v) => !v)}
                  className="w-full px-4 py-3 flex items-center justify-between text-xs font-medium cursor-pointer hover:bg-white/5"
                >
                  <span className="flex items-center gap-2">
                    <Terminal className="w-3.5 h-3.5" style={{ color: accentColor }} />
                    4. {tr(dict, "tweaks_ui.inspector.technical_details")}
                  </span>
                  <ChevronDown
                    className={`w-4 h-4 transition-transform ${techOpen ? "rotate-180" : ""}`}
                  />
                </button>
                {techOpen && (
                  <div className="px-4 pb-4 pt-1 border-t space-y-2" style={{ borderColor: "var(--border-subtle)" }}>
                    <div className="flex justify-end">
                      <button
                        onClick={handleCopy}
                        className="inline-flex items-center gap-1.5 text-[11px] font-mono-tech px-2 py-1 rounded border cursor-pointer hover:bg-white/5"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        {copied ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
                        {copied
                          ? tr(dict, "tweaks_ui.inspector.copied")
                          : tr(dict, "tweaks_ui.inspector.copy")}
                      </button>
                    </div>
                    <pre className="font-mono-tech text-[11px] leading-relaxed whitespace-pre-wrap break-all select-text text-cyan-300/90">
                      {commands.join("\n")}
                    </pre>
                  </div>
                )}
              </section>
            </div>
          </motion.aside>
        </>
      )}
    </AnimatePresence>
  );
}
