//! App-wide infrastructure crosscuts.

pub mod config_migrations;
pub mod email_paths_migration;
pub use moss_build::infra::toml_rewrite;
pub mod state;
pub mod folder_state;
pub mod app_config;
pub use moss_build::infra::atomic_write;
pub mod app_strings;
pub use moss_build::infra::app_advisory;
pub mod log_maintenance;
pub mod newsletter;
