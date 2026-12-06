import { useCallback, useEffect, useRef, useState } from "react";
import { CheckCircle2, Globe, Loader2, RefreshCw, RotateCcw, Shield, Zap } from "lucide-react";
import type {
  DnsPresetInfo,
  ExecutionStepLog,
  NetworkAdapterDnsInfo,
  ToastTone,
} from "../../types/winutility";
import {
  applyDnsPreset,
  listDnsPresets,
  listNetworkAdapters,
  restoreDnsBackup,
  setAdapterNagle,
} from "../../lib/tauriBridge";
import { tr, type LocaleDict } from "../../lib/i18n";

interface NetworkDnsPanelProps {
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

export function NetworkDnsPanel({
  dryRun,
  dict,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: NetworkDnsPanelProps) {
  const [adapters, setAdapters] = useState<NetworkAdapterDnsInfo[]>([]);
  const [presets, setPresets] = useState<DnsPresetInfo[]>([]);
  const [selectedGuid, setSelectedGuid] = useState<string>("");
  const [enableDoh, setEnableDoh] = useState(true);
  const [loading, setLoading] = useState(false);
  const [busyActionId, setBusyActionId] = useState<string | null>(null);
  const dictRef = useRef(dict);
  dictRef.current = dict;

  const loadNetwork = useCallback(() => {
    setLoading(true);
    Promise.all([listNetworkAdapters(), listDnsPresets()])
      .then(([adList, prList]) => {
        setAdapters(adList);
        setPresets(prList);
        setSelectedGuid((prev) =>
          adList.some((a) => a.interface_guid === prev)
            ? prev
            : (adList[0]?.interface_guid ?? "")
        );
      })
      .catch((err) => onNotify("error", tr(dictRef.current, "toasts.apply_err"), String(err)))
      .finally(() => setLoading(false));
  }, [onNotify]);

  useEffect(() => {
    loadNetwork();
  }, [loadNetwork]);

  const activeAdapter =
    adapters.find((a) => a.interface_guid === selectedGuid) ?? adapters[0] ?? null;

  const handleApplyPreset = async (preset: DnsPresetInfo) => {
    if (!activeAdapter) return;
    setBusyActionId(`dns:${preset.id}`);
    onStartTask(`${preset.name} (${activeAdapter.interface_alias})`);
    try {
      const res = await applyDnsPreset(
        activeAdapter.interface_index,
        activeAdapter.interface_guid,
        preset.id,
        enableDoh,
        dryRun
      );
      onReportLogs(
        (res.logs.length > 0 ? res.logs : [res.summary]).map((l) => ({
          tweak_id: `dns_${preset.id}`,
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        !dryRun
      );
      if (!dryRun && res.success) loadNetwork();
    } catch (err) {
      onReportLogs(
        [{ tweak_id: `dns_${preset.id}`, action_summary: String(err), success: false, dry_run: dryRun }],
        false
      );
    } finally {
      setBusyActionId(null);
    }
  };

  const handleRestoreBackup = async () => {
    if (!activeAdapter) return;
    setBusyActionId("dns:restore");
    onStartTask(tr(dict, "config_ui.network.restore_btn"));
    try {
      const res = await restoreDnsBackup(
        activeAdapter.interface_index,
        activeAdapter.interface_guid,
        dryRun
      );
      onReportLogs(
        (res.logs.length > 0 ? res.logs : [res.summary]).map((l) => ({
          tweak_id: "dns_restore",
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false
      );
      if (!dryRun && res.success) loadNetwork();
    } catch (err) {
      onReportLogs(
        [{ tweak_id: "dns_restore", action_summary: String(err), success: false, dry_run: dryRun }],
        false
      );
    } finally {
      setBusyActionId(null);
    }
  };

  const handleToggleNagle = async () => {
    if (!activeAdapter) return;
    const nextDisable = !activeAdapter.nagle_disabled;
    setBusyActionId("nagle");
    onStartTask(tr(dict, "config_ui.network.nagle_title"));
    try {
      const res = await setAdapterNagle(activeAdapter.interface_guid, nextDisable, dryRun);
      onReportLogs(
        (res.logs.length > 0 ? res.logs : [res.summary]).map((l) => ({
          tweak_id: "nagle_toggle",
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false
      );
      if (!dryRun && res.success) loadNetwork();
    } catch (err) {
      onReportLogs(
        [{ tweak_id: "nagle_toggle", action_summary: String(err), success: false, dry_run: dryRun }],
        false
      );
    } finally {
      setBusyActionId(null);
    }
  };

  return (
    <div className="space-y-4">
      <section className="panel-surface p-4 rounded-xl border space-y-4">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="text-sm font-semibold flex items-center gap-2">
              <Globe className="w-4 h-4 shrink-0" style={{ color: accentColor }} aria-hidden="true" />
              <span>{tr(dict, "config_ui.network.title")}</span>
            </div>
            <p className="text-xs mt-1 leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "config_ui.network.desc")}
            </p>
          </div>
          <button
            type="button"
            onClick={loadNetwork}
            aria-label={tr(dict, "app.refresh_probe", "Refresh")}
            className="p-2 rounded-lg border cursor-pointer transition-colors hover:bg-white/5 shrink-0"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} aria-hidden="true" />
          </button>
        </div>

        {loading && adapters.length === 0 ? (
          <div
            className="h-20 rounded-xl border skeleton-shimmer"
            style={{ borderColor: "var(--border-subtle)" }}
          />
        ) : !activeAdapter ? (
          <div
            className="p-5 rounded-xl border text-xs text-center"
            style={{
              backgroundColor: "var(--bg-base)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            {tr(dict, "config_ui.network.no_adapters")}
          </div>
        ) : (
          <>
            <div
              className="p-3.5 rounded-xl border flex flex-wrap items-center justify-between gap-3"
              style={{ backgroundColor: "var(--bg-base)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex flex-wrap items-center gap-3 min-w-0">
                <label className="text-xs flex items-center gap-2">
                  <span style={{ color: "var(--text-secondary)" }}>
                    {tr(dict, "config_ui.network.adapter_label")}:
                  </span>
                  <select
                    value={activeAdapter.interface_guid}
                    onChange={(e) => setSelectedGuid(e.target.value)}
                    className="px-2.5 py-1.5 rounded-lg border text-xs font-medium"
                    style={{
                      backgroundColor: "var(--bg-panel)",
                      borderColor: "var(--border-subtle)",
                      color: "var(--text-primary)",
                    }}
                  >
                    {adapters.map((a) => (
                      <option key={a.interface_guid} value={a.interface_guid}>
                        {a.interface_alias} ({a.interface_description})
                      </option>
                    ))}
                  </select>
                </label>

                <div className="text-xs font-mono-tech tabular-nums flex flex-wrap items-center gap-2">
                  <span style={{ color: "var(--text-secondary)" }}>
                    {tr(dict, "config_ui.network.current_dns")}:
                  </span>
                  <span
                    className="px-2 py-0.5 rounded border"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    {activeAdapter.is_dhcp_dns
                      ? `${tr(dict, "config_ui.network.dhcp_auto")}${
                          activeAdapter.current_dns_ipv4.length > 0
                            ? ` (${activeAdapter.current_dns_ipv4.join(", ")})`
                            : ""
                        }`
                      : activeAdapter.current_dns_ipv4.join(", ") ||
                        tr(dict, "config_ui.network.custom_dns")}
                  </span>
                </div>
              </div>

              {activeAdapter.has_backup && (
                <button
                  type="button"
                  disabled={busyActionId !== null}
                  onClick={() => void handleRestoreBackup()}
                  className="px-3 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer transition-colors hover:bg-white/5 disabled:opacity-55 shrink-0"
                  style={{ borderColor: accentColor, color: accentColor }}
                >
                  {busyActionId === "dns:restore" ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
                  ) : (
                    <RotateCcw className="w-3.5 h-3.5" aria-hidden="true" />
                  )}
                  {tr(dict, "config_ui.network.restore_btn")}
                </button>
              )}
            </div>

            <label className="flex items-start gap-2.5 text-xs cursor-pointer select-none">
              <input
                type="checkbox"
                checked={enableDoh}
                onChange={(e) => setEnableDoh(e.target.checked)}
                className="mt-0.5 accent-cyan-400"
              />
              <div>
                <div className="font-medium flex items-center gap-1.5">
                  <Shield className="w-3.5 h-3.5 text-emerald-400" aria-hidden="true" />
                  {tr(dict, "config_ui.network.doh_label")}
                </div>
                <div className="text-[11px] mt-0.5" style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, "config_ui.network.doh_hint")}
                </div>
              </div>
            </label>

            <div className="grid gap-3 grid-cols-[repeat(auto-fit,minmax(235px,1fr))]">
              {presets.map((preset) => {
                const isActive = activeAdapter.active_preset_id === preset.id;
                const isBusy = busyActionId === `dns:${preset.id}`;
                return (
                  <div
                    key={preset.id}
                    className="p-3.5 rounded-xl border flex flex-col justify-between gap-3 transition-colors"
                    style={{
                      backgroundColor: "var(--bg-base)",
                      borderColor: isActive ? accentColor : "var(--border-subtle)",
                    }}
                  >
                    <div className="space-y-1.5">
                      <div className="flex items-center justify-between gap-2">
                        <span className="text-xs font-semibold truncate">{preset.name}</span>
                        <span
                          className="text-[10px] font-mono-tech px-1.5 py-0.5 rounded border shrink-0"
                          style={{
                            borderColor: "var(--border-subtle)",
                            color: "var(--text-secondary)",
                          }}
                        >
                          {tr(dict, `config_ui.network.categories.${preset.category}`, preset.category)}
                        </span>
                      </div>
                      <div
                        className="text-[11px] font-mono-tech tabular-nums"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        {preset.ipv4_primary
                          ? `${preset.ipv4_primary}  •  ${preset.ipv4_secondary}`
                          : tr(dict, "config_ui.network.dhcp_auto")}
                      </div>
                    </div>

                    <div className="flex items-center justify-between gap-2">
                      {isActive ? (
                        <span className="inline-flex items-center gap-1 text-[11px] font-mono-tech text-emerald-400">
                          <CheckCircle2 className="w-3.5 h-3.5" aria-hidden="true" />
                          {tr(dict, "config_ui.network.active_preset")}
                        </span>
                      ) : (
                        <span />
                      )}
                      <button
                        type="button"
                        disabled={busyActionId !== null}
                        onClick={() => void handleApplyPreset(preset)}
                        className="px-3 py-1 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer transition-colors hover:bg-white/5 disabled:opacity-55"
                        style={{
                          borderColor: isActive ? "var(--border-subtle)" : accentColor,
                          color: isActive ? "var(--text-secondary)" : accentColor,
                        }}
                      >
                        {isBusy && <Loader2 className="w-3 h-3 animate-spin" aria-hidden="true" />}
                        {tr(dict, "config_ui.network.apply_preset")}
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </>
        )}
      </section>

      {activeAdapter && (
        <section className="panel-surface p-4 rounded-xl border flex flex-wrap items-center justify-between gap-4">
          <div className="space-y-1 min-w-0 flex-1">
            <div className="text-sm font-semibold flex items-center gap-2">
              <Zap className="w-4 h-4 text-amber-400 shrink-0" aria-hidden="true" />
              <span>{tr(dict, "config_ui.network.nagle_title")}</span>
            </div>
            <p className="text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "config_ui.network.nagle_desc")}
            </p>
            <div className="pt-1">
              <span
                className={`inline-block text-[10px] font-mono-tech px-2 py-0.5 rounded border ${
                  activeAdapter.nagle_disabled
                    ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-400"
                    : "border-white/10 bg-white/5"
                }`}
              >
                {activeAdapter.nagle_disabled
                  ? tr(dict, "config_ui.network.nagle_disabled_badge")
                  : tr(dict, "config_ui.network.nagle_default_badge")}
              </span>
            </div>
          </div>

          <button
            type="button"
            disabled={busyActionId !== null}
            onClick={() => void handleToggleNagle()}
            className="px-3.5 py-2 rounded-lg border text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition-colors hover:bg-white/5 disabled:opacity-55 shrink-0"
            style={{
              borderColor: activeAdapter.nagle_disabled ? "var(--border-subtle)" : accentColor,
              color: activeAdapter.nagle_disabled ? "var(--text-secondary)" : accentColor,
            }}
          >
            {busyActionId === "nagle" && (
              <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
            )}
            {activeAdapter.nagle_disabled
              ? tr(dict, "config_ui.network.nagle_restore_btn")
              : tr(dict, "config_ui.network.nagle_disable_btn")}
          </button>
        </section>
      )}
    </div>
  );
}
