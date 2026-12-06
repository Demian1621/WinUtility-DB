use crate::backends::{RegistryBackend, StoredRegistryValue};
use crate::executor::{ApplyOptions, ApplyResult, ExecutionError, ExecutionMode};
use crate::manifest::RegistryHive;
use crate::snapshot::{save_snapshot, SessionSnapshot, SnapshotEntry};
use chrono::{Datelike, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdatesStatus {
    pub active_profile: String,
    pub gpu_drivers_blocked: bool,
    pub defer_feature_days: Option<u32>,
    pub defer_quality_days: Option<u32>,
    pub updates_disabled: bool,
    pub pause_expiry: Option<String>,
}

const WU_POLICY_PATH: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate";
const WU_AU_PATH: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU";
const DRIVER_SEARCH_PATH: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\DriverSearching";
const UX_SETTINGS_PATH: &str = "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings";

fn is_pause_active(pause_expiry: Option<&str>) -> bool {
    let Some(raw) = pause_expiry else {
        return false;
    };
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw.trim()) {
        return dt.with_timezone(&Utc) > Utc::now();
    }
    false
}

fn is_extended_pause(pause_expiry: Option<&str>, max_pause_days: Option<u32>) -> bool {
    if max_pause_days.unwrap_or(0) >= 3650 {
        return true;
    }
    if let Some(exp) = pause_expiry {
        if let Some(year_str) = exp.get(0..4) {
            if let Ok(year) = year_str.parse::<i32>() {
                return year >= Utc::now().year() + 10;
            }
        }
    }
    false
}

