use crate::state::AppState;
use iso_studio::{
    build_custom_iso, detect_iso_tools, export_autounattend_file, generate_autounattend_xml,
    verify_iso_sha256, IsoBuildConfig, IsoBuildResult, IsoToolStatus, IsoVerifyResult,
};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::State;

#[tauri::command]
pub async fn get_iso_tools_status_cmd() -> Result<IsoToolStatus, String> {
    tauri::async_runtime::spawn_blocking(detect_iso_tools)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn verify_iso_sha256_cmd(
    iso_path: String,
    expected_sha256: Option<String>,
) -> Result<IsoVerifyResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        verify_iso_sha256(Path::new(&iso_path), expected_sha256.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn preview_autounattend_cmd(config: IsoBuildConfig) -> String {
    generate_autounattend_xml(&config)
}

#[tauri::command]
pub fn export_autounattend_cmd(
    config: IsoBuildConfig,
    output_path: String,
) -> Result<String, String> {
    export_autounattend_file(&config, Path::new(&output_path)).map_err(|e| e.to_string())
}

pub(crate) async fn build_custom_iso_exec(
    config: IsoBuildConfig,
    dry_run: bool,
    dism_lock: Option<Arc<Mutex<()>>>,
) -> Result<IsoBuildResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _dism_guard = match dism_lock.as_ref() {
            Some(lock) => Some(lock.try_lock().map_err(|_| {
                "Another Windows servicing / DISM / ISO operation is already running.".to_string()
            })?),
            None => None,
        };
        build_custom_iso(&config, dry_run).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn build_custom_iso_cmd(
    config: IsoBuildConfig,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<IsoBuildResult, String> {
    build_custom_iso_exec(config, dry_run, Some(Arc::clone(&state.dism_lock))).await
}
