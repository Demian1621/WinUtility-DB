use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplayDevicesW, EnumDisplaySettingsExW, CDS_TEST,
    CDS_UPDATEREGISTRY, DEVMODEW, DISPLAY_DEVICEW, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY,
    ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_FLAGS, ENUM_DISPLAY_SETTINGS_MODE,
};
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_WRITE};
use winreg::RegKey;

const DISPLAY_DEVICE_ACTIVE: u32 = 0x0000_0001;
const DISPLAY_DEVICE_PRIMARY_DEVICE: u32 = 0x0000_0004;

const PKEY_FRIENDLY_DESC: &str = "{b3f8fa53-0004-438e-9003-51a46e139bfc},6";
const PKEY_DEVICE_DESC: &str = "{a45c254e-df1c-4efd-8020-67d146a850e0},2";
const FX_DISABLE_ENHANCEMENTS: &str = "{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayMonitorInfo {
    pub device_name: String,
    pub friendly_name: String,
    pub width: u32,
    pub height: u32,
    pub bits_per_pel: u32,
    pub current_hz: u32,
    pub max_hz: u32,
    pub supported_hz: Vec<u32>,
    pub is_primary: bool,
    pub suboptimal_hz: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioEndpointInfo {
    pub id: String,
    pub name: String,
    pub device_desc: String,
    pub state: String,
    pub is_hdmi_or_dp: bool,
    pub enhancements_disabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayAudioReport {
    pub displays: Vec<DisplayMonitorInfo>,
    pub audio_endpoints: Vec<AudioEndpointInfo>,
}

fn decode_wide_z(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn probe_displays() -> Vec<DisplayMonitorInfo> {
    let mut displays = Vec::new();
    let mut idx = 0u32;

    loop {
        let mut dd = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        let ok = unsafe { EnumDisplayDevicesW(PCWSTR::null(), idx, &mut dd, 0).as_bool() };
        idx += 1;
        if !ok {
            break;
        }

        if (dd.StateFlags.0 & DISPLAY_DEVICE_ACTIVE) == 0 {
            continue;
        }

        let dev_name = decode_wide_z(&dd.DeviceName);
        if dev_name.is_empty() {
            continue;
        }

        let mut mon_dd = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        let has_mon =
            unsafe { EnumDisplayDevicesW(PCWSTR(dd.DeviceName.as_ptr()), 0, &mut mon_dd, 0).as_bool() };
        let mon_str = if has_mon {
            decode_wide_z(&mon_dd.DeviceString)
        } else {
            String::new()
        };
        let adapter_str = decode_wide_z(&dd.DeviceString);
        let friendly_name = if !mon_str.is_empty() {
            if !adapter_str.is_empty() && adapter_str != mon_str {
                format!("{} ({})", mon_str, adapter_str)
            } else {
                mon_str
            }
        } else if !adapter_str.is_empty() {
            adapter_str
        } else {
            dev_name.clone()
        };

        let mut cur_dm = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let got_cur = unsafe {
            EnumDisplaySettingsExW(
                PCWSTR(dd.DeviceName.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut cur_dm,
                ENUM_DISPLAY_SETTINGS_FLAGS(0),
            )
            .as_bool()
        };
        if !got_cur || cur_dm.dmPelsWidth == 0 || cur_dm.dmPelsHeight == 0 {
            continue;
        }

        let mut hz_set = BTreeSet::new();
        if cur_dm.dmDisplayFrequency > 0 {
            hz_set.insert(cur_dm.dmDisplayFrequency);
        }

        let mut mode_idx = 0u32;
        loop {
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let got_mode = unsafe {
                EnumDisplaySettingsExW(
                    PCWSTR(dd.DeviceName.as_ptr()),
                    ENUM_DISPLAY_SETTINGS_MODE(mode_idx),
                    &mut dm,
                    ENUM_DISPLAY_SETTINGS_FLAGS(0),
                )
                .as_bool()
            };
            if !got_mode {
                break;
            }
            mode_idx += 1;
            if dm.dmPelsWidth == cur_dm.dmPelsWidth
                && dm.dmPelsHeight == cur_dm.dmPelsHeight
                && dm.dmBitsPerPel == cur_dm.dmBitsPerPel
                && dm.dmDisplayFrequency > 0
            {
                hz_set.insert(dm.dmDisplayFrequency);
            }
            if mode_idx > 2048 {
                break;
            }
        }

        let supported_hz: Vec<u32> = hz_set.into_iter().collect();
        let max_hz = supported_hz.iter().copied().max().unwrap_or(cur_dm.dmDisplayFrequency);
        let current_hz = cur_dm.dmDisplayFrequency;
        let suboptimal_hz =
            (max_hz > current_hz && current_hz <= 60) || max_hz >= current_hz.saturating_add(15);

        displays.push(DisplayMonitorInfo {
            device_name: dev_name,
            friendly_name,
            width: cur_dm.dmPelsWidth,
            height: cur_dm.dmPelsHeight,
            bits_per_pel: cur_dm.dmBitsPerPel,
            current_hz,
            max_hz,
            supported_hz,
            is_primary: (dd.StateFlags.0 & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0,
            suboptimal_hz,
        });
    }

    displays
}

pub fn set_display_refresh_rate(
    device_name: &str,
    target_hz: u32,
    dry_run: bool,
) -> Result<String, String> {
    let displays = probe_displays();
    let target = displays
        .iter()
        .find(|d| d.device_name.eq_ignore_ascii_case(device_name))
        .ok_or_else(|| format!("Display '{}' was not found or is inactive.", device_name))?;

    if !target.supported_hz.contains(&target_hz) {
        return Err(format!(
            "{}Hz is not supported at {}x{} on '{}'. Supported rates: {:?}",
            target_hz, target.width, target.height, target.friendly_name, target.supported_hz
        ));
    }

    if dry_run {
        return Ok(format!(
            "[DRY-RUN] Would change '{}' ({}x{}) from {}Hz to {}Hz",
            target.friendly_name, target.width, target.height, target.current_hz, target_hz
        ));
    }

    let dev_w = to_wide_null(&target.device_name);
    let mut dm = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let got_cur = unsafe {
        EnumDisplaySettingsExW(
            PCWSTR(dev_w.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut dm,
            ENUM_DISPLAY_SETTINGS_FLAGS(0),
        )
        .as_bool()
    };
    if !got_cur {
        return Err(format!("Failed to read current display mode for '{}'.", target.device_name));
    }

    dm.dmDisplayFrequency = target_hz;
    dm.dmFields = DM_DISPLAYFREQUENCY;

    let test_rc = unsafe {
        ChangeDisplaySettingsExW(
            PCWSTR(dev_w.as_ptr()),
            Some(&dm),
            None,
            CDS_TEST,
            None,
        )
    };
    if test_rc != DISP_CHANGE_SUCCESSFUL {
        return Err(format!(
            "Display driver rejected {}Hz test check on '{}' (code {}).",
            target_hz, target.friendly_name, test_rc.0
        ));
    }

    let apply_rc = unsafe {
        ChangeDisplaySettingsExW(
            PCWSTR(dev_w.as_ptr()),
            Some(&dm),
            None,
            CDS_UPDATEREGISTRY,
            None,
        )
    };
    if apply_rc != DISP_CHANGE_SUCCESSFUL {
        return Err(format!(
            "Failed to apply {}Hz on '{}' (code {}).",
            target_hz, target.friendly_name, apply_rc.0
        ));
    }

    Ok(format!(
        "Applied {}Hz ({}x{}) on '{}'",
        target_hz, target.width, target.height, target.friendly_name
    ))
}

pub fn is_valid_endpoint_guid(id: &str) -> bool {
    let trimmed = id.trim();
    if trimmed.len() != 38 || !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return false;
    }
    let inner = &trimmed[1..37];
    let parts: Vec<&str> = inner.split('-').collect();
    if parts.len() != 5 {
        return false;
    }
    let expected_lens = [8, 4, 4, 4, 12];
    parts.iter().zip(expected_lens.iter()).all(|(p, &len)| {
        p.len() == len && p.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

pub fn probe_audio_endpoints() -> Vec<AudioEndpointInfo> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(render_root) =
        hklm.open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render")
    else {
        return Vec::new();
    };

    let mut endpoints = Vec::new();
    for id in render_root.enum_keys().flatten() {
        if !is_valid_endpoint_guid(&id) {
            continue;
        }
        let Ok(ep_key) = render_root.open_subkey(&id) else {
            continue;
        };
        let state_dword = ep_key.get_value::<u32, _>("DeviceState").unwrap_or(0);
        let state = match state_dword {
            1 => "active",
            8 => "unplugged",
            _ => continue,
        };

        let props = ep_key.open_subkey("Properties").ok();
        let friendly = props
            .as_ref()
            .and_then(|p| p.get_value::<String, _>(PKEY_FRIENDLY_DESC).ok())
            .unwrap_or_default();
        let device_desc = props
            .as_ref()
            .and_then(|p| p.get_value::<String, _>(PKEY_DEVICE_DESC).ok())
            .unwrap_or_default();

        let name = if !friendly.trim().is_empty() && !device_desc.trim().is_empty() {
            format!("{} ({})", friendly.trim(), device_desc.trim())
        } else if !friendly.trim().is_empty() {
            friendly.trim().to_string()
        } else if !device_desc.trim().is_empty() {
            device_desc.trim().to_string()
        } else {
            id.clone()
        };

        let combined_low = format!("{} {}", friendly, device_desc).to_ascii_lowercase();
        let is_hdmi_or_dp = combined_low.contains("nvidia")
            || combined_low.contains("amd high definition")
            || combined_low.contains("hdmi")
            || combined_low.contains("displayport")
            || combined_low.contains("intel(r) display audio");

        let enhancements_disabled = ep_key
            .open_subkey("FxProperties")
            .ok()
            .and_then(|fx| fx.get_value::<u32, _>(FX_DISABLE_ENHANCEMENTS).ok())
            .map(|v| v != 0);

        endpoints.push(AudioEndpointInfo {
            id,
            name,
            device_desc: device_desc.trim().to_string(),
            state: state.to_string(),
            is_hdmi_or_dp,
            enhancements_disabled,
        });
    }

    endpoints.sort_by(|a, b| {
        let a_active = a.state == "active";
        let b_active = b.state == "active";
        b_active
            .cmp(&a_active)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    endpoints
}

pub fn set_audio_enhancements_disabled(
    endpoint_id: &str,
    disable: bool,
    dry_run: bool,
) -> Result<String, String> {
    if !is_valid_endpoint_guid(endpoint_id) {
        return Err("Invalid audio endpoint GUID format.".into());
    }
    let ep_path = format!(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\{}",
        endpoint_id
    );
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let ep_key = hklm
        .open_subkey(&ep_path)
        .map_err(|_| format!("Audio endpoint '{}' was not found.", endpoint_id))?;

    if dry_run {
        return Ok(format!(
            "[DRY-RUN] Would set audio enhancements disabled={} on endpoint {}",
            disable, endpoint_id
        ));
    }

    let fx_path = format!(r"{}\FxProperties", ep_path);
    let fx_key = match ep_key.open_subkey_with_flags("FxProperties", KEY_WRITE) {
        Ok(k) => k,
        Err(_) => hklm.create_subkey(&fx_path).map(|(k, _)| k).map_err(|e| {
            format!(
                "Cannot write FxProperties for endpoint {} (Run as Administrator or endpoint ACL is owned by SYSTEM/TrustedInstaller): {}",
                endpoint_id, e
            )
        })?,
    };

    let val: u32 = if disable { 1 } else { 0 };
    fx_key
        .set_value(FX_DISABLE_ENHANCEMENTS, &val)
        .map_err(|e| format!("Failed updating audio enhancement property: {}", e))?;

    Ok(format!(
        "Updated audio enhancements disabled={} on endpoint {}",
        disable, endpoint_id
    ))
}

pub fn probe_display_and_audio() -> DisplayAudioReport {
    DisplayAudioReport {
        displays: probe_displays(),
        audio_endpoints: probe_audio_endpoints(),
    }
}
