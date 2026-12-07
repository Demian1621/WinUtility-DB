// WinUtility DB core-engine integration & regression test suite.
use super::*;
use backends::{InMemoryMockBackend, RegistryBackend, ServiceBackend, StoredRegistryValue};
use evaluator::{evaluate_tweak, preview_profile, CompatibilityState};
use executor::{
    apply_tweaks, export_selection_json, import_selection_json, rollback_all_active,
    rollback_snapshot, ApplyOptions, ExecutionMode,
};
use hardware_probe::cpu::{CpuInfo, CpuVendor, RyzenX3dTier};
use hardware_probe::gpu::{GpuInfo, GpuVendor, GraphicsSubsystemInfo, MpoState, RebarStatus};
use hardware_probe::memory::{MemoryChannelMode, MemoryInfo};
use hardware_probe::os::{OsFamily, OsInfo};
use hardware_probe::power_chassis::{FormFactor, PowerChassisInfo, PowerSource};
use hardware_probe::security::SecurityInfo;
use hardware_probe::{compute_hardware_combo, SystemProfile};
use manifest::{load_embedded_manifests, RegistryHive, ServiceStartup};
use snapshot::{list_snapshots, SnapshotStatus};
use std::collections::BTreeSet;
use uuid::Uuid;

fn mock_system(os_family: OsFamily, build: u32, form_factor: FormFactor, gpu_vendor: GpuVendor, x3d: RyzenX3dTier) -> SystemProfile {
    let os = OsInfo {
        family: os_family,
        product_name: "Windows Test".into(),
        display_version: "24H2".into(),
        edition_id: "Professional".into(),
        major: 10,
        minor: 0,
        build,
        ubr: 1,
        is_ltsc: build == 19044,
        start_menu_legacy_removed: false,
    };
    let cpu = CpuInfo {
        brand: if x3d == RyzenX3dTier::DualCcdX3d {
            "AMD Ryzen 9 7950X3D".into()
        } else {
            "Test CPU".into()
        },
        vendor: if x3d != RyzenX3dTier::None {
            CpuVendor::Amd
        } else {
            CpuVendor::Intel
        },
        physical_cores: 16,
        logical_cores: 32,
        is_hybrid: false,
        p_cores: 16,
        e_cores: 0,
        x3d_tier: x3d,
        amd_3dvcache_service_present: x3d == RyzenX3dTier::DualCcdX3d,
        ryzen_x3d_protection_active: x3d == RyzenX3dTier::DualCcdX3d,
    };
    let graphics = GraphicsSubsystemInfo {
        adapters: vec![GpuInfo {
            name: "Test GPU".into(),
            vendor: gpu_vendor,
            vendor_id: 0,
            device_id: 0,
            vram_mb: 12288,
            is_integrated: false,
            ulps_enabled: if gpu_vendor == GpuVendor::Amd { Some(true) } else { None },
        }],
        hags_enabled: Some(false),
        mpo_state: MpoState::Default,
        rebar_status: RebarStatus::Unknown,
        rebar_bar_mb: None,
    };
    let memory = MemoryInfo {
        total_gb: 32.0,
        used_gb: 8.0,
        populated_dimms: 2,
        total_slots: 4,
        channel_mode: MemoryChannelMode::DualChannel,
        memory_type: "DDR4".into(),
        rated_speed_mhz: Some(3600),
        configured_speed_mhz: Some(3600),
        xmp_likely_disabled: false,
    };
    let power = PowerChassisInfo {
        form_factor,
        chassis_type: Some(if form_factor == FormFactor::Laptop { 10 } else { 3 }),
        has_battery: form_factor == FormFactor::Laptop,
        battery_percent: if form_factor == FormFactor::Laptop { Some(85) } else { None },
        power_source: PowerSource::Ac,
        laptop_shield_active: form_factor == FormFactor::Laptop,
        s3_sleep_supported: Some(true),
    };
    let security = SecurityInfo {
        is_elevated: false,
        vbs_enabled: true,
        hvci_enabled: true,
        vanguard_detected: true,
        faceit_detected: false,
        bitlocker_policy_detected: false,
    };
    let combo = compute_hardware_combo(&cpu, &graphics, &power, &security);
    SystemProfile {
        os,
        cpu,
        graphics,
        memory,
        power,
        battery_health: hardware_probe::battery::BatteryHealthInfo {
            available: false,
            designed_capacity_mwh: None,
            full_charged_capacity_mwh: None,
            wear_level_percent: None,
            discharge_rate_mw: None,
            cycle_count: None,
            oem_manufacturer: "Test".into(),
            recommended_charge_limit_tool: "Test".into(),
        },
        msi_devices: Vec::new(),
        security,
        combo,
        displays: Vec::new(),
    }
}

fn temp_backup_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("winutility_db_test_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn manifests_integrity_locales_and_no_placebos() {
    let manifests = load_embedded_manifests().expect("manifests parse");
    assert_eq!(manifests.profiles.profiles.len(), 10);
    assert!(manifests.tweaks.tweaks.len() >= 30);

    let tweak_ids: BTreeSet<&str> = manifests.tweaks.tweaks.iter().map(|t| t.id.as_str()).collect();
    for profile in &manifests.profiles.profiles {
        for tid in &profile.tweak_ids {
            assert!(tweak_ids.contains(tid.as_str()), "Broken tweak id '{}' in profile '{}'", tid, profile.id);
        }
    }

    let es_tweaks = manifests.locales["es"]["tweaks"].as_object().unwrap();
    let en_tweaks = manifests.locales["en"]["tweaks"].as_object().unwrap();
    for tweak in &manifests.tweaks.tweaks {
        assert!(es_tweaks.contains_key(&tweak.id), "Missing ES translation for {}", tweak.id);
        assert!(en_tweaks.contains_key(&tweak.id), "Missing EN translation for {}", tweak.id);
        for field in ["title", "simple", "tradeoffs", "risk_badge"] {
            assert!(es_tweaks[&tweak.id][field].is_string(), "ES {} missing {}", tweak.id, field);
            assert!(en_tweaks[&tweak.id][field].is_string(), "EN {} missing {}", tweak.id, field);
        }
    }

    let raw = manifest::EMBEDDED_TWEAKS_JSON.to_ascii_lowercase();
    assert!(!raw.contains("useplatformclock"));
    assert!(!raw.contains("clearpagefileatshutdown"));
    assert!(!raw.contains("pagingfiles"));
    assert!(!raw.contains("disableantispyware"));
    assert!(!raw.contains("edgewebview2runtime"));
}

#[test]
fn hardware_os_filters_and_laptop_shield() {
    let manifests = load_embedded_manifests().unwrap();
    let reg = InMemoryMockBackend::new();
    let svc = InMemoryMockBackend::new();

    let win10_laptop = mock_system(OsFamily::Windows10, 19044, FormFactor::Laptop, GpuVendor::Intel, RyzenX3dTier::None);
    let end_task = manifests.tweaks.tweaks.iter().find(|t| t.id == "end_task_taskbar").unwrap();
    assert_eq!(evaluate_tweak(end_task, &win10_laptop, &reg, &svc).compatibility, CompatibilityState::NotApplicableOs);

    let power_throt = manifests.tweaks.tweaks.iter().find(|t| t.id == "power_throttling_off").unwrap();
    assert_eq!(evaluate_tweak(power_throt, &win10_laptop, &reg, &svc).compatibility, CompatibilityState::BlockedByGuard);

    let preview = preview_profile("gaming", &win10_laptop, &manifests, &reg, &svc).unwrap();
    assert!(preview.laptop_variant_applied);
    assert!(preview.blocked_tweak_ids.contains(&"power_throttling_off".to_string()));
}

