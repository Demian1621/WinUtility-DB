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
}

export interface MemoryInfo {
  total_gb: number;
  used_gb: number;
  populated_dimms: number;
  total_slots: number;
  channel_mode: MemoryChannelMode;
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
}

export type PackageManagerKind = "winget" | "choco" | "scoop";
export type PackageActionKind = "install" | "upgrade" | "uninstall";

export interface AppEntry {
  id: string;
  name: string;
  category: string;
  foss: boolean;
  winget_id: string | null;
  choco_id: string | null;
  scoop_id: string | null;
  description_es: string;
  description_en: string;
}

export interface AppPack {
  id: string;
  name_es: string;
  name_en: string;
  description_es: string;
  description_en: string;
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
}

export interface PackageExecutionResult {
  dry_run: boolean;
  succeeded: number;
  skipped_or_failed: number;
  logs: PackageStepLog[];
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

export interface UpdatesStatus {
  active_profile: string;
  gpu_drivers_blocked: boolean;
  defer_feature_days: number | null;
  defer_quality_days: number | null;
  updates_disabled: boolean;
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
      new_value: { kind: string; data: unknown };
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

export interface BootstrapPayload {
  system: SystemProfile;
  tweaks: TweakDefinition[];
  evaluated: EvaluatedTweak[];
  profiles: ProfileDefinition[];
  locales: Record<string, Record<string, unknown>>;
  snapshots: SessionSnapshot[];
  default_dry_run: boolean;
  backup_dir: string;
  default_lang: "es" | "en";
}

export type NavSection =
  | "dashboard"
  | "app_hub"
  | "tweaks"
  | "hardware"
  | "config"
  | "updates"
  | "iso_studio"
  | "rollback";
