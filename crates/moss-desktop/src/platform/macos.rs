//! macOS platform implementations.

// NOTE: explicit `#[path = "macos/…"]` is REQUIRED on each child below. This file
// is loaded via `#[cfg_attr(target_os = "macos", path = "platform/macos.rs")]` in
// platform.rs, which anchors child-module resolution at `src/platform/` — so a bare
// `mod handler;` would resolve to `platform/handler.rs`, not `platform/macos/handler.rs`.
#[path = "macos/handler.rs"]
mod handler;
#[path = "macos/registration.rs"]
mod registration;
#[path = "macos/terminate_delegate.rs"]
mod terminate_delegate;
#[path = "macos/webview/cookies.rs"]
mod cookies;
#[path = "macos/swipe_phases.rs"]
mod swipe_phases;
#[path = "macos/open_panel.rs"]
mod open_panel;
#[path = "macos/webview/page.rs"]
pub mod page;
#[path = "macos/bookmark.rs"]
mod bookmark;
#[path = "macos/process_info.rs"]
mod process_info;
#[path = "macos/traffic_lights.rs"]
mod traffic_lights;
#[path = "macos/divider/drag.rs"]
mod divider_drag;
#[path = "macos/divider/grab.rs"]
mod divider_grab;
/// The mechanism half of the traffic-light layout — see its module doc for the split.
///
/// `pub(crate)`, unlike every other child here, and deliberately so: this is
/// NOT a seam capability. Its entry point takes an `NSWindow`, which cannot
/// cross a neutral boundary, and its caller (`system/window_chrome.rs`) is
/// itself still objc2-allowlisted native chrome awaiting its Windows twin.
/// Giving it `pub fn` wrappers now would oblige `windows.rs`/`other.rs` to
/// answer a capability nobody has designed yet — half a seam, done badly. When
/// chrome gets its real seam, this goes back to a private `mod`.
#[path = "macos/traffic_light_inset.rs"]
pub(crate) mod traffic_light_inset;

use std::path::Path;

/// Send `selectAll:` down the responder chain from the key window, as the system's
/// Select All item does: a web view, a native text field or a sheet answers it.
/// False off the main thread or when nothing answered.
pub fn send_select_all_to_first_responder() -> bool {
    use objc2::sel;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else { return false };
    // SAFETY: a nil target and sender are the documented way to reach the first responder.
    unsafe { NSApplication::sharedApplication(mtm).sendAction_to_from(sel!(selectAll:), None, None) }
}

/// Apply only real native policy transitions. Must run on the main thread.
pub fn apply_dock_visibility(visible: bool) -> Result<bool, String> {
    use objc2_foundation::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    let mtm = MainThreadMarker::new().ok_or("activation policy requires the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    let desired = if visible {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    if app.activationPolicy() == desired {
        return Ok(false);
    }
    if !app.setActivationPolicy(desired) || app.activationPolicy() != desired {
        return Err(format!("AppKit rejected activation policy {desired:?}"));
    }
    log::debug!("activation policy changed to {desired:?}");
    Ok(true)
}

/// Reliably clear all cookies (incl. server-set httpOnly) for the given
/// registrable domains from the shared WebKit store, via `WKWebsiteDataStore`.
/// Install (once) the observe-only NSEvent scroll-wheel monitor and stream
/// phase metadata into `sink`. See macos/swipe_phases.rs.
pub fn start_swipe_phase_stream(
    app: &tauri::AppHandle,
    sink: impl Fn(crate::system::swipe_stream::SwipePhaseEvent) + Send + Sync + 'static,
) -> Result<(), String> {
    swipe_phases::start_swipe_phase_stream(app, sink)
}

pub fn clear_cookies_for_domains(
    app: &tauri::AppHandle,
    domains: &[String],
) -> Result<(), String> {
    cookies::clear_cookies_for_domains(app, domains)
}

