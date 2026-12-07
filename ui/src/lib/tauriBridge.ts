import { invoke } from "@tauri-apps/api/core";
import type {
  AppHubCatalog,
  ApplyResult,
  AppxScanResult,
  AutoSwitchConfig,
  BatchRollbackResult,
  BcdTimerStatus,
  BootstrapPayload,
  CleanupExecutionReport,
  CleanupExecutionStep,
  CleanupProfilePreset,
  CleanupScanResult,
  DisplayAudioReport,
  DisplayTimeoutStatus,
  DnsBenchmarkEntry,
  DnsPresetInfo,
  ExportedConfig,
  GpoPolicyEntry,
  GpuPreferenceEntry,
  HealthMetricSnapshot,
  HeavyFoldersReport,
  HostsBlockerStatus,
  IsoBuildConfig,
  IsoBuildResult,
  IsoToolStatus,
  IsoVerifyResult,
  LiveTelemetrySnapshot,
  MaintenanceActionResult,
  ManagedServiceEntry,
  ManagedTaskEntry,
  MpoState,
  NetworkAdapterDnsInfo,
  NicHardwareAdapter,
  OrphansServicingResult,
  OutdatedPackageEntry,
  PackageActionKind,
  PackageExecutionResult,
  PackageManagerKind,
  PciMsiDevice,
  PowerApplyOptions,
  PowerApplyResult,
  PowerEngineStatus,
  PowerRollbackResult,
  ProcessEntry,
  ProfilePreview,
  RestorableCoreApp,
  RollbackResult,
  ServicingActionResult,
  SessionSnapshot,
  ShaderCacheTarget,
  SsdTrimStatus,
  StartupItem,
  StorageHealthReport,
  SvcHostSplitStatus,
  SystemRestorePoint,
  TcpStackStatus,
  TweakDiffPreview,
  UpdatesStatus,
  WalRecoveryResult,
  WindowsFeatureState,
} from "../types/winutility";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export const EXPECTED_BACKEND_API_VERSION = 6;

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

function assertTauri(): void {
  if (!isTauriRuntime()) {
    throw new Error(
      "WinUtility DB UI must run inside the Tauri desktop window to access native Windows APIs."
    );
  }
}

