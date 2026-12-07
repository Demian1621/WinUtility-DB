use crate::backends::{RegistryBackend, StoredRegistryValue, WindowsRegistryBackend};
use crate::executor::{ApplyResult, ExecutionStepLog};
use crate::manifest::RegistryHive;
use crate::snapshot::{save_snapshot, SessionSnapshot, SnapshotEntry};
use serde::{Deserialize, Serialize};
use std::path::Path;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpoPolicyEntry {
    pub id: String,
    pub hive: RegistryHive,
    pub path: String,
    pub value_name: String,
    pub value_display: String,
    pub category: String,
    pub triggers_org_banner: bool,
}

struct GpoRootDef {
    hive: RegistryHive,
    path: &'static str,
    category: &'static str,
    triggers_org_banner: bool,
}

// Strictly excludes Windows Defender / Security policies.
const ALLOWED_GPO_ROOTS: &[GpoRootDef] = &[
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
        category: "windows_update",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU",
        category: "windows_update",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\DataCollection",
        category: "telemetry_ai",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\CloudContent",
        category: "telemetry_ai",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot",
        category: "telemetry_ai",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hkcu,
        path: r"Software\Policies\Microsoft\Windows\WindowsCopilot",
        category: "telemetry_ai",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\WindowsAI",
        category: "telemetry_ai",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\Windows Search",
        category: "search_ui",
        triggers_org_banner: false,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Edge",
        category: "browsers",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Google\Chrome",
        category: "browsers",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Mozilla\Firefox",
        category: "browsers",
        triggers_org_banner: true,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\Explorer",
        category: "search_ui",
        triggers_org_banner: false,
    },
    GpoRootDef {
        hive: RegistryHive::Hkcu,
        path: r"Software\Policies\Microsoft\Windows\Explorer",
        category: "search_ui",
        triggers_org_banner: false,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\System",
        category: "system",
        triggers_org_banner: false,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\AppPrivacy",
        category: "telemetry_ai",
        triggers_org_banner: false,
    },
    GpoRootDef {
        hive: RegistryHive::Hklm,
        path: r"SOFTWARE\Policies\Microsoft\Windows\GameDVR",
        category: "gaming",
        triggers_org_banner: false,
    },
];

pub fn is_allowed_gpo_target(hive: RegistryHive, path: &str) -> bool {
    ALLOWED_GPO_ROOTS
        .iter()
        .any(|r| r.hive == hive && r.path.eq_ignore_ascii_case(path))
}

fn format_reg_value(val: &winreg::RegValue) -> String {
    match val.vtype {
        winreg::enums::REG_DWORD if val.bytes.len() == 4 => {
            let n = u32::from_le_bytes([val.bytes[0], val.bytes[1], val.bytes[2], val.bytes[3]]);
            format!("DWORD({})", n)
        }
        winreg::enums::REG_SZ | winreg::enums::REG_EXPAND_SZ => {
            let units: Vec<u16> = val
                .bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            let s = String::from_utf16_lossy(&units)
                .trim_end_matches('\0')
                .to_string();
            format!("\"{}\"", s)
        }
        _ => format!("Raw({} bytes)", val.bytes.len()),
    }
}

pub fn scan_gpo_policies() -> Vec<GpoPolicyEntry> {
    let mut entries = Vec::new();
    for root_def in ALLOWED_GPO_ROOTS {
        let root_key = match root_def.hive {
            RegistryHive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
            RegistryHive::Hkcu => RegKey::predef(HKEY_CURRENT_USER),
        };
        let Ok(sub) = root_key.open_subkey(root_def.path) else {
            continue;
        };
        for (name, raw_val) in sub.enum_values().flatten() {
            if name.trim().is_empty() {
                continue;
            }
            let hive_str = match root_def.hive {
                RegistryHive::Hklm => "HKLM",
                RegistryHive::Hkcu => "HKCU",
            };
            entries.push(GpoPolicyEntry {
                id: format!("{}:{}:{}", hive_str, root_def.path, name),
                hive: root_def.hive,
                path: root_def.path.to_string(),
                value_name: name,
                value_display: format_reg_value(&raw_val),
                category: root_def.category.to_string(),
                triggers_org_banner: root_def.triggers_org_banner,
            });
        }
    }
    entries.sort_by(|a, b| {
        b.triggers_org_banner
            .cmp(&a.triggers_org_banner)
            .then_with(|| a.category.cmp(&b.category))
            .then_with(|| a.value_name.cmp(&b.value_name))
    });
    entries
}

