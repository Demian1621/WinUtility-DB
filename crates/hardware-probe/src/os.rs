use serde::{Deserialize, Serialize};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsFamily {
    Windows10,
    Windows11,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OsInfo {
    pub family: OsFamily,
    pub product_name: String,
    pub display_version: String,
    pub edition_id: String,
    pub major: u32,
    pub minor: u32,
    pub build: u32,
    pub ubr: u32,
    pub is_ltsc: bool,
    pub start_menu_legacy_removed: bool,
}

#[repr(C)]
#[allow(non_snake_case)]
struct OsVersionInfoExW {
    dwOSVersionInfoSize: u32,
    dwMajorVersion: u32,
    dwMinorVersion: u32,
    dwBuildNumber: u32,
    dwPlatformId: u32,
    szCSDVersion: [u16; 128],
    wServicePackMajor: u16,
    wServicePackMinor: u16,
    wSuiteMask: u16,
    wProductType: u8,
    wReserved: u8,
}

type RtlGetVersionFn = unsafe extern "system" fn(*mut OsVersionInfoExW) -> i32;

fn query_rtl_get_version() -> Option<(u32, u32, u32)> {
    use windows::core::PCSTR;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

    unsafe {
        let module = GetModuleHandleA(PCSTR(c"ntdll.dll".as_ptr() as *const u8)).ok()?;
        let proc_addr = GetProcAddress(module, PCSTR(c"RtlGetVersion".as_ptr() as *const u8))?;
        let rtl_get_version: RtlGetVersionFn = std::mem::transmute(proc_addr);

        let mut info = std::mem::zeroed::<OsVersionInfoExW>();
        info.dwOSVersionInfoSize = std::mem::size_of::<OsVersionInfoExW>() as u32;
        let status = rtl_get_version(&mut info);
        if status == 0 {
            Some((info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber))
        } else {
            None
        }
    }
}

pub fn classify_os_family(major: u32, build: u32) -> OsFamily {
    if major == 10 && build >= 22000 {
        OsFamily::Windows11
    } else if major == 10 && build > 0 {
        OsFamily::Windows10
    } else {
        OsFamily::Unknown
    }
}

pub fn detect_is_ltsc(product_name: &str, edition_id: &str) -> bool {
    let p = product_name.to_ascii_uppercase();
    let e = edition_id.to_ascii_uppercase();
    p.contains("LTSC") || p.contains("LTSB") || e.contains("ENTERPRISES") || e.contains("LTSC")
}

pub fn probe_os() -> OsInfo {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let cv = hklm
        .open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
        .ok();

    let product_name: String = cv
        .as_ref()
        .and_then(|k| k.get_value("ProductName").ok())
        .unwrap_or_else(|| "Windows".to_string());
    let display_version: String = cv
        .as_ref()
        .and_then(|k| k.get_value("DisplayVersion").ok())
        .or_else(|| cv.as_ref().and_then(|k| k.get_value("ReleaseId").ok()))
        .unwrap_or_else(|| "Unknown".to_string());
    let edition_id: String = cv
        .as_ref()
        .and_then(|k| k.get_value("EditionID").ok())
        .unwrap_or_else(|| "Unknown".to_string());
    let ubr: u32 = cv
        .as_ref()
        .and_then(|k| k.get_value("UBR").ok())
        .unwrap_or(0);
    let reg_build: u32 = cv
        .as_ref()
        .and_then(|k| k.get_value::<String, _>("CurrentBuild").ok())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(0);

    let (major, minor, build) = query_rtl_get_version().unwrap_or((10, 0, reg_build));
    let family = classify_os_family(major, build);
    let is_ltsc = detect_is_ltsc(&product_name, &edition_id);

    // Microsoft removed legacy Start Menu layout support around Windows 11 May 2026 KB5089573 (26100/26200+ late builds)
    let start_menu_legacy_removed = family == OsFamily::Windows11 && build >= 26200;

    // Note: Windows 11 still reports "Windows 10" in Registry ProductName on some systems.
    let normalized_product = if family == OsFamily::Windows11 && product_name.starts_with("Windows 10") {
        product_name.replacen("Windows 10", "Windows 11", 1)
    } else {
        product_name
    };

    OsInfo {
        family,
        product_name: normalized_product,
        display_version,
        edition_id,
        major,
        minor,
        build,
        ubr,
        is_ltsc,
        start_menu_legacy_removed,
    }
}
