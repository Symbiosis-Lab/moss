//! Launcher dispatch and lifecycle.
//!
//! The launcher is moss's persistent HOME window and its app-preferences
//! window: a small non-resizable surface that
//! shows either home (the site list, Open folder, New from starter, the drop
//! target) or the App Settings form, at one size. It is a top-level
//! window that COEXISTS with the main workspace window — created hidden at
//! setup, never destroyed, close = hide. Settings from tray/app-menu shows
//! it over the preview (non-destructive); picking a folder fronts the main
//! window and hides the launcher.
//!
//! This module owns the thin seams (`show_launcher`, `open_app_settings`) over
//! `system::window_controller`, which owns the window itself. The launcher
//! always shows on GUI startup — no auto-open from recent-folders history.
//!
//! "Bring moss back from the tray" lives in [`super::bringup`].

/// The launcher's one size, in logical points, for home and App Settings
/// alike. Non-resizable: nothing on either view needs the window to move.
pub const LAUNCHER_WIDTH: f64 = 480.0;
pub const LAUNCHER_HEIGHT: f64 = 460.0;

/// Stable Tauri window label for the launcher (used by the controller).
pub const LAUNCHER_LABEL: &str = "launcher";

/// Surface the launcher window. Kept as the stable seam the
/// cold-start dispatch and bringup call; delegates to the controller.
pub fn show_launcher(app: &tauri::AppHandle) -> Result<(), String> {
    crate::system::window_controller::show_launcher_window(app, false)
}

/// Open App Settings (App scope) from a tray / app-menu "Settings" click.
/// Unconditional and NON-destructive in every state:
/// show + focus the persistent launcher window over whatever is open and
/// emit `show-app-settings`. A folder stays fully alive underneath (the
/// shrink-home funnel is gone). Both the pull flag and the emit fire;
/// `showAppSettings` in launcher-settings.ts is idempotent by design, so
/// the double signal is safe (verified: launcher-settings.ts:54).
pub fn open_app_settings(app: &tauri::AppHandle) {
    if let Err(e) = crate::system::window_controller::show_launcher_window(app, true) {
        log::error!("open_app_settings: show_launcher_window failed: {e}");
    }
}
