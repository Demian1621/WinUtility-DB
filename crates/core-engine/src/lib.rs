#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

//! WinUtility DB core transactional engine: compatibility evaluation, snapshot/WAL rollback,
//! hardware controls, power plans, maintenance, and Windows Update profiles.

pub mod backends;
pub mod evaluator;
pub mod executor;
pub mod gpo_audit;
pub mod hardware_controls;
pub mod health_snapshot;
pub mod hosts_blocker;
pub mod maintenance;
pub mod manifest;
pub mod network;
pub mod nic_tweaks;
pub mod power_engine;
pub mod services_mgr;
pub mod snapshot;
pub mod startup;
pub mod tasks_mgr;
pub mod updates;
pub mod wal;
pub mod win32_raii;

#[cfg(test)]
mod tests;