#[test]
fn full_apply_snapshot_and_rollback_cycle() {
    let manifests = load_embedded_manifests().unwrap();
    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();

    // Seed existing registry values, bitmask, GPU subkey, and service
    backend.seed_reg(
        RegistryHive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
        "AllowTelemetry",
        StoredRegistryValue::Dword(3),
    );
    backend.seed_reg(
        RegistryHive::Hklm,
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0000",
        "FeatureTestControl",
        StoredRegistryValue::Dword(0x04),
    );
    backend.seed_gpu_subkey(
        "AMD",
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0001",
    );
    backend.seed_reg(
        RegistryHive::Hklm,
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0001",
        "EnableUlps",
        StoredRegistryValue::Dword(1),
    );
    backend.seed_service("DiagTrack", ServiceStartup::Automatic);

    let sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Amd, RyzenX3dTier::DualCcdX3d);
    let ids = vec![
        "telemetry_basic".to_string(),
        "telemetry_services_disable".to_string(),
        "gpu_amd_ulps_disable".to_string(),
        "mpo_smart_fix".to_string(), // does not exist initially -> should be deleted on rollback
    ];

    // 1) DryRun MUST NOT mutate backend
    let dry_opts = ApplyOptions {
        mode: ExecutionMode::DryRun,
        create_backup: true,
        create_restore_point: false,
    };
    let dry = apply_tweaks(&ids, "Dry Test", dry_opts, &sys, &manifests, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(dry.snapshot.as_ref().unwrap().status, SnapshotStatus::DryRunSimulated);
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry").unwrap(),
        Some(StoredRegistryValue::Dword(3))
    );

    // 2) Live apply
    let live_opts = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };
    let live = apply_tweaks(&ids, "Live Test", live_opts, &sys, &manifests, &backend, &backend, &backup_dir).unwrap();
    let live_snap = live.snapshot.as_ref().unwrap();
    assert_eq!(live_snap.status, SnapshotStatus::Active);
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry").unwrap(),
        Some(StoredRegistryValue::Dword(0))
    );
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Microsoft\\Windows\\Dwm", "OverlayMinFPS").unwrap(),
        Some(StoredRegistryValue::Dword(0))
    );
    assert_eq!(backend.get_startup("DiagTrack").unwrap(), Some(ServiceStartup::Disabled));

    // Check DPST bitmask on Intel desktop (dynamic GPU class lookup)
    backend.seed_gpu_subkey(
        "INTEL",
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0000",
    );
    let intel_sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Intel, RyzenX3dTier::None);
    let dpst = apply_tweaks(&["igpu_intel_dpst_disable".into()], "DPST", live_opts, &intel_sys, &manifests, &backend, &backend, &backup_dir).unwrap();
    let dpst_snap = dpst.snapshot.as_ref().unwrap();
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0000", "FeatureTestControl").unwrap(),
        Some(StoredRegistryValue::Dword(0x14))
    );

    // 3) Rollback both live sessions and verify exact original state
    let rb_dpst = rollback_snapshot(&dpst_snap.id, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(rb_dpst.snapshot.status, SnapshotStatus::Reverted);
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0000", "FeatureTestControl").unwrap(),
        Some(StoredRegistryValue::Dword(0x04))
    );

    let rb_live = rollback_snapshot(&live_snap.id, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(rb_live.snapshot.status, SnapshotStatus::Reverted);
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry").unwrap(),
        Some(StoredRegistryValue::Dword(3))
    );
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Microsoft\\Windows\\Dwm", "OverlayMinFPS").unwrap(),
        None
    );
    assert_eq!(backend.get_startup("DiagTrack").unwrap(), Some(ServiceStartup::Automatic));

    let listed = list_snapshots(&backup_dir).unwrap();
    assert_eq!(listed.len(), 3);

    // Export / import round-trip
    let exported = export_selection_json(Some("gaming".into()), ids.clone()).unwrap();
    let imported = import_selection_json(&exported).unwrap();
    assert_eq!(imported.tweak_ids, ids);

    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn apply_without_backup_skips_snapshot_creation() {
    let manifests = load_embedded_manifests().unwrap();
    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();
    let sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);

    let res = apply_tweaks(
        &["telemetry_basic".into()],
        "No Backup",
        ApplyOptions {
            mode: ExecutionMode::Live,
            create_backup: false,
            create_restore_point: false,
        },
        &sys,
        &manifests,
        &backend,
        &backend,
        &backup_dir,
    )
    .unwrap();

    assert!(res.snapshot.is_none());
    assert!(!res.backup_created);
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry").unwrap(),
        Some(StoredRegistryValue::Dword(0))
    );
    assert!(list_snapshots(&backup_dir).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn apply_with_restore_point_dry_run_simulates_safely() {
    let manifests = load_embedded_manifests().unwrap();
    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();
    let sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);

    let res = apply_tweaks(
        &["telemetry_basic".into()],
        "RP;Test$(whoami)",
        ApplyOptions {
            mode: ExecutionMode::DryRun,
            create_backup: true,
            create_restore_point: true,
        },
        &sys,
        &manifests,
        &backend,
        &backend,
        &backup_dir,
    )
    .unwrap();

    assert!(res.restore_point_created);
    assert!(res.logs.iter().any(|l| l.action_summary.contains("CREATE SYSTEM RESTORE POINT")));
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry").unwrap(),
        None
    );
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn rollback_all_active_reverts_overlapping_sessions_in_reverse_order() {
    let manifests = load_embedded_manifests().unwrap();
    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();
    backend.seed_reg(
        RegistryHive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
        "AllowTelemetry",
        StoredRegistryValue::Dword(3),
    );
    let sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);
    let opts = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };

    apply_tweaks(&["telemetry_basic".into()], "Session 1", opts, &sys, &manifests, &backend, &backend, &backup_dir).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    apply_tweaks(&["mpo_smart_fix".into()], "Session 2", opts, &sys, &manifests, &backend, &backend, &backup_dir).unwrap();

    let batch = rollback_all_active(Some(false), &backend, &backend, &backup_dir).unwrap();
    assert_eq!(batch.reverted_sessions, 2);
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry").unwrap(),
        Some(StoredRegistryValue::Dword(3))
    );
    assert_eq!(
        backend.read_value(RegistryHive::Hklm, "SOFTWARE\\Microsoft\\Windows\\Dwm", "OverlayMinFPS").unwrap(),
        None
    );
    assert!(list_snapshots(&backup_dir).unwrap().iter().all(|s| s.status == SnapshotStatus::Reverted));
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn maintenance_whitelist_and_shader_dry_run() {
    assert!(maintenance::legacy_panel_command("sound").is_some());
    assert!(maintenance::legacy_panel_command("invalid_panel").is_none());
    let dry_repair = maintenance::run_repair("sfc_dism", true);
    assert!(dry_repair.dry_run && dry_repair.success);

    let dir = temp_backup_dir();
    let dummy_shader = dir.join("test.bin");
    std::fs::write(&dummy_shader, vec![1u8; 2048]).unwrap();
    let locs = vec![("test_cache", "Test Cache", "Test", dir.clone())];
    let res = maintenance::clean_shader_caches_in(&locs, &["test_cache".into()], true);
    assert!(res.dry_run);
    assert!(dummy_shader.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn updates_profile_apply_detect_and_rollback() {
    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();
    let opts = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };

    let res = updates::apply_update_profile("security_no_gpu_drivers", opts, &backend, &backup_dir).unwrap();
    let status = updates::get_updates_status(&backend);
    assert_eq!(status.active_profile, "security_no_gpu_drivers");
    assert!(status.gpu_drivers_blocked);

    let snap_id = res.snapshot.unwrap().id;
    rollback_snapshot(&snap_id, &backend, &backend, &backup_dir).unwrap();
    let reverted = updates::get_updates_status(&backend);
    assert_eq!(reverted.active_profile, "windows_default");
    assert!(!reverted.gpu_drivers_blocked);
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn updates_exit_pause_and_mpo_default_rollback() {
    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();
    let opts = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };

    updates::apply_update_profile("controlled_pause_35d", opts, &backend, &backup_dir).unwrap();
    assert_eq!(updates::get_updates_status(&backend).active_profile, "controlled_pause_35d");

    // Switching to recommended must clear PauseUpdatesExpiryTime
    let rec = updates::apply_update_profile("recommended", opts, &backend, &backup_dir).unwrap();
    assert_eq!(updates::get_updates_status(&backend).active_profile, "recommended");
    rollback_snapshot(&rec.snapshot.unwrap().id, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(updates::get_updates_status(&backend).active_profile, "controlled_pause_35d");

    // MPO smart_fix -> default must create a snapshot and allow exact rollback
    hardware_controls::set_mpo_mode(
        hardware_controls::MpoTarget::SmartFix,
        opts,
        &backend,
        &backup_dir,
    )
    .unwrap();
    let mpo_def = hardware_controls::set_mpo_mode(
        hardware_controls::MpoTarget::Default,
        opts,
        &backend,
        &backup_dir,
    )
    .unwrap();
    assert_eq!(
        backend
            .read_value(RegistryHive::Hklm, "SOFTWARE\\Microsoft\\Windows\\Dwm", "OverlayMinFPS")
            .unwrap(),
        None
    );
    rollback_snapshot(&mpo_def.snapshot.unwrap().id, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(
        backend
            .read_value(RegistryHive::Hklm, "SOFTWARE\\Microsoft\\Windows\\Dwm", "OverlayMinFPS")
            .unwrap(),
        Some(StoredRegistryValue::Dword(0))
    );
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn wsl2_feature_includes_vm_platform_and_restore_point_dry_run() {
    let wsl_res = maintenance::toggle_windows_feature("wsl2", true, true);
    assert!(wsl_res.dry_run && wsl_res.success);
    assert!(wsl_res
        .logs
        .iter()
        .any(|l| l.contains("Microsoft-Windows-Subsystem-Linux")));
    assert!(wsl_res
        .logs
        .iter()
        .any(|l| l.contains("VirtualMachinePlatform")));

    let rp = maintenance::create_restore_point("Before Tweaks", true);
    assert!(rp.dry_run && rp.success);
    assert!(rp.summary.contains("WinUtility DB - Before Tweaks"));
}

#[test]
fn updates_extended_pause_100y_detect_switch_and_rollback() {
    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();
    let opts = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };

    let ext = updates::apply_update_profile("extended_pause_100y", opts, &backend, &backup_dir).unwrap();
    let status = updates::get_updates_status(&backend);
    assert_eq!(status.active_profile, "extended_pause_100y");
    let exp = status.pause_expiry.as_deref().unwrap();
    let exp_year: i32 = exp[0..4].parse().unwrap();
    assert!(exp_year >= 2099);

    assert_eq!(
        backend
            .read_value(
                RegistryHive::Hklm,
                "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings",
                "FlightSettingsMaxPauseDays",
            )
            .unwrap(),
        Some(StoredRegistryValue::Dword(36500))
    );
    assert!(backend
        .read_value(
            RegistryHive::Hklm,
            "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings",
            "PauseUpdatesStartTime",
        )
        .unwrap()
        .is_some());

    rollback_snapshot(&ext.snapshot.unwrap().id, &backend, &backend, &backup_dir).unwrap();
    let reverted = updates::get_updates_status(&backend);
    assert_eq!(reverted.active_profile, "windows_default");
    assert_eq!(reverted.pause_expiry, None);
    assert_eq!(
        backend
            .read_value(
                RegistryHive::Hklm,
                "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings",
                "FlightSettingsMaxPauseDays",
            )
            .unwrap(),
        None
    );

    updates::apply_update_profile("extended_pause_100y", opts, &backend, &backup_dir).unwrap();
    updates::apply_update_profile("controlled_pause_35d", opts, &backend, &backup_dir).unwrap();
    assert_eq!(updates::get_updates_status(&backend).active_profile, "controlled_pause_35d");
    assert_eq!(
        backend
            .read_value(
                RegistryHive::Hklm,
                "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings",
                "FlightSettingsMaxPauseDays",
            )
            .unwrap(),
        None
    );

    updates::apply_update_profile("windows_default", opts, &backend, &backup_dir).unwrap();
    let def = updates::get_updates_status(&backend);
    assert_eq!(def.active_profile, "windows_default");
    assert_eq!(def.pause_expiry, None);

    let _ = std::fs::remove_dir_all(&backup_dir);
}

// --- Phase D: Power Engine 5 Mandatory CI Tests ---

use power_engine::{
    apply_power_plan, load_embedded_power_plans, parse_s3_supported, rollback_power_plan,
    InstalledPowerScheme, PowerApplyOptions, PowerCfgProvider, PowerEngineError,
    GUID_BALANCED, GUID_ULTIMATE_PERFORMANCE, SET_CPMINCORES, SET_PCIE_ASPM,
    SET_PERFBOOSTMODE, SET_PROCTHROTTLEMAX,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct MockPowerState {
    active_guid: String,
    schemes: Vec<InstalledPowerScheme>,
    exported_files: Vec<(String, std::path::PathBuf)>,
    duplicated_from: Vec<String>,
    ac_writes: Vec<(String, String, u32)>,
    dc_writes: Vec<(String, String, u32)>,
    sleep_raw: String,
    next_id: usize,
}

struct MockPowerCfgProvider {
    state: Arc<Mutex<MockPowerState>>,
}

impl MockPowerCfgProvider {
    fn new(initial_guid: &str, sleep_raw: &str) -> Self {
        Self {
            state: Arc::new(Mutex::new(MockPowerState {
                active_guid: initial_guid.to_string(),
                schemes: vec![
                    InstalledPowerScheme {
                        guid: GUID_BALANCED.into(),
                        name: "Equilibrado".into(),
                        active: initial_guid == GUID_BALANCED,
                    },
                    InstalledPowerScheme {
                        guid: initial_guid.to_string(),
                        name: "Original User Plan".into(),
                        active: true,
                    },
                ],
                sleep_raw: sleep_raw.to_string(),
                ..Default::default()
            })),
        }
    }
}

impl PowerCfgProvider for MockPowerCfgProvider {
    fn get_active_scheme(&self) -> Result<String, String> {
        Ok(self.state.lock().unwrap().active_guid.clone())
    }
    fn list_schemes(&self) -> Result<Vec<InstalledPowerScheme>, String> {
        Ok(self.state.lock().unwrap().schemes.clone())
    }
    fn export_scheme(&self, guid: &str, dest_path: &std::path::Path) -> Result<(), String> {
        if let Some(parent) = dest_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(dest_path, b"MOCK_POW_BACKUP").map_err(|e| e.to_string())?;
        self.state
            .lock()
            .unwrap()
            .exported_files
            .push((guid.to_string(), dest_path.to_path_buf()));
        Ok(())
    }
    fn import_scheme(&self, pow_path: &std::path::Path) -> Result<String, String> {
        let mut st = self.state.lock().unwrap();
        st.next_id += 1;
        let guid = format!("aaaaaaaa-0000-0000-0000-{:012}", st.next_id);
        st.schemes.push(InstalledPowerScheme {
            guid: guid.clone(),
            name: format!("Imported {}", pow_path.display()),
            active: false,
        });
        Ok(guid)
    }
    fn duplicate_scheme(&self, base_guid: &str) -> Result<String, String> {
        let mut st = self.state.lock().unwrap();
        st.duplicated_from.push(base_guid.to_string());
        st.next_id += 1;
        let guid = format!("bbbbbbbb-0000-0000-0000-{:012}", st.next_id);
        st.schemes.push(InstalledPowerScheme {
            guid: guid.clone(),
            name: "Cloned".into(),
            active: false,
        });
        Ok(guid)
    }
    fn change_name(&self, guid: &str, name: &str, _description: &str) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        if let Some(s) = st.schemes.iter_mut().find(|x| x.guid == guid) {
            s.name = name.to_string();
        }
        Ok(())
    }
    fn set_ac_value_index(&self, _scheme: &str, _sub: &str, setting: &str, val: u32) -> Result<(), String> {
        self.state.lock().unwrap().ac_writes.push((setting.to_string(), "ac".into(), val));
        Ok(())
    }
    fn set_dc_value_index(&self, _scheme: &str, _sub: &str, setting: &str, val: u32) -> Result<(), String> {
        self.state.lock().unwrap().dc_writes.push((setting.to_string(), "dc".into(), val));
        Ok(())
    }
    fn set_active(&self, guid: &str) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        st.active_guid = guid.to_string();
        for s in &mut st.schemes {
            s.active = s.guid.eq_ignore_ascii_case(guid);
        }
        Ok(())
    }
    fn delete_scheme(&self, guid: &str) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();
        st.schemes.retain(|s| s.guid != guid);
        Ok(())
    }
    fn query_sleep_states_raw(&self) -> Result<String, String> {
        Ok(self.state.lock().unwrap().sleep_raw.clone())
    }
}

#[test]
fn test_1_power_template_selection_by_cpu() {
    let m = load_embedded_power_plans().unwrap();
    assert_eq!(m.plans.len(), 10);

    let backup_dir = temp_backup_dir();
    let x3d_sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Amd, RyzenX3dTier::DualCcdX3d);
    let provider_x3d = MockPowerCfgProvider::new(GUID_BALANCED, "Standby (S3)\nHibernate");
    let res_x3d = apply_power_plan("plan_apex_gaming", PowerApplyOptions::default(), &x3d_sys, &provider_x3d, &backup_dir).unwrap();
    assert_eq!(res_x3d.base_guid, GUID_BALANCED);
    assert_ne!(res_x3d.base_guid, GUID_ULTIMATE_PERFORMANCE);
    assert!(!provider_x3d.state.lock().unwrap().ac_writes.iter().any(|(s, _, _)| s == SET_CPMINCORES));

    let mut intel_hybrid = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);
    intel_hybrid.cpu.is_hybrid = true;
    intel_hybrid.cpu.brand = "Intel Core Ultra 9 285K".into();
    let provider_hybrid = MockPowerCfgProvider::new(GUID_BALANCED, "Standby (S3)");
    let res_hybrid = apply_power_plan("plan_apex_gaming", PowerApplyOptions::default(), &intel_hybrid, &provider_hybrid, &backup_dir).unwrap();
    assert_eq!(res_hybrid.base_guid, GUID_BALANCED);

    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn test_2_power_laptop_blocks_extreme_and_idle_disable() {
    let backup_dir = temp_backup_dir();
    let laptop = mock_system(OsFamily::Windows11, 26100, FormFactor::Laptop, GpuVendor::Nvidia, RyzenX3dTier::None);
    let provider = MockPowerCfgProvider::new(GUID_BALANCED, "Standby (S0 Low Power Idle)");

    let err_extreme = apply_power_plan("plan_zero_latency_overdrive", PowerApplyOptions::default(), &laptop, &provider, &backup_dir);
    assert!(matches!(err_extreme, Err(PowerEngineError::LaptopGuardrailViolation(_))));

    let err_idle = apply_power_plan(
        "plan_balanced_pro",
        PowerApplyOptions { dry_run: false, enable_idle_disable: true, allow_intel_arc_aspm_override: false },
        &laptop,
        &provider,
        &backup_dir,
    );
    assert!(matches!(err_idle, Err(PowerEngineError::LaptopGuardrailViolation(_))));
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn test_3_power_intel_arc_preserves_pcie_aspm() {
    let backup_dir = temp_backup_dir();
    let mut arc_pc = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Intel, RyzenX3dTier::None);
    arc_pc.graphics.adapters[0].name = "Intel Arc B580".into();
    arc_pc.graphics.adapters[0].is_integrated = false;

    let provider = MockPowerCfgProvider::new(GUID_BALANCED, "Standby (S3)");
    apply_power_plan("plan_balanced_pro", PowerApplyOptions::default(), &arc_pc, &provider, &backup_dir).unwrap();

    let aspm_writes: Vec<u32> = provider
        .state
        .lock()
        .unwrap()
        .ac_writes
        .iter()
        .filter(|(s, _, _)| s == SET_PCIE_ASPM)
        .map(|(_, _, v)| *v)
        .collect();
    assert!(!aspm_writes.is_empty());
    assert!(aspm_writes.iter().all(|&v| v > 0));
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn test_4_power_backup_and_exact_rollback() {
    let backup_dir = temp_backup_dir();
    let orig_guid = "11111111-2222-3333-4444-555555555555";
    let desktop = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);
    let provider = MockPowerCfgProvider::new(orig_guid, "Standby (S3)");

    let applied = apply_power_plan("plan_balanced_pro", PowerApplyOptions::default(), &desktop, &provider, &backup_dir).unwrap();
    let pow_path = std::path::PathBuf::from(applied.backup_pow_path.unwrap());
    assert!(pow_path.exists());
    assert_ne!(provider.get_active_scheme().unwrap(), orig_guid);

    let rb = rollback_power_plan(false, &provider, &backup_dir).unwrap();
    assert_eq!(rb.restored_guid, orig_guid);
    assert_eq!(provider.get_active_scheme().unwrap(), orig_guid);
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn test_5_power_ac_dc_parity_and_s0_no_platform_override() {
    let backup_dir = temp_backup_dir();
    let s0_only_out = "The following sleep states are available on this system:\n  Standby (S0 Low Power Idle) Network Connected\nThe following sleep states are not available on this system:\n  Standby (S3)";
    assert!(!parse_s3_supported(s0_only_out));

    let laptop = mock_system(OsFamily::Windows11, 26100, FormFactor::Laptop, GpuVendor::Amd, RyzenX3dTier::None);
    let provider = MockPowerCfgProvider::new(GUID_BALANCED, s0_only_out);
    let res = apply_power_plan("plan_mobile_health", PowerApplyOptions::default(), &laptop, &provider, &backup_dir).unwrap();

    assert!(!res.platform_aoac_override_touched);
    let st = provider.state.lock().unwrap();
    let dc_map: HashMap<String, u32> = st.dc_writes.iter().map(|(k, _, v)| (k.clone(), *v)).collect();
    assert_eq!(dc_map.get(SET_PROCTHROTTLEMAX), Some(&80));
    assert_eq!(dc_map.get(SET_PERFBOOSTMODE), Some(&0));
    assert_eq!(dc_map.get(SET_PCIE_ASPM), Some(&2));
    drop(st);
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn bitmask_same_session_composition_and_rollback() {
    let manifests = load_embedded_manifests().unwrap();
    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();
    let sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);
    let opts = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };

    let res = apply_tweaks(
        &["prefer_ipv4_over_ipv6".into(), "teredo_disable".into()],
        "Net Bitmask Compose",
        opts,
        &sys,
        &manifests,
        &backend,
        &backend,
        &backup_dir,
    )
    .unwrap();
    assert_eq!(
        backend
            .read_value(
                RegistryHive::Hklm,
                "SYSTEM\\CurrentControlSet\\Services\\Tcpip6\\Parameters",
                "DisabledComponents",
            )
            .unwrap(),
        Some(StoredRegistryValue::Dword(40))
    );

    rollback_snapshot(&res.snapshot.unwrap().id, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(
        backend
            .read_value(
                RegistryHive::Hklm,
                "SYSTEM\\CurrentControlSet\\Services\\Tcpip6\\Parameters",
                "DisabledComponents",
            )
            .unwrap(),
        None
    );
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn all_54_tweaks_full_idempotency_and_exact_rollback_cycle() {
    let manifests = load_embedded_manifests().unwrap();
    let total = manifests.tweaks.tweaks.len();
    assert!(total >= 54, "Expected >= 54 tweaks, found {}", total);

    let mut covered = 0usize;
    for tweak in &manifests.tweaks.tweaks {
        let backup_dir = temp_backup_dir();
        let backend = InMemoryMockBackend::new();

        backend.seed_gpu_subkey(
            "AMD",
            "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0000",
        );
        backend.seed_gpu_subkey(
            "INTEL",
            "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0001",
        );
        backend.seed_gpu_subkey(
            "NVIDIA",
            "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0002",
        );

        for action in &tweak.actions {
            match action {
                manifest::TweakAction::Service { service_name, .. } => {
                    backend.seed_service(service_name, ServiceStartup::Manual);
                }
                manifest::TweakAction::RegistryBitmask {
                    hive,
                    path,
                    value_name,
                    only_if_exists: true,
                    vendor_match,
                    ..
                } => {
                    if let Some(vm) = vendor_match {
                        for sub in backend.find_gpu_class_subkeys(vm).unwrap() {
                            backend.seed_reg(*hive, &sub, value_name, StoredRegistryValue::Dword(0xAA));
                        }
                    } else {
                        backend.seed_reg(*hive, path, value_name, StoredRegistryValue::Dword(0xAA));
                    }
                }
                manifest::TweakAction::RegistryGpuClass {
                    vendor_match,
                    value_name,
                    only_if_exists: true,
                    revert_value,
                    ..
                } => {
                    for sub in backend.find_gpu_class_subkeys(vendor_match).unwrap() {
                        backend.seed_reg(
                            RegistryHive::Hklm,
                            &sub,
                            value_name,
                            StoredRegistryValue::Dword(*revert_value),
                        );
                    }
                }
                _ => {}
            }
        }

        let os_family = if tweak.os_support.iter().any(|s| s == "win11") {
            OsFamily::Windows11
        } else {
            OsFamily::Windows10
        };
        let build = if os_family == OsFamily::Windows11 {
            tweak.min_build.unwrap_or(26100).max(26100)
        } else {
            tweak.min_build.unwrap_or(19044).max(19044)
        };
        let form_factor = if tweak.hardware_filter.form_factor.iter().any(|f| f == "laptop")
            && !tweak.hardware_filter.form_factor.iter().any(|f| f == "desktop")
        {
            FormFactor::Laptop
        } else {
            FormFactor::Desktop
        };
        let gpu_vendor = match tweak.hardware_filter.gpu_vendor.first().map(|s| s.as_str()) {
            Some("amd") => GpuVendor::Amd,
            Some("intel") => GpuVendor::Intel,
            _ => GpuVendor::Nvidia,
        };

        let mut sys = mock_system(os_family, build, form_factor, gpu_vendor, RyzenX3dTier::None);
        if tweak.hardware_filter.cpu_vendor.iter().any(|c| c == "amd") {
            sys.cpu.vendor = CpuVendor::Amd;
        }
        if tweak.guard.as_deref() == Some("intel_hybrid") {
            sys.cpu.is_hybrid = false;
        }

        let state_a_reg = backend.registry.lock().unwrap().clone();
        let state_a_svc = backend.services.lock().unwrap().clone();

        let opts = ApplyOptions {
            mode: ExecutionMode::Live,
            create_backup: true,
            create_restore_point: false,
        };
        let ids = vec![tweak.id.clone()];
        let res1 = apply_tweaks(&ids, "Idempotency 1", opts, &sys, &manifests, &backend, &backend, &backup_dir).unwrap();
        assert_eq!(res1.applied_count, 1, "Tweak '{}' should apply cleanly", tweak.id);
        let snap1 = res1.snapshot.unwrap();

        let state_b_reg = backend.registry.lock().unwrap().clone();
        let state_b_svc = backend.services.lock().unwrap().clone();

        // Re-apply identical tweak -> State B MUST be invariant (idempotent)
        let res2 = apply_tweaks(&ids, "Idempotency 2", opts, &sys, &manifests, &backend, &backend, &backup_dir).unwrap();
        assert_eq!(res2.applied_count, 1);
        let state_b2_reg = backend.registry.lock().unwrap().clone();
        let state_b2_svc = backend.services.lock().unwrap().clone();
        assert_eq!(state_b_reg, state_b2_reg, "Registry not idempotent for tweak '{}'", tweak.id);
        assert_eq!(state_b_svc, state_b2_svc, "Service not idempotent for tweak '{}'", tweak.id);

        // Rollback first snapshot -> Exact State A restored
        rollback_snapshot(&snap1.id, &backend, &backend, &backup_dir).unwrap();
        let state_restored_reg = backend.registry.lock().unwrap().clone();
        let state_restored_svc = backend.services.lock().unwrap().clone();
        assert_eq!(state_a_reg, state_restored_reg, "Registry rollback mismatch for '{}'", tweak.id);
        assert_eq!(state_a_svc, state_restored_svc, "Service rollback mismatch for '{}'", tweak.id);

        covered += 1;
        let _ = std::fs::remove_dir_all(&backup_dir);
    }

    assert_eq!(covered, total);
}

struct FailingRegistryMock {
    inner: InMemoryMockBackend,
    write_counter: std::sync::atomic::AtomicUsize,
    fail_on_write: usize,
}

impl RegistryBackend for FailingRegistryMock {
    fn read_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
    ) -> Result<Option<StoredRegistryValue>, backends::BackendError> {
        self.inner.read_value(hive, path, value_name)
    }
    fn write_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
        value: &StoredRegistryValue,
    ) -> Result<(), backends::BackendError> {
        let n = self.write_counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if n == self.fail_on_write {
            return Err(backends::BackendError::Registry(
                path.to_string(),
                "Simulated mid-session crash".into(),
            ));
        }
        self.inner.write_value(hive, path, value_name, value)
    }
    fn delete_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
    ) -> Result<(), backends::BackendError> {
        self.inner.delete_value(hive, path, value_name)
    }
    fn find_gpu_class_subkeys(&self, vendor_match: &str) -> Result<Vec<String>, backends::BackendError> {
        self.inner.find_gpu_class_subkeys(vendor_match)
    }
}

