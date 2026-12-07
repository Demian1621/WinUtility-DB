import { useCallback, useEffect, useRef, useState } from "react";
import {
  ChevronDown,
  Download,
  ExternalLink,
  Loader2,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Upload,
} from "lucide-react";
import type { SessionSnapshot, SystemRestorePoint, ToastTone } from "../types/winutility";
import {
  createRestorePoint,
  listRestorePoints,
  openLegacyPanel,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk } from "../lib/themeColor";

interface RollbackViewProps {
  snapshots: SessionSnapshot[];
  backupDir: string;
  dryRun: boolean;
  onRollback: (snapshotId: string) => void | Promise<void>;
  onExport: () => void;
  onImport: (rawJson: string) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  dict: LocaleDict;
  accentColor: string;
}

function formatRegSnapVal(
  v: { kind: string; data: unknown } | null,
  emptyLabel: string
): string {
  if (v === null || v === undefined) return emptyLabel;
  if (typeof v.data === "number" || typeof v.data === "string" || typeof v.data === "boolean") {
    return String(v.data);
  }
  return JSON.stringify(v.data ?? v);
}

export function RollbackView({
  snapshots,
  backupDir,
  dryRun,
  onRollback,
  onExport,
  onImport,
  onNotify,
  dict,
  accentColor,
}: RollbackViewProps) {
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [revertingId, setRevertingId] = useState<string | null>(null);
  const [restorePoints, setRestorePoints] = useState<SystemRestorePoint[]>([]);
  const [loadingRp, setLoadingRp] = useState(true);
  const [rpLabel, setRpLabel] = useState("Manual Checkpoint");
  const [creatingRp, setCreatingRp] = useState(false);
  const fileRef = useRef<HTMLInputElement | null>(null);

  const loadRestorePoints = useCallback(() => {
    setLoadingRp(true);
    listRestorePoints()
      .then(setRestorePoints)
      .catch(() => setRestorePoints([]))
      .finally(() => setLoadingRp(false));
  }, []);

  useEffect(() => {
    loadRestorePoints();
  }, [loadRestorePoints]);

  const handleCreateRestorePoint = async () => {
    setCreatingRp(true);
    try {
      const res = await createRestorePoint(rpLabel, dryRun);
      onNotify(
        res.success ? (dryRun ? "info" : "success") : "warning",
        res.summary,
        res.logs[0]
      );
      if (!dryRun && res.success) loadRestorePoints();
    } catch (err) {
      onNotify("error", tr(dict, "toasts.apply_err"), String(err));
    } finally {
      setCreatingRp(false);
    }
  };

  const handleOpenRstrui = async () => {
    try {
      await openLegacyPanel("sys_restore");
    } catch (err) {
      onNotify("error", tr(dict, "toasts.apply_err"), String(err));
    }
  };

  const handleFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    onImport(text);
    e.target.value = "";
  };

  const handleRevert = async (snapshotId: string) => {
    setRevertingId(snapshotId);
    try {
      await onRollback(snapshotId);
    } finally {
      setRevertingId(null);
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold">{tr(dict, "rollback_ui.title")}</h2>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "rollback_ui.subtitle")}
          </p>
          <div className="text-[11px] font-mono-tech mt-1 select-text" style={{ color: "var(--text-secondary)" }}>
            {backupDir}
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={onExport}
            className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <Download className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
            {tr(dict, "rollback_ui.export_btn")}
          </button>
          <button
            onClick={() => fileRef.current?.click()}
            className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <Upload className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
            {tr(dict, "rollback_ui.import_btn")}
          </button>
          <input
            ref={fileRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={handleFile}
          />
        </div>
      </div>

      {/* Windows System Restore Points Manager */}
      <section
        className="p-4 rounded-xl border space-y-3"
        style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="text-sm font-semibold flex items-center gap-2">
              <ShieldCheck className="w-4 h-4 text-emerald-400" />
              {tr(dict, "rollback_ui.restore_points_title")}
            </div>
            <p className="text-xs mt-0.5" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "rollback_ui.restore_points_desc")}
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={loadRestorePoints}
              aria-label={tr(dict, "app.refresh_probe", "Refresh")}
              className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <RefreshCw className={`w-3.5 h-3.5 ${loadingRp ? "animate-spin" : ""}`} />
            </button>
            <button
              onClick={() => void handleOpenRstrui()}
              className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <ExternalLink className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
              {tr(dict, "rollback_ui.open_rstrui_btn")}
            </button>
          </div>
        </div>

        <div className="flex flex-wrap gap-2">
          <input
            value={rpLabel}
            onChange={(e) => setRpLabel(e.target.value)}
            placeholder={tr(dict, "rollback_ui.restore_points_placeholder")}
            className="flex-1 min-w-[200px] px-3 py-1.5 rounded-lg border text-xs outline-none"
            style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
          />
          <button
            disabled={creatingRp}
            onClick={() => void handleCreateRestorePoint()}
            className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-60"
            style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
          >
            {creatingRp && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
            {creatingRp ? tr(dict, "rollback_ui.creating_rp_btn") : tr(dict, "rollback_ui.create_rp_btn")}
          </button>
        </div>

        {loadingRp ? (
          <div className="h-12 rounded-lg border skeleton-shimmer" style={{ borderColor: "var(--border-subtle)" }} />
        ) : restorePoints.length === 0 ? (
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "rollback_ui.rp_empty")}
          </div>
        ) : (
          <div className="space-y-1 max-h-36 overflow-y-auto text-xs font-mono-tech">
            {restorePoints.slice(0, 8).map((rp) => (
              <div
                key={rp.sequence_number}
                className="px-3 py-1.5 rounded-lg border flex items-center justify-between gap-3"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              >
                <span className="truncate">#{rp.sequence_number} · {rp.description}</span>
                <span className="shrink-0" style={{ color: "var(--text-secondary)" }}>{rp.creation_time}</span>
              </div>
            ))}
          </div>
        )}
      </section>

      {snapshots.length === 0 ? (
        <div
          className="p-8 rounded-xl border text-center text-sm"
          style={{
            backgroundColor: "var(--bg-panel)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          {tr(dict, "rollback_ui.empty")}
        </div>
      ) : (
        <div className="space-y-3">
          {snapshots.map((snap) => {
            const isOpen = expandedId === snap.id;
            const canRevert =
              snap.status === "active" || snap.status === "dry_run_simulated";
            const statusText =
              snap.status === "active"
                ? tr(dict, "rollback_ui.active_badge")
                : snap.status === "reverted"
                ? tr(dict, "rollback_ui.reverted_badge")
                : snap.status === "dry_run_simulated"
                ? tr(dict, "rollback_ui.dry_run_badge")
                : tr(dict, "rollback_ui.dry_run_reverted_badge");

            return (
              <div
                key={snap.id}
                className="rounded-xl border overflow-hidden"
                style={{
                  backgroundColor: "var(--bg-panel)",
                  borderColor: "var(--border-subtle)",
                }}
              >
                <div className="p-4 flex flex-wrap items-center justify-between gap-3">
                  <div className="space-y-1">
                    <div className="flex items-center gap-2">
                      <span className="font-semibold text-sm">{snap.label}</span>
                      <span
                        className="text-[11px] font-mono-tech px-2 py-0.5 rounded"
                        style={{
                          backgroundColor: canRevert
                            ? `${accentColor}22`
                            : "rgba(139,149,165,0.16)",
                          color: canRevert ? "var(--accent-ink)" : "var(--text-secondary)",
                        }}
                      >
                        {statusText}
                      </span>
                    </div>
                    <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                      {new Date(snap.created_at).toLocaleString()} • {snap.tweak_ids.length} tweaks •{" "}
                      {snap.entries.length} entries
                    </div>
                  </div>

                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => setExpandedId(isOpen ? null : snap.id)}
                      aria-label={snap.label}
                      aria-expanded={isOpen}
                      className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <ChevronDown
                        className={`w-4 h-4 transition-transform ${isOpen ? "rotate-180" : ""}`}
                      />
                    </button>
                    {canRevert && (
                      <button
                        disabled={revertingId !== null}
                        onClick={() => void handleRevert(snap.id)}
                        className="px-3.5 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-60"
                        style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
                      >
                        {revertingId === snap.id ? (
                          <Loader2 className="w-3.5 h-3.5 animate-spin" />
                        ) : (
                          <RotateCcw className="w-3.5 h-3.5" />
                        )}
                        {revertingId === snap.id
                          ? tr(dict, "rollback_ui.reverting_btn")
                          : tr(dict, "rollback_ui.revert_btn")}
                      </button>
                    )}
                  </div>
                </div>

                {isOpen && (
                  <div
                    className="p-4 border-t space-y-2 font-mono-tech text-[11px] max-h-64 overflow-y-auto select-text"
                    style={{
                      backgroundColor: "var(--bg-inset)",
                      borderColor: "var(--border-subtle)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    {snap.entries.map((entry, idx) => {
                      const deletedText = tr(dict, "rollback_ui.deleted_label", "Deleted");
                      const prevStr =
                        entry.entry_type === "registry"
                          ? formatRegSnapVal(entry.previous_value, `∅ ${deletedText}`)
                          : entry.previous_startup ?? "∅";
                      const nextStr =
                        entry.entry_type === "registry"
                          ? formatRegSnapVal(entry.new_value, `∅ ${deletedText}`)
                          : entry.new_startup;
                      const keyLabel =
                        entry.entry_type === "registry"
                          ? `${entry.hive}\\${entry.path}\\${entry.value_name}`
                          : `Service ${entry.service_name}`;
                      return (
                        <div
                          key={idx}
                          className="p-2 rounded-lg border flex flex-col gap-1"
                          style={{
                            backgroundColor: "var(--bg-panel)",
                            borderColor: "var(--border-subtle)",
                          }}
                        >
                          <div className="truncate" style={{ color: "var(--text-primary)" }} title={keyLabel}>
                            {keyLabel}
                          </div>
                          <div className="flex flex-wrap items-center gap-1.5 text-[10px]">
                            <span className="px-1.5 py-0.5 rounded bg-amber-500/10 text-amber-400 border border-amber-500/25">
                              {prevStr}
                            </span>
                            <span>→</span>
                            <span className="px-1.5 py-0.5 rounded bg-emerald-500/10 text-emerald-400 border border-emerald-500/25">
                              {nextStr}
                            </span>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