/// PNG snapshot of `rect` in the `preview` webview, composited output
/// included. Blocks until WebKit answers, so call it from a worker, never the
/// main thread. See `starters_snapshot` below.
pub fn snapshot_preview_rect(app: &tauri::AppHandle, rect: crate::platform::SnapshotRect) -> Result<Vec<u8>, String> {
    starters_snapshot::snapshot(app, rect)
}

/// Whether [`call_async_script`] works here.
pub const FILLS_EDITORS: bool = true;

/// Run `body` as the body of an async function of `job` in webview `label`,
/// in a content world of moss's own (the page's scripts neither see it nor
/// answer for it), and return the string the function resolves to. Blocks
/// until WebKit answers or `timeout`, so call it from a worker, never the
/// main thread. See `page`.
pub fn call_async_script(app: &tauri::AppHandle, label: &str, body: &str, job: &str, timeout: std::time::Duration) -> Result<String, String> {
    page::call(app, label, body, job, timeout)
}

/// Ask webview `label` to evaluate a no-op script; `probe` records when the
/// request ran on the main thread and when the content process answered.
/// Never blocks. False when there is no such webview.
pub fn probe_webview_liveness(
    app: &tauri::AppHandle,
    label: &str,
    probe: std::sync::Arc<crate::platform::LivenessProbe>,
    seq: u64,
) -> bool {
    liveness::probe(app, label, probe, seq)
}

/// Make our Services registration correct: install the Finder "Preview Website"
/// handler, then reconcile what the OS actually has cached about this bundle.
///
/// The second half matters because the first says nothing about what Finder
/// SHOWS — that menu is drawn from a `pbs`-built cache which can sit on an old
/// snapshot indefinitely. See `platform::services_cache`.
pub fn register_services(app: &tauri::AppHandle) -> Result<(), String> {
    registration::register_services(app)?;

    // Only after the handler actually installed. `registration::register_services`
    // is also where the main-thread guard lives, so an Err there can mean we are
    // not on the main thread — and there is no point asking the OS to re-scan a
    // services provider we just failed to install.
    super::services_cache::reconcile();
    Ok(())
}

/// Ask the OS to re-scan bundles for Services registrations.
///
/// Only called when `platform::services_cache` has diagnosed an actual
/// mismatch — a rescan is work asked of `pbs`, a daemon shared machine-wide.
pub fn refresh_services_registration() {
    registration::refresh_services_registration();
}

/// Install the AppKit `applicationShouldTerminate:` hook (dock-Quit / Quit-All flush).
pub fn install_terminate_delegate(app: &tauri::AppHandle) {
    terminate_delegate::install(app);
}

/// The divider drag follows the native mouse; see `macos/divider/drag.rs`.
pub fn install_divider_drag(app: &tauri::AppHandle) {
    divider_drag::install(app);
}

pub fn divider_drag_phase(app: &tauri::AppHandle, phase: crate::events::DividerPointerPhase) {
    divider_drag::phase(app, phase);
}

/// Put the divider's grab zone over the web page, or hide it; see
/// `macos/divider/grab.rs`.
pub fn place_divider_grab(app: &tauri::AppHandle, zone: Option<crate::system::utils::LogicalFrame>) {
    divider_grab::place(app, zone);
}

/// Whether the shell's `set_divider_position` goes through: false for its
/// moves while the native drag drives.
pub fn divider_shell_write_goes_through(commit: bool) -> bool {
    divider_drag::shell_write_goes_through(commit)
}

/// Allow the calling thread to materialize dataless files, overriding the
/// process-wide fail-fast policy. See `platform::macos::iopolicy` — only
/// threads moss owns and that do nothing else may call this: the
/// `build::cloud_prefetch` workers and the nested-site guard's one-shot
/// folder listing.
pub fn materialize_on_this_thread() -> bool {
    moss_build::platform::materialize_on_this_thread()
}

/// Opt this process out of implicit dataless-file materialization, process-wide.
/// See `platform::macos::iopolicy` for what this changes and why.
pub fn set_dataless_fail_fast() -> bool {
    moss_build::platform::set_dataless_fail_fast()
}

