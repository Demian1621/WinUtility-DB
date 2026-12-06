use crate::backends::{RegistryBackend, ServiceBackend};
use crate::executor::{ExecutionError, ExecutionStepLog};
use crate::snapshot::{
    atomic_write_string, find_and_update_snapshot, SnapshotEntry, SnapshotError, SnapshotStatus,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const WAL_FILENAME: &str = "active_session.wal.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalJournal {
    pub session_id: String,
    pub label: String,
    pub started_at: DateTime<Utc>,
    pub planned_entries: Vec<SnapshotEntry>,
    pub applied_count: usize,
    #[serde(default)]
    pub in_flight_index: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalSummary {
    pub session_id: String,
    pub label: String,
    pub started_at: String,
    pub applied_count: usize,
    pub planned_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalRecoveryResult {
    pub session_id: String,
    pub label: String,
    pub restored_entries: usize,
    pub logs: Vec<ExecutionStepLog>,
}

pub fn wal_path(backup_dir: &Path) -> PathBuf {
    backup_dir.join(WAL_FILENAME)
}

fn write_wal_journal(backup_dir: &Path, journal: &WalJournal) -> Result<(), SnapshotError> {
    let raw = serde_json::to_string_pretty(journal)?;
    atomic_write_string(&wal_path(backup_dir), &raw)?;
    Ok(())
}

pub fn begin_wal(backup_dir: &Path, journal: &WalJournal) -> Result<(), SnapshotError> {
    if wal_path(backup_dir).exists() {
        return Err(SnapshotError::PendingWalExists);
    }
    write_wal_journal(backup_dir, journal)
}

pub fn mark_in_flight(
    backup_dir: &Path,
    journal: &mut WalJournal,
    idx: usize,
) -> Result<(), SnapshotError> {
    journal.in_flight_index = Some(idx);
    write_wal_journal(backup_dir, journal)
}

pub fn clear_in_flight(
    backup_dir: &Path,
    journal: &mut WalJournal,
) -> Result<(), SnapshotError> {
    journal.in_flight_index = None;
    write_wal_journal(backup_dir, journal)
}

pub fn advance_wal(backup_dir: &Path, journal: &mut WalJournal) -> Result<(), SnapshotError> {
    journal.in_flight_index = None;
    journal.applied_count = journal.applied_count.saturating_add(1);
    write_wal_journal(backup_dir, journal)
}

pub fn commit_wal(backup_dir: &Path) -> Result<(), SnapshotError> {
    let path = wal_path(backup_dir);
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

fn effective_applied_limit(journal: &WalJournal) -> usize {
    journal
        .in_flight_index
        .map(|i| i.saturating_add(1))
        .unwrap_or(journal.applied_count)
        .min(journal.planned_entries.len())
}

pub fn detect_pending_wal(backup_dir: &Path) -> Option<WalSummary> {
    let path = wal_path(backup_dir);
    let raw = std::fs::read_to_string(path).ok()?;
    let journal: WalJournal = serde_json::from_str(&raw).ok()?;
    Some(WalSummary {
        session_id: journal.session_id.clone(),
        label: journal.label.clone(),
        started_at: journal.started_at.to_rfc3339(),
        applied_count: effective_applied_limit(&journal),
        planned_count: journal.planned_entries.len(),
    })
}

pub fn dismiss_pending_wal(backup_dir: &Path) -> Result<(), SnapshotError> {
    commit_wal(backup_dir)
}

/// Executes a batch of snapshot entries in Dry-Run or Live mode with full WAL crash protection.
pub fn execute_entries_with_wal(
    is_dry: bool,
    session_id: String,
    label: &str,
    entries: &[SnapshotEntry],
    reg: &dyn RegistryBackend,
    svc: Option<&dyn ServiceBackend>,
    backup_dir: &Path,
) -> Result<Vec<ExecutionStepLog>, ExecutionError> {
    let mut logs = Vec::new();
    let mut wal_journal = if !is_dry && !entries.is_empty() {
        let journal = WalJournal {
            session_id,
            label: label.to_string(),
            started_at: Utc::now(),
            planned_entries: entries.to_vec(),
            applied_count: 0,
            in_flight_index: None,
        };
        begin_wal(backup_dir, &journal)?;
        Some(journal)
    } else {
        None
    };

    for (idx, entry) in entries.iter().enumerate() {
        if let Some(ref mut journal) = wal_journal {
            mark_in_flight(backup_dir, journal, idx)?;
        }

        let exec_res: Result<ExecutionStepLog, ExecutionError> = (|| match entry {
            SnapshotEntry::Registry {
                tweak_id,
                hive,
                path,
                value_name,
                new_value,
                ..
            } => {
                let prefix = if is_dry { "[DRY-RUN] " } else { "" };
                let action_summary = match new_value {
                    Some(val) => {
                        if !is_dry {
                            reg.write_value(*hive, path, value_name, val)?;
                        }
                        format!("{}SET {:?}\\{}\\{} -> {:?}", prefix, hive, path, value_name, val)
                    }
                    None => {
                        if !is_dry {
                            reg.delete_value(*hive, path, value_name)?;
                        }
                        format!("{}DELETE {:?}\\{}\\{}", prefix, hive, path, value_name)
                    }
                };
                Ok(ExecutionStepLog {
                    tweak_id: tweak_id.clone(),
                    action_summary,
                    success: true,
                    dry_run: is_dry,
                })
            }
            SnapshotEntry::Service {
                tweak_id,
                service_name,
                new_startup,
                ..
            } => {
                if !is_dry {
                    if let Some(svc_backend) = svc {
                        svc_backend.set_startup(service_name, *new_startup)?;
                    }
                }
                let prefix = if is_dry { "[DRY-RUN] " } else { "" };
                Ok(ExecutionStepLog {
                    tweak_id: tweak_id.clone(),
                    action_summary: format!(
                        "{}SERVICE {} -> {:?}",
                        prefix, service_name, new_startup
                    ),
                    success: true,
                    dry_run: is_dry,
                })
            }
        })();

        match exec_res {
            Ok(step_log) => {
                logs.push(step_log);
                if let Some(ref mut journal) = wal_journal {
                    advance_wal(backup_dir, journal)?;
                }
            }
            Err(err) => {
                if let Some(ref mut journal) = wal_journal {
                    let _ = clear_in_flight(backup_dir, journal);
                    if journal.applied_count == 0 {
                        let _ = commit_wal(backup_dir);
                    }
                }
                return Err(err);
            }
        }
    }

    if wal_journal.is_some() {
        commit_wal(backup_dir)?;
    }

    Ok(logs)
}

/// Reverts only the mutations already applied (including any `in_flight_index` on sudden crash)
/// in strict reverse chronological order, marks the matching snapshot as Reverted, and removes the WAL.
pub fn recover_pending_wal(
    reg: &dyn RegistryBackend,
    svc: &dyn ServiceBackend,
    backup_dir: &Path,
) -> Result<Option<WalRecoveryResult>, ExecutionError> {
    let path = wal_path(backup_dir);
    if !path.exists() {
        return Ok(None);
    }

    let raw = std::fs::read_to_string(&path).map_err(SnapshotError::Io)?;
    let mut journal: WalJournal = serde_json::from_str(&raw).map_err(SnapshotError::Json)?;
    let limit = effective_applied_limit(&journal);

    let mut logs = Vec::new();
    let mut restored_entries = 0usize;
    let mut failed_entries: Vec<SnapshotEntry> = Vec::new();
    let mut first_err: Option<ExecutionError> = None;

    for entry in journal.planned_entries[..limit].iter().rev() {
        match entry {
            SnapshotEntry::Registry {
                tweak_id,
                hive,
                path: reg_path,
                value_name,
                previous_value,
                ..
            } => {
                let res = match previous_value {
                    Some(prev) => reg.write_value(*hive, reg_path, value_name, prev),
                    None => reg.delete_value(*hive, reg_path, value_name),
                };
                match res {
                    Ok(()) => {
                        logs.push(ExecutionStepLog {
                            tweak_id: tweak_id.clone(),
                            action_summary: match previous_value {
                                Some(prev) => format!(
                                    "[WAL RECOVERY] RESTORE {:?}\\{}\\{} -> {:?}",
                                    hive, reg_path, value_name, prev
                                ),
                                None => format!(
                                    "[WAL RECOVERY] DELETE CREATED {:?}\\{}\\{}",
                                    hive, reg_path, value_name
                                ),
                            },
                            success: true,
                            dry_run: false,
                        });
                        restored_entries += 1;
                    }
                    Err(e) => {
                        logs.push(ExecutionStepLog {
                            tweak_id: tweak_id.clone(),
                            action_summary: format!(
                                "[WAL RECOVERY FAILED] {:?}\\{}\\{}: {}",
                                hive, reg_path, value_name, e
                            ),
                            success: false,
                            dry_run: false,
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
                    match svc.set_startup(service_name, *prev) {
                        Ok(()) => {
                            logs.push(ExecutionStepLog {
                                tweak_id: tweak_id.clone(),
                                action_summary: format!(
                                    "[WAL RECOVERY] RESTORE SERVICE {} -> {:?}",
                                    service_name, prev
                                ),
                                success: true,
                                dry_run: false,
                            });
                            restored_entries += 1;
                        }
                        Err(e) => {
                            logs.push(ExecutionStepLog {
                                tweak_id: tweak_id.clone(),
                                action_summary: format!(
                                    "[WAL RECOVERY FAILED] SERVICE {}: {}",
                                    service_name, e
                                ),
                                success: false,
                                dry_run: false,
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

    if failed_entries.is_empty() {
        let _ = find_and_update_snapshot(backup_dir, &journal.session_id, |s| {
            s.status = SnapshotStatus::Reverted;
        });
        commit_wal(backup_dir)?;
    } else if restored_entries == 0 {
        if let Some(err) = first_err {
            return Err(err);
        }
    } else {
        // Keep only the entries that failed recovery in original forward order so a subsequent
        // elevated retry can finish reverting them without touching already-restored ones.
        failed_entries.reverse();
        journal.planned_entries = failed_entries;
        journal.applied_count = journal.planned_entries.len();
        journal.in_flight_index = None;
        write_wal_journal(backup_dir, &journal).map_err(ExecutionError::Snapshot)?;
    }

    Ok(Some(WalRecoveryResult {
        session_id: journal.session_id,
        label: journal.label,
        restored_entries,
        logs,
    }))
}
