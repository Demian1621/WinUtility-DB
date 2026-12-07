use core_engine::evaluator::{evaluate_tweak, EvaluatedTweak};
use core_engine::manifest::{LoadedManifests, ProfileDefinition, TweakDefinition};
use core_engine::power_engine::{
    apply_power_plan, evaluate_auto_switch_tick, AutoSwitchConfig, PowerApplyOptions,
    WindowsPowerCfgProvider,
};
use core_engine::snapshot::SessionSnapshot;
use core_engine::wal::WalSummary;
use hardware_probe::pci_msi::PciMsiDevice;
use hardware_probe::telemetry::LiveTelemetryCollector;
use hardware_probe::SystemProfile;
use package_hub::AppsManifest;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const BACKEND_API_VERSION: u32 = 6;

pub struct AppState {
    pub system: Arc<Mutex<SystemProfile>>,
    pub telemetry: Arc<Mutex<LiveTelemetryCollector>>,
    pub msi_cache: Arc<Mutex<Vec<PciMsiDevice>>>,
    pub orphan_cache: Mutex<Vec<String>>,
    pub auto_switch_cfg: Arc<Mutex<AutoSwitchConfig>>,
    pub auto_switch_generation: Arc<AtomicU64>,
    pub manifests: Arc<LoadedManifests>,
    pub apps_manifest: AppsManifest,
    pub backup_dir: PathBuf,
    pub package_lock: Arc<Mutex<()>>,
    pub dism_lock: Arc<Mutex<()>>,
    pub tx_lock: Arc<Mutex<()>>,
    pub power_lock: Arc<Mutex<()>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BootstrapPayload {
    pub backend_api_version: u32,
    pub system: SystemProfile,
    pub tweaks: Vec<TweakDefinition>,
    pub evaluated: Vec<EvaluatedTweak>,
    pub profiles: Vec<ProfileDefinition>,
    pub locales: HashMap<String, Value>,
    pub snapshots: Vec<SessionSnapshot>,
    pub pending_wal: Option<WalSummary>,
    pub default_dry_run: bool,
    pub backup_dir: String,
    pub default_lang: String,
}

pub fn detect_windows_default_lang() -> String {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(k) = hkcu.open_subkey("Control Panel\\International") {
        if let Ok(locale) = k.get_value::<String, _>("LocaleName") {
            if locale.to_ascii_lowercase().starts_with("es") {
                return "es".to_string();
            }
        }
    }
    "en".to_string()
}

pub fn check_webview2_installed() -> bool {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let sub = "Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    let paths = [
        hklm.open_subkey(format!("SOFTWARE\\WOW6432Node\\{}", sub)),
        hklm.open_subkey(format!("SOFTWARE\\{}", sub)),
        hkcu.open_subkey(format!("Software\\{}", sub)),
    ];

    paths.into_iter().any(|res| {
        res.and_then(|k| k.get_value::<String, _>("pv"))
            .map(|pv| !pv.is_empty() && pv != "0.0.0.0")
            .unwrap_or(false)
    })
}

pub fn evaluate_all(system: &SystemProfile, manifests: &LoadedManifests) -> Vec<EvaluatedTweak> {
    let reg = core_engine::backends::WindowsRegistryBackend;
    let svc = core_engine::backends::WindowsServiceBackend;
    manifests
        .tweaks
        .tweaks
        .iter()
        .map(|t| evaluate_tweak(t, system, &reg, &svc))
        .collect()
}

pub fn show_fatal_error_dialog(title: &str, body: &str) {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let title_w: Vec<u16> = std::ffi::OsStr::new(title)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let body_w: Vec<u16> = std::ffi::OsStr::new(body)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(body_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Optional background worker for automatic power-plan switching (zero overhead when disabled).
pub fn spawn_auto_switch_worker(
    worker_cfg: Arc<Mutex<AutoSwitchConfig>>,
    worker_gen: Arc<AtomicU64>,
    worker_sys: Arc<Mutex<SystemProfile>>,
    worker_power_lock: Arc<Mutex<()>>,
    worker_backup_dir: PathBuf,
) {
    std::thread::spawn(move || {
        // Tracks (plan_id, dry_run, config_generation) so toggling dry_run->live or manual changes
        // triggers an immediate re-apply rather than skipping on matching plan_id.
        let mut last_applied: Option<(String, bool, u64)> = None;
        let mut error_cooldown_ticks: u32 = 0;
        let mut proc_sys: Option<sysinfo::System> = None;

        loop {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let cfg = match worker_cfg.lock() {
                Ok(g) => g.clone(),
                Err(poison) => {
                    tracing::warn!("auto_switch_cfg mutex recovered from poison");
                    poison.into_inner().clone()
                }
            };
            if !cfg.enabled {
                last_applied = None;
                error_cooldown_ticks = 0;
                proc_sys = None;
                continue;
            }
            if error_cooldown_ticks > 0 {
                error_cooldown_ticks -= 1;
                continue;
            }

            let mut exes = Vec::new();
            if cfg.game_boost_enabled {
                if proc_sys.is_none() {
                    proc_sys = sysinfo::System::new().ok();
                }
                if let Some(ref mut sys) = proc_sys {
                    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
                    for p in sys.processes().values() {
                        exes.push(p.name().to_string_lossy().to_string());
                    }
                }
            }

            let is_on_ac = unsafe {
                use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
                let mut st = SYSTEM_POWER_STATUS::default();
                if GetSystemPowerStatus(&mut st).is_ok() {
                    st.ACLineStatus != 0
                } else {
                    true
                }
            };
            let sys_snapshot = match worker_sys.lock() {
                Ok(g) => g.clone(),
                Err(poison) => poison.into_inner().clone(),
            };
            let is_laptop =
                sys_snapshot.power.laptop_shield_active || sys_snapshot.power.has_battery;
            let gen = worker_gen.load(Ordering::SeqCst);
            if let Some(target_plan) = evaluate_auto_switch_tick(&cfg, &exes, is_on_ac, is_laptop) {
                let needs_apply = last_applied
                    .as_ref()
                    .is_none_or(|(p, d, g)| p != &target_plan || *d != cfg.dry_run || *g != gen);
                if needs_apply {
                    let Ok(_power_guard) = worker_power_lock.try_lock() else {
                        continue;
                    };
                    let provider = WindowsPowerCfgProvider;
                    let opts = PowerApplyOptions {
                        dry_run: cfg.dry_run,
                        enable_idle_disable: false,
                        allow_intel_arc_aspm_override: false,
                    };
                    match apply_power_plan(
                        &target_plan,
                        opts,
                        &sys_snapshot,
                        &provider,
                        &worker_backup_dir,
                    ) {
                        Ok(_) => {
                            last_applied = Some((target_plan, cfg.dry_run, gen));
                        }
                        Err(e) => {
                            tracing::warn!("Auto-switch apply_power_plan('{}') failed: {}", target_plan, e);
                            error_cooldown_ticks = 10; // 30s backoff before retry
                        }
                    }
                }
            }
        }
    });
}