/// Ask the file provider for a dataless file's **whole** contents, via
/// Foundation file coordination, and block until it has them.
///
/// A POSIX read only asks for the range it touches, and a provider that
/// implements partial content fetching answers with exactly that range —
/// which is how a one-byte read fetched 4 MiB of a Google Drive file and left
/// it dataless forever. Coordination asks for the file.
///
/// **Only `build::cloud_prefetch`'s reader pool may call this.** Coordination
/// beats the process-wide fail-fast policy, so unlike an ordinary read it can
/// hang any thread indefinitely. See `platform::macos::file_coordination`.
pub fn materialize_whole_file(path: &Path) -> Result<(), String> {
    moss_build::platform::materialize_whole_file(path)
}

/// True when a native open/save panel is on screen (main-thread probe for the
/// folder-picker verify-then-wait; see `system::utils::pick_folder_dialog`).
pub fn open_panel_on_screen() -> bool {
    open_panel::open_panel_on_screen()
}

pub fn physical_memory_mb() -> u64 {
    process_info::physical_memory_mb()
}

pub fn os_version() -> String {
    process_info::os_version()
}

pub fn thermal_state() -> &'static str {
    process_info::thermal_state()
}

pub fn low_power_mode() -> bool {
    process_info::low_power_mode()
}

/// Put the three standard window buttons in moss's own cluster view, at the
/// geometry the chrome reconciler computed, and report what had to be undone.
///
/// See `macos/traffic_lights.rs`: moss owns the view the buttons
/// live in rather than racing AppKit on their frames. Pointers are passed as
/// `usize` so the seam stays free of AppKit types; `container_ptr` is the
/// `NSTitlebarContainerView` and `button_ptrs` are close / miniaturize / zoom
/// in cluster order. MUST be called on the main thread.
pub fn adopt_traffic_lights(
    container_ptr: usize,
    button_ptrs: [usize; 3],
    view_frame: (f64, f64, f64, f64),
    slot_frames: [(f64, f64, f64, f64); 3],
) -> crate::platform::TrafficLightAdoption {
    traffic_lights::adopt(container_ptr, button_ptrs, view_frame, slot_frames)
}

/// Hand the buttons back to AppKit for the duration of a fullscreen session.
/// MUST be called on the main thread.
pub fn release_traffic_lights(container_ptr: usize, button_ptrs: [usize; 3]) {
    traffic_lights::release(container_ptr, button_ptrs)
}

/// The starter picker's native snapshot: a WKWebView snapshot of a rect
/// within the `preview` webview (the main webview every guest iframe lives
/// in), for sourcing the watercolour leg's start print pixel-exactly — scroll
/// position included — instead of the poster/last-seen fallback
/// `watercolor/prints.ts` uses otherwise. The command that reaches it is
/// `onboarding::starters::starter_snapshot_rect`.
///
/// Snapshotting the COMPOSITED webview output (rather than reading pixels
/// out of the guest `<iframe>`'s own document via JS) is what sidesteps the
/// cross-origin restriction: WKWebView's own screenshot API has no same-
/// origin check, unlike `CanvasRenderingContext2D.drawImage` on a cross-
/// origin `<iframe>`, which throws.
///
/// Reaches WKWebView through `WebviewWindow::with_webview`'s
/// `PlatformWebview` handle and `objc2`/`objc2-web-kit`, like
/// `platform/macos/webview/cookies.rs` does for `WKWebsiteDataStore`.
mod starters_snapshot {
    use crate::platform::SnapshotRect;

