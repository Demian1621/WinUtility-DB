use crate::backends::{RegistryBackend, ServiceBackend, StoredRegistryValue};
use crate::manifest::{
    LoadedManifests, ProfileDefinition, RegistryHive, TweakAction, TweakDefinition,
};
use hardware_probe::cpu::CpuVendor;
use hardware_probe::gpu::GpuVendor;
use hardware_probe::os::OsFamily;
use hardware_probe::power_chassis::FormFactor;
use hardware_probe::SystemProfile;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityState {
    Applicable,
    NotApplicableOs,
    NotApplicableHardware,
    BlockedByGuard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveApplyState {
    Applied,
    NotApplied,
    PartiallyApplied,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluatedTweak {
    pub id: String,
    pub compatibility: CompatibilityState,
    pub guard_reason: Option<String>,
    pub active_warning: Option<String>,
    pub live_state: LiveApplyState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfilePreview {
    pub profile: ProfileDefinition,
    pub laptop_variant_applied: bool,
    pub applicable_tweak_ids: Vec<String>,
    pub blocked_tweak_ids: Vec<String>,
    pub skipped_os_hw_ids: Vec<String>,
    pub already_applied_count: usize,
}

pub fn check_compatibility(
    tweak: &TweakDefinition,
    system: &SystemProfile,
) -> (CompatibilityState, Option<String>, Option<String>) {
    let os_tag = match system.os.family {
        OsFamily::Windows10 => "win10",
        OsFamily::Windows11 => "win11",
        OsFamily::Unknown => "unknown",
    };

    if !tweak.os_support.iter().any(|s| s == os_tag) {
        return (CompatibilityState::NotApplicableOs, None, None);
    }
    if let Some(min_b) = tweak.min_build {
        if system.os.build < min_b {
            return (CompatibilityState::NotApplicableOs, None, None);
        }
    }
    if let Some(max_b) = tweak.max_build {
        if system.os.build > max_b {
            return (CompatibilityState::NotApplicableOs, None, None);
        }
    }

    if !tweak.hardware_filter.cpu_vendor.is_empty() {
        let cpu_str = match system.cpu.vendor {
            CpuVendor::Intel => "intel",
            CpuVendor::Amd => "amd",
            CpuVendor::Unknown => "unknown",
        };
        if !tweak.hardware_filter.cpu_vendor.iter().any(|c| c == cpu_str) {
            return (CompatibilityState::NotApplicableHardware, None, None);
        }
    }

    if !tweak.hardware_filter.gpu_vendor.is_empty() {
        let has_matching_gpu = system.graphics.adapters.iter().any(|g| {
            let g_str = match g.vendor {
                GpuVendor::Nvidia => "nvidia",
                GpuVendor::Amd => "amd",
                GpuVendor::Intel => "intel",
                GpuVendor::Unknown => "unknown",
            };
            tweak.hardware_filter.gpu_vendor.iter().any(|v| v == g_str)
        });
        if !has_matching_gpu {
            return (CompatibilityState::NotApplicableHardware, None, None);
        }
    }

    let form_str = match system.power.form_factor {
        FormFactor::Laptop => "laptop",
        FormFactor::Desktop => "desktop",
    };

    if tweak
        .hardware_filter
        .exclude_form_factors
        .iter()
        .any(|f| f == form_str)
    {
        if tweak.guard.as_deref() == Some("laptop_shield") {
            return (
                CompatibilityState::BlockedByGuard,
                Some("laptop_shield".to_string()),
                None,
            );
        }
        return (CompatibilityState::NotApplicableHardware, None, None);
    }

    if !tweak.hardware_filter.form_factor.is_empty()
        && !tweak
            .hardware_filter
            .form_factor
            .iter()
            .any(|f| f == form_str)
    {
        return (CompatibilityState::NotApplicableHardware, None, None);
    }

    if tweak.guard.as_deref() == Some("ryzen_x3d") && system.cpu.ryzen_x3d_protection_active {
        return (
            CompatibilityState::BlockedByGuard,
            Some("ryzen_x3d".to_string()),
            None,
        );
    }

    let active_warning = match tweak.warning.as_deref() {
        Some("anticheat_vanguard_faceit") => {
            if system.security.vanguard_detected || system.security.faceit_detected {
                Some("anticheat_vanguard_faceit".to_string())
            } else {
                None
            }
        }
        Some(other) => Some(other.to_string()),
        None => None,
    };

    (CompatibilityState::Applicable, None, active_warning)
}

pub fn probe_live_state(
    tweak: &TweakDefinition,
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
) -> LiveApplyState {
    if tweak.actions.is_empty() {
        return LiveApplyState::Unknown;
    }

    let mut total = 0usize;
    let mut matched = 0usize;

    for action in &tweak.actions {
        match action {
            TweakAction::Registry {
                hive,
                path,
                value_name,
                value_type,
                apply_value,
            } => {
                total += 1;
                if let Ok(Some(cur)) = reg.read_value(*hive, path, value_name) {
                    if let Ok(expected) = StoredRegistryValue::from_json(*value_type, apply_value) {
                        if cur == expected {
                            matched += 1;
                        }
                    }
                }
            }
            TweakAction::RegistryBitmask {
                hive,
                path,
                value_name,
                mask,
                set_bits,
                only_if_exists,
                vendor_match,
            } => {
                let paths = if let Some(vm) = vendor_match {
                    reg.find_gpu_class_subkeys(vm).unwrap_or_default()
                } else {
                    vec![path.clone()]
                };
                for target_path in paths {
                    match reg.read_value(*hive, &target_path, value_name) {
                        Ok(Some(cur)) => {
                            total += 1;
                            if let Some(v) = cur.as_u32() {
                                let ok = if *set_bits {
                                    (v & *mask) == *mask
                                } else {
                                    (v & *mask) == 0
                                };
                                if ok {
                                    matched += 1;
                                }
                            }
                        }
                        Ok(None) if !*only_if_exists => {
                            total += 1;
                        }
                        _ => {}
                    }
                }
            }
            TweakAction::RegistryGpuClass {
                vendor_match,
                value_name,
                only_if_exists,
                apply_value,
                ..
            } => {
                if let Ok(subkeys) = reg.find_gpu_class_subkeys(vendor_match) {
                    for sub in subkeys {
                        match reg.read_value(RegistryHive::Hklm, &sub, value_name) {
                            Ok(Some(cur)) => {
                                total += 1;
                                if cur == StoredRegistryValue::Dword(*apply_value) {
                                    matched += 1;
                                }
                            }
                            Ok(None) if !*only_if_exists => {
                                total += 1;
                            }
                            _ => {}
                        }
                    }
                }
            }
            TweakAction::Service {
                service_name,
                apply_startup,
            } => {
                if let Ok(Some(cur)) = svc.get_startup(service_name) {
                    total += 1;
                    if cur == *apply_startup {
                        matched += 1;
                    }
                }
            }
        }
    }

    if total == 0 {
        LiveApplyState::Unknown
    } else if matched == total {
        LiveApplyState::Applied
    } else if matched > 0 {
        LiveApplyState::PartiallyApplied
    } else {
        LiveApplyState::NotApplied
    }
}

pub fn evaluate_tweak(
    tweak: &TweakDefinition,
    system: &SystemProfile,
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
) -> EvaluatedTweak {
    let (compatibility, guard_reason, active_warning) = check_compatibility(tweak, system);
    let live_state = probe_live_state(tweak, reg, svc);

    EvaluatedTweak {
        id: tweak.id.clone(),
        compatibility,
        guard_reason,
        active_warning,
        live_state,
    }
}

pub fn preview_profile(
    profile_id: &str,
    system: &SystemProfile,
    manifests: &LoadedManifests,
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
) -> Option<ProfilePreview> {
    let profile = manifests
        .profiles
        .profiles
        .iter()
        .find(|p| p.id == profile_id)?
        .clone();

    let laptop_variant_applied =
        profile.id == "gaming" && system.power.laptop_shield_active;

    let mut applicable_tweak_ids = Vec::new();
    let mut blocked_tweak_ids = Vec::new();
    let mut skipped_os_hw_ids = Vec::new();
    let mut already_applied_count = 0usize;

    for tid in &profile.tweak_ids {
        if let Some(tweak) = manifests.tweaks.tweaks.iter().find(|t| t.id == *tid) {
            let eval = evaluate_tweak(tweak, system, reg, svc);
            match eval.compatibility {
                CompatibilityState::Applicable => {
                    if eval.live_state == LiveApplyState::Applied {
                        already_applied_count += 1;
                    }
                    applicable_tweak_ids.push(tid.clone());
                }
                CompatibilityState::BlockedByGuard => blocked_tweak_ids.push(tid.clone()),
                CompatibilityState::NotApplicableOs | CompatibilityState::NotApplicableHardware => {
                    skipped_os_hw_ids.push(tid.clone())
                }
            }
        }
    }

    Some(ProfilePreview {
        profile,
        laptop_variant_applied,
        applicable_tweak_ids,
        blocked_tweak_ids,
        skipped_os_hw_ids,
        already_applied_count,
    })
}
