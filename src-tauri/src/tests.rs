use crate::commands::{
    cleanup::{cleanup_get_profile_preset_cmd, cleanup_servicing_exec, ensure_orphan_path_cached},
    core_cmds::{
        apply_tweaks_in_state, build_bootstrap_from_state, export_config_cmd, import_config_cmd,
        refresh_profile_in_state,
    },
    hardware::{
        apply_oled_timeout_guardrail_cmd, ensure_msi_path_cached, save_auto_switch_in_state,
    },
    iso::{
        build_custom_iso_exec, export_autounattend_cmd, preview_autounattend_cmd,
        verify_iso_sha256_cmd,
    },
    system::{
        clean_shader_caches_cmd, create_restore_point_cmd, get_updates_status_cmd,
        manage_defender_exclusion_cmd, open_legacy_panel_cmd, probe_windows_features_cmd,
        run_repair_exec, toggle_windows_feature_exec, validate_winforms_filter,
    },
};
use crate::state::{AppState, BACKEND_API_VERSION};
use core_engine::manifest::load_embedded_manifests;
use core_engine::power_engine::{load_auto_switch_config, AutoSwitchConfig};
use core_engine::snapshot::{list_snapshots, SnapshotStatus};
use hardware_probe::pci_msi::{PciDeviceKind, PciMsiDevice};
use hardware_probe::probe_system;
use hardware_probe::telemetry::LiveTelemetryCollector;
use iso_studio::{IsoBuildConfig, IsoTargetOs};
use package_hub::load_embedded_apps_manifest;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "winutility_db_{}_{}_{}",
            prefix,
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&dir).expect("create isolated temp dir");
        Self { path: dir }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn make_test_state(backup_dir: PathBuf) -> AppState {
    let manifests = load_embedded_manifests().expect("embedded manifests must load");
    let apps_manifest = load_embedded_apps_manifest().expect("embedded apps manifest must load");
    let system = probe_system();
    let msi_cache = system.msi_devices.clone();
    AppState {
        system: Arc::new(Mutex::new(system)),
        telemetry: Arc::new(Mutex::new(LiveTelemetryCollector::new())),
        msi_cache: Arc::new(Mutex::new(msi_cache)),
        orphan_cache: Mutex::new(Vec::new()),
        auto_switch_cfg: Arc::new(Mutex::new(AutoSwitchConfig::default())),
        auto_switch_generation: Arc::new(AtomicU64::new(0)),
        manifests: Arc::new(manifests),
        apps_manifest,
        backup_dir,
        package_lock: Arc::new(Mutex::new(())),
        dism_lock: Arc::new(Mutex::new(())),
        tx_lock: Arc::new(Mutex::new(())),
        power_lock: Arc::new(Mutex::new(())),
    }
}

#[test]
fn winforms_filter_sanitizes_and_blocks_injection() {
    assert_eq!(validate_winforms_filter(None), "All files (*.*)|*.*");
    assert_eq!(
        validate_winforms_filter(Some("OnlyOneSegment".into())),
        "All files (*.*)|*.*"
    );
    assert_eq!(
        validate_winforms_filter(Some("ISO|".into())),
        "All files (*.*)|*.*"
    );

    // Quotes and suspicious WinForms quotes are stripped; balanced valid pair remains safe
    let injected = validate_winforms_filter(Some("Evil'; Start-Process calc; '|*.iso".into()));
    assert!(!injected.contains('\''));
    assert!(!injected.contains('"'));
    assert!(!injected.contains('$'));

    // >128 chars triggers length cap; odd/broken trailing part falls back to safe default
    let long_broken = format!("{}|*.iso|TrailingBroken", "A".repeat(140));
    assert_eq!(
        validate_winforms_filter(Some(long_broken)),
        "All files (*.*)|*.*"
    );

    let valid = "ISO Images (*.iso)|*.iso|All files (*.*)|*.*";
    assert_eq!(validate_winforms_filter(Some(valid.into())), valid);
}