    /// Clamp `rect` to the webview's own bounds (`bounds_w` x `bounds_h`, origin
    /// at 0,0) — a frame rect stale from a resize, or a caller's rounding error,
    /// must never ask WKWebView to snapshot outside its own view. Pure: the one
    /// part of this command a plain `cargo test` can see without a window.
    pub(super) fn clamp_rect(rect: SnapshotRect, bounds_w: f64, bounds_h: f64) -> SnapshotRect {
        let bounds_w = bounds_w.max(0.0);
        let bounds_h = bounds_h.max(0.0);
        let x = rect.x.max(0.0).min(bounds_w);
        let y = rect.y.max(0.0).min(bounds_h);
        let w = rect.w.max(0.0).min((bounds_w - x).max(0.0));
        let h = rect.h.max(0.0).min((bounds_h - y).max(0.0));
        SnapshotRect { x, y, w, h }
    }

    /// The `snapshotWidth` to ask WebKit for: the rect's own width in points, so
    /// the image is 1x. Left unset WebKit renders at the display's backing scale
    /// (1920x1760 for a 960x880 frame on a 2x display), which measured 200-310 ms
    /// plus the PNG encode for pixels the wash then downscales to CSS size anyway.
    pub(super) fn snapshot_width(rect: SnapshotRect) -> f64 {
        rect.w.round().max(1.0)
    }

    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{MainThreadMarker, NSDictionary, NSError, NSNumber};
    use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};
    use std::ptr::NonNull;
    use std::time::Duration;
    use tauri::Manager;

    /// Bridged to the caller through an mpsc channel, same shape as
    /// `platform/macos/webview/cookies.rs`'s own completion-handler pattern — the
    /// `with_webview` closure and the snapshot's own completion handler both
    /// run on the main thread, so this must never be called from it: the
    /// command hands it to a blocking worker, which just blocks on `rx` here.
    pub(super) fn snapshot(app: &tauri::AppHandle, rect: SnapshotRect) -> Result<Vec<u8>, String> {
        let webview = app
            .get_webview("preview")
            .ok_or_else(|| "preview webview not found".to_string())?;

        let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<u8>, String>>();

        webview
            .with_webview(move |platform_webview| {
                // SAFETY: with_webview's closure runs on the main thread,
                // and the pointer is WKWebView's own `self` for the
                // `preview` webview (wry's WryWebView is a WKWebView
                // subclass) — valid for the lifetime of this closure.
                let Some(ptr) = NonNull::new(platform_webview.inner() as *mut AnyObject) else {
                    let _ = tx.send(Err("preview webview has no native handle".to_string()));
                    return;
                };
                // SAFETY: `ptr` was just checked non-null above and points
                // at a live WKWebView for the duration of this closure.
                let wkwebview: &WKWebView = unsafe { ptr.cast().as_ref() };
                let Some(mtm) = MainThreadMarker::new() else {
                    let _ = tx.send(Err("not on main thread".to_string()));
                    return;
                };

                let bounds = wkwebview.frame();
                let clamped = clamp_rect(rect, bounds.size.width, bounds.size.height);
                if clamped.w <= 0.0 || clamped.h <= 0.0 {
                    let _ = tx.send(Err("snapshot rect is empty after clamping".to_string()));
                    return;
                }

                // SAFETY: `mtm` proves this is the main thread, which
                // `WKSnapshotConfiguration::new` (MainThreadOnly) requires.
                let config = unsafe { WKSnapshotConfiguration::new(mtm) };
                // SAFETY: `config` is freshly allocated and owned here; a
                // plain property setter.
                unsafe {
                    config.setRect(CGRect {
                        origin: CGPoint { x: clamped.x, y: clamped.y },
                        size: CGSize { width: clamped.w, height: clamped.h },
                    });
                    config.setSnapshotWidth(Some(&NSNumber::new_f64(snapshot_width(clamped))));
                }

                let reply = tx.clone();
                let requested = std::time::Instant::now();
                let handler = block2::RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
                    // SAFETY: WebKit hands this block either a valid NSImage
                    // or a valid NSError (never both null) per
                    // takeSnapshotWithConfiguration:completionHandler:'s own
                    // contract; both pointers are only read for this call.
                    if let Some(error) = unsafe { error.as_ref() } {
                        let message = error.localizedDescription();
                        let _ = reply.send(Err(format!("takeSnapshotWithConfiguration failed: {message}")));
                        return;
                    }
                    // SAFETY: same contract as above — error was null, so
                    // image is the valid pointer WebKit promises instead.
                    let Some(image) = (unsafe { image.as_ref() }) else {
                        let _ = reply.send(Err("takeSnapshotWithConfiguration returned no image and no error".to_string()));
                        return;
                    };
                    let encode_started = std::time::Instant::now();
                    let png = png_bytes(image);
                    log::debug!("starter snapshot: webkit ms={} png encode ms={}", requested.elapsed().as_millis(), encode_started.elapsed().as_millis());
                    let _ = reply.send(png);
                });

                // SAFETY: `config`/`handler` are both valid for this call;
                // WebKit retains what it needs from each internally.
                unsafe {
                    wkwebview.takeSnapshotWithConfiguration_completionHandler(Some(&config), &handler);
                }
            })
            .map_err(|e| format!("with_webview failed: {e}"))?;

        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| "starter_snapshot_rect timed out".to_string())?
    }

    fn png_bytes(image: &NSImage) -> Result<Vec<u8>, String> {
        let tiff = image
            .TIFFRepresentation()
            .ok_or_else(|| "snapshot image has no TIFF representation".to_string())?;
        let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)
            .ok_or_else(|| "snapshot image TIFF data did not decode".to_string())?;
        let props: Retained<NSDictionary<objc2_app_kit::NSBitmapImageRepPropertyKey, AnyObject>> = NSDictionary::new();
        // SAFETY: `NSBitmapImageFileType::PNG` is a valid storage type and
        // `props` (empty) is the correct dictionary type for this method.
        let png = unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }
            .ok_or_else(|| "PNG encoding failed".to_string())?;
        Ok(png.to_vec())
    }
}

