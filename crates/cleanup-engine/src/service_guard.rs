use windows::core::HSTRING;
use windows::Win32::Foundation::{ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_NOT_ACTIVE};
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    StartServiceW, SC_HANDLE, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED,
};

struct SafeScHandle(SC_HANDLE);

impl Drop for SafeScHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseServiceHandle(self.0);
            }
        }
    }
}

pub trait ServiceControlBackend: Send + Sync {
    fn is_running(&self, service_name: &str) -> Result<bool, String>;
    fn stop(&self, service_name: &str) -> Result<(), String>;
    fn start(&self, service_name: &str) -> Result<(), String>;
}

pub struct WindowsServiceControlBackend;

impl WindowsServiceControlBackend {
    fn open_service(service_name: &str, access: u32) -> Result<(SafeScHandle, SafeScHandle), String> {
        unsafe {
            let scm = SafeScHandle(
                OpenSCManagerW(None, None, SC_MANAGER_CONNECT)
                    .map_err(|e| format!("OpenSCManagerW failed: {}", e))?,
            );
            let name_w = HSTRING::from(service_name);
            let svc = SafeScHandle(
                OpenServiceW(scm.0, &name_w, access)
                    .map_err(|e| format!("OpenServiceW({}) failed: {}", service_name, e))?,
            );
            Ok((scm, svc))
        }
    }
}

impl ServiceControlBackend for WindowsServiceControlBackend {
    fn is_running(&self, service_name: &str) -> Result<bool, String> {
        let (_scm, svc) = Self::open_service(service_name, SERVICE_QUERY_STATUS)?;
        let mut status = SERVICE_STATUS::default();
        unsafe {
            QueryServiceStatus(svc.0, &mut status)
                .map_err(|e| format!("QueryServiceStatus({}) failed: {}", service_name, e))?;
        }
        Ok(status.dwCurrentState == SERVICE_RUNNING)
    }

    fn stop(&self, service_name: &str) -> Result<(), String> {
        let (_scm, svc) = Self::open_service(service_name, SERVICE_STOP | SERVICE_QUERY_STATUS)?;
        let mut status = SERVICE_STATUS::default();
        let res = unsafe { ControlService(svc.0, SERVICE_CONTROL_STOP, &mut status) };
        if let Err(err) = res {
            if err.code() == ERROR_SERVICE_NOT_ACTIVE.to_hresult() {
                return Ok(());
            }
            return Err(format!("ControlService STOP({}) failed: {}", service_name, err));
        }

        // Wait explicitly for SERVICE_STOPPED (never exit early on STOP_PENDING)
        for _ in 0..67 {
            let mut cur = SERVICE_STATUS::default();
            unsafe {
                QueryServiceStatus(svc.0, &mut cur)
                    .map_err(|e| format!("QueryServiceStatus({}) failed: {}", service_name, e))?;
            }
            if cur.dwCurrentState == SERVICE_STOPPED {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        Err(format!(
            "Timed out waiting for service '{}' to reach SERVICE_STOPPED",
            service_name
        ))
    }

    fn start(&self, service_name: &str) -> Result<(), String> {
        let (_scm, svc) = Self::open_service(service_name, SERVICE_START)?;
        let res = unsafe { StartServiceW(svc.0, None) };
        if let Err(err) = res {
            if err.code() == ERROR_SERVICE_ALREADY_RUNNING.to_hresult() {
                return Ok(());
            }
            return Err(format!("StartServiceW({}) failed: {}", service_name, err));
        }
        Ok(())
    }
}

/// RAII Guard: temporarily stops running Windows services during cache cleanup and
/// guarantees via `Drop` that every stopped service returns to running state even on error/panic.
pub struct ServiceRestoreGuard<'a, B: ServiceControlBackend + ?Sized> {
    backend: &'a B,
    stopped_services: Vec<String>,
}

impl<'a, B: ServiceControlBackend + ?Sized> ServiceRestoreGuard<'a, B> {
    pub fn acquire(backend: &'a B, service_names: &[String], dry_run: bool) -> Result<Self, String> {
        let mut guard = Self {
            backend,
            stopped_services: Vec::new(),
        };
        if !dry_run {
            for svc in service_names {
                if backend.is_running(svc).unwrap_or(false) {
                    backend.stop(svc)?;
                    guard.stopped_services.push(svc.clone());
                }
            }
        }
        Ok(guard)
    }

    pub fn stopped_services(&self) -> &[String] {
        &self.stopped_services
    }
}

impl<B: ServiceControlBackend + ?Sized> Drop for ServiceRestoreGuard<'_, B> {
    fn drop(&mut self) {
        for svc in self.stopped_services.iter().rev() {
            if let Err(err) = self.backend.start(svc) {
                tracing::warn!("ServiceRestoreGuard failed to restart '{}': {}", svc, err);
            }
        }
    }
}
