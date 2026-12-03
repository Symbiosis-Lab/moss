//! # Preview Module
//!
//! The deploy orchestration (`commands`) and the app's preview-server
//! host (`server`, the GUI arm). The server family itself — router, carriers,
//! middlewares, SSE events — is `moss_build::ops::serve`.

pub mod commands;
pub mod server;
pub mod takeover;
pub mod watchdog;

// The moved family, at its old names — enumerate, NEVER `pub use serve::*`.
// Only what a consumer OUTSIDE moss-build actually reads: `asset_rewriter`, via
// `crates/moss-desktop/tests/it/instant_preview_media_parity_test.rs`. The other three
// (`comment_stub`, `content_wrapper`, `iframe_bridge`) were re-exported here
// with zero readers, and that line alone was what kept them — and the modules
// they in turn required to stay `pub` — crate-external API of the half that
// moss-build now owns, a semi-public contract. Verified across `crates/moss-desktop/src`,
// `crates/moss-desktop/tests`, `crates/moss-cli`, and `tests/`.
pub use moss_build::ops::serve::asset_rewriter;

// Re-export public functions
pub use server::start_preview_server;
