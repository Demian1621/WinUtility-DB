export type OsFamily = "windows10" | "windows11" | "unknown";
export type CpuVendor = "intel" | "amd" | "unknown";
export type RyzenX3dTier = "none" | "single_ccd_x3d" | "dual_ccd_x3d";
export type GpuVendor = "nvidia" | "amd" | "intel" | "unknown";
export type RebarStatus = "enabled" | "disabled" | "unknown";
export type MpoState = "default" | "smart_fix" | "disabled";
export type MemoryChannelMode = "single_channel" | "dual_channel" | "multi_channel" | "unknown";
export type FormFactor = "desktop" | "laptop";
export type PowerSource = "ac" | "battery" | "unknown";

export interface OsInfo {
  family: OsFamily;
  product_name: string;
  display_version: string;
  edition_id: string;
  major: number;
  minor: number;
  build: number;
  ubr: number;
  is_ltsc: boolean;
  start_menu_legacy_removed: boolean;
}

export interface CpuInfo {
  brand: string;
  vendor: CpuVendor;
  physical_cores: number;
  logical_cores: number;
  is_hybrid: boolean;
  p_cores: number;
  e_cores: number;
  x3d_tier: RyzenX3dTier;
  amd_3dvcache_service_present: boolean;
  ryzen_x3d_protection_active: boolean;
}

export interface GpuInfo {
  name: string;
  vendor: GpuVendor;
  vendor_id: number;
  device_id: number;
  vram_mb: number;
  is_integrated: boolean;
  ulps_enabled: boolean | null;
}

export interface GraphicsSubsystemInfo {
  adapters: GpuInfo[];
  hags_enabled: boolean | null;
  mpo_state: MpoState;
  rebar_status: RebarStatus;
  rebar_bar_mb?: number | null;
}

export interface MemoryInfo {
  total_gb: number;
  used_gb: number;
  populated_dimms: number;
  total_slots: number;
  channel_mode: MemoryChannelMode;
  memory_type?: string;
  rated_speed_mhz?: number | null;
  configured_speed_mhz?: number | null;
  xmp_likely_disabled?: boolean;
}

export interface PowerChassisInfo {
  form_factor: FormFactor;
  chassis_type: number | null;
  has_battery: boolean;
  battery_percent: number | null;
  power_source: PowerSource;
  laptop_shield_active: boolean;
  s3_sleep_supported: boolean | null;
}

export interface SecurityInfo {
  is_elevated: boolean;
  vbs_enabled: boolean;
  hvci_enabled: boolean;
  vanguard_detected: boolean;
  faceit_detected: boolean;
  bitlocker_policy_detected: boolean;
}

export interface HardwareCombo {
  combo_key: string;
  title_es: string;
  title_en: string;
  recommendations_es: string[];
  recommendations_en: string[];
  active_guards: string[];
}

export interface BatteryHealthInfo {
  available: boolean;
  designed_capacity_mwh: number | null;
  full_charged_capacity_mwh: number | null;
  wear_level_percent: number | null;
  discharge_rate_mw: number | null;
  cycle_count?: number | null;
  oem_manufacturer: string;
  recommended_charge_limit_tool: string;
}

export type PciDeviceKind = "gpu" | "network" | "usb";

export interface PciMsiDevice {
  name: string;
  kind: PciDeviceKind;
  reg_path: string;
  msi_supported: boolean | null;
}

export interface DisplayMonitorInfo {
  device_name: string;
  friendly_name: string;
  width: number;
  height: number;
  bits_per_pel: number;
  current_hz: number;
  max_hz: number;
  supported_hz: number[];
  is_primary: boolean;
  suboptimal_hz: boolean;
}

export interface AudioEndpointInfo {
  id: string;
  name: string;
  device_desc: string;
  state: string;
  is_hdmi_or_dp: boolean;
  enhancements_disabled: boolean | null;
}

export interface DisplayAudioReport {
  displays: DisplayMonitorInfo[];
  audio_endpoints: AudioEndpointInfo[];
}

export interface PhysicalDiskHealth {
  friendly_name: string;
  bus_type: string;
  media_type: string;
  size_gb: number;
  health_status: string;
  operational_status: string;
  wear_percent: number | null;
  temperature_c: number | null;
  read_errors: number | null;
  write_errors: number | null;
  power_on_hours: number | null;
}