#[test]
fn wal_crash_recovery_reverts_partial_live_session() {
    let manifests = load_embedded_manifests().unwrap();
    let backup_dir = temp_backup_dir();
    let mock = FailingRegistryMock {
        inner: InMemoryMockBackend::new(),
        write_counter: std::sync::atomic::AtomicUsize::new(0),
        fail_on_write: 3,
    };
    mock.inner.seed_reg(
        RegistryHive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
        "AllowTelemetry",
        StoredRegistryValue::Dword(3),
    );
    mock.inner.seed_reg(
        RegistryHive::Hklm,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\DataCollection",
        "AllowTelemetry",
        StoredRegistryValue::Dword(3),
    );
    mock.inner.seed_reg(
        RegistryHive::Hkcu,
        "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo",
        "Enabled",
        StoredRegistryValue::Dword(1),
    );

    let sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);
    let opts = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };
    let ids = vec![
        "telemetry_basic".to_string(),
        "advertising_id".to_string(),
        "location_tracking".to_string(),
    ];

    let err = apply_tweaks(&ids, "Crash Simulation", opts, &sys, &manifests, &mock, &mock.inner, &backup_dir);
    assert!(err.is_err(), "Expected simulated failure on 3rd registry write");

    let pending = wal::detect_pending_wal(&backup_dir).expect("WAL should be present after crash");
    assert_eq!(pending.applied_count, 2);
    assert!(pending.planned_count >= 4);

    // First 2 mutations took effect prior to crash
    assert_eq!(
        mock.inner
            .read_value(RegistryHive::Hklm, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry")
            .unwrap(),
        Some(StoredRegistryValue::Dword(0))
    );
    // 3rd entry aborted before writing
    assert_eq!(
        mock.inner
            .read_value(RegistryHive::Hkcu, "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo", "Enabled")
            .unwrap(),
        Some(StoredRegistryValue::Dword(1))
    );

    let recovery = wal::recover_pending_wal(&mock.inner, &mock.inner, &backup_dir)
        .unwrap()
        .expect("WAL recovery should execute");
    assert_eq!(recovery.restored_entries, 2);
    assert!(wal::detect_pending_wal(&backup_dir).is_none());

    // Matching SessionSnapshot must transition to Reverted (no orphan Active snapshot!)
    let snaps = list_snapshots(&backup_dir).unwrap();
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].status, SnapshotStatus::Reverted);

    // Exact original values restored
    assert_eq!(
        mock.inner
            .read_value(RegistryHive::Hklm, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "AllowTelemetry")
            .unwrap(),
        Some(StoredRegistryValue::Dword(3))
    );
    assert_eq!(
        mock.inner
            .read_value(RegistryHive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\DataCollection", "AllowTelemetry")
            .unwrap(),
        Some(StoredRegistryValue::Dword(3))
    );
    assert_eq!(
        mock.inner
            .read_value(RegistryHive::Hkcu, "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo", "Enabled")
            .unwrap(),
        Some(StoredRegistryValue::Dword(1))
    );

    // Also test sudden mid-syscall crash where in_flight_index = Some(1) while applied_count = 1
    let sudden_journal = wal::WalJournal {
        session_id: "sudden-crash-test".into(),
        label: "Sudden Crash".into(),
        started_at: chrono::Utc::now(),
        planned_entries: vec![
            snapshot::SnapshotEntry::Registry {
                tweak_id: "t1".into(),
                hive: RegistryHive::Hklm,
                path: "SOFTWARE\\Test".into(),
                value_name: "A".into(),
                previous_value: Some(StoredRegistryValue::Dword(1)),
                new_value: Some(StoredRegistryValue::Dword(0)),
            },
            snapshot::SnapshotEntry::Registry {
                tweak_id: "t2".into(),
                hive: RegistryHive::Hklm,
                path: "SOFTWARE\\Test".into(),
                value_name: "B".into(),
                previous_value: None,
                new_value: Some(StoredRegistryValue::Dword(9)),
            },
        ],
        applied_count: 1,
        in_flight_index: Some(1),
    };
    mock.inner
        .write_value(RegistryHive::Hklm, "SOFTWARE\\Test", "A", &StoredRegistryValue::Dword(0))
        .unwrap();
    mock.inner
        .write_value(RegistryHive::Hklm, "SOFTWARE\\Test", "B", &StoredRegistryValue::Dword(9))
        .unwrap();
    wal::begin_wal(&backup_dir, &sudden_journal).unwrap();
    let pending_sudden = wal::detect_pending_wal(&backup_dir).unwrap();
    assert_eq!(pending_sudden.applied_count, 2);
    let rec_sudden = wal::recover_pending_wal(&mock.inner, &mock.inner, &backup_dir)
        .unwrap()
        .unwrap();
    assert_eq!(rec_sudden.restored_entries, 2);
    assert_eq!(
        mock.inner.read_value(RegistryHive::Hklm, "SOFTWARE\\Test", "A").unwrap(),
        Some(StoredRegistryValue::Dword(1))
    );
    assert_eq!(
        mock.inner.read_value(RegistryHive::Hklm, "SOFTWARE\\Test", "B").unwrap(),
        None
    );

    let _ = std::fs::remove_dir_all(&backup_dir);
}

