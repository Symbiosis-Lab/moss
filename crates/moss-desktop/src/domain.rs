//! Domain Management Module
//!
//! Provides functionality for:
//! - Searching available domains (via the backend API)
//! - Managing user's owned domains
//! - Processing domain purchases (via the backend + Stripe)
//! - Configuring DNS records
//! - Auto-configuring DNS on first deployment

pub mod commands;
pub mod config;
pub mod connect;
pub mod dns;
pub mod events_sync;
pub mod last_registrant;
pub mod orchestrator;
pub mod progress;
// The seta client lives in moss-build so the open binary can
// reach it; `domain::seta::…` still names it here.
pub use moss_build::seta;
pub mod setup;
pub mod setup_commands;
pub mod types;
pub mod verdict;

/// Seconds since the Unix epoch; 0 if the clock reads before it.
pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
