#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod debloat;
pub mod disk_analyzer;
pub mod file_ops;
pub mod guardrails;
pub mod manifest;
pub mod orphans;
pub mod scanner;
pub mod service_guard;

#[cfg(test)]
mod tests {
    use super::*;
    use guardrails::{is_protected_appx, validate_cleanup_path, ProtectedPathError};
    use hardware_probe::cpu::{CpuInfo, CpuVendor, RyzenX3dTier};
    use hardware_probe::gpu::{GraphicsSubsystemInfo, MpoState, RebarStatus};
    use hardware_probe::memory::{MemoryChannelMode, MemoryInfo};
    use hardware_probe::os::{OsFamily, OsInfo};
    use hardware_probe::power_chassis::{FormFactor, PowerChassisInfo, PowerSource};
    use hardware_probe::security::SecurityInfo;
    use hardware_probe::{compute_hardware_combo, SystemProfile};
    use manifest::load_embedded_cleanup_manifest;
    use service_guard::{ServiceControlBackend, ServiceRestoreGuard};
    use std::collections::{BTreeSet, HashMap};
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use uuid::Uuid;

    fn mock_system(ryzen_x3d: RyzenX3dTier, form_factor: FormFactor) -> SystemProfile {
        let os = OsInfo {
            family: OsFamily::Windows11,
            product_name: "Windows 11 Test".into(),
            display_version: "24H2".into(),
            edition_id: "Professional".into(),
            major: 10,
            minor: 0,
            build: 26100,
            ubr: 1,
            is_ltsc: false,
            start_menu_legacy_removed: false,
        };
        let cpu = CpuInfo {
            brand: if ryzen_x3d == RyzenX3dTier::DualCcdX3d {
                "AMD Ryzen 9 7950X3D".into()
            } else {
                "Test CPU".into()
            },
            vendor: if ryzen_x3d == RyzenX3dTier::None {
                CpuVendor::Intel
            } else {
                CpuVendor::Amd
            },
            physical_cores: 16,
            logical_cores: 32,
            is_hybrid: false,
            p_cores: 16,
            e_cores: 0,
            x3d_tier: ryzen_x3d,
            amd_3dvcache_service_present: ryzen_x3d == RyzenX3dTier::DualCcdX3d,
            ryzen_x3d_protection_active: ryzen_x3d == RyzenX3dTier::DualCcdX3d,
        };
        let graphics = GraphicsSubsystemInfo {
            adapters: Vec::new(),
            hags_enabled: Some(true),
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
            chassis_type: Some(3),
            has_battery: form_factor == FormFactor::Laptop,
            battery_percent: None,
            power_source: PowerSource::Ac,
            laptop_shield_active: form_factor == FormFactor::Laptop,
            s3_sleep_supported: Some(true),
        };
        let security = SecurityInfo {
            is_elevated: false,
            vbs_enabled: true,
            hvci_enabled: true,
            vanguard_detected: false,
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

    #[test]
    fn manifest_integrity_valid() {
        let m = load_embedded_cleanup_manifest().expect("cleanup_targets.json parses");
        assert!(m.targets.len() >= 13);
        assert!(m.appx_catalog.len() >= 15);
        assert_eq!(m.profile_presets.len(), 10);
        let mut ids = BTreeSet::new();
        for t in &m.targets {
            assert!(ids.insert(t.id.as_str()), "Duplicate target id {}", t.id);
        }
    }

    #[test]
    fn test_1_user_immunity_protected_paths() {
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Temp\..\Users\Demo\secret.txt")),
            Err(ProtectedPathError::Traversal(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Users\Demo\Desktop\notes.txt")),
            Err(ProtectedPathError::SacredPath(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Users\Demo\Documents")),
            Err(ProtectedPathError::SacredPath(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Users\Demo\Downloads\installer.exe")),
            Err(ProtectedPathError::SacredPath(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Users\Demo\OneDrive\photo.jpg")),
            Err(ProtectedPathError::SacredPath(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Users\Demo\.ssh\id_ed25519")),
            Err(ProtectedPathError::SacredPath(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Windows\System32\kernel32.dll")),
            Err(ProtectedPathError::SacredPath(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Windows\Prefetch")),
            Err(ProtectedPathError::ForbiddenMyth(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Windows\System32\DriverStore")),
            Err(ProtectedPathError::ForbiddenMyth(_))
        ));
        assert!(matches!(
            validate_cleanup_path(Path::new(r"C:\Users\Demo\AppData\Local\Google\Chrome\User Data\Default\Cookies")),
            Err(ProtectedPathError::SensitiveBrowserData(_))
        ));
    }

    #[test]
    fn test_2_anti_symlink_traversal() {
        let root = std::env::temp_dir().join(format!("winutility_db_sym_{}", Uuid::new_v4()));
        let clean_zone = root.join("temp_zone");
        let outside_victim = root.join("outside_victim");
        let junction_link = clean_zone.join("evil_junction");
        std::fs::create_dir_all(&clean_zone).unwrap();
        std::fs::create_dir_all(&outside_victim).unwrap();

        let inside_trash = clean_zone.join("trash.tmp");
        let outside_secret = outside_victim.join("keep_safe.txt");
        std::fs::write(&inside_trash, b"deletable").unwrap();
        std::fs::write(&outside_secret, b"MUST_SURVIVE").unwrap();

        // Create an NTFS junction without requiring elevation
        let mk = std::process::Command::new("cmd.exe")
            .args([
                "/c",
                "mklink",
                "/J",
                &junction_link.to_string_lossy(),
                &outside_victim.to_string_lossy(),
            ])
            .output()
            .unwrap();
        assert!(mk.status.success(), "mklink /J failed: {:?}", mk);

        let stats = file_ops::clean_directory_contents(&clean_zone, 0, None, false, false).unwrap();
        assert_eq!(stats.files_deleted, 1);
        assert!(stats.skipped_reparse >= 1);
        assert!(!inside_trash.exists());
        assert!(outside_secret.exists(), "Junction target outside_secret MUST NEVER be deleted!");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_3_strict_dry_run_modifies_zero_bytes() {
        let dir = std::env::temp_dir().join(format!("winutility_db_dry_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("cache_01.tmp");
        let f2 = dir.join("cache_02.log");
        std::fs::write(&f1, vec![0xAAu8; 4096]).unwrap();
        std::fs::write(&f2, vec![0xBBu8; 2048]).unwrap();

        let stats = file_ops::clean_directory_contents(&dir, 0, None, true, false).unwrap();
        assert_eq!(stats.files_deleted, 2);
        assert_eq!(stats.bytes_freed, 6144);
        assert!(f1.exists());
        assert!(f2.exists());
        assert_eq!(std::fs::metadata(&f1).unwrap().len(), 4096);
        assert_eq!(std::fs::metadata(&f2).unwrap().len(), 2048);

        let _ = std::fs::remove_dir_all(&dir);
    }

    struct MockSvcBackend {
        running: Arc<Mutex<HashMap<String, bool>>>,
    }

    impl ServiceControlBackend for MockSvcBackend {
        fn is_running(&self, service_name: &str) -> Result<bool, String> {
            Ok(*self.running.lock().unwrap().get(service_name).unwrap_or(&false))
        }
        fn stop(&self, service_name: &str) -> Result<(), String> {
            self.running.lock().unwrap().insert(service_name.into(), false);
            Ok(())
        }
        fn start(&self, service_name: &str) -> Result<(), String> {
            self.running.lock().unwrap().insert(service_name.into(), true);
            Ok(())
        }
    }

    #[test]
    fn test_4_service_restore_guard_restores_on_mid_failure() {
        let mut map = HashMap::new();
        map.insert("wuauserv".to_string(), true);
        map.insert("bits".to_string(), true);
        let state = Arc::new(Mutex::new(map));
        let backend = MockSvcBackend {
            running: Arc::clone(&state),
        };

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = ServiceRestoreGuard::acquire(
                &backend,
                &["wuauserv".to_string(), "bits".to_string()],
                false,
            )
            .unwrap();
            assert!(!backend.is_running("wuauserv").unwrap());
            assert!(!backend.is_running("bits").unwrap());
            panic!("Simulated mid-cleanup failure!");
        }));

        assert!(result.is_err());
        assert!(backend.is_running("wuauserv").unwrap());
        assert!(backend.is_running("bits").unwrap());
    }

    #[test]
    fn test_5_immutable_appx_blacklist_and_ryzen_x3d_protection() {
        let sys_x3d = mock_system(RyzenX3dTier::DualCcdX3d, FormFactor::Desktop);
        assert!(is_protected_appx("Microsoft.WindowsStore", false));
        assert!(is_protected_appx("Microsoft.DesktopAppInstaller", false));
        assert!(is_protected_appx("Microsoft.SecHealthUI", false));
        assert!(is_protected_appx("Microsoft.MicrosoftEdgeWebView2Runtime", false));
        assert!(is_protected_appx("Microsoft.XboxGamingOverlay", true));
        assert!(!is_protected_appx("Microsoft.XboxGamingOverlay", false));

        // Simulate injecting protected IDs directly into remove_appx_packages
        let injected = vec![
            "Microsoft.WindowsStore".to_string(),
            "Microsoft.DesktopAppInstaller".to_string(),
            "Microsoft.SecHealthUI".to_string(),
            "Microsoft.XboxGamingOverlay".to_string(),
            "Microsoft.MicrosoftEdgeWebView2Runtime".to_string(),
        ];
        let report = debloat::remove_appx_packages(&injected, false, true, &sys_x3d).unwrap();
        assert_eq!(report.steps.len(), 5);
        assert!(report.steps.iter().all(|s| !s.success));

        // Edge safe browser removal must succeed in dry-run and NEVER touch WebView2
        let edge_report =
            debloat::remove_appx_packages(&["edge_browser_safe".into()], false, true, &sys_x3d)
                .unwrap();
        assert_eq!(edge_report.steps.len(), 1);
        assert!(edge_report.steps[0].success);
        assert!(edge_report.steps[0].detail.contains("WebView2"));

        // OneDrive Win32 dry-run check respects local files flag
        let onedrive_res = debloat::remove_appx_packages(
            &["onedrive_appx".into()],
            true,
            true,
            &sys_x3d,
        )
        .unwrap();
        assert_eq!(onedrive_res.steps.len(), 1);
        assert!(onedrive_res.steps[0].success);
        assert!(onedrive_res.steps[0].detail.contains("OneDriveSetup.exe"));
    }

    #[test]
    fn deterministic_fuzz_protected_paths_never_bypassed() {
        let protected_cases = [
            "",
            "   ",
            "C:\\",
            "C:",
            "D:\\",
            "C:\\Windows",
            "C:\\Windows\\System32",
            "C:\\Windows\\System32\\drivers\\etc\\hosts",
            "C:\\Windows\\System32\\DriverStore\\FileRepository",
            "C:\\Windows\\SysWOW64",
            "C:\\Windows\\WinSxS",
            "C:\\Windows\\Prefetch",
            "C:\\WINDOWS\\prefetch\\TEST.pf",
            "\\\\?\\C:\\Windows\\System32",
            "C:\\Windows\\Temp\\..\\System32\\cmd.exe",
            "C:\\Users",
            "C:\\Users\\Demo\\Documents\\secret.docx",
            "C:\\Users\\Demo\\Desktop",
            "C:\\Program Files",
            "C:\\Program Files (x86)",
            "C:\\ProgramData",
            "C:\\ProgramData\\WinUtilityDB\\backups",
            "C:\\ProgramData\\WinForge\\backups",
            "relative\\temp\\path",
            "C:\\Windows\\Temp\\foo\0bar",
        ];
        for p in protected_cases {
            assert!(
                validate_cleanup_path(Path::new(p)).is_err(),
                "Protected path unexpectedly allowed: {:?}",
                p
            );
        }

        let mut seed: u64 = 0xDEAD_BEEF_9988_7766;
        let mut next_u64 = || -> u64 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let sacred_roots = [
            "C:\\Windows\\System32\\",
            "C:\\Windows\\Prefetch\\",
            "C:\\Windows\\System32\\DriverStore\\",
            "C:\\Windows\\WinSxS\\",
            "C:\\Users\\Alice\\Documents\\",
            "C:\\Users\\Alice\\Desktop\\",
        ];
        for i in 0..500usize {
            let root = sacred_roots[i % sacred_roots.len()];
            let suffix_len = (next_u64() as usize) % 24;
            let mut s = String::from(root);
            for _ in 0..suffix_len {
                let byte = (b'a' + (next_u64() % 26) as u8) as char;
                s.push(byte);
            }
            if i % 5 == 0 {
                s.push_str("\\..\\sub");
            }
            assert!(
                validate_cleanup_path(Path::new(&s)).is_err(),
                "Sacred fuzz mutation bypassed check: {}",
                s
            );
        }

        // OEM driver filename guardrail (`oem.inf` without digits must be rejected)
        assert!(!orphans::is_valid_oem_inf("oem.inf"));
        assert!(!orphans::is_valid_oem_inf("oem.INF"));
        assert!(!orphans::is_valid_oem_inf("oem12a.inf"));
        assert!(!orphans::is_valid_oem_inf("driver.inf"));
        assert!(orphans::is_valid_oem_inf("oem0.inf"));
        assert!(orphans::is_valid_oem_inf("OEM42.INF"));

        // Monthly cleanup schtasks /TR length must stay strictly <= 261 Windows limit
        let (_, tr_cmd) = orphans::monthly_cleanup_script_and_tr();
        assert!(
            tr_cmd.len() <= 261,
            "Monthly cleanup schtasks /TR exceeded 261 chars: {} ({})",
            tr_cmd.len(),
            tr_cmd
        );
    }

    #[test]
    fn cleanup_safety_guardrails_and_orphan_filters() {
        let m = load_embedded_cleanup_manifest().unwrap();
        let gaming_preset = m.profile_presets.get("gaming").expect("gaming preset");
        assert!(
            !gaming_preset.target_ids.iter().any(|id| id == "shader_caches_hw"),
            "Gaming preset must never auto-select shader_caches_hw"
        );
        let maps = m
            .appx_catalog
            .iter()
            .find(|a| a.id == "paint3d_maps_notes")
            .expect("maps entry");
        assert!(
            !maps.patterns.iter().any(|p| p.contains("StickyNotes")),
            "StickyNotes must stay protected"
        );

        let heavy = scanner::heavy_app_cache_paths();
        assert!(
            !heavy
                .iter()
                .any(|(_, p)| p.to_string_lossy().to_ascii_lowercase().contains(r"spotify\storage")),
            "Spotify offline Storage folder must never be purged"
        );

        let base = std::env::temp_dir().join(format!("winutility_db_orphan_{}", Uuid::new_v4()));
        let recent_dir = base.join("recent_folder");
        let save_dir = base.join("game_save_folder");
        let exe_dir = base.join("portable_app_folder");
        std::fs::create_dir_all(&recent_dir).unwrap();
        std::fs::create_dir_all(&save_dir).unwrap();
        std::fs::create_dir_all(&exe_dir).unwrap();

        // Recent file (< 30 days) must be rejected by inspect_orphan_candidate
        std::fs::write(recent_dir.join("log.txt"), b"recent").unwrap();
        assert!(orphans::inspect_orphan_candidate(&recent_dir).is_none());

        // Even if file extension is .sav or .exe, it must be rejected
        std::fs::write(save_dir.join("slot1.sav"), b"savegame").unwrap();
        assert!(orphans::inspect_orphan_candidate(&save_dir).is_none());
        std::fs::write(exe_dir.join("tool.exe"), b"MZ").unwrap();
        assert!(orphans::inspect_orphan_candidate(&exe_dir).is_none());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ola1_security_guardrails_drivers_raii_and_remnants_regression() {
        // 1. ServiceRestoreGuard restores already-stopped service when a later service stop fails
        struct PartialFailSvc {
            running: Arc<Mutex<HashMap<String, bool>>>,
        }
        impl ServiceControlBackend for PartialFailSvc {
            fn is_running(&self, s: &str) -> Result<bool, String> {
                Ok(*self.running.lock().unwrap().get(s).unwrap_or(&false))
            }
            fn stop(&self, s: &str) -> Result<(), String> {
                if s == "bits" {
                    return Err("Simulated bits stop failure".into());
                }
                self.running.lock().unwrap().insert(s.into(), false);
                Ok(())
            }
            fn start(&self, s: &str) -> Result<(), String> {
                self.running.lock().unwrap().insert(s.into(), true);
                Ok(())
            }
        }
        let mut map = HashMap::new();
        map.insert("wuauserv".to_string(), true);
        map.insert("bits".to_string(), true);
        let svc_state = Arc::new(Mutex::new(map));
        let partial_svc = PartialFailSvc {
            running: Arc::clone(&svc_state),
        };
        let acq = ServiceRestoreGuard::acquire(
            &partial_svc,
            &["wuauserv".to_string(), "bits".to_string()],
            false,
        );
        assert!(acq.is_err());
        assert!(partial_svc.is_running("wuauserv").unwrap());

        // 2. Guardrails: block ancestors & non-C drives; allow Music username, '..' filename, Steam htmlcache
        for blocked in [
            r"C:\Users\Demo",
            r"C:\Users\Demo\AppData",
            r"C:\Users\Demo\AppData\Local",
            r"C:\Users\Demo\AppData\Roaming",
            r"D:\Windows\System32\drivers",
            r"C:\Users\Demo\Downloads",
        ] {
            assert!(
                validate_cleanup_path(Path::new(blocked)).is_err(),
                "Expected protected rejection for {}",
                blocked
            );
        }
        for allowed in [
            r"C:\Users\Music\AppData\Local\Temp\foo.tmp",
            r"C:\Users\Demo\AppData\Local\Temp\foo..bar.tmp",
            r"C:\Program Files (x86)\Steam\config\htmlcache\cache.dat",
        ] {
            assert!(
                validate_cleanup_path(Path::new(allowed)).is_ok(),
                "Expected allowed cleanup path for {}",
                allowed
            );
        }
        assert_eq!(
            guardrails::strip_verbatim_prefix(Path::new(r"\\?\C:\Temp\a")),
            std::path::PathBuf::from(r"C:\Temp\a")
        );
        assert_eq!(
            guardrails::strip_verbatim_prefix(Path::new(r"\\?\UNC\srv\share")),
            std::path::PathBuf::from(r"\\srv\share")
        );

        // 3. pnputil OEM driver parsing (Spanish CP850 lossy + chronological date/version ordering)
        let pnputil_sample = "\
Nombre publicado:     oem6.inf
Nombre original:      amdgpio3.inf
Nombre del proveedor:      Advanced Micro Devices, Inc
Nombre de clase:         Dispositivos del sistema
Versi\u{fffd}n del controlador:     03/09/2020 2.0.1.0

Nombre publicado:     oem13.inf
Nombre original:      amdgpio3.inf
Nombre del proveedor:      Advanced Micro Devices, Inc
Nombre de clase:         Dispositivos del sistema
Versi\u{fffd}n del controlador:     09/09/2025 3.0.3.0

Published Name:     oem20.inf
Original Name:      nv_dispig.inf
Provider Name:      NVIDIA
Class Name:         Display adapters
Driver Version:     09/15/2023 31.0.15.3742

Published Name:     oem21.inf
Original Name:      nv_dispig.inf
Provider Name:      NVIDIA
Class Name:         Display adapters
Driver Version:     01/10/2025 32.0.15.6636
";
        let outdated = orphans::parse_pnputil_drivers_output(pnputil_sample);
        let pub_names: Vec<&str> = outdated.iter().map(|d| d.published_name.as_str()).collect();
        assert!(pub_names.contains(&"oem6.inf"));
        assert!(!pub_names.contains(&"oem13.inf"), "Newest AMD 2025 driver must stay protected!");
        assert!(pub_names.contains(&"oem20.inf"));
        assert!(!pub_names.contains(&"oem21.inf"), "Newest NVIDIA 2025 driver must stay protected!");

        let cp850_bytes = b"Controladoras de sonido y v\xA1deo y dispositivos de juego (Versi\xA2n)";
        assert_eq!(
            orphans::decode_oem_output(cp850_bytes),
            "Controladoras de sonido y v\u{00ED}deo y dispositivos de juego (Versi\u{00F3}n)"
        );
        assert_eq!(orphans::decode_oem_output("UTF-8 válido ñ".as_bytes()), "UTF-8 válido ñ");

        // Fail-closed on unparseable driver version
        let unparseable_sample = "\
Published Name:     oem30.inf
Original Name:      foo.inf
Provider Name:      Acme
Class Name:         System
Driver Version:     unknown

Published Name:     oem31.inf
Original Name:      foo.inf
Provider Name:      Acme
Class Name:         System
Driver Version:     01/10/2025 2.0.0.0
";
        assert!(orphans::parse_pnputil_drivers_output(unparseable_sample).is_empty());

        // 4. Orphan candidate fail-closed on depth > 6 & file action rejection
        let tmp_root = std::env::temp_dir().join(format!("winutility_db_ola1_{}", Uuid::new_v4()));
        let mut deep = tmp_root.join("deep_app");
        for i in 0..8 {
            deep = deep.join(format!("d{}", i));
        }
        std::fs::create_dir_all(&deep).unwrap();
        let file_in_root = tmp_root.join("sample.exe");
        std::fs::write(&file_in_root, b"MZ").unwrap();
        assert!(orphans::inspect_orphan_candidate(&tmp_root.join("deep_app")).is_none());
        assert!(orphans::perform_orphan_action(&file_in_root.display().to_string(), "open", true).is_err());

        // 5. remove_upgrade_remnant_safe deletes Windows.old-style junction without touching outside target
        let remnant = tmp_root.join("Windows.old");
        let outside = tmp_root.join("live_programdata");
        std::fs::create_dir_all(remnant.join("Users")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let secret = outside.join("keep.txt");
        std::fs::write(&secret, b"LIVE_OS_DATA").unwrap();
        std::fs::write(remnant.join("old.bin"), b"old").unwrap();
        let junction = remnant.join("Users").join("All Users");
        let mk = std::process::Command::new("cmd.exe")
            .args(["/c", "mklink", "/J", &junction.to_string_lossy(), &outside.to_string_lossy()])
            .output()
            .unwrap();
        assert!(mk.status.success());
        orphans::remove_upgrade_remnant_safe(&remnant).unwrap();
        assert!(!remnant.exists());
        assert!(secret.exists(), "Live junction target MUST survive Windows.old deletion!");

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn ola2_scanner_done_progress_and_edge_debloat_regressions() {
        struct NoopSvc;
        impl ServiceControlBackend for NoopSvc {
            fn is_running(&self, _service: &str) -> Result<bool, String> {
                Ok(false)
            }
            fn stop(&self, _service: &str) -> Result<(), String> {
                Ok(())
            }
            fn start(&self, _service: &str) -> Result<(), String> {
                Ok(())
            }
        }

        let sys = mock_system(RyzenX3dTier::DualCcdX3d, FormFactor::Laptop);
        let svc = NoopSvc;
        let mut events = Vec::new();
        let report = scanner::execute_cleanup_with_progress(
            &["recycle_bin".into(), "nonexistent_target_id".into()],
            scanner::CleanupExecutionOptions {
                dry_run: true,
                schedule_locked_on_reboot: false,
            },
            &sys,
            &svc,
            |ev| events.push(ev),
        )
        .unwrap();
        assert_eq!(report.steps.len(), 2);
        assert_eq!(
            events.iter().filter(|e| e.phase == "done").count(),
            2,
            "Every cleanup target must emit a done progress event"
        );

        assert!(is_protected_appx("Microsoft.MicrosoftEdgeWebView2Runtime", false));
        let edge_rep =
            debloat::remove_appx_packages(&["edge_browser_safe".into()], false, true, &sys)
                .unwrap();
        assert_eq!(edge_rep.steps.len(), 1);
        assert!(edge_rep.steps[0].success);
    }

    #[test]
    fn phase2_heavy_folder_scanner_and_core_app_restore_dry_run() {
        let root = std::env::temp_dir().join(format!("winutility_db_heavy_{}", Uuid::new_v4()));
        let sub_a = root.join("HeavyGame");
        let outside = root.join("OutsideSecret");
        let link = sub_a.join("JunctionToOutside");
        std::fs::create_dir_all(&sub_a).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        std::fs::write(sub_a.join("pak0.bin"), vec![1u8; 8192]).unwrap();
        std::fs::write(outside.join("huge.bin"), vec![2u8; 65536]).unwrap();
        let _ = std::process::Command::new("cmd.exe")
            .args(["/c", "mklink", "/J", &link.to_string_lossy(), &outside.to_string_lossy()])
            .output();

        let report = disk_analyzer::scan_heavy_folders(&sub_a.to_string_lossy(), 10).unwrap();
        assert_eq!(report.total_scanned_bytes, 8192);
        assert_eq!(report.total_files, 1);

        assert!(debloat::restore_core_app("unknown_store_app", true).is_err());
        let dry_restore = debloat::restore_core_app("calculator", true).unwrap();
        assert!(dry_restore.dry_run && dry_restore.success);

        let _ = std::fs::remove_dir_all(&root);
    }
}
