use crate::executor::ExecutionStepLog;
use chrono::Utc;
use hardware_probe::gpu::GpuVendor;
use hardware_probe::SystemProfile;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;
use uuid::Uuid;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const EMBEDDED_POWER_PLANS_JSON: &str =
    include_str!("../../../manifests/power_plans.json");

// Official Windows Power Scheme GUIDs
pub const GUID_BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const GUID_HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const GUID_ULTIMATE_PERFORMANCE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

// Official Subgroup & Setting GUIDs
pub const SUB_PROCESSOR: &str = "54533251-82be-4824-96c1-47b60b740d00";
pub const SUB_PCIEXPRESS: &str = "501a4d13-42af-4429-9fd1-a8218c268e20";
pub const SUB_USB: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
pub const SUB_NONE: &str = "fea3413e-7e05-4911-9a71-700331f1c294";
pub const SUB_DISK: &str = "0012ee47-9041-4b5d-9b77-535fba8b1442";

pub const SET_PERFBOOSTMODE: &str = "be337238-0d82-4146-a960-4f3749d470c7";
pub const SET_CPMINCORES: &str = "0cc5b647-c1df-4637-891a-dec35c318583";
pub const SET_PROCTHROTTLEMIN: &str = "893dee8e-2bef-41e0-89c6-b55d0929964c";
pub const SET_PROCTHROTTLEMAX: &str = "bc5038f7-23e0-4960-96da-33abaf5935ec";
pub const SET_PERFEPP: &str = "36687f9e-e3a5-4dbf-b1dc-15eb381c6863";
pub const SET_PERFEPP1: &str = "36687f9e-e3a5-4dbf-b1dc-15eb381c6864";
pub const SET_PROCFREQMAX: &str = "75b0ae3f-bce0-45a7-8c89-c9611c25e100";
pub const SET_SCHEDPOLICY: &str = "93b8b6dc-0698-4d1c-9ee4-0644e900c85d";
pub const SET_SHORTSCHEDPOLICY: &str = "bae08b81-2d5e-4688-ad6a-13243356654b";
pub const SET_IDLEDISABLE: &str = "5d76a2ca-e8c0-402f-a133-2158492d58ad";
pub const SET_PCIE_ASPM: &str = "ee12f906-d277-404b-b6da-e5fa1a576df5";
pub const SET_USB_SUSPEND: &str = "48e6b7a6-50f5-4782-a5d4-53bb8f07e226";
pub const SET_NET_STANDBY: &str = "f15576e8-98b7-4186-b944-eafa664402d9";