export interface LogicalVolumeInfo {
  drive_letter: string;
  label: string;
  file_system: string;
  total_gb: number;
  free_gb: number;
  used_percent: number;
}

export interface StorageHealthReport {
  disks: PhysicalDiskHealth[];
  volumes: LogicalVolumeInfo[];
  admin_required_note: boolean;
}

export interface ProcessEntry {
  pid: number;
  name: string;
  cpu_percent: number;
  memory_mb: number;
  exe_path: string | null;
  is_critical: boolean;
}

export interface SystemProfile {
  os: OsInfo;
  cpu: CpuInfo;
  graphics: GraphicsSubsystemInfo;
  memory: MemoryInfo;
  power: PowerChassisInfo;
  battery_health: BatteryHealthInfo;
  msi_devices: PciMsiDevice[];
  security: SecurityInfo;
  combo: HardwareCombo;
  displays?: DisplayMonitorInfo[];
}

export type PackageManagerKind = "winget" | "choco" | "scoop";
export type PackageActionKind = "install" | "upgrade" | "uninstall";

export interface AppEntry {
  id: string;
  name: string;
  category: string;
  foss: boolean;
  optimized?: boolean;
  replaces?: string | null;
  ram_estimate?: string | null;
  footprint?: "minimal" | "low" | "medium" | "heavy" | null;
  icon?: string | null;
  winget_id: string | null;
  choco_id: string | null;
  scoop_id: string | null;
  description_es: string;
  description_en: string;
}

export type PackTierKey = "lite" | "base" | "full";

export interface AppPackTiers {
  lite: string[];
  base: string[];
  full: string[];
}

export interface AppPack {
  id: string;
  name_es: string;
  name_en: string;
  description_es: string;
  description_en: string;
  group?: "general" | "gamer";
  badge_es?: string;
  badge_en?: string;
  tiers?: AppPackTiers;
  app_ids: string[];
}

export interface PackageManagersStatus {
  winget: boolean;
  choco: boolean;
  scoop: boolean;
}

export interface AppHubCatalog {
  managers: PackageManagersStatus;
  packs: AppPack[];
  apps: AppEntry[];
  installed_app_ids: string[];
}

export interface PackageStepLog {
  app_id: string;
  command_line: string;
  success: boolean;
  dry_run: boolean;
  output: string;
  reboot_required?: boolean;
  self_updater_noop?: boolean;
}

export interface PackageExecutionResult {
  dry_run: boolean;
  succeeded: number;
  skipped_or_failed: number;
  logs: PackageStepLog[];
  reboot_required?: boolean;
  reboot_packages?: string[];
  reboot_intercepted?: boolean;
  remaining_upgrades?: OutdatedPackageEntry[] | null;
}

export interface GpuPreferenceEntry {
  exe_path: string;
  mode: string;
}

export interface ShaderCacheTarget {
  id: string;
  name: string;
  vendor: string;
  path: string;
  exists: boolean;
  bytes: number;
  file_count: number;
}

export interface MaintenanceActionResult {
  action_id: string;
  dry_run: boolean;
  success: boolean;
  summary: string;
  logs: string[];
}

export interface WindowsFeatureState {
  id: string;
  enabled: boolean | null;
}

export interface SystemRestorePoint {
  sequence_number: number;
  description: string;
  creation_time: string;
  restore_point_type: string;
}

export interface UpdatesStatus {
  active_profile: string;
  gpu_drivers_blocked: boolean;
  defer_feature_days: number | null;
  defer_quality_days: number | null;
  updates_disabled: boolean;
  pause_expiry: string | null;
}

export type IsoTargetOs = "windows10" | "windows11";

export interface IsoToolStatus {
  dism_available: boolean;
  oscdimg_path: string | null;
}

export interface IsoVerifyResult {
  path: string;
  file_size_bytes: number;
  sha256_hex: string;
  expected_sha256: string | null;
  matches_expected: boolean | null;
}

