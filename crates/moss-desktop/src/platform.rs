//! Platform boundary — the single seam between cross-platform moss code and
//! per-OS implementations. Mirrors Rust std's `sys` facade: callers use the
//! neutral free functions re-exported here and never write `#[cfg(target_os)]`.
//!
//! Per-OS bodies live in sibling files selected at compile time:
//!   - macOS   -> platform/macos.rs
//!   - Windows -> platform/windows.rs
//!   - other   -> platform/other.rs (Linux + fallback)
//!
//! Pattern source: https://chrismorgan.info/blog/rust-cfg_attr-mod-path/
//! (used by Rust std's `sys` layer; enforced there by tools/tidy/src/pal.rs).
//!
//! Add a capability by defining its neutral type(s) here and implementing the
//! same `pub fn` signature in ALL THREE sibling files (`platform_boundary_test`
//! enforces that the name sets match). A body Windows and Linux share lives
//! once in `platform/stubs.rs`, which both re-export.
//!
//! WRITTEN EXCEPTION: `services_cache` is a non-`imp` sibling module here, not a
//! per-OS body. It is cross-platform logic ABOUT an OS-owned artifact, placed
//! outside `macos/` on purpose so Linux CI compiles and tests it; its one
//! side-effect goes through the seam as `refresh_services_registration`. Do not
//! read it as licence for general modules under `platform/` — a new one needs
//! the same written justification.

#[cfg_attr(target_os = "macos", path = "platform/macos.rs")]
#[cfg_attr(target_os = "windows", path = "platform/windows.rs")]
#[cfg_attr(
    not(any(target_os = "macos", target_os = "windows")),
    path = "platform/other.rs"
)]
mod imp;
#[cfg(not(target_os = "macos"))]
mod stubs;

pub use imp::*;

/// Close a webview moss is done with, page first, so its WebContent process
/// goes with it (`close_webview_page`). Shutdown closes need not: the process ends.
#[allow(clippy::disallowed_methods, reason = "the one owner of a webview close")]
pub fn close_webview(webview: &tauri::Webview) -> tauri::Result<()> {
    let _ = webview.with_webview(|native| close_webview_page(&native));
    webview.close() // allow:webview-close the helper itself
}

static BUTTON_LAYOUT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Read the desktop's window-button layout once, on the main thread at setup,
/// for the init scripts, which are built on any thread.
pub fn remember_window_button_layout() {
    let _ = BUTTON_LAYOUT.set(imp::read_window_button_layout());
}

/// The layout read at setup; `None` off Linux.
pub fn window_button_layout() -> Option<&'static str> {
    BUTTON_LAYOUT.get()?.as_deref()
}

/// Where a bookmark points now. `stale` means the bookmark still resolved but
/// should be made again from the new location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedBookmark {
    pub path: std::path::PathBuf,
    pub stale: bool,
}

/// What one traffic-light adoption pass did. Neutral at the seam —
/// no AppKit types cross it, and the non-macOS siblings return the default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TrafficLightAdoption {
    /// AppKit had taken at least one button BACK out of moss's view since the
    /// last pass — the field signal that moss no longer keeps the buttons in its own view.
    pub reparented: bool,
    /// AppKit had moved at least one button INSIDE moss's view. Same signal.
    pub repositioned: bool,
}

/// A rect in the `preview` webview's own coordinate space — what
/// `snapshot_preview_rect` captures. Neutral at the seam: the same space
/// `getBoundingClientRect()` reports, which on macOS needs no DPR conversion
/// (a CSS px and a point are the same unit).
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
pub struct SnapshotRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Where `probe_webview_liveness` reports, written from the main thread and
/// read by `system::preview_watchdog`. Each field holds the highest probe
/// sequence number that reached that stage, so a late answer can never move
/// a stage backwards.
#[derive(Debug, Default)]
pub struct LivenessProbe {
    /// The probe ran on the app's main thread. Lagging here means the app
    /// itself is busy, not the webview.
    pub dispatched: std::sync::atomic::AtomicU64,
    /// The webview's content process evaluated the probe and answered.
    pub answered: std::sync::atomic::AtomicU64,
    /// That content process's pid, 0 when unknown.
    pub content_pid: std::sync::atomic::AtomicI32,
}

/// Staleness of the OS's cached snapshot of our Services registration.
/// Deliberately NOT under `platform/macos/` — CI runs Rust tests on Linux and
/// would compile that away. See the module doc.
pub mod services_cache;

/// How a script's answer starts when the page took it down.
pub const SCRIPT_FAILED: &str = "the script failed";

