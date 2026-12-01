use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ManifestError {
    #[error("Failed to parse manifest JSON: {0}")]
    Parse(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TweakCategory {
    Essentials,
    Gaming,
    PrivacyAi,
    UiUx,
    NetworkLatency,
    DebloatAppx,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    None,
    VeryLow,
    Low,
    MediumLow,
    Medium,
    High,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImpactScore {
    pub performance: i32,
    pub latency: i32,
    pub battery: i32,
    pub privacy: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareFilter {
    #[serde(default)]
    pub gpu_vendor: Vec<String>,
    #[serde(default)]
    pub cpu_vendor: Vec<String>,
    #[serde(default)]
    pub form_factor: Vec<String>,
    #[serde(default)]
    pub exclude_form_factors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RegistryHive {
    Hklm,
    Hkcu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegistryValueType {
    Dword,
    Qword,
    Sz,
    ExpandSz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStartup {
    Automatic,
    Manual,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TweakAction {
    Registry {
        hive: RegistryHive,
        path: String,
        value_name: String,
        value_type: RegistryValueType,
        apply_value: Value,
    },
    RegistryBitmask {
        hive: RegistryHive,
        path: String,
        value_name: String,
        mask: u32,
        set_bits: bool,
        #[serde(default)]
        only_if_exists: bool,
        #[serde(default)]
        vendor_match: Option<String>,
    },
    RegistryGpuClass {
        vendor_match: String,
        value_name: String,
        #[serde(default)]
        only_if_exists: bool,
        apply_value: u32,
        revert_value: u32,
    },
    Service {
        service_name: String,
        apply_startup: ServiceStartup,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TweakDefinition {
    pub id: String,
    pub category: TweakCategory,
    pub os_support: Vec<String>,
    #[serde(default)]
    pub min_build: Option<u32>,
    #[serde(default)]
    pub max_build: Option<u32>,
    #[serde(default)]
    pub hardware_filter: HardwareFilter,
    #[serde(default)]
    pub guard: Option<String>,
    pub risk_level: RiskLevel,
    #[serde(default)]
    pub requires_reboot: bool,
    #[serde(default = "default_true")]
    pub reversible: bool,
    #[serde(default)]
    pub warning: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub impact: ImpactScore,
    pub actions: Vec<TweakAction>,
    pub i18n_key: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TweakManifest {
    pub version: String,
    pub tweaks: Vec<TweakDefinition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileTier {
    Progressive,
    Specialized,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileDefinition {
    pub id: String,
    pub tier: ProfileTier,
    pub risk_level_num: u8,
    pub risk_level: RiskLevel,
    pub accent_color: String,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default)]
    pub requires_double_confirm: bool,
    pub impact: ImpactScore,
    pub tweak_ids: Vec<String>,
    pub i18n_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileManifest {
    pub version: String,
    pub profiles: Vec<ProfileDefinition>,
}

#[derive(Debug, Clone)]
pub struct LoadedManifests {
    pub tweaks: TweakManifest,
    pub profiles: ProfileManifest,
    pub locales: HashMap<String, Value>,
}

pub const EMBEDDED_TWEAKS_JSON: &str = include_str!("../../../manifests/tweaks.json");
pub const EMBEDDED_PROFILES_JSON: &str = include_str!("../../../manifests/profiles.json");
pub const EMBEDDED_ES_JSON: &str = include_str!("../../../manifests/locales/es.json");
pub const EMBEDDED_EN_JSON: &str = include_str!("../../../manifests/locales/en.json");

pub fn load_embedded_manifests() -> Result<LoadedManifests, ManifestError> {
    let tweaks: TweakManifest = serde_json::from_str(EMBEDDED_TWEAKS_JSON)?;
    let profiles: ProfileManifest = serde_json::from_str(EMBEDDED_PROFILES_JSON)?;
    let es: Value = serde_json::from_str(EMBEDDED_ES_JSON)?;
    let en: Value = serde_json::from_str(EMBEDDED_EN_JSON)?;

    let mut locales = HashMap::new();
    locales.insert("es".to_string(), es);
    locales.insert("en".to_string(), en);

    Ok(LoadedManifests {
        tweaks,
        profiles,
        locales,
    })
}
