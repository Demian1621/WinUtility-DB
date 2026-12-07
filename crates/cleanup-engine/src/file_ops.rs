use crate::guardrails::{
    check_child_path_fast, is_reparse_point, validate_cleanup_path, ProtectedPathError,
};
use chrono::{DateTime, Utc};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, SystemTime};
use sysinfo::System;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    MoveFileExW, SetFileAttributesW, FILE_ATTRIBUTE_NORMAL, MOVEFILE_DELAY_UNTIL_REBOOT,
};
use windows::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHFileOperationW, SHQueryRecycleBinW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION,
    FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    SHFILEOPSTRUCTW, SHQUERYRBINFO,
};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Debug, Default, Clone)]
pub struct CleanDirStats {
    pub bytes_freed: u64,
    pub files_deleted: usize,
    pub skipped_locked: usize,
    pub skipped_recent: usize,
    pub skipped_reparse: usize,
    pub scheduled_reboot: usize,
    pub errors: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileDeleteOutcome {
    Deleted,
    SkippedLocked,
    ScheduledReboot,
    Error,
}

fn to_wide_null(path: &Path) -> Vec<u16> {
    OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

const MAX_WALK_DEPTH: usize = 16;

fn is_meta_reparse(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

pub fn remove_file_3_tier(path: &Path, schedule_on_reboot: bool) -> FileDeleteOutcome {
    let err = match std::fs::remove_file(path) {
        Ok(()) => return FileDeleteOutcome::Deleted,
        Err(e) => {
            // Level 1: strip readonly and retry via Win32 SetFileAttributesW
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                let wide = to_wide_null(path);
                unsafe {
                    let _ = SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_NORMAL);
                }
                match std::fs::remove_file(path) {
                    Ok(()) => return FileDeleteOutcome::Deleted,
                    Err(e2) => e2,
                }
            } else {
                e
            }
        }
    };

    // Level 2 & 3: only schedule MoveFileExW on genuine sharing/lock violations (32/33),
    // never on ERROR_ACCESS_DENIED (5) so protected system files aren't queued blindly.
    let code = err.raw_os_error().unwrap_or(0);
    if matches!(code, 32 | 33) {
        if schedule_on_reboot {
            let wide = to_wide_null(path);
            let ok = unsafe {
                MoveFileExW(
                    PCWSTR(wide.as_ptr()),
                    PCWSTR::null(),
                    MOVEFILE_DELAY_UNTIL_REBOOT,
                )
                .is_ok()
            };
            if ok {
                return FileDeleteOutcome::ScheduledReboot;
            }
        }
        return FileDeleteOutcome::SkippedLocked;
    }
    if code == 5 {
        return FileDeleteOutcome::SkippedLocked;
    }
    FileDeleteOutcome::Error
}

fn is_older_than_hours(meta: &std::fs::Metadata, min_age_hours: u64) -> bool {
    if min_age_hours == 0 {
        return true;
    }
    let Ok(modified) = meta.modified() else {
        return false;
    };
    let Ok(elapsed) = SystemTime::now().duration_since(modified) else {
        return false;
    };
    elapsed >= Duration::from_secs(min_age_hours * 3600)
}

pub fn scan_directory_filtered(
    root: &Path,
    min_age_hours: u64,
    file_filter: Option<&dyn Fn(&Path) -> bool>,
) -> (u64, usize, Option<String>) {
    if validate_cleanup_path(root).is_err() || is_reparse_point(root) || !root.exists() {
        return (0, 0, None);
    }

    if root.is_file() {
        let Ok(meta) = std::fs::symlink_metadata(root) else {
            return (0, 0, None);
        };
        if !is_older_than_hours(&meta, min_age_hours) {
            return (0, 0, None);
        }
        let newest = meta
            .modified()
            .ok()
            .map(|t| DateTime::<Utc>::from(t).format("%Y-%m-%d %H:%M UTC").to_string());
        return (meta.len(), 1, newest);
    }

    let mut bytes = 0u64;
    let mut files = 0usize;
    let mut newest_time: Option<SystemTime> = None;

    fn walk(
        dir: &Path,
        depth: usize,
        min_age_hours: u64,
        file_filter: Option<&dyn Fn(&Path) -> bool>,
        bytes: &mut u64,
        files: &mut usize,
        newest_time: &mut Option<SystemTime>,
    ) {
        if depth > MAX_WALK_DEPTH {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if check_child_path_fast(&p).is_err() {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if is_meta_reparse(&meta) {
                continue;
            }
            if meta.is_dir() {
                walk(&p, depth + 1, min_age_hours, file_filter, bytes, files, newest_time);
            } else if meta.is_file() {
                if let Some(f) = file_filter {
                    if !f(&p) {
                        continue;
                    }
                }
                if let Ok(m) = meta.modified() {
                    if newest_time.map(|n| m > n).unwrap_or(true) {
                        *newest_time = Some(m);
                    }
                }
                if is_older_than_hours(&meta, min_age_hours) {
                    *bytes = bytes.saturating_add(meta.len());
                    *files += 1;
                }
            }
        }
    }

    walk(root, 0, min_age_hours, file_filter, &mut bytes, &mut files, &mut newest_time);
    let newest_str = newest_time
        .map(|t| DateTime::<Utc>::from(t).format("%Y-%m-%d %H:%M UTC").to_string());
    (bytes, files, newest_str)
}

/// Safely deletes contents inside `root` (or `root` itself only if `root` is a single file).
/// Never follows symlinks or NTFS junctions (reparse points), and validates every path.
pub fn clean_directory_contents(
    root: &Path,
    min_age_hours: u64,
    file_filter: Option<&dyn Fn(&Path) -> bool>,
    dry_run: bool,
    schedule_on_reboot: bool,
) -> Result<CleanDirStats, ProtectedPathError> {
    let validated = validate_cleanup_path(root)?;
    let mut stats = CleanDirStats::default();
    if !validated.exists() {
        return Ok(stats);
    }
    if is_reparse_point(&validated) {
        stats.skipped_reparse += 1;
        return Ok(stats);
    }

    if validated.is_file() {
        let Ok(meta) = std::fs::symlink_metadata(&validated) else {
            return Ok(stats);
        };
        if !is_older_than_hours(&meta, min_age_hours) {
            stats.skipped_recent += 1;
            return Ok(stats);
        }
        let len = meta.len();
        if dry_run {
            stats.bytes_freed = len;
            stats.files_deleted = 1;
            return Ok(stats);
        }
        match remove_file_3_tier(&validated, schedule_on_reboot) {
            FileDeleteOutcome::Deleted => {
                stats.bytes_freed = len;
                stats.files_deleted = 1;
            }
            FileDeleteOutcome::SkippedLocked => stats.skipped_locked += 1,
            FileDeleteOutcome::ScheduledReboot => stats.scheduled_reboot += 1,
            FileDeleteOutcome::Error => stats.errors += 1,
        }
        return Ok(stats);
    }

    fn clean_inner(
        dir: &Path,
        depth: usize,
        min_age_hours: u64,
        file_filter: Option<&dyn Fn(&Path) -> bool>,
        dry_run: bool,
        schedule_on_reboot: bool,
        stats: &mut CleanDirStats,
    ) {
        if depth > MAX_WALK_DEPTH {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if check_child_path_fast(&p).is_err() {
                stats.skipped_reparse += 1;
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if is_meta_reparse(&meta) {
                stats.skipped_reparse += 1;
                continue;
            }
            if meta.is_dir() {
                clean_inner(&p, depth + 1, min_age_hours, file_filter, dry_run, schedule_on_reboot, stats);
                if !dry_run && file_filter.is_none() && is_older_than_hours(&meta, min_age_hours) {
                    let _ = std::fs::remove_dir(&p);
                }
            } else if meta.is_file() {
                if let Some(f) = file_filter {
                    if !f(&p) {
                        continue;
                    }
                }
                if !is_older_than_hours(&meta, min_age_hours) {
                    stats.skipped_recent += 1;
                    continue;
                }
                let size = meta.len();
                if dry_run {
                    stats.bytes_freed = stats.bytes_freed.saturating_add(size);
                    stats.files_deleted += 1;
                } else {
                    match remove_file_3_tier(&p, schedule_on_reboot) {
                        FileDeleteOutcome::Deleted => {
                            stats.bytes_freed = stats.bytes_freed.saturating_add(size);
                            stats.files_deleted += 1;
                        }
                        FileDeleteOutcome::SkippedLocked => stats.skipped_locked += 1,
                        FileDeleteOutcome::ScheduledReboot => stats.scheduled_reboot += 1,
                        FileDeleteOutcome::Error => stats.errors += 1,
                    }
                }
            }
        }
    }

    clean_inner(
        &validated,
        0,
        min_age_hours,
        file_filter,
        dry_run,
        schedule_on_reboot,
        &mut stats,
    );
    Ok(stats)
}

pub fn query_recycle_bin() -> (u64, u64) {
    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        i64Size: 0,
        i64NumItems: 0,
    };
    let ok = unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info).is_ok() };
    if ok {
        (info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64)
    } else {
        (0, 0)
    }
}