export interface IsoBuildConfig {
  source_iso_path: string;
  output_iso_path: string;
  target_os: IsoTargetOs;
  edition_index: number;
  locale: string;
  local_username: string;
  bypass_tpm_secureboot_ram: boolean;
  bypass_ms_account: boolean;
  privacy_oobe: boolean;
  disable_windows_ai: boolean;
  debloat_appx: boolean;
  drivers_dir: string | null;
  custom_scripts_dir: string | null;
}

export interface IsoStepLog {
  step: string;
  command: string;
  success: boolean;
  dry_run: boolean;
  detail: string;
}

export interface IsoBuildResult {
  dry_run: boolean;
  success: boolean;
  output_path: string;
  autounattend_xml: string;
  logs: IsoStepLog[];
}

export type TweakCategory =
  | "essentials"
  | "gaming"
  | "privacy_ai"
  | "ui_ux"
  | "network_latency"
  | "debloat_appx"
  | "advanced";

export type RiskLevel =
  | "none"
  | "very_low"
  | "low"
  | "medium_low"
  | "medium"
  | "high";

export interface ImpactScore {
  performance: number;
  latency: number;
  battery: number;
  privacy: number;
}

export type TweakAction =
  | {
      type: "registry";
      hive: "HKLM" | "HKCU";
      path: string;
      value_name: string;
      value_type: string;
      apply_value: string | number;
    }
  | {
      type: "registry_bitmask";
      hive: "HKLM" | "HKCU";
      path: string;
      value_name: string;
      mask: number;
      set_bits: boolean;
      only_if_exists?: boolean;
      vendor_match?: string | null;
    }
  | {
      type: "registry_gpu_class";
      vendor_match: string;
      value_name: string;
      only_if_exists?: boolean;
      apply_value: number;
      revert_value: number;
    }
  | {
      type: "service";
      service_name: string;
      apply_startup: "automatic" | "manual" | "disabled";
    };

export interface TweakDefinition {
  id: string;
  category: TweakCategory;
  os_support: string[];
  min_build?: number | null;
  max_build?: number | null;
  hardware_filter: {
    gpu_vendor?: string[];
    cpu_vendor?: string[];
    form_factor?: string[];
    exclude_form_factors?: string[];
  };
  guard?: string | null;
  risk_level: RiskLevel;
  requires_reboot: boolean;
  reversible?: boolean;
  warning?: string | null;
  tags: string[];
  impact: ImpactScore;
  actions: TweakAction[];
  i18n_key: string;
}

export type CompatibilityState =
  | "applicable"
  | "not_applicable_os"
  | "not_applicable_hardware"
  | "blocked_by_guard";

export type LiveApplyState =
  | "applied"
  | "not_applied"
  | "partially_applied"
  | "unknown";

export interface EvaluatedTweak {
  id: string;
  compatibility: CompatibilityState;
  guard_reason: string | null;
  active_warning: string | null;
  live_state: LiveApplyState;
}

export interface ProfileDefinition {
  id: string;
  tier: "progressive" | "specialized";
  risk_level_num: number;
  risk_level: RiskLevel;
  accent_color: string;
  recommended: boolean;
  requires_double_confirm: boolean;
  impact: ImpactScore;
  tweak_ids: string[];
  i18n_key: string;
}

export interface ProfilePreview {
  profile: ProfileDefinition;
  laptop_variant_applied: boolean;
  applicable_tweak_ids: string[];
  blocked_tweak_ids: string[];
  skipped_os_hw_ids: string[];
  already_applied_count: number;
}

export type SnapshotStatus =
  | "active"
  | "reverted"
  | "dry_run_simulated"
  | "dry_run_reverted";

export type SnapshotEntry =
  | {
      entry_type: "registry";
      tweak_id: string;
      hive: "HKLM" | "HKCU";
      path: string;
      value_name: string;
      previous_value: { kind: string; data: unknown } | null;
      new_value: { kind: string; data: unknown } | null;
    }
  | {
      entry_type: "service";
      tweak_id: string;
      service_name: string;
      previous_startup: string | null;
      new_startup: string;
    };

export interface SessionSnapshot {
  id: string;
  created_at: string;
  label: string;
  dry_run: boolean;
  status: SnapshotStatus;
  tweak_ids: string[];
  entries: SnapshotEntry[];
}

export interface ExecutionStepLog {
  tweak_id: string;
  action_summary: string;
  success: boolean;
  dry_run: boolean;
}

