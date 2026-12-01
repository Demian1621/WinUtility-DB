use crate::backends::{RegistryBackend, StoredRegistryValue};
use crate::executor::{ApplyOptions, ApplyResult, ExecutionError, ExecutionMode, ExecutionStepLog};
use crate::manifest::RegistryHive;
use crate::snapshot::{save_snapshot, SessionSnapshot, SnapshotEntry};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdatesStatus {
    pub active_profile: String,
    pub gpu_drivers_blocked: bool,
    pub defer_feature_days: Option<u32>,
    pub defer_quality_days: Option<u32>,
    pub updates_disabled: bool,
}

const WU_POLICY_PATH: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate";
const WU_AU_PATH: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU";
const DRIVER_SEARCH_PATH: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\DriverSearching";
const UX_SETTINGS_PATH: &str = "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings";

pub fn get_updates_status(reg: &dyn RegistryBackend) -> UpdatesStatus {
    let no_auto = reg
        .read_value(RegistryHive::Hklm, WU_AU_PATH, "NoAutoUpdate")
        .ok()
        .flatten()
        .and_then(|v| v.as_u32());

    let gpu_policy = reg
        .read_value(RegistryHive::Hklm, WU_POLICY_PATH, "ExcludeWUDriversInQualityUpdate")
        .ok()
        .flatten()
        .and_then(|v| v.as_u32())
        == Some(1);
    let search_cfg = reg
        .read_value(RegistryHive::Hklm, DRIVER_SEARCH_PATH, "SearchOrderConfig")
        .ok()
        .flatten()
        .and_then(|v| v.as_u32())
        == Some(0);
    let gpu_drivers_blocked = gpu_policy || search_cfg;

    let defer_feature_days = reg
        .read_value(RegistryHive::Hklm, WU_POLICY_PATH, "DeferFeatureUpdatesPeriodInDays")
        .ok()
        .flatten()
        .and_then(|v| v.as_u32());
    let defer_quality_days = reg
        .read_value(RegistryHive::Hklm, WU_POLICY_PATH, "DeferQualityUpdatesPeriodInDays")
        .ok()
        .flatten()
        .and_then(|v| v.as_u32());

    let pause_expiry = reg
        .read_value(RegistryHive::Hklm, UX_SETTINGS_PATH, "PauseUpdatesExpiryTime")
        .ok()
        .flatten();

    let updates_disabled = no_auto == Some(1);
    let active_profile = if updates_disabled {
        "disable_updates_tech"
    } else if pause_expiry.is_some() {
        "controlled_pause_35d"
    } else if defer_feature_days == Some(365) && gpu_drivers_blocked && defer_quality_days == Some(0) {
        "security_no_gpu_drivers"
    } else if defer_feature_days == Some(365) && defer_quality_days == Some(4) {
        "recommended"
    } else {
        "windows_default"
    };

    UpdatesStatus {
        active_profile: active_profile.to_string(),
        gpu_drivers_blocked,
        defer_feature_days,
        defer_quality_days,
        updates_disabled,
    }
}