#[derive(Debug, Error)]
pub enum PowerEngineError {
    #[error("Failed to parse power_plans.json: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Power plan '{0}' not found")]
    PlanNotFound(String),
    #[error("Laptop guardrail violation: {0}")]
    LaptopGuardrailViolation(String),
    #[error("IDLEDISABLE=1 not allowed: {0}")]
    IdleDisableNotAllowed(String),
    #[error("PowerCfg provider error: {0}")]
    Provider(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerPlanI18n {
    pub summary: String,
    pub calibration: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaseSchemeRules {
    pub default: String,
    pub ryzen_x3d_or_intel_hybrid: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareGuardrails {
    pub block_on_battery_only: bool,
    pub preserve_core_parking_on_x3d: bool,
    pub preserve_pcie_aspm_on_intel_arc: bool,
    pub allow_idle_disable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerSettingRule {
    pub subgroup: String,
    pub setting: String,
    pub ac: u32,
    pub dc: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerPlanDef {
    pub id: String,
    pub profile_link: String,
    pub display_name: String,
    pub stock_only: bool,
    pub cpu_min_max_ac: String,
    pub cpu_min_max_dc: String,
    pub base_scheme_rules: BaseSchemeRules,
    pub hardware_guardrails: HardwareGuardrails,
    pub settings: Vec<PowerSettingRule>,
    pub i18n: HashMap<String, PowerPlanI18n>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerPlansManifest {
    pub schema_version: String,
    pub plans: Vec<PowerPlanDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPowerScheme {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerRollbackRecord {
    pub original_guid: String,
    pub created_or_activated_guid: String,
    pub plan_id: String,
    pub pow_backup_path: Option<String>,
    pub saved_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoSwitchConfig {
    pub enabled: bool,
    pub game_boost_enabled: bool,
    pub game_executables: Vec<String>,
    pub game_plan_id: String,
    pub idle_plan_id: String,
    pub laptop_ac_dc_enabled: bool,
    pub laptop_ac_plan_id: String,
    pub laptop_dc_plan_id: String,
    #[serde(default = "default_auto_switch_dry_run")]
    pub dry_run: bool,
}

fn default_auto_switch_dry_run() -> bool {
    cfg!(debug_assertions)
}

impl Default for AutoSwitchConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            game_boost_enabled: true,
            game_executables: vec![
                "cs2.exe".into(),
                "valorant-win64-shipping.exe".into(),
                "fortniteclient-win64-shipping.exe".into(),
                "r5apex.exe".into(),
            ],
            game_plan_id: "plan_apex_gaming".into(),
            idle_plan_id: "plan_balanced_pro".into(),
            laptop_ac_dc_enabled: true,
            laptop_ac_plan_id: "plan_balanced_pro".into(),
            laptop_dc_plan_id: "plan_mobile_health".into(),
            dry_run: default_auto_switch_dry_run(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnrichedPowerPlan {
    pub id: String,
    pub profile_link: String,
    pub display_name: String,
    pub stock_only: bool,
    pub cpu_min_max_ac: String,
    pub cpu_min_max_dc: String,
    pub resolved_base_guid: String,
    pub resolved_base_label: String,
    pub blocked_reason: Option<String>,
    pub allow_idle_disable: bool,
    pub preserve_core_parking_on_x3d: bool,
    pub preserve_pcie_aspm_on_intel_arc: bool,
    pub active_now: bool,
    pub settings_count: usize,
    pub i18n: HashMap<String, PowerPlanI18n>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerEngineStatus {
    pub active_guid: String,
    pub active_name: String,
    pub installed_schemes: Vec<InstalledPowerScheme>,
    pub plans: Vec<EnrichedPowerPlan>,
    pub s3_supported: bool,
    pub intel_arc_detected: bool,
    pub ryzen_x3d_active: bool,
    pub intel_hybrid_active: bool,
    pub laptop_shield_active: bool,
    pub rollback_record: Option<PowerRollbackRecord>,
    pub auto_switch: AutoSwitchConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PowerApplyOptions {
    pub dry_run: bool,
    pub enable_idle_disable: bool,
    pub allow_intel_arc_aspm_override: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerApplyResult {
    pub plan_id: String,
    pub target_guid: String,
    pub base_guid: String,
    pub backup_pow_path: Option<String>,
    pub platform_aoac_override_touched: bool,
    pub dry_run: bool,
    pub logs: Vec<ExecutionStepLog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerRollbackResult {
    pub restored_guid: String,
    pub reimported_from_pow: bool,
    pub dry_run: bool,
    pub logs: Vec<ExecutionStepLog>,
}

pub trait PowerCfgProvider: Send + Sync {
    fn get_active_scheme(&self) -> Result<String, String>;
    fn list_schemes(&self) -> Result<Vec<InstalledPowerScheme>, String>;
    fn export_scheme(&self, guid: &str, dest_path: &Path) -> Result<(), String>;
    fn import_scheme(&self, pow_path: &Path) -> Result<String, String>;
    fn duplicate_scheme(&self, base_guid: &str) -> Result<String, String>;
    fn change_name(&self, guid: &str, name: &str, description: &str) -> Result<(), String>;
    fn set_ac_value_index(
        &self,
        scheme_guid: &str,
        subgroup: &str,
        setting: &str,
        value: u32,
    ) -> Result<(), String>;
    fn set_dc_value_index(
        &self,
        scheme_guid: &str,
        subgroup: &str,
        setting: &str,
        value: u32,
    ) -> Result<(), String>;
    fn set_active(&self, scheme_guid: &str) -> Result<(), String>;
    fn delete_scheme(&self, scheme_guid: &str) -> Result<(), String>;
    fn query_sleep_states_raw(&self) -> Result<String, String>;
}

pub fn extract_first_guid(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() < 36 {
        return None;
    }
    for i in 0..=bytes.len() - 36 {
        let b = &bytes[i..i + 36];
        let dashes = b[8] == b'-' && b[13] == b'-' && b[18] == b'-' && b[23] == b'-';
        if !dashes {
            continue;
        }
        let hex_ok = b.iter().enumerate().all(|(idx, &ch)| {
            matches!(idx, 8 | 13 | 18 | 23) || ch.is_ascii_hexdigit()
        });
        if hex_ok {
            if let Ok(guid_str) = std::str::from_utf8(b) {
                return Some(guid_str.to_ascii_lowercase());
            }
        }
    }
    None
}

pub struct WindowsPowerCfgProvider;

impl WindowsPowerCfgProvider {
    fn run_powercfg(args: &[&str]) -> Result<String, String> {
        let out = Command::new("powercfg.exe")
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("powercfg {:?}: {}", args, e))?;
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        if !out.status.success() {
            return Err(format!(
                "powercfg {:?} exited {:?}: {} {}",
                args,
                out.status.code(),
                stdout.trim(),
                stderr.trim()
            ));
        }
        Ok(stdout)
    }
}

impl PowerCfgProvider for WindowsPowerCfgProvider {
    fn get_active_scheme(&self) -> Result<String, String> {
        let out = Self::run_powercfg(&["/getactivescheme"])?;
        extract_first_guid(&out)
            .ok_or_else(|| format!("Could not parse active scheme GUID from '{}'", out.trim()))
    }

    fn list_schemes(&self) -> Result<Vec<InstalledPowerScheme>, String> {
        let out = Self::run_powercfg(&["/list"])?;
        let mut schemes = Vec::new();
        for line in out.lines() {
            let Some(guid) = extract_first_guid(line) else {
                continue;
            };
            let active = line.trim_end().ends_with('*');
            let name = line
                .split_once('(')
                .and_then(|(_, rest)| rest.rsplit_once(')').map(|(n, _)| n.trim().to_string()))
                .unwrap_or_else(|| guid.clone());
            schemes.push(InstalledPowerScheme { guid, name, active });
        }
        Ok(schemes)
    }

    fn export_scheme(&self, guid: &str, dest_path: &Path) -> Result<(), String> {
        if let Some(parent) = dest_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let dest_str = dest_path.to_string_lossy().to_string();
        Self::run_powercfg(&["/export", &dest_str, guid]).map(|_| ())
    }

    fn import_scheme(&self, pow_path: &Path) -> Result<String, String> {
        let src_str = pow_path.to_string_lossy().to_string();
        let out = Self::run_powercfg(&["/import", &src_str])?;
        Ok(extract_first_guid(&out).unwrap_or_default())
    }

    fn duplicate_scheme(&self, base_guid: &str) -> Result<String, String> {
        let new_guid = Uuid::new_v4().to_string();
        let out = Self::run_powercfg(&["/duplicatescheme", base_guid, &new_guid])?;
        Ok(extract_first_guid(&out).unwrap_or(new_guid))
    }

    fn change_name(&self, guid: &str, name: &str, description: &str) -> Result<(), String> {
        Self::run_powercfg(&["/changename", guid, name, description]).map(|_| ())
    }

    fn set_ac_value_index(
        &self,
        scheme_guid: &str,
        subgroup: &str,
        setting: &str,
        value: u32,
    ) -> Result<(), String> {
        let val_s = value.to_string();
        Self::run_powercfg(&["/setacvalueindex", scheme_guid, subgroup, setting, &val_s]).map(|_| ())
    }

    fn set_dc_value_index(
        &self,
        scheme_guid: &str,
        subgroup: &str,
        setting: &str,
        value: u32,
    ) -> Result<(), String> {
        let val_s = value.to_string();
        Self::run_powercfg(&["/setdcvalueindex", scheme_guid, subgroup, setting, &val_s]).map(|_| ())
    }

    fn set_active(&self, scheme_guid: &str) -> Result<(), String> {
        Self::run_powercfg(&["/setactive", scheme_guid]).map(|_| ())
    }

    fn delete_scheme(&self, scheme_guid: &str) -> Result<(), String> {
        Self::run_powercfg(&["/delete", scheme_guid]).map(|_| ())
    }

    fn query_sleep_states_raw(&self) -> Result<String, String> {
        Self::run_powercfg(&["/a"])
    }
}

pub fn load_embedded_power_plans() -> Result<PowerPlansManifest, PowerEngineError> {
    Ok(serde_json::from_str(EMBEDDED_POWER_PLANS_JSON)?)
}

pub fn has_dedicated_intel_arc(system: &SystemProfile) -> bool {
    system
        .graphics
        .adapters
        .iter()
        .any(|g| g.vendor == GpuVendor::Intel && !g.is_integrated)
}

pub fn parse_s3_supported(powercfg_a_output: &str) -> bool {
    let low = powercfg_a_output.to_ascii_lowercase();
    let available_section = low
        .split("not available")
        .next()
        .unwrap_or(&low)
        .split("no est")
        .next()
        .unwrap_or(&low)
        .split("nicht verf")
        .next()
        .unwrap_or(&low)
        .split("ne sont pas")
        .next()
        .unwrap_or(&low);

    available_section
        .lines()
        .any(|line| line.contains("(s3)") || line.split_whitespace().any(|tok| tok == "s3"))
}

pub fn resolve_base_scheme(plan: &PowerPlanDef, system: &SystemProfile) -> String {
    if system.cpu.ryzen_x3d_protection_active
        || system.cpu.is_hybrid
        || system.power.laptop_shield_active
    {
        plan.base_scheme_rules.ryzen_x3d_or_intel_hybrid.clone()
    } else {
        plan.base_scheme_rules.default.clone()
    }
}

fn base_scheme_label(guid: &str) -> &'static str {
    if guid.eq_ignore_ascii_case(GUID_BALANCED) {
        "Equilibrado (Balanced)"
    } else if guid.eq_ignore_ascii_case(GUID_ULTIMATE_PERFORMANCE) {
        "Ultimate Performance"
    } else if guid.eq_ignore_ascii_case(GUID_HIGH_PERFORMANCE) {
        "High Performance"
    } else {
        "Custom"
    }
}

fn power_backups_dir(backup_dir: &Path) -> PathBuf {
    backup_dir.join("power_backups")
}

fn rollback_record_path(backup_dir: &Path) -> PathBuf {
    power_backups_dir(backup_dir).join("power_rollback.json")
}

fn auto_switch_config_path(backup_dir: &Path) -> PathBuf {
    power_backups_dir(backup_dir).join("auto_switch.json")
}

pub fn load_rollback_record(backup_dir: &Path) -> Option<PowerRollbackRecord> {
    let path = rollback_record_path(backup_dir);
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn load_auto_switch_config(backup_dir: &Path) -> AutoSwitchConfig {
    let path = auto_switch_config_path(backup_dir);
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_auto_switch_config(
    backup_dir: &Path,
    cfg: &AutoSwitchConfig,
) -> Result<(), PowerEngineError> {
    let content = serde_json::to_string_pretty(cfg)?;
    crate::snapshot::atomic_write_string(&auto_switch_config_path(backup_dir), &content)?;
    Ok(())
}

pub fn evaluate_auto_switch_tick(
    cfg: &AutoSwitchConfig,
    running_exes: &[String],
    is_on_ac: bool,
    is_laptop: bool,
) -> Option<String> {
    if !cfg.enabled {
        return None;
    }

    if cfg.game_boost_enabled && !cfg.game_executables.is_empty() {
        let game_running = cfg.game_executables.iter().any(|target| {
            let t = target.trim().to_ascii_lowercase();
            !t.is_empty()
                && running_exes
                    .iter()
                    .any(|exe| exe.to_ascii_lowercase() == t)
        });
        if game_running {
            return Some(cfg.game_plan_id.clone());
        }
    }

    if is_laptop && cfg.laptop_ac_dc_enabled {
        return Some(if is_on_ac {
            cfg.laptop_ac_plan_id.clone()
        } else {
            cfg.laptop_dc_plan_id.clone()
        });
    }

    Some(cfg.idle_plan_id.clone())
}

pub fn get_power_engine_status(
    provider: &dyn PowerCfgProvider,
    system: &SystemProfile,
    backup_dir: &Path,
) -> Result<PowerEngineStatus, PowerEngineError> {
    let manifest = load_embedded_power_plans()?;
    let active_guid = provider
        .get_active_scheme()
        .unwrap_or_else(|_| GUID_BALANCED.to_string());
    let installed_schemes = provider.list_schemes().unwrap_or_default();
    let active_name = installed_schemes
        .iter()
        .find(|s| s.guid.eq_ignore_ascii_case(&active_guid))
        .map(|s| s.name.clone())
        .unwrap_or_else(|| base_scheme_label(&active_guid).to_string());

    let s3_supported = system.power.s3_sleep_supported.unwrap_or_else(|| {
        provider
            .query_sleep_states_raw()
            .map(|raw| parse_s3_supported(&raw))
            .unwrap_or(false)
    });

    let is_laptop_or_battery = system.power.laptop_shield_active || system.power.has_battery;

    let plans = manifest
        .plans
        .into_iter()
        .map(|p| {
            let resolved_base = resolve_base_scheme(&p, system);
            let blocked_reason = if p.hardware_guardrails.block_on_battery_only && is_laptop_or_battery
            {
                Some("laptop_shield".to_string())
            } else {
                None
            };
            let active_now = if p.stock_only {
                active_guid.eq_ignore_ascii_case(GUID_BALANCED)
            } else {
                installed_schemes.iter().any(|s| {
                    s.active && s.name.eq_ignore_ascii_case(&p.display_name)
                })
            };
            EnrichedPowerPlan {
                id: p.id,
                profile_link: p.profile_link,
                display_name: p.display_name,
                stock_only: p.stock_only,
                cpu_min_max_ac: p.cpu_min_max_ac,
                cpu_min_max_dc: p.cpu_min_max_dc,
                resolved_base_label: base_scheme_label(&resolved_base).to_string(),
                resolved_base_guid: resolved_base,
                blocked_reason,
                allow_idle_disable: p.hardware_guardrails.allow_idle_disable,
                preserve_core_parking_on_x3d: p.hardware_guardrails.preserve_core_parking_on_x3d,
                preserve_pcie_aspm_on_intel_arc: p
                    .hardware_guardrails
                    .preserve_pcie_aspm_on_intel_arc,
                active_now,
                settings_count: p.settings.len(),
                i18n: p.i18n,
            }
        })
        .collect();

    Ok(PowerEngineStatus {
        active_guid,
        active_name,
        installed_schemes,
        plans,
        s3_supported,
        intel_arc_detected: has_dedicated_intel_arc(system),
        ryzen_x3d_active: system.cpu.ryzen_x3d_protection_active,
        intel_hybrid_active: system.cpu.is_hybrid,
        laptop_shield_active: is_laptop_or_battery,
        rollback_record: load_rollback_record(backup_dir),
        auto_switch: load_auto_switch_config(backup_dir),
    })
}

pub fn apply_power_plan(
    plan_id: &str,
    options: PowerApplyOptions,
    system: &SystemProfile,
    provider: &dyn PowerCfgProvider,
    backup_dir: &Path,
) -> Result<PowerApplyResult, PowerEngineError> {
    let manifest = load_embedded_power_plans()?;
    let plan = manifest
        .plans
        .into_iter()
        .find(|p| p.id == plan_id)
        .ok_or_else(|| PowerEngineError::PlanNotFound(plan_id.to_string()))?;

    let is_laptop = system.power.laptop_shield_active || system.power.has_battery;
    if (plan.hardware_guardrails.block_on_battery_only || options.enable_idle_disable) && is_laptop
    {
        return Err(PowerEngineError::LaptopGuardrailViolation(format!(
            "Plan '{}' / IDLEDISABLE=1 is blocked on battery/laptop systems",
            plan.id
        )));
    }

    if options.enable_idle_disable {
        if !plan.hardware_guardrails.allow_idle_disable {
            return Err(PowerEngineError::IdleDisableNotAllowed(format!(
                "IDLEDISABLE=1 is forbidden in '{}'",
                plan.id
            )));
        }
        if system.cpu.ryzen_x3d_protection_active {
            return Err(PowerEngineError::IdleDisableNotAllowed(
                "IDLEDISABLE=1 is forbidden on Ryzen X3D Dual-CCD".into(),
            ));
        }
    }

    let base_guid = resolve_base_scheme(&plan, system);
    let prefix = if options.dry_run { "[DRY-RUN] " } else { "" };
    let mut logs = Vec::new();

    // Step 1: capture active scheme & export .pow backup (preserving original non-WinUtilityDB user backup!)
    let active_guid_now = provider
        .get_active_scheme()
        .map_err(PowerEngineError::Provider)?;
    let schemes_snapshot = if options.dry_run {
        Vec::new()
    } else {
        provider.list_schemes().unwrap_or_default()
    };
    let existing_record = load_rollback_record(backup_dir);
    let active_is_managed_scheme = schemes_snapshot
        .iter()
        .find(|s| s.guid.eq_ignore_ascii_case(&active_guid_now))
        .is_some_and(|s| {
            s.name.starts_with("[WinUtility DB]")
                || s.name.starts_with("[AegisWin]")
                || s.name.starts_with("[WinForge]")
        })
        || existing_record.as_ref().is_some_and(|r| {
            r.created_or_activated_guid
                .eq_ignore_ascii_case(&active_guid_now)
        });

    let pow_path = power_backups_dir(backup_dir).join("prev_plan.pow");
    let preserve_existing_backup = existing_record.is_some() && active_is_managed_scheme;
    let original_guid = if let Some(ref rec) = existing_record {
        if preserve_existing_backup {
            rec.original_guid.clone()
        } else {
            active_guid_now.clone()
        }
    } else {
        active_guid_now.clone()
    };
    let backup_pow_str = Some(pow_path.display().to_string());

    if options.dry_run {
        logs.push(ExecutionStepLog {
            tweak_id: plan.id.clone(),
            action_summary: format!(
                "{}powercfg /export '{}' {}",
                prefix,
                pow_path.display(),
                original_guid
            ),
            success: true,
            dry_run: true,
        });
    } else if preserve_existing_backup && pow_path.exists() {
        logs.push(ExecutionStepLog {
            tweak_id: plan.id.clone(),
            action_summary: format!(
                "Preserved original pre-WinUtility DB user scheme {} ({})",
                original_guid,
                pow_path.display()
            ),
            success: true,
            dry_run: false,
        });
    } else {
        provider
            .export_scheme(&original_guid, &pow_path)
            .map_err(PowerEngineError::Provider)?;
        logs.push(ExecutionStepLog {
            tweak_id: plan.id.clone(),
            action_summary: format!("Exported backup .pow for {} to {}", original_guid, pow_path.display()),
            success: true,
            dry_run: false,
        });
    }

    // Step 2: reuse existing [WinUtility DB] scheme by display name or duplicate base scheme
    let target_guid = if plan.stock_only {
        GUID_BALANCED.to_string()
    } else if options.dry_run {
        let sim_guid = "<NEW_WINUTILITY_DB_GUID>".to_string();
        logs.push(ExecutionStepLog {
            tweak_id: plan.id.clone(),
            action_summary: format!(
                "{}powercfg /duplicatescheme {} && /changename \"{}\"",
                prefix, base_guid, plan.display_name
            ),
            success: true,
            dry_run: true,
        });
        sim_guid
    } else {
        if let Some(existing) = schemes_snapshot
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(&plan.display_name))
        {
            existing.guid.clone()
        } else {
            let (new_guid, used_base) = match provider.duplicate_scheme(&base_guid) {
                Ok(g) => (g, base_guid.clone()),
                Err(first_err) if !base_guid.eq_ignore_ascii_case(GUID_BALANCED) => {
                    logs.push(ExecutionStepLog {
                        tweak_id: plan.id.clone(),
                        action_summary: format!(
                            "Base scheme {} unavailable ({}); falling back to compatible Windows scheme",
                            base_scheme_label(&base_guid),
                            first_err.trim()
                        ),
                        success: true,
                        dry_run: false,
                    });
                    if base_guid.eq_ignore_ascii_case(GUID_ULTIMATE_PERFORMANCE) {
                        match provider.duplicate_scheme(GUID_HIGH_PERFORMANCE) {
                            Ok(g) => (g, GUID_HIGH_PERFORMANCE.to_string()),
                            Err(_) => {
                                let g = provider
                                    .duplicate_scheme(GUID_BALANCED)
                                    .map_err(PowerEngineError::Provider)?;
                                (g, GUID_BALANCED.to_string())
                            }
                        }
                    } else {
                        let g = provider
                            .duplicate_scheme(GUID_BALANCED)
                            .map_err(PowerEngineError::Provider)?;
                        (g, GUID_BALANCED.to_string())
                    }
                }
                Err(err) => return Err(PowerEngineError::Provider(err)),
            };
            let desc = plan
                .i18n
                .get("en")
                .map(|t| t.summary.as_str())
                .unwrap_or("WinUtility DB calibrated power plan");
            provider
                .change_name(&new_guid, &plan.display_name, desc)
                .map_err(PowerEngineError::Provider)?;
            logs.push(ExecutionStepLog {
                tweak_id: plan.id.clone(),
                action_summary: format!(
                    "Cloned {} -> {} ('{}')",
                    base_scheme_label(&used_base),
                    new_guid,
                    plan.display_name
                ),
                success: true,
                dry_run: false,
            });
            new_guid
        }
    };

    // Step 3: apply calibrated AC/DC settings with hardware guardrails
    let intel_arc = has_dedicated_intel_arc(system);
    let x3d = system.cpu.ryzen_x3d_protection_active;
    let is_hybrid = system.cpu.is_hybrid;

    if !plan.stock_only {
        for rule in &plan.settings {
            // Skip Core Parking / Idle disable changes on Ryzen X3D Dual-CCD
            if plan.hardware_guardrails.preserve_core_parking_on_x3d
                && x3d
                && (rule.setting.eq_ignore_ascii_case(SET_CPMINCORES)
                    || rule.setting.eq_ignore_ascii_case(SET_IDLEDISABLE)
                    || rule.setting.eq_ignore_ascii_case(SET_PROCTHROTTLEMIN))
            {
                logs.push(ExecutionStepLog {
                    tweak_id: plan.id.clone(),
                    action_summary: format!(
                        "{}[RYZEN X3D GUARD] Skipped setting {} (preserving native parking & C-States)",
                        prefix, rule.setting
                    ),
                    success: true,
                    dry_run: options.dry_run,
                });
                continue;
            }

            // Skip Class 1 P-Core EPP on non-hybrid CPUs
            if rule.setting.eq_ignore_ascii_case(SET_PERFEPP1) && !is_hybrid {
                continue;
            }

            // Guardrail: dedicated Intel Arc keeps PCIe ASPM enabled unless explicit override
            let mut ac_val = rule.ac;
            if rule.setting.eq_ignore_ascii_case(SET_PCIE_ASPM)
                && plan.hardware_guardrails.preserve_pcie_aspm_on_intel_arc
                && intel_arc
                && ac_val == 0
                && !options.allow_intel_arc_aspm_override
            {
                ac_val = 1;
                logs.push(ExecutionStepLog {
                    tweak_id: plan.id.clone(),
                    action_summary: format!(
                        "{}[INTEL ARC GUARD] Preserving PCIe ASPM=1 on AC (avoiding idle power spike)",
                        prefix
                    ),
                    success: true,
                    dry_run: options.dry_run,
                });
            }

            // Ensure IDLEDISABLE stays 0 unless explicitly enabled by Desktop Extreme opt-in
            if rule.setting.eq_ignore_ascii_case(SET_IDLEDISABLE) && ac_val == 1 {
                continue;
            }

            if options.dry_run {
                logs.push(ExecutionStepLog {
                    tweak_id: plan.id.clone(),
                    action_summary: format!(
                        "{}SET AC={} / DC={} on {}.{}",
                        prefix, ac_val, rule.dc, rule.subgroup, rule.setting
                    ),
                    success: true,
                    dry_run: true,
                });
            } else {
                let ac_res =
                    provider.set_ac_value_index(&target_guid, &rule.subgroup, &rule.setting, ac_val);
                let dc_res = provider.set_dc_value_index(
                    &target_guid,
                    &rule.subgroup,
                    &rule.setting,
                    rule.dc,
                );
                let step_ok = ac_res.is_ok() && dc_res.is_ok();
                let status_str = match (ac_res, dc_res) {
                    (Ok(()), Ok(())) => "OK".to_string(),
                    (Err(ae), Err(de)) => format!("WARN AC: {} | DC: {}", ae.chars().take(80).collect::<String>(), de.chars().take(80).collect::<String>()),
                    (Err(ae), Ok(())) => format!("WARN AC: {}", ae.chars().take(120).collect::<String>()),
                    (Ok(()), Err(de)) => format!("WARN DC: {}", de.chars().take(120).collect::<String>()),
                };
                logs.push(ExecutionStepLog {
                    tweak_id: plan.id.clone(),
                    action_summary: format!(
                        "powercfg {} AC={} DC={} -> {}",
                        rule.setting,
                        ac_val,
                        rule.dc,
                        status_str
                    ),
                    success: step_ok,
                    dry_run: false,
                });
            }
        }

        // Optional Desktop Extreme IDLEDISABLE=1 opt-in (or explicit reset to 0 when disabled on reuse)
        if options.enable_idle_disable {
            if options.dry_run {
                logs.push(ExecutionStepLog {
                    tweak_id: plan.id.clone(),
                    action_summary: format!(
                        "{}[OPT-IN RED ALERT] powercfg /setacvalueindex {} {} {} 1 (DC=0)",
                        prefix, target_guid, SUB_PROCESSOR, SET_IDLEDISABLE
                    ),
                    success: true,
                    dry_run: true,
                });
            } else {
                provider
                    .set_ac_value_index(&target_guid, SUB_PROCESSOR, SET_IDLEDISABLE, 1)
                    .map_err(PowerEngineError::Provider)?;
                provider
                    .set_dc_value_index(&target_guid, SUB_PROCESSOR, SET_IDLEDISABLE, 0)
                    .map_err(PowerEngineError::Provider)?;
                logs.push(ExecutionStepLog {
                    tweak_id: plan.id.clone(),
                    action_summary: "Applied IDLEDISABLE=1 on AC (DC=0)".into(),
                    success: true,
                    dry_run: false,
                });
            }
        } else if plan.hardware_guardrails.allow_idle_disable {
            if options.dry_run {
                logs.push(ExecutionStepLog {
                    tweak_id: plan.id.clone(),
                    action_summary: format!(
                        "{}SET AC=0 / DC=0 on {}.{} (C-States active)",
                        prefix, SUB_PROCESSOR, SET_IDLEDISABLE
                    ),
                    success: true,
                    dry_run: true,
                });
            } else if !x3d {
                let _ = provider.set_ac_value_index(&target_guid, SUB_PROCESSOR, SET_IDLEDISABLE, 0);
                let _ = provider.set_dc_value_index(&target_guid, SUB_PROCESSOR, SET_IDLEDISABLE, 0);
                logs.push(ExecutionStepLog {
                    tweak_id: plan.id.clone(),
                    action_summary: "Ensured IDLEDISABLE=0 on AC/DC (C-States active)".into(),
                    success: true,
                    dry_run: false,
                });
            }
        }
    }

    // Step 4: activate scheme & persist rollback record
    if options.dry_run {
        logs.push(ExecutionStepLog {
            tweak_id: plan.id.clone(),
            action_summary: format!("{}powercfg /setactive {}", prefix, target_guid),
            success: true,
            dry_run: true,
        });
    } else {
        provider
            .set_active(&target_guid)
            .map_err(PowerEngineError::Provider)?;
        let record = PowerRollbackRecord {
            original_guid: original_guid.clone(),
            created_or_activated_guid: target_guid.clone(),
            plan_id: plan.id.clone(),
            pow_backup_path: backup_pow_str.clone(),
            saved_at: Utc::now().to_rfc3339(),
        };
        let content = serde_json::to_string_pretty(&record)?;
        crate::snapshot::atomic_write_string(&rollback_record_path(backup_dir), &content)?;
        logs.push(ExecutionStepLog {
            tweak_id: plan.id.clone(),
            action_summary: format!("Activated power plan '{}' ({})", plan.display_name, target_guid),
            success: true,
            dry_run: false,
        });
    }

    Ok(PowerApplyResult {
        plan_id: plan.id,
        target_guid,
        base_guid,
        backup_pow_path: backup_pow_str,
        platform_aoac_override_touched: false,
        dry_run: options.dry_run,
        logs,
    })
}

pub fn rollback_power_plan(
    dry_run: bool,
    provider: &dyn PowerCfgProvider,
    backup_dir: &Path,
) -> Result<PowerRollbackResult, PowerEngineError> {
    let record = load_rollback_record(backup_dir).ok_or_else(|| {
        PowerEngineError::Provider("No saved power plan backup found to rollback".into())
    })?;
    let prefix = if dry_run { "[DRY-RUN] " } else { "" };
    let mut logs = Vec::new();
    let mut reimported = false;

    if dry_run {
        logs.push(ExecutionStepLog {
            tweak_id: "power_rollback".into(),
            action_summary: format!("{}powercfg /setactive {}", prefix, record.original_guid),
            success: true,
            dry_run: true,
        });
        return Ok(PowerRollbackResult {
            restored_guid: record.original_guid,
            reimported_from_pow: false,
            dry_run: true,
            logs,
        });
    }

    let schemes = provider.list_schemes().unwrap_or_default();
    let exists = schemes
        .iter()
        .any(|s| s.guid.eq_ignore_ascii_case(&record.original_guid));

    let restored_guid = if exists {
        record.original_guid.clone()
    } else if let Some(pow) = &record.pow_backup_path {
        let p = Path::new(pow);
        if p.exists() {
            let imported_guid = provider
                .import_scheme(p)
                .map_err(PowerEngineError::Provider)?;
            reimported = true;
            logs.push(ExecutionStepLog {
                tweak_id: "power_rollback".into(),
                action_summary: format!("Re-imported backup scheme from {}", pow),
                success: true,
                dry_run: false,
            });
            if imported_guid.is_empty() {
                record.original_guid.clone()
            } else {
                imported_guid
            }
        } else {
            GUID_BALANCED.to_string()
        }
    } else {
        GUID_BALANCED.to_string()
    };

    provider
        .set_active(&restored_guid)
        .map_err(PowerEngineError::Provider)?;
    logs.push(ExecutionStepLog {
        tweak_id: "power_rollback".into(),
        action_summary: format!("Restored original active scheme {}", restored_guid),
        success: true,
        dry_run: false,
    });

    Ok(PowerRollbackResult {
        restored_guid,
        reimported_from_pow: reimported,
        dry_run: false,
        logs,
    })
}

pub fn cleanup_orphan_winforge_plans(
    dry_run: bool,
    provider: &dyn PowerCfgProvider,
) -> Result<Vec<String>, PowerEngineError> {
    let schemes = provider
        .list_schemes()
        .map_err(PowerEngineError::Provider)?;
    let mut removed = Vec::new();
    for s in schemes {
        if (s.name.starts_with("[WinUtility DB]")
            || s.name.starts_with("[AegisWin]")
            || s.name.starts_with("[WinForge]"))
            && !s.active
        {
            if !dry_run {
                provider
                    .delete_scheme(&s.guid)
                    .map_err(PowerEngineError::Provider)?;
            }
            removed.push(format!("{} ({})", s.name, s.guid));
        }
    }
    Ok(removed)
}
