use crate::guardrails::is_reparse_point;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

const MAX_SCAN_ENTRIES: usize = 250_000;
const MAX_SCAN_DEPTH: usize = 10;
const MAX_SCAN_SECS: u64 = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeavyFolderEntry {
    pub path: String,
    pub name: String,
    pub bytes: u64,
    pub file_count: usize,
    pub percent_of_scanned: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeavyFoldersReport {
    pub root_path: String,
    pub total_scanned_bytes: u64,
    pub total_files: usize,
    pub truncated: bool,
    pub elapsed_ms: u64,
    pub folders: Vec<HeavyFolderEntry>,
}

fn bucket_path_for(root: &Path, dir_path: &Path) -> Option<PathBuf> {
    let rel = dir_path.strip_prefix(root).ok()?;
    let mut comps = rel.components();
    let c1 = comps.next()?;
    let mut bucket = root.join(c1.as_os_str());
    if let Some(c2) = comps.next() {
        bucket.push(c2.as_os_str());
    }
    Some(bucket)
}

/// Strictly READ-ONLY bounded directory size analyzer skipping symlinks/junctions.
pub fn scan_heavy_folders(
    root_path: &str,
    max_results: usize,
) -> Result<HeavyFoldersReport, String> {
    let trimmed = root_path.trim();
    if trimmed.is_empty() {
        return Err("Root folder path cannot be empty.".into());
    }
    let root = PathBuf::from(trimmed);
    if !root.exists() || !root.is_dir() {
        return Err(format!("Folder '{}' does not exist or is not a directory.", trimmed));
    }

    let start = Instant::now();
    let mut buckets: HashMap<PathBuf, (u64, usize)> = HashMap::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.clone(), 0)];
    let mut total_scanned_bytes = 0u64;
    let mut total_files = 0usize;
    let mut visited_entries = 0usize;
    let mut truncated = false;

    while let Some((dir, depth)) = stack.pop() {
        if visited_entries >= MAX_SCAN_ENTRIES || start.elapsed().as_secs() >= MAX_SCAN_SECS {
            truncated = true;
            break;
        }
        if is_reparse_point(&dir) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for ent in entries.flatten() {
            visited_entries += 1;
            if visited_entries >= MAX_SCAN_ENTRIES || start.elapsed().as_secs() >= MAX_SCAN_SECS {
                truncated = true;
                break;
            }
            let p = ent.path();
            if is_reparse_point(&p) {
                continue;
            }
            let Ok(meta) = ent.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if depth < MAX_SCAN_DEPTH {
                    stack.push((p, depth + 1));
                }
            } else if meta.is_file() {
                let sz = meta.len();
                total_scanned_bytes = total_scanned_bytes.saturating_add(sz);
                total_files += 1;

                let bucket = bucket_path_for(&root, &dir).unwrap_or_else(|| root.clone());
                let entry = buckets.entry(bucket).or_insert((0, 0));
                entry.0 = entry.0.saturating_add(sz);
                entry.1 += 1;
            }
        }
    }

    let mut folders: Vec<HeavyFolderEntry> = buckets
        .into_iter()
        .map(|(path, (bytes, file_count))| {
            let name = path
                .strip_prefix(&root)
                .map(|r| r.display().to_string())
                .unwrap_or_else(|_| path.display().to_string());
            let name = if name.is_empty() {
                "(Root files)".to_string()
            } else {
                name
            };
            let pct = if total_scanned_bytes > 0 {
                ((bytes as f64 / total_scanned_bytes as f64) * 100.0) as f32
            } else {
                0.0
            };
            HeavyFolderEntry {
                path: path.display().to_string(),
                name,
                bytes,
                file_count,
                percent_of_scanned: (pct * 10.0).round() / 10.0,
            }
        })
        .collect();

    folders.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    folders.truncate(max_results.clamp(5, 30));

    Ok(HeavyFoldersReport {
        root_path: root.display().to_string(),
        total_scanned_bytes,
        total_files,
        truncated,
        elapsed_ms: start.elapsed().as_millis() as u64,
        folders,
    })
}