fn validate_json_against_schema(
    data: &serde_json::Value,
    schema: &serde_json::Value,
    path: &str,
    errs: &mut Vec<String>,
) {
    if let Some(ty) = schema.get("type") {
        let allowed: Vec<&str> = match ty {
            serde_json::Value::String(s) => vec![s.as_str()],
            serde_json::Value::Array(arr) => arr.iter().filter_map(|v| v.as_str()).collect(),
            _ => Vec::new(),
        };
        let actual = match data {
            serde_json::Value::Null => "null",
            serde_json::Value::Bool(_) => "boolean",
            serde_json::Value::Number(n) => {
                if n.is_i64() || n.is_u64() {
                    "integer"
                } else {
                    "number"
                }
            }
            serde_json::Value::String(_) => "string",
            serde_json::Value::Array(_) => "array",
            serde_json::Value::Object(_) => "object",
        };
        let ok = allowed.contains(&actual) || (actual == "integer" && allowed.contains(&"number"));
        if !ok {
            errs.push(format!("{}: expected {:?}, got {}", path, allowed, actual));
            return;
        }
    }

    if let Some(serde_json::Value::Array(enum_vals)) = schema.get("enum") {
        if !enum_vals.contains(data) {
            errs.push(format!("{}: value {} not in enum", path, data));
        }
    }

    if let Some(s) = data.as_str() {
        if let Some(min_len) = schema.get("minLength").and_then(|v| v.as_u64()) {
            if (s.chars().count() as u64) < min_len {
                errs.push(format!("{}: string shorter than minLength {}", path, min_len));
            }
        }
    }

    if let Some(n) = data.as_i64() {
        if let Some(min_v) = schema.get("minimum").and_then(|v| v.as_i64()) {
            if n < min_v {
                errs.push(format!("{}: {} < minimum {}", path, n, min_v));
            }
        }
        if let Some(max_v) = schema.get("maximum").and_then(|v| v.as_i64()) {
            if n > max_v {
                errs.push(format!("{}: {} > maximum {}", path, n, max_v));
            }
        }
    }

    if let Some(arr) = data.as_array() {
        if let Some(min_i) = schema.get("minItems").and_then(|v| v.as_u64()) {
            if (arr.len() as u64) < min_i {
                errs.push(format!("{}: array len {} < minItems {}", path, arr.len(), min_i));
            }
        }
        if let Some(max_i) = schema.get("maxItems").and_then(|v| v.as_u64()) {
            if (arr.len() as u64) > max_i {
                errs.push(format!("{}: array len {} > maxItems {}", path, arr.len(), max_i));
            }
        }
        if let Some(item_schema) = schema.get("items") {
            for (idx, item) in arr.iter().enumerate() {
                validate_json_against_schema(
                    item,
                    item_schema,
                    &format!("{}[{}]", path, idx),
                    errs,
                );
            }
        }
    } else if let Some(obj) = data.as_object() {
        if let Some(serde_json::Value::Array(reqs)) = schema.get("required") {
            for r in reqs {
                if let Some(req_key) = r.as_str() {
                    if !obj.contains_key(req_key) {
                        errs.push(format!("{}: missing required property '{}'", path, req_key));
                    }
                }
            }
        }
        let props = schema.get("properties").and_then(|v| v.as_object());
        let add_props = schema
            .get("additionalProperties")
            .filter(|v| v.is_object());
        for (k, v) in obj {
            if let Some(prop_schema) = props.and_then(|p| p.get(k)) {
                validate_json_against_schema(v, prop_schema, &format!("{}.{}", path, k), errs);
            } else if let Some(extra_schema) = add_props {
                validate_json_against_schema(v, extra_schema, &format!("{}.{}", path, k), errs);
            }
        }
    }
}

