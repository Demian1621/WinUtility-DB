use core_engine::backends::{WindowsRegistryBackend, WindowsServiceBackend};
use core_engine::evaluator::{evaluate_tweak, preview_profile, EvaluatedTweak, ProfilePreview};
use core_engine::executor::{
    apply_tweaks, export_selection_json, import_selection_json, rollback_all_active,
    rollback_snapshot, ApplyOptions, ApplyResult, BatchRollbackResult, ExecutionMode,
    ExportedConfig, RollbackResult,
};
use core_engine::hardware_controls::{
    list_gpu_preferences, set_cpu_boost_mode, set_gpu_preference, set_mpo_mode, set_pci_msi_mode,
    GpuPreferenceEntry, MpoTarget,
};
use core_engine::maintenance::{
    clean_shader_caches, open_legacy_panel, run_repair, scan_shader_caches, toggle_windows_feature,
    MaintenanceActionResult, ShaderCacheTarget,
};
use core_engine::manifest::{load_embedded_manifests, LoadedManifests, ProfileDefinition, TweakDefinition};
use core_engine::snapshot::{default_backup_dir, list_snapshots, SessionSnapshot};
use core_engine::updates::{
    apply_update_profile, get_updates_status, set_wu_gpu_driver_block, UpdatesStatus,
};
use hardware_probe::pci_msi::{probe_msi_devices, PciMsiDevice};
use hardware_probe::{probe_system, SystemProfile};
use iso_studio::{
    build_custom_iso, detect_iso_tools, export_autounattend_file, generate_autounattend_xml,
    verify_iso_sha256, IsoBuildConfig, IsoBuildResult, IsoToolStatus, IsoVerifyResult,
};
use package_hub::{
    detect_installed_winget_ids, detect_managers, execute_package_batch,
    load_embedded_apps_manifest, AppHubCatalog, AppsManifest, PackageActionKind,
    PackageExecutionResult, PackageManagerKind,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

pub struct AppState {
    pub system: Mutex<SystemProfile>,
    pub manifests: LoadedManifests,
    pub apps_manifest: AppsManifest,
    pub backup_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapPayload {
    pub system: SystemProfile,
    pub tweaks: Vec<TweakDefinition>,
    pub evaluated: Vec<EvaluatedTweak>,
    pub profiles: Vec<ProfileDefinition>,
    pub locales: HashMap<String, Value>,
    pub snapshots: Vec<SessionSnapshot>,
    pub default_dry_run: bool,
    pub backup_dir: String,
    pub default_lang: String,
}

fn detect_windows_default_lang() -> String {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(k) = hkcu.open_subkey("Control Panel\\International") {
        if let Ok(locale) = k.get_value::<String, _>("LocaleName") {
            if locale.to_ascii_lowercase().starts_with("es") {
                return "es".to_string();
            }
        }
    }
    "en".to_string()
}

fn check_webview2_installed() -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let sub = "Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    let paths = [
        hklm.open_subkey(format!("SOFTWARE\\WOW6432Node\\{}", sub)),
        hklm.open_subkey(format!("SOFTWARE\\{}", sub)),
        hkcu.open_subkey(format!("Software\\{}", sub)),
    ];

    paths.into_iter().any(|res| {
        res.and_then(|k| k.get_value::<String, _>("pv"))
            .map(|pv| !pv.is_empty() && pv != "0.0.0.0")
            .unwrap_or(false)
    })
}

fn evaluate_all(system: &SystemProfile, manifests: &LoadedManifests) -> Vec<EvaluatedTweak> {
    let reg = WindowsRegistryBackend;
    let svc = WindowsServiceBackend;
    manifests
        .tweaks
        .tweaks
        .iter()
        .map(|t| evaluate_tweak(t, system, &reg, &svc))
        .collect()
}

