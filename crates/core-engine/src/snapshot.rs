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
    #[error("Pending crash-recovery WAL exists; recover or dismiss it before starting a new Live session")]
    PendingWalExists,
    #[error("Snapshot is already reverted: {0}")]
    AlreadyReverted(String),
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
        #[serde(default)]
        new_value: Option<StoredRegistryValue>,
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

fn migrate_legacy_winforge_backups(dst: &Path) {
    let mut legacy_dirs = Vec::new();
    if let Ok(program_data) = std::env::var("ProgramData") {
        let base = PathBuf::from(&program_data);
        legacy_dirs.push(base.join("WinForge").join("backups"));
        legacy_dirs.push(base.join("AegisWin").join("backups"));
    }
    if let Some(local) = dirs::data_local_dir() {
        legacy_dirs.push(local.join("WinForge").join("backups"));
        legacy_dirs.push(local.join("AegisWin").join("backups"));
    }

    for src in legacy_dirs {
        if !src.exists() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&src) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let is_backup_ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("json") || e.eq_ignore_ascii_case("pow"))
                .unwrap_or(false);
            if !is_backup_ext {
                continue;
            }
            if let Some(fname) = p.file_name() {
                let target = dst.join(fname);
                if !target.exists() {
                    let _ = std::fs::copy(&p, &target);
                }
            }
        }
    }
}

pub fn default_backup_dir() -> PathBuf {
    if let Ok(program_data) = std::env::var("ProgramData") {
        let candidate = PathBuf::from(program_data).join("WinUtilityDB").join("backups");
        if std::fs::create_dir_all(&candidate).is_ok() {
            let probe = candidate.join(".write_test");
            if std::fs::write(&probe, b"ok").is_ok() {
                let _ = std::fs::remove_file(&probe);
                migrate_legacy_winforge_backups(&candidate);
                return candidate;
            }
        }
    }

    let local = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("WinUtilityDB")
        .join("backups");
    let _ = std::fs::create_dir_all(&local);
    migrate_legacy_winforge_backups(&local);
    local
}

pub fn atomic_write_string(path: &Path, content: &str) -> Result<(), std::io::Error> {
    use std::io::Write;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let tmp_name = format!(
        "{}.{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("snapshot"),
        Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);

    {
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
    }

    let src_w: Vec<u16> = tmp_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_w: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let moved = unsafe {
        MoveFileExW(
            PCWSTR(src_w.as_ptr()),
            PCWSTR(dst_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if let Err(err) = moved {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(std::io::Error::other(format!(
            "Atomic MoveFileExW failed: {}",
            err
        )));
    }
    Ok(())
}

pub fn save_snapshot(dir: &Path, snapshot: &SessionSnapshot) -> Result<PathBuf, SnapshotError> {
    std::fs::create_dir_all(dir)?;
    let short_id: String = snapshot
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(8)
        .collect();
    let short_id = if short_id.is_empty() {
        "snap".to_string()
    } else {
        short_id
    };
    let filename = format!(
        "{}_{}.json",
        snapshot.created_at.format("%Y%m%d_%H%M%S"),
        short_id
    );
    let path = dir.join(filename);
    let content = serde_json::to_string_pretty(snapshot)?;
    atomic_write_string(&path, &content)?;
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
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if fname == crate::wal::WAL_FILENAME || fname.ends_with(".tmp") {
            continue;
        }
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
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if fname == crate::wal::WAL_FILENAME || fname.ends_with(".tmp") {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            let raw = std::fs::read_to_string(&path)?;
            if let Ok(mut snap) = serde_json::from_str::<SessionSnapshot>(&raw) {
                if snap.id == snapshot_id {
                    update(&mut snap);
                    let updated = serde_json::to_string_pretty(&snap)?;
                    atomic_write_string(&path, &updated)?;
                    return Ok(snap);
                }
            }
        }
    }

    Err(SnapshotError::NotFound(snapshot_id.to_string()))
}
