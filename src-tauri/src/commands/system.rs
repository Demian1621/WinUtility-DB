use crate::commands::{emit_task_progress, next_task_id, TaskProgressEvent};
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
use core_engine::network::{
    apply_dns_preset, dns_presets, list_network_adapters, restore_dns_backup, set_adapter_nagle,
    DnsPresetInfo, NetworkAdapterDnsInfo,
};
use core_engine::startup::{list_startup_items, toggle_startup_item, StartupItem};
use core_engine::updates::{
    apply_update_profile, get_updates_status, set_wu_gpu_driver_block, UpdatesStatus,
};
use std::sync::{Arc, Mutex};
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
    dism_lock: Option<Arc<Mutex<()>>>,
) -> Result<MaintenanceActionResult, String> {
    let task_id = next_task_id();
    let rid = repair_id.clone();
    let app_for_block = app.clone();
    let tid_for_block = task_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _dism_guard = match dism_lock.as_ref() {
            Some(lock) => Some(lock.try_lock().map_err(|_| {
                "Another Windows servicing / DISM / ISO operation is already running.".to_string()
            })?),
            None => None,
        };
        emit_task_progress(
            app_for_block.as_ref(),
            TaskProgressEvent {
                task_id: tid_for_block.clone(),
                task_kind: "system_repair".into(),
                current: 1,
                total: 1,
                item_id: rid.clone(),
                item_label: rid.clone(),
                phase: "starting".into(),
                success: None,
                detail: format!("Running {}...", rid),
                dry_run,
            },
        );
        let res = run_repair(&rid, dry_run);
        emit_task_progress(
            app_for_block.as_ref(),
            TaskProgressEvent {
                task_id: tid_for_block,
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
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn run_repair_cmd(
    repair_id: String,
    dry_run: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    run_repair_exec(
        repair_id,
        dry_run,
        Some(app),
        Some(Arc::clone(&state.dism_lock)),
    )
    .await
}

pub(crate) async fn toggle_windows_feature_exec(
    feature_id: String,
    enable: bool,
    dry_run: bool,
    app: Option<tauri::AppHandle>,
    dism_lock: Option<Arc<Mutex<()>>>,
) -> Result<MaintenanceActionResult, String> {
    let task_id = next_task_id();
    let fid = feature_id.clone();
    let app_for_block = app.clone();
    let tid_for_block = task_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _dism_guard = match dism_lock.as_ref() {
            Some(lock) => Some(lock.try_lock().map_err(|_| {
                "Another Windows servicing / DISM / ISO operation is already running.".to_string()
            })?),
            None => None,
        };
        emit_task_progress(
            app_for_block.as_ref(),
            TaskProgressEvent {
                task_id: tid_for_block.clone(),
                task_kind: "windows_feature".into(),
                current: 1,
                total: 1,
                item_id: fid.clone(),
                item_label: fid.clone(),
                phase: "starting".into(),
                success: None,
                detail: format!("Updating feature {}...", fid),
                dry_run,
            },
        );
        let res = toggle_windows_feature(&fid, enable, dry_run);
        emit_task_progress(
            app_for_block.as_ref(),
            TaskProgressEvent {
                task_id: tid_for_block,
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
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn toggle_windows_feature_cmd(
    feature_id: String,
    enable: bool,
    dry_run: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    toggle_windows_feature_exec(
        feature_id,
        enable,
        dry_run,
        Some(app),
        Some(Arc::clone(&state.dism_lock)),
    )
    .await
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
        let utf8_prelude = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $owner = New-Object System.Windows.Forms.Form; $owner.TopMost = $true; $owner.StartPosition = 'Manual'; $owner.Location = New-Object System.Drawing.Point(-32000,-32000); $owner.Size = New-Object System.Drawing.Size(1,1); $owner.ShowInTaskbar = $false;";
        let ps_script = match mode.as_str() {
            "save_file" => format!(
                "{utf8_prelude} try {{ $d = New-Object System.Windows.Forms.SaveFileDialog; $d.Filter = '{safe_filter}'; if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.WriteLine($d.FileName) }} }} finally {{ $owner.Dispose() }}"
            ),
            "folder" => format!(
                "{utf8_prelude} try {{ $d = New-Object System.Windows.Forms.FolderBrowserDialog; if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.WriteLine($d.SelectedPath) }} }} finally {{ $owner.Dispose() }}"
            ),
            _ => format!(
                "{utf8_prelude} try {{ $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '{safe_filter}'; if ($d.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ [Console]::Out.WriteLine($d.FileName) }} }} finally {{ $owner.Dispose() }}"
            ),
        };
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", &ps_script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("File picker exited with {:?}", out.status.code())
            } else {
                err
            });
        }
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
pub async fn apply_update_profile_cmd(
    profile_id: String,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or rollback operation is already running.".to_string()
        })?;
        let reg = WindowsRegistryBackend;
        let opts = ApplyOptions {
            mode: if dry_run {
                ExecutionMode::DryRun
            } else {
                ExecutionMode::Live
            },
            create_backup: create_backup.unwrap_or(true),
            create_restore_point: false,
        };
        apply_update_profile(&profile_id, opts, &reg, &backup_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_wu_gpu_driver_block_cmd(
    block: bool,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or rollback operation is already running.".to_string()
        })?;
        let reg = WindowsRegistryBackend;
        let opts = ApplyOptions {
            mode: if dry_run {
                ExecutionMode::DryRun
            } else {
                ExecutionMode::Live
            },
            create_backup: create_backup.unwrap_or(true),
            create_restore_point: false,
        };
        set_wu_gpu_driver_block(block, opts, &reg, &backup_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_startup_items_cmd() -> Result<Vec<StartupItem>, String> {
    tauri::async_runtime::spawn_blocking(list_startup_items)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn toggle_startup_item_cmd(
    scope: String,
    name: String,
    enable: bool,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || toggle_startup_item(&scope, &name, enable, dry_run))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_network_adapters_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<NetworkAdapterDnsInfo>, String> {
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || list_network_adapters(&backup_dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_dns_presets_cmd() -> Vec<DnsPresetInfo> {
    dns_presets()
}

#[tauri::command]
pub async fn apply_dns_preset_cmd(
    interface_index: u32,
    interface_guid: String,
    preset_id: String,
    enable_doh: bool,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or network operation is already running.".to_string()
        })?;
        apply_dns_preset(
            interface_index,
            &interface_guid,
            &preset_id,
            enable_doh,
            dry_run,
            &backup_dir,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn restore_dns_backup_cmd(
    interface_index: u32,
    interface_guid: String,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or network operation is already running.".to_string()
        })?;
        restore_dns_backup(interface_index, &interface_guid, dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_adapter_nagle_cmd(
    interface_guid: String,
    disable_nagle: bool,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        set_adapter_nagle(&interface_guid, disable_nagle, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?
}
