use crate::state::AppState;
use cleanup_engine::debloat::{remove_appx_packages, scan_appx_catalog, AppxScanResult};
use cleanup_engine::manifest::{load_embedded_cleanup_manifest, CleanupProfilePreset};
use cleanup_engine::orphans::{
    perform_orphan_action, run_servicing_action, scan_orphans_and_servicing,
    OrphansServicingResult, ServicingActionResult,
};
use cleanup_engine::scanner::{
    execute_cleanup, scan_cleanup_targets, CleanupExecutionOptions, CleanupExecutionReport,
    CleanupScanResult,
};
use cleanup_engine::service_guard::WindowsServiceControlBackend;
use tauri::State;

#[tauri::command]
pub async fn cleanup_scan_cmd(state: State<'_, AppState>) -> Result<CleanupScanResult, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || scan_cleanup_targets(&system))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cleanup_execute_cmd(
    target_ids: Vec<String>,
    dry_run: bool,
    schedule_locked_on_reboot: bool,
    state: State<'_, AppState>,
) -> Result<CleanupExecutionReport, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let svc = WindowsServiceControlBackend;
        execute_cleanup(
            &target_ids,
            CleanupExecutionOptions {
                dry_run,
                schedule_locked_on_reboot,
            },
            &system,
            &svc,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cleanup_scan_appx_cmd(state: State<'_, AppState>) -> Result<AppxScanResult, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || scan_appx_catalog(&system))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cleanup_remove_appx_cmd(
    package_ids: Vec<String>,
    allow_onedrive_with_files: bool,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<CleanupExecutionReport, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || {
        remove_appx_packages(&package_ids, allow_onedrive_with_files, dry_run, &system)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cleanup_scan_orphans_cmd() -> Result<OrphansServicingResult, String> {
    tauri::async_runtime::spawn_blocking(scan_orphans_and_servicing)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn cleanup_orphan_action_cmd(
    folder_path: String,
    action: String,
    dry_run: bool,
) -> Result<ServicingActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        perform_orphan_action(&folder_path, &action, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cleanup_servicing_cmd(
    action_id: String,
    confirm_destructive: bool,
    dry_run: bool,
) -> Result<ServicingActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run_servicing_action(&action_id, confirm_destructive, dry_run)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cleanup_get_profile_preset_cmd(profile_id: String) -> Result<CleanupProfilePreset, String> {
    let mut m = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    m.profile_presets
        .remove(&profile_id)
        .ok_or_else(|| format!("No cleanup preset for profile '{}'", profile_id))
}
