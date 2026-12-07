use crate::state::{
    detect_windows_default_lang, evaluate_all, AppState, BootstrapPayload, BACKEND_API_VERSION,
};
use core_engine::backends::{WindowsRegistryBackend, WindowsServiceBackend};
use core_engine::evaluator::{preview_profile, ProfilePreview};
use core_engine::executor::{
    apply_tweaks, export_selection_json, import_selection_json, preview_tweak_diff,
    rollback_all_active, rollback_snapshot, ApplyOptions, ApplyResult, BatchRollbackResult,
    ExecutionMode, ExportedConfig, RollbackResult, TweakDiffPreview,
};
use core_engine::manifest::LoadedManifests;
use core_engine::snapshot::{list_snapshots, SessionSnapshot};
use core_engine::wal::{detect_pending_wal, dismiss_pending_wal, recover_pending_wal, WalRecoveryResult};
use hardware_probe::pci_msi::{probe_msi_devices, PciMsiDevice};
use hardware_probe::telemetry::LiveTelemetrySnapshot;
use hardware_probe::{probe_system, SystemProfile};
use std::path::Path;
use std::sync::Mutex;
use tauri::State;

fn build_bootstrap_impl(
    system_arc: &Mutex<SystemProfile>,
    manifests: &LoadedManifests,
    backup_dir: &Path,
) -> Result<BootstrapPayload, String> {
    let system = system_arc.lock().map_err(|e| e.to_string())?.clone();
    let evaluated = evaluate_all(&system, manifests);
    let snapshots = list_snapshots(backup_dir).map_err(|e| e.to_string())?;
    let pending_wal = detect_pending_wal(backup_dir);

    Ok(BootstrapPayload {
        backend_api_version: BACKEND_API_VERSION,
        system,
        tweaks: manifests.tweaks.tweaks.clone(),
        evaluated,
        profiles: manifests.profiles.profiles.clone(),
        locales: manifests.locales.clone(),
        snapshots,
        pending_wal,
        default_dry_run: cfg!(debug_assertions),
        backup_dir: backup_dir.display().to_string(),
        default_lang: detect_windows_default_lang(),
    })
}

#[cfg(test)]
pub(crate) fn build_bootstrap_from_state(state: &AppState) -> Result<BootstrapPayload, String> {
    build_bootstrap_impl(&state.system, &state.manifests, &state.backup_dir)
}