mod liveness {
    use crate::platform::LivenessProbe;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::WKWebView;
    use std::ptr::NonNull;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;
    use tauri::Manager;

    pub(super) fn probe(app: &tauri::AppHandle, label: &str, probe: Arc<LivenessProbe>, seq: u64) -> bool {
        let Some(webview) = app.get_webview(label) else {
            return false;
        };
        webview
            .with_webview(move |platform_webview| {
                probe.dispatched.fetch_max(seq, Ordering::Relaxed);
                let Some(ptr) = NonNull::new(platform_webview.inner() as *mut AnyObject) else {
                    return;
                };
                // SAFETY: with_webview's closure runs on the main thread and
                // `ptr` is the live WKWebView behind `label` for its duration.
                let wkwebview: &WKWebView = unsafe { ptr.cast().as_ref() };
                // `_webProcessIdentifier` is WebKit SPI (a pid_t), so ask
                // before calling; a WebKit without it leaves the pid at 0.
                // SAFETY: respondsToSelector: is NSObject API on a live object.
                let has_pid: Bool = unsafe { msg_send![wkwebview, respondsToSelector: sel!(_webProcessIdentifier)] };
                if has_pid.as_bool() {
                    // SAFETY: the selector exists (checked above) and returns pid_t.
                    let pid: i32 = unsafe { msg_send![wkwebview, _webProcessIdentifier] };
                    probe.content_pid.store(pid, Ordering::Relaxed);
                }
                let answered = probe.clone();
                let handler = block2::RcBlock::new(move |_: *mut AnyObject, _: *mut NSError| {
                    answered.answered.fetch_max(seq, Ordering::Relaxed);
                });
                // SAFETY: the script and handler are valid for the call and
                // WebKit copies the block it keeps.
                unsafe {
                    wkwebview.evaluateJavaScript_completionHandler(&NSString::from_str("0"), Some(&handler));
                }
            })
            .is_ok()
    }
}

#[cfg(test)]
#[path = "macos/starters_snapshot_tests.rs"]
mod starters_snapshot_tests;

/// Bookmark data that finds `path` again after a rename or move.
pub fn make_bookmark(path: &Path) -> Option<Vec<u8>> {
    bookmark::make_bookmark(path)
}

