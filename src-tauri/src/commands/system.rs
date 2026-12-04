use crate::commands::{emit_task_progress, TaskProgressEvent};
use crate::state::AppState;
use core_engine::backends::WindowsRegistryBackend;
use core_engine::executor::{ApplyOptions, ApplyResult, ExecutionMode};
use core_engine::maintenance::{
    clean_shader_caches, create_restore_point, list_defender_exclusions, list_restore_points,
    manage_defender_exclusion, open_legacy_panel, probe_bcd_timer_status, probe_ssd_trim_status,
    probe_windows_features, run_repair, scan_shader_caches, toggle_windows_feature,
    BcdTimerStatus, MaintenanceActionResult, ShaderCacheTarget, SsdTrimStatus, SystemRestorePoint,
    WindowsFeatureState,
};
use core_engine::updates::{
    apply_update_profile, get_updates_status, set_wu_gpu_driver_block, UpdatesStatus,
};
use tauri::State;

#[tauri::command]
pub async fn scan_shader_caches_cmd() -> Result<Vec<ShaderCacheTarget>, String> {
    tauri::async_runtime::spawn_blocking(scan_shader_caches)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clean_shader_caches_cmd(
    target_ids: Vec<String>,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || clean_shader_caches(&target_ids, dry_run))
        .await
        .map_err(|e| e.to_string())
}

pub(crate) async fn run_repair_exec(
    repair_id: String,
    dry_run: bool,
    app: Option<tauri::AppHandle>,
) -> Result<MaintenanceActionResult, String> {
    emit_task_progress(
        app.as_ref(),
        TaskProgressEvent {
            task_kind: "system_repair".into(),
            current: 1,
            total: 1,
            item_id: repair_id.clone(),
            item_label: repair_id.clone(),
            phase: "starting".into(),
            success: None,
            detail: format!("Running {}...", repair_id),
            dry_run,
        },
    );
    let rid = repair_id.clone();
    let res = tauri::async_runtime::spawn_blocking(move || run_repair(&rid, dry_run))
        .await
        .map_err(|e| e.to_string())?;
    emit_task_progress(
        app.as_ref(),
        TaskProgressEvent {
            task_kind: "system_repair".into(),
            current: 1,
            total: 1,
            item_id: res.action_id.clone(),
            item_label: res.action_id.clone(),
            phase: "done".into(),
            success: Some(res.success),
            detail: res.summary.clone(),
            dry_run: res.dry_run,
        },
    );
    Ok(res)
}

#[tauri::command]
pub async fn run_repair_cmd(
    repair_id: String,
    dry_run: bool,
    app: tauri::AppHandle,
) -> Result<MaintenanceActionResult, String> {
    run_repair_exec(repair_id, dry_run, Some(app)).await
}

pub(crate) async fn toggle_windows_feature_exec(
    feature_id: String,
    enable: bool,
    dry_run: bool,
    app: Option<tauri::AppHandle>,
) -> Result<MaintenanceActionResult, String> {
    emit_task_progress(
        app.as_ref(),
        TaskProgressEvent {
            task_kind: "windows_feature".into(),
            current: 1,
            total: 1,
            item_id: feature_id.clone(),
            item_label: feature_id.clone(),
            phase: "starting".into(),
            success: None,
            detail: format!("Updating feature {}...", feature_id),
            dry_run,
        },
    );
    let fid = feature_id.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        toggle_windows_feature(&fid, enable, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?;
    emit_task_progress(
        app.as_ref(),
        TaskProgressEvent {
            task_kind: "windows_feature".into(),
            current: 1,
            total: 1,
            item_id: res.action_id.clone(),
            item_label: res.action_id.clone(),
            phase: "done".into(),
            success: Some(res.success),
            detail: res.summary.clone(),
            dry_run: res.dry_run,
        },
    );
    Ok(res)
}

#[tauri::command]
pub async fn toggle_windows_feature_cmd(
    feature_id: String,
    enable: bool,
    dry_run: bool,
    app: tauri::AppHandle,
) -> Result<MaintenanceActionResult, String> {
    toggle_windows_feature_exec(feature_id, enable, dry_run, Some(app)).await
}

#[tauri::command]
pub fn open_legacy_panel_cmd(panel_id: String) -> Result<(), String> {
    open_legacy_panel(&panel_id)
}

#[tauri::command]
pub fn probe_windows_features_cmd() -> Vec<WindowsFeatureState> {
    probe_windows_features()
}

#[tauri::command]
pub async fn list_restore_points_cmd() -> Result<Vec<SystemRestorePoint>, String> {
    tauri::async_runtime::spawn_blocking(list_restore_points)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn create_restore_point_cmd(
    label: String,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || create_restore_point(&label, dry_run))
        .await
        .map_err(|e| e.to_string())
}

pub(crate) fn validate_winforms_filter(raw: Option<String>) -> String {
    let sanitized: String = raw
        .unwrap_or_default()
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, ' ' | '*' | '.' | '(' | ')' | '|' | '_' | '-' | ';')
        })
        .take(128)
        .collect();
    let parts: Vec<&str> = sanitized.split('|').collect();
    let valid_pairs = parts.len() >= 2
        && parts.len().is_multiple_of(2)
        && parts.iter().all(|s| !s.trim().is_empty());
    if valid_pairs {
        sanitized
    } else {
        "All files (*.*)|*.*".to_string()
    }
}

#[tauri::command]
pub async fn pick_path_cmd(mode: String, filter: Option<String>) -> Result<Option<String>, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    tauri::async_runtime::spawn_blocking(move || {
        let safe_filter = validate_winforms_filter(filter);
        let ps_script = match mode.as_str() {
            "save_file" => format!(
                "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.SaveFileDialog; $d.Filter = '{}'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ $d.FileName }}",
                safe_filter
            ),
            "folder" => "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { $d.SelectedPath }".to_string(),
            _ => format!(
                "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '{}'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ $d.FileName }}",
                safe_filter
            ),
        };
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &ps_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if picked.is_empty() {
            Ok(None)
        } else {
            Ok(Some(picked))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn probe_ssd_trim_cmd() -> Result<SsdTrimStatus, String> {
    tauri::async_runtime::spawn_blocking(probe_ssd_trim_status)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn probe_bcd_timer_cmd() -> Result<BcdTimerStatus, String> {
    tauri::async_runtime::spawn_blocking(probe_bcd_timer_status)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_defender_exclusions_cmd() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(list_defender_exclusions)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn manage_defender_exclusion_cmd(
    folder: String,
    add: bool,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || manage_defender_exclusion(&folder, add, dry_run))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_updates_status_cmd() -> UpdatesStatus {
    let reg = WindowsRegistryBackend;
    get_updates_status(&reg)
}

#[tauri::command]
pub fn apply_update_profile_cmd(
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
pub fn set_wu_gpu_driver_block_cmd(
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