fn clear_pause_changes() -> Vec<(RegistryHive, String, String, Option<StoredRegistryValue>)> {
    vec![
        (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "FlightSettingsMaxPauseDays".into(), None),
        (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseUpdatesStartTime".into(), None),
        (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseUpdatesExpiryTime".into(), None),
        (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseFeatureUpdatesStartTime".into(), None),
        (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseFeatureUpdatesEndTime".into(), None),
        (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseQualityUpdatesStartTime".into(), None),
        (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseQualityUpdatesEndTime".into(), None),
    ]
}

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
        .flatten()
        .and_then(|v| match v {
            StoredRegistryValue::Sz(s) if !s.trim().is_empty() => Some(s),
            _ => None,
        });
    let max_pause_days = reg
        .read_value(RegistryHive::Hklm, UX_SETTINGS_PATH, "FlightSettingsMaxPauseDays")
        .ok()
        .flatten()
        .and_then(|v| v.as_u32());

    let pause_active = is_pause_active(pause_expiry.as_deref());
    let updates_disabled = no_auto == Some(1);
    let active_profile = if updates_disabled {
        "disable_updates_tech"
    } else if pause_active {
        if is_extended_pause(pause_expiry.as_deref(), max_pause_days) {
            "extended_pause_100y"
        } else {
            "controlled_pause_35d"
        }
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
        pause_expiry: if pause_active { pause_expiry } else { None },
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
        entries.push(SnapshotEntry::Registry {
            tweak_id: tweak_id.to_string(),
            hive: *hive,
            path: path.clone(),
            value_name: val_name.clone(),
            previous_value: prev,
            new_value: target.clone(),
        });
    }

    if !is_dry && !entries.is_empty() && crate::wal::wal_path(backup_dir).exists() {
        return Err(ExecutionError::Snapshot(
            crate::snapshot::SnapshotError::PendingWalExists,
        ));
    }

    let (snapshot, snap_path, backup_created) = if options.create_backup && !entries.is_empty() {
        let snap = SessionSnapshot::new(
            label.to_string(),
            is_dry,
            vec![tweak_id.to_string()],
            entries.clone(),
        );
        let saved_path = save_snapshot(backup_dir, &snap)?;
        (Some(snap), Some(saved_path), true)
    } else {
        (None, None, false)
    };

    let session_id = snapshot
        .as_ref()
        .map(|s| s.id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let logs = match crate::wal::execute_entries_with_wal(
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
        "recommended" => {
            let mut v = vec![
                (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), Some(StoredRegistryValue::Dword(0))),
                (RegistryHive::Hklm, WU_AU_PATH.into(), "AUOptions".into(), Some(StoredRegistryValue::Dword(2))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdates".into(), Some(StoredRegistryValue::Dword(1))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdatesPeriodInDays".into(), Some(StoredRegistryValue::Dword(365))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdates".into(), Some(StoredRegistryValue::Dword(1))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdatesPeriodInDays".into(), Some(StoredRegistryValue::Dword(4))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "ExcludeWUDriversInQualityUpdate".into(), Some(StoredRegistryValue::Dword(1))),
                (RegistryHive::Hklm, DRIVER_SEARCH_PATH.into(), "SearchOrderConfig".into(), Some(StoredRegistryValue::Dword(0))),
            ];
            v.extend(clear_pause_changes());
            v
        }
        "security_no_gpu_drivers" => {
            let mut v = vec![
                (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), Some(StoredRegistryValue::Dword(0))),
                (RegistryHive::Hklm, WU_AU_PATH.into(), "AUOptions".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdates".into(), Some(StoredRegistryValue::Dword(1))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdatesPeriodInDays".into(), Some(StoredRegistryValue::Dword(365))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdates".into(), Some(StoredRegistryValue::Dword(1))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdatesPeriodInDays".into(), Some(StoredRegistryValue::Dword(0))),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "ExcludeWUDriversInQualityUpdate".into(), Some(StoredRegistryValue::Dword(1))),
                (RegistryHive::Hklm, DRIVER_SEARCH_PATH.into(), "SearchOrderConfig".into(), Some(StoredRegistryValue::Dword(0))),
            ];
            v.extend(clear_pause_changes());
            v
        }
        "controlled_pause_35d" => {
            let now = Utc::now();
            let start = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();
            let end = (now + Duration::days(35)).format("%Y-%m-%dT%H:%M:%SZ").to_string();
            vec![
                (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), None),
                (RegistryHive::Hklm, WU_AU_PATH.into(), "AUOptions".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdates".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdatesPeriodInDays".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdates".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdatesPeriodInDays".into(), None),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "FlightSettingsMaxPauseDays".into(), None),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseUpdatesStartTime".into(), Some(StoredRegistryValue::Sz(start.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseFeatureUpdatesStartTime".into(), Some(StoredRegistryValue::Sz(start.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseQualityUpdatesStartTime".into(), Some(StoredRegistryValue::Sz(start))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseFeatureUpdatesEndTime".into(), Some(StoredRegistryValue::Sz(end.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseQualityUpdatesEndTime".into(), Some(StoredRegistryValue::Sz(end.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseUpdatesExpiryTime".into(), Some(StoredRegistryValue::Sz(end))),
            ]
        }
        "extended_pause_100y" => {
            let now = Utc::now();
            let start = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();
            let end = if now.year() < 2099 {
                "2099-12-31T23:59:59Z".to_string()
            } else {
                (now + Duration::days(36500)).format("%Y-%m-%dT%H:%M:%SZ").to_string()
            };
            vec![
                (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), None),
                (RegistryHive::Hklm, WU_AU_PATH.into(), "AUOptions".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdates".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdatesPeriodInDays".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdates".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdatesPeriodInDays".into(), None),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "FlightSettingsMaxPauseDays".into(), Some(StoredRegistryValue::Dword(36500))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseUpdatesStartTime".into(), Some(StoredRegistryValue::Sz(start.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseFeatureUpdatesStartTime".into(), Some(StoredRegistryValue::Sz(start.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseQualityUpdatesStartTime".into(), Some(StoredRegistryValue::Sz(start))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseFeatureUpdatesEndTime".into(), Some(StoredRegistryValue::Sz(end.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseQualityUpdatesEndTime".into(), Some(StoredRegistryValue::Sz(end.clone()))),
                (RegistryHive::Hklm, UX_SETTINGS_PATH.into(), "PauseUpdatesExpiryTime".into(), Some(StoredRegistryValue::Sz(end))),
            ]
        }
        "disable_updates_tech" => {
            let mut v = vec![
                (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), Some(StoredRegistryValue::Dword(1))),
            ];
            v.extend(clear_pause_changes());
            v
        }
        _ => {
            let mut v = vec![
                (RegistryHive::Hklm, WU_AU_PATH.into(), "NoAutoUpdate".into(), None),
                (RegistryHive::Hklm, WU_AU_PATH.into(), "AUOptions".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdates".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferFeatureUpdatesPeriodInDays".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdates".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "DeferQualityUpdatesPeriodInDays".into(), None),
                (RegistryHive::Hklm, WU_POLICY_PATH.into(), "ExcludeWUDriversInQualityUpdate".into(), None),
                (RegistryHive::Hklm, DRIVER_SEARCH_PATH.into(), "SearchOrderConfig".into(), Some(StoredRegistryValue::Dword(1))),
            ];
            v.extend(clear_pause_changes());
            v
        }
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
