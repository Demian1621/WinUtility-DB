import { useRef, useState } from "react";
import { ChevronDown, Download, RotateCcw, Upload } from "lucide-react";
import type { SessionSnapshot } from "../types/winforge";
import { tr, type LocaleDict } from "../lib/i18n";

interface RollbackViewProps {
  snapshots: SessionSnapshot[];
  backupDir: string;
  onRollback: (snapshotId: string) => void;
  onExport: () => void;
  onImport: (rawJson: string) => void;
  dict: LocaleDict;
  accentColor: string;
}

export function RollbackView({
  snapshots,
  backupDir,
  onRollback,
  onExport,
  onImport,
  dict,
  accentColor,
}: RollbackViewProps) {
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement | null>(null);

  const handleFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    onImport(text);
    e.target.value = "";
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold">{tr(dict, "rollback_ui.title")}</h2>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "rollback_ui.subtitle")}
          </p>
          <div className="text-[11px] font-mono-tech mt-1" style={{ color: "var(--text-secondary)" }}>
            {backupDir}
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={onExport}
            className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <Download className="w-3.5 h-3.5" style={{ color: accentColor }} />
            {tr(dict, "rollback_ui.export_btn")}
          </button>
          <button
            onClick={() => fileRef.current?.click()}
            className="px-3 py-1.5 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <Upload className="w-3.5 h-3.5" style={{ color: accentColor }} />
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
                          color: canRevert ? accentColor : "var(--text-secondary)",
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
                      onClick={() => setExpandedId(isOpen ? null : snap.id)}
                      className="p-2 rounded-lg border cursor-pointer hover:bg-white/5"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <ChevronDown
                        className={`w-4 h-4 transition-transform ${isOpen ? "rotate-180" : ""}`}
                      />
                    </button>
                    {canRevert && (
                      <button
                        onClick={() => onRollback(snap.id)}
                        className="px-3.5 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
                        style={{ borderColor: accentColor, color: accentColor }}
                      >
                        <RotateCcw className="w-3.5 h-3.5" />
                        {tr(dict, "rollback_ui.revert_btn")}
                      </button>
                    )}
                  </div>
                </div>

                {isOpen && (
                  <div
                    className="p-4 border-t space-y-1.5 font-mono-tech text-[11px] max-h-60 overflow-y-auto"
                    style={{
                      backgroundColor: "var(--bg-base)",
                      borderColor: "var(--border-subtle)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    {snap.entries.map((entry, idx) => (
                      <div key={idx}>
                        {entry.entry_type === "registry"
                          ? `${entry.hive}\\${entry.path}\\${entry.value_name}: ${JSON.stringify(
                              entry.previous_value
                            )} -> ${JSON.stringify(entry.new_value)}`
                          : `Service ${entry.service_name}: ${entry.previous_startup} -> ${entry.new_startup}`}
                      </div>
                    ))}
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
