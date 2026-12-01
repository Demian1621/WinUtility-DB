pub mod backends;
pub mod evaluator;
pub mod executor;
pub mod hardware_controls;
pub mod maintenance;
pub mod manifest;
pub mod snapshot;
pub mod updates;

#[cfg(test)]
mod tests {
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
        };
        let memory = MemoryInfo {
            total_gb: 32.0,
            used_gb: 8.0,
            populated_dimms: 2,
            total_slots: 4,
            channel_mode: MemoryChannelMode::DualChannel,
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
                oem_manufacturer: "Test".into(),
                recommended_charge_limit_tool: "Test".into(),
            },
            msi_devices: Vec::new(),
            security,
            combo,
        }
    }

    fn temp_backup_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("winforge_test_{}", Uuid::new_v4()));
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
}
