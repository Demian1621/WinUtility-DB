use crate::snapshot::atomic_write_string;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

const HEALTH_SNAPSHOTS_FILENAME: &str = "health_snapshots.json";
const MAX_HEALTH_SNAPSHOTS: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthMetricSnapshot {
    pub id: String,
    pub label: String,
    pub created_at: String,
    pub precision_score: u32,
    pub applied_tweaks: usize,
    pub applicable_tweaks: usize,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub process_count: usize,
    pub uptime_secs: u64,
    #[serde(default)]
    pub avg_dns_ms: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct HealthSnapshotInput {
    pub label: String,
    pub precision_score: u32,
    pub applied_tweaks: usize,
    pub applicable_tweaks: usize,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub process_count: usize,
    pub uptime_secs: u64,
    pub avg_dns_ms: Option<u32>,
}

pub fn build_and_save_health_snapshot(
    backup_dir: &Path,
    input: HealthSnapshotInput,
) -> Result<Vec<HealthMetricSnapshot>, String> {
    let clean_label = if input.label.trim().is_empty() {
        format!("Snapshot {}", Utc::now().format("%H:%M:%S"))
    } else {
        input.label.trim().chars().take(64).collect()
    };
    let snap = HealthMetricSnapshot {
        id: Uuid::new_v4().to_string(),
        label: clean_label,
        created_at: Utc::now().to_rfc3339(),
        precision_score: input.precision_score,
        applied_tweaks: input.applied_tweaks,
        applicable_tweaks: input.applicable_tweaks,
        ram_used_gb: input.ram_used_gb,
        ram_total_gb: input.ram_total_gb,
        process_count: input.process_count,
        uptime_secs: input.uptime_secs,
        avg_dns_ms: input.avg_dns_ms,
    };
    save_health_snapshot(backup_dir, snap)
}

pub fn list_health_snapshots(backup_dir: &Path) -> Vec<HealthMetricSnapshot> {
    let path = backup_dir.join(HEALTH_SNAPSHOTS_FILENAME);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<HealthMetricSnapshot>>(&raw).unwrap_or_default()
}

pub fn save_health_snapshot(
    backup_dir: &Path,
    snap: HealthMetricSnapshot,
) -> Result<Vec<HealthMetricSnapshot>, String> {
    let mut list = list_health_snapshots(backup_dir);
    list.insert(0, snap);
    list.truncate(MAX_HEALTH_SNAPSHOTS);
    let path = backup_dir.join(HEALTH_SNAPSHOTS_FILENAME);
    let raw = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    atomic_write_string(&path, &raw).map_err(|e| e.to_string())?;
    Ok(list)
}

pub fn delete_health_snapshot(
    backup_dir: &Path,
    id: &str,
) -> Result<Vec<HealthMetricSnapshot>, String> {
    let mut list = list_health_snapshots(backup_dir);
    list.retain(|s| s.id != id);
    let path = backup_dir.join(HEALTH_SNAPSHOTS_FILENAME);
    let raw = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    atomic_write_string(&path, &raw).map_err(|e| e.to_string())?;
    Ok(list)
}
