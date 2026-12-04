use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use thiserror::Error;

pub const EMBEDDED_CLEANUP_TARGETS_JSON: &str =
    include_str!("../../../manifests/cleanup_targets.json");

#[derive(Debug, Error)]
pub enum CleanupManifestError {
    #[error("Failed to parse cleanup_targets.json: {0}")]
    Parse(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetI18nText {
    pub name: String,
    pub info_drawer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupTargetDef {
    pub id: String,
    pub category: String,
    pub level: u8,
    pub risk_level: String,
    pub default_selected: bool,
    pub requires_admin: bool,
    #[serde(default)]
    pub requires_service_stop: Vec<String>,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub min_age_hours: u64,
    #[serde(default = "default_true")]
    pub skip_reparse_points: bool,
    #[serde(default)]
    pub special_kind: Option<String>,
    pub i18n: HashMap<String, TargetI18nText>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppxI18nText {
    pub name: String,
    pub desc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppxPolicyAction {
    pub path: String,
    pub name: String,
    pub dword: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppxCatalogEntry {
    pub id: String,
    pub tier: u8,
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub default_selected: bool,
    #[serde(default)]
    pub onedrive_sync_guard: bool,
    #[serde(default)]
    pub special_removal: Option<String>,
    #[serde(default)]
    pub policy_actions: Vec<AppxPolicyAction>,
    pub i18n: HashMap<String, AppxI18nText>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupProfilePreset {
    #[serde(default)]
    pub target_ids: Vec<String>,
    #[serde(default)]
    pub appx_ids: Vec<String>,
    #[serde(default)]
    pub servicing_actions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupManifest {
    pub schema_version: String,
    pub targets: Vec<CleanupTargetDef>,
    pub appx_catalog: Vec<AppxCatalogEntry>,
    pub profile_presets: HashMap<String, CleanupProfilePreset>,
}

pub fn load_embedded_cleanup_manifest() -> Result<CleanupManifest, CleanupManifestError> {
    Ok(serde_json::from_str(EMBEDDED_CLEANUP_TARGETS_JSON)?)
}

pub fn expand_env_path(template: &str) -> PathBuf {
    let local_app = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Local"))
        .to_string_lossy()
        .to_string();
    let appdata = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Roaming"))
        .to_string_lossy()
        .to_string();
    let userprofile = dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"))
        .to_string_lossy()
        .to_string();
    let temp = std::env::temp_dir().to_string_lossy().to_string();
    let program_data = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());

    let expanded = template
        .replace("%TEMP%", &temp)
        .replace("%TMP%", &temp)
        .replace("%LOCALAPPDATA%", &local_app)
        .replace("%APPDATA%", &appdata)
        .replace("%USERPROFILE%", &userprofile)
        .replace("%ProgramData%", &program_data)
        .replace("%PROGRAMDATA%", &program_data);

    PathBuf::from(expanded)
}