export interface ApplyResult {
  snapshot: SessionSnapshot | null;
  backup_created: boolean;
  restore_point_created: boolean;
  restore_point_note: string | null;
  applied_count: number;
  skipped_count: number;
  logs: ExecutionStepLog[];
}

export interface RollbackResult {
  snapshot: SessionSnapshot;
  restored_entries: number;
  logs: ExecutionStepLog[];
}

export interface BatchRollbackResult {
  reverted_sessions: number;
  restored_entries: number;
  logs: ExecutionStepLog[];
}

export interface ExportedConfig {
  format_version: string;
  exported_at: string;
  profile_id: string | null;
  tweak_ids: string[];
}

export interface WalSummary {
  session_id: string;
  label: string;
  started_at: string;
  applied_count: number;
  planned_count: number;
}

export interface WalRecoveryResult {
  session_id: string;
  label: string;
  restored_entries: number;
  logs: ExecutionStepLog[];
}

export interface BootstrapPayload {
  backend_api_version?: number;
  system: SystemProfile;
  tweaks: TweakDefinition[];
  evaluated: EvaluatedTweak[];
  profiles: ProfileDefinition[];
  locales: Record<string, Record<string, unknown>>;
  snapshots: SessionSnapshot[];
  pending_wal?: WalSummary | null;
  default_dry_run: boolean;
  backup_dir: string;
  default_lang: "es" | "en";
}

export type ToastTone = "success" | "info" | "warning" | "error";

export interface ToastItem {
  id: string;
  tone: ToastTone;
  title: string;
  detail?: string;
}

export type NavSection =
  | "dashboard"
  | "app_hub"
  | "tweaks"
  | "cleanup"
  | "hardware"
  | "config"
  | "updates"
  | "iso_studio"
  | "rollback";

export interface CleanupTargetI18n {
  name: string;
  info_drawer: string;
}

export interface CleanupTargetScan {
  id: string;
  category: string;
  level: number;
  risk_level: string;
  default_selected: boolean;
  requires_admin: boolean;
  requires_service_stop: string[];
  special_kind: string | null;
  i18n: Record<string, CleanupTargetI18n>;
  bytes: number;
  file_count: number;
  resolved_paths: string[];
  blocked_reason: string | null;
  extra_note: string | null;
  running_browsers: string[];
}

export interface CleanupScanResult {
  targets: CleanupTargetScan[];
  total_level1_bytes: number;
  total_level2_bytes: number;
  total_level3_bytes: number;
  running_browsers: string[];
  reboot_pending: boolean;
  scanned_at: string;
}

export interface CleanupExecutionStep {
  target_id: string;
  dry_run: boolean;
  success: boolean;
  bytes_freed: number;
  files_deleted: number;
  skipped_locked: number;
  skipped_recent: number;
  scheduled_reboot: number;
  detail: string;
}

export interface CleanupExecutionReport {
  dry_run: boolean;
  total_bytes_freed: number;
  total_files_deleted: number;
  total_skipped_locked: number;
  total_scheduled_reboot: number;
  executed_at: string;
  steps: CleanupExecutionStep[];
}

export interface AppxI18nText {
  name: string;
  desc: string;
}

export interface AppxItemStatus {
  id: string;
  tier: number;
  default_selected: boolean;
  installed: boolean;
  matched_packages: string[];
  blocked_reason: string | null;
  i18n: Record<string, AppxI18nText>;
}

export interface AppxScanResult {
  items: AppxItemStatus[];
  ryzen_x3d_protection_active: boolean;
  onedrive_has_local_files: boolean;
  immutable_blacklist: string[];
  has_alternative_browser?: boolean;
  webview2_present?: boolean;
}

export interface MajorUpdateRemnant {
  path: string;
  exists: boolean;
  bytes: number;
  age_days: number | null;
  safe_age_reached: boolean;
}

export interface OemDriverEntry {
  published_name: string;
  original_name: string;
  provider_name: string;
  class_name: string;
  driver_version: string;
}

export interface OrphanFolderCandidate {
  path: string;
  name: string;
  root_label: string;
  bytes: number;
  last_modified: string;
}

