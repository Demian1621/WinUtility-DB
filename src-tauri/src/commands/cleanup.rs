use crate::commands::{emit_task_progress, TaskProgressEvent};
use crate::state::AppState;
use cleanup_engine::debloat::{
    remove_appx_packages_with_progress, scan_appx_catalog, AppxScanResult,
};
use cleanup_engine::manifest::{load_embedded_cleanup_manifest, CleanupProfilePreset};
use cleanup_engine::orphans::{
    perform_orphan_action, run_servicing_action, scan_orphans_and_servicing,
    OrphansServicingResult, ServicingActionResult,
};
use cleanup_engine::scanner::{
    execute_cleanup_with_progress, scan_cleanup_targets, CleanupExecutionOptions,
    CleanupExecutionReport, CleanupScanResult,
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
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<CleanupExecutionReport, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let svc = WindowsServiceControlBackend;
        execute_cleanup_with_progress(
            &target_ids,
            CleanupExecutionOptions {
                dry_run,
                schedule_locked_on_reboot,
            },
            &system,
            &svc,
            |u| {
                emit_task_progress(
                    Some(&app),
                    TaskProgressEvent {
                        task_kind: "cleanup_files".into(),
                        current: u.index,
                        total: u.total,
                        item_id: u.target_id.clone(),
                        item_label: u.target_id,
                        phase: u.phase,
                        success: u.success,
                        detail: u.detail,
                        dry_run: u.dry_run,
                    },
                );
            },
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
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<CleanupExecutionReport, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || {
        remove_appx_packages_with_progress(
            &package_ids,
            allow_onedrive_with_files,
            dry_run,
            &system,
            |u| {
                emit_task_progress(
                    Some(&app),
                    TaskProgressEvent {
                        task_kind: "appx_debloat".into(),
                        current: u.index,
                        total: u.total,
                        item_id: u.item_id.clone(),
                        item_label: u.item_id,
                        phase: u.phase,
                        success: u.success,
                        detail: u.detail,
                        dry_run: u.dry_run,
                    },
                );
            },
        )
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

pub(crate) async fn cleanup_servicing_exec(
    action_id: String,
    confirm_destructive: bool,
    dry_run: bool,
    app: Option<tauri::AppHandle>,
) -> Result<ServicingActionResult, String> {
    emit_task_progress(
        app.as_ref(),
        TaskProgressEvent {
            task_kind: "cleanup_servicing".into(),
            current: 1,
            total: 1,
            item_id: action_id.clone(),
            item_label: action_id.clone(),
            phase: "starting".into(),
            success: None,
            detail: format!("Servicing {}...", action_id),
            dry_run,
        },
    );
    let aid = action_id.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        run_servicing_action(&aid, confirm_destructive, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?;
    emit_task_progress(
        app.as_ref(),
        TaskProgressEvent {
            task_kind: "cleanup_servicing".into(),
            current: 1,
            total: 1,
            item_id: res.action_id.clone(),
            item_label: res.action_id.clone(),
            phase: "done".into(),
            success: Some(res.success),
            detail: format!("{} {}", res.summary, res.detail).trim().to_string(),
            dry_run: res.dry_run,
        },
    );
    Ok(res)
}

#[tauri::command]
pub async fn cleanup_servicing_cmd(
    action_id: String,
    confirm_destructive: bool,
    dry_run: bool,
    app: tauri::AppHandle,
) -> Result<ServicingActionResult, String> {
    cleanup_servicing_exec(action_id, confirm_destructive, dry_run, Some(app)).await
}

#[tauri::command]
pub fn cleanup_get_profile_preset_cmd(profile_id: String) -> Result<CleanupProfilePreset, String> {
    let mut m = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    m.profile_presets
        .remove(&profile_id)
        .ok_or_else(|| format!("No cleanup preset for profile '{}'", profile_id))
}