export async function relaunchAsAdmin(): Promise<void> {
  assertTauri();
  return invoke<void>("relaunch_as_admin_cmd");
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

export async function recoverPendingWal(): Promise<WalRecoveryResult | null> {
  assertTauri();
  return invoke<WalRecoveryResult | null>("recover_pending_wal_cmd");
}

export async function dismissPendingWal(): Promise<void> {
  assertTauri();
  return invoke<void>("dismiss_pending_wal_cmd");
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

export async function getCpuBoostModes(): Promise<[number, number]> {
  assertTauri();
  return invoke<[number, number]>("get_cpu_boost_modes_cmd");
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

export async function probeWindowsFeatures(): Promise<WindowsFeatureState[]> {
  assertTauri();
  return invoke<WindowsFeatureState[]>("probe_windows_features_cmd");
}

export async function listRestorePoints(): Promise<SystemRestorePoint[]> {
  assertTauri();
  return invoke<SystemRestorePoint[]>("list_restore_points_cmd");
}

export async function createRestorePoint(
  label: string,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("create_restore_point_cmd", { label, dryRun });
}

export async function pickPath(
  mode: "open_file" | "save_file" | "folder",
  filter?: string
): Promise<string | null> {
  assertTauri();
  return invoke<string | null>("pick_path_cmd", {
    mode,
    filter: filter ?? null,
  });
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

export async function cleanupScan(): Promise<CleanupScanResult> {
  assertTauri();
  return invoke<CleanupScanResult>("cleanup_scan_cmd");
}

export async function cleanupExecute(
  targetIds: string[],
  dryRun: boolean,
  scheduleLockedOnReboot = false
): Promise<CleanupExecutionReport> {
  assertTauri();
  return invoke<CleanupExecutionReport>("cleanup_execute_cmd", {
    targetIds,
    dryRun,
    scheduleLockedOnReboot,
  });
}

export async function cleanupScanAppx(): Promise<AppxScanResult> {
  assertTauri();
  return invoke<AppxScanResult>("cleanup_scan_appx_cmd");
}

export async function cleanupRemoveAppx(
  packageIds: string[],
  allowOneDriveWithFiles: boolean,
  dryRun: boolean
): Promise<CleanupExecutionReport> {
  assertTauri();
  return invoke<CleanupExecutionReport>("cleanup_remove_appx_cmd", {
    packageIds,
    allowOnedriveWithFiles: allowOneDriveWithFiles,
    dryRun,
  });
}

export async function cleanupScanOrphans(): Promise<OrphansServicingResult> {
  assertTauri();
  return invoke<OrphansServicingResult>("cleanup_scan_orphans_cmd");
}

export async function cleanupOrphanAction(
  folderPath: string,
  action: "open" | "recycle",
  dryRun: boolean
): Promise<ServicingActionResult> {
  assertTauri();
  return invoke<ServicingActionResult>("cleanup_orphan_action_cmd", {
    folderPath,
    action,
    dryRun,
  });
}

export async function cleanupServicing(
  actionId: string,
  confirmDestructive: boolean,
  dryRun: boolean
): Promise<ServicingActionResult> {
  assertTauri();
  return invoke<ServicingActionResult>("cleanup_servicing_cmd", {
    actionId,
    confirmDestructive,
    dryRun,
  });
}

export async function cleanupGetProfilePreset(
  profileId: string
): Promise<CleanupProfilePreset> {
  assertTauri();
  return invoke<CleanupProfilePreset>("cleanup_get_profile_preset_cmd", {
    profileId,
  });
}

export async function powerGetStatus(): Promise<PowerEngineStatus> {
  assertTauri();
  return invoke<PowerEngineStatus>("power_get_status_cmd");
}

export async function powerApplyPlan(
  planId: string,
  options: PowerApplyOptions
): Promise<PowerApplyResult> {
  assertTauri();
  return invoke<PowerApplyResult>("power_apply_plan_cmd", {
    planId,
    options,
  });
}

export async function powerRollback(dryRun: boolean): Promise<PowerRollbackResult> {
  assertTauri();
  return invoke<PowerRollbackResult>("power_rollback_cmd", { dryRun });
}

export async function powerCleanupOrphans(dryRun: boolean): Promise<string[]> {
  assertTauri();
  return invoke<string[]>("power_cleanup_orphans_cmd", { dryRun });
}

export async function powerSetAutoSwitch(
  config: AutoSwitchConfig
): Promise<AutoSwitchConfig> {
  assertTauri();
  return invoke<AutoSwitchConfig>("power_set_auto_switch_cmd", { config });
}

export async function previewTweakDiff(tweakIds: string[]): Promise<TweakDiffPreview> {
  assertTauri();
  return invoke<TweakDiffPreview>("preview_tweak_diff_cmd", { tweakIds });
}

export async function probeSsdTrim(): Promise<SsdTrimStatus> {
  assertTauri();
  return invoke<SsdTrimStatus>("probe_ssd_trim_cmd");
}

export async function probeBcdTimer(): Promise<BcdTimerStatus> {
  assertTauri();
  return invoke<BcdTimerStatus>("probe_bcd_timer_cmd");
}

export async function listDefenderExclusions(): Promise<string[]> {
  assertTauri();
  return invoke<string[]>("list_defender_exclusions_cmd");
}

export async function manageDefenderExclusion(
  folder: string,
  add: boolean,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("manage_defender_exclusion_cmd", {
    folder,
    add,
    dryRun,
  });
}

export async function getSvchostSplitStatus(): Promise<SvcHostSplitStatus> {
  assertTauri();
  return invoke<SvcHostSplitStatus>("get_svchost_split_status_cmd");
}

export async function setSvchostSplit(
  mergeForRam: boolean,
  dryRun: boolean,
  createBackup = true
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("set_svchost_split_cmd", {
    mergeForRam,
    dryRun,
    createBackup,
  });
}

export async function getDisplayTimeout(): Promise<DisplayTimeoutStatus> {
  assertTauri();
  return invoke<DisplayTimeoutStatus>("get_display_timeout_cmd");
}

export async function applyOledTimeoutGuardrail(
  timeoutSecs: number,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("apply_oled_timeout_guardrail_cmd", {
    timeoutSecs,
    dryRun,
  });
}

export async function setAmdUlpsTask(
  enable: boolean,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("set_amd_ulps_task_cmd", {
    enable,
    dryRun,
  });
}

export async function listStartupItems(): Promise<StartupItem[]> {
  assertTauri();
  return invoke<StartupItem[]>("list_startup_items_cmd");
}

export async function toggleStartupItem(
  scope: string,
  name: string,
  enable: boolean,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("toggle_startup_item_cmd", {
    scope,
    name,
    enable,
    dryRun,
  });
}

export async function listNetworkAdapters(): Promise<NetworkAdapterDnsInfo[]> {
  assertTauri();
  return invoke<NetworkAdapterDnsInfo[]>("list_network_adapters_cmd");
}

export async function listDnsPresets(): Promise<DnsPresetInfo[]> {
  assertTauri();
  return invoke<DnsPresetInfo[]>("list_dns_presets_cmd");
}

export async function applyDnsPreset(
  interfaceIndex: number,
  interfaceGuid: string,
  presetId: string,
  enableDoh: boolean,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("apply_dns_preset_cmd", {
    interfaceIndex,
    interfaceGuid,
    presetId,
    enableDoh,
    dryRun,
  });
}

export async function restoreDnsBackup(
  interfaceIndex: number,
  interfaceGuid: string,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("restore_dns_backup_cmd", {
    interfaceIndex,
    interfaceGuid,
    dryRun,
  });
}

export async function setAdapterNagle(
  interfaceGuid: string,
  disableNagle: boolean,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("set_adapter_nagle_cmd", {
    interfaceGuid,
    disableNagle,
    dryRun,
  });
}

export async function getLiveTelemetry(): Promise<LiveTelemetrySnapshot> {
  assertTauri();
  return invoke<LiveTelemetrySnapshot>("get_live_telemetry_cmd");
}

export async function benchmarkDnsPresets(): Promise<DnsBenchmarkEntry[]> {
  assertTauri();
  return invoke<DnsBenchmarkEntry[]>("benchmark_dns_presets_cmd");
}

export async function probeTcpStackStatus(): Promise<TcpStackStatus> {
  assertTauri();
  return invoke<TcpStackStatus>("probe_tcp_stack_status_cmd");
}

export async function applyTcpStackProfile(
  profile: "low_latency" | "ecn_enable" | "ecn_disable" | "windows_default",
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("apply_tcp_stack_profile_cmd", {
    profile,
    dryRun,
  });
}

export async function listManagedServices(): Promise<ManagedServiceEntry[]> {
  assertTauri();
  return invoke<ManagedServiceEntry[]>("list_managed_services_cmd");
}

export async function setManagedServiceStartup(
  serviceName: string,
  startup: "automatic" | "manual" | "disabled",
  dryRun: boolean
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("set_managed_service_startup_cmd", {
    serviceName,
    startup,
    dryRun,
  });
}

export async function applyRecommendedServicesPreset(dryRun: boolean): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("apply_recommended_services_preset_cmd", { dryRun });
}

export async function probeStorageHealth(): Promise<StorageHealthReport> {
  assertTauri();
  return invoke<StorageHealthReport>("probe_storage_health_cmd");
}

export async function probeDisplayAudio(): Promise<DisplayAudioReport> {
  assertTauri();
  return invoke<DisplayAudioReport>("probe_display_audio_cmd");
}

export async function setDisplayRefreshRate(
  deviceName: string,
  targetHz: number,
  dryRun: boolean
): Promise<string> {
  assertTauri();
  return invoke<string>("set_display_refresh_rate_cmd", {
    deviceName,
    targetHz,
    dryRun,
  });
}

export async function setAudioEnhancements(
  endpointId: string,
  disable: boolean,
  dryRun: boolean
): Promise<string> {
  assertTauri();
  return invoke<string>("set_audio_enhancements_cmd", {
    endpointId,
    disable,
    dryRun,
  });
}

export async function getTopProcesses(
  sortBy: "memory" | "cpu",
  limit = 15
): Promise<ProcessEntry[]> {
  assertTauri();
  return invoke<ProcessEntry[]>("get_top_processes_cmd", { sortBy, limit });
}

export async function terminateProcessSafe(pid: number, dryRun: boolean): Promise<string> {
  assertTauri();
  return invoke<string>("terminate_process_safe_cmd", { pid, dryRun });
}

export async function listManagedTasks(): Promise<ManagedTaskEntry[]> {
  assertTauri();
  return invoke<ManagedTaskEntry[]>("list_managed_tasks_cmd");
}

export async function setManagedTaskEnabled(
  taskId: string,
  enable: boolean,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("set_managed_task_enabled_cmd", {
    taskId,
    enable,
    dryRun,
  });
}

export async function applyRecommendedTasksPreset(
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("apply_recommended_tasks_preset_cmd", { dryRun });
}

export async function getHostsBlockerStatus(): Promise<HostsBlockerStatus> {
  assertTauri();
  return invoke<HostsBlockerStatus>("get_hosts_blocker_status_cmd");
}

export async function applyHostsProfiles(
  profileIds: string[],
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("apply_hosts_profiles_cmd", { profileIds, dryRun });
}

export async function restoreOriginalHosts(dryRun: boolean): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("restore_original_hosts_cmd", { dryRun });
}

export async function listNicHardwareAdapters(): Promise<NicHardwareAdapter[]> {
  assertTauri();
  return invoke<NicHardwareAdapter[]>("list_nic_hardware_adapters_cmd");
}

export async function applyNicLowLatencyPreset(
  adapterName: string,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("apply_nic_low_latency_preset_cmd", {
    adapterName,
    dryRun,
  });
}

export async function restoreNicDefaults(
  adapterName: string,
  dryRun: boolean
): Promise<MaintenanceActionResult> {
  assertTauri();
  return invoke<MaintenanceActionResult>("restore_nic_defaults_cmd", { adapterName, dryRun });
}

export async function listHealthSnapshots(): Promise<HealthMetricSnapshot[]> {
  assertTauri();
  return invoke<HealthMetricSnapshot[]>("list_health_snapshots_cmd");
}

export async function captureHealthSnapshot(
  label: string,
  avgDnsMs?: number | null
): Promise<HealthMetricSnapshot[]> {
  assertTauri();
  return invoke<HealthMetricSnapshot[]>("capture_health_snapshot_cmd", {
    label,
    avgDnsMs: avgDnsMs ?? null,
  });
}

export async function deleteHealthSnapshot(id: string): Promise<HealthMetricSnapshot[]> {
  assertTauri();
  return invoke<HealthMetricSnapshot[]>("delete_health_snapshot_cmd", { id });
}

export async function scanGpoPolicies(): Promise<GpoPolicyEntry[]> {
  assertTauri();
  return invoke<GpoPolicyEntry[]>("scan_gpo_policies_cmd");
}

export async function removeGpoPolicies(
  targets: Array<["HKLM" | "HKCU", string, string]>,
  dryRun: boolean
): Promise<ApplyResult> {
  assertTauri();
  return invoke<ApplyResult>("remove_gpo_policies_cmd", { targets, dryRun });
}

export async function scanHeavyFolders(
  rootPath: string,
  maxResults = 15
): Promise<HeavyFoldersReport> {
  assertTauri();
  return invoke<HeavyFoldersReport>("scan_heavy_folders_cmd", { rootPath, maxResults });
}

export async function listRestorableCoreApps(): Promise<RestorableCoreApp[]> {
  assertTauri();
  return invoke<RestorableCoreApp[]>("list_restorable_core_apps_cmd");
}

export async function restoreCoreApp(
  appId: string,
  dryRun: boolean
): Promise<CleanupExecutionStep> {
  assertTauri();
  return invoke<CleanupExecutionStep>("restore_core_app_cmd", { appId, dryRun });
}

export async function checkWingetUpgrades(): Promise<OutdatedPackageEntry[]> {
  assertTauri();
  return invoke<OutdatedPackageEntry[]>("check_winget_upgrades_cmd");
}

export async function upgradeWingetIds(
  wingetIds: string[],
  dryRun: boolean
): Promise<PackageExecutionResult> {
  assertTauri();
  return invoke<PackageExecutionResult>("upgrade_winget_ids_cmd", { wingetIds, dryRun });
}

export async function requestSystemRestart(dryRun: boolean): Promise<string> {
  assertTauri();
  return invoke<string>("request_system_restart_cmd", { dryRun });
}

export async function exportAppSelection(appIds: string[]): Promise<string> {
  assertTauri();
  return invoke<string>("export_app_selection_cmd", { appIds });
}

export async function importAppSelection(rawJson: string): Promise<string[]> {
  assertTauri();
  return invoke<string[]>("import_app_selection_cmd", { rawJson });
}