#[tauri::command]
fn get_app_bootstrap(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let evaluated = evaluate_all(&system, &state.manifests);
    let snapshots = list_snapshots(&state.backup_dir).map_err(|e| e.to_string())?;

    Ok(BootstrapPayload {
        system,
        tweaks: state.manifests.tweaks.tweaks.clone(),
        evaluated,
        profiles: state.manifests.profiles.profiles.clone(),
        locales: state.manifests.locales.clone(),
        snapshots,
        default_dry_run: cfg!(debug_assertions),
        backup_dir: state.backup_dir.display().to_string(),
        default_lang: detect_windows_default_lang(),
    })
}

#[tauri::command]
fn refresh_system_profile(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let fresh = probe_system();
    {
        let mut guard = state.system.lock().map_err(|e| e.to_string())?;
        *guard = fresh.clone();
    }
    let evaluated = evaluate_all(&fresh, &state.manifests);
    let snapshots = list_snapshots(&state.backup_dir).map_err(|e| e.to_string())?;

    Ok(BootstrapPayload {
        system: fresh,
        tweaks: state.manifests.tweaks.tweaks.clone(),
        evaluated,
        profiles: state.manifests.profiles.profiles.clone(),
        locales: state.manifests.locales.clone(),
        snapshots,
        default_dry_run: cfg!(debug_assertions),
        backup_dir: state.backup_dir.display().to_string(),
        default_lang: detect_windows_default_lang(),
    })
}

#[tauri::command]
fn preview_profile_cmd(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<ProfilePreview, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let reg = WindowsRegistryBackend;
    let svc = WindowsServiceBackend;
    preview_profile(&profile_id, &system, &state.manifests, &reg, &svc)
        .ok_or_else(|| format!("Profile '{}' not found", profile_id))
}

