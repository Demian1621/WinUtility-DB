use serde::Serialize;

pub mod app_hub;
pub mod cleanup;
pub mod core_cmds;
pub mod hardware;
pub mod iso;
pub mod system;

#[derive(Debug, Clone, Serialize)]
pub struct TaskProgressEvent {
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