export interface OrphansServicingResult {
  major_update_remnants: MajorUpdateRemnant[];
  oem_drivers: OemDriverEntry[];
  orphan_candidates: OrphanFolderCandidate[];
  monthly_task_enabled: boolean;
}

export interface ServicingActionResult {
  action_id: string;
  dry_run: boolean;
  success: boolean;
  summary: string;
  detail: string;
}

export interface CleanupProfilePreset {
  target_ids: string[];
  appx_ids: string[];
  servicing_actions: string[];
}

export interface InstalledPowerScheme {
  guid: string;
  name: string;
  active: boolean;
}

export interface PowerRollbackRecord {
  original_guid: string;
  created_or_activated_guid: string;
  plan_id: string;
  pow_backup_path: string | null;
  saved_at: string;
}

export interface AutoSwitchConfig {
  enabled: boolean;
  game_boost_enabled: boolean;
  game_executables: string[];
  game_plan_id: string;
  idle_plan_id: string;
  laptop_ac_dc_enabled: boolean;
  laptop_ac_plan_id: string;
  laptop_dc_plan_id: string;
  dry_run?: boolean;
}

export interface PowerPlanI18n {
  summary: string;
  calibration: string;
}

export interface EnrichedPowerPlan {
  id: string;
  profile_link: string;
  display_name: string;
  stock_only: boolean;
  cpu_min_max_ac: string;
  cpu_min_max_dc: string;
  resolved_base_guid: string;
  resolved_base_label: string;
  blocked_reason: string | null;
  allow_idle_disable: boolean;
  preserve_core_parking_on_x3d: boolean;
  preserve_pcie_aspm_on_intel_arc: boolean;
  active_now: boolean;
  settings_count: number;
  i18n: Record<string, PowerPlanI18n>;
}

export interface PowerEngineStatus {
  active_guid: string;
  active_name: string;
  installed_schemes: InstalledPowerScheme[];
  plans: EnrichedPowerPlan[];
  s3_supported: boolean;
  intel_arc_detected: boolean;
  ryzen_x3d_active: boolean;
  intel_hybrid_active: boolean;
  laptop_shield_active: boolean;
  rollback_record: PowerRollbackRecord | null;
  auto_switch: AutoSwitchConfig;
}

export interface PowerApplyOptions {
  dry_run: boolean;
  enable_idle_disable: boolean;
  allow_intel_arc_aspm_override: boolean;
}

export interface PowerApplyResult {
  plan_id: string;
  target_guid: string;
  base_guid: string;
  backup_pow_path: string | null;
  platform_aoac_override_touched: boolean;
  dry_run: boolean;
  logs: ExecutionStepLog[];
}

export interface PowerRollbackResult {
  restored_guid: string;
  reimported_from_pow: boolean;
  dry_run: boolean;
  logs: ExecutionStepLog[];
}

export interface TweakDiffEntry {
  tweak_id: string;
  target_kind: string;
  target_path: string;
  current_value: string;
  proposed_value: string;
  will_change: boolean;
}

export interface TweakDiffPreview {
  entries: TweakDiffEntry[];
  changed_count: number;
  unchanged_count: number;
  skipped_count: number;
}

export interface SsdTrimStatus {
  ntfs_trim_enabled: boolean | null;
  refs_trim_enabled: boolean | null;
  raw_output: string;
}

export interface BcdTimerStatus {
  use_platform_clock: boolean | null;
  use_platform_tick: boolean | null;
  disable_dynamic_tick: boolean | null;
  hpet_forced: boolean;
  requires_elevation: boolean;
  raw_output: string;
}

export interface SvcHostSplitStatus {
  current_kb: number | null;
  recommended_merge_kb: number;
  is_merged: boolean;
}

export interface DisplayTimeoutStatus {
  ac_timeout_secs: number | null;
  dc_timeout_secs: number | null;
  oled_risk: boolean;
}

export interface TaskProgressEvent {
  task_id?: string;
  task_kind: string;
  current: number;
  total: number;
  item_id: string;
  item_label: string;
  phase: string;
  success: boolean | null;
  detail: string;
  dry_run: boolean;
}

export type DockBackupMode = "snapshot" | "skipped" | "direct";