#[test]
fn json_schemas_valid_and_manifests_conform() {
    let pairs = [
        (
            "tweaks.json",
            manifest::EMBEDDED_TWEAKS_JSON,
            include_str!("../../../manifests/schemas/tweaks.schema.json"),
        ),
        (
            "profiles.json",
            manifest::EMBEDDED_PROFILES_JSON,
            include_str!("../../../manifests/schemas/profiles.schema.json"),
        ),
        (
            "apps.json",
            include_str!("../../../manifests/apps.json"),
            include_str!("../../../manifests/schemas/apps.schema.json"),
        ),
        (
            "cleanup_targets.json",
            include_str!("../../../manifests/cleanup_targets.json"),
            include_str!("../../../manifests/schemas/cleanup_targets.schema.json"),
        ),
        (
            "power_plans.json",
            power_engine::EMBEDDED_POWER_PLANS_JSON,
            include_str!("../../../manifests/schemas/power_plans.schema.json"),
        ),
    ];

    for (name, raw_manifest, raw_schema) in pairs {
        let schema_val: serde_json::Value =
            serde_json::from_str(raw_schema).expect("Schema JSON must parse");
        assert_eq!(
            schema_val["$schema"].as_str(),
            Some("https://json-schema.org/draft/2020-12/schema")
        );
        assert_eq!(schema_val["type"].as_str(), Some("object"));
        assert!(schema_val["required"].is_array());

        let manifest_val: serde_json::Value =
            serde_json::from_str(raw_manifest).expect("Manifest JSON must parse");
        let mut errs = Vec::new();
        validate_json_against_schema(&manifest_val, &schema_val, name, &mut errs);
        assert!(
            errs.is_empty(),
            "Schema validation errors for {}: {:?}",
            name,
            errs
        );
    }

    let manifests = load_embedded_manifests().unwrap();
    let apps: serde_json::Value = serde_json::from_str(include_str!("../../../manifests/apps.json")).unwrap();
    let mut seen_tweak_ids = BTreeSet::new();
    for t in &manifests.tweaks.tweaks {
        assert!(seen_tweak_ids.insert(t.id.clone()), "Duplicate tweak id {}", t.id);
    }
    let mut seen_app_ids = BTreeSet::new();
    for a in apps["apps"].as_array().unwrap() {
        let id = a["id"].as_str().unwrap();
        assert!(seen_app_ids.insert(id.to_string()), "Duplicate app id {}", id);
    }
}

#[test]
fn deterministic_fuzz_parsers_never_panic() {
    // Explicit regression check for Spanish Windows powercfg UTF-8 accented output
    let spanish_powercfg =
        "GUID de plan de energía: 381b4222-f694-41f0-9685-ff5bb260df2e  (Equilibrado / Rendimiento máximo) *";
    assert_eq!(
        power_engine::extract_first_guid(spanish_powercfg).as_deref(),
        Some("381b4222-f694-41f0-9685-ff5bb260df2e")
    );

    let backup_dir = temp_backup_dir();
    let backend = InMemoryMockBackend::new();
    let mut seed: u64 = 0xCAFE_1234_5678_9ABC;
    let mut next_u64 = || -> u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    let utf8_accents = ['á', 'é', 'í', 'ó', 'ú', 'ñ', 'ü', '€', '⚡'];
    for iter in 0..1000usize {
        let len = (next_u64() as usize) % 256;
        let mut raw = String::with_capacity(len);
        for j in 0..len {
            if (iter + j) % 7 == 0 {
                raw.push(utf8_accents[(next_u64() as usize) % utf8_accents.len()]);
            } else {
                let code = (next_u64() % 96) as u8 + 32;
                raw.push(code as char);
            }
        }
        if iter % 4 == 0 {
            raw.push('\0');
        }

        let _ = power_engine::extract_first_guid(&raw);

        let sanitized = executor::sanitize_restore_point_label(&raw);
        assert!(!sanitized.is_empty() && sanitized.len() <= 64);

        let _ = power_engine::parse_s3_supported(&raw);
        let _ = import_selection_json(&raw);

        // Corrupt executable paths MUST be safely rejected without panic
        if !raw.to_ascii_lowercase().ends_with(".exe") {
            let res = hardware_controls::set_gpu_preference(
                &raw,
                2,
                ApplyOptions::default(),
                &backend,
                &backup_dir,
            );
            assert!(res.is_err());
        }
    }
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn preview_tweak_diff_is_readonly_and_composes_bitmasks() {
    let manifests = load_embedded_manifests().unwrap();
    let backend = InMemoryMockBackend::new();
    backend.seed_reg(
        RegistryHive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
        "AllowTelemetry",
        StoredRegistryValue::Dword(3),
    );
    let sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);
    let before_reg = backend.registry.lock().unwrap().clone();

    let diff = executor::preview_tweak_diff(
        &[
            "telemetry_basic".into(),
            "prefer_ipv4_over_ipv6".into(),
            "teredo_disable".into(),
        ],
        &sys,
        &manifests,
        &backend,
        &backend,
    )
    .unwrap();

    assert!(diff.changed_count >= 3);
    assert!(diff.entries.iter().any(|e| {
        e.tweak_id == "telemetry_basic"
            && e.current_value.contains("3")
            && e.proposed_value.contains("DWORD 0")
            && e.will_change
    }));
    assert!(diff.entries.iter().any(|e| {
        e.tweak_id == "teredo_disable" && e.proposed_value.contains("DWORD 40")
    }));
    // Must remain strictly read-only
    assert_eq!(before_reg, backend.registry.lock().unwrap().clone());
}

