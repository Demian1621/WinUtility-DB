#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

fn main() {
    core_engine::win32_raii::harden_dll_search_order();
    winutility_db::run();
}
