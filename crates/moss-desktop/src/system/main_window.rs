//! Liveness state of the moss main window.
//!
//! `app.get_window("main").is_some()` does not imply "fully-wired interactive
//! moss": the close handler hides the window instead of destroying it (so the
//! tray "Show Window" entry has something to bring back), so it can also match
//! a post-close shell.
//!
//! `MainWindowState` is the single source of truth callers consult so the
//! multi-clause presence-check idiom doesn't spread and drift.
//!
//! The four states (the launcher is its own persistent top-level window,
//! not a content state of main):
//! - `Interactive`: main + `preview` child live — the user has a folder open.
//! - `Document`: main + `action-panel` child, NO preview — a loose Markdown
//!   file is open with no site behind it. A steady state, not a
//!   transient.
//! - `Dormant`: main exists, no content child — post-close hidden shell.
//! - `Absent`: no main window at all — pre-first-mount only.
//!
//! `Document` and `Dormant` are distinguishable *without leaving webview
//! presence*, which is why `classify` takes a third flag rather than an
//! out-of-band mode: the `WorkspaceClose` teardown closes `preview` AND
//! `action-panel` together (`shutdown.rs`), so a post-close shell has neither
//! child, while a document window has exactly one. If that teardown ever stops
//! closing the panel, these two states collapse and `classify` starts calling
//! every dormant shell a document — the `dormant_shell_has_no_panel` test is
//! the tripwire.
//!
//! Inherent TOCTOU caveat: each call does separate reads against Tauri's
//! window manager. A concurrent tear-down can flip the answer between this
//! call returning and the caller acting on it. Callers must treat the answer
//! as a hint, not a lock. The worst outcome is an extra rebuild fallback,
//! never a crash.
//!
//! Scope: this is a *liveness query*, not a *handle fetcher*. Code paths
//! that need an `&Window` or `&Webview` should still call
//! `app.get_window("main")` / `app.get_webview("preview")` directly
//! (e.g. `plugins/runtime.rs` callers that add child webviews) — routing
//! those through this enum just to re-fetch the handle would lose the
//! handle reference. Use the enum when you're branching on *whether*
//! the surface is live; use the direct getters when you need to *act*
//! on it.

use tauri::Manager;

/// What "main window state" a caller should branch on. The launcher is its own
/// persistent top-level window, not a content state of main.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainWindowState {
    /// main + `preview` child — live site.
    Interactive,
    /// main + `action-panel`, no `preview` — a loose document, no site.
    Document,
    /// main exists, no content child — post-close, hidden.
    Dormant,
    /// no main — pre-first-mount only.
    Absent,
}

impl MainWindowState {
    /// Is a content surface on screen? True for `Interactive` and `Document`,
    /// false for `Dormant` and `Absent`.
    ///
    /// Most callers branch on "is there something to show the user", not on
    /// *which* surface — before `Document` existed that question was spelled
    /// `== Interactive`, and every such site would silently answer "no" for a
    /// document window. Prefer this over matching `Interactive` directly unless
    /// the code genuinely needs a live preview.
    pub fn has_content(self) -> bool {
        matches!(self, Self::Interactive | Self::Document)
    }

    /// Whether a folder open shows the window before it runs, with index.html's
    /// "Starting moss" screen as its first picture. Only when nothing is on
    /// screen: a live site keeps showing until the switch lands, and a
    /// document window stays as it is until its folder is ready.
    pub fn opens_window_first(self) -> bool {
        matches!(self, Self::Dormant | Self::Absent)
    }
}

/// Pure derivation from webview presence — exhaustively testable without Tauri.
///
/// `has_preview` wins over `has_panel`: a window with both is `Interactive`,
/// because the panel is pre-warmed alongside a live preview in the normal
/// split-view session and says nothing about document-ness there.
pub fn classify(has_main: bool, has_preview: bool, has_panel: bool) -> MainWindowState {
    match (has_main, has_preview, has_panel) {
        (false, _, _) => MainWindowState::Absent,
        (true, true, _) => MainWindowState::Interactive,
        (true, false, true) => MainWindowState::Document,
        (true, false, false) => MainWindowState::Dormant,
    }
}