export interface ActiveTaskInfo {
  title: string;
  sourceSection: NavSection | null;
  current: number;
  total: number;
  currentLabel: string;
}

export interface StartupItem {
  id: string;
  name: string;
  command: string;
  scope: "hkcu" | "hklm" | "hklm_wow64" | string;
  run_subkey: string;
  approved_subkey: string;
  enabled: boolean;
  protected: boolean;
  publisher_hint: string;
}

export interface DnsPresetInfo {
  id: string;
  name: string;
  ipv4_primary: string;
  ipv4_secondary: string;
  doh_template: string | null;
  category: string;
}

export interface NetworkAdapterDnsInfo {
  interface_index: number;
  interface_alias: string;
  interface_description: string;
  interface_guid: string;
  status: string;
  current_dns_ipv4: string[];
  is_dhcp_dns: boolean;
  active_preset_id: string;
  nagle_disabled: boolean;
  has_backup: boolean;
}

export interface LiveTelemetrySnapshot {
  cpu_usage_percent: number;
  ram_used_gb: number;
  ram_total_gb: number;
  ram_usage_percent: number;
  uptime_secs: number;
  process_count: number;
}

export interface DnsBenchmarkEntry {
  preset_id: string;
  name: string;
  server_ip: string;
  latency_ms: number | null;
  reachable: boolean;
}

export interface TcpStackStatus {
  rss_enabled: boolean | null;
  rsc_enabled: boolean | null;
  autotuning_level: string;
  ecn_capability: string;
  timestamps: string;
}

export interface ManagedServiceEntry {
  name: string;
  display_name_es: string;
  display_name_en: string;
  desc_es: string;
  desc_en: string;
  category: "telemetry" | "printing" | "bluetooth" | "xbox" | "remote_misc" | string;
  startup: "automatic" | "manual" | "disabled" | "not_installed" | string;
  running: boolean;
  recommended_startup: string;
  protected_reason: string | null;
}

export interface ManagedTaskEntry {
  id: string;
  task_path: string;
  name_es: string;
  name_en: string;
  desc_es: string;
  desc_en: string;
  category: string;
  state: string;
  recommended_disabled: boolean;
  protected_reason: string | null;
}

export interface HostsProfileInfo {
  id: string;
  name_es: string;
  name_en: string;
  desc_es: string;
  desc_en: string;
  domain_count: number;
  active: boolean;
}

export interface HostsBlockerStatus {
  hosts_path: string;
  backup_exists: boolean;
  active_profiles: string[];
  blocked_domain_count: number;
  profiles: HostsProfileInfo[];
}

export interface NicAdvancedProp {
  keyword: string;
  display_name: string;
  display_value: string;
  registry_value: string;
  recommended_value: string;
  recommended_label: string;
  is_optimal: boolean;
}

export interface NicHardwareAdapter {
  name: string;
  interface_description: string;
  link_speed: string;
  status: string;
  properties: NicAdvancedProp[];
  has_backup: boolean;
}

export interface HealthMetricSnapshot {
  id: string;
  label: string;
  created_at: string;
  precision_score: number;
  applied_tweaks: number;
  applicable_tweaks: number;
  ram_used_gb: number;
  ram_total_gb: number;
  process_count: number;
  uptime_secs: number;
  avg_dns_ms: number | null;
}

export interface GpoPolicyEntry {
  id: string;
  hive: "HKLM" | "HKCU";
  path: string;
  value_name: string;
  value_display: string;
  category: string;
  triggers_org_banner: boolean;
}

export interface HeavyFolderEntry {
  path: string;
  name: string;
  bytes: number;
  file_count: number;
  percent_of_scanned: number;
}

export interface HeavyFoldersReport {
  root_path: string;
  total_scanned_bytes: number;
  total_files: number;
  truncated: boolean;
  elapsed_ms: number;
  folders: HeavyFolderEntry[];
}

export interface RestorableCoreApp {
  id: string;
  package_pattern: string;
  winget_store_id: string | null;
  name_es: string;
  name_en: string;
  desc_es: string;
  desc_en: string;
  installed: boolean;
}

export interface OutdatedPackageEntry {
  name: string;
  winget_id: string;
  installed_version: string;
  available_version: string;
  catalog_app_id: string | null;
}
