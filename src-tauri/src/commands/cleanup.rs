use crate::commands::{emit_task_progress, next_task_id, TaskProgressEvent};
use crate::state::AppState;
use cleanup_engine::debloat::{
    list_restorable_core_apps, remove_appx_packages_with_progress, restore_core_app,
    scan_appx_catalog, AppxScanResult, RestorableCoreApp,
};
use cleanup_engine::disk_analyzer::{scan_heavy_folders, HeavyFoldersReport};
use cleanup_engine::manifest::{load_embedded_cleanup_manifest, CleanupProfilePreset};
use cleanup_engine::orphans::{
    perform_orphan_action, run_servicing_action, scan_orphans_and_servicing,
    OrphansServicingResult, ServicingActionResult,
};
use cleanup_engine::scanner::{
    execute_cleanup_with_progress, scan_cleanup_targets, CleanupExecutionOptions,
    CleanupExecutionReport, CleanupExecutionStep, CleanupScanResult,
};
use cleanup_engine::service_guard::WindowsServiceControlBackend;
use std::sync::{Arc, Mutex};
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
    let task_id = next_task_id();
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
                        task_id: task_id.clone(),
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
    let task_id = next_task_id();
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
                        task_id: task_id.clone(),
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

fn normalize_cache_path(p: &std::path::Path) -> String {
    let clean = cleanup_engine::guardrails::strip_verbatim_prefix(p);
    clean
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

pub(crate) fn ensure_orphan_path_cached(
    state: &AppState,
    folder_path: &str,
) -> Result<std::path::PathBuf, String> {
    let validated = cleanup_engine::guardrails::validate_cleanup_path(std::path::Path::new(folder_path))
        .map_err(|e| e.to_string())?;
    if !validated.is_dir() {
        return Err("Orphan target must be an existing directory".into());
    }
    let key = normalize_cache_path(&validated);
    let cache = state.orphan_cache.lock().map_err(|e| e.to_string())?;
    if !cache.iter().any(|cached| cached == &key) {
        return Err(
            "Selected orphan folder was not found in the active scan cache. Run an orphan scan first."
                .into(),
        );
    }
    Ok(validated)
}

#[tauri::command]
pub async fn cleanup_scan_orphans_cmd(
    state: State<'_, AppState>,
) -> Result<OrphansServicingResult, String> {
    let res = tauri::async_runtime::spawn_blocking(scan_orphans_and_servicing)
        .await
        .map_err(|e| e.to_string())?;
    let keys: Vec<String> = res
        .orphan_candidates
        .iter()
        .filter_map(|c| {
            let p = std::path::Path::new(&c.path);
            let canon = std::fs::canonicalize(p).ok()?;
            Some(normalize_cache_path(&canon))
        })
        .collect();
    if let Ok(mut cache) = state.orphan_cache.lock() {
        *cache = keys;
    }
    Ok(res)
}

#[tauri::command]
pub async fn cleanup_orphan_action_cmd(
    folder_path: String,
    action: String,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<ServicingActionResult, String> {
    let validated = ensure_orphan_path_cached(&state, &folder_path)?;
    let validated_str = cleanup_engine::guardrails::strip_verbatim_prefix(&validated)
        .display()
        .to_string();
    tauri::async_runtime::spawn_blocking(move || {
        perform_orphan_action(&validated_str, &action, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) async fn cleanup_servicing_exec(
    action_id: String,
    confirm_destructive: bool,
    dry_run: bool,
    app: Option<tauri::AppHandle>,
    dism_lock: Option<Arc<Mutex<()>>>,
) -> Result<ServicingActionResult, String> {
    let task_id = next_task_id();
    let aid = action_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _dism_guard = match dism_lock.as_ref() {
            Some(lock) => Some(lock.try_lock().map_err(|_| {
                "Another Windows servicing / DISM / ISO operation is already running.".to_string()
            })?),
            None => None,
        };
        emit_task_progress(
            app.as_ref(),
            TaskProgressEvent {
                task_id: task_id.clone(),
                task_kind: "cleanup_servicing".into(),
                current: 1,
                total: 1,
                item_id: aid.clone(),
                item_label: aid.clone(),
                phase: "starting".into(),
                success: None,
                detail: format!("Servicing {}...", aid),
                dry_run,
            },
        );
        let res = run_servicing_action(&aid, confirm_destructive, dry_run);
        emit_task_progress(
            app.as_ref(),
            TaskProgressEvent {
                task_id,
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
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn cleanup_servicing_cmd(
    action_id: String,
    confirm_destructive: bool,
    dry_run: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<ServicingActionResult, String> {
    cleanup_servicing_exec(
        action_id,
        confirm_destructive,
        dry_run,
        Some(app),
        Some(Arc::clone(&state.dism_lock)),
    )
    .await
}

#[tauri::command]
pub fn cleanup_get_profile_preset_cmd(profile_id: String) -> Result<CleanupProfilePreset, String> {
    let mut m = load_embedded_cleanup_manifest().map_err(|e| e.to_string())?;
    m.profile_presets
        .remove(&profile_id)
        .ok_or_else(|| format!("No cleanup preset for profile '{}'", profile_id))
}

#[tauri::command]
pub async fn scan_heavy_folders_cmd(
    root_path: String,
    max_results: Option<usize>,
) -> Result<HeavyFoldersReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_heavy_folders(&root_path, max_results.unwrap_or(15))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_restorable_core_apps_cmd() -> Result<Vec<RestorableCoreApp>, String> {
    tauri::async_runtime::spawn_blocking(list_restorable_core_apps)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_core_app_cmd(
    app_id: String,
    dry_run: bool,
) -> Result<CleanupExecutionStep, String> {
    tauri::async_runtime::spawn_blocking(move || restore_core_app(&app_id, dry_run))
        .await
        .map_err(|e| e.to_string())?
}
