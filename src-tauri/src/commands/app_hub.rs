use crate::commands::{emit_task_progress, next_task_id, TaskProgressEvent};
use crate::state::AppState;
use package_hub::{
    detect_installed_winget_ids, detect_managers, execute_package_batch_with_progress,
    AppHubCatalog, PackageActionKind, PackageExecutionResult, PackageManagerKind,
};
use tauri::State;

#[tauri::command]
pub async fn get_app_hub_catalog_cmd(
    state: State<'_, AppState>,
) -> Result<AppHubCatalog, String> {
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
pub async fn detect_installed_apps_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let manifest = state.apps_manifest.clone();
    tauri::async_runtime::spawn_blocking(move || detect_installed_winget_ids(&manifest))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn run_package_action_cmd(
    app_ids: Vec<String>,
    manager: PackageManagerKind,
    action: PackageActionKind,
    dry_run: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<PackageExecutionResult, String> {
    let manifest = state.apps_manifest.clone();
    let package_lock = state.package_lock.clone();
    let task_id = next_task_id();
    let task_kind = format!("package_{:?}", action).to_ascii_lowercase();
    tauri::async_runtime::spawn_blocking(move || {
        let _pkg_guard = package_lock
            .try_lock()
            .map_err(|_| "Another package installation or removal batch is already running.".to_string())?;
        Ok(execute_package_batch_with_progress(&app_ids, manager, action, dry_run, &manifest, |u| {
            emit_task_progress(
                Some(&app),
                TaskProgressEvent {
                    task_id: task_id.clone(),
                    task_kind: task_kind.clone(),
                    current: u.index,
                    total: u.total,
                    item_id: u.app_id,
                    item_label: u.app_name,
                    phase: u.phase,
                    success: u.success,
                    detail: u.detail,
                    dry_run: u.dry_run,
                },
            );
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}
