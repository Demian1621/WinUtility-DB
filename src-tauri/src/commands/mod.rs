use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};

pub mod app_hub;
pub mod cleanup;
pub mod core_cmds;
pub mod hardware;
pub mod iso;
pub mod system;

static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);

pub fn next_task_id() -> String {
    format!("task-{}", NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed))
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskProgressEvent {
    pub task_id: String,
    pub task_kind: String,
    pub current: usize,
    pub total: usize,
    pub item_id: String,
    pub item_label: String,
    pub phase: String,
    pub success: Option<bool>,
    pub detail: String,
    pub dry_run: bool,
}

pub fn emit_task_progress(app: Option<&tauri::AppHandle>, ev: TaskProgressEvent) {
    if let Some(handle) = app {
        let _ = tauri::Emitter::emit(handle, "task-progress", ev);
    }
}