/// Where a bookmark points now; `None` when its folder is gone or unmounted.
pub fn resolve_bookmark(data: &[u8]) -> Option<crate::platform::ResolvedBookmark> {
    bookmark::resolve_bookmark(data)
}

/// Place a child webview of a window. AppKit and WebView2 honour `set_bounds`
/// directly; the Linux sibling has to work around GTK.
pub fn set_child_webview_bounds(webview: &tauri::Webview, rect: tauri::Rect) -> tauri::Result<()> {
    webview.set_bounds(rect)
}

/// First placement of a child just made with `add_child`, which already
/// placed it here.
pub fn place_new_child_webview(_webview: &tauri::Webview, _rect: tauri::Rect) {}

/// Where a child webview sits now, in physical pixels.
pub fn child_webview_frame(
    webview: &tauri::Webview,
) -> Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)> {
    Some((webview.position().ok()?, webview.size().ok()?))
}

/// The process already writes to the terminal that started it.
pub fn attach_parent_console() {}

/// The terminal switch is Windows-only: no installer puts moss on Path here.
pub fn terminal_path_on() -> Option<bool> {
    None
}

pub fn set_terminal_path(_on: bool) -> Result<(), String> {
    Err("not available on this platform".into())
}

/// macOS keeps its own title bar, emptied (`TitleBarStyle::Overlay`).
pub fn adopt_client_titlebar(_window: &tauri::Window) {}

/// Only Linux desktops say where window buttons go.
pub fn read_window_button_layout() -> Option<String> {
    None
}

/// The link a drag in progress carries. Tauri's drag event reports only file
/// paths, so a link dragged from a browser arrives with none; AppKit keeps the
/// drag pasteboard readable until the next drag starts.
pub fn dragged_link() -> Option<String> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardNameDrag, NSPasteboardTypeString, NSPasteboardTypeURL};
    // SAFETY: AppKit's constant pasteboard names, valid for the process lifetime.
    let (name, url, text) = unsafe { (NSPasteboardNameDrag, NSPasteboardTypeURL, NSPasteboardTypeString) };
    let pasteboard = NSPasteboard::pasteboardWithName(name);
    let value = pasteboard.stringForType(url).or_else(|| pasteboard.stringForType(text))?;
    Some(value.to_string())
}

/// Read the idle main-frame URL without wry's nil-URL unwrap. Called only
/// inside `with_webview`, on the UI thread with a live native handle.
pub fn idle_webview_url(native: &tauri::webview::PlatformWebview) -> Option<String> {
    // SAFETY: Tauri supplies a WKWebView pointer valid throughout this callback.
    // Both the pointer and nullable Objective-C URL/string results are checked.
    unsafe {
        let view = native.inner().cast::<objc2_web_kit::WKWebView>().as_ref()?;
        // WKWebView.URL can be provisional while loading; it is not a commit.
        if view.isLoading() { return None; }
        view.URL()?.absoluteString().map(|url| url.to_string())
    }
}

/// Turn off fonts the person installed for a third-party page, as Safari does.
/// With them on, every cross-site navigation makes WebKit issue a sandbox
/// extension per font on the main thread while it prepares the new web
/// process, which can block the app for seconds per navigation.
/// A private WebKit setting: fine for notarized macOS builds, never an App Store one.
pub fn isolate_page_from_user_fonts(native: &tauri::webview::PlatformWebview) {
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{msg_send, sel};
    let Some(view) = std::ptr::NonNull::new(native.inner() as *mut AnyObject) else { return };
    // SAFETY: Tauri supplies a live WKWebView on the main thread. Its
    // configuration's WKPreferences is the page's own, and the private setter is
    // called only when it exists.
    unsafe {
        let view: &AnyObject = view.as_ref();
        let configuration: *mut AnyObject = msg_send![view, configuration];
        let Some(configuration) = configuration.as_ref() else { return };
        let preferences: *mut AnyObject = msg_send![configuration, preferences];
        let Some(preferences) = preferences.as_ref() else { return };
        let has: Bool = msg_send![preferences, respondsToSelector: sel!(_setShouldAllowUserInstalledFonts:)];
        if has.as_bool() {
            let _: () = msg_send![preferences, _setShouldAllowUserInstalledFonts: Bool::NO];
        } else {
            log::warn!(target: "plugin", "[browser-panel] WebKit has no user-font setting; page keeps the person's fonts");
        }
    }
}

