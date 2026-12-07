use crate::commands::{emit_task_progress, next_task_id, TaskProgressEvent};
use crate::state::{evaluate_all, AppState};
use core_engine::backends::WindowsRegistryBackend;
use core_engine::evaluator::{CompatibilityState, LiveApplyState};
use core_engine::executor::{ApplyOptions, ApplyResult, ExecutionMode};
use core_engine::gpo_audit::{remove_gpo_policies, scan_gpo_policies, GpoPolicyEntry};
use core_engine::health_snapshot::{
    build_and_save_health_snapshot, delete_health_snapshot, list_health_snapshots,
    HealthMetricSnapshot, HealthSnapshotInput,
};
use core_engine::hosts_blocker::{
    apply_hosts_profiles, get_hosts_blocker_status, restore_original_hosts, HostsBlockerStatus,
};
use core_engine::maintenance::{
    clean_shader_caches, create_restore_point, list_defender_exclusions, list_restore_points,
    manage_defender_exclusion, open_legacy_panel, probe_bcd_timer_status, probe_ssd_trim_status,
    probe_windows_features, run_repair, scan_shader_caches, toggle_windows_feature,
    BcdTimerStatus, MaintenanceActionResult, ShaderCacheTarget, SsdTrimStatus, SystemRestorePoint,
    WindowsFeatureState,
};
use core_engine::manifest::{RegistryHive, ServiceStartup};
use core_engine::network::{
    apply_dns_preset, apply_tcp_stack_profile, benchmark_dns_presets, dns_presets,
    list_network_adapters, probe_tcp_stack_status, restore_dns_backup, set_adapter_nagle,
    DnsBenchmarkEntry, DnsPresetInfo, NetworkAdapterDnsInfo, TcpStackStatus,
};
use core_engine::nic_tweaks::{
    apply_nic_low_latency_preset, list_nic_hardware_adapters, restore_nic_defaults,
    NicHardwareAdapter,
};
use core_engine::services_mgr::{
    apply_recommended_services_preset, list_managed_services, set_managed_service_startup,
    ManagedServiceEntry,
};
use core_engine::startup::{list_startup_items, toggle_startup_item, StartupItem};
use core_engine::tasks_mgr::{
    apply_recommended_tasks_preset, list_managed_tasks, set_managed_task_enabled, ManagedTaskEntry,
};
use core_engine::updates::{
    apply_update_profile, get_updates_status, set_wu_gpu_driver_block, UpdatesStatus,
};
use hardware_probe::gpu::RebarStatus;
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