#[test]
fn fase_f_trim_parser_defender_guardrail_svchost_and_oled() {
    let es_trim = maintenance::parse_fsutil_trim_output(
        "NTFS DisableDeleteNotify = 0  (Deshabilitado)\r\nReFS DisableDeleteNotify = 1  (Habilitado)\r\n",
    );
    assert_eq!(es_trim.ntfs_trim_enabled, Some(true));
    assert_eq!(es_trim.refs_trim_enabled, Some(false));

    assert!(maintenance::validate_defender_exclusion_folder(r"C:\").is_err());
    assert!(maintenance::validate_defender_exclusion_folder(r"C:\Windows\System32").is_err());
    assert!(maintenance::validate_defender_exclusion_folder(r"D:\Users\Me\Downloads\Games").is_err());
    assert!(maintenance::validate_defender_exclusion_folder(r"D:\Games'; Remove-MpPreference").is_err());
    assert_eq!(
        maintenance::validate_defender_exclusion_folder(r"D:\SteamLibrary\").unwrap(),
        r"D:\SteamLibrary"
    );

    let ssh_cmds = maintenance::feature_commands("openssh_server", true).unwrap();
    assert!(ssh_cmds.iter().any(|(_, a)| a.iter().any(|s| s.contains("OpenSSH.Server"))));
    let hpet_cmds = maintenance::repair_commands("hpet_cleanup").unwrap();
    assert_eq!(hpet_cmds[0].1, vec!["/deletevalue", "useplatformclock"]);

    let bcd_clean = maintenance::parse_bcdedit_timer_output(
        "identifier              {current}\ndevice                  partition=C:\nnx                      OptIn\n",
    );
    assert!(!bcd_clean.hpet_forced);
    assert_eq!(bcd_clean.use_platform_clock, None);

    let bcd_forced_es = maintenance::parse_bcdedit_timer_output(
        "useplatformclock        Sí\nuseplatformtick         No\ndisabledynamictick      Yes\n",
    );
    assert!(bcd_forced_es.hpet_forced);
    assert_eq!(bcd_forced_es.use_platform_clock, Some(true));
    assert_eq!(bcd_forced_es.use_platform_tick, Some(false));
    assert_eq!(bcd_forced_es.disable_dynamic_tick, Some(true));

    let backend = InMemoryMockBackend::new();
    let backup_dir = temp_backup_dir();
    let live = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };
    let st_before = hardware_controls::get_svchost_split_status(32.0, &backend);
    assert_eq!(st_before.recommended_merge_kb, 32 * 1024 * 1024);

    let applied = hardware_controls::set_svchost_split_threshold(true, 32.0, live, &backend, &backup_dir).unwrap();
    assert!(hardware_controls::get_svchost_split_status(32.0, &backend).is_merged);
    rollback_snapshot(&applied.snapshot.unwrap().id, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(hardware_controls::get_svchost_split_status(32.0, &backend).current_kb, None);

    let (ac_v, dc_v) = hardware_controls::parse_powercfg_videoidle(
        "AC Power Setting Index: 0x00000000\nDC Power Setting Index: 0x0000012c\n",
    );
    assert_eq!(ac_v, Some(0));
    assert_eq!(dc_v, Some(300));

    // Exact Spanish Windows powercfg /q output regression test
    let es_powercfg = "\
GUID de plan de energía: 381b4222-f694-41f0-9685-ff5bb260df2e  (Equilibrado)
  Mínima configuración posible: 0x00000000
  Máxima configuración posible: 0xffffffff
Índice de configuración de corriente alterna actual: 0x00000258
Índice de configuración de corriente continua actual: 0x0000012c
";
    assert_eq!(
        hardware_controls::parse_powercfg_videoidle(es_powercfg),
        (Some(600), Some(300))
    );

    let oled_dry = hardware_controls::apply_oled_timeout_guardrail(9999, true);
    assert!(oled_dry.dry_run && oled_dry.success);
    assert!(oled_dry.summary.contains("600 s")); // Clamped at safe 600s max

    let standard_backup_dir = std::path::Path::new(r"C:\ProgramData\WinUtilityDB\backups");
    let (_, tr_cmd) = hardware_controls::amd_ulps_task_script_and_tr(standard_backup_dir);
    assert!(
        tr_cmd.len() <= 261,
        "schtasks /TR exceeded 261 char Windows limit: {} ({})",
        tr_cmd.len(),
        tr_cmd
    );

    let ulps_blocked = hardware_controls::set_amd_ulps_persistent_task(true, true, true, &backup_dir);
    assert!(!ulps_blocked.success);

    // Removing an arbitrary existing Defender exclusion must still be allowed safely
    let remove_existing = maintenance::manage_defender_exclusion(r"C:\Users\Test\Downloads\Unwanted", false, true);
    assert!(remove_existing.success && remove_existing.dry_run);

    // Evaluator must report NotApplied (not Unknown) for RegistryGpuClass with only_if_exists=false
    let manifests = load_embedded_manifests().unwrap();
    backend.seed_gpu_subkey(
        "NVIDIA",
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000",
    );
    let p0_tweak = manifests.tweaks.tweaks.iter().find(|t| t.id == "gpu_nvidia_p0_lock").unwrap();
    let desktop_nv = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);
    assert_eq!(
        evaluate_tweak(p0_tweak, &desktop_nv, &backend, &backend).live_state,
        evaluator::LiveApplyState::NotApplied
    );
    apply_tweaks(&["gpu_nvidia_p0_lock".into()], "P0", live, &desktop_nv, &manifests, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(
        evaluate_tweak(p0_tweak, &desktop_nv, &backend, &backend).live_state,
        evaluator::LiveApplyState::Applied
    );

    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn game_dvr_ryzen_x3d_guard_and_spanish_s3_cp850() {
    let manifests = load_embedded_manifests().unwrap();
    let backend = InMemoryMockBackend::new();
    let game_dvr = manifests
        .tweaks
        .tweaks
        .iter()
        .find(|t| t.id == "game_dvr_off")
        .unwrap();

    let sys_x3d = mock_system(
        OsFamily::Windows11,
        26100,
        FormFactor::Desktop,
        GpuVendor::Nvidia,
        RyzenX3dTier::DualCcdX3d,
    );
    let eval_x3d = evaluate_tweak(game_dvr, &sys_x3d, &backend, &backend);
    assert_eq!(eval_x3d.compatibility, CompatibilityState::BlockedByGuard);
    assert_eq!(eval_x3d.guard_reason.as_deref(), Some("ryzen_x3d"));

    let sys_std = mock_system(
        OsFamily::Windows11,
        26100,
        FormFactor::Desktop,
        GpuVendor::Nvidia,
        RyzenX3dTier::None,
    );
    let eval_std = evaluate_tweak(game_dvr, &sys_std, &backend, &backend);
    assert_eq!(eval_std.compatibility, CompatibilityState::Applicable);

    // Spanish Windows CP850 lossy replacement character `\u{fffd}` in powercfg /a
    let cp850_lossy = "Los siguientes estados de suspensi\u{fffd}n no est\u{fffd}n disponibles en este sistema:\n  Modo de espera (S3)";
    assert!(!parse_s3_supported(cp850_lossy));
}

#[test]
fn defender_unicode_quotes_and_ulps_hardened_path() {
    assert!(maintenance::validate_defender_exclusion_folder("D:\\Games\u{2019} (calc) \u{2018}x").is_err());
    assert!(maintenance::sanitize_defender_removal_path("D:\\Games\u{2019}; Remove-MpPreference").is_err());

    let (script_path, tr_cmd) =
        hardware_controls::amd_ulps_task_script_and_tr(std::path::Path::new(r"C:\Users\Demo\AppData\Local\Temp"));
    assert!(
        script_path.to_string_lossy().to_ascii_lowercase().contains("system_scripts"),
        "ULPS script must live in hardened system_scripts, got {}",
        script_path.display()
    );
    assert!(tr_cmd.len() <= 261);
}

#[test]
fn raw_registry_value_roundtrip_and_wal_snapshot_integrity() {
    let manifests = load_embedded_manifests().unwrap();
    let backup_dir = temp_backup_dir();
    let sys = mock_system(OsFamily::Windows11, 26100, FormFactor::Desktop, GpuVendor::Nvidia, RyzenX3dTier::None);
    let opts = ApplyOptions {
        mode: ExecutionMode::Live,
        create_backup: true,
        create_restore_point: false,
    };

    // 1. Raw registry values round-trip JSON and preserve type/bytes on rollback
    let backend = InMemoryMockBackend::new();
    let raw_bytes = vec![0xDE, 0xAD, 0xBE, 0xEF, 0x01, 0x02];
    backend.seed_reg(
        RegistryHive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
        "AllowTelemetry",
        StoredRegistryValue::Raw {
            vtype: 3, // REG_BINARY
            bytes: raw_bytes.clone(),
        },
    );
    let snap_raw = apply_tweaks(
        &["telemetry_basic".into()],
        "RawRoundtrip",
        opts,
        &sys,
        &manifests,
        &backend,
        &backend,
        &backup_dir,
    )
    .unwrap()
    .snapshot
    .unwrap();
    rollback_snapshot(&snap_raw.id, &backend, &backend, &backup_dir).unwrap();
    assert_eq!(
        backend
            .read_value(
                RegistryHive::Hklm,
                "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
                "AllowTelemetry",
            )
            .unwrap(),
        Some(StoredRegistryValue::Raw {
            vtype: 3,
            bytes: raw_bytes,
        })
    );
    // Double rollback must be rejected
    let second_rb = rollback_snapshot(&snap_raw.id, &backend, &backend, &backup_dir);
    assert!(matches!(
        second_rb,
        Err(executor::ExecutionError::Snapshot(snapshot::SnapshotError::AlreadyReverted(_)))
    ));

    // 2. Entry-0 write failure MUST NOT leave an Active orphan snapshot on disk
    let fail0_dir = temp_backup_dir();
    let fail0 = FailingRegistryMock {
        inner: InMemoryMockBackend::new(),
        write_counter: std::sync::atomic::AtomicUsize::new(0),
        fail_on_write: 1,
    };
    assert!(apply_tweaks(
        &["telemetry_basic".into()],
        "Entry0Fail",
        opts,
        &sys,
        &manifests,
        &fail0,
        &fail0.inner,
        &fail0_dir,
    )
    .is_err());
    assert!(list_snapshots(&fail0_dir).unwrap().is_empty());
    assert!(wal::detect_pending_wal(&fail0_dir).is_none());
    let _ = std::fs::remove_dir_all(&fail0_dir);

    // 3. Pending WAL blocks starting another Live session
    let pending_dir = temp_backup_dir();
    let wal_backend = InMemoryMockBackend::new();
    let journal = wal::WalJournal {
        session_id: "pending-sess".into(),
        label: "Pending".into(),
        started_at: chrono::Utc::now(),
        planned_entries: vec![
            snapshot::SnapshotEntry::Registry {
                tweak_id: "t1".into(),
                hive: RegistryHive::Hklm,
                path: "SOFTWARE\\TestWal".into(),
                value_name: "A".into(),
                previous_value: Some(StoredRegistryValue::Dword(1)),
                new_value: Some(StoredRegistryValue::Dword(0)),
            },
            snapshot::SnapshotEntry::Registry {
                tweak_id: "t2".into(),
                hive: RegistryHive::Hklm,
                path: "SOFTWARE\\TestWal".into(),
                value_name: "B".into(),
                previous_value: Some(StoredRegistryValue::Dword(2)),
                new_value: Some(StoredRegistryValue::Dword(0)),
            },
        ],
        applied_count: 2,
        in_flight_index: None,
    };
    wal::begin_wal(&pending_dir, &journal).unwrap();
    let second_live = apply_tweaks(
        &["telemetry_basic".into()],
        "BlockedByWal",
        opts,
        &sys,
        &manifests,
        &wal_backend,
        &wal_backend,
        &pending_dir,
    );
    assert!(matches!(
        second_live,
        Err(executor::ExecutionError::Snapshot(snapshot::SnapshotError::PendingWalExists))
    ));

    // 4. Best-effort WAL recovery: failure on entry 2 (reverse order = first attempted) still restores entry 1
    let fail_recover = FailingRegistryMock {
        inner: InMemoryMockBackend::new(),
        write_counter: std::sync::atomic::AtomicUsize::new(0),
        fail_on_write: 1,
    };
    fail_recover
        .inner
        .write_value(RegistryHive::Hklm, "SOFTWARE\\TestWal", "A", &StoredRegistryValue::Dword(0))
        .unwrap();
    fail_recover
        .inner
        .write_value(RegistryHive::Hklm, "SOFTWARE\\TestWal", "B", &StoredRegistryValue::Dword(0))
        .unwrap();
    let rec = wal::recover_pending_wal(&fail_recover, &fail_recover.inner, &pending_dir)
        .unwrap()
        .unwrap();
    assert_eq!(rec.restored_entries, 1);
    assert_eq!(
        fail_recover.inner.read_value(RegistryHive::Hklm, "SOFTWARE\\TestWal", "A").unwrap(),
        Some(StoredRegistryValue::Dword(1))
    );
    // Only the failed entry remains in WAL for retry
    let remaining = wal::detect_pending_wal(&pending_dir).unwrap();
    assert_eq!(remaining.applied_count, 1);

    // 5. Retry recovery once backend succeeds
    let rec2 = wal::recover_pending_wal(&fail_recover.inner, &fail_recover.inner, &pending_dir)
        .unwrap()
        .unwrap();
    assert_eq!(rec2.restored_entries, 1);
    assert!(wal::detect_pending_wal(&pending_dir).is_none());
    assert_eq!(
        fail_recover.inner.read_value(RegistryHive::Hklm, "SOFTWARE\\TestWal", "B").unwrap(),
        Some(StoredRegistryValue::Dword(2))
    );

    let _ = std::fs::remove_dir_all(&pending_dir);
    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn ola2_core_engine_regressions() {
    // 1. DISM FeatureName colon syntax and bcdedit {current}
    let wsl = maintenance::feature_commands("wsl2", true).expect("wsl2 commands");
    let joined_wsl: Vec<String> = wsl
        .iter()
        .map(|(p, args)| format!("{} {}", p, args.join(" ")))
        .collect();
    assert!(joined_wsl
        .iter()
        .any(|c| c.contains("/FeatureName:Microsoft-Windows-Subsystem-Linux")));
    assert!(joined_wsl
        .iter()
        .any(|c| c.contains("/FeatureName:VirtualMachinePlatform")));

    let f8 = maintenance::feature_commands("legacy_f8_boot", true).expect("legacy_f8_boot commands");
    assert!(f8[0].1.contains(&"{current}".to_string()));
    assert!(!f8[0].1.contains(&"{default}".to_string()));

    // 2. Evaluator: vbs_hvci_disable no warning when no anti-cheat; gpu_amd_ulps_disable stays NotApplicableHardware on Intel laptop
    let manifests = load_embedded_manifests().unwrap();
    let reg = InMemoryMockBackend::new();
    let svc = InMemoryMockBackend::new();
    let mut intel_laptop = mock_system(
        OsFamily::Windows11,
        26100,
        FormFactor::Laptop,
        GpuVendor::Intel,
        RyzenX3dTier::None,
    );
    let vbs = manifests
        .tweaks
        .tweaks
        .iter()
        .find(|t| t.id == "vbs_hvci_disable")
        .unwrap();
    assert_eq!(
        evaluate_tweak(vbs, &intel_laptop, &reg, &svc).active_warning,
        Some("anticheat_vanguard_faceit".to_string())
    );
    intel_laptop.security.vanguard_detected = false;
    intel_laptop.security.faceit_detected = false;
    assert_eq!(evaluate_tweak(vbs, &intel_laptop, &reg, &svc).active_warning, None);

    let ulps = manifests
        .tweaks
        .tweaks
        .iter()
        .find(|t| t.id == "gpu_amd_ulps_disable")
        .unwrap();
    assert_eq!(
        evaluate_tweak(ulps, &intel_laptop, &reg, &svc).compatibility,
        CompatibilityState::NotApplicableHardware
    );

    // 3. Power engine: switching between WinUtility DB plans preserves original plan rollback & resets IdleDisable when false
    let backup_dir = temp_backup_dir();
    let orig_guid = "381b4222-f694-41f0-9685-ff5bb260df2e";
    let desktop = mock_system(
        OsFamily::Windows11,
        26100,
        FormFactor::Desktop,
        GpuVendor::Nvidia,
        RyzenX3dTier::None,
    );
    let provider = MockPowerCfgProvider::new(orig_guid, "Standby (S3)\nHibernate");
    apply_power_plan(
        "plan_balanced_pro",
        PowerApplyOptions {
            dry_run: false,
            enable_idle_disable: false,
            allow_intel_arc_aspm_override: false,
        },
        &desktop,
        &provider,
        &backup_dir,
    )
    .unwrap();
    let first_rollback = power_engine::load_rollback_record(&backup_dir).unwrap();
    assert_eq!(first_rollback.original_guid, orig_guid);

    // Switch directly to second WinUtility DB plan -> must preserve orig_guid and reset SET_IDLEDISABLE = 0
    apply_power_plan(
        "plan_zero_latency_overdrive",
        PowerApplyOptions {
            dry_run: false,
            enable_idle_disable: false,
            allow_intel_arc_aspm_override: false,
        },
        &desktop,
        &provider,
        &backup_dir,
    )
    .unwrap();
    let second_rollback = power_engine::load_rollback_record(&backup_dir).unwrap();
    assert_eq!(second_rollback.original_guid, orig_guid);
    assert!(provider
        .state
        .lock()
        .unwrap()
        .ac_writes
        .iter()
        .any(|(s, _, v)| s == power_engine::SET_IDLEDISABLE && *v == 0));

    // 4. Updates: expired PauseUpdatesExpiryTime is NOT reported as active pause
    let upd_reg = InMemoryMockBackend::new();
    upd_reg
        .write_value(
            RegistryHive::Hklm,
            "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings",
            "PauseUpdatesExpiryTime",
            &StoredRegistryValue::Sz("2020-01-01T00:00:00Z".into()),
        )
        .unwrap();
    let upd_status = updates::get_updates_status(&upd_reg);
    assert_eq!(upd_status.active_profile, "windows_default");
    assert_eq!(upd_status.pause_expiry, None);

    // 5. Hardware controls: GPU preference merge & PCI MSI path validation
    assert_eq!(
        hardware_controls::merge_gpu_preference_string(Some("AutoHDREnable=1;GpuPreference=1;"), 2),
        "GpuPreference=2;AutoHDREnable=1;"
    );
    assert!(hardware_controls::set_pci_msi_mode(
        r"SYSTEM\CurrentControlSet\Enum\PCI\FAKE\0",
        true,
        ApplyOptions::default(),
        &reg,
        &backup_dir,
    )
    .is_err());

    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn startup_and_network_dns_validation_and_dry_run() {
    // 1. StartupApproved binary state decoding & building
    assert!(startup::parse_startup_approved_enabled(&[]));
    assert!(startup::parse_startup_approved_enabled(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    assert!(startup::parse_startup_approved_enabled(&[0x04, 0, 0, 0]));
    assert!(!startup::parse_startup_approved_enabled(&[0x03, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]));

    let en_blob = startup::build_startup_approved_bytes(true);
    let dis_blob = startup::build_startup_approved_bytes(false);
    assert_eq!(en_blob.len(), 12);
    assert_eq!(dis_blob.len(), 12);
    assert!(startup::parse_startup_approved_enabled(&en_blob));
    assert!(!startup::parse_startup_approved_enabled(&dis_blob));

    assert!(startup::is_protected_startup_name(
        "SecurityHealth",
        r"C:\Windows\system32\SecurityHealthSystray.exe"
    ));
    assert!(!startup::is_protected_startup_name(
        "Discord",
        r"C:\Users\Test\AppData\Local\Discord\Update.exe"
    ));

    // 2. Network adapter GUID validation & PowerShell injection defense
    let valid_guid = "{A1B2C3D4-E5F6-4789-ABCD-0123456789EF}";
    assert!(network::is_valid_interface_guid(valid_guid));
    assert!(!network::is_valid_interface_guid("{bad-guid}"));
    assert!(!network::is_valid_interface_guid(
        "{A1B2C3D4-E5F6-4789-ABCD-0123456789EF}; calc.exe"
    ));

    assert_eq!(network::detect_dns_preset(&[], true), "dhcp");
    assert_eq!(
        network::detect_dns_preset(&["1.1.1.1".into(), "1.0.0.1".into()], false),
        "cloudflare"
    );
    assert_eq!(
        network::detect_dns_preset(&["94.140.14.14".into()], false),
        "adguard"
    );
    assert_eq!(
        network::detect_dns_preset(&["192.168.1.50".into()], false),
        "custom"
    );

    let backup_dir = temp_backup_dir();
    let dry = network::apply_dns_preset(12, valid_guid, "cloudflare", true, true, &backup_dir)
        .expect("dry-run DNS preset succeeds");
    assert!(dry.dry_run && dry.success);
    assert!(dry.logs.iter().any(|l| l.contains("1.1.1.1")));

    assert!(network::apply_dns_preset(12, "{BAD}", "cloudflare", true, true, &backup_dir).is_err());
    assert!(network::set_adapter_nagle("{BAD};whoami", true, true).is_err());

    // 3. DNS benchmark packet & TCP stack netsh profile dry-run
    let pkt = network::build_dns_query_packet(0xABCD);
    assert_eq!(pkt.len(), 33);
    assert_eq!(&pkt[0..2], &[0xAB, 0xCD]);
    let tcp_dry = network::apply_tcp_stack_profile("low_latency", true).unwrap();
    assert!(tcp_dry.dry_run && tcp_dry.success);
    assert!(tcp_dry.logs.iter().any(|l| l.contains("rsc=disabled")));
    assert!(network::apply_tcp_stack_profile("evil;calc", true).is_err());

    // 4. Managed Windows Services catalog & safety guards (non-mutating)
    let x3d_sys = mock_system(
        OsFamily::Windows11,
        26100,
        FormFactor::Desktop,
        GpuVendor::Amd,
        RyzenX3dTier::DualCcdX3d,
    );
    let svcs = services_mgr::list_managed_services(&x3d_sys);
    assert!(svcs.len() >= 18);
    assert!(svcs
        .iter()
        .find(|s| s.name == "XblAuthManager")
        .and_then(|s| s.protected_reason.as_ref())
        .is_some());
    assert!(services_mgr::set_managed_service_startup(
        "WinDefend",
        ServiceStartup::Disabled,
        &x3d_sys,
        true,
        &backup_dir,
    )
    .is_err());
    assert!(services_mgr::set_managed_service_startup(
        "XblAuthManager",
        ServiceStartup::Disabled,
        &x3d_sys,
        true,
        &backup_dir,
    )
    .is_err());

    let _ = std::fs::remove_dir_all(&backup_dir);
}

#[test]
fn phase2_manifests_97_tweaks_hosts_gpo_tasks_and_health_snapshot() {
    // 1. Verify exact 97 tweaks, zero duplicate IDs in tweaks/profiles, and laptop shield on USB suspend
    let manifests = load_embedded_manifests().unwrap();
    assert_eq!(manifests.tweaks.tweaks.len(), 97);
    let mut unique_tids = BTreeSet::new();
    for t in &manifests.tweaks.tweaks {
        assert!(unique_tids.insert(t.id.as_str()), "Duplicate tweak id {}", t.id);
    }
    for prof in &manifests.profiles.profiles {
        let mut pset = BTreeSet::new();
        for tid in &prof.tweak_ids {
            assert!(pset.insert(tid.as_str()), "Duplicate tweak {} in profile {}", tid, prof.id);
        }
    }

    let laptop_sys = mock_system(
        OsFamily::Windows11,
        26100,
        FormFactor::Laptop,
        GpuVendor::Intel,
        RyzenX3dTier::None,
    );
    let usb_suspend = manifests
        .tweaks
        .tweaks
        .iter()
        .find(|t| t.id == "gaming_usb_selective_suspend_off")
        .unwrap();
    let reg = InMemoryMockBackend::new();
    let svc = InMemoryMockBackend::new();
    assert_eq!(
        evaluate_tweak(usb_suspend, &laptop_sys, &reg, &svc).compatibility,
        CompatibilityState::BlockedByGuard
    );

    // 2. Hosts blocker pure merge & strip round-trip (preserving user lines)
    let orig_hosts = "127.0.0.1 localhost\r\n192.168.1.50 devbox.local\r\n";
    let (merged, count) =
        hosts_blocker::merge_hosts_content(orig_hosts, &["ms_telemetry".into(), "gpu_telemetry".into()])
            .unwrap();
    assert!(count >= 25);
    assert!(merged.contains("192.168.1.50 devbox.local"));
    assert_eq!(
        hosts_blocker::parse_active_profiles_from_hosts(&merged),
        vec!["ms_telemetry".to_string(), "gpu_telemetry".to_string()]
    );
    let stripped = hosts_blocker::strip_managed_hosts_block(&merged);
    assert_eq!(stripped.trim(), orig_hosts.trim());
    assert!(hosts_blocker::merge_hosts_content(orig_hosts, &["evil_profile".into()]).is_err());

    // 3. Health snapshot save/list/delete round-trip
    let backup_dir = temp_backup_dir();
    let s1 = health_snapshot::HealthMetricSnapshot {
        id: "snap-1".into(),
        label: "Before".into(),
        created_at: "2026-12-06T21:00:00Z".into(),
        precision_score: 42,
        applied_tweaks: 12,
        applicable_tweaks: 80,
        ram_used_gb: 8.5,
        ram_total_gb: 16.0,
        process_count: 165,
        uptime_secs: 3600,
        avg_dns_ms: Some(32),
    };
    let listed = health_snapshot::save_health_snapshot(&backup_dir, s1).unwrap();
    assert_eq!(listed.len(), 1);
    let after_del = health_snapshot::delete_health_snapshot(&backup_dir, "snap-1").unwrap();
    assert!(after_del.is_empty());

    // 4. GPO auditor security boundary + mock rollback
    assert!(gpo_audit::remove_gpo_policies_with_backend(
        &[(
            RegistryHive::Hklm,
            r"SOFTWARE\Policies\Microsoft\Windows Defender".into(),
            "DisableAntiSpyware".into(),
        )],
        false,
        &reg,
        &backup_dir,
    )
    .is_err());
    reg.seed_reg(
        RegistryHive::Hklm,
        r"SOFTWARE\Policies\Microsoft\Edge",
        "MetricsReportingEnabled",
        StoredRegistryValue::Dword(0),
    );
    let gpo_res = gpo_audit::remove_gpo_policies_with_backend(
        &[(
            RegistryHive::Hklm,
            r"SOFTWARE\Policies\Microsoft\Edge".into(),
            "MetricsReportingEnabled".into(),
        )],
        false,
        &reg,
        &backup_dir,
    )
    .unwrap();
    assert_eq!(gpo_res.applied_count, 1);
    assert_eq!(
        reg.read_value(RegistryHive::Hklm, r"SOFTWARE\Policies\Microsoft\Edge", "MetricsReportingEnabled")
            .unwrap(),
        None
    );
    rollback_snapshot(&gpo_res.snapshot.unwrap().id, &reg, &reg, &backup_dir).unwrap();
    assert_eq!(
        reg.read_value(RegistryHive::Hklm, r"SOFTWARE\Policies\Microsoft\Edge", "MetricsReportingEnabled")
            .unwrap(),
        Some(StoredRegistryValue::Dword(0))
    );

    // 5. Tasks catalog guards & recommended services preset dry-run
    let x3d_sys = mock_system(
        OsFamily::Windows11,
        26100,
        FormFactor::Desktop,
        GpuVendor::Amd,
        RyzenX3dTier::DualCcdX3d,
    );
    assert!(tasks_mgr::set_managed_task_enabled("unknown_task", false, &x3d_sys, true).is_err());
    assert!(tasks_mgr::set_managed_task_enabled("xbl_game_save_task", false, &x3d_sys, true).is_err());
    let dry_task = tasks_mgr::set_managed_task_enabled("ceip_consolidator", false, &x3d_sys, true).unwrap();
    assert!(dry_task.dry_run && dry_task.success);

    let svc_preset = services_mgr::apply_recommended_services_preset(&x3d_sys, true, &backup_dir).unwrap();
    assert!(svc_preset.logs.iter().all(|l| l.dry_run));

    let _ = std::fs::remove_dir_all(&backup_dir);
}
