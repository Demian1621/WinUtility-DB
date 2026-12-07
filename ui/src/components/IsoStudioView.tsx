import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  Copy,
  Disc,
  Download,
  FileCode2,
  FolderOpen,
  Hammer,
  Loader2,
  ShieldCheck,
} from "lucide-react";
import type {
  ExecutionStepLog,
  IsoBuildConfig,
  IsoBuildResult,
  IsoTargetOs,
  IsoToolStatus,
  IsoVerifyResult,
  ToastTone,
} from "../types/winutility";
import {
  buildCustomIso,
  getIsoToolsStatus,
  pickPath,
  previewAutounattend,
  verifyIsoSha256,
} from "../lib/tauriBridge";
import { tr, type LocaleDict } from "../lib/i18n";
import { getContrastInk } from "../lib/themeColor";

interface IsoStudioViewProps {
  lang: "es" | "en";
  dryRun: boolean;
  dict: LocaleDict;
  accentColor: string;
  onStartTask: (title: string, totalSteps?: number) => void;
  onNotify: (tone: ToastTone, title: string, detail?: string) => void;
  onReportLogs: (logs: ExecutionStepLog[]) => void;
}

export function IsoStudioView({
  lang,
  dryRun,
  dict,
  accentColor,
  onStartTask,
  onNotify,
  onReportLogs,
}: IsoStudioViewProps) {
  const [step, setStep] = useState<1 | 2 | 3 | 4>(1);
  const [tools, setTools] = useState<IsoToolStatus | null>(null);
  const [expectedHash, setExpectedHash] = useState("");
  const [verifyRes, setVerifyRes] = useState<IsoVerifyResult | null>(null);
  const [verifyErr, setVerifyErr] = useState<string | null>(null);
  const [verifying, setVerifying] = useState(false);

  const [config, setConfig] = useState<IsoBuildConfig>({
    source_iso_path: "",
    output_iso_path: "",
    target_os: "windows11",
    edition_index: 1,
    locale: lang === "es" ? "es-ES" : "en-US",
    local_username: "WinUtilityDBUser",
    bypass_tpm_secureboot_ram: true,
    bypass_ms_account: true,
    privacy_oobe: true,
    disable_windows_ai: true,
    debloat_appx: true,
    drivers_dir: null,
    custom_scripts_dir: null,
  });

  const [xmlPreview, setXmlPreview] = useState("");
  const [copied, setCopied] = useState(false);
  const [building, setBuilding] = useState(false);
  const [buildResult, setBuildResult] = useState<IsoBuildResult | null>(null);
  const [buildError, setBuildError] = useState<string | null>(null);

  useEffect(() => {
    getIsoToolsStatus().then(setTools).catch(() => {});
  }, []);

  useEffect(() => {
    const timer = setTimeout(() => {
      previewAutounattend(config).then(setXmlPreview).catch(() => {});
    }, 150);
    return () => clearTimeout(timer);
  }, [config]);

  const browseAndSet = async (
    mode: "open_file" | "save_file" | "folder",
    field: "source_iso_path" | "output_iso_path" | "drivers_dir" | "custom_scripts_dir",
    filter?: string
  ) => {
    try {
      const selected = await pickPath(mode, filter);
      if (selected) {
        setConfig((prev) => ({ ...prev, [field]: selected }));
      }
    } catch (err) {
      onNotify("error", tr(dict, "toasts.apply_err"), String(err));
    }
  };

  const handleVerifyHash = async () => {
    if (!config.source_iso_path.trim()) {
      setVerifyErr(tr(dict, "iso_studio_ui.err_select_source"));
      return;
    }
    setVerifying(true);
    setVerifyErr(null);
    onStartTask(tr(dict, "iso_studio_ui.verifying_btn"));
    try {
      const res = await verifyIsoSha256(config.source_iso_path, expectedHash);
      setVerifyRes(res);
      onReportLogs([
        {
          tweak_id: "iso_sha256",
          action_summary: `${res.path} -> SHA-256: ${res.sha256_hex}`,
          success: res.matches_expected !== false,
          dry_run: dryRun,
        },
      ]);
    } catch (e) {
      setVerifyErr(String(e));
      setVerifyRes(null);
      onReportLogs([
        {
          tweak_id: "iso_sha256",
          action_summary: String(e),
          success: false,
          dry_run: dryRun,
        },
      ]);
    } finally {
      setVerifying(false);
    }
  };

  const handleDownloadXml = () => {
    const blob = new Blob([xmlPreview], { type: "application/xml" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "autounattend.xml";
    a.click();
    URL.revokeObjectURL(url);
    onNotify("success", tr(dict, "iso_studio_ui.download_xml"));
  };

  const handleCopyXml = () => {
    navigator.clipboard.writeText(xmlPreview);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  const handleBuild = async () => {
    if (!config.source_iso_path.trim() || !config.output_iso_path.trim()) {
      setBuildError(tr(dict, "iso_studio_ui.err_missing_paths"));
      return;
    }
    setBuilding(true);
    setBuildError(null);
    onStartTask(tr(dict, "iso_studio_ui.building_btn"));
    try {
      const res = await buildCustomIso(config, dryRun);
      setBuildResult(res);
      onReportLogs(
        res.logs.map((l) => ({
          tweak_id: l.step,
          action_summary: `${l.command} — ${l.detail}`,
          success: l.success,
          dry_run: l.dry_run,
        }))
      );
    } catch (e) {
      const msg = String(e);
      setBuildError(msg);
      onReportLogs([{ tweak_id: "iso_studio", action_summary: msg, success: false, dry_run: dryRun }]);
    } finally {
      setBuilding(false);
    }
  };

  const steps: { id: 1 | 2 | 3 | 4; label: string }[] = [
    { id: 1, label: tr(dict, "iso_studio_ui.step1") },
    { id: 2, label: tr(dict, "iso_studio_ui.step2") },
    { id: 3, label: tr(dict, "iso_studio_ui.step3") },
    { id: 4, label: tr(dict, "iso_studio_ui.step4") },
  ];

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold flex items-center gap-2">
            <Disc className="w-5 h-5" style={{ color: "var(--accent-ink)" }} />
            {tr(dict, "iso_studio_ui.title")}
          </h2>
          <p className="text-xs mt-1" style={{ color: "var(--text-secondary)" }}>
            {tr(dict, "iso_studio_ui.subtitle")}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2 text-[11px] font-mono-tech">
          <span
            className="px-2.5 py-1 rounded-lg border"
            style={{
              backgroundColor: "var(--bg-panel)",
              borderColor: tools?.dism_available ? "#10B981" : "#F59E0B",
              color: tools?.dism_available ? "var(--tone-emerald)" : "var(--tone-amber)",
            }}
          >
            DISM: {tools?.dism_available ? "OK" : "MISSING"}
          </span>
          <span
            className="px-2.5 py-1 rounded-lg border"
            style={{
              backgroundColor: "var(--bg-panel)",
              borderColor: tools?.oscdimg_path ? "#10B981" : "var(--border-subtle)",
              color: tools?.oscdimg_path ? "var(--tone-emerald)" : "var(--text-secondary)",
            }}
          >
            oscdimg: {tools?.oscdimg_path ? "ADK OK" : tr(dict, "iso_studio_ui.adk_optional")}
          </span>
        </div>
      </div>

      {/* 4-Step Wizard Bar */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-2">
        {steps.map((s) => {
          const active = step === s.id;
          return (
            <button
              key={s.id}
              onClick={() => setStep(s.id)}
              className="px-3 py-2.5 rounded-xl border text-left text-xs font-medium cursor-pointer transition-colors"
              style={{
                backgroundColor: active ? "var(--bg-panel-elevated)" : "var(--bg-panel)",
                borderColor: active ? accentColor : "var(--border-subtle)",
                color: active ? "var(--text-primary)" : "var(--text-secondary)",
              }}
            >
              <span className="font-mono-tech mr-1.5" style={{ color: "var(--accent-ink)" }}>
                0{s.id}.
              </span>
              {s.label}
            </button>
          );
        })}
      </div>

      {/* Step 1: Source ISO & SHA-256 */}
      {step === 1 && (
        <div
          className="p-5 rounded-xl border space-y-4"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
        >
          <div className="flex flex-wrap gap-2">
            {(["windows10", "windows11"] as IsoTargetOs[]).map((os) => {
              const active = config.target_os === os;
              return (
                <button
                  key={os}
                  onClick={() => setConfig({ ...config, target_os: os })}
                  className="px-4 py-2 rounded-lg border text-xs font-semibold cursor-pointer"
                  style={{
                    backgroundColor: active ? `${accentColor}22` : "var(--bg-inset)",
                    borderColor: active ? accentColor : "var(--border-subtle)",
                    color: active ? "var(--accent-ink)" : "var(--text-secondary)",
                  }}
                >
                  {os === "windows10" ? "Windows 10 (22H2 / LTSC)" : "Windows 11 (23H2 / 24H2+)"}
                </button>
              );
            })}
          </div>

          <div className="grid grid-cols-1 lg:grid-cols-3 gap-3 text-xs">
            <label className="lg:col-span-2 space-y-1">
              <span style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "iso_studio_ui.source_iso")}
              </span>
              <div className="flex gap-2">
                <input
                  value={config.source_iso_path}
                  onChange={(e) => setConfig({ ...config, source_iso_path: e.target.value })}
                  placeholder="C:\ISOs\Win11_24H2_x64.iso"
                  className="flex-1 px-3 py-2 rounded-lg border font-mono-tech outline-none"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                />
                <button
                  type="button"
                  onClick={() =>
                    void browseAndSet("open_file", "source_iso_path", "ISO Images (*.iso)|*.iso|All files (*.*)|*.*")
                  }
                  className="px-3 py-2 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5 shrink-0"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <FolderOpen className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
                  {tr(dict, "iso_studio_ui.browse_btn")}
                </button>
              </div>
            </label>
            <label className="space-y-1">
              <span style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "iso_studio_ui.edition_index")}
              </span>
              <input
                type="number"
                min={1}
                max={12}
                value={config.edition_index}
                onChange={(e) => {
                  const parsed = Number.parseInt(e.target.value, 10);
                  setConfig({
                    ...config,
                    edition_index: Number.isFinite(parsed)
                      ? Math.min(12, Math.max(1, parsed))
                      : 1,
                  });
                }}
                className="w-full px-3 py-2 rounded-lg border font-mono-tech outline-none"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              />
            </label>
          </div>

          <div className="flex flex-wrap items-end gap-3 text-xs">
            <label className="flex-1 min-w-[240px] space-y-1">
              <span style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "iso_studio_ui.expected_sha256")}
              </span>
              <input
                value={expectedHash}
                onChange={(e) => setExpectedHash(e.target.value)}
                placeholder="SHA-256 (64 hex chars)"
                className="w-full px-3 py-2 rounded-lg border font-mono-tech outline-none"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              />
            </label>
            <button
              disabled={verifying}
              onClick={() => void handleVerifyHash()}
              className="px-4 py-2 rounded-lg border text-xs font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-white/5 disabled:opacity-60"
              style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
            >
              {verifying && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              {verifying ? tr(dict, "iso_studio_ui.verifying_btn") : tr(dict, "iso_studio_ui.verify_sha_btn")}
            </button>
          </div>

          {verifyRes && (
            <div
              className="p-3 rounded-xl border text-xs font-mono-tech space-y-1 select-text"
              style={{ backgroundColor: "var(--bg-inset)", borderColor: accentColor }}
            >
              <div>Size: {(verifyRes.file_size_bytes / (1024 * 1024 * 1024)).toFixed(2)} GB</div>
              <div className="break-all">SHA-256: {verifyRes.sha256_hex}</div>
              {verifyRes.matches_expected !== null && (
                <div className={verifyRes.matches_expected ? "text-emerald-400" : "text-rose-400"}>
                  {verifyRes.matches_expected ? "✓ SHA-256 MATCH" : "✗ SHA-256 MISMATCH"}
                </div>
              )}
            </div>
          )}
          {verifyErr && <div className="text-xs text-rose-400 font-mono-tech">{verifyErr}</div>}

          <div className="flex justify-end">
            <button
              onClick={() => setStep(2)}
              className="px-4 py-2 rounded-lg text-xs font-semibold cursor-pointer"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {tr(dict, "iso_studio_ui.next_btn")}
            </button>
          </div>
        </div>
      )}

      {/* Step 2: autounattend.xml Customization */}
      {step === 2 && (
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-4">
          <div
            className="p-5 rounded-xl border space-y-3"
            style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
          >
            <div className="grid grid-cols-2 gap-3 text-xs">
              <label className="space-y-1">
                <span style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, "iso_studio_ui.local_user")}
                </span>
                <input
                  value={config.local_username}
                  onChange={(e) => setConfig({ ...config, local_username: e.target.value })}
                  className="w-full px-3 py-1.5 rounded-lg border outline-none"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                />
              </label>
              <label className="space-y-1">
                <span style={{ color: "var(--text-secondary)" }}>
                  {tr(dict, "iso_studio_ui.oobe_locale")}
                </span>
                <select
                  value={config.locale}
                  onChange={(e) => setConfig({ ...config, locale: e.target.value })}
                  className="w-full px-3 py-1.5 rounded-lg border outline-none"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                >
                  <option value="es-ES">es-ES (Español)</option>
                  <option value="es-AR">es-AR (Español AR)</option>
                  <option value="es-MX">es-MX (Español MX)</option>
                  <option value="en-US">en-US (English US)</option>
                </select>
              </label>
            </div>

            {(
              [
                ["bypass_tpm_secureboot_ram", "iso_studio_ui.opt_bypass_tpm"],
                ["bypass_ms_account", "iso_studio_ui.opt_bypass_msa"],
                ["privacy_oobe", "iso_studio_ui.opt_privacy"],
                ["disable_windows_ai", "iso_studio_ui.opt_disable_ai"],
                ["debloat_appx", "iso_studio_ui.opt_debloat_appx"],
              ] as const
            ).map(([field, key]) => {
              const checked = config[field];
              return (
                <button
                  key={field}
                  type="button"
                  onClick={() => setConfig({ ...config, [field]: !checked })}
                  className="w-full px-3.5 py-2.5 rounded-xl border flex items-center gap-3 text-left cursor-pointer"
                  style={{
                    backgroundColor: "var(--bg-inset)",
                    borderColor: checked ? accentColor : "var(--border-subtle)",
                  }}
                >
                  <div
                    className="w-4 h-4 rounded border flex items-center justify-center shrink-0"
                    style={{
                      backgroundColor: checked ? accentColor : "transparent",
                      borderColor: checked ? accentColor : "var(--border-subtle)",
                    }}
                  >
                    {checked && (
                      <Check
                        className="w-3 h-3 stroke-[3]"
                        style={{ color: getContrastInk(accentColor) }}
                      />
                    )}
                  </div>
                  <span className="text-xs font-medium">{tr(dict, key)}</span>
                </button>
              );
            })}

            <div className="p-3 rounded-xl border border-emerald-500/35 bg-emerald-500/10 flex items-center gap-2 text-[11px] text-emerald-300">
              <ShieldCheck className="w-4 h-4 shrink-0" />
              <span>{tr(dict, "iso_studio_ui.webview2_protected")}</span>
            </div>

            <div className="flex flex-wrap justify-between gap-2 pt-2">
              <button
                onClick={handleDownloadXml}
                className="px-3.5 py-2 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5"
                style={{ borderColor: accentColor, color: "var(--accent-ink)" }}
              >
                <Download className="w-3.5 h-3.5" />
                {tr(dict, "iso_studio_ui.download_xml")}
              </button>
              <button
                onClick={() => setStep(3)}
                className="px-4 py-2 rounded-lg text-xs font-semibold cursor-pointer"
                style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
              >
                {tr(dict, "iso_studio_ui.next_btn")}
              </button>
            </div>
          </div>

          <div
            className="p-4 rounded-xl border flex flex-col gap-2"
            style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex items-center justify-between">
              <span className="text-xs font-mono-tech flex items-center gap-1.5" style={{ color: "var(--accent-ink)" }}>
                <FileCode2 className="w-4 h-4" />
                autounattend.xml
              </span>
              <button
                onClick={handleCopyXml}
                className="px-2.5 py-1 rounded border text-[11px] font-mono-tech flex items-center gap-1 cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <Copy className="w-3 h-3" />
                {copied ? tr(dict, "tweaks_ui.inspector.copied") : tr(dict, "tweaks_ui.inspector.copy")}
              </button>
            </div>
            <pre
              className="flex-1 p-3 rounded-lg border font-mono-tech text-[11px] overflow-auto max-h-80 select-text"
              style={{
                backgroundColor: "var(--bg-inset)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              {xmlPreview}
            </pre>
          </div>
        </div>
      )}

      {/* Step 3: Drivers & Scripts */}
      {step === 3 && (
        <div
          className="p-5 rounded-xl border space-y-4"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: "var(--border-subtle)" }}
        >
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-3 text-xs">
            <label className="space-y-1">
              <span style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "iso_studio_ui.drivers_dir")}
              </span>
              <div className="flex gap-2">
                <input
                  value={config.drivers_dir ?? ""}
                  onChange={(e) =>
                    setConfig({ ...config, drivers_dir: e.target.value || null })
                  }
                  placeholder="C:\Drivers\NVMe_LAN"
                  className="flex-1 px-3 py-2 rounded-lg border font-mono-tech outline-none"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                />
                <button
                  type="button"
                  onClick={() => void browseAndSet("folder", "drivers_dir")}
                  className="px-3 py-2 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5 shrink-0"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <FolderOpen className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
                  {tr(dict, "iso_studio_ui.browse_btn")}
                </button>
              </div>
            </label>
            <label className="space-y-1">
              <span style={{ color: "var(--text-secondary)" }}>
                {tr(dict, "iso_studio_ui.scripts_dir")}
              </span>
              <div className="flex gap-2">
                <input
                  value={config.custom_scripts_dir ?? ""}
                  onChange={(e) =>
                    setConfig({ ...config, custom_scripts_dir: e.target.value || null })
                  }
                  placeholder="C:\WinUtilityDBScripts"
                  className="flex-1 px-3 py-2 rounded-lg border font-mono-tech outline-none"
                  style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
                />
                <button
                  type="button"
                  onClick={() => void browseAndSet("folder", "custom_scripts_dir")}
                  className="px-3 py-2 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5 shrink-0"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <FolderOpen className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
                  {tr(dict, "iso_studio_ui.browse_btn")}
                </button>
              </div>
            </label>
          </div>

          <label className="block space-y-1 text-xs">
            <span style={{ color: "var(--text-secondary)" }}>
              {tr(dict, "iso_studio_ui.output_iso")}
            </span>
            <div className="flex gap-2">
              <input
                value={config.output_iso_path}
                onChange={(e) => setConfig({ ...config, output_iso_path: e.target.value })}
                placeholder="C:\ISOs\Win11_WinUtilityDB.iso"
                className="flex-1 px-3 py-2 rounded-lg border font-mono-tech outline-none"
                style={{ backgroundColor: "var(--bg-inset)", borderColor: "var(--border-subtle)" }}
              />
              <button
                type="button"
                onClick={() =>
                  void browseAndSet("save_file", "output_iso_path", "ISO Images (*.iso)|*.iso")
                }
                className="px-3 py-2 rounded-lg border text-xs flex items-center gap-1.5 cursor-pointer hover:bg-white/5 shrink-0"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <FolderOpen className="w-3.5 h-3.5" style={{ color: "var(--accent-ink)" }} />
                {tr(dict, "iso_studio_ui.browse_btn")}
              </button>
            </div>
          </label>

          <div className="flex justify-end">
            <button
              onClick={() => setStep(4)}
              className="px-4 py-2 rounded-lg text-xs font-semibold cursor-pointer"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {tr(dict, "iso_studio_ui.next_btn")}
            </button>
          </div>
        </div>
      )}

      {/* Step 4: Compile ISO */}
      {step === 4 && (
        <div
          className="p-5 rounded-xl border space-y-4"
          style={{ backgroundColor: "var(--bg-panel)", borderColor: accentColor }}
        >
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="space-y-1 text-xs font-mono-tech select-text">
              <div>SRC: {config.source_iso_path}</div>
              <div>OUT: {config.output_iso_path}</div>
            </div>
            <button
              disabled={building}
              onClick={() => void handleBuild()}
              className="px-5 py-2.5 rounded-xl text-xs font-semibold flex items-center gap-2 cursor-pointer disabled:opacity-60"
              style={{ backgroundColor: accentColor, color: getContrastInk(accentColor) }}
            >
              {building ? <Loader2 className="w-4 h-4 animate-spin" /> : <Hammer className="w-4 h-4" />}
              {building ? tr(dict, "iso_studio_ui.building_btn") : tr(dict, "iso_studio_ui.build_btn")}
            </button>
          </div>

          {buildError && <div className="text-xs text-rose-400 font-mono-tech select-text">{buildError}</div>}

          {buildResult && (
            <div
              className="p-4 rounded-xl border space-y-2 font-mono-tech text-[11px] select-text"
              style={{
                backgroundColor: "var(--bg-inset)",
                borderColor: buildResult.success ? "var(--border-subtle)" : "rgba(244, 63, 94, 0.55)",
              }}
            >
              <div
                className={`flex items-center gap-2 font-semibold ${
                  buildResult.success ? "text-emerald-400" : "text-rose-400"
                }`}
              >
                {buildResult.success ? (
                  <CheckCircle2 className="w-4 h-4 shrink-0" />
                ) : (
                  <AlertTriangle className="w-4 h-4 shrink-0" />
                )}
                <span>
                  {buildResult.success
                    ? buildResult.dry_run
                      ? "[DRY-RUN] Pipeline simulated"
                      : lang === "es"
                      ? "ISO compilada correctamente"
                      : "ISO Build Complete"
                    : lang === "es"
                    ? "Error al compilar ISO"
                    : "ISO Build Failed"}
                </span>
              </div>
              {buildResult.logs.map((l, i) => (
                <div
                  key={i}
                  className={l.success ? "" : "text-rose-400"}
                  style={{ color: l.success ? "var(--text-secondary)" : undefined }}
                >
                  {l.success ? "✓" : "✗"} [{l.step}] {l.command}
                  {l.detail ? ` — ${l.detail}` : ""}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
