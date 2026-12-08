//! Detect whether a native open/save panel is currently on screen.
//!
//! Consumed by the folder-picker verify-then-wait probe
//! (`system::utils::pick_folder_dialog`): the picker occasionally fails to
//! appear at all (openPanel returning NULL during XPC/activation races), and
//! the probe distinguishes that from a user browsing the panel at their own
//! pace.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

/// True when any visible window is an `NSOpenPanel`/`NSSavePanel` (checked by
/// class name, so no extra objc2 feature surface is needed). Must run on the
/// main thread; returns `true` (assume present) if the marker is unavailable —
/// the caller must never fail-fast a picker that is actually up.
pub fn open_panel_on_screen() -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return true;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.windows().iter().any(|w| {
        let class_name = w.class().name().to_string_lossy().into_owned();
        (class_name.contains("OpenPanel") || class_name.contains("SavePanel")) && w.isVisible()
    })
}