pub fn empty_recycle_bin(dry_run: bool) -> Result<(u64, u64), String> {
    let (bytes, items) = query_recycle_bin();
    if dry_run || items == 0 {
        return Ok((bytes, items));
    }
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    unsafe {
        SHEmptyRecycleBinW(None, PCWSTR::null(), flags).map_err(|e| e.to_string())?;
    }
    Ok((bytes, items))
}

pub fn send_path_to_recycle_bin(path: &Path, dry_run: bool) -> Result<(), String> {
    let validated = validate_cleanup_path(path).map_err(|e| e.to_string())?;
    if !validated.exists() || dry_run {
        return Ok(());
    }
    let clean_path = crate::guardrails::strip_verbatim_prefix(&validated);
    // SHFileOperationW expects double-null-terminated string and non-verbatim paths
    let mut wide: Vec<u16> = OsStr::new(&clean_path).encode_wide().collect();
    wide.push(0);
    wide.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: Default::default(),
        wFunc: FO_DELETE,
        pFrom: PCWSTR(wide.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        fAnyOperationsAborted: false.into(),
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: PCWSTR::null(),
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err(format!(
            "SHFileOperationW failed (code={}, aborted={})",
            code,
            op.fAnyOperationsAborted.as_bool()
        ));
    }
    Ok(())
}

pub fn is_windows_update_reboot_pending() -> bool {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    hklm.open_subkey(
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsUpdate\\Auto Update\\RebootRequired",
    )
    .is_ok()
}

pub fn detect_running_browsers() -> Vec<String> {
    let Ok(mut sys) = System::new() else {
        return Vec::new();
    };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let targets = [
        ("chrome.exe", "Chrome"),
        ("msedge.exe", "Edge"),
        ("brave.exe", "Brave"),
        ("vivaldi.exe", "Vivaldi"),
        ("opera.exe", "Opera"),
        ("opera_gx.exe", "Opera GX"),
        ("firefox.exe", "Firefox"),
        ("zen.exe", "Zen"),
        ("librewolf.exe", "LibreWolf"),
    ];
    let mut running = Vec::new();
    for (exe, label) in targets {
        if sys
            .processes()
            .values()
            .any(|p| p.name().to_string_lossy().eq_ignore_ascii_case(exe))
        {
            running.push(label.to_string());
        }
    }
    running
}
