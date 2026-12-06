use crate::backends::{
    BackendError, RegistryBackend, ServiceBackend, StoredRegistryValue,
};
use crate::evaluator::{check_compatibility, CompatibilityState};
use crate::manifest::{LoadedManifests, RegistryHive, TweakAction};
use crate::snapshot::{
    find_and_update_snapshot, list_snapshots, save_snapshot, SessionSnapshot, SnapshotEntry,
    SnapshotError, SnapshotStatus,
};
use hardware_probe::SystemProfile;
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ExecutionError {
    #[error("Backend failure: {0}")]
    Backend(#[from] BackendError),
    #[error("Snapshot failure: {0}")]
    Snapshot(#[from] SnapshotError),
    #[error("Config JSON failure: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    DryRun,
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyOptions {
    pub mode: ExecutionMode,
    pub create_backup: bool,
    pub create_restore_point: bool,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        Self {
            mode: ExecutionMode::DryRun,
            create_backup: true,
            create_restore_point: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionStepLog {
    pub tweak_id: String,
    pub action_summary: String,
    pub success: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResult {
    pub snapshot: Option<SessionSnapshot>,
    pub backup_created: bool,
    pub restore_point_created: bool,
    pub restore_point_note: Option<String>,
    pub applied_count: usize,
    pub skipped_count: usize,
    pub logs: Vec<ExecutionStepLog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackResult {
    pub snapshot: SessionSnapshot,
    pub restored_entries: usize,
    pub logs: Vec<ExecutionStepLog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRollbackResult {
    pub reverted_sessions: usize,
    pub restored_entries: usize,
    pub logs: Vec<ExecutionStepLog>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedConfig {
    pub format_version: String,
    pub exported_at: String,
    pub profile_id: Option<String>,
    pub tweak_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TweakDiffEntry {
    pub tweak_id: String,
    pub target_kind: String,
    pub target_path: String,
    pub current_value: String,
    pub proposed_value: String,
    pub will_change: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TweakDiffPreview {
    pub entries: Vec<TweakDiffEntry>,
    pub changed_count: usize,
    pub unchanged_count: usize,
    pub skipped_count: usize,
}

fn format_opt_reg(val: &Option<StoredRegistryValue>) -> String {
    match val {
        None => "<not set>".to_string(),
        Some(StoredRegistryValue::Dword(v)) => format!("DWORD {} (0x{:X})", v, v),
        Some(StoredRegistryValue::Qword(v)) => format!("QWORD {}", v),
        Some(StoredRegistryValue::Sz(s)) => format!("SZ \"{}\"", s),
        Some(StoredRegistryValue::ExpandSz(s)) => format!("EXPAND_SZ \"{}\"", s),
        Some(StoredRegistryValue::Raw { vtype, bytes }) => {
            format!("RAW(type={}, {} bytes)", vtype, bytes.len())
        }
    }
}

struct PlannedPlan {
    entries: Vec<SnapshotEntry>,
    executed_tweaks: Vec<String>,
    skipped_count: usize,
    logs: Vec<ExecutionStepLog>,
}

fn collect_planned_entries(
    tweak_ids: &[String],
    is_dry: bool,
    system: &SystemProfile,
    manifests: &LoadedManifests,
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
) -> Result<PlannedPlan, ExecutionError> {
    let mut entries: Vec<SnapshotEntry> = Vec::new();
    let mut logs: Vec<ExecutionStepLog> = Vec::new();
    let mut executed_tweaks: Vec<String> = Vec::new();
    let mut skipped_count = 0usize;

    for tid in tweak_ids {
        let Some(tweak) = manifests.tweaks.tweaks.iter().find(|t| t.id == *tid) else {
            skipped_count += 1;
            continue;
        };

        let (compat, guard, _) = check_compatibility(tweak, system);
        if compat != CompatibilityState::Applicable {
            skipped_count += 1;
            logs.push(ExecutionStepLog {
                tweak_id: tid.clone(),
                action_summary: format!(
                    "Skipped ({:?}{})",
                    compat,
                    guard.map(|g| format!(": {}", g)).unwrap_or_default()
                ),
                success: true,
                dry_run: is_dry,
            });
            continue;
        }

        let mut tweak_had_action = false;

        for action in &tweak.actions {
            match action {
                TweakAction::Registry {
                    hive,
                    path,
                    value_name,
                    value_type,
                    apply_value,
                } => {
                    let prev = reg.read_value(*hive, path, value_name)?;
                    let new_val = StoredRegistryValue::from_json(*value_type, apply_value)?;
                    entries.push(SnapshotEntry::Registry {
                        tweak_id: tid.clone(),
                        hive: *hive,
                        path: path.clone(),
                        value_name: value_name.clone(),
                        previous_value: prev,
                        new_value: Some(new_val),
                    });
                    tweak_had_action = true;
                }
                TweakAction::RegistryBitmask {
                    hive,
                    path,
                    value_name,
                    mask,
                    set_bits,
                    only_if_exists,
                    vendor_match,
                } => {
                    let paths = if let Some(vm) = vendor_match {
                        reg.find_gpu_class_subkeys(vm)?
                    } else {
                        vec![path.clone()]
                    };
                    for target_path in paths {
                        let prev = reg.read_value(*hive, &target_path, value_name)?;
                        if *only_if_exists && prev.is_none() {
                            logs.push(ExecutionStepLog {
                                tweak_id: tid.clone(),
                                action_summary: format!(
                                    "Skipped bitmask {}\\{} (not present)",
                                    target_path, value_name
                                ),
                                success: true,
                                dry_run: is_dry,
                            });
                            continue;
                        }
                        let prior_in_session = entries.iter().rev().find_map(|e| match e {
                            SnapshotEntry::Registry {
                                hive: eh,
                                path: ep,
                                value_name: ev,
                                new_value: Some(nv),
                                ..
                            } if *eh == *hive
                                && ep.eq_ignore_ascii_case(&target_path)
                                && ev.eq_ignore_ascii_case(value_name) =>
                            {
                                nv.as_u32()
                            }
                            _ => None,
                        });
                        let base = prior_in_session
                            .or_else(|| prev.as_ref().and_then(|v| v.as_u32()))
                            .unwrap_or(0);
                        let updated = if *set_bits {
                            base | *mask
                        } else {
                            base & !(*mask)
                        };
                        entries.push(SnapshotEntry::Registry {
                            tweak_id: tid.clone(),
                            hive: *hive,
                            path: target_path,
                            value_name: value_name.clone(),
                            previous_value: prev,
                            new_value: Some(StoredRegistryValue::Dword(updated)),
                        });
                        tweak_had_action = true;
                    }
                }
                TweakAction::RegistryGpuClass {
                    vendor_match,
                    value_name,
                    only_if_exists,
                    apply_value,
                    ..
                } => {
                    let subkeys = reg.find_gpu_class_subkeys(vendor_match)?;
                    for sub in subkeys {
                        let prev = reg.read_value(RegistryHive::Hklm, &sub, value_name)?;
                        if *only_if_exists && prev.is_none() {
                            continue;
                        }
                        entries.push(SnapshotEntry::Registry {
                            tweak_id: tid.clone(),
                            hive: RegistryHive::Hklm,
                            path: sub,
                            value_name: value_name.clone(),
                            previous_value: prev,
                            new_value: Some(StoredRegistryValue::Dword(*apply_value)),
                        });
                        tweak_had_action = true;
                    }
                }
                TweakAction::Service {
                    service_name,
                    apply_startup,
                } => {
                    let prev = svc.get_startup(service_name)?;
                    if prev.is_none() {
                        logs.push(ExecutionStepLog {
                            tweak_id: tid.clone(),
                            action_summary: format!("Service '{}' not installed on this system", service_name),
                            success: true,
                            dry_run: is_dry,
                        });
                        continue;
                    }
                    entries.push(SnapshotEntry::Service {
                        tweak_id: tid.clone(),
                        service_name: service_name.clone(),
                        previous_startup: prev,
                        new_startup: *apply_startup,
                    });
                    tweak_had_action = true;
                }
            }
        }

        if tweak_had_action {
            executed_tweaks.push(tid.clone());
        } else {
            skipped_count += 1;
        }
    }

    Ok(PlannedPlan {
        entries,
        executed_tweaks,
        skipped_count,
        logs,
    })
}

pub fn preview_tweak_diff(
    tweak_ids: &[String],
    system: &SystemProfile,
    manifests: &LoadedManifests,
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
) -> Result<TweakDiffPreview, ExecutionError> {
    let plan = collect_planned_entries(tweak_ids, true, system, manifests, reg, svc)?;
    let mut entries = Vec::with_capacity(plan.entries.len());
    let mut changed_count = 0usize;
    let mut unchanged_count = 0usize;

    for e in plan.entries {
        match e {
            SnapshotEntry::Registry {
                tweak_id,
                hive,
                path,
                value_name,
                previous_value,
                new_value,
            } => {
                let will_change = previous_value != new_value;
                if will_change {
                    changed_count += 1;
                } else {
                    unchanged_count += 1;
                }
                entries.push(TweakDiffEntry {
                    tweak_id,
                    target_kind: "registry".into(),
                    target_path: format!("{:?}\\{}\\{}", hive, path, value_name),
                    current_value: format_opt_reg(&previous_value),
                    proposed_value: format_opt_reg(&new_value),
                    will_change,
                });
            }
            SnapshotEntry::Service {
                tweak_id,
                service_name,
                previous_startup,
                new_startup,
            } => {
                let will_change = previous_startup != Some(new_startup);
                if will_change {
                    changed_count += 1;
                } else {
                    unchanged_count += 1;
                }
                entries.push(TweakDiffEntry {
                    tweak_id,
                    target_kind: "service".into(),
                    target_path: format!("Service\\{}", service_name),
                    current_value: previous_startup
                        .map(|s| format!("{:?}", s))
                        .unwrap_or_else(|| "<not installed>".into()),
                    proposed_value: format!("{:?}", new_startup),
                    will_change,
                });
            }
        }
    }

    Ok(TweakDiffPreview {
        entries,
        changed_count,
        unchanged_count,
        skipped_count: plan.skipped_count,
    })
}

pub fn sanitize_restore_point_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .take(64)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Session".to_string()
    } else {
        trimmed.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_tweaks(
    tweak_ids: &[String],
    session_label: &str,
    options: ApplyOptions,
    system: &SystemProfile,
    manifests: &LoadedManifests,
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
    backup_dir: &Path,
) -> Result<ApplyResult, ExecutionError> {
    let is_dry = options.mode == ExecutionMode::DryRun;
    let mut logs: Vec<ExecutionStepLog> = Vec::new();

    let mut restore_point_created = false;
    let mut restore_point_note: Option<String> = None;

    if options.create_restore_point {
        let safe_label = sanitize_restore_point_label(session_label);
        if is_dry {
            restore_point_created = true;
            restore_point_note = Some("Simulated in Dry-Run".to_string());
            logs.push(ExecutionStepLog {
                tweak_id: "backup".to_string(),
                action_summary: format!(
                    "[DRY-RUN] CREATE SYSTEM RESTORE POINT: WinUtility DB - {}",
                    safe_label
                ),
                success: true,
                dry_run: true,
            });
        } else {
            let desc = format!("WinUtility DB - {}", safe_label);
            match crate::win32_raii::create_restore_point_native(&desc) {
                Ok(seq) => {
                    restore_point_created = true;
                    logs.push(ExecutionStepLog {
                        tweak_id: "backup".to_string(),
                        action_summary: format!(
                            "CREATED SYSTEM RESTORE POINT: {} (#{})",
                            desc, seq
                        ),
                        success: true,
                        dry_run: false,
                    });
                }
                Err(msg) => {
                    restore_point_note = Some(msg.clone());
                    logs.push(ExecutionStepLog {
                        tweak_id: "backup".to_string(),
                        action_summary: format!(
                            "Restore Point skipped/failed (System Protection may be disabled): {}",
                            msg
                        ),
                        success: false,
                        dry_run: false,
                    });
                }
            }
        }
    }

    // Phase 1: Validate compatibility & capture exact pre-change state for rollback
    let planned = collect_planned_entries(tweak_ids, is_dry, system, manifests, reg, svc)?;
    let entries = planned.entries;
    let executed_tweaks = planned.executed_tweaks;
    let skipped_count = planned.skipped_count;
    logs.extend(planned.logs);

    if !is_dry && !entries.is_empty() && crate::wal::wal_path(backup_dir).exists() {
        return Err(ExecutionError::Snapshot(SnapshotError::PendingWalExists));
    }

    // Phase 2: Persist rollback snapshot BEFORE mutating Windows (if backup enabled)
    let (snapshot, snap_path, backup_created) = if options.create_backup {
        let snap = SessionSnapshot::new(
            session_label.to_string(),
            is_dry,
            executed_tweaks.clone(),
            entries.clone(),
        );
        let saved_path = save_snapshot(backup_dir, &snap)?;
        (Some(snap), Some(saved_path), true)
    } else {
        logs.push(ExecutionStepLog {
            tweak_id: "backup".to_string(),
            action_summary:
                "[BACKUP SKIPPED] Snapshot JSON omitted by user — changes will not be auto-revertible"
                    .to_string(),
            success: true,
            dry_run: is_dry,
        });
        (None, None, false)
    };

    // Phase 3: Apply entries (only write to backends if Live), protected by WAL in Live mode
    let session_id = snapshot
        .as_ref()
        .map(|s| s.id.clone())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let step_logs = match crate::wal::execute_entries_with_wal(
        is_dry,
        session_id,
        session_label,
        &entries,
        reg,
        Some(svc),
        backup_dir,
    ) {
        Ok(l) => l,
        Err(err) => {
            // If entry 0 failed (WAL was cleaned up because applied_count == 0),
            // remove the orphan snapshot so no phantom Active session remains on disk.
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
        restore_point_created,
        restore_point_note,
        applied_count: executed_tweaks.len(),
        skipped_count,
        logs,
    })
}

pub fn rollback_snapshot(
    snapshot_id: &str,
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
    backup_dir: &Path,
) -> Result<RollbackResult, ExecutionError> {
    let snap_before = crate::snapshot::list_snapshots(backup_dir)?
        .into_iter()
        .find(|s| s.id == snapshot_id)
        .ok_or_else(|| SnapshotError::NotFound(snapshot_id.to_string()))?;

    if matches!(
        snap_before.status,
        SnapshotStatus::Reverted | SnapshotStatus::DryRunReverted
    ) {
        return Err(ExecutionError::Snapshot(SnapshotError::AlreadyReverted(
            snapshot_id.to_string(),
        )));
    }

    let was_dry = snap_before.dry_run;
    let target_entries: Vec<SnapshotEntry> = snap_before.entries.iter().rev().cloned().collect();

    let mut logs = Vec::new();
    let mut restored_entries = 0usize;
    let mut failed_entries: Vec<SnapshotEntry> = Vec::new();
    let mut first_err: Option<ExecutionError> = None;

    for entry in &target_entries {
        match entry {
            SnapshotEntry::Registry {
                tweak_id,
                hive,
                path,
                value_name,
                previous_value,
                ..
            } => {
                let res = if was_dry {
                    Ok(())
                } else {
                    match previous_value {
                        Some(prev) => reg.write_value(*hive, path, value_name, prev),
                        None => reg.delete_value(*hive, path, value_name),
                    }
                };
                let prefix = if was_dry { "[DRY-RUN] " } else { "" };
                match res {
                    Ok(()) => {
                        logs.push(ExecutionStepLog {
                            tweak_id: tweak_id.clone(),
                            action_summary: match previous_value {
                                Some(prev) => format!(
                                    "{}RESTORE {:?}\\{}\\{} -> {:?}",
                                    prefix, hive, path, value_name, prev
                                ),
                                None => format!(
                                    "{}DELETE CREATED {:?}\\{}\\{}",
                                    prefix, hive, path, value_name
                                ),
                            },
                            success: true,
                            dry_run: was_dry,
                        });
                        restored_entries += 1;
                    }
                    Err(e) => {
                        logs.push(ExecutionStepLog {
                            tweak_id: tweak_id.clone(),
                            action_summary: format!(
                                "{}FAILED RESTORE {:?}\\{}\\{}: {}",
                                prefix, hive, path, value_name, e
                            ),
                            success: false,
                            dry_run: was_dry,
                        });
                        if first_err.is_none() {
                            first_err = Some(ExecutionError::Backend(e));
                        }
                        failed_entries.push(entry.clone());
                    }
                }
            }
            SnapshotEntry::Service {
                tweak_id,
                service_name,
                previous_startup,
                ..
            } => {
                if let Some(prev) = previous_startup {
                    let res = if was_dry {
                        Ok(())
                    } else {
                        svc.set_startup(service_name, *prev)
                    };
                    let prefix = if was_dry { "[DRY-RUN] " } else { "" };
                    match res {
                        Ok(()) => {
                            logs.push(ExecutionStepLog {
                                tweak_id: tweak_id.clone(),
                                action_summary: format!(
                                    "{}RESTORE SERVICE {} -> {:?}",
                                    prefix, service_name, prev
                                ),
                                success: true,
                                dry_run: was_dry,
                            });
                            restored_entries += 1;
                        }
                        Err(e) => {
                            logs.push(ExecutionStepLog {
                                tweak_id: tweak_id.clone(),
                                action_summary: format!(
                                    "{}FAILED RESTORE SERVICE {}: {}",
                                    prefix, service_name, e
                                ),
                                success: false,
                                dry_run: was_dry,
                            });
                            if first_err.is_none() {
                                first_err = Some(ExecutionError::Backend(e));
                            }
                            failed_entries.push(entry.clone());
                        }
                    }
                }
            }
        }
    }

    if !failed_entries.is_empty() && restored_entries == 0 {
        if let Some(err) = first_err {
            return Err(err);
        }
    }

    let updated = if failed_entries.is_empty() {
        find_and_update_snapshot(backup_dir, snapshot_id, |s| {
            s.status = if s.dry_run {
                SnapshotStatus::DryRunReverted
            } else {
                SnapshotStatus::Reverted
            };
        })?
    } else {
        failed_entries.reverse();
        find_and_update_snapshot(backup_dir, snapshot_id, |s| {
            s.entries = failed_entries.clone();
        })?
    };

    Ok(RollbackResult {
        snapshot: updated,
        restored_entries,
        logs,
    })
}

pub fn rollback_all_active(
    dry_run_only: Option<bool>,
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
    backup_dir: &Path,
) -> Result<BatchRollbackResult, ExecutionError> {
    // list_snapshots returns snapshots sorted newest -> oldest, ensuring reverse chronological undo.
    let snapshots = list_snapshots(backup_dir)?;
    let mut reverted_sessions = 0usize;
    let mut restored_entries = 0usize;
    let mut logs = Vec::new();

    for snap in snapshots {
        let is_revertible = matches!(
            snap.status,
            SnapshotStatus::Active | SnapshotStatus::DryRunSimulated
        );
        if !is_revertible {
            continue;
        }
        if let Some(target_dry) = dry_run_only {
            if snap.dry_run != target_dry {
                continue;
            }
        }
        let res = rollback_snapshot(&snap.id, reg, svc, backup_dir)?;
        reverted_sessions += 1;
        restored_entries += res.restored_entries;
        logs.extend(res.logs);
    }

    Ok(BatchRollbackResult {
        reverted_sessions,
        restored_entries,
        logs,
    })
}

pub fn export_selection_json(
    profile_id: Option<String>,
    tweak_ids: Vec<String>,
) -> Result<String, ExecutionError> {
    let cfg = ExportedConfig {
        format_version: "1.0.0".to_string(),
        exported_at: chrono::Utc::now().to_rfc3339(),
        profile_id,
        tweak_ids,
    };
    Ok(serde_json::to_string_pretty(&cfg)?)
}

pub fn import_selection_json(raw: &str) -> Result<ExportedConfig, ExecutionError> {
    Ok(serde_json::from_str(raw)?)
}