/// Is the app in document mode — a loose file open with no site?
///
/// The z-order guards (`editor/panel.rs`, `plugins/runtime/window.rs`) use this
/// to tell a *legitimately* preview-less window from one where the preview mount
/// was skipped by mistake. Presence checks alone cannot: both look identical.
/// Answers `false` when `AppState` is unavailable, so the guards keep their
/// teeth in any context that has not managed state yet.
pub fn in_document_mode(app: &tauri::AppHandle) -> bool {
    app.try_state::<crate::infra::state::AppState>()
        .map(|s| s.is_document_mode())
        .unwrap_or(false)
}

/// Snapshot what state the main window is in right now.
pub fn main_window_state(app: &tauri::AppHandle) -> MainWindowState {
    classify(
        app.get_window("main").is_some(),
        app.get_webview("preview").is_some(),
        app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL)
            .is_some(),
    )
}

/// One JSON snapshot of the window-coordination state, for whoever needs to
/// know what the window was doing at a given moment.
///
/// Two consumers, deliberately the same shape: the debug launcher command
/// (`launcher_commands::window_action`) and the `DIAGNOSTIC SUMMARY` of a
/// "Send Logs" upload. A stuck window's upload carries the fullscreen state: each
/// of the four fullscreen observers (`system/utils/chrome.rs`) logs an INFO line
/// carrying `is_fullscreen`, and `main_hide_pending` below shows whether
/// `window_controller::hide_main` is mid-way through deferring a hide behind a
/// fullscreen exit.
///
/// `is_fullscreen` and `is_maximized` are BOTH here because they are the pair
/// such a report confuses. macOS Zoom fills the visible frame and leaves the
/// menu bar showing, which reads as "fullscreen" to a user but reports
/// `is_fullscreen: false`; only the two together tell the states apart.
/// `inner_size` is paired with `monitor_size` for the same reason — a size
/// means nothing without the screen it is being compared against.
///
/// Portable — every field comes from a Tauri API or a plain atomic, so this
/// compiles and means the same thing on all three platforms. Deliberately NOT
/// the place for the macOS traffic-light button state, which needs AppKit and
/// belongs behind the `platform::` seam (and would force this function to
/// hop to the main thread to read it safely, which its three call sites —
/// two synchronous Tauri commands and a log-report assembly — do not expect).
pub fn window_snapshot(app: &tauri::AppHandle) -> serde_json::Value {
    let main = app.get_window("main");
    let size = main
        .as_ref()
        .and_then(|w| crate::platform::content_size(&w).ok())
        .map(|s| serde_json::json!({ "w": s.width, "h": s.height }));
    let monitor = main
        .as_ref()
        .and_then(|w| w.current_monitor().ok().flatten())
        .map(|m| serde_json::json!({ "w": m.size().width, "h": m.size().height }));
    serde_json::json!({
        "main_state": format!("{:?}", main_window_state(app)),
        "main_visible": main.as_ref().map(|w| w.is_visible().unwrap_or(false)).unwrap_or(false),
        "launcher_visible": app
            .get_webview_window("launcher")
            .map(|w| w.is_visible().unwrap_or(false))
            .unwrap_or(false),
        "is_fullscreen": main.as_ref().and_then(|w| w.is_fullscreen().ok()).unwrap_or(false),
        "is_maximized": main.as_ref().and_then(|w| w.is_maximized().ok()).unwrap_or(false),
        "main_hide_pending": crate::system::window_controller::main_hide_pending_label(),
        "inner_size": size,
        "monitor_size": monitor,
        "policy": crate::system::window_controller::last_applied_policy(),
        "preview_alive": app.get_webview("preview").is_some(),
        "has_action_panel": app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL).is_some(),
        "browser_panel_host": app
            .get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL)
            .and_then(|_| crate::plugins::runtime::browser::panel_url())
            .and_then(|u| url::Url::parse(&u).ok()?.host_str().map(str::to_string)),
        "plugins": installed_plugins(app),
        "server_count": app
            .try_state::<std::sync::Mutex<crate::types::runtime::ServerState>>()
            .and_then(|s| s.lock().ok().map(|st| st.active_servers.len()))
            .unwrap_or(0),
    })
}

/// `id@version` of each plugin the open folder's manager has loaded.
fn installed_plugins(app: &tauri::AppHandle) -> Vec<String> {
    let Some(folder) = app.try_state::<crate::state::AppState>().and_then(|s| s.project_path()) else { return Vec::new() };
    crate::plugins::tauri_app_host::managers(app)
        .get_existing(&folder.to_string_lossy())
        .map(|m| m.plugins().iter().map(|p| format!("{}@{}", p.manifest.name, p.manifest.version)).collect())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "main_window_tests.rs"]
mod tests;
