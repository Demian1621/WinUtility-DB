use crate::memory::read_raw_smbios_table;
use serde::{Deserialize, Serialize};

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
    matches!(chassis_type, 8 | 9 | 10 | 11 | 14 | 30 | 31 | 32)
}

pub fn is_desktop_chassis_type(chassis_type: u8) -> bool {
    matches!(chassis_type, 3 | 4 | 5 | 6 | 7 | 13 | 15 | 16 | 35 | 36)
}

pub fn classify_form_factor(has_battery: bool, chassis_type: Option<u8>) -> FormFactor {
    if chassis_type.is_some_and(is_portable_chassis_type) {
        FormFactor::Laptop
    } else if chassis_type.is_some_and(is_desktop_chassis_type) {
        // A USB UPS exposes a HID battery on desktop towers — trust explicit SMBIOS desktop chassis.
        FormFactor::Desktop
    } else if has_battery {
        FormFactor::Laptop
    } else {
        FormFactor::Desktop
    }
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

pub fn query_native_s3_supported() -> Option<bool> {
    use windows::Win32::System::Power::{GetPwrCapabilities, SYSTEM_POWER_CAPABILITIES};

    let mut caps = SYSTEM_POWER_CAPABILITIES::default();
    if unsafe { GetPwrCapabilities(&mut caps) } {
        Some(caps.SystemS3 && !caps.AoAc)
    } else {
        None
    }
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
    let form_factor = classify_form_factor(has_battery, chassis_type);

    let laptop_shield_active = form_factor == FormFactor::Laptop;
    let s3_sleep_supported = query_native_s3_supported();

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
