use serde::{Deserialize, Serialize};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityInfo {
    pub is_elevated: bool,
    pub vbs_enabled: bool,
    pub hvci_enabled: bool,
    pub vanguard_detected: bool,
    pub faceit_detected: bool,
    pub bitlocker_policy_detected: bool,
}

fn check_process_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    struct OwnedHandle(HANDLE);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    unsafe {
        let mut raw_token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw_token).is_err() {
            return false;
        }
        let token = OwnedHandle(raw_token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token.0,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        ok && elevation.TokenIsElevated != 0
    }
}

fn service_key_exists(hklm: &RegKey, name: &str) -> bool {
    hklm.open_subkey(format!("SYSTEM\\CurrentControlSet\\Services\\{}", name))
        .is_ok()
}

pub fn probe_security() -> SecurityInfo {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);

    let vbs_enabled = hklm
        .open_subkey("SYSTEM\\CurrentControlSet\\Control\\DeviceGuard")
        .and_then(|k| k.get_value::<u32, _>("EnableVirtualizationBasedSecurity"))
        .map(|v| v != 0)
        .unwrap_or(false);

    let hvci_enabled = hklm
        .open_subkey("SYSTEM\\CurrentControlSet\\Control\\DeviceGuard\\Scenarios\\HypervisorEnforcedCodeIntegrity")
        .and_then(|k| k.get_value::<u32, _>("Enabled"))
        .map(|v| v != 0)
        .unwrap_or(false);

    let vanguard_detected = service_key_exists(&hklm, "vgk") || service_key_exists(&hklm, "vgc");
    let faceit_detected =
        service_key_exists(&hklm, "FACEIT") || service_key_exists(&hklm, "FACEITService");

    let bitlocker_policy_detected = hklm
        .open_subkey("SOFTWARE\\Policies\\Microsoft\\FVE")
        .is_ok();

    SecurityInfo {
        is_elevated: check_process_elevated(),
        vbs_enabled,
        hvci_enabled,
        vanguard_detected,
        faceit_detected,
        bitlocker_policy_detected,
    }
}
