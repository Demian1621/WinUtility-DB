use crate::manifest::{RegistryHive, RegistryValueType, ServiceStartup};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use thiserror::Error;
use winreg::enums::{
    RegType, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD,
    REG_DWORD_BIG_ENDIAN, REG_EXPAND_SZ, REG_FULL_RESOURCE_DESCRIPTOR, REG_LINK, REG_MULTI_SZ,
    REG_NONE, REG_QWORD, REG_RESOURCE_LIST, REG_RESOURCE_REQUIREMENTS_LIST, REG_SZ,
};
use winreg::{RegKey, RegValue};

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("Registry error on {0}: {1}")]
    Registry(String, String),
    #[error("Service Control Manager error on {0}: {1}")]
    Service(String, String),
    #[error("Command execution error: {0}")]
    Command(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum StoredRegistryValue {
    Dword(u32),
    Qword(u64),
    Sz(String),
    ExpandSz(String),
    Raw { vtype: u32, bytes: Vec<u8> },
}

fn reg_type_to_u32(rt: &RegType) -> u32 {
    match rt {
        REG_NONE => 0,
        REG_SZ => 1,
        REG_EXPAND_SZ => 2,
        REG_BINARY => 3,
        REG_DWORD => 4,
        REG_DWORD_BIG_ENDIAN => 5,
        REG_LINK => 6,
        REG_MULTI_SZ => 7,
        REG_RESOURCE_LIST => 8,
        REG_FULL_RESOURCE_DESCRIPTOR => 9,
        REG_RESOURCE_REQUIREMENTS_LIST => 10,
        REG_QWORD => 11,
    }
}

fn u32_to_reg_type(vtype: u32) -> Result<RegType, BackendError> {
    match vtype {
        0 => Ok(REG_NONE),
        1 => Ok(REG_SZ),
        2 => Ok(REG_EXPAND_SZ),
        3 => Ok(REG_BINARY),
        4 => Ok(REG_DWORD),
        5 => Ok(REG_DWORD_BIG_ENDIAN),
        6 => Ok(REG_LINK),
        7 => Ok(REG_MULTI_SZ),
        8 => Ok(REG_RESOURCE_LIST),
        9 => Ok(REG_FULL_RESOURCE_DESCRIPTOR),
        10 => Ok(REG_RESOURCE_REQUIREMENTS_LIST),
        11 => Ok(REG_QWORD),
        other => Err(BackendError::Registry(
            "reg_type".into(),
            format!("Unsupported raw Win32 registry value type: {}", other),
        )),
    }
}

impl StoredRegistryValue {
    pub fn from_json(value_type: RegistryValueType, val: &serde_json::Value) -> Result<Self, BackendError> {
        match value_type {
            RegistryValueType::Dword => val
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .map(StoredRegistryValue::Dword)
                .ok_or_else(|| {
                    BackendError::Registry("json".into(), "Expected DWORD u32 integer".into())
                }),
            RegistryValueType::Qword => val
                .as_u64()
                .map(StoredRegistryValue::Qword)
                .ok_or_else(|| BackendError::Registry("json".into(), "Expected QWORD integer".into())),
            RegistryValueType::Sz => val
                .as_str()
                .map(|s| StoredRegistryValue::Sz(s.to_string()))
                .ok_or_else(|| BackendError::Registry("json".into(), "Expected SZ string".into())),
            RegistryValueType::ExpandSz => val
                .as_str()
                .map(|s| StoredRegistryValue::ExpandSz(s.to_string()))
                .ok_or_else(|| BackendError::Registry("json".into(), "Expected EXPAND_SZ string".into())),
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        match self {
            StoredRegistryValue::Dword(v) => Some(*v),
            _ => None,
        }
    }
}

pub trait RegistryBackend: Send + Sync {
    fn read_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
    ) -> Result<Option<StoredRegistryValue>, BackendError>;

    fn write_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
        value: &StoredRegistryValue,
    ) -> Result<(), BackendError>;

    fn delete_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
    ) -> Result<(), BackendError>;

    fn find_gpu_class_subkeys(&self, vendor_match: &str) -> Result<Vec<String>, BackendError>;
}

