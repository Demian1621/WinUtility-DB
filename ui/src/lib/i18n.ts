import esFallback from "@manifests/locales/es.json";
import enFallback from "@manifests/locales/en.json";
import type { TweakDefinition } from "../types/winutility";

export type LocaleDict = Record<string, unknown>;

function isPlainObject(v: unknown): v is Record<string, unknown> {
  return Boolean(v) && typeof v === "object" && !Array.isArray(v);
}

function deepMerge(base: LocaleDict, override?: LocaleDict): LocaleDict {
  if (!override) return base;
  const out: LocaleDict = { ...base };
  for (const [k, v] of Object.entries(override)) {
    if (isPlainObject(v) && isPlainObject(out[k])) {
      out[k] = deepMerge(out[k] as LocaleDict, v);
    } else if (v !== undefined) {
      out[k] = v;
    }
  }
  return out;
}

export function mergeLocaleDict(
  lang: "es" | "en",
  backendLocales?: Record<string, Record<string, unknown>>
): LocaleDict {
  const base = (lang === "es" ? esFallback : enFallback) as LocaleDict;
  return deepMerge(base, backendLocales?.[lang] as LocaleDict | undefined);
}

export function tr(dict: LocaleDict | undefined, path: string, fallback = ""): string {
  if (!dict) return fallback || path;
  const parts = path.split(".");
  let current: unknown = dict;
  for (const part of parts) {
    if (current && typeof current === "object" && part in (current as Record<string, unknown>)) {
      current = (current as Record<string, unknown>)[part];
    } else {
      return fallback || path;
    }
  }
  return typeof current === "string" ? current : fallback || path;
}

export function formatActionForDisplay(tweak: TweakDefinition): string[] {
  return tweak.actions.map((act) => {
    switch (act.type) {
      case "registry":
        return `${act.hive}\\${act.path} -> "${act.value_name || "(Default)"}" = ${JSON.stringify(act.apply_value)} (${act.value_type.toUpperCase()})`;
      case "registry_bitmask": {
        const target = act.vendor_match
          ? `HKLM\\...\\Class\\{4d36e968...}\\00xx [${act.vendor_match.toUpperCase()}]`
          : `${act.hive}\\${act.path}`;
        return `${target} -> "${act.value_name}" ${act.set_bits ? "OR" : "AND NOT"} 0x${act.mask.toString(16).toUpperCase()}`;
      }
      case "registry_gpu_class":
        return `HKLM\\...\\Class\\{4d36e968...}\\00xx [${act.vendor_match.toUpperCase()}] -> "${act.value_name}" = ${act.apply_value}`;
      case "service":
        return `Service "${act.service_name}" -> StartType = ${act.apply_startup.toUpperCase()}`;
    }
  });
}