#[tauri::command]
fn apply_tweaks_cmd(
    tweak_ids: Vec<String>,
    session_label: String,
    dry_run: bool,
    create_backup: Option<bool>,
    create_restore_point: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let reg = WindowsRegistryBackend;
    let svc = WindowsServiceBackend;
    let mode = if dry_run {
        ExecutionMode::DryRun
    } else {
        ExecutionMode::Live
    };
    let options = ApplyOptions {
        mode,
        create_backup: create_backup.unwrap_or(true),
        create_restore_point: create_restore_point.unwrap_or(false),
    };
    apply_tweaks(
        &tweak_ids,
        &session_label,
        options,
        &system,
        &state.manifests,
        &reg,
        &svc,
        &state.backup_dir,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_snapshots_cmd(state: State<'_, AppState>) -> Result<Vec<SessionSnapshot>, String> {
    list_snapshots(&state.backup_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn rollback_snapshot_cmd(
    snapshot_id: String,
    state: State<'_, AppState>,
) -> Result<RollbackResult, String> {
    let reg = WindowsRegistryBackend;
    let svc = WindowsServiceBackend;
    rollback_snapshot(&snapshot_id, &reg, &svc, &state.backup_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn rollback_all_active_cmd(
    dry_run_only: Option<bool>,
    state: State<'_, AppState>,
) -> Result<BatchRollbackResult, String> {
    let reg = WindowsRegistryBackend;
    let svc = WindowsServiceBackend;
    rollback_all_active(dry_run_only, &reg, &svc, &state.backup_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn export_config_cmd(
    profile_id: Option<String>,
    tweak_ids: Vec<String>,
) -> Result<String, String> {
    export_selection_json(profile_id, tweak_ids).map_err(|e| e.to_string())
}

#[tauri::command]
fn import_config_cmd(raw_json: String) -> Result<ExportedConfig, String> {
    import_selection_json(&raw_json).map_err(|e| e.to_string())
}

// --- Phase 3: App Hub ---

#[tauri::command]
async fn get_app_hub_catalog_cmd(state: State<'_, AppState>) -> Result<AppHubCatalog, String> {
    let manifest = state.apps_manifest.clone();
    tauri::async_runtime::spawn_blocking(move || AppHubCatalog {
        managers: detect_managers(),
        packs: manifest.packs.clone(),
        apps: manifest.apps.clone(),
        installed_app_ids: Vec::new(),
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn detect_installed_apps_cmd(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let manifest = state.apps_manifest.clone();
    tauri::async_runtime::spawn_blocking(move || detect_installed_winget_ids(&manifest))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_package_action_cmd(
    app_ids: Vec<String>,
    manager: PackageManagerKind,
    action: PackageActionKind,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<PackageExecutionResult, String> {
    let manifest = state.apps_manifest.clone();
    tauri::async_runtime::spawn_blocking(move || {
        execute_package_batch(&app_ids, manager, action, dry_run, &manifest)
    })
    .await
    .map_err(|e| e.to_string())
}

// --- Phase 3: Deep Hardware Controls ---

#[tauri::command]
async fn get_pci_msi_devices_cmd() -> Result<Vec<PciMsiDevice>, String> {
    tauri::async_runtime::spawn_blocking(probe_msi_devices)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_mpo_mode_cmd(
    target: MpoTarget,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let reg = WindowsRegistryBackend;
    let opts = ApplyOptions {
        mode: if dry_run { ExecutionMode::DryRun } else { ExecutionMode::Live },
        create_backup: create_backup.unwrap_or(true),
        create_restore_point: false,
    };
    set_mpo_mode(target, opts, &reg, &state.backup_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_cpu_boost_mode_cmd(
    ac_mode: u32,
    dc_mode: u32,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let reg = WindowsRegistryBackend;
    let opts = ApplyOptions {
        mode: if dry_run { ExecutionMode::DryRun } else { ExecutionMode::Live },
        create_backup: create_backup.unwrap_or(true),
        create_restore_point: false,
    };
    set_cpu_boost_mode(ac_mode, dc_mode, opts, &reg, &state.backup_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_pci_msi_mode_cmd(
    reg_path: String,
    enabled: bool,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let reg = WindowsRegistryBackend;
    let opts = ApplyOptions {
        mode: if dry_run { ExecutionMode::DryRun } else { ExecutionMode::Live },
        create_backup: create_backup.unwrap_or(true),
        create_restore_point: false,
    };
    set_pci_msi_mode(&reg_path, enabled, opts, &reg, &state.backup_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_gpu_preferences_cmd() -> Vec<GpuPreferenceEntry> {
    list_gpu_preferences()
}

#[tauri::command]
fn set_gpu_preference_cmd(
    exe_path: String,
    preference: u32,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let reg = WindowsRegistryBackend;
    let opts = ApplyOptions {
        mode: if dry_run { ExecutionMode::DryRun } else { ExecutionMode::Live },
        create_backup: create_backup.unwrap_or(true),
        create_restore_point: false,
    };
    set_gpu_preference(&exe_path, preference, opts, &reg, &state.backup_dir)
        .map_err(|e| e.to_string())
}

// --- Phase 3: Maintenance, Shader Cache, Features & Legacy Panels ---

#[tauri::command]
async fn scan_shader_caches_cmd() -> Result<Vec<ShaderCacheTarget>, String> {
    tauri::async_runtime::spawn_blocking(scan_shader_caches)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn clean_shader_caches_cmd(
    target_ids: Vec<String>,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || clean_shader_caches(&target_ids, dry_run))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_repair_cmd(
    repair_id: String,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || run_repair(&repair_id, dry_run))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn toggle_windows_feature_cmd(
    feature_id: String,
    enable: bool,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        toggle_windows_feature(&feature_id, enable, dry_run)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_legacy_panel_cmd(panel_id: String) -> Result<(), String> {
    open_legacy_panel(&panel_id)
}

// --- Phase 3: Windows Update Control ---

#[tauri::command]
fn get_updates_status_cmd() -> UpdatesStatus {
    let reg = WindowsRegistryBackend;
    get_updates_status(&reg)
}

#[tauri::command]
fn apply_update_profile_cmd(
    profile_id: String,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let reg = WindowsRegistryBackend;
    let opts = ApplyOptions {
        mode: if dry_run { ExecutionMode::DryRun } else { ExecutionMode::Live },
        create_backup: create_backup.unwrap_or(true),
        create_restore_point: false,
    };
    apply_update_profile(&profile_id, opts, &reg, &state.backup_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_wu_gpu_driver_block_cmd(
    block: bool,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let reg = WindowsRegistryBackend;
    let opts = ApplyOptions {
        mode: if dry_run { ExecutionMode::DryRun } else { ExecutionMode::Live },
        create_backup: create_backup.unwrap_or(true),
        create_restore_point: false,
    };
    set_wu_gpu_driver_block(block, opts, &reg, &state.backup_dir).map_err(|e| e.to_string())
}

// --- Phase 4: ISO Studio ---

#[tauri::command]
async fn get_iso_tools_status_cmd() -> Result<IsoToolStatus, String> {
    tauri::async_runtime::spawn_blocking(detect_iso_tools)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn verify_iso_sha256_cmd(
    iso_path: String,
    expected_sha256: Option<String>,
) -> Result<IsoVerifyResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        verify_iso_sha256(std::path::Path::new(&iso_path), expected_sha256.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn preview_autounattend_cmd(config: IsoBuildConfig) -> String {
    generate_autounattend_xml(&config)
}

#[tauri::command]
fn export_autounattend_cmd(
    config: IsoBuildConfig,
    output_path: String,
) -> Result<String, String> {
    export_autounattend_file(&config, std::path::Path::new(&output_path)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn build_custom_iso_cmd(
    config: IsoBuildConfig,
    dry_run: bool,
) -> Result<IsoBuildResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        build_custom_iso(&config, dry_run).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("info")
        .try_init();

    if !check_webview2_installed() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        unsafe {
            MessageBoxW(
                None,
                w!("Microsoft Edge WebView2 Runtime no está instalado en este equipo.\n\nDescárgalo desde: https://developer.microsoft.com/en-us/microsoft-edge/webview2/"),
                w!("WinForge — WebView2 Requerido"),
                MB_OK | MB_ICONERROR,
            );
        }
        return;
    }

    let manifests = load_embedded_manifests().expect("Failed to load embedded manifests");
    let apps_manifest = load_embedded_apps_manifest().expect("Failed to load apps manifest");
    let system = probe_system();
    let backup_dir = default_backup_dir();

    tauri::Builder::default()
        .manage(AppState {
            system: Mutex::new(system),
            manifests,
            apps_manifest,
            backup_dir,
        })
        .invoke_handler(tauri::generate_handler![
            get_app_bootstrap,
            refresh_system_profile,
            preview_profile_cmd,
            apply_tweaks_cmd,
            list_snapshots_cmd,
            rollback_snapshot_cmd,
            rollback_all_active_cmd,
            export_config_cmd,
            import_config_cmd,
            get_app_hub_catalog_cmd,
            detect_installed_apps_cmd,
            run_package_action_cmd,
            get_pci_msi_devices_cmd,
            set_mpo_mode_cmd,
            set_cpu_boost_mode_cmd,
            set_pci_msi_mode_cmd,
            list_gpu_preferences_cmd,
            set_gpu_preference_cmd,
            scan_shader_caches_cmd,
            clean_shader_caches_cmd,
            run_repair_cmd,
            toggle_windows_feature_cmd,
            open_legacy_panel_cmd,
            get_updates_status_cmd,
            apply_update_profile_cmd,
            set_wu_gpu_driver_block_cmd,
            get_iso_tools_status_cmd,
            verify_iso_sha256_cmd,
            preview_autounattend_cmd,
            export_autounattend_cmd,
            build_custom_iso_cmd,
        ])
        .run(tauri::generate_context!())
        .expect("error while running WinForge Tauri application");
}
