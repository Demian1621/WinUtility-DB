import { invoke } from "@tauri-apps/api/core";
import type {
  AppHubCatalog,
  ApplyResult,
  BatchRollbackResult,
  BootstrapPayload,
  ExportedConfig,
  GpuPreferenceEntry,
  IsoBuildConfig,
  IsoBuildResult,
  IsoToolStatus,
  IsoVerifyResult,
  MaintenanceActionResult,
  MpoState,
  PackageActionKind,
  PackageExecutionResult,
  PackageManagerKind,
  PciMsiDevice,
  ProfilePreview,
  RollbackResult,
  SessionSnapshot,
  ShaderCacheTarget,
  UpdatesStatus,
} from "../types/winforge";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

function assertTauri(): void {
  if (!isTauriRuntime()) {
    throw new Error(
      "WinForge UI must run inside the Tauri desktop window to access native Windows APIs."
    );
  }
}

export async function fetchBootstrap(): Promise<BootstrapPayload> {
  assertTauri();
  return invoke<BootstrapPayload>("get_app_bootstrap");
}

export async function refreshSystemProbe(): Promise<BootstrapPayload> {
  assertTauri();
  return invoke<BootstrapPayload>("refresh_system_profile");
}

export async function previewProfile(profileId: string): Promise<ProfilePreview> {
  assertTauri();
  return invoke<ProfilePreview>("preview_profile_cmd", { profileId });
}

export async function applyTweaks(
  tweakIds: string[],
  sessionLabel: string,
  dryRun: boolean,
  createBackup = true,
  createRestorePoint = false
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("apply_tweaks_cmd", {
    tweakIds,
    sessionLabel,
    dryRun,
    createBackup,
    createRestorePoint,
  });
}

export async function listSnapshots(): Promise<SessionSnapshot[]> {
  assertTauri();
  return invoke<SessionSnapshot[]>("list_snapshots_cmd");
}

export async function rollbackSnapshot(snapshotId: string): Promise<RollbackResult> {
  assertTauri();
  return invoke<RollbackResult>("rollback_snapshot_cmd", { snapshotId });
}

export async function rollbackAllActive(
  dryRunOnly?: boolean
): Promise<BatchRollbackResult> {
  assertTauri();
  return invoke<BatchRollbackResult>("rollback_all_active_cmd", {
    dryRunOnly: dryRunOnly ?? null,
  });
}

export async function exportConfig(
  profileId: string | null,
  tweakIds: string[]
): Promise<string> {
  assertTauri();
  return invoke<string>("export_config_cmd", { profileId, tweakIds });
}

export async function importConfig(rawJson: string): Promise<ExportedConfig> {
  assertTauri();
  return invoke<ExportedConfig>("import_config_cmd", { rawJson });
}

export async function getAppHubCatalog(): Promise<AppHubCatalog> {
  assertTauri();
  return invoke<AppHubCatalog>("get_app_hub_catalog_cmd");
}

export async function detectInstalledApps(): Promise<string[]> {
  assertTauri();
  return invoke<string[]>("detect_installed_apps_cmd");
}

export async function runPackageAction(
  appIds: string[],
  manager: PackageManagerKind,
  action: PackageActionKind,
  dryRun: boolean
): Promise<PackageExecutionResult> {
  assertTauri();
  return invoke<PackageExecutionResult>("run_package_action_cmd", {
    appIds,
    manager,
    action,
    dryRun,
  });
}

export async function getPciMsiDevices(): Promise<PciMsiDevice[]> {
  assertTauri();
  return invoke<PciMsiDevice[]>("get_pci_msi_devices_cmd");
}

export async function setMpoMode(
  target: MpoState,
  dryRun: boolean,
  createBackup = true
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("set_mpo_mode_cmd", {
    target,
    dryRun,
    createBackup,
  });
}

export async function setCpuBoostMode(
  acMode: number,
  dcMode: number,
  dryRun: boolean,
  createBackup = true
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("set_cpu_boost_mode_cmd", {
    acMode,
    dcMode,
    dryRun,
    createBackup,
  });
}

export async function setPciMsiMode(
  regPath: string,
  enabled: boolean,
  dryRun: boolean,
  createBackup = true
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("set_pci_msi_mode_cmd", {
    regPath,
    enabled,
    dryRun,
    createBackup,
  });
}

export async function listGpuPreferences(): Promise<GpuPreferenceEntry[]> {
  assertTauri();
  return invoke<GpuPreferenceEntry[]>("list_gpu_preferences_cmd");
}

export async function setGpuPreference(
  exePath: string,
  preference: number,
  dryRun: boolean,
  createBackup = true
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("set_gpu_preference_cmd", {
    exePath,
    preference,
    dryRun,
    createBackup,
  });
}

export async function scanShaderCaches(): Promise<ShaderCacheTarget[]> {
  assertTauri();
  return invoke<ShaderCacheTarget[]>("scan_shader_caches_cmd");
}

export async function cleanShaderCaches(
  targetIds: string[],
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("clean_shader_caches_cmd", {
    targetIds,
    dryRun,
  });
}

export async function runRepair(
  repairId: string,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("run_repair_cmd", {
    repairId,
    dryRun,
  });
}

export async function toggleWindowsFeature(
  featureId: string,
  enable: boolean,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("toggle_windows_feature_cmd", {
    featureId,
    enable,
    dryRun,
  });
}

export async function openLegacyPanel(panelId: string): Promise<void> {
  assertTauri();
  return invoke<void>("open_legacy_panel_cmd", { panelId });
}

export async function getUpdatesStatus(): Promise<UpdatesStatus> {
  assertTauri();
  return invoke<UpdatesStatus>("get_updates_status_cmd");
}

export async function applyUpdateProfile(
  profileId: string,
  dryRun: boolean,
  createBackup = true
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("apply_update_profile_cmd", {
    profileId,
    dryRun,
    createBackup,
  });
}

export async function setWuGpuDriverBlock(
  block: boolean,
  dryRun: boolean,
  createBackup = true
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("set_wu_gpu_driver_block_cmd", {
    block,
    dryRun,
    createBackup,
  });
}

export async function getIsoToolsStatus(): Promise<IsoToolStatus> {
  assertTauri();
  return invoke<IsoToolStatus>("get_iso_tools_status_cmd");
}

export async function verifyIsoSha256(
  isoPath: string,
  expectedSha256?: string
): Promise<IsoVerifyResult> {
  assertTauri();
  return invoke<IsoVerifyResult>("verify_iso_sha256_cmd", {
    isoPath,
    expectedSha256: expectedSha256?.trim() ? expectedSha256.trim() : null,
  });
}

export async function previewAutounattend(config: IsoBuildConfig): Promise<string> {
  assertTauri();
  return invoke<string>("preview_autounattend_cmd", { config });
}

export async function exportAutounattend(
  config: IsoBuildConfig,
  outputPath: string
): Promise<string> {
  assertTauri();
  return invoke<string>("export_autounattend_cmd", { config, outputPath });
}

export async function buildCustomIso(
  config: IsoBuildConfig,
  dryRun: boolean
): Promise<IsoBuildResult> {
  assertTauri();
  return invoke<IsoBuildResult>("build_custom_iso_cmd", { config, dryRun });
}
