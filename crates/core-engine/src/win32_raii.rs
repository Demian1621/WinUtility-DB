use std::ffi::CStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, FreeLibrary, GetLastError, HANDLE, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows::Win32::System::Services::{CloseServiceHandle, SC_HANDLE};

/// Restricts default DLL search order to `%SystemRoot%\System32` (blocks CWD DLL hijacking).
pub fn harden_dll_search_order() -> bool {
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32).is_ok() }
}

/// RAII wrapper around Win32 `HANDLE`. Automatically closes on `Drop`.
pub struct SafeHandle(pub HANDLE);

impl SafeHandle {
    pub fn as_raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for SafeHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// RAII wrapper around Win32 `SC_HANDLE`. Automatically closes on `Drop`.
pub struct SafeScHandle(pub SC_HANDLE);

impl SafeScHandle {
    pub fn as_raw(&self) -> SC_HANDLE {
        self.0
    }
}

impl Drop for SafeScHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseServiceHandle(self.0);
            }
        }
    }
}

/// RAII wrapper around a dynamically loaded Win32 DLL (`HMODULE`) restricted to System32.
pub struct SafeLibrary(HMODULE);

impl SafeLibrary {
    pub fn load_system32(dll_name: &str) -> Result<Self, String> {
        let wide: Vec<u16> = std::ffi::OsStr::new(dll_name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let hmod = unsafe { LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|e| format!("LoadLibraryExW('{}') failed: {}", dll_name, e))?;
        Ok(Self(hmod))
    }

    /// Resolves an exported symbol pointer from this System32 library.
    ///
    /// # Safety
    /// Caller must ensure `proc_name` matches the exact ABI and signature when transmuting the returned pointer.
    pub unsafe fn get_proc_raw(&self, proc_name: &CStr) -> Option<unsafe extern "system" fn() -> isize> {
        unsafe { GetProcAddress(self.0, PCSTR(proc_name.as_ptr() as *const u8)) }
    }
}

impl Drop for SafeLibrary {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = FreeLibrary(self.0);
            }
        }
    }
}

#[repr(C, packed(1))]
struct RestorePointInfoW {
    dw_event_type: u32,
    dw_restore_pt_type: u32,
    ll_sequence_number: i64,
    sz_description: [u16; 256],
}

#[repr(C, packed(1))]
struct StateMgrStatus {
    n_status: u32,
    ll_sequence_number: i64,
}

type SrSetRestorePointWFn =
    unsafe extern "system" fn(*const RestorePointInfoW, *mut StateMgrStatus) -> i32;

const BEGIN_SYSTEM_CHANGE: u32 = 100;
const END_SYSTEM_CHANGE: u32 = 101;
const MODIFY_SETTINGS: u32 = 12;

struct ComApartmentGuard {
    should_uninit: bool,
    co_uninit: Option<unsafe extern "system" fn()>,
    _ole32: Option<SafeLibrary>,
}

impl ComApartmentGuard {
    fn init_multithreaded() -> Self {
        type CoInitExFn = unsafe extern "system" fn(*const std::ffi::c_void, u32) -> i32;
        type CoUninitFn = unsafe extern "system" fn();
        let Ok(ole32) = SafeLibrary::load_system32("ole32.dll") else {
            return Self {
                should_uninit: false,
                co_uninit: None,
                _ole32: None,
            };
        };
        let Some(init_raw) = (unsafe { ole32.get_proc_raw(c"CoInitializeEx") }) else {
            return Self {
                should_uninit: false,
                co_uninit: None,
                _ole32: Some(ole32),
            };
        };
        let co_uninit = unsafe { ole32.get_proc_raw(c"CoUninitialize") }
            .map(|p| unsafe { std::mem::transmute::<_, CoUninitFn>(p) });
        let co_init: CoInitExFn = unsafe { std::mem::transmute(init_raw) };
        // COINIT_MULTITHREADED = 0x0; returns S_OK (0) or S_FALSE (1) if COM must be uninitialized
        let hr = unsafe { co_init(std::ptr::null(), 0) };
        Self {
            should_uninit: (hr == 0 || hr == 1) && co_uninit.is_some(),
            co_uninit,
            _ole32: Some(ole32),
        }
    }
}

impl Drop for ComApartmentGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            if let Some(uninit) = self.co_uninit {
                unsafe { uninit() };
            }
        }
    }
}

/// Creates and commits a Windows System Restore Point natively via `srclient.dll` (`SRSetRestorePointW`),
/// avoiding PowerShell spawning. Requires Administrator privileges and System Protection enabled.
pub fn create_restore_point_native(description: &str) -> Result<i64, String> {
    let _com_guard = ComApartmentGuard::init_multithreaded();
    let srclient = SafeLibrary::load_system32("srclient.dll")?;
    let proc_ptr = unsafe { srclient.get_proc_raw(c"SRSetRestorePointW") }
        .ok_or_else(|| "SRSetRestorePointW export not found in srclient.dll".to_string())?;
    let sr_set_restore_point: SrSetRestorePointWFn = unsafe { std::mem::transmute(proc_ptr) };

    let mut desc_buf = [0u16; 256];
    for (idx, unit) in description.encode_utf16().take(255).enumerate() {
        desc_buf[idx] = unit;
    }

    let begin_info = RestorePointInfoW {
        dw_event_type: BEGIN_SYSTEM_CHANGE,
        dw_restore_pt_type: MODIFY_SETTINGS,
        ll_sequence_number: 0,
        sz_description: desc_buf,
    };
    let mut status = StateMgrStatus {
        n_status: 0,
        ll_sequence_number: 0,
    };

    let ok = unsafe { sr_set_restore_point(&begin_info, &mut status) };
    let status_code = status.n_status;
    let seq = status.ll_sequence_number;

    if ok == 0 || status_code != 0 {
        let win_err = unsafe { GetLastError().0 };
        return Err(format!(
            "SRSetRestorePointW begin failed (status={}, win32={}) — ensure WinUtility DB is Administrator and System Protection is enabled",
            status_code, win_err
        ));
    }

    if seq == 0 {
        return Err(
            "Windows System Restore skipped creation due to 24-hour frequency throttle (SystemRestorePointCreationFrequency)"
                .to_string(),
        );
    }

    let end_info = RestorePointInfoW {
        dw_event_type: END_SYSTEM_CHANGE,
        dw_restore_pt_type: MODIFY_SETTINGS,
        ll_sequence_number: seq,
        sz_description: [0u16; 256],
    };
    let mut end_status = StateMgrStatus {
        n_status: 0,
        ll_sequence_number: 0,
    };
    let end_ok = unsafe { sr_set_restore_point(&end_info, &mut end_status) };
    let end_code = end_status.n_status;
    if end_ok == 0 || end_code != 0 {
        let win_err = unsafe { GetLastError().0 };
        return Err(format!(
            "SRSetRestorePointW commit failed (status={}, win32={})",
            end_code, win_err
        ));
    }

    Ok(seq)
}
