#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

//! WinUtility DB Tauri v2 desktop application shell, state initialization, and IPC router.

pub mod commands;
pub mod state;

pub use state::{AppState, BootstrapPayload, BACKEND_API_VERSION};

use core_engine::manifest::load_embedded_manifests;
use core_engine::power_engine::load_auto_switch_config;
use core_engine::snapshot::default_backup_dir;
use hardware_probe::probe_system;
use hardware_probe::telemetry::LiveTelemetryCollector;
use package_hub::load_embedded_apps_manifest;
use state::{check_webview2_installed, show_fatal_error_dialog, spawn_auto_switch_worker};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

pub fn run() {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .try_init();

    if !check_webview2_installed() {
        show_fatal_error_dialog(
            "WinUtility DB — WebView2 Requerido",
            "Microsoft Edge WebView2 Runtime no está instalado en este equipo.\n\nDescárgalo desde: https://developer.microsoft.com/en-us/microsoft-edge/webview2/",
        );
        return;
    }

    let manifests = match load_embedded_manifests() {
        Ok(m) => m,
        Err(e) => {
            tracing::error!("Failed to load embedded manifests: {}", e);
            show_fatal_error_dialog(
                "WinUtility DB — Error de Manifiestos",
                &format!("No se pudieron cargar los manifiestos embebidos:\n{}", e),
            );
            return;
        }
    };
    let apps_manifest = match load_embedded_apps_manifest() {
        Ok(m) => m,
        Err(e) => {
            tracing::error!("Failed to load apps manifest: {}", e);
            show_fatal_error_dialog(
                "WinUtility DB — Error de Catálogo",
                &format!("No se pudo cargar el catálogo de aplicaciones:\n{}", e),
            );
            return;
        }
    };
    let system_profile = probe_system();
    let backup_dir = default_backup_dir();
    let msi_cache = Arc::new(Mutex::new(system_profile.msi_devices.clone()));
    let system_arc = Arc::new(Mutex::new(system_profile));
    let auto_switch_cfg = Arc::new(Mutex::new(load_auto_switch_config(&backup_dir)));
    let auto_switch_generation = Arc::new(AtomicU64::new(0));
    let power_lock = Arc::new(Mutex::new(()));

    spawn_auto_switch_worker(
        Arc::clone(&auto_switch_cfg),
        Arc::clone(&auto_switch_generation),
        Arc::clone(&system_arc),
        Arc::clone(&power_lock),
        backup_dir.clone(),
    );

    let builder_res = tauri::Builder::default()
        .manage(AppState {
            system: system_arc,
            telemetry: Arc::new(Mutex::new(LiveTelemetryCollector::new())),
            msi_cache,
            orphan_cache: Mutex::new(Vec::new()),
            auto_switch_cfg,
            auto_switch_generation,
            manifests: Arc::new(manifests),
            apps_manifest,
            backup_dir,
            package_lock: Arc::new(Mutex::new(())),
            dism_lock: Arc::new(Mutex::new(())),
            tx_lock: Arc::new(Mutex::new(())),
            power_lock,
        })
        .invoke_handler(tauri::generate_handler![
            commands::core_cmds::get_app_bootstrap,
            commands::core_cmds::refresh_system_profile,
            commands::core_cmds::relaunch_as_admin_cmd,
            commands::core_cmds::preview_profile_cmd,
            commands::core_cmds::preview_tweak_diff_cmd,
            commands::core_cmds::apply_tweaks_cmd,
            commands::core_cmds::list_snapshots_cmd,
            commands::core_cmds::rollback_snapshot_cmd,
            commands::core_cmds::rollback_all_active_cmd,
            commands::core_cmds::recover_pending_wal_cmd,
            commands::core_cmds::dismiss_pending_wal_cmd,
            commands::core_cmds::export_config_cmd,
            commands::core_cmds::import_config_cmd,
            commands::core_cmds::get_live_telemetry_cmd,
            commands::app_hub::get_app_hub_catalog_cmd,
            commands::app_hub::detect_installed_apps_cmd,
            commands::app_hub::run_package_action_cmd,
            commands::app_hub::check_winget_upgrades_cmd,
            commands::app_hub::upgrade_winget_ids_cmd,
            commands::app_hub::request_system_restart_cmd,
            commands::app_hub::export_app_selection_cmd,
            commands::app_hub::import_app_selection_cmd,
            commands::hardware::get_pci_msi_devices_cmd,
            commands::hardware::get_cpu_boost_modes_cmd,
            commands::hardware::set_mpo_mode_cmd,
            commands::hardware::set_cpu_boost_mode_cmd,
            commands::hardware::set_pci_msi_mode_cmd,
            commands::hardware::list_gpu_preferences_cmd,
            commands::hardware::set_gpu_preference_cmd,
            commands::hardware::get_svchost_split_status_cmd,
            commands::hardware::set_svchost_split_cmd,
            commands::hardware::get_display_timeout_cmd,
            commands::hardware::apply_oled_timeout_guardrail_cmd,
            commands::hardware::set_amd_ulps_task_cmd,
            commands::hardware::power_get_status_cmd,
            commands::hardware::power_apply_plan_cmd,
            commands::hardware::power_rollback_cmd,
            commands::hardware::power_cleanup_orphans_cmd,
            commands::hardware::power_set_auto_switch_cmd,
            commands::hardware::probe_storage_health_cmd,
            commands::hardware::probe_display_audio_cmd,
            commands::hardware::set_display_refresh_rate_cmd,
            commands::hardware::set_audio_enhancements_cmd,
            commands::hardware::get_top_processes_cmd,
            commands::hardware::terminate_process_safe_cmd,
            commands::system::scan_shader_caches_cmd,
            commands::system::clean_shader_caches_cmd,
            commands::system::run_repair_cmd,
            commands::system::probe_windows_features_cmd,
            commands::system::toggle_windows_feature_cmd,
            commands::system::open_legacy_panel_cmd,
            commands::system::list_restore_points_cmd,
            commands::system::create_restore_point_cmd,
            commands::system::pick_path_cmd,
            commands::system::probe_ssd_trim_cmd,
            commands::system::probe_bcd_timer_cmd,
            commands::system::list_defender_exclusions_cmd,
            commands::system::manage_defender_exclusion_cmd,
            commands::system::get_updates_status_cmd,
            commands::system::apply_update_profile_cmd,
            commands::system::set_wu_gpu_driver_block_cmd,
            commands::system::list_startup_items_cmd,
            commands::system::toggle_startup_item_cmd,
            commands::system::list_network_adapters_cmd,
            commands::system::list_dns_presets_cmd,
            commands::system::apply_dns_preset_cmd,
            commands::system::restore_dns_backup_cmd,
            commands::system::set_adapter_nagle_cmd,
            commands::system::benchmark_dns_presets_cmd,
            commands::system::probe_tcp_stack_status_cmd,
            commands::system::apply_tcp_stack_profile_cmd,
            commands::system::list_managed_services_cmd,
            commands::system::set_managed_service_startup_cmd,
            commands::system::apply_recommended_services_preset_cmd,
            commands::system::list_managed_tasks_cmd,
            commands::system::set_managed_task_enabled_cmd,
            commands::system::apply_recommended_tasks_preset_cmd,
            commands::system::get_hosts_blocker_status_cmd,
            commands::system::apply_hosts_profiles_cmd,
            commands::system::restore_original_hosts_cmd,
            commands::system::list_nic_hardware_adapters_cmd,
            commands::system::apply_nic_low_latency_preset_cmd,
            commands::system::restore_nic_defaults_cmd,
            commands::system::list_health_snapshots_cmd,
            commands::system::capture_health_snapshot_cmd,
            commands::system::delete_health_snapshot_cmd,
            commands::system::scan_gpo_policies_cmd,
            commands::system::remove_gpo_policies_cmd,
            commands::iso::get_iso_tools_status_cmd,
            commands::iso::verify_iso_sha256_cmd,
            commands::iso::preview_autounattend_cmd,
            commands::iso::export_autounattend_cmd,
            commands::iso::build_custom_iso_cmd,
            commands::cleanup::cleanup_scan_cmd,
            commands::cleanup::cleanup_execute_cmd,
            commands::cleanup::cleanup_scan_appx_cmd,
            commands::cleanup::cleanup_remove_appx_cmd,
            commands::cleanup::cleanup_scan_orphans_cmd,
            commands::cleanup::cleanup_orphan_action_cmd,
            commands::cleanup::cleanup_servicing_cmd,
            commands::cleanup::cleanup_get_profile_preset_cmd,
            commands::cleanup::scan_heavy_folders_cmd,
            commands::cleanup::list_restorable_core_apps_cmd,
            commands::cleanup::restore_core_app_cmd,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = builder_res {
        tracing::error!("error while running WinUtility DB Tauri application: {}", err);
        show_fatal_error_dialog(
            "WinUtility DB — Error de Ejecución",
            &format!("Error al iniciar la ventana Tauri:\n{}", err),
        );
    }
}

#[cfg(test)]
mod tests;
