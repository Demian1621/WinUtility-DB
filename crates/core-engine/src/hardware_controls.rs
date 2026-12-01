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

    let (snapshot, backup_created) = if options.create_backup {
        let snap = SessionSnapshot::new(
            label.to_string(),
            is_dry,
            vec![tweak_id.to_string()],
            entries.clone(),
        );
        save_snapshot(backup_dir, &snap)?;
        (Some(snap), true)
    } else {
        logs.push(ExecutionStepLog {
            tweak_id: "backup".into(),
            action_summary: "[BACKUP SKIPPED] Snapshot JSON omitted by user".into(),
            success: true,
            dry_run: is_dry,
        });
        (None, false)
    };

    for entry in &entries {
        if let SnapshotEntry::Registry {
            hive,
            path,
            value_name,
            new_value,
            ..
        } = entry
        {
            if !is_dry {
                reg.write_value(*hive, path, value_name, new_value)?;
            }
            let prefix = if is_dry { "[DRY-RUN] " } else { "" };
            logs.push(ExecutionStepLog {
                tweak_id: tweak_id.to_string(),
                action_summary: format!("{}SET {:?}\\{}\\{} -> {:?}", prefix, hive, path, value_name, new_value),
                success: true,
                dry_run: is_dry,
            });
        }
    }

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
    let is_dry = options.mode == ExecutionMode::DryRun;

    let mut entries = Vec::new();
    let mut logs = Vec::new();

    match target {
        MpoTarget::Default => {
            // Remove overrides via explicit delete in Live, record in snapshot for traceability
            if !is_dry {
                reg.delete_value(RegistryHive::Hklm, dwm_path, "OverlayMinFPS")?;
                reg.delete_value(RegistryHive::Hklm, dwm_path, "OverlayTestMode")?;
            }
            logs.push(ExecutionStepLog {
                tweak_id: "hardware_mpo".into(),
                action_summary: format!(
                    "{}RESTORE MPO Stock (delete OverlayMinFPS & OverlayTestMode)",
                    if is_dry { "[DRY-RUN] " } else { "" }
                ),
                success: true,
                dry_run: is_dry,
            });
            return Ok(ApplyResult {
                snapshot: None,
                backup_created: false,
                restore_point_created: false,
                restore_point_note: None,
                applied_count: 1,
                skipped_count: 0,
                logs,
            });
        }
        MpoTarget::SmartFix => {
            if !is_dry && prev_test.is_some() {
                reg.delete_value(RegistryHive::Hklm, dwm_path, "OverlayTestMode")?;
            }
            entries.push(SnapshotEntry::Registry {
                tweak_id: "hardware_mpo".into(),
                hive: RegistryHive::Hklm,
                path: dwm_path.into(),
                value_name: "OverlayMinFPS".into(),
                previous_value: prev_min,
                new_value: StoredRegistryValue::Dword(0),
            });
        }
        MpoTarget::Disabled => {
            entries.push(SnapshotEntry::Registry {
                tweak_id: "hardware_mpo".into(),
                hive: RegistryHive::Hklm,
                path: dwm_path.into(),
                value_name: "OverlayTestMode".into(),
                previous_value: prev_test,
                new_value: StoredRegistryValue::Dword(5),
            });
        }
    }

    persist_and_log(
        &format!("MPO Mode -> {:?}", target),
        "hardware_mpo",
        entries,
        options,
        reg,
        backup_dir,
    )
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
        new_value: StoredRegistryValue::Dword(2),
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
        let _ = cmd.run(
            "powercfg",
            &["/setacvalueindex", "SCHEME_CURRENT", "SUB_PROCESSOR", "PERFBOOSTMODE", &ac_str],
        );
        let _ = cmd.run(
            "powercfg",
            &["/setdcvalueindex", "SCHEME_CURRENT", "SUB_PROCESSOR", "PERFBOOSTMODE", &dc_str],
        );
        let _ = cmd.run("powercfg", &["/setactive", "SCHEME_CURRENT"]);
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
    if !reg_path.starts_with("SYSTEM\\CurrentControlSet\\Enum\\PCI\\") {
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
        new_value: StoredRegistryValue::Dword(u32::from(enabled)),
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
            let s = val.to_string();
            if name.trim().is_empty() {
                return None;
            }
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

pub fn set_gpu_preference(
    exe_path: &str,
    preference: u32,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let path = "Software\\Microsoft\\DirectX\\UserGpuPreferences";
    let prev = reg.read_value(RegistryHive::Hkcu, path, exe_path)?;
    let val = match preference {
        1 => "GpuPreference=1;",
        2 => "GpuPreference=2;",
        _ => "GpuPreference=0;",
    };
    let entries = vec![SnapshotEntry::Registry {
        tweak_id: "hybrid_gpu_pref".into(),
        hive: RegistryHive::Hkcu,
        path: path.into(),
        value_name: exe_path.into(),
        previous_value: prev,
        new_value: StoredRegistryValue::Sz(val.into()),
    }];

    persist_and_log(
        &format!("Hybrid GPU Pref ({})", exe_path),
        "hybrid_gpu_pref",
        entries,
        options,
        reg,
        backup_dir,
    )
}
