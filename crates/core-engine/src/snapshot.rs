use crate::backends::StoredRegistryValue;
use crate::manifest::{RegistryHive, ServiceStartup};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum SnapshotError {
    #[error("IO error on snapshot storage: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error on snapshot storage: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Snapshot not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotStatus {
    Active,
    Reverted,
    DryRunSimulated,
    DryRunReverted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "entry_type", rename_all = "snake_case")]
pub enum SnapshotEntry {
    Registry {
        tweak_id: String,
        hive: RegistryHive,
        path: String,
        value_name: String,
        previous_value: Option<StoredRegistryValue>,
        new_value: StoredRegistryValue,
    },
    Service {
        tweak_id: String,
        service_name: String,
        previous_startup: Option<ServiceStartup>,
        new_startup: ServiceStartup,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub label: String,
    pub dry_run: bool,
    pub status: SnapshotStatus,
    pub tweak_ids: Vec<String>,
    pub entries: Vec<SnapshotEntry>,
}

impl SessionSnapshot {
    pub fn new(label: String, dry_run: bool, tweak_ids: Vec<String>, entries: Vec<SnapshotEntry>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            created_at: Utc::now(),
            label,
            dry_run,
            status: if dry_run {
                SnapshotStatus::DryRunSimulated
            } else {
                SnapshotStatus::Active
            },
            tweak_ids,
            entries,
        }
    }
}

pub fn default_backup_dir() -> PathBuf {
    if let Ok(program_data) = std::env::var("ProgramData") {
        let candidate = PathBuf::from(program_data).join("WinForge").join("backups");
        if std::fs::create_dir_all(&candidate).is_ok() {
            let probe = candidate.join(".write_test");
            if std::fs::write(&probe, b"ok").is_ok() {
                let _ = std::fs::remove_file(&probe);
                return candidate;
            }
        }
    }

    let local = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("WinForge")
        .join("backups");
    let _ = std::fs::create_dir_all(&local);
    local
}

pub fn save_snapshot(dir: &Path, snapshot: &SessionSnapshot) -> Result<PathBuf, SnapshotError> {
    std::fs::create_dir_all(dir)?;
    let filename = format!(
        "{}_{}.json",
        snapshot.created_at.format("%Y%m%d_%H%M%S"),
        &snapshot.id[..8]
    );
    let path = dir.join(filename);
    let content = serde_json::to_string_pretty(snapshot)?;
    std::fs::write(&path, content)?;
    Ok(path)
}

pub fn list_snapshots(dir: &Path) -> Result<Vec<SessionSnapshot>, SnapshotError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut list = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let raw = std::fs::read_to_string(&path)?;
            if let Ok(snap) = serde_json::from_str::<SessionSnapshot>(&raw) {
                list.push(snap);
            }
        }
    }
    list.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    Ok(list)
}

pub fn find_and_update_snapshot<F>(
    dir: &Path,
    snapshot_id: &str,
    mut update: F,
) -> Result<SessionSnapshot, SnapshotError>
where
    F: FnMut(&mut SessionSnapshot),
{
    if !dir.exists() {
        return Err(SnapshotError::NotFound(snapshot_id.to_string()));
    }

    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let raw = std::fs::read_to_string(&path)?;
            if let Ok(mut snap) = serde_json::from_str::<SessionSnapshot>(&raw) {
                if snap.id == snapshot_id {
                    update(&mut snap);
                    let updated = serde_json::to_string_pretty(&snap)?;
                    std::fs::write(&path, updated)?;
                    return Ok(snap);
                }
            }
        }
    }

    Err(SnapshotError::NotFound(snapshot_id.to_string()))
}
