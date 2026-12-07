use crate::commands::{emit_task_progress, next_task_id, TaskProgressEvent};
use crate::state::AppState;
use package_hub::{
    check_winget_upgrades, detect_installed_winget_ids, detect_managers,
    execute_package_batch_with_progress, export_app_selection_json, import_app_selection_json,
    upgrade_winget_ids_with_progress, AppHubCatalog, OutdatedPackageEntry, PackageActionKind,
    PackageExecutionResult, PackageManagerKind,
};
use tauri::State;

#[cfg(windows)]
mod reboot_shield {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::Manager;

    static REBOOT_SHIELD_ACTIVE: AtomicBool = AtomicBool::new(false);
    static WINDOW_REBOOT_INTERCEPTED: AtomicBool = AtomicBool::new(false);
    static SUBCLASS_INSTALLED: AtomicBool = AtomicBool::new(false);

    const SUBCLASS_ID: usize = 0x5755_4442;

    unsafe extern "system" fn reboot_shield_subclass_proc(
        hwnd: windows::Win32::Foundation::HWND,
        umsg: u32,
        wparam: windows::Win32::Foundation::WPARAM,
        lparam: windows::Win32::Foundation::LPARAM,
        _uid_subclass: usize,
        _dw_ref_data: usize,
    ) -> windows::Win32::Foundation::LRESULT {
        use windows::Win32::Foundation::LRESULT;
        use windows::Win32::UI::Shell::DefSubclassProc;
        use windows::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};

        if REBOOT_SHIELD_ACTIVE.load(Ordering::SeqCst)
            && (umsg == WM_QUERYENDSESSION || (umsg == WM_ENDSESSION && wparam.0 != 0))
        {
            WINDOW_REBOOT_INTERCEPTED.store(true, Ordering::SeqCst);
            let _ = package_hub::abort_pending_system_shutdown();
            return LRESULT(0);
        }
        unsafe { DefSubclassProc(hwnd, umsg, wparam, lparam) }
    }

    pub struct WindowRebootShield {
        app: tauri::AppHandle,
        active: bool,
        raw_hwnd: Option<isize>,
    }

    impl WindowRebootShield {
        pub fn activate(app: &tauri::AppHandle, dry_run: bool) -> Self {
            if dry_run {
                return Self {
                    app: app.clone(),
                    active: false,
                    raw_hwnd: None,
                };
            }
            WINDOW_REBOOT_INTERCEPTED.store(false, Ordering::SeqCst);
            REBOOT_SHIELD_ACTIVE.store(true, Ordering::SeqCst);
            let raw_hwnd = app
                .get_webview_window("main")
                .and_then(|w| w.hwnd().ok())
                .map(|h| h.0 as isize);
            if let Some(raw) = raw_hwnd {
                let _ = app.run_on_main_thread(move || {
                    use windows::core::w;
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::System::Shutdown::ShutdownBlockReasonCreate;
                    use windows::Win32::UI::Shell::SetWindowSubclass;

                    let hwnd = HWND(raw as *mut core::ffi::c_void);
                    if !SUBCLASS_INSTALLED.swap(true, Ordering::SeqCst) {
                        // SAFETY: Subclasses the main application HWND once on the UI thread with a static proc.
                        let _ = unsafe {
                            SetWindowSubclass(
                                hwnd,
                                Some(reboot_shield_subclass_proc),
                                SUBCLASS_ID,
                                0,
                            )
                        };
                    }
                    // SAFETY: Sets an informational Windows shutdown block reason while batch installs run.
                    let _ = unsafe {
                        ShutdownBlockReasonCreate(
                            hwnd,
                            w!("WinUtility DB: completando actualizaciones en lote antes de reiniciar."),
                        )
                    };
                });
            }
            Self {
                app: app.clone(),
                active: true,
                raw_hwnd,
            }
        }

        pub fn finish(&mut self) -> bool {
            if !self.active {
                return false;
            }
            self.active = false;
            package_hub::wait_for_msi_idle(std::time::Duration::from_secs(12));
            REBOOT_SHIELD_ACTIVE.store(false, Ordering::SeqCst);
            if let Some(raw) = self.raw_hwnd {
                let _ = self.app.run_on_main_thread(move || {
                    use windows::Win32::Foundation::HWND;
                    use windows::Win32::System::Shutdown::ShutdownBlockReasonDestroy;

                    let hwnd = HWND(raw as *mut core::ffi::c_void);
                    // SAFETY: Clears the shutdown block reason registered by activate on the main HWND.
                    let _ = unsafe { ShutdownBlockReasonDestroy(hwnd) };
                });
            }
            WINDOW_REBOOT_INTERCEPTED.load(Ordering::SeqCst)
        }
    }

    impl Drop for WindowRebootShield {
        fn drop(&mut self) {
            let _ = self.finish();
        }
    }
}

#[cfg(not(windows))]
mod reboot_shield {
    pub struct WindowRebootShield;
    impl WindowRebootShield {
        pub fn activate(_app: &tauri::AppHandle, _dry_run: bool) -> Self {
            Self
        }
        pub fn finish(&mut self) -> bool {
            false
        }
    }
}

use reboot_shield::WindowRebootShield;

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
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _pkg_guard = package_lock
            .try_lock()
            .map_err(|_| "Another package installation or removal batch is already running.".to_string())?;
        let mut shield = WindowRebootShield::activate(&app_handle, dry_run);
        let mut res = execute_package_batch_with_progress(
            &app_ids,
            manager,
            action,
            dry_run,
            &manifest,
            |u| {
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
            },
        );
        if shield.finish() {
            res.reboot_intercepted = true;
            res.reboot_required = true;
        }
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn check_winget_upgrades_cmd(
    state: State<'_, AppState>,
) -> Result<Vec<OutdatedPackageEntry>, String> {
    let manifest = state.apps_manifest.clone();
    tauri::async_runtime::spawn_blocking(move || check_winget_upgrades(&manifest))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn upgrade_winget_ids_cmd(
    winget_ids: Vec<String>,
    dry_run: bool,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<PackageExecutionResult, String> {
    let package_lock = state.package_lock.clone();
    let manifest = state.apps_manifest.clone();
    let task_id = next_task_id();
    let app_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _pkg_guard = package_lock
            .try_lock()
            .map_err(|_| "Another package installation or removal batch is already running.".to_string())?;
        let mut shield = WindowRebootShield::activate(&app_handle, dry_run);
        let mut res = upgrade_winget_ids_with_progress(&winget_ids, dry_run, &manifest, |u| {
            emit_task_progress(
                Some(&app),
                TaskProgressEvent {
                    task_id: task_id.clone(),
                    task_kind: "package_upgrade".into(),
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
        });
        if shield.finish() {
            res.reboot_intercepted = true;
            res.reboot_required = true;
        }
        Ok(res)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn request_system_restart_cmd(dry_run: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || package_hub::request_system_restart(dry_run))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn export_app_selection_cmd(app_ids: Vec<String>) -> Result<String, String> {
    export_app_selection_json(&app_ids)
}

#[tauri::command]
pub fn import_app_selection_cmd(
    raw_json: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    import_app_selection_json(&raw_json, &state.apps_manifest)
}
