use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicalDiskHealth {
    pub friendly_name: String,
    pub bus_type: String,
    pub media_type: String,
    pub size_gb: f64,
    pub health_status: String,
    pub operational_status: String,
    pub wear_percent: Option<u32>,
    pub temperature_c: Option<i32>,
    pub read_errors: Option<u64>,
    pub write_errors: Option<u64>,
    pub power_on_hours: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogicalVolumeInfo {
    pub drive_letter: String,
    pub label: String,
    pub file_system: String,
    pub total_gb: f64,
    pub free_gb: f64,
    pub used_percent: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageHealthReport {
    pub disks: Vec<PhysicalDiskHealth>,
    pub volumes: Vec<LogicalVolumeInfo>,
    pub admin_required_note: bool,
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn as_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        _ => None,
    }
}

fn as_i32(v: &Value) -> Option<i32> {
    match v {
        Value::Number(n) => n.as_i64().and_then(|x| i32::try_from(x).ok()),
        _ => None,
    }
}

pub fn parse_storage_health_json(raw: &str) -> Result<StorageHealthReport, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty storage query output".into());
    }
    let val: Value = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;

    let mut disks = Vec::new();
    let disk_items: Vec<&Value> = match val.get("disks") {
        Some(Value::Array(arr)) => arr.iter().collect(),
        Some(obj @ Value::Object(_)) => vec![obj],
        _ => Vec::new(),
    };
    for d in disk_items {
        let size_bytes = d.get("size_bytes").and_then(as_u64).unwrap_or(0);
        let size_gb = round1(size_bytes as f64 / (1024.0 * 1024.0 * 1024.0));
        disks.push(PhysicalDiskHealth {
            friendly_name: d
                .get("friendly_name")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown Drive")
                .trim()
                .to_string(),
            bus_type: d
                .get("bus_type")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .trim()
                .to_string(),
            media_type: d
                .get("media_type")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .trim()
                .to_string(),
            size_gb,
            health_status: d
                .get("health_status")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .trim()
                .to_string(),
            operational_status: d
                .get("operational_status")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .trim()
                .to_string(),
            wear_percent: d
                .get("wear")
                .and_then(as_u64)
                .and_then(|w| u32::try_from(w.min(100)).ok()),
            temperature_c: d
                .get("temperature")
                .and_then(as_i32)
                .filter(|t| *t > -40 && *t < 150),
            read_errors: d.get("read_errors").and_then(as_u64),
            write_errors: d.get("write_errors").and_then(as_u64),
            power_on_hours: d.get("power_on_hours").and_then(as_u64),
        });
    }

    let mut volumes = Vec::new();
    let vol_items: Vec<&Value> = match val.get("volumes") {
        Some(Value::Array(arr)) => arr.iter().collect(),
        Some(obj @ Value::Object(_)) => vec![obj],
        _ => Vec::new(),
    };
    for v in vol_items {
        let total_b = v.get("size_bytes").and_then(as_u64).unwrap_or(0);
        let free_b = v.get("free_bytes").and_then(as_u64).unwrap_or(0);
        if total_b == 0 {
            continue;
        }
        let total_gb = round1(total_b as f64 / (1024.0 * 1024.0 * 1024.0));
        let free_gb = round1(free_b as f64 / (1024.0 * 1024.0 * 1024.0));
        let used_percent = (((total_b.saturating_sub(free_b)) as f64 / total_b as f64) * 100.0) as f32;
        volumes.push(LogicalVolumeInfo {
            drive_letter: v
                .get("drive_letter")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            label: v
                .get("label")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            file_system: v
                .get("file_system")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            total_gb,
            free_gb,
            used_percent: used_percent.clamp(0.0, 100.0),
        });
    }

    let admin_required_note = disks.is_empty()
        || disks.iter().all(|d| {
            d.temperature_c.is_none() && d.wear_percent.is_none() && d.power_on_hours.is_none()
        });

    Ok(StorageHealthReport {
        disks,
        volumes,
        admin_required_note,
    })
}

pub fn probe_storage_health() -> StorageHealthReport {
    let ps = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$diskList = @()
try {
    foreach ($d in @(Get-PhysicalDisk -ErrorAction Stop)) {
        $wear = $null; $temp = $null; $rErr = $null; $wErr = $null; $hours = $null
        try {
            $rel = $d | Get-StorageReliabilityCounter -ErrorAction Stop
            if ($null -ne $rel) {
                $wear = $rel.Wear
                $temp = $rel.Temperature
                $rErr = $rel.ReadErrorsTotal
                $wErr = $rel.WriteErrorsTotal
                $hours = $rel.PowerOnHours
            }
        } catch {}
        $diskList += [PSCustomObject]@{
            friendly_name = [string]$d.FriendlyName
            bus_type = [string]$d.BusType
            media_type = [string]$d.MediaType
            size_bytes = [uint64]$d.Size
            health_status = [string]$d.HealthStatus
            operational_status = [string]$d.OperationalStatus
            wear = $wear
            temperature = $temp
            read_errors = $rErr
            write_errors = $wErr
            power_on_hours = $hours
        }
    }
} catch {}
$volList = @()
try {
    foreach ($v in @(Get-Volume -ErrorAction Stop | Where-Object { $_.DriveLetter -and $_.Size -gt 0 } | Sort-Object DriveLetter)) {
        $volList += [PSCustomObject]@{
            drive_letter = [string]$v.DriveLetter
            label = [string]$v.FileSystemLabel
            file_system = [string]$v.FileSystem
            size_bytes = [uint64]$v.Size
            free_bytes = [uint64]$v.SizeRemaining
        }
    }
} catch {}
[PSCustomObject]@{ disks = @($diskList); volumes = @($volList) } | ConvertTo-Json -Depth 4 -Compress
"#;

    let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return StorageHealthReport {
            disks: Vec::new(),
            volumes: Vec::new(),
            admin_required_note: true,
        };
    };

    if !out.status.success() {
        return StorageHealthReport {
            disks: Vec::new(),
            volumes: Vec::new(),
            admin_required_note: true,
        };
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    parse_storage_health_json(&raw).unwrap_or(StorageHealthReport {
        disks: Vec::new(),
        volumes: Vec::new(),
        admin_required_note: true,
    })
}
