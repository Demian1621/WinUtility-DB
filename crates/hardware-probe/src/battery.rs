use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::Command;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatteryHealthInfo {
    pub available: bool,
    pub designed_capacity_mwh: Option<u32>,
    pub full_charged_capacity_mwh: Option<u32>,
    pub wear_level_percent: Option<f32>,
    pub discharge_rate_mw: Option<i32>,
    #[serde(default)]
    pub cycle_count: Option<u32>,
    pub oem_manufacturer: String,
    pub recommended_charge_limit_tool: String,
}

pub fn detect_oem_battery_tool(manufacturer: &str) -> String {
    let up = manufacturer.to_ascii_uppercase();
    if up.contains("LENOVO") {
        "Lenovo Vantage / Legion Toolkit (Conservation Mode 80%)".to_string()
    } else if up.contains("ASUS") {
        "MyASUS / G-Helper (Battery Care Mode 80%)".to_string()
    } else if up.contains("DELL") || up.contains("ALIENWARE") {
        "Dell Power Manager / BIOS (Custom 80%)".to_string()
    } else if up.contains("HP") || up.contains("HEWLETT") {
        "HP Battery Health Manager (Maximize Battery Health)".to_string()
    } else if up.contains("MSI") {
        "MSI Center (Best for Battery 80%)".to_string()
    } else {
        "OEM Power Utility / BIOS Charge Threshold (80%)".to_string()
    }
}

fn read_oem_manufacturer() -> String {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey("HARDWARE\\DESCRIPTION\\System\\BIOS")
        .and_then(|k| k.get_value::<String, _>("SystemManufacturer"))
        .unwrap_or_else(|_| "Unknown".to_string())
}

pub fn parse_battery_wmi_json(raw: &str) -> (Option<u32>, Option<u32>, Option<i32>, Option<u32>) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw.trim()) else {
        return (None, None, None, None);
    };
    const BATTERY_UNKNOWN_CAPACITY: u64 = 0xFFFF_FFFF;
    const BATTERY_UNKNOWN_RATE_U32: i64 = 0x8000_0000;
    const BATTERY_UNKNOWN_RATE_ALL1: i64 = 0xFFFF_FFFF;

    let designed = val
        .get("designed")
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0 && n < BATTERY_UNKNOWN_CAPACITY)
        .and_then(|n| u32::try_from(n).ok());
    let full = val
        .get("full")
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0 && n < BATTERY_UNKNOWN_CAPACITY)
        .and_then(|n| u32::try_from(n).ok());
    let rate = val
        .get("rate")
        .and_then(|v| v.as_i64())
        .filter(|&n| {
            n != BATTERY_UNKNOWN_RATE_U32
                && n != BATTERY_UNKNOWN_RATE_ALL1
                && n != i32::MIN as i64
        })
        .and_then(|n| i32::try_from(n).ok());
    let cycles = val
        .get("cycles")
        .and_then(|v| v.as_u64())
        .filter(|&n| n > 0 && n < BATTERY_UNKNOWN_CAPACITY)
        .and_then(|n| u32::try_from(n).ok());

    (designed, full, rate, cycles)
}

pub fn probe_battery_health(has_battery: bool) -> BatteryHealthInfo {
    let oem = read_oem_manufacturer();
    let tool = detect_oem_battery_tool(&oem);

    if !has_battery {
        return BatteryHealthInfo {
            available: false,
            designed_capacity_mwh: None,
            full_charged_capacity_mwh: None,
            wear_level_percent: None,
            discharge_rate_mw: None,
            cycle_count: None,
            oem_manufacturer: oem,
            recommended_charge_limit_tool: tool,
        };
    }

    let script = r#"
$s = Get-CimInstance -Namespace root\wmi -ClassName BatteryStaticData -ErrorAction SilentlyContinue | Select-Object -First 1
$f = Get-CimInstance -Namespace root\wmi -ClassName BatteryFullChargedCapacity -ErrorAction SilentlyContinue | Select-Object -First 1
$st = Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus -ErrorAction SilentlyContinue | Select-Object -First 1
$c = Get-CimInstance -Namespace root\wmi -ClassName BatteryCycleCount -ErrorAction SilentlyContinue | Select-Object -First 1
[PSCustomObject]@{
  designed = if ($s) { $s.DesignedCapacity } else { $null }
  full = if ($f) { $f.FullChargedCapacity } else { $null }
  rate = if ($st) { $st.DischargeRate } else { $null }
  cycles = if ($c) { $c.CycleCount } else { $null }
} | ConvertTo-Json -Compress
"#;

    let mut designed: Option<u32> = None;
    let mut full: Option<u32> = None;
    let mut rate: Option<i32> = None;
    let mut cycles: Option<u32> = None;

    if let Ok(out) = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            (designed, full, rate, cycles) = parse_battery_wmi_json(&txt);
        }
    }

    let wear = match (designed, full) {
        (Some(d), Some(f)) if d > 0 => {
            let pct = ((d as f32 - f as f32) / d as f32) * 100.0;
            Some((pct.clamp(0.0, 100.0) * 10.0).round() / 10.0)
        }
        _ => None,
    };
    let available = designed.is_some() || full.is_some() || rate.is_some() || cycles.is_some();

    BatteryHealthInfo {
        available,
        designed_capacity_mwh: designed,
        full_charged_capacity_mwh: full,
        wear_level_percent: wear,
        discharge_rate_mw: rate,
        cycle_count: cycles,
        oem_manufacturer: oem,
        recommended_charge_limit_tool: tool,
    }
}