#[test]
fn bootstrap_and_refresh_preserve_api_v6_and_live_readonly_eval() {
    let temp = TempDirGuard::new("tauri_bootstrap");
    let state = make_test_state(temp.path.clone());

    let boot = build_bootstrap_from_state(&state).expect("bootstrap should succeed");
    assert_eq!(boot.backend_api_version, BACKEND_API_VERSION);
    assert_eq!(boot.backend_api_version, 6);
    assert!(boot.tweaks.len() >= 64);
    assert_eq!(boot.evaluated.len(), boot.tweaks.len());
    assert_eq!(boot.profiles.len(), 10);
    assert!(boot.locales.contains_key("es"));
    assert!(boot.locales.contains_key("en"));

    let refreshed = refresh_profile_in_state(&state).expect("refresh should succeed");
    assert_eq!(refreshed.backend_api_version, 6);
    assert_eq!(refreshed.evaluated.len(), boot.tweaks.len());
}

#[test]
fn pci_msi_cache_guard_rejects_unknown_device_paths() {
    let temp = TempDirGuard::new("tauri_msi");
    let state = make_test_state(temp.path.clone());

    let unknown = "HKLM\\SYSTEM\\CurrentControlSet\\Enum\\PCI\\FAKE_DEV\\0";
    assert!(ensure_msi_path_cached(&state, unknown).is_err());

    let cached_path = "SYSTEM\\CurrentControlSet\\Enum\\PCI\\VEN_10DE&DEV_0001\\TEST";
    {
        let mut guard = state.msi_cache.lock().expect("lock msi_cache");
        guard.push(PciMsiDevice {
            name: "Test GPU".into(),
            kind: PciDeviceKind::Gpu,
            reg_path: cached_path.into(),
            msi_supported: Some(true),
        });
    }
    assert!(ensure_msi_path_cached(&state, cached_path).is_ok());
}

#[test]
fn auto_switch_state_persists_json_and_dry_run_flag() {
    let temp = TempDirGuard::new("tauri_autoswitch");
    let state = make_test_state(temp.path.clone());

    let cfg = AutoSwitchConfig {
        enabled: true,
        game_boost_enabled: true,
        game_executables: vec!["winutility_db_test.exe".into()],
        game_plan_id: "plan_apex_gaming".into(),
        idle_plan_id: "plan_balanced_pro".into(),
        laptop_ac_dc_enabled: true,
        laptop_ac_plan_id: "plan_balanced_pro".into(),
        laptop_dc_plan_id: "plan_mobile_health".into(),
        dry_run: true,
    };

    let saved = save_auto_switch_in_state(&state, cfg).expect("save auto switch");
    assert!(saved.enabled);
    assert!(saved.dry_run);

    let reloaded = load_auto_switch_config(&temp.path);
    assert!(reloaded.enabled);
    assert!(reloaded.dry_run);
    assert_eq!(reloaded.game_executables, vec!["winutility_db_test.exe"]);

    let in_mem = state.auto_switch_cfg.lock().expect("lock auto_switch_cfg");
    assert!(in_mem.enabled);
    assert!(in_mem.dry_run);
}

#[test]
fn apply_tweaks_dry_run_and_config_export_import_roundtrip() {
    let temp = TempDirGuard::new("tauri_apply_cfg");
    let state = make_test_state(temp.path.clone());

    let ids = vec!["telemetry_basic".to_string(), "advertising_id".to_string()];
    let res = apply_tweaks_in_state(&state, &ids, "TauriUnitTest", true, Some(true), Some(false))
        .expect("dry-run apply should succeed");
    assert!(res.backup_created);
    assert_eq!(res.snapshot.as_ref().map(|s| s.dry_run), Some(true));
    assert!(!res.logs.is_empty());
    assert!(res.logs.iter().all(|l| l.dry_run));

    let snaps = list_snapshots(&temp.path).expect("list snapshots");
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].status, SnapshotStatus::DryRunSimulated);

    let raw_json = export_config_cmd(Some("standard".into()), ids.clone()).expect("export config");
    let imported = import_config_cmd(raw_json).expect("import config");
    assert_eq!(imported.profile_id.as_deref(), Some("standard"));
    assert_eq!(imported.tweak_ids, ids);
}

