use crate::state::AppState;
use core_engine::backends::WindowsRegistryBackend;
use core_engine::executor::{ApplyOptions, ApplyResult, ExecutionMode};
use core_engine::hardware_controls::{
    apply_oled_timeout_guardrail, get_display_timeout_status, get_svchost_split_status,
    list_gpu_preferences, read_cpu_boost_modes, set_amd_ulps_persistent_task, set_cpu_boost_mode,
    set_gpu_preference, set_mpo_mode, set_pci_msi_mode, set_svchost_split_threshold,
    DisplayTimeoutStatus, GpuPreferenceEntry, MpoTarget, SvcHostSplitStatus,
};
use core_engine::maintenance::MaintenanceActionResult;
use core_engine::power_engine::{
    apply_power_plan, cleanup_orphan_winforge_plans, get_power_engine_status, rollback_power_plan,
    save_auto_switch_config, AutoSwitchConfig, PowerApplyOptions, PowerApplyResult,
    PowerEngineStatus, PowerRollbackResult, WindowsPowerCfgProvider,
};
use hardware_probe::display_audio::{
    probe_display_and_audio, set_audio_enhancements_disabled, set_display_refresh_rate,
    DisplayAudioReport,
};
use hardware_probe::gpu::MpoState;
use hardware_probe::pci_msi::{probe_msi_devices, PciMsiDevice};
use hardware_probe::storage::{probe_storage_health, StorageHealthReport};
use hardware_probe::telemetry::{terminate_process_safe, ProcessEntry};
use std::sync::atomic::Ordering;
use tauri::State;

#[tauri::command]
pub async fn get_pci_msi_devices_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<PciMsiDevice>, String> {
    let devs = tauri::async_runtime::spawn_blocking(probe_msi_devices)
        .await
        .map_err(|e| e.to_string())?;
    let mut cache = state.msi_cache.lock().map_err(|e| e.to_string())?;
    *cache = devs.clone();
    Ok(devs)
}