pub fn remove_gpo_policies(
    targets: &[(RegistryHive, String, String)],
    dry_run: bool,
    backup_dir: &Path,
) -> Result<ApplyResult, String> {
    if targets.is_empty() {
        return Err("Select at least one policy entry to remove.".into());
    }
    for (hive, path, value_name) in targets {
        if !is_allowed_gpo_target(*hive, path) {
            return Err(format!(
                "Policy path {:?}\\{} is outside the safe GPO audit allowlist.",
                hive, path
            ));
        }
        if value_name.trim().is_empty() {
            return Err("Policy value name cannot be empty.".into());
        }
    }

    let backend = WindowsRegistryBackend;
    remove_gpo_policies_with_backend(targets, dry_run, &backend, backup_dir)
}

pub fn remove_gpo_policies_with_backend(
    targets: &[(RegistryHive, String, String)],
    dry_run: bool,
    backend: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, String> {
    if targets.is_empty() {
        return Err("Select at least one policy entry to remove.".into());
    }
    for (hive, path, value_name) in targets {
        if !is_allowed_gpo_target(*hive, path) || value_name.trim().is_empty() {
            return Err(format!(
                "Policy path {:?}\\{} is outside the safe GPO audit allowlist.",
                hive, path
            ));
        }
    }

    if dry_run {
        let logs = targets
            .iter()
            .map(|(hive, path, name)| ExecutionStepLog {
                tweak_id: "gpo_audit_clean".into(),
                action_summary: format!("[DRY-RUN] Would remove {:?}\\{}\\{}", hive, path, name),
                success: true,
                dry_run: true,
            })
            .collect::<Vec<_>>();
        return Ok(ApplyResult {
            snapshot: None,
            backup_created: false,
            restore_point_created: false,
            restore_point_note: None,
            applied_count: logs.len(),
            skipped_count: 0,
            logs,
        });
    }

    let mut snap_entries = Vec::new();
    let mut logs = Vec::new();
    let mut applied_count = 0usize;
    let mut skipped_count = 0usize;

    for (hive, path, name) in targets {
        let prev: Option<StoredRegistryValue> =
            backend.read_value(*hive, path, name).map_err(|e| e.to_string())?;
        if prev.is_none() {
            skipped_count += 1;
            continue;
        }
        backend
            .delete_value(*hive, path, name)
            .map_err(|e| format!("Failed deleting {:?}\\{}\\{}: {}", hive, path, name, e))?;

        snap_entries.push(SnapshotEntry::Registry {
            tweak_id: "gpo_audit_clean".into(),
            hive: *hive,
            path: path.clone(),
            value_name: name.clone(),
            previous_value: prev,
            new_value: None,
        });
        logs.push(ExecutionStepLog {
            tweak_id: "gpo_audit_clean".into(),
            action_summary: format!("Removed GPO value {:?}\\{}\\{}", hive, path, name),
            success: true,
            dry_run: false,
        });
        applied_count += 1;
    }

    let mut snapshot = None;
    let mut backup_created = false;
    if !snap_entries.is_empty() {
        let snap = SessionSnapshot::new(
            format!("GPO Audit Cleanup ({} values)", snap_entries.len()),
            false,
            vec!["gpo_audit_clean".into()],
            snap_entries,
        );
        save_snapshot(backup_dir, &snap).map_err(|e| e.to_string())?;
        snapshot = Some(snap);
        backup_created = true;
    }

    Ok(ApplyResult {
        snapshot,
        backup_created,
        restore_point_created: false,
        restore_point_note: None,
        applied_count,
        skipped_count,
        logs,
    })
}