fn execute_registry_batch(
    label: &str,
    tweak_id: &str,
    changes: Vec<(RegistryHive, String, String, Option<StoredRegistryValue>)>,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let is_dry = options.mode == ExecutionMode::DryRun;
    let mut entries = Vec::new();

    for (hive, path, val_name, target) in &changes {
        let prev = reg.read_value(*hive, path, val_name)?;
        if let Some(new_val) = target {
            entries.push(SnapshotEntry::Registry {
                tweak_id: tweak_id.to_string(),
                hive: *hive,
                path: path.clone(),
                value_name: val_name.clone(),
                previous_value: prev,
                new_value: new_val.clone(),
            });
        }
    }

    let (snapshot, backup_created) = if options.create_backup && !entries.is_empty() {
        let snap = SessionSnapshot::new(
            label.to_string(),
            is_dry,
            vec![tweak_id.to_string()],
            entries.clone(),
        );
        save_snapshot(backup_dir, &snap)?;
        (Some(snap), true)
    } else {
        (None, false)
    };

    let mut logs = Vec::new();
    for (hive, path, val_name, target) in changes {
        match target {
            Some(new_val) => {
                if !is_dry {
                    reg.write_value(hive, &path, &val_name, &new_val)?;
                }
                logs.push(ExecutionStepLog {
                    tweak_id: tweak_id.to_string(),
                    action_summary: format!(
                        "{}SET {:?}\\{}\\{} -> {:?}",
                        if is_dry { "[DRY-RUN] " } else { "" },
                        hive,
                        path,
                        val_name,
                        new_val
                    ),
                    success: true,
                    dry_run: is_dry,
                });
            }
            None => {
                if !is_dry {
                    reg.delete_value(hive, &path, &val_name)?;
                }
                logs.push(ExecutionStepLog {
                    tweak_id: tweak_id.to_string(),
                    action_summary: format!(
                        "{}DELETE {:?}\\{}\\{}",
                        if is_dry { "[DRY-RUN] " } else { "" },
                        hive,
                        path,
                        val_name
                    ),
                    success: true,
                    dry_run: is_dry,
                });
            }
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

pub fn set_wu_gpu_driver_block(
    block: bool,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let changes = vec![
        (
            RegistryHive::Hklm,
            WU_POLICY_PATH.into(),
            "ExcludeWUDriversInQualityUpdate".into(),
            Some(StoredRegistryValue::Dword(u32::from(block))),
        ),
        (
            RegistryHive::Hklm,
            DRIVER_SEARCH_PATH.into(),
            "SearchOrderConfig".into(),
            Some(StoredRegistryValue::Dword(if block { 0 } else { 1 })),
        ),
    ];

    execute_registry_batch(
        if block {
            "Windows Update: Block GPU Drivers"
        } else {
            "Windows Update: Allow GPU Drivers"
        },
        "wu_gpu_driver_block",
        changes,
        options,
        reg,
        backup_dir,
    )
}

pub fn apply_update_profile(
    profile_id: &str,
    options: ApplyOptions,
    reg: &dyn RegistryBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let changes: Vec<(RegistryHive, String, String, Option<StoredRegistryValue>)> = match profile_id {
        "recommended" => vec![
            (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), Some(StoredRegistryValue::Dword(0))),
            (RegistryHive::Hklm, WU_AU_PATH.into(), "AUOptions".into(), Some(StoredRegistryValue::Dword(2))),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdatesPeriodInDays".into(), Some(StoredRegistryValue::Dword(365))),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdatesPeriodInDays".into(), Some(StoredRegistryValue::Dword(4))),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "ExcludeWUDriversInQualityUpdate".into(), Some(StoredRegistryValue::Dword(1))),
            (RegistryHive::Hklm, DRIVER_SEARCH_PATH.into(), "SearchOrderConfig".into(), Some(StoredRegistryValue::Dword(0))),
        ],
        "security_no_gpu_drivers" => vec![
            (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), Some(StoredRegistryValue::Dword(0))),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdatesPeriodInDays".into(), Some(StoredRegistryValue::Dword(365))),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdatesPeriodInDays".into(), Some(StoredRegistryValue::Dword(0))),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "ExcludeWUDriversInQualityUpdate".into(), Some(StoredRegistryValue::Dword(1))),
            (RegistryHive::Hklm, DRIVER_SEARCH_PATH.into(), "SearchOrderConfig".into(), Some(StoredRegistryValue::Dword(0))),
        ],
        "controlled_pause_35d" => {
            let start = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
            let end = (Utc::now() + Duration::days(35)).format("%Y-%m-%dT%H:%M:%SZ").to_string();
            vec![
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseFeatureUpdatesStartTime".into(), Some(StoredRegistryValue::Sz(start.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseQualityUpdatesStartTime".into(), Some(StoredRegistryValue::Sz(start))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseFeatureUpdatesEndTime".into(), Some(StoredRegistryValue::Sz(end.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseQualityUpdatesEndTime".into(), Some(StoredRegistryValue::Sz(end.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseUpdatesExpiryTime".into(), Some(StoredRegistryValue::Sz(end))),
            ]
        }
        "disable_updates_tech" => vec![
            (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), Some(StoredRegistryValue::Dword(1))),
        ],
        _ => vec![
            (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), None),
            (RegistryHive::Hklm, WU_AU_PATH.into(), "AUOptions".into(), None),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdatesPeriodInDays".into(), None),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdatesPeriodInDays".into(), None),
            (RegistryHive::Hklm, WU_POLICY_PATH.into(), "ExcludeWUDriversInQualityUpdate".into(), None),
            (RegistryHive::Hklm, DRIVER_SEARCH_PATH.into(), "SearchOrderConfig".into(), Some(StoredRegistryValue::Dword(1))),
            (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseUpdatesExpiryTime".into(), None),
        ],
    };

    execute_registry_batch(
        &format!("Windows Update Profile: {}", profile_id),
        &format!("updates_{}", profile_id),
        changes,
        options,
        reg,
        backup_dir,
    )
}
