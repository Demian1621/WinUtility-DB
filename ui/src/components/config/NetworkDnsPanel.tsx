import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  CheckCircle2,
  Gauge,
  Globe,
  Loader2,
  RefreshCw,
  RotateCcw,
  Shield,
  Zap,
} from "lucide-react";
import type {
  DnsBenchmarkEntry,
  DnsPresetInfo,
  ExecutionStepLog,
  NetworkAdapterDnsInfo,
  NicHardwareAdapter,
  TcpStackStatus,
  ToastTone,
} from "../../types/winutility";
import {
  applyDnsPreset,
  applyNicLowLatencyPreset,
  applyTcpStackProfile,
  benchmarkDnsPresets,
  listDnsPresets,
  listNetworkAdapters,
  listNicHardwareAdapters,
  probeTcpStackStatus,
  restoreDnsBackup,
  restoreNicDefaults,
  setAdapterNagle,
} from "../../lib/tauriBridge";
import { tr, type LocaleDict } from "../../lib/i18n";
import { getContrastInk } from "../../lib/themeColor";

interface NetworkDnsPanelProps {
  dryRun: boolean;
  lang?: "es" | "en";
  dict: LocaleDict;
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[], backupCreated?: boolean) => void;
}

export function NetworkDnsPanel({
  dryRun,
  lang = "es",
  dict,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: NetworkDnsPanelProps) {
  const [adapters, setAdapters] = useState<NetworkAdapterDnsInfo[]>([]);
  const [nicHardware, setNicHardware] = useState<NicHardwareAdapter[]>([]);
  const [presets, setPresets] = useState<DnsPresetInfo[]>([]);
  const [tcpStatus, setTcpStatus] = useState<TcpStackStatus | null>(null);
  const [benchmarks, setBenchmarks] = useState<DnsBenchmarkEntry[]>([]);
  const [benchmarking, setBenchmarking] = useState(false);
  const [selectedGuid, setSelectedGuid] = useState<string>("");
  const [enableDoh, setEnableDoh] = useState(true);
  const [loading, setLoading] = useState(false);
  const [busyActionId, setBusyActionId] = useState<string | null>(null);
  const dictRef = useRef(dict);
  dictRef.current = dict;

  const loadNetwork = useCallback(() => {
    setLoading(true);
    Promise.all([listNetworkAdapters(), listDnsPresets(), probeTcpStackStatus(), listNicHardwareAdapters()])
      .then(([adList, prList, tcp, nicList]) => {
        setAdapters(adList);
        setPresets(prList);
        setTcpStatus(tcp);
        setNicHardware(nicList);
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

  const benchMap = useMemo(() => {
    const map: Record<string, DnsBenchmarkEntry> = {};
    for (const b of benchmarks) {
      map[b.preset_id] = b;
    }
    return map;
  }, [benchmarks]);

  const fastestPresetId = useMemo(() => {
    const firstReachable = benchmarks.find((b) => b.reachable && b.latency_ms !== null);
    return firstReachable?.preset_id ?? null;
  }, [benchmarks]);

  const activeAdapter =
    adapters.find((a) => a.interface_guid === selectedGuid) ?? adapters[0] ?? null;

  const handleBenchmark = async () => {
    setBenchmarking(true);
    try {
      const res = await benchmarkDnsPresets();
      setBenchmarks(res);
    } catch (err) {
      onNotify("error", tr(dict, "toasts.apply_err"), String(err));
    } finally {
      setBenchmarking(false);
    }
  };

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

  const handleTcpProfile = async (
    profile: "low_latency" | "ecn_enable" | "ecn_disable" | "windows_default"
  ) => {
    setBusyActionId(`tcp:${profile}`);
    onStartTask(tr(dict, "config_ui.network.tcp_title"));
    try {
      const res = await applyTcpStackProfile(profile, dryRun);
      onReportLogs(
        (res.logs.length > 0 ? res.logs : [res.summary]).map((l) => ({
          tweak_id: `tcp_${profile}`,
          action_summary: l,
          success: res.success,
          dry_run: res.dry_run,
        })),
        false
      );
      if (!dryRun && res.success) {
        probeTcpStackStatus().then(setTcpStatus).catch(() => {});
      }
    } catch (err) {
      onReportLogs(
        [{ tweak_id: `tcp_${profile}`, action_summary: String(err), success: false, dry_run: dryRun }],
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
              <Globe className="w-4 h-4 shrink-0" style={{ color: "var(--accent-ink)" }} aria-hidden="true" />
              <span>{tr(dict, "config_ui.network.title")}</span>
            </div>
            <p className="text-xs mt-1 leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "config_ui.network.desc")}
            </p>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              disabled={benchmarking}
              onClick={() => void handleBenchmark()}
              className="px-3 py-1.5 rounded-lg border text-xs font-medium flex items-center gap-1.5 cursor-pointer transition-colors hover:bg-white/5 disabled:opacity-55"
              style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
            >
              {benchmarking ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />
              ) : (
                <Gauge className="w-3.5 h-3.5" aria-hidden="true" />
              )}
              {benchmarking
                ? tr(dict, "config_ui.network.bench_running")
                : tr(dict, "config_ui.network.bench_btn")}
            </button>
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
              backgroundColor: "var(--bg-inset)",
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
              style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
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
                  style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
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
                className="mt-0.5"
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
                const bench = benchMap[preset.id];
                const isFastest = fastestPresetId === preset.id;
                return (
                  <div
                    key={preset.id}
                    className="p-3.5 rounded-xl border flex flex-col justify-between gap-3 transition-colors"
                    style={{
                      backgroundColor: "var(--bg-inset)",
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
                      <div className="flex items-center justify-between gap-2">
                        <div
                          className="text-[11px] font-mono-tech tabular-nums"
                          style={{ color: "var(--text-secondary)" }}
                        >
                          {preset.ipv4_primary
                            ? `${preset.ipv4_primary} • ${preset.ipv4_secondary}`
                            : tr(dict, "config_ui.network.dhcp_auto")}
                        </div>
                        {bench && (
                          <span
                            className={`text-[10px] font-mono-tech tabular-nums px-1.5 py-0.5 rounded ${
                              !bench.reachable
                                ? "bg-rose-500/15 text-rose-400"
                                : isFastest
                                ? "bg-emerald-500/15 text-emerald-400"
                                : "bg-white/5 text-slate-300"
                            }`}
                          >
                            {bench.reachable && bench.latency_ms !== null
                              ? `${bench.latency_ms} ms${
                                  isFastest ? ` · ${tr(dict, "config_ui.network.fastest_badge")}` : ""
                                }`
                              : tr(dict, "config_ui.network.unreachable")}
                          </span>
                        )}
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
                          color: isActive ? "var(--text-secondary)" : "var(--accent-ink)",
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
              color: activeAdapter.nagle_disabled ? "var(--text-secondary)" : "var(--accent-ink)",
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

      {/* Global TCP Stack (netsh int tcp) */}
      <section className="panel-surface p-4 rounded-xl border space-y-3">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0 flex-1">
            <div className="text-sm font-semibold flex items-center gap-2">
              <Activity className="w-4 h-4 shrink-0" style={{ color: "var(--accent-ink)" }} aria-hidden="true" />
              <span>{tr(dict, "config_ui.network.tcp_title")}</span>
            </div>
            <p className="text-xs mt-1 leading-relaxed" style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "config_ui.network.tcp_desc")}
            </p>
          </div>
          {tcpStatus && (
            <div className="flex flex-wrap gap-1.5 text-[10px] font-mono-tech">
              <span className="px-2 py-0.5 rounded border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                {tr(dict, "config_ui.network.tcp_rss")}:{" "}
                {tcpStatus.rss_enabled === true ? "ON" : tcpStatus.rss_enabled === false ? "OFF" : "?"}
              </span>
              <span className="px-2 py-0.5 rounded border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                {tr(dict, "config_ui.network.tcp_rsc")}:{" "}
                {tcpStatus.rsc_enabled === true ? "ON" : tcpStatus.rsc_enabled === false ? "OFF" : "?"}
              </span>
              <span className="px-2 py-0.5 rounded border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                {tr(dict, "config_ui.network.tcp_autotune")}: {tcpStatus.autotuning_level}
              </span>
              <span className="px-2 py-0.5 rounded border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                {tr(dict, "config_ui.network.tcp_ecn")}: {tcpStatus.ecn_capability}
              </span>
              <span className="px-2 py-0.5 rounded border" style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}>
                {tr(dict, "config_ui.network.tcp_timestamps")}: {tcpStatus.timestamps}
              </span>
            </div>
          )}
        </div>

        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            disabled={busyActionId !== null}
            onClick={() => void handleTcpProfile("low_latency")}
            className="px-3.5 py-1.5 rounded-lg text-xs font-semibold flex items-center gap-1.5 cursor-pointer disabled:opacity-55"
            style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
          >
            {busyActionId === "tcp:low_latency" && <Loader2 className="w-3.5 h-3.5 animate-spin" aria-hidden="true" />}
            {tr(dict, "config_ui.network.tcp_low_latency_btn")}
          </button>
          <button
            type="button"
            disabled={busyActionId !== null}
            onClick={() => void handleTcpProfile("ecn_enable")}
            className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5 disabled:opacity-55"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            {tr(dict, "config_ui.network.tcp_ecn_on_btn")}
          </button>
          <button
            type="button"
            disabled={busyActionId !== null}
            onClick={() => void handleTcpProfile("ecn_disable")}
            className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5 disabled:opacity-55"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            {tr(dict, "config_ui.network.tcp_ecn_off_btn")}
          </button>
          <button
            type="button"
            disabled={busyActionId !== null}
            onClick={() => void handleTcpProfile("windows_default")}
            className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5 disabled:opacity-55"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            {tr(dict, "config_ui.network.tcp_default_btn")}
          </button>
        </div>
      </section>

      {/* M4: NIC Hardware Low-Latency (EEE, Interrupt Moderation, Flow Control, RSS) */}
      <section className="panel-surface p-4 rounded-xl border space-y-3">
        <div>
          <div className="text-sm font-semibold flex items-center gap-2">
            <Zap className="w-4 h-4 shrink-0" style={{ color: "var(--accent-ink)" }} aria-hidden="true" />
            <span>
              {lang === "es"
                ? "Propiedades Avanzadas de Hardware NIC (Baja Latencia)"
                : "NIC Hardware Advanced Properties (Low Latency)"}
            </span>
          </div>
          <p className="text-xs mt-1 leading-relaxed" style={{ color: "var(--text-secondary)" }}>
            {lang === "es"
              ? "Desactiva Energy-Efficient Ethernet (EEE), Moderación de Interrupciones y Control de Flujo conservando RSS y respaldo de valores originales."
              : "Disables Energy-Efficient Ethernet (EEE), Interrupt Moderation and Flow Control while keeping RSS enabled with original value backup."}
          </p>
        </div>

        {nicHardware.length === 0 ? (
          <div className="text-xs font-mono-tech" style={{ color: "var(--text-secondary)" }}>
            {lang === "es"
              ? "No se detectaron adaptadores físicos activos con propiedades avanzadas consultables."
              : "No active physical NICs exposing advanced properties were detected."}
          </div>
        ) : (
          <div className="space-y-3">
            {nicHardware.map((nic) => (
              <div
                key={nic.name}
                className="p-3.5 rounded-xl border space-y-2.5"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <div className="text-xs font-semibold">
                      {nic.name} · {nic.link_speed}
                    </div>
                    <div className="text-[11px] font-mono-tech" style={{ color: "var(--text-secondary)" }}>
                      {nic.interface_description}
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <button
                      type="button"
                      disabled={busyActionId !== null}
                      onClick={async () => {
                        setBusyActionId(`nic_opt:${nic.name}`);
                        onStartTask(`Optimize NIC: ${nic.name}`, 1);
                        try {
                          const res = await applyNicLowLatencyPreset(nic.name, dryRun);
                          onReportLogs(
                            res.logs.map((l) => ({
                              tweak_id: `nic:${nic.name}`,
                              action_summary: l,
                              success: res.success,
                              dry_run: res.dry_run,
                            })),
                            false
                          );
                          if (!dryRun) loadNetwork();
                        } catch (err) {
                          onReportLogs([
                            { tweak_id: `nic:${nic.name}`, action_summary: String(err), success: false, dry_run: dryRun },
                          ]);
                        } finally {
                          setBusyActionId(null);
                        }
                      }}
                      className="px-3 py-1.5 rounded-lg text-xs font-semibold cursor-pointer disabled:opacity-55"
                      style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
                    >
                      {lang === "es" ? "Optimizar NIC" : "Optimize NIC"}
                    </button>
                    {nic.has_backup && (
                      <button
                        type="button"
                        disabled={busyActionId !== null}
                        onClick={async () => {
                          setBusyActionId(`nic_rst:${nic.name}`);
                          onStartTask(`Restore NIC: ${nic.name}`, 1);
                          try {
                            const res = await restoreNicDefaults(nic.name, dryRun);
                            onReportLogs(
                              res.logs.map((l) => ({
                                tweak_id: `nic_rst:${nic.name}`,
                                action_summary: l,
                                success: res.success,
                                dry_run: res.dry_run,
                              })),
                              false
                            );
                            if (!dryRun) loadNetwork();
                          } catch (err) {
                            onReportLogs([
                              { tweak_id: `nic_rst:${nic.name}`, action_summary: String(err), success: false, dry_run: dryRun },
                            ]);
                          } finally {
                            setBusyActionId(null);
                          }
                        }}
                        className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5 disabled:opacity-55"
                        style={{ borderColor: "var(--border-subtle)" }}
                      >
                        {lang === "es" ? "Restaurar Backup" : "Restore Backup"}
                      </button>
                    )}
                  </div>
                </div>

                {nic.properties.length > 0 && (
                  <div className="grid gap-1.5 grid-cols-[repeat(auto-fit,minmax(220px,1fr))] text-[11px] font-mono-tech">
                    {nic.properties.map((p) => (
                      <div
                        key={p.keyword}
                        className="px-2.5 py-1.5 rounded-lg border flex items-center justify-between gap-2"
                        style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
                      >
                        <span className="truncate" title={p.display_name}>{p.display_name}</span>
                        <span className={p.is_optimal ? "text-emerald-400 shrink-0" : "text-amber-400 shrink-0"}>
                          {p.display_value || p.registry_value}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
