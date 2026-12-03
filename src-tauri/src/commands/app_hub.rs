use crate::state::AppState;
use package_hub::{
    detect_installed_winget_ids, detect_managers, execute_package_batch, AppHubCatalog,
    PackageActionKind, PackageExecutionResult, PackageManagerKind,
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
    state: State<'_, AppState>,
) -> Result<PackageExecutionResult, String> {
    let manifest = state.apps_manifest.clone();
    tauri::async_runtime::spawn_blocking(move || {
        execute_package_batch(&app_ids, manager, action, dry_run, &manifest)
    })
    .await
    .map_err(|e| e.to_string())
}