/// Whether `park_webview` and `click_webview` work here.
pub fn webview_parks() -> bool { true }

/// Keep a webview out of sight with its page running (`parked`), or bring it
/// back. Alpha 0, not hidden: a hidden WKWebView clamps timers to 1 s and stops
/// animation frames, which stalls an editor being filled. Hidden from
/// accessibility while parked, and first responder handed back to the window.
pub fn park_webview(native: &tauri::webview::PlatformWebview, parked: bool) {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    let Some(view) = std::ptr::NonNull::new(native.inner() as *mut AnyObject) else { return };
    // SAFETY: Tauri supplies a live WKWebView (an NSView) on the main thread.
    unsafe {
        let view: &AnyObject = view.as_ref();
        let _: () = msg_send![view, setAlphaValue: if parked { 0.0f64 } else { 1.0f64 }];
        let _: () = msg_send![view, setAccessibilityHidden: Bool::new(parked)];
        if parked {
            give_focus_back(view);
        }
    }
}

/// Click a webview at (`x`, `y`) in CSS pixels from its top left, as the person
/// would: the page sees one trusted click, parked or not. Given to the view
/// itself, since a window that is not in front drops a click sent through it.
/// First responder goes back to the window after, so the person's keys never
/// reach a parked page.
pub fn click_webview(native: &tauri::webview::PlatformWebview, x: f64, y: f64) {
    // SAFETY: Tauri supplies a live WKWebView (an NSView) on the main thread.
    if let Some(view) = unsafe { (native.inner() as *const objc2_app_kit::NSView).as_ref() } {
        page::click(view, x, y);
    }
}

/// One move of a file dragged over a webview, parked or not: the page sees a
/// trusted drag, and the person's clipboard is not touched.
pub fn drag_webview(native: &tauri::webview::PlatformWebview, drag: super::FileDrag) {
    // SAFETY: Tauri supplies a live WKWebView (an NSView) on the main thread.
    if let Some(view) = unsafe { (native.inner() as *const objc2_app_kit::NSView).as_ref() } {
        page::drag(view, drag);
    }
}

/// SAFETY: `view` is a live NSView, on the main thread.
unsafe fn give_focus_back(view: &objc2::runtime::AnyObject) {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    // SAFETY: the caller's live NSView on the main thread; its window is nil-checked.
    unsafe {
        let window: *mut AnyObject = msg_send![view, window];
        if let Some(window) = window.as_ref() {
            let _: Bool = msg_send![window, makeFirstResponder: std::ptr::null::<AnyObject>()];
        }
    }
}

/// Close a webview's page and release its WebContent process now. A closed
/// WKWebView can outlive its Tauri webview, held by AppKit and WebKit, and
/// its page and process live as long as it does. `_close` is the WebKit SPI
/// Safari uses on a tab close.
pub(super) fn close_webview_page(native: &tauri::webview::PlatformWebview) {
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{msg_send, sel};
    let Some(view) = std::ptr::NonNull::new(native.inner() as *mut AnyObject) else { return };
    // SAFETY: Tauri supplies a live WKWebView for this callback, on the main thread;
    // `_close` takes and returns nothing, and is called only when the selector exists.
    unsafe {
        let view: &AnyObject = view.as_ref();
        let has_close: Bool = msg_send![view, respondsToSelector: sel!(_close)];
        if has_close.as_bool() {
            let _: () = msg_send![view, _close];
        }
    }
}
