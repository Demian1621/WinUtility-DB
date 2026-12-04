import { useMemo, useState } from "react";
import { Check, ChevronDown, ChevronUp, Plus, ShieldCheck } from "lucide-react";
import type { AppEntry, AppPack, PackTierKey } from "../../types/winutility";
import { tr, type LocaleDict } from "../../lib/i18n";

interface PackCardProps {
  pack: AppPack;
  tier: PackTierKey;
  appsById: Record<string, AppEntry>;
  selectedIds: string[];
  installedIds: string[];
  lang: "es" | "en";
  dict: LocaleDict;
  accentColor: string;
  onTogglePack: (ids: string[], allSelected: boolean) => void;
  onToggleSingleApp?: (appId: string) => void;
}

function MiniAppIcon({ app, accentColor }: { app?: AppEntry; accentColor: string }) {
  const [failed, setFailed] = useState(false);
  const name = app?.name ?? "?";
  const initials = name
    .replace(/[^A-Za-z0-9 ]+/g, " ")
    .trim()
    .split(/\s+/)
    .slice(0, 2)
    .map((w) => w[0] ?? "")
    .join("")
    .toUpperCase();

  return (
    <div
      title={name}
      className="w-6 h-6 rounded-md border flex items-center justify-center shrink-0 overflow-hidden"
      style={{
        backgroundColor: "var(--bg-base)",
        borderColor: "var(--border-subtle)",
      }}
    >
      {app?.icon && !failed ? (
        <img
          src={`/app-icons/${app.icon}`}
          alt={name}
          loading="lazy"
          decoding="async"
          onError={() => setFailed(true)}
          className="w-4 h-4 object-contain"
        />
      ) : (
        <span className="text-[9px] font-mono-tech font-bold" style={{ color: accentColor }}>
          {initials || "A"}
        </span>
      )}
    </div>
  );
}

export function PackCard({
  pack,
  tier,
  appsById,
  selectedIds,
  installedIds,
  lang,
  dict,
  accentColor,
  onTogglePack,
  onToggleSingleApp,
}: PackCardProps) {
  const [expanded, setExpanded] = useState(false);

  const activeIds = useMemo(() => {
    if (pack.tiers) return pack.tiers[tier];
    return pack.app_ids;
  }, [pack, tier]);

  const installedSet = useMemo(() => new Set(installedIds), [installedIds]);
  const selectedSet = useMemo(() => new Set(selectedIds), [selectedIds]);

  const selectedCount = useMemo(
    () => activeIds.filter((id) => selectedSet.has(id)).length,
    [activeIds, selectedSet]
  );

  const allSelected = useMemo(
    () => activeIds.length > 0 && selectedCount === activeIds.length,
    [activeIds, selectedCount]
  );

  const badgeText = lang === "es" ? pack.badge_es : pack.badge_en;
  const previewApps = activeIds.slice(0, 7);
  const remainingCount = Math.max(0, activeIds.length - previewApps.length);

  return (
    <div
      className="p-4 rounded-xl border flex flex-col justify-between gap-3 transition-colors"
      style={{
        backgroundColor: allSelected ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
        borderColor: allSelected ? accentColor : "var(--border-subtle)",
      }}
    >
      <div className="space-y-2.5">
        <div className="flex items-start justify-between gap-2">
          <div className="text-sm font-semibold leading-snug">
            {lang === "es" ? pack.name_es : pack.name_en}
          </div>
          {badgeText && (
            <span
              className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded border shrink-0"
              style={{
                borderColor: "var(--border-subtle)",
                color: accentColor,
                backgroundColor: `${accentColor}12`,
              }}
            >
              {badgeText}
            </span>
          )}
        </div>

        <p
          className="text-xs leading-relaxed line-clamp-2"
          style={{ color: "var(--text-secondary)" }}
        >
          {lang === "es" ? pack.description_es : pack.description_en}
        </p>

        <div className="flex items-center gap-1.5 flex-wrap pt-0.5">
          {previewApps.map((id) => (
            <MiniAppIcon key={id} app={appsById[id]} accentColor={accentColor} />
          ))}
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            className="h-6 px-2 rounded-md border text-[10px] font-mono-tech inline-flex items-center gap-1 cursor-pointer hover:bg-white/5"
            style={{
              backgroundColor: "var(--bg-base)",
              borderColor: "var(--border-subtle)",
              color: expanded ? accentColor : "var(--text-secondary)",
            }}
          >
            {remainingCount > 0 ? `+${remainingCount}` : tr(dict, "app_hub_ui.preview_apps", "Ver")}
            {expanded ? (
              <ChevronUp className="w-3 h-3" />
            ) : (
              <ChevronDown className="w-3 h-3" />
            )}
          </button>
        </div>

        {expanded && (
          <div
            className="flex flex-wrap gap-1.5 pt-2 border-t"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            {activeIds.map((id) => {
              const app = appsById[id];
              const isInst = installedSet.has(id);
              const isSel = selectedSet.has(id);
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => onToggleSingleApp?.(id)}
                  className="text-[10px] font-mono-tech px-2 py-0.5 rounded border inline-flex items-center gap-1 cursor-pointer transition-colors hover:bg-white/5"
                  style={{
                    borderColor: isSel
                      ? accentColor
                      : isInst
                      ? "rgba(16, 185, 129, 0.4)"
                      : "var(--border-subtle)",
                    backgroundColor: isSel
                      ? `${accentColor}1A`
                      : isInst
                      ? "rgba(16, 185, 129, 0.12)"
                      : "var(--bg-base)",
                    color: isSel
                      ? accentColor
                      : isInst
                      ? "#34D399"
                      : "var(--text-secondary)",
                  }}
                >
                  {isSel && <Check className="w-2.5 h-2.5 shrink-0 stroke-[3]" />}
                  {!isSel && isInst && <ShieldCheck className="w-2.5 h-2.5 shrink-0" />}
                  <span>{app?.name ?? id}</span>
                </button>
              );
            })}
          </div>
        )}
      </div>

      <div
        className="flex items-center justify-between gap-2 pt-2 border-t"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <span className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
          {selectedCount > 0 ? `${selectedCount}/${activeIds.length}` : `${activeIds.length}`} apps
        </span>

        <button
          type="button"
          onClick={() => onTogglePack(activeIds, allSelected)}
          className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer inline-flex items-center gap-1.5 transition-colors hover:bg-white/5"
          style={{
            backgroundColor: allSelected ? accentColor : "transparent",
            borderColor: accentColor,
            color: allSelected ? "#000000" : accentColor,
            fontWeight: allSelected ? 600 : 500,
          }}
        >
          {allSelected ? <Check className="w-3.5 h-3.5 stroke-[3]" /> : <Plus className="w-3.5 h-3.5" />}
          <span>
            {allSelected
              ? tr(dict, "app_hub_ui.pack_queued_btn", "En cola")
              : tr(dict, "app_hub_ui.pack_select_btn", "Seleccionar")}
          </span>
        </button>
      </div>
    </div>
  );
}