pub trait ServiceBackend: Send + Sync {
    fn get_startup(&self, service_name: &str) -> Result<Option<ServiceStartup>, BackendError>;
    fn set_startup(&self, service_name: &str, startup: ServiceStartup) -> Result<(), BackendError>;
}

pub trait CommandBackend: Send + Sync {
    fn run(&self, program: &str, args: &[&str]) -> Result<String, BackendError>;
}

pub struct WindowsRegistryBackend;

impl WindowsRegistryBackend {
    fn root_key(hive: RegistryHive) -> RegKey {
        match hive {
            RegistryHive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
            RegistryHive::Hkcu => RegKey::predef(HKEY_CURRENT_USER),
        }
    }
}

fn encode_utf16_sz(s: &str) -> Vec<u8> {
    let mut wide: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes: Vec<u8> = wide.drain(..).flat_map(|w| w.to_le_bytes()).collect();
    bytes
}

fn decode_utf16_sz(bytes: &[u8]) -> String {
    let words: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let end = words.iter().position(|&c| c == 0).unwrap_or(words.len());
    String::from_utf16_lossy(&words[..end])
}

impl RegistryBackend for WindowsRegistryBackend {
    fn read_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
    ) -> Result<Option<StoredRegistryValue>, BackendError> {
        let root = Self::root_key(hive);
        let key = match root.open_subkey_with_flags(path, KEY_READ) {
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(BackendError::Registry(path.to_string(), e.to_string())),
        };

        let raw = match key.get_raw_value(value_name) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(BackendError::Registry(path.to_string(), e.to_string())),
        };

        match raw.vtype {
            REG_DWORD if raw.bytes.len() >= 4 => {
                let v = u32::from_le_bytes([raw.bytes[0], raw.bytes[1], raw.bytes[2], raw.bytes[3]]);
                Ok(Some(StoredRegistryValue::Dword(v)))
            }
            REG_QWORD if raw.bytes.len() >= 8 => {
                let v = u64::from_le_bytes([
                    raw.bytes[0],
                    raw.bytes[1],
                    raw.bytes[2],
                    raw.bytes[3],
                    raw.bytes[4],
                    raw.bytes[5],
                    raw.bytes[6],
                    raw.bytes[7],
                ]);
                Ok(Some(StoredRegistryValue::Qword(v)))
            }
            REG_SZ => Ok(Some(StoredRegistryValue::Sz(decode_utf16_sz(&raw.bytes)))),
            REG_EXPAND_SZ => Ok(Some(StoredRegistryValue::ExpandSz(decode_utf16_sz(&raw.bytes)))),
            other => Ok(Some(StoredRegistryValue::Raw {
                vtype: reg_type_to_u32(&other),
                bytes: raw.bytes.into_owned(),
            })),
        }
    }

    fn write_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
        value: &StoredRegistryValue,
    ) -> Result<(), BackendError> {
        let root = Self::root_key(hive);
        let (key, _) = root
            .create_subkey_with_flags(path, KEY_WRITE | KEY_READ)
            .map_err(|e| BackendError::Registry(path.to_string(), e.to_string()))?;

        let reg_val = match value {
            StoredRegistryValue::Dword(v) => RegValue {
                bytes: v.to_le_bytes().to_vec().into(),
                vtype: REG_DWORD,
            },
            StoredRegistryValue::Qword(v) => RegValue {
                bytes: v.to_le_bytes().to_vec().into(),
                vtype: REG_QWORD,
            },
            StoredRegistryValue::Sz(s) => RegValue {
                bytes: encode_utf16_sz(s).into(),
                vtype: REG_SZ,
            },
            StoredRegistryValue::ExpandSz(s) => RegValue {
                bytes: encode_utf16_sz(s).into(),
                vtype: REG_EXPAND_SZ,
            },
            StoredRegistryValue::Raw { vtype, bytes } => RegValue {
                bytes: bytes.clone().into(),
                vtype: u32_to_reg_type(*vtype)?,
            },
        };

        key.set_raw_value(value_name, &reg_val)
            .map_err(|e| BackendError::Registry(format!("{}\\{}", path, value_name), e.to_string()))
    }

    fn delete_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
    ) -> Result<(), BackendError> {
        let root = Self::root_key(hive);
        let key = match root.open_subkey_with_flags(path, KEY_WRITE) {
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(BackendError::Registry(path.to_string(), e.to_string())),
        };
        match key.delete_value(value_name) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(BackendError::Registry(format!("{}\\{}", path, value_name), e.to_string())),
        }
    }

    fn find_gpu_class_subkeys(&self, vendor_match: &str) -> Result<Vec<String>, BackendError> {
        let base = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let class_key = match hklm.open_subkey_with_flags(base, KEY_READ) {
            Ok(k) => k,
            Err(_) => return Ok(Vec::new()),
        };

        let target = vendor_match.to_ascii_uppercase();
        let mut matches = Vec::new();
        for name in class_key.enum_keys().flatten() {
            if let Ok(sub) = class_key.open_subkey_with_flags(&name, KEY_READ) {
                let provider: String = sub.get_value("ProviderName").unwrap_or_default();
                let desc: String = sub.get_value("DriverDesc").unwrap_or_default();
                let p_up = provider.to_ascii_uppercase();
                let d_up = desc.to_ascii_uppercase();
                let is_match = match target.as_str() {
                    "AMD" => {
                        p_up.contains("AMD")
                            || p_up.contains("ATI")
                            || p_up.contains("ADVANCED MICRO DEVICES")
                            || d_up.contains("RADEON")
                            || d_up.contains("AMD")
                    }
                    "NVIDIA" => p_up.contains("NVIDIA") || d_up.contains("NVIDIA"),
                    "INTEL" => p_up.contains("INTEL") || d_up.contains("INTEL"),
                    other => p_up.contains(other) || d_up.contains(other),
                };
                if is_match {
                    matches.push(format!("{}\\{}", base, name));
                }
            }
        }
        Ok(matches)
    }
}