#[tauri::command]
pub async fn benchmark_dns_presets_cmd() -> Result<Vec<DnsBenchmarkEntry>, String> {
    tauri::async_runtime::spawn_blocking(benchmark_dns_presets)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn probe_tcp_stack_status_cmd() -> Result<TcpStackStatus, String> {
    tauri::async_runtime::spawn_blocking(probe_tcp_stack_status)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_tcp_stack_profile_cmd(
    profile: String,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let tx_lock = state.tx_lock.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or network operation is already running.".to_string()
        })?;
        apply_tcp_stack_profile(&profile, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_managed_services_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<ManagedServiceEntry>, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || list_managed_services(&system))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_managed_service_startup_cmd(
    service_name: String,
    startup: String,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let parsed_startup = match startup.trim().to_ascii_lowercase().as_str() {
        "automatic" => ServiceStartup::Automatic,
        "manual" => ServiceStartup::Manual,
        "disabled" => ServiceStartup::Disabled,
        other => return Err(format!("Unsupported service startup mode '{}'", other)),
    };
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or rollback operation is already running.".to_string()
        })?;
        set_managed_service_startup(&service_name, parsed_startup, &system, dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn apply_recommended_services_preset_cmd(
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or rollback operation is already running.".to_string()
        })?;
        apply_recommended_services_preset(&system, dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_managed_tasks_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<ManagedTaskEntry>, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    tauri::async_runtime::spawn_blocking(move || list_managed_tasks(&system))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_managed_task_enabled_cmd(
    task_id: String,
    enable: bool,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let tx_lock = state.tx_lock.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or scheduled-task operation is already running.".to_string()
        })?;
        set_managed_task_enabled(&task_id, enable, &system, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn apply_recommended_tasks_preset_cmd(
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let tx_lock = state.tx_lock.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or scheduled-task operation is already running.".to_string()
        })?;
        apply_recommended_tasks_preset(&system, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_hosts_blocker_status_cmd(
    state: State<'_, AppState>,
) -> Result<HostsBlockerStatus, String> {
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || get_hosts_blocker_status(&backup_dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_hosts_profiles_cmd(
    profile_ids: Vec<String>,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or hosts operation is already running.".to_string()
        })?;
        apply_hosts_profiles(&profile_ids, dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn restore_original_hosts_cmd(
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or hosts operation is already running.".to_string()
        })?;
        restore_original_hosts(dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_nic_hardware_adapters_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<NicHardwareAdapter>, String> {
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || list_nic_hardware_adapters(&backup_dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_nic_low_latency_preset_cmd(
    adapter_name: String,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or NIC operation is already running.".to_string()
        })?;
        apply_nic_low_latency_preset(&adapter_name, dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn restore_nic_defaults_cmd(
    adapter_name: String,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or NIC operation is already running.".to_string()
        })?;
        restore_nic_defaults(&adapter_name, dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_health_snapshots_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<HealthMetricSnapshot>, String> {
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || list_health_snapshots(&backup_dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn capture_health_snapshot_cmd(
    label: String,
    avg_dns_ms: Option<u32>,
    state: State<'_, AppState>,
) -> Result<Vec<HealthMetricSnapshot>, String> {
    let system_arc = state.system.clone();
    let manifests = state.manifests.clone();
    let telemetry = state.telemetry.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sys = system_arc.lock().map_err(|e| e.to_string())?.clone();
        let eval = evaluate_all(&sys, &manifests);
        let applicable = eval
            .iter()
            .filter(|e| e.compatibility == CompatibilityState::Applicable)
            .count();
        let applied = eval
            .iter()
            .filter(|e| {
                e.compatibility == CompatibilityState::Applicable
                    && e.live_state == LiveApplyState::Applied
            })
            .count();
        let ratio = if applicable > 0 {
            (applied as f64) / (applicable as f64)
        } else {
            0.0
        };
        let rebar_bonus = if sys.graphics.rebar_status == RebarStatus::Enabled {
            10.0
        } else {
            0.0
        };
        let guard_bonus = if !sys.combo.active_guards.is_empty() {
            5.0
        } else {
            0.0
        };
        let precision_score = (ratio * 85.0 + rebar_bonus + guard_bonus).round().min(100.0) as u32;
        let sample = {
            let mut guard = telemetry.lock().map_err(|e| e.to_string())?;
            guard.sample()
        };
        build_and_save_health_snapshot(
            &backup_dir,
            HealthSnapshotInput {
                label,
                precision_score,
                applied_tweaks: applied,
                applicable_tweaks: applicable,
                ram_used_gb: sample.ram_used_gb,
                ram_total_gb: sample.ram_total_gb,
                process_count: sample.process_count,
                uptime_secs: sample.uptime_secs,
                avg_dns_ms,
            },
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn delete_health_snapshot_cmd(
    id: String,
    state: State<'_, AppState>,
) -> Result<Vec<HealthMetricSnapshot>, String> {
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || delete_health_snapshot(&backup_dir, &id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn scan_gpo_policies_cmd() -> Result<Vec<GpoPolicyEntry>, String> {
    tauri::async_runtime::spawn_blocking(scan_gpo_policies)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn remove_gpo_policies_cmd(
    targets: Vec<(RegistryHive, String, String)>,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or GPO cleanup operation is already running.".to_string()
        })?;
        remove_gpo_policies(&targets, dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}
