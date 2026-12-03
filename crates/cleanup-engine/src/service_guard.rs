use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub trait ServiceControlBackend: Send + Sync {
    fn is_running(&self, service_name: &str) -> Result<bool, String>;
    fn stop(&self, service_name: &str) -> Result<(), String>;
    fn start(&self, service_name: &str) -> Result<(), String>;
}

pub struct WindowsServiceControlBackend;

impl ServiceControlBackend for WindowsServiceControlBackend {
    fn is_running(&self, service_name: &str) -> Result<bool, String> {
        let out = Command::new("sc.exe")
            .args(["query", service_name])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).to_ascii_uppercase();
        Ok(text.contains("RUNNING") || text.contains(": 4 "))
    }

    fn stop(&self, service_name: &str) -> Result<(), String> {
        let out = Command::new("sc.exe")
            .args(["stop", service_name])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            let msg = format!(
                "{} {}",
                String::from_utf8_lossy(&out.stdout).trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            );
            // 1062 = service not started, treat cleanly
            if !msg.contains("1062") {
                return Err(format!("sc stop {} failed: {}", service_name, msg));
            }
        }
        for _ in 0..12 {
            if !self.is_running(service_name).unwrap_or(false) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        Ok(())
    }

    fn start(&self, service_name: &str) -> Result<(), String> {
        let out = Command::new("sc.exe")
            .args(["start", service_name])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            let msg = format!(
                "{} {}",
                String::from_utf8_lossy(&out.stdout).trim(),
                String::from_utf8_lossy(&out.stderr).trim()
            );
            // 1056 = instance already running
            if !msg.contains("1056") {
                return Err(format!("sc start {} failed: {}", service_name, msg));
            }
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
        let mut stopped = Vec::new();
        if !dry_run {
            for svc in service_names {
                if backend.is_running(svc).unwrap_or(false) {
                    backend.stop(svc)?;
                    stopped.push(svc.clone());
                }
            }
        }
        Ok(Self {
            backend,
            stopped_services: stopped,
        })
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