pub struct WindowsServiceBackend;

impl ServiceBackend for WindowsServiceBackend {
    fn get_startup(&self, service_name: &str) -> Result<Option<ServiceStartup>, BackendError> {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let path = format!("SYSTEM\\CurrentControlSet\\Services\\{}", service_name);
        let key = match hklm.open_subkey_with_flags(&path, KEY_READ) {
            Ok(k) => k,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(BackendError::Service(service_name.to_string(), e.to_string())),
        };
        let start: u32 = match key.get_value("Start") {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };
        Ok(match start {
            2 => Some(ServiceStartup::Automatic),
            3 => Some(ServiceStartup::Manual),
            4 => Some(ServiceStartup::Disabled),
            _ => None,
        })
    }

    fn set_startup(&self, service_name: &str, startup: ServiceStartup) -> Result<(), BackendError> {
        use crate::win32_raii::SafeScHandle;
        use windows::core::HSTRING;
        use windows::Win32::System::Services::{
            ChangeServiceConfigW, ControlService, OpenSCManagerW, OpenServiceW, SC_MANAGER_CONNECT,
            SERVICE_AUTO_START, SERVICE_CHANGE_CONFIG, SERVICE_CONTROL_STOP, SERVICE_DEMAND_START,
            SERVICE_DISABLED, SERVICE_NO_CHANGE, SERVICE_START_TYPE, SERVICE_STATUS, SERVICE_STOP,
        };

        let start_type: SERVICE_START_TYPE = match startup {
            ServiceStartup::Automatic => SERVICE_AUTO_START,
            ServiceStartup::Manual => SERVICE_DEMAND_START,
            ServiceStartup::Disabled => SERVICE_DISABLED,
        };

        unsafe {
            let scm = SafeScHandle(
                OpenSCManagerW(None, None, SC_MANAGER_CONNECT)
                    .map_err(|e| BackendError::Service(service_name.to_string(), e.to_string()))?,
            );

            let svc_name = HSTRING::from(service_name);
            let svc = SafeScHandle(
                OpenServiceW(scm.as_raw(), &svc_name, SERVICE_CHANGE_CONFIG)
                    .map_err(|e| BackendError::Service(service_name.to_string(), e.to_string()))?,
            );

            ChangeServiceConfigW(
                svc.as_raw(),
                windows::Win32::System::Services::ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
                start_type,
                windows::Win32::System::Services::SERVICE_ERROR(SERVICE_NO_CHANGE),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .map_err(|e| BackendError::Service(service_name.to_string(), e.to_string()))?;

            // Best-effort immediate stop when disabling a service (some tweaks mark requires_reboot: false)
            if startup == ServiceStartup::Disabled {
                if let Ok(stop_handle) = OpenServiceW(scm.as_raw(), &svc_name, SERVICE_STOP) {
                    let stop_svc = SafeScHandle(stop_handle);
                    let mut st = SERVICE_STATUS::default();
                    let _ = ControlService(stop_svc.as_raw(), SERVICE_CONTROL_STOP, &mut st);
                }
            }
            Ok(())
        }
    }
}

pub struct WindowsCommandBackend;

impl CommandBackend for WindowsCommandBackend {
    fn run(&self, program: &str, args: &[&str]) -> Result<String, BackendError> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let out = std::process::Command::new(program)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| BackendError::Command(e.to_string()))?;
        if !out.status.success() {
            let combined = format!(
                "{} {}",
                String::from_utf8_lossy(&out.stdout).trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            );
            return Err(BackendError::Command(combined.trim().to_string()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

#[derive(Default)]
pub struct InMemoryMockBackend {
    pub registry: Mutex<HashMap<(RegistryHive, String, String), StoredRegistryValue>>,
    pub gpu_subkeys: Mutex<HashMap<String, Vec<String>>>,
    pub services: Mutex<HashMap<String, ServiceStartup>>,
}

impl InMemoryMockBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn seed_reg(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
        value: StoredRegistryValue,
    ) {
        self.registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((hive, path.to_string(), value_name.to_string()), value);
    }

    pub fn seed_gpu_subkey(&self, vendor: &str, path: &str) {
        self.gpu_subkeys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(vendor.to_ascii_uppercase())
            .or_default()
            .push(path.to_string());
    }

    pub fn seed_service(&self, name: &str, startup: ServiceStartup) {
        self.services
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name.to_string(), startup);
    }
}

impl RegistryBackend for InMemoryMockBackend {
    fn read_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
    ) -> Result<Option<StoredRegistryValue>, BackendError> {
        Ok(self
            .registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(hive, path.to_string(), value_name.to_string()))
            .cloned())
    }

    fn write_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
        value: &StoredRegistryValue,
    ) -> Result<(), BackendError> {
        self.registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((hive, path.to_string(), value_name.to_string()), value.clone());
        Ok(())
    }

    fn delete_value(
        &self,
        hive: RegistryHive,
        path: &str,
        value_name: &str,
    ) -> Result<(), BackendError> {
        self.registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(hive, path.to_string(), value_name.to_string()));
        Ok(())
    }

    fn find_gpu_class_subkeys(&self, vendor_match: &str) -> Result<Vec<String>, BackendError> {
        Ok(self
            .gpu_subkeys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&vendor_match.to_ascii_uppercase())
            .cloned()
            .unwrap_or_default())
    }
}

impl ServiceBackend for InMemoryMockBackend {
    fn get_startup(&self, service_name: &str) -> Result<Option<ServiceStartup>, BackendError> {
        Ok(self
            .services
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(service_name)
            .cloned())
    }

    fn set_startup(&self, service_name: &str, startup: ServiceStartup) -> Result<(), BackendError> {
        self.services
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(service_name.to_string(), startup);
        Ok(())
    }
}
