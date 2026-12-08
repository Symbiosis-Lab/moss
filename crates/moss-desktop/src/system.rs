//! System integration for moss
//!
//! This module consolidates system-level functionality including:
//! - macOS NSServices integration (Finder right-click "Preview Website")
//! - System commands (status, directory picker, server management)
//! - Window management (preview windows, cookie handling)
//! - Path utilities (validation, title generation)
//! - Deep link URL handling (moss:// protocol)

// Path extraction from NSPasteboard (used by service handler)
pub mod path_extractor;

// Guard a folder-open from nesting a new site over a published one
pub mod nested_site_guard;

// Window creation and management
pub mod window;

// Pure WindowMode -> DesiredChrome derivation (single source of truth for native chrome)
pub mod window_chrome;

// Tauri commands for system integration
pub mod commands;

// Pure utility functions (path validation, title generation)
pub mod utils;

// App-global registry of Detached background tasks
pub mod detached_registry;

// The process-global Live/Background cadence signal — Live while the window is visible or a browser watches
// the preview; read by the sweep and the rebuild worker's admission.
pub mod cadence;

// The 300s CPU/memory/rebuild-count diagnostic — unconditional of cadence, so a session stuck at high CPU
// while Background is still diagnosable from a sent log.
pub mod resource_heartbeat;

// Machine-scoped acquisition of an external stack (download → stage → start)
pub use moss_build::system::large_download;

// Bounded subprocess execution: drained pipes, hard deadline, process-group stop
pub use moss_build::system::bounded_command;

pub mod stack_install;

// Whether the published site is actually being served, and whose turn it is to
// fix that when it isn't.
pub mod stack_serving;

// Per-folder session with cancellation token, JoinSet, and UiBound counter
pub use moss_build::system::folder_session;

// The per-folder loop that pulls cloud-evicted files down. Polls, because no
// push notification for materialization is available to an unentitled process.

// Dock-visibility decision for the window-close handler
pub mod close_action;

// Native scroll-wheel phase stream for preview swipe navigation
pub mod swipe_stream;

// The single shutdown/close coordinator (window-close + app-quit funnel)
pub mod shutdown;

// Main window liveness state (Interactive / Dormant / Absent)
pub mod main_window;

pub mod window_controller;

/// Where the launcher lands when shown (centered vs offset toward the
/// preview band) — split from `window_controller`, which keeps the show.
pub mod launcher_placement;

// App-level feedback routing: surface selection, pending queue, orchestrator.
pub mod feedback_router;

// Consolidated network diagnosis for a failed manual update check (offline vs
// GitHub-blocked vs captive portal vs DNS poisoning). Pure verdict core +
// bounded parallel probe orchestration. Reuses domain::setup::probes shapes.
pub mod net_diagnosis;

// Resolve the SYSTEM/browser proxy for a URL (CFNetworkCopyProxiesForURL on
// macOS, proxy env vars elsewhere) so moss's ureq AND reqwest HTTP clients match
// the WKWebView's routing behind a split-tunnel VPN / GFW proxy. Neutral shared
// home consumed by both plugins/runtime/download.rs (ureq) and the seta/deploy
// client + setup probes (reqwest).
pub use moss_build::system::proxy;
pub(crate) use moss_build::system::proxy_reqwest;

// Preview webview tiling at rest (wry cursor constraint, https://github.com/tauri-apps/wry/issues/175)
pub mod preview_tiling;

// App-process morph clock (immune to webview rAF occlusion throttling).
// On by default. Set MOSS_RUST_MORPH=0/false/off/no/webview (or blank)
// to opt out back to the JS rAF open morph.
pub mod panel_animator;

// Native menu item gating — enable/disable items based on app state.
// `send_logs` is disabled until a folder is open (identity present).
pub mod menu_gates;

/// The one `User-Agent` for moss talking to its own backend — owned by
/// moss-build since the registry client crossed, seeded with the app version
/// in `startup::seed_open_half`. See its doc for why there is exactly one.
pub use moss_build::system::user_agent;

pub use detached_registry::{
    DetachedKind, DetachedOwner, DetachedScope, DetachedTaskMeta, DetachedTaskSnapshot, TaskId,
    DetachedRegistry,
};
pub use folder_session::{FolderSession, FolderSessionRegistry, register_session};
// TODO: should_keep_dock_visible is subsumed by
// window_controller::reconcile_activation_policy; retained for its tests.
pub use close_action::should_keep_dock_visible;
pub use main_window::{MainWindowState, main_window_state};
pub use window_controller::{plan_open, MountPlan};

// Re-exports for convenience
pub use commands::{build_with_directory_picker, stop_all_preview_servers};
pub use utils::build_with_preview_window;