#[test]
fn iso_ipc_handlers_temp_sha256_xml_and_unsafe_path_guards() {
    let temp = TempDirGuard::new("tauri_iso");
    let src_iso = temp.path.join("sample.iso");
    let out_iso = temp.path.join("custom.iso");
    let xml_out = temp.path.join("autounattend.xml");
    std::fs::write(&src_iso, b"winutility-db-iso-test-payload").expect("write temp iso");

    let cfg = IsoBuildConfig {
        source_iso_path: src_iso.display().to_string(),
        output_iso_path: out_iso.display().to_string(),
        target_os: IsoTargetOs::Windows11,
        edition_index: 1,
        locale: "es-ES".into(),
        local_username: "Administrator".into(),
        bypass_tpm_secureboot_ram: true,
        bypass_ms_account: true,
        privacy_oobe: true,
        disable_windows_ai: true,
        debloat_appx: true,
        drivers_dir: None,
        custom_scripts_dir: None,
    };

    let xml = preview_autounattend_cmd(cfg.clone());
    assert!(xml.contains("<Name>WinUtilityDBUser</Name>"));

    let exported = export_autounattend_cmd(cfg.clone(), xml_out.display().to_string())
        .expect("export xml to temp");
    assert!(PathBuf::from(exported).exists());
    assert!(export_autounattend_cmd(cfg.clone(), "C:\\Windows\\autounattend.xml".into()).is_err());

    tauri::async_runtime::block_on(async move {
        let verified = verify_iso_sha256_cmd(src_iso.display().to_string(), None)
            .await
            .expect("sha256 probe");
        assert!(verified.matches_expected.is_none());
        let matched = verify_iso_sha256_cmd(
            src_iso.display().to_string(),
            Some(verified.sha256_hex.clone()),
        )
        .await
        .expect("sha256 exact match");
        assert_eq!(matched.matches_expected, Some(true));
        let mismatched = verify_iso_sha256_cmd(
            src_iso.display().to_string(),
            Some("0".repeat(64)),
        )
        .await
        .expect("sha256 mismatch check");
        assert_eq!(mismatched.matches_expected, Some(false));

        let dry_build = build_custom_iso_exec(cfg, true, None)
            .await
            .expect("dry-run iso build");
        assert!(dry_build.dry_run);
        assert!(!out_iso.exists());
    });
}

#[test]
fn cleanup_and_system_ipc_dry_run_and_readonly_probes() {
    let temp = TempDirGuard::new("tauri_sys_cleanup");

    let std_preset = cleanup_get_profile_preset_cmd("standard".into()).expect("standard preset");
    assert!(!std_preset.target_ids.is_empty());
    let gaming_preset = cleanup_get_profile_preset_cmd("gaming".into()).expect("gaming preset");
    assert!(!gaming_preset.target_ids.is_empty());
    assert!(cleanup_get_profile_preset_cmd("nonexistent_profile".into()).is_err());
    assert!(open_legacy_panel_cmd("invalid_panel_id".into()).is_err());

    let updates = get_updates_status_cmd();
    assert!(!updates.active_profile.is_empty());
    let features = probe_windows_features_cmd();
    assert!(!features.is_empty());

    let temp_dir_str = temp.path.display().to_string();
    tauri::async_runtime::block_on(async move {
        let shader = clean_shader_caches_cmd(vec![], true)
            .await
            .expect("dry-run shader");
        assert!(shader.dry_run);

        let repair = run_repair_exec("sfc_dism".into(), true, None, None)
            .await
            .expect("dry-run sfc_dism");
        assert!(repair.dry_run);
        assert!(repair.success);

        let unknown_repair = run_repair_exec("nonexistent_repair".into(), true, None, None)
            .await
            .expect("unknown repair handled gracefully");
        assert!(!unknown_repair.success);

        let feature = toggle_windows_feature_exec(
            "Containers-DisposableClientVM".into(),
            true,
            true,
            None,
            None,
        )
        .await
        .expect("dry-run feature toggle");
        assert!(feature.dry_run);

        let restore = create_restore_point_cmd("WinUtilityDBTest".into(), true)
            .await
            .expect("dry-run restore point");
        assert!(restore.dry_run);

        let defender = manage_defender_exclusion_cmd(temp_dir_str, true, true)
            .await
            .expect("dry-run defender exclusion");
        assert!(defender.dry_run);

        let servicing = cleanup_servicing_exec("winsxs_safe".into(), false, true, None, None)
            .await
            .expect("dry-run dism winsxs_safe");
        assert!(servicing.dry_run);
        assert!(servicing.success);

        let unknown_servicing = cleanup_servicing_exec("analyze".into(), false, true, None, None)
            .await
            .expect("unknown servicing handled gracefully");
        assert!(!unknown_servicing.success);

        let oled = apply_oled_timeout_guardrail_cmd(180, true)
            .await
            .expect("dry-run oled timeout");
        assert!(oled.dry_run);
    });
}