#[tauri::command]
pub async fn get_app_bootstrap(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let system_arc = state.system.clone();
    let manifests = state.manifests.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        build_bootstrap_impl(&system_arc, &manifests, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn refresh_profile_impl(
    system_arc: &Mutex<SystemProfile>,
    msi_cache: &Mutex<Vec<PciMsiDevice>>,
    manifests: &LoadedManifests,
    backup_dir: &Path,
) -> Result<BootstrapPayload, String> {
    let fresh = probe_system();
    {
        let mut guard = system_arc.lock().map_err(|e| e.to_string())?;
        *guard = fresh.clone();
    }
    let had_cached_msi = msi_cache.lock().map(|c| !c.is_empty()).unwrap_or(false);
    if had_cached_msi {
        let refreshed_msi = probe_msi_devices();
        if let Ok(mut cache) = msi_cache.lock() {
            *cache = refreshed_msi;
        }
    }

    let evaluated = evaluate_all(&fresh, manifests);
    let snapshots = list_snapshots(backup_dir).map_err(|e| e.to_string())?;
    let pending_wal = detect_pending_wal(backup_dir);

    Ok(BootstrapPayload {
        backend_api_version: BACKEND_API_VERSION,
        system: fresh,
        tweaks: manifests.tweaks.tweaks.clone(),
        evaluated,
        profiles: manifests.profiles.profiles.clone(),
        locales: manifests.locales.clone(),
        snapshots,
        pending_wal,
        default_dry_run: cfg!(debug_assertions),
        backup_dir: backup_dir.display().to_string(),
        default_lang: detect_windows_default_lang(),
    })
}

#[cfg(test)]
pub(crate) fn refresh_profile_in_state(state: &AppState) -> Result<BootstrapPayload, String> {
    refresh_profile_impl(
        &state.system,
        &state.msi_cache,
        &state.manifests,
        &state.backup_dir,
    )
}

#[tauri::command]
pub async fn refresh_system_profile(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let system_arc = state.system.clone();
    let msi_cache = state.msi_cache.clone();
    let manifests = state.manifests.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        refresh_profile_impl(&system_arc, &msi_cache, &manifests, &backup_dir)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn relaunch_as_admin_cmd(app: tauri::AppHandle) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_wide: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let res = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(exe_wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err("UAC elevation was cancelled or blocked by Windows.".to_string());
    }
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn preview_profile_cmd(
    profile_id: String,
    state: State<'_, AppState>,
) -> Result<ProfilePreview, String> {
    let system_arc = state.system.clone();
    let manifests = state.manifests.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let system = system_arc.lock().map_err(|e| e.to_string())?.clone();
        let reg = WindowsRegistryBackend;
        let svc = WindowsServiceBackend;
        preview_profile(&profile_id, &system, &manifests, &reg, &svc)
            .ok_or_else(|| format!("Profile '{}' not found", profile_id))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn preview_tweak_diff_cmd(
    tweak_ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<TweakDiffPreview, String> {
    let system_arc = state.system.clone();
    let manifests = state.manifests.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let system = system_arc.lock().map_err(|e| e.to_string())?.clone();
        let reg = WindowsRegistryBackend;
        let svc = WindowsServiceBackend;
        preview_tweak_diff(&tweak_ids, &system, &manifests, &reg, &svc).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn make_apply_options(
    dry_run: bool,
    create_backup: Option<bool>,
    create_restore_point: Option<bool>,
) -> ApplyOptions {
    ApplyOptions {
        mode: if dry_run {
            ExecutionMode::DryRun
        } else {
            ExecutionMode::Live
        },
        create_backup: create_backup.unwrap_or(true),
        create_restore_point: create_restore_point.unwrap_or(false),
    }
}

fn apply_tweaks_impl(
    tx_lock: &Mutex<()>,
    system_arc: &Mutex<SystemProfile>,
    manifests: &LoadedManifests,
    backup_dir: &Path,
    tweak_ids: &[String],
    session_label: &str,
    options: ApplyOptions,
) -> Result<ApplyResult, String> {
    let _tx = tx_lock.try_lock().map_err(|_| {
        "Another optimization or rollback operation is already running.".to_string()
    })?;
    let system = system_arc.lock().map_err(|e| e.to_string())?.clone();
    let reg = WindowsRegistryBackend;
    let svc = WindowsServiceBackend;
    apply_tweaks(
        tweak_ids,
        session_label,
        options,
        &system,
        manifests,
        &reg,
        &svc,
        backup_dir,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
pub(crate) fn apply_tweaks_in_state(
    state: &AppState,
    tweak_ids: &[String],
    session_label: &str,
    dry_run: bool,
    create_backup: Option<bool>,
    create_restore_point: Option<bool>,
) -> Result<ApplyResult, String> {
    let options = make_apply_options(dry_run, create_backup, create_restore_point);
    apply_tweaks_impl(
        &state.tx_lock,
        &state.system,
        &state.manifests,
        &state.backup_dir,
        tweak_ids,
        session_label,
        options,
    )
}

#[tauri::command]
pub async fn apply_tweaks_cmd(
    tweak_ids: Vec<String>,
    session_label: String,
    dry_run: bool,
    create_backup: Option<bool>,
    create_restore_point: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ApplyResult, String> {
    let tx_lock = state.tx_lock.clone();
    let system_arc = state.system.clone();
    let manifests = state.manifests.clone();
    let backup_dir = state.backup_dir.clone();
    let options = make_apply_options(dry_run, create_backup, create_restore_point);
    tauri::async_runtime::spawn_blocking(move || {
        apply_tweaks_impl(
            &tx_lock,
            &system_arc,
            &manifests,
            &backup_dir,
            &tweak_ids,
            &session_label,
            options,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_snapshots_cmd(state: State<'_, AppState>) -> Result<Vec<SessionSnapshot>, String> {
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || list_snapshots(&backup_dir).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn rollback_snapshot_cmd(
    snapshot_id: String,
    state: State<'_, AppState>,
) -> Result<RollbackResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or rollback operation is already running.".to_string()
        })?;
        let reg = WindowsRegistryBackend;
        let svc = WindowsServiceBackend;
        rollback_snapshot(&snapshot_id, &reg, &svc, &backup_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn rollback_all_active_cmd(
    dry_run_only: Option<bool>,
    state: State<'_, AppState>,
) -> Result<BatchRollbackResult, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or rollback operation is already running.".to_string()
        })?;
        let reg = WindowsRegistryBackend;
        let svc = WindowsServiceBackend;
        rollback_all_active(dry_run_only, &reg, &svc, &backup_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn recover_pending_wal_cmd(
    state: State<'_, AppState>,
) -> Result<Option<WalRecoveryResult>, String> {
    let tx_lock = state.tx_lock.clone();
    let backup_dir = state.backup_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _tx = tx_lock.try_lock().map_err(|_| {
            "Another optimization or rollback operation is already running.".to_string()
        })?;
        let reg = WindowsRegistryBackend;
        let svc = WindowsServiceBackend;
        recover_pending_wal(&reg, &svc, &backup_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn dismiss_pending_wal_cmd(state: State<'_, AppState>) -> Result<(), String> {
    dismiss_pending_wal(&state.backup_dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_config_cmd(
    profile_id: Option<String>,
    tweak_ids: Vec<String>,
) -> Result<String, String> {
    export_selection_json(profile_id, tweak_ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_config_cmd(raw_json: String) -> Result<ExportedConfig, String> {
    import_selection_json(&raw_json).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_live_telemetry_cmd(state: State<'_, AppState>) -> Result<LiveTelemetrySnapshot, String> {
    let telemetry = state.telemetry.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = telemetry.lock().map_err(|e| e.to_string())?;
        Ok(guard.sample())
    })
    .await
    .map_err(|e| e.to_string())?
}