/// The moves of one file dragged over a webview (`drag_webview`), in order. The
/// page answers the first on its own time, so the caller waits between them.
pub enum FileDrag {
    /// Over (`x`, `y`), in CSS pixels from the webview's top left.
    Over { file: std::path::PathBuf, x: f64, y: f64 },
    Drop,
    /// The page has read the file.
    End,
}

/// Whether a Path value lists `dir`, by the rule `moss-path.ps1` uses: entries
/// split on `;`, compared case-insensitively, a trailing `\` ignored.
#[cfg(any(windows, test))]
pub(crate) fn path_lists_dir(path: &str, dir: &str) -> bool {
    let want = dir.trim_end_matches('\\').to_lowercase();
    path.split(';').any(|entry| entry.trim_end_matches('\\').to_lowercase() == want)
}

#[cfg(test)]
mod path_lists_dir_tests {
    use super::path_lists_dir;

    const DIR: &str = r"C:\Users\me\AppData\Local\moss";

    #[test]
    fn finds_the_entry_wherever_it_sits_and_however_it_ends() {
        assert!(path_lists_dir(DIR, DIR));
        assert!(path_lists_dir(&format!(r"C:\Windows;{DIR}\;C:\bin"), DIR));
        assert!(path_lists_dir(&format!("{};", DIR.to_uppercase()), DIR));
        assert!(path_lists_dir(r"C:\USERS\ÜNAL\moss", r"C:\Users\ünal\moss"));
    }

    #[test]
    fn a_longer_or_shorter_folder_is_not_the_entry() {
        assert!(!path_lists_dir("", DIR));
        assert!(!path_lists_dir(&format!(r"{DIR}\bin;{DIR}2"), DIR));
        assert!(!path_lists_dir(r"C:\Users\me\AppData\Local", DIR));
    }
}

/// The size child webviews are planned in, in physical pixels: the window's
/// content area. On Linux the window's surface includes the client-side shadow,
/// which `inner_size()` counts, so for the window `on_content_resized` tracks
/// it is the size its box was last allocated; otherwise `inner_size()`.
pub fn content_size(window: &tauri::Window) -> tauri::Result<tauri::PhysicalSize<u32>> {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if let Some((w, h)) = content::size_of(window.label()) {
        return Ok(tauri::LogicalSize::new(w, h).to_physical(window.scale_factor()?));
    }
    window.inner_size()
}

/// `content_size` in logical pixels: (width, height).
pub fn content_logical_size(window: &tauri::Window) -> Result<(f64, f64), String> {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    if let Some(size) = content::size_of(window.label()) {
        return Ok(size);
    }
    let physical = window.inner_size().map_err(|e| format!("Failed to get window size: {e}"))?;
    let scale = window.scale_factor().map_err(|e| format!("Failed to get scale factor: {e}"))?;
    let logical = physical.to_logical::<f64>(scale);
    Ok((logical.width, logical.height))
}

/// Run `relayout` each time `window`'s content area changes size, so children
/// planned against the old size are placed again: on Linux when GTK allocates
/// the box inside the shadow, elsewhere on each resize. One window, once.
pub fn on_content_resized(window: &tauri::Window, relayout: impl Fn() + Send + Sync + 'static) {
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let label = window.label().to_string();
        imp::on_box_allocated(window, move |w, h| {
            if content::record(&label, w, h) {
                relayout();
            }
        });
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Resized(_) = event {
            relayout();
        }
    });
}

/// The tracked window's allocated content size, in logical pixels. Logical, so
/// a scale change with no new allocation still converts at the live scale.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod content {
    use std::sync::Mutex;

    static ALLOCATED: Mutex<Option<(String, f64, f64)>> = Mutex::new(None);

    pub(super) fn size_of(label: &str) -> Option<(f64, f64)> {
        match &*ALLOCATED.lock().ok()? {
            Some((tracked, w, h)) if tracked == label => Some((*w, *h)),
            _ => None,
        }
    }

    /// Keep `label`'s allocation, at least 1x1; whether it differs from the
    /// one held before.
    pub(super) fn record(label: &str, w: i32, h: i32) -> bool {
        let Ok(mut held) = ALLOCATED.lock() else { return false };
        let next = Some((label.to_string(), w.max(1) as f64, h.max(1) as f64));
        std::mem::replace(&mut *held, next.clone()) != next
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_content_size_is_the_last_allocation_and_only_a_change_relayouts() {
            assert!(record("content-test", 1200, 800));
            assert_eq!(size_of("content-test"), Some((1200.0, 800.0)));
            assert!(!record("content-test", 1200, 800));
            assert!(record("content-test", 1252, 0));
            assert_eq!(size_of("content-test"), Some((1252.0, 1.0)));
            assert_eq!(size_of("launcher"), None);
        }
    }
}