#[test]
fn orphan_cache_guard_rejects_uncached_and_files_accepts_cached_dir() {
    let temp = TempDirGuard::new("tauri_orphan_cache");
    let state = make_test_state(temp.path.clone());
    let orphan_dir = temp.path.join("StaleVendorApp");
    let uncached_dir = temp.path.join("OtherApp");
    let exe_file = temp.path.join("evil.exe");
    std::fs::create_dir_all(&orphan_dir).expect("create orphan dir");
    std::fs::create_dir_all(&uncached_dir).expect("create uncached dir");
    std::fs::write(&exe_file, b"MZ").expect("create dummy exe");

    assert!(ensure_orphan_path_cached(&state, &uncached_dir.display().to_string()).is_err());

    let canon = std::fs::canonicalize(&orphan_dir).expect("canon orphan");
    let clean = cleanup_engine::guardrails::strip_verbatim_prefix(&canon)
        .to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    {
        let mut cache = state.orphan_cache.lock().expect("lock orphan_cache");
        cache.push(clean);
    }

    assert!(ensure_orphan_path_cached(&state, &orphan_dir.display().to_string()).is_ok());
    assert!(ensure_orphan_path_cached(&state, &exe_file.display().to_string()).is_err());
}

#[test]
fn ola2_locks_and_auto_switch_generation_regression() {
    let temp = TempDirGuard::new("tauri_ola2_locks");
    let state = make_test_state(temp.path.clone());

    {
        let _tx_guard = state.tx_lock.lock().expect("lock tx_lock");
        let tx_busy = apply_tweaks_in_state(
            &state,
            &["telemetry_basic".into()],
            "Contended",
            true,
            Some(false),
            Some(false),
        );
        assert!(tx_busy.is_err());
    }

    {
        let _dism_guard = state.dism_lock.lock().expect("lock dism_lock");
        let cfg = IsoBuildConfig {
            source_iso_path: temp.path.join("src.iso").display().to_string(),
            output_iso_path: temp.path.join("out.iso").display().to_string(),
            target_os: IsoTargetOs::Windows11,
            edition_index: 1,
            locale: "es-ES".into(),
            local_username: "Gamer".into(),
            bypass_tpm_secureboot_ram: true,
            bypass_ms_account: true,
            privacy_oobe: true,
            disable_windows_ai: true,
            debloat_appx: false,
            drivers_dir: None,
            custom_scripts_dir: None,
        };
        let dism_lock = Arc::clone(&state.dism_lock);
        tauri::async_runtime::block_on(async move {
            let iso_busy = build_custom_iso_exec(cfg, true, Some(Arc::clone(&dism_lock))).await;
            assert!(iso_busy.is_err());

            let repair_busy =
                run_repair_exec("sfc_dism".into(), true, None, Some(Arc::clone(&dism_lock))).await;
            assert!(repair_busy.is_err());

            let feat_busy = toggle_windows_feature_exec(
                "Containers-DisposableClientVM".into(),
                true,
                true,
                None,
                Some(Arc::clone(&dism_lock)),
            )
            .await;
            assert!(feat_busy.is_err());

            let serv_busy = cleanup_servicing_exec(
                "winsxs_safe".into(),
                false,
                true,
                None,
                Some(Arc::clone(&dism_lock)),
            )
            .await;
            assert!(serv_busy.is_err());
        });
    }

    let before_gen = state.auto_switch_generation.load(Ordering::SeqCst);
    save_auto_switch_in_state(&state, AutoSwitchConfig::default()).expect("save default auto switch");
    let after_gen = state.auto_switch_generation.load(Ordering::SeqCst);
    assert_eq!(after_gen, before_gen + 1);
}