#[tauri::command]
pub async fn get_cpu_boost_modes_cmd() -> Result<(u32, u32), String> {
    tauri::async_runtime::spawn_blocking(read_cpu_boost_modes)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_mpo_mode_cmd(
    target: MpoTarget,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let tx_lock = state.tx_lock.clone();
    let system_arc = state.system.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or hardware control operation is already running.".to_string()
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
        let res = set_mpo_mode(target, opts, &reg, &backup_dir).map_err(|e| e.to_string())?;
        if !dry_run {
            if let Ok(mut sys) = system_arc.lock() {
                sys.graphics.mpo_state = match target {
                    MpoTarget::Default => MpoState::Default,
                    MpoTarget::SmartFix => MpoState::SmartFix,
                    MpoTarget::Disabled => MpoState::Disabled,
                };
            }
        }
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_cpu_boost_mode_cmd(
    ac_mode: u32,
    dc_mode: u32,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or hardware control operation is already running.".to_string()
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
        set_cpu_boost_mode(ac_mode, dc_mode, opts, &reg, &backup_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn ensure_msi_path_cached(state: &AppState, reg_path: &str) -> Result<(), String> {
    let cache = state.msi_cache.lock().map_err(|e| e.to_string())?;
    if !cache.iter().any(|d| d.reg_path == reg_path) {
        return Err("Unknown or stale PCI device path. Refresh hardware list and retry.".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn set_pci_msi_mode_cmd(
    reg_path: String,
    enabled: bool,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    ensure_msi_path_cached(&state, &reg_path)?;
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or hardware control operation is already running.".to_string()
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
        set_pci_msi_mode(&reg_path, enabled, opts, &reg, &backup_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn list_gpu_preferences_cmd() -> Vec<GpuPreferenceEntry> {
    list_gpu_preferences()
}

#[tauri::command]
pub async fn set_gpu_preference_cmd(
    exe_path: String,
    preference: u32,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or hardware control operation is already running.".to_string()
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
        set_gpu_preference(&exe_path, preference, opts, &reg, &backup_dir)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_svchost_split_status_cmd(state: State<'_, AppState>) -> Result<SvcHostSplitStatus, String> {
    let total_ram_gb = state.system.lock().map_err(|e| e.to_string())?.memory.total_gb;
    let reg = WindowsRegistryBackend;
    Ok(get_svchost_split_status(total_ram_gb, &reg))
}

#[tauri::command]
pub async fn set_svchost_split_cmd(
    merge_for_ram: bool,
    dry_run: bool,
    create_backup: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let total_ram_gb = state.system.lock().map_err(|e| e.to_string())?.memory.total_gb;
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or hardware control operation is already running.".to_string()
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
        set_svchost_split_threshold(merge_for_ram, total_ram_gb, opts, &reg, &backup_dir)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_display_timeout_cmd() -> Result<DisplayTimeoutStatus, String> {
    tauri::async_runtime::spawn_blocking(get_display_timeout_status)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_oled_timeout_guardrail_cmd(
    timeout_secs: u32,
    dry_run: bool,
) -> Result<MaintenanceActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || apply_oled_timeout_guardrail(timeout_secs, dry_run))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_amd_ulps_task_cmd(
    enable: bool,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<MaintenanceActionResult, String> {
    let is_laptop = state
        .system
        .lock()
        .map_err(|e| e.to_string())?
        .power
        .laptop_shield_active;
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        set_amd_ulps_persistent_task(enable, is_laptop, dry_run, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn power_get_status_cmd(
    state: State<'_, AppState>,
) -> Result<PowerEngineStatus, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let provider = WindowsPowerCfgProvider;
        get_power_engine_status(&provider, &system, &backup_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn power_apply_plan_cmd(
    plan_id: String,
    options: PowerApplyOptions,
    state: State<'_, AppState>,
) -> Result<PowerApplyResult, String> {
    let system = state.system.lock().map_err(|e| e.to_string())?.clone();
    let backup_dir = state.backup_dir.clone();
    let power_lock = state.power_lock.clone();
    let gen = state.auto_switch_generation.clone();
    let is_live = !options.dry_run;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = power_lock
            .try_lock()
            .map_err(|_| "Power engine operation is already in progress.".to_string())?;
        let provider = WindowsPowerCfgProvider;
        let res = apply_power_plan(&plan_id, options, &system, &provider, &backup_dir)
            .map_err(|e| e.to_string())?;
        if is_live {
            gen.fetch_add(1, Ordering::SeqCst);
        }
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn power_rollback_cmd(
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<PowerRollbackResult, String> {
    let backup_dir = state.backup_dir.clone();
    let power_lock = state.power_lock.clone();
    let gen = state.auto_switch_generation.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = power_lock
            .try_lock()
            .map_err(|_| "Power engine operation is already in progress.".to_string())?;
        let provider = WindowsPowerCfgProvider;
        let res = rollback_power_plan(dry_run, &provider, &backup_dir).map_err(|e| e.to_string())?;
        if !dry_run {
            gen.fetch_add(1, Ordering::SeqCst);
        }
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn power_cleanup_orphans_cmd(
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    let power_lock = state.power_lock.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = power_lock
            .try_lock()
            .map_err(|_| "Power engine operation is already in progress.".to_string())?;
        let provider = WindowsPowerCfgProvider;
        cleanup_orphan_winforge_plans(dry_run, &provider).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn save_auto_switch_in_state(
    state: &AppState,
    config: AutoSwitchConfig,
) -> Result<AutoSwitchConfig, String> {
    let mut guard = state.auto_switch_cfg.lock().map_err(|e| e.to_string())?;
    save_auto_switch_config(&state.backup_dir, &config).map_err(|e| e.to_string())?;
    *guard = config.clone();
    state.auto_switch_generation.fetch_add(1, Ordering::SeqCst);
    Ok(config)
}

#[tauri::command]
pub fn power_set_auto_switch_cmd(
    config: AutoSwitchConfig,
    state: State<'_, AppState>,
) -> Result<AutoSwitchConfig, String> {
    save_auto_switch_in_state(&state, config)
}

#[tauri::command]
pub async fn probe_storage_health_cmd() -> Result<StorageHealthReport, String> {
    tauri::async_runtime::spawn_blocking(probe_storage_health)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn probe_display_audio_cmd() -> Result<DisplayAudioReport, String> {
    tauri::async_runtime::spawn_blocking(probe_display_and_audio)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_display_refresh_rate_cmd(
    device_name: String,
    target_hz: u32,
    dry_run: bool,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let system_arc = state.system.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let msg = set_display_refresh_rate(&device_name, target_hz, dry_run)?;
        if !dry_run {
            let fresh = hardware_probe::display_audio::probe_displays();
            if let Ok(mut guard) = system_arc.lock() {
                guard.displays = fresh;
            }
        }
        Ok(msg)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_audio_enhancements_cmd(
    endpoint_id: String,
    disable: bool,
    dry_run: bool,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        set_audio_enhancements_disabled(&endpoint_id, disable, dry_run)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_top_processes_cmd(
    sort_by: String,
    limit: usize,
    state: State<'_, AppState>,
) -> Result<Vec<ProcessEntry>, String> {
    let telemetry = state.telemetry.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = telemetry.lock().map_err(|e| e.to_string())?;
        Ok(guard.top_processes(&sort_by, limit))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn terminate_process_safe_cmd(pid: u32, dry_run: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || terminate_process_safe(pid, dry_run))
        .await
        .map_err(|e| e.to_string())?
}
