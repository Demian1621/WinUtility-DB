use crate::backends::{CommandBackend, RegistryBackend, StoredRegistryValue, WindowsCommandBackend};
use crate::executor::{ApplyOptions, ApplyResult, ExecutionError, ExecutionMode, ExecutionStepLog};
use crate::manifest::RegistryHive;
use crate::snapshot::{save_snapshot, SessionSnapshot, SnapshotEntry};
use serde::{Deserialize, Serialize};
use std::path::Path;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MpoTarget {
    Default,
    SmartFix,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuPreferenceEntry {
    pub exe_path: String,
    pub mode: String,
}

fn persist_and_log(
    label: &str,
    tweak_id: &str,
    entries: Vec<SnapshotEntry>,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let is_dry = options.mode == ExecutionMode::DryRun;
    let mut logs = Vec::new();

    if !is_dry && !entries.is_empty() && crate::wal::wal_path(backup_dir).exists() {
        return Err(ExecutionError::Snapshot(
            crate::snapshot::SnapshotError::PendingWalExists,
        ));
    }

    let (snapshot, snap_path, backup_created) = if options.create_backup {
        let snap = SessionSnapshot::new(
            label.to_string(),
            is_dry,
            vec![tweak_id.to_string()],
            entries.clone(),
        );
        let saved_path = save_snapshot(backup_dir, &snap)?;
        (Some(snap), Some(saved_path), true)
    } else {
        logs.push(ExecutionStepLog {
            tweak_id: "backup".into(),
            action_summary: "[BACKUP SKIPPED] Snapshot JSON omitted by user".into(),
            success: true,
            dry_run: is_dry,
        });
        (None, None, false)
    };

    let session_id = snapshot
        .as_ref()
        .map(|s| s.id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let step_logs = match crate::wal::execute_entries_with_wal(
        is_dry,
        session_id,
        label,
        &entries,
        reg,
        None,
        backup_dir,
    ) {
        Ok(l) => l,
        Err(err) => {
            if !is_dry && !crate::wal::wal_path(backup_dir).exists() {
                if let Some(ref p) = snap_path {
                    let _ = std::fs::remove_file(p);
                }
            }
            return Err(err);
        }
    };
    logs.extend(step_logs);

    Ok(ApplyResult {
        snapshot,
        backup_created,
        restore_point_created: false,
        restore_point_note: None,
        applied_count: 1,
        skipped_count: 0,
        logs,
    })
}

pub fn set_mpo_mode(
    target: MpoTarget,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let dwm_path = "SOFTWARE\\Microsoft\\Windows\\Dwm";
    let prev_min = reg.read_value(RegistryHive::Hklm, dwm_path, "OverlayMinFPS")?;
    let prev_test = reg.read_value(RegistryHive::Hklm, dwm_path, "OverlayTestMode")?;

    let entries = match target {
        MpoTarget::Default => vec![
            SnapshotEntry::Registry {
                tweak_id: "hardware_mpo".into(),
                hive: RegistryHive::Hklm,
                path: dwm_path.into(),
                value_name: "OverlayMinFPS".into(),
                previous_value: prev_min,
                new_value: None,
            },
            SnapshotEntry::Registry {
                tweak_id: "hardware_mpo".into(),
                hive: RegistryHive::Hklm,
                path: dwm_path.into(),
                value_name: "OverlayTestMode".into(),
                previous_value: prev_test,
                new_value: None,
            },
        ],
        MpoTarget::SmartFix => vec![
            SnapshotEntry::Registry {
                tweak_id: "hardware_mpo".into(),
                hive: RegistryHive::Hklm,
                path: dwm_path.into(),
                value_name: "OverlayTestMode".into(),
                previous_value: prev_test,
                new_value: None,
            },
            SnapshotEntry::Registry {
                tweak_id: "hardware_mpo".into(),
                hive: RegistryHive::Hklm,
                path: dwm_path.into(),
                value_name: "OverlayMinFPS".into(),
                previous_value: prev_min,
                new_value: Some(StoredRegistryValue::Dword(0)),
            },
        ],
        MpoTarget::Disabled => vec![
            SnapshotEntry::Registry {
                tweak_id: "hardware_mpo".into(),
                hive: RegistryHive::Hklm,
                path: dwm_path.into(),
                value_name: "OverlayMinFPS".into(),
                previous_value: prev_min,
                new_value: None,
            },
            SnapshotEntry::Registry {
                tweak_id: "hardware_mpo".into(),
                hive: RegistryHive::Hklm,
                path: dwm_path.into(),
                value_name: "OverlayTestMode".into(),
                previous_value: prev_test,
                new_value: Some(StoredRegistryValue::Dword(5)),
            },
        ],
    };

    persist_and_log(
        &format!("MPO Mode -> {:?}", target),
        "hardware_mpo",
        entries,
        options,
        reg,
        backup_dir,
    )
}

fn parse_powercfg_hex_index(line: &str) -> Option<u32> {
    let hex_part = line.split("0x").nth(1)?;
    let digits: String = hex_part
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    u32::from_str_radix(&digits, 16).ok()
}

pub fn parse_powercfg_ac_dc_indices(raw: &str) -> (Option<u32>, Option<u32>) {
    let mut ac = None;
    let mut dc = None;
    let mut all_hex = Vec::new();

    for line in raw.lines() {
        let Some(val) = parse_powercfg_hex_index(line) else {
            continue;
        };
        all_hex.push(val);
        let up = line.to_ascii_uppercase();
        if (up.contains("CURRENT AC")
            || up.contains("AC POWER")
            || up.contains("CORRIENTE ALTERNA")
            || up.contains("ENERGÍA DE CA")
            || up.contains("ENERGIA DE CA"))
            && ac.is_none()
        {
            ac = Some(val);
        } else if (up.contains("CURRENT DC")
            || up.contains("DC POWER")
            || up.contains("CORRIENTE CONTINUA")
            || up.contains("ENERGÍA DE CC")
            || up.contains("ENERGIA DE CC"))
            && dc.is_none()
        {
            dc = Some(val);
        }
    }

    // Universal fallback for any Windows display language: the last two 0x lines in `powercfg /q`
    // are always Current AC and Current DC settings.
    if (ac.is_none() || dc.is_none()) && all_hex.len() >= 2 {
        let len = all_hex.len();
        if ac.is_none() {
            ac = Some(all_hex[len - 2]);
        }
        if dc.is_none() {
            dc = Some(all_hex[len - 1]);
        }
    }

    (ac, dc)
}

pub fn read_cpu_boost_modes() -> (u32, u32) {
    let cmd = WindowsCommandBackend;
    let Ok(out) = cmd.run(
        "powercfg",
        &["/q", "SCHEME_CURRENT", "SUB_PROCESSOR", "PERFBOOSTMODE"],
    ) else {
        return (2, 4);
    };

    let (ac, dc) = parse_powercfg_ac_dc_indices(&out);
    (ac.unwrap_or(2), dc.unwrap_or(4))
}

pub fn set_cpu_boost_mode(
    ac_mode: u32,
    dc_mode: u32,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let boost_path =
        "SYSTEM\\CurrentControlSet\\Control\\Power\\PowerSettings\\54533251-82be-4824-96c1-47b60b740d00\\be337238-0d82-4146-a960-4f3749d470c7";
    let prev = reg.read_value(RegistryHive::Hklm, boost_path, "Attributes")?;

    let entries = vec![SnapshotEntry::Registry {
        tweak_id: "cpu_boost_mode".into(),
        hive: RegistryHive::Hklm,
        path: boost_path.into(),
        value_name: "Attributes".into(),
        previous_value: prev,
        new_value: Some(StoredRegistryValue::Dword(2)),
    }];

    let mut res = persist_and_log(
        &format!("CPU Boost Mode (AC={}, DC={})", ac_mode, dc_mode),
        "cpu_boost_mode",
        entries,
        options,
        reg,
        backup_dir,
    )?;

    let is_dry = options.mode == ExecutionMode::DryRun;
    let ac_str = ac_mode.min(6).to_string();
    let dc_str = dc_mode.min(6).to_string();
    if is_dry {
        res.logs.push(ExecutionStepLog {
            tweak_id: "cpu_boost_mode".into(),
            action_summary: format!(
                "[DRY-RUN] powercfg /setacvalueindex SCHEME_CURRENT SUB_PROCESSOR PERFBOOSTMODE {} & /setdcvalueindex {}",
                ac_str, dc_str
            ),
            success: true,
            dry_run: true,
        });
    } else {
        let cmd = WindowsCommandBackend;
        let steps: Vec<Vec<&str>> = vec![
            vec!["/setacvalueindex", "SCHEME_CURRENT", "SUB_PROCESSOR", "PERFBOOSTMODE", &ac_str],
            vec!["/setdcvalueindex", "SCHEME_CURRENT", "SUB_PROCESSOR", "PERFBOOSTMODE", &dc_str],
            vec!["/setactive", "SCHEME_CURRENT"],
        ];
        let mut any_ok = false;
        for args in steps {
            let label = format!("powercfg {}", args.join(" "));
            match cmd.run("powercfg", &args) {
                Ok(_) => {
                    any_ok = true;
                    res.logs.push(ExecutionStepLog {
                        tweak_id: "cpu_boost_mode".into(),
                        action_summary: format!("{} -> OK", label),
                        success: true,
                        dry_run: false,
                    });
                }
                Err(e) => res.logs.push(ExecutionStepLog {
                    tweak_id: "cpu_boost_mode".into(),
                    action_summary: format!("{} -> {}", label, e),
                    success: false,
                    dry_run: false,
                }),
            }
        }
        if !any_ok {
            res.applied_count = 0;
        }
    }

    Ok(res)
}

pub fn set_pci_msi_mode(
    reg_path: &str,
    enabled: bool,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    if !reg_path.starts_with("SYSTEM\\CurrentControlSet\\Enum\\PCI\\")
        || !reg_path.ends_with("\\Device Parameters\\Interrupt Management\\MessageSignaledInterruptProperties")
        || reg_path.contains("..")
    {
        return Err(ExecutionError::Backend(
            crate::backends::BackendError::Registry(
                reg_path.into(),
                "Invalid PCI MSI registry path".into(),
            ),
        ));
    }
    let prev = reg.read_value(RegistryHive::Hklm, reg_path, "MSISupported")?;
    let entries = vec![SnapshotEntry::Registry {
        tweak_id: "pci_msi_mode".into(),
        hive: RegistryHive::Hklm,
        path: reg_path.into(),
        value_name: "MSISupported".into(),
        previous_value: prev,
        new_value: Some(StoredRegistryValue::Dword(u32::from(enabled))),
    }];

    persist_and_log(
        &format!("PCI MSI Mode -> {}", if enabled { "ON" } else { "OFF" }),
        "pci_msi_mode",
        entries,
        options,
        reg,
        backup_dir,
    )
}

pub fn list_gpu_preferences() -> Vec<GpuPreferenceEntry> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey("Software\\Microsoft\\DirectX\\UserGpuPreferences") else {
        return Vec::new();
    };
    key.enum_values()
        .flatten()
        .filter_map(|(name, val)| {
            let trimmed = name.trim();
            if trimmed.is_empty() || !trimmed.to_ascii_lowercase().ends_with(".exe") {
                return None;
            }
            let s = val.to_string();
            let mode = if s.contains("GpuPreference=1") {
                "igpu"
            } else if s.contains("GpuPreference=2") {
                "dgpu"
            } else {
                "default"
            };
            Some(GpuPreferenceEntry {
                exe_path: name,
                mode: mode.to_string(),
            })
        })
        .collect()
}

pub fn merge_gpu_preference_string(existing: Option<&str>, preference: u32) -> String {
    let pref_val = match preference {
        1 => "GpuPreference=1",
        2 => "GpuPreference=2",
        _ => "GpuPreference=0",
    };
    let mut parts: Vec<String> = existing
        .unwrap_or_default()
        .split(';')
        .map(str::trim)
        .filter(|tok| !tok.is_empty() && !tok.to_ascii_lowercase().starts_with("gpupreference="))
        .map(ToString::to_string)
        .collect();
    parts.insert(0, pref_val.to_string());
    format!("{};", parts.join(";"))
}

pub fn set_gpu_preference(
    exe_path: &str,
    preference: u32,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let trimmed = exe_path.trim();
    let is_valid_drive = {
        let b = trimmed.as_bytes();
        (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
            || trimmed.starts_with("\\\\")
    };
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.chars().any(|c| c == '\0' || c.is_control())
        || !trimmed.to_ascii_lowercase().ends_with(".exe")
        || !is_valid_drive
    {
        return Err(ExecutionError::Backend(
            crate::backends::BackendError::Registry(
                "UserGpuPreferences".into(),
                "Invalid executable path: expected a local or UNC .exe path".into(),
            ),
        ));
    }

    let path = "Software\\Microsoft\\DirectX\\UserGpuPreferences";
    let prev = reg.read_value(RegistryHive::Hkcu, path, trimmed)?;
    let existing_str = match &prev {
        Some(StoredRegistryValue::Sz(s)) => Some(s.as_str()),
        _ => None,
    };
    let val = merge_gpu_preference_string(existing_str, preference);
    let entries = vec![SnapshotEntry::Registry {
        tweak_id: "hybrid_gpu_pref".into(),
        hive: RegistryHive::Hkcu,
        path: path.into(),
        value_name: trimmed.into(),
        previous_value: prev,
        new_value: Some(StoredRegistryValue::Sz(val)),
    }];

    persist_and_log(
        &format!("Hybrid GPU Pref ({})", trimmed),
        "hybrid_gpu_pref",
        entries,
        options,
        reg,
        backup_dir,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SvcHostSplitStatus {
    pub current_kb: Option<u32>,
    pub recommended_merge_kb: u32,
    pub is_merged: bool,
}

const SVCHOST_CONTROL_PATH: &str = "SYSTEM\\CurrentControlSet\\Control";
const SVCHOST_DEFAULT_KB: u32 = 3_670_016; // 3.5 GB Windows default

pub fn get_svchost_split_status(total_ram_gb: f64, reg: &dyn RegistryBackend) -> SvcHostSplitStatus {
    let ram_gb_clamped = (total_ram_gb.round() as u32).clamp(4, 1024);
    let recommended_merge_kb = ram_gb_clamped.saturating_mul(1024).saturating_mul(1024);
    let current_kb = reg
        .read_value(RegistryHive::Hklm, SVCHOST_CONTROL_PATH, "SvcHostSplitThresholdInKB")
        .ok()
        .flatten()
        .and_then(|v| v.as_u32());
    let is_merged = current_kb.is_some_and(|cur| cur >= recommended_merge_kb && cur > SVCHOST_DEFAULT_KB);
    SvcHostSplitStatus {
        current_kb,
        recommended_merge_kb,
        is_merged,
    }
}

pub fn set_svchost_split_threshold(
    merge_for_ram: bool,
    total_ram_gb: f64,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let ram_gb_clamped = (total_ram_gb.round() as u32).clamp(4, 1024);
    let target_kb = if merge_for_ram {
        ram_gb_clamped.saturating_mul(1024).saturating_mul(1024)
    } else {
        SVCHOST_DEFAULT_KB
    };
    let prev = reg.read_value(RegistryHive::Hklm, SVCHOST_CONTROL_PATH, "SvcHostSplitThresholdInKB")?;
    let entries = vec![SnapshotEntry::Registry {
        tweak_id: "svchost_split_threshold".into(),
        hive: RegistryHive::Hklm,
        path: SVCHOST_CONTROL_PATH.into(),
        value_name: "SvcHostSplitThresholdInKB".into(),
        previous_value: prev,
        new_value: Some(StoredRegistryValue::Dword(target_kb)),
    }];
    persist_and_log(
        &format!("SvcHost Split Threshold -> {} KB", target_kb),
        "svchost_split_threshold",
        entries,
        options,
        reg,
        backup_dir,
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayTimeoutStatus {
    pub ac_timeout_secs: Option<u32>,
    pub dc_timeout_secs: Option<u32>,
    pub oled_risk: bool,
}

pub fn parse_powercfg_videoidle(raw: &str) -> (Option<u32>, Option<u32>) {
    parse_powercfg_ac_dc_indices(raw)
}

pub fn get_display_timeout_status() -> DisplayTimeoutStatus {
    let cmd = WindowsCommandBackend;
    let Ok(out) = cmd.run("powercfg", &["/q", "SCHEME_CURRENT", "SUB_VIDEO", "VIDEOIDLE"]) else {
        return DisplayTimeoutStatus {
            ac_timeout_secs: None,
            dc_timeout_secs: None,
            oled_risk: false,
        };
    };
    let (ac, dc) = parse_powercfg_videoidle(&out);
    let oled_risk = matches!(ac, Some(0)) || ac.is_some_and(|v| v > 600);
    DisplayTimeoutStatus {
        ac_timeout_secs: ac,
        dc_timeout_secs: dc,
        oled_risk,
    }
}

pub fn apply_oled_timeout_guardrail(
    timeout_secs: u32,
    dry_run: bool,
) -> crate::maintenance::MaintenanceActionResult {
    let safe_secs = timeout_secs.clamp(60, 600);
    let secs_str = safe_secs.to_string();
    if dry_run {
        return crate::maintenance::MaintenanceActionResult {
            action_id: "oled_timeout_guardrail".into(),
            dry_run: true,
            success: true,
            summary: format!("[DRY-RUN] Display timeout (OLED Guardrail) -> {} s (AC/DC)", safe_secs),
            logs: vec![
                format!("[DRY-RUN] powercfg /setacvalueindex SCHEME_CURRENT SUB_VIDEO VIDEOIDLE {}", safe_secs),
                format!("[DRY-RUN] powercfg /setdcvalueindex SCHEME_CURRENT SUB_VIDEO VIDEOIDLE {}", safe_secs),
                "[DRY-RUN] powercfg /setactive SCHEME_CURRENT".into(),
            ],
        };
    }

    let cmd = WindowsCommandBackend;
    let mut logs = Vec::new();
    let mut all_ok = true;
    for args in [
        vec!["/setacvalueindex", "SCHEME_CURRENT", "SUB_VIDEO", "VIDEOIDLE", &secs_str],
        vec!["/setdcvalueindex", "SCHEME_CURRENT", "SUB_VIDEO", "VIDEOIDLE", &secs_str],
        vec!["/setactive", "SCHEME_CURRENT"],
    ] {
        match cmd.run("powercfg", &args) {
            Ok(_) => logs.push(format!("powercfg {} -> OK", args.join(" "))),
            Err(e) => {
                all_ok = false;
                logs.push(format!("powercfg {} -> {}", args.join(" "), e));
            }
        }
    }
    crate::maintenance::MaintenanceActionResult {
        action_id: "oled_timeout_guardrail".into(),
        dry_run: false,
        success: all_ok,
        summary: if all_ok {
            format!("OLED Guardrail applied: display off after {} s", safe_secs)
        } else {
            "Failed to update display timeout via powercfg".into()
        },
        logs,
    }
}

const AMD_ULPS_BOOT_SCRIPT: &str = r#"Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}' -ErrorAction SilentlyContinue |
Where-Object {
  $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
  ($p.ProviderName -match 'AMD|ATI|Advanced Micro Devices') -or ($p.DriverDesc -match 'Radeon|AMD')
} |
ForEach-Object {
  if ($null -ne (Get-ItemProperty $_.PSPath -Name EnableUlps -ErrorAction SilentlyContinue).EnableUlps) {
    Set-ItemProperty -Path $_.PSPath -Name EnableUlps -Value 0 -Type DWord
  }
}
"#;

pub fn hardened_system_scripts_dir() -> std::path::PathBuf {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    std::path::PathBuf::from(base).join("WinUtilityDB").join("system_scripts")
}

fn run_icacls(args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("icacls.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to invoke icacls.exe: {}", e))?;
    if !out.status.success() {
        let msg = format!(
            "{} {}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
        return Err(format!("icacls.exe {} failed: {}", args.join(" "), msg.trim()));
    }
    Ok(())
}

fn harden_system_script_acl(dir: &Path, script: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create hardened scripts dir: {}", e))?;
    let dir_str = dir.to_string_lossy().to_string();
    run_icacls(&[
        &dir_str,
        "/inheritance:r",
        "/grant:r",
        "*S-1-5-18:(OI)(CI)F",
        "/grant:r",
        "*S-1-5-32-544:(OI)(CI)F",
        "/grant:r",
        "*S-1-5-32-545:(OI)(CI)RX",
    ])?;
    if script.exists() {
        let script_str = script.to_string_lossy().to_string();
        run_icacls(&[
            &script_str,
            "/inheritance:r",
            "/grant:r",
            "*S-1-5-18:F",
            "/grant:r",
            "*S-1-5-32-544:F",
            "/grant:r",
            "*S-1-5-32-545:RX",
        ])?;
    }
    Ok(())
}

pub fn amd_ulps_task_script_and_tr(_backup_dir: &Path) -> (std::path::PathBuf, String) {
    let script_path = hardened_system_scripts_dir().join("persist_disable_amd_ulps.ps1");
    let tr = format!(
        "powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File \"{}\"",
        script_path.display()
    );
    (script_path, tr)
}

pub fn set_amd_ulps_persistent_task(
    enable: bool,
    is_laptop: bool,
    dry_run: bool,
    backup_dir: &Path,
) -> crate::maintenance::MaintenanceActionResult {
    if enable && is_laptop {
        return crate::maintenance::MaintenanceActionResult {
            action_id: "amd_ulps_task".into(),
            dry_run,
            success: false,
            summary: "Blocked by Laptop Shield: persistent ULPS OFF task is Desktop-only.".into(),
            logs: vec!["Blocked by Laptop Shield".into()],
        };
    }

    let task_name = r"\WinUtilityDB\PersistDisableAmdUlps";
    let (script_path, task_run) = amd_ulps_task_script_and_tr(backup_dir);

    if dry_run {
        return crate::maintenance::MaintenanceActionResult {
            action_id: "amd_ulps_task".into(),
            dry_run: true,
            success: true,
            summary: if enable {
                format!("[DRY-RUN] Create startup task {}", task_name)
            } else {
                format!("[DRY-RUN] Delete startup task {}", task_name)
            },
            logs: vec![if enable {
                format!(
                    "[DRY-RUN] schtasks /Create /TN \"{}\" /SC ONSTART /RU SYSTEM /RL HIGHEST /F /TR {} (len={})",
                    task_name, task_run, task_run.len()
                )
            } else {
                format!("[DRY-RUN] schtasks /Delete /TN \"{}\" /F", task_name)
            }],
        };
    }

    if enable {
        let scripts_dir = hardened_system_scripts_dir();
        if let Err(err) = harden_system_script_acl(&scripts_dir, &script_path)
            .and_then(|()| {
                crate::snapshot::atomic_write_string(&script_path, AMD_ULPS_BOOT_SCRIPT)
                    .map_err(|e| e.to_string())
            })
            .and_then(|()| harden_system_script_acl(&scripts_dir, &script_path))
        {
            return crate::maintenance::MaintenanceActionResult {
                action_id: "amd_ulps_task".into(),
                dry_run: false,
                success: false,
                summary: "Failed to write and ACL-harden ULPS maintenance helper script".into(),
                logs: vec![err],
            };
        }
    }

    let cmd = WindowsCommandBackend;
    let res = if enable {
        cmd.run(
            "schtasks.exe",
            &["/Create", "/TN", task_name, "/SC", "ONSTART", "/RU", "SYSTEM", "/RL", "HIGHEST", "/F", "/TR", &task_run],
        )
    } else {
        let del_res = cmd.run("schtasks.exe", &["/Delete", "/TN", task_name, "/F"]);
        if script_path.exists() {
            let _ = std::fs::remove_file(&script_path);
        }
        del_res
    };

    match res {
        Ok(out) => crate::maintenance::MaintenanceActionResult {
            action_id: "amd_ulps_task".into(),
            dry_run: false,
            success: true,
            summary: if enable {
                "Created persistent AMD ULPS=0 boot task".into()
            } else {
                "Removed persistent AMD ULPS boot task".into()
            },
            logs: vec![out.trim().to_string()],
        },
        Err(e) => crate::maintenance::MaintenanceActionResult {
            action_id: "amd_ulps_task".into(),
            dry_run: false,
            success: false,
            summary: "Task Scheduler update failed (Administrator privileges required)".into(),
            logs: vec![e.to_string()],
        },
    }
}
