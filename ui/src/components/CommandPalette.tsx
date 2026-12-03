import { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Search, SlidersHorizontal, Sparkles } from "lucide-react";
import type { NavSection, ProfileDefinition, TweakDefinition } from "../types/winutility";
import { tr, type LocaleDict } from "../lib/i18n";

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  tweaks: TweakDefinition[];
  profiles: ProfileDefinition[];
  onSelectTweak: (tweak: TweakDefinition) => void;
  onSelectProfile: (profileId: string) => void;
  onNavigate: (section: NavSection) => void;
  dict: LocaleDict;
  accentColor: string;
}

export function CommandPalette({
  open,
  onClose,
  tweaks,
  profiles,
  onSelectTweak,
  onSelectProfile,
  onNavigate,
  dict,
  accentColor,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");

  useEffect(() => {
    if (!open) setQuery("");
  }, [open]);

  const results = useMemo(() => {
    const q = query.trim().toLowerCase();
    const matchedProfiles = profiles
      .filter((p) => {
        const name = tr(dict, `${p.i18n_key}.name`, p.id).toLowerCase();
        return !q || name.includes(q) || p.id.includes(q);
      })
      .slice(0, 4);

    const matchedTweaks = tweaks
      .filter((t) => {
        const title = tr(dict, `${t.i18n_key}.title`, t.id).toLowerCase();
        return !q || title.includes(q) || t.id.includes(q);
      })
      .slice(0, 8);

    return { matchedProfiles, matchedTweaks };
  }, [query, profiles, tweaks, dict]);

  return (
    <AnimatePresence>
      {open && (
        <>
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            onClick={onClose}
            className="fixed inset-0 z-50 bg-black/55 backdrop-blur-xs"
          />
          <motion.div
            initial={{ opacity: 0, scale: 0.96, y: -12 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: -12 }}
            transition={{ duration: 0.15 }}
            className="fixed top-20 left-1/2 -translate-x-1/2 z-50 w-full max-w-xl rounded-2xl border shadow-2xl overflow-hidden"
            style={{
              backgroundColor: "var(--bg-panel)",
              borderColor: accentColor,
            }}
          >
            <div
              className="px-4 py-3 border-b flex items-center gap-3"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <Search className="w-4 h-4" style={{ color: accentColor }} />
              <input
                autoFocus
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={tr(dict, "app.search_placeholder")}
                className="flex-1 bg-transparent outline-none text-sm"
              />
            </div>

            <div className="max-h-96 overflow-y-auto p-2 space-y-2">
              {results.matchedProfiles.map((p) => (
                <button
                  key={p.id}
                  onClick={() => {
                    onSelectProfile(p.id);
                    onNavigate("dashboard");
                    onClose();
                  }}
                  className="w-full px-3 py-2 rounded-lg flex items-center gap-2.5 text-left text-sm hover:bg-white/5 cursor-pointer"
                >
                  <Sparkles className="w-4 h-4" style={{ color: p.accent_color }} />
                  <span>{tr(dict, `${p.i18n_key}.name`)}</span>
                </button>
              ))}
              {results.matchedTweaks.map((t) => (
                <button
                  key={t.id}
                  onClick={() => {
                    onSelectTweak(t);
                    onClose();
                  }}
                  className="w-full px-3 py-2 rounded-lg flex items-center justify-between gap-2 text-left text-sm hover:bg-white/5 cursor-pointer"
                >
                  <span className="flex items-center gap-2.5 truncate">
                    <SlidersHorizontal className="w-4 h-4 shrink-0" style={{ color: accentColor }} />
                    <span className="truncate">{tr(dict, `${t.i18n_key}.title`, t.id)}</span>
                  </span>
                  <span className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                    {t.category}
                  </span>
                </button>
              ))}
            </div>
          </motion.div>
        </>
      )}
    </AnimatePresence>
  );
}
