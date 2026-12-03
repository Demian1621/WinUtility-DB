use crate::memory::read_raw_smbios_table;
use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormFactor {
    Desktop,
    Laptop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    Ac,
    Battery,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerChassisInfo {
    pub form_factor: FormFactor,
    pub chassis_type: Option<u8>,
    pub has_battery: bool,
    pub battery_percent: Option<u8>,
    pub power_source: PowerSource,
    pub laptop_shield_active: bool,
    pub s3_sleep_supported: Option<bool>,
}

pub fn is_portable_chassis_type(chassis_type: u8) -> bool {
    matches!(chassis_type, 8 | 9 | 10 | 14 | 30 | 31 | 32)
}

/// Parses SMBIOS Type 3 Chassis Type byte (offset 0x05, masked to lower 7 bits).
pub fn parse_smbios_chassis_type(raw_rsmb: &[u8]) -> Option<u8> {
    if raw_rsmb.len() < 8 {
        return None;
    }
    let table_len = u32::from_le_bytes([raw_rsmb[4], raw_rsmb[5], raw_rsmb[6], raw_rsmb[7]]) as usize;
    let table = &raw_rsmb[8..raw_rsmb.len().min(8 + table_len)];
    let mut idx = 0usize;

    while idx + 4 <= table.len() {
        let struct_type = table[idx];
        let struct_len = table[idx + 1] as usize;
        if struct_len < 4 || idx + struct_len > table.len() {
            break;
        }
        if struct_type == 127 {
            break;
        }
        if struct_type == 3 && struct_len >= 6 {
            return Some(table[idx + 5] & 0x7F);
        }

        let mut cursor = idx + struct_len;
        while cursor + 1 < table.len() {
            if table[cursor] == 0 && table[cursor + 1] == 0 {
                cursor += 2;
                break;
            }
            cursor += 1;
        }
        if cursor <= idx + struct_len {
            break;
        }
        idx = cursor;
    }
    None
}

fn query_s3_acpi_support() -> Option<bool> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let out = Command::new("powercfg")
        .arg("/a")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    if stdout.contains("standby (s3)") || stdout.contains("(s3)") {
        // Check if S3 appears before "not available" section (handles English, Spanish CP850 lossy, DE, FR, IT, PT)
        let not_avail_idx = stdout
            .find("not available")
            .or_else(|| stdout.find("no est"))
            .or_else(|| stdout.find("nicht verf"))
            .or_else(|| stdout.find("ne sont pas"))
            .or_else(|| stdout.find("non sono disponibili"))
            .or_else(|| stdout.find("nao est"))
            .or_else(|| stdout.find("não est"))
            .unwrap_or(stdout.len());
        if let Some(s3_idx) = stdout.find("(s3)") {
            return Some(s3_idx < not_avail_idx);
        }
    }
    Some(false)
}

pub fn probe_power_chassis() -> PowerChassisInfo {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    let mut status = SYSTEM_POWER_STATUS::default();
    let power_ok = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();

    let (has_battery, battery_percent, power_source) = if power_ok {
        // BatteryFlag 128 = No system battery; 255 = Unknown
        let no_battery = (status.BatteryFlag & 128) != 0 || status.BatteryFlag == 255;
        let pct = if !no_battery && status.BatteryLifePercent <= 100 {
            Some(status.BatteryLifePercent)
        } else {
            None
        };
        let src = match status.ACLineStatus {
            1 => PowerSource::Ac,
            0 => PowerSource::Battery,
            _ => PowerSource::Unknown,
        };
        (!no_battery, pct, src)
    } else {
        (false, None, PowerSource::Unknown)
    };

    let chassis_type = read_raw_smbios_table().and_then(|raw| parse_smbios_chassis_type(&raw));
    let portable_chassis = chassis_type.map(is_portable_chassis_type).unwrap_or(false);
    let form_factor = if has_battery || portable_chassis {
        FormFactor::Laptop
    } else {
        FormFactor::Desktop
    };

    let laptop_shield_active = form_factor == FormFactor::Laptop;
    let s3_sleep_supported = query_s3_acpi_support();

    PowerChassisInfo {
        form_factor,
        chassis_type,
        has_battery,
        battery_percent,
        power_source,
        laptop_shield_active,
        s3_sleep_supported,
    }
}
