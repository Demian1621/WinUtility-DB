use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveTelemetrySnapshot {
    pub cpu_usage_percent: f32,
    pub ram_used_gb: f64,
    pub ram_total_gb: f64,
    pub ram_usage_percent: f32,
    pub uptime_secs: u64,
    pub process_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_mb: f64,
    pub exe_path: Option<String>,
    pub is_critical: bool,
}

const CRITICAL_PROCESSES: &[&str] = &[
    "system",
    "system idle process",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "winlogon.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "memory compression",
    "msmpeng.exe",
    "securityhealthservice.exe",
    "nissrv.exe",
    "sihost.exe",
    "ctfmon.exe",
    "taskmgr.exe",
    "winutility-db.exe",
];

pub fn is_critical_process_name(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    CRITICAL_PROCESSES.iter().any(|c| *c == low)
}

pub struct LiveTelemetryCollector {
    sys: Option<System>,
}

impl Default for LiveTelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveTelemetryCollector {
    pub fn new() -> Self {
        let sys = System::new().ok().map(|mut s| {
            s.refresh_cpu_usage();
            s.refresh_memory();
            s.refresh_processes(ProcessesToUpdate::All, true);
            s
        });
        Self { sys }
    }

    pub fn sample(&mut self) -> LiveTelemetrySnapshot {
        if self.sys.is_none() {
            self.sys = System::new().ok().map(|mut s| {
                s.refresh_cpu_usage();
                s.refresh_memory();
                s
            });
        }
        let Some(sys) = self.sys.as_mut() else {
            return LiveTelemetrySnapshot {
                cpu_usage_percent: 0.0,
                ram_used_gb: 0.0,
                ram_total_gb: 0.0,
                ram_usage_percent: 0.0,
                uptime_secs: System::uptime().unwrap_or(0),
                process_count: 0,
            };
        };

        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes(ProcessesToUpdate::All, false);

        let total_bytes = sys.total_memory();
        let used_bytes = sys.used_memory();
        let total_gb = (total_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
        let used_gb = (used_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
        let ram_pct = if total_bytes > 0 {
            ((used_bytes as f64 / total_bytes as f64) * 100.0) as f32
        } else {
            0.0
        };

        LiveTelemetrySnapshot {
            cpu_usage_percent: sys.global_cpu_usage().clamp(0.0, 100.0),
            ram_used_gb: (used_gb * 10.0).round() / 10.0,
            ram_total_gb: (total_gb * 10.0).round() / 10.0,
            ram_usage_percent: ram_pct.clamp(0.0, 100.0),
            uptime_secs: System::uptime().unwrap_or(0),
            process_count: sys.processes().len(),
        }
    }

    pub fn top_processes(&mut self, sort_by: &str, limit: usize) -> Vec<ProcessEntry> {
        if self.sys.is_none() {
            self.sys = System::new().ok().map(|mut s| {
                s.refresh_cpu_usage();
                s.refresh_processes(ProcessesToUpdate::All, true);
                s
            });
        }
        let Some(sys) = self.sys.as_mut() else {
            return Vec::new();
        };

        sys.refresh_cpu_usage();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let num_cpus = sys.cpus().len().max(1) as f32;

        let mut list: Vec<ProcessEntry> = sys
            .processes()
            .iter()
            .filter_map(|(pid, proc_info)| {
                let raw_pid = pid.as_u32();
                if raw_pid == 0 {
                    return None;
                }
                let name = proc_info.name().to_string_lossy().to_string();
                let norm_cpu = (proc_info.cpu_usage() / num_cpus).clamp(0.0, 100.0);
                let mem_mb = (proc_info.memory() as f64 / 1_048_576.0 * 10.0).round() / 10.0;
                let exe_path = proc_info.exe().map(|p| p.display().to_string());
                let is_critical = raw_pid == 4
                    || raw_pid == std::process::id()
                    || is_critical_process_name(&name);
                Some(ProcessEntry {
                    pid: raw_pid,
                    name,
                    cpu_percent: (norm_cpu * 10.0).round() / 10.0,
                    memory_mb: mem_mb,
                    exe_path,
                    is_critical,
                })
            })
            .collect();

        if sort_by.eq_ignore_ascii_case("cpu") {
            list.sort_by(|a, b| {
                b.cpu_percent
                    .total_cmp(&a.cpu_percent)
                    .then_with(|| b.memory_mb.total_cmp(&a.memory_mb))
            });
        } else {
            list.sort_by(|a, b| {
                b.memory_mb
                    .total_cmp(&a.memory_mb)
                    .then_with(|| b.cpu_percent.total_cmp(&a.cpu_percent))
            });
        }

        list.truncate(limit.clamp(1, 50));
        list
    }
}

pub fn terminate_process_safe(pid: u32, dry_run: bool) -> Result<String, String> {
    if pid == 0 || pid == 4 || pid == std::process::id() {
        return Err("Protected system or host process cannot be terminated.".into());
    }
    let mut sys = System::new().map_err(|e| format!("Failed initializing process table: {}", e))?;
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let target_pid = Pid::from_u32(pid);
    let proc_ref = sys
        .process(target_pid)
        .ok_or_else(|| format!("Process PID {} is no longer running.", pid))?;
    let proc_name = proc_ref.name().to_string_lossy().to_string();
    if is_critical_process_name(&proc_name) {
        return Err(format!(
            "Critical Windows process '{}' (PID {}) cannot be terminated.",
            proc_name, pid
        ));
    }

    if dry_run {
        return Ok(format!(
            "[DRY-RUN] Would terminate process '{}' (PID {})",
            proc_name, pid
        ));
    }

    if proc_ref.kill() {
        Ok(format!("Terminated process '{}' (PID {})", proc_name, pid))
    } else {
        Err(format!(
            "Failed to terminate '{}' (PID {}) — elevated privileges or anti-cheat protection may block termination.",
            proc_name, pid
        ))
    }
}
