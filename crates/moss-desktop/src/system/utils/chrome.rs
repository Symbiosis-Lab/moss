//! Native window chrome, split out of `system/utils.rs`.

#[cfg(target_os = "macos")]
use tauri::Manager;

/// Titlebar height in logical pixels. Single source of truth.
/// The CSS variable `--moss-titlebar-height` is set authoritatively at webview
/// init from this value (see `generate_shell_init_script`); the tokens.css
/// definition is only a fallback for browser-preview of the stylesheet alone.
pub const TITLEBAR_HEIGHT: f64 = 48.0;

/// Traffic-light insets: distance from the window's left and top edges to the
/// top-left of the visible disc cluster. Tuned for the 48px titlebar with its
/// 36px pill — the discs are 14pt, so 18 puts their centres at y=25 against the
/// pill's 24.
///
/// X and Y are NOT equal, and that is not an oversight. They were both 20 until
/// moss took over the button view, which also set a `TRAFFIC_LIGHT_BUTTON_HEIGHT` of 12 against a disc that
/// measures 14 — two errors whose sum was the correct 18pt rendered inset. The
/// pair was re-encoded to true values at identical pixels, which necessarily
/// broke the symmetry. Restoring it moves the cluster 2pt down.
///
/// The old comment here described Tauri's `trafficLightPosition` API, which
/// anchors a padded bounding box rather than the disc — moss stopped going
/// through that API and writes the frames itself, so the "~3px inside the
/// anchor" it compensated for has not existed for some time.
pub const TRAFFIC_LIGHT_X: f64 = 20.0;
pub const TRAFFIC_LIGHT_Y: f64 = 18.0;

/// Window corner radius in logical pixels. macOS rounds the native window to it
/// (`set_window_corner_radius`); Windows 11 and GTK's client-side frame round at
/// 8 px themselves. The init script hands it to the webviews as
/// `--moss-window-radius`, so modals match the frame they sit in.
#[cfg(target_os = "macos")]
pub const WINDOW_CORNER_RADIUS: f64 = 24.0;
#[cfg(not(target_os = "macos"))]
pub const WINDOW_CORNER_RADIUS: f64 = 8.0;

/// Re-apply titleVisibility = .hidden on macOS.
///
/// Adding a child WKWebView causes Wry to call setTitlebarSeparatorStyle,
/// which can reset titleVisibility from .hidden back to .visible.
/// Call this after any `window.add_child()`.
///
/// Safe to call from any thread — internally dispatches to the main thread.
#[cfg(target_os = "macos")]
pub fn reapply_hidden_title(window: &tauri::Window) {
    let window = window.clone();
    let app = window.app_handle().clone();
    if let Err(e) = app.run_on_main_thread(move || {
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::rc::Retained;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2_app_kit::{NSWindow, NSWindowTitleVisibility};
        if let Ok(ns_window_ptr) = window.ns_window() {
            let ns_window: Retained<NSWindow> = unsafe {
                Retained::retain(ns_window_ptr as *mut NSWindow).unwrap()
            };
            ns_window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        }
    }) {
        log::warn!("Failed to dispatch hidden title update: {e}");
    }
}

/// Set the macOS window's opacity, plus the matching window background color.
/// Owned here so the reconciler is the single applicator. Safe from any thread —
/// dispatches to the main thread internally.
///
/// A NON-opaque window is what makes the native shadow/edge follow the rounded
/// CALayer silhouette: an opaque window's shadow always traces the rectangular
/// system-radius frame, leaving the hairline corner outline. When non-opaque we
/// clear the window background so the corner pixels OUTSIDE the `masksToBounds`
/// clip are truly transparent; inside it the content view's layer carries the
/// shell's colour ([`paint_backing`]). Opaque mode restores `windowBackgroundColor`.
///
/// Mode-gated by `window_chrome::chrome_for`: windowed = non-opaque (rounded
/// shadow), fullscreen = opaque. `reconcile_chrome` re-applies this on the
/// fullscreen transition's `Resized` events, which carries the window opaque
/// through the transition. If a half-fullscreen lockup recurs, the fix is an
/// atomic fullscreen-transition queue (Firefox bug 1631735 / Electron PR 25470),
/// NOT tauri's `transparent: true` private-API path, which squares the corners.
#[cfg(target_os = "macos")]
pub fn set_window_opaque(window: &tauri::Window, opaque: bool) {
    let window = window.clone();
    let app = window.app_handle().clone();
    if let Err(e) = app.run_on_main_thread(move || {
        if let Some(ns_window) = ns_window(&window) {
            set_opacity(&ns_window, opaque);
        }
    }) {
        log::warn!("Failed to dispatch set_window_opaque: {e}");
    }
}

/// Put the shell's colour ([`crate::infra::app_config::shell_background`]) under
/// every webview. Call where that colour can change: window creation, the
/// person's theme choice, the OS theme. The layer keeps it through fullscreen.
#[cfg(target_os = "macos")]
pub fn paint_backing(window: &tauri::Window) {
    let backing = crate::infra::app_config::shell_background(window);
    let window = window.clone();
    let app = window.app_handle().clone();
    if let Err(e) = app.run_on_main_thread(move || {
        if let Some(ns_window) = ns_window(&window) {
            fill_backing(&ns_window, backing);
        }
    }) {
        log::warn!("Failed to dispatch paint_backing: {e}");
    }
}

#[cfg(target_os = "macos")]
// allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
// allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
use objc2_app_kit::NSWindow;

#[cfg(target_os = "macos")]
fn ns_window(window: &tauri::Window) -> Option<Retained<NSWindow>> {
    let ptr = window.ns_window().ok()?;
    // SAFETY: tauri hands out a valid NSWindow pointer for a live window.
    unsafe { Retained::retain(ptr as *mut NSWindow) }
}

/// MUST run on the main thread.
#[cfg(target_os = "macos")]
pub fn set_opacity(ns_window: &NSWindow, opaque: bool) {
    // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
    use objc2_app_kit::NSColor;
    // SAFETY: ns_window is a valid NSWindow on the main thread; `setBackgroundColor:`
    // retains the colour.
    unsafe {
        ns_window.setOpaque(opaque);
        let bg = if opaque {
            NSColor::windowBackgroundColor()
        } else {
            NSColor::clearColor()
        };
        ns_window.setBackgroundColor(Some(&bg));
    }
}

/// Core Graphics' colour, only ever handled by pointer.
#[cfg(target_os = "macos")]
#[repr(C)]
struct CGColor {
    _opaque: [u8; 0],
}

#[cfg(target_os = "macos")]
// SAFETY: CGColorRef is a pointer to the opaque struct CGColor.
unsafe impl objc2::encode::RefEncode for CGColor {
    const ENCODING_REF: objc2::encode::Encoding =
        objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGColor", &[]));
}

/// The content view's layer carries `backing` inside the rounded mask, so a
/// stretch no webview draws (the action panel's slot while its page is hidden or
/// parked) is the shell's colour, never the desktop behind a non-opaque window.
/// MUST run on the main thread.
#[cfg(target_os = "macos")]
pub fn fill_backing(ns_window: &NSWindow, backing: tauri::window::Color) {
    // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
    use objc2::msg_send;
    // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
    use objc2::runtime::AnyObject;
    // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
    use objc2_app_kit::NSColor;
    // SAFETY: ns_window is a valid NSWindow on the main thread. The CGColor is
    // owned by `fill`, which outlives the call that hands it to the layer.
    unsafe {
        let Some(content) = ns_window.contentView() else { return };
        content.setWantsLayer(true);
        let layer: *mut AnyObject = msg_send![&*content, layer];
        if layer.is_null() {
            return;
        }
        let tauri::window::Color(r, g, b, a) = backing;
        let fill = NSColor::colorWithSRGBRed_green_blue_alpha(
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
            f64::from(a) / 255.0,
        );
        let cg: *const CGColor = msg_send![&*fill, CGColor];
        let _: () = msg_send![layer, setBackgroundColor: cg];
    }
}

/// Observe macOS fullscreen WILL-change notifications so the frontend can move
/// chrome (e.g. the corner Edit button) at the START of the transition — before
/// macOS reveals/hides the traffic lights. Without this, on EXIT the lights
/// appear before the Resized-driven `FullscreenChanged` lands, briefly
/// overlapping the corner Edit button. Registered ONCE at shell creation; the
/// observer tokens are leaked for the app lifetime (the main window is never
/// destroyed). The existing `FullscreenChanged` (Resized) path remains
/// the backstop — this only ADDS an earlier signal.
///
/// Emits the typed `MossEvent::FullscreenWillChange { will_be_fullscreen }`
/// (`true` = will enter, `false` = will exit) over the moss event channel.
/// Filtered to OUR `ns_window` via the notification's `object:` so other
/// windows' transitions are ignored.
///
/// Safe to call from any thread — dispatches to the main thread internally
/// (AppKit + NSNotificationCenter require main-thread access).
#[cfg(target_os = "macos")]
pub fn observe_fullscreen_transitions(window: &tauri::Window) {
    let app = window.app_handle().clone();
    let window = window.clone();
    if let Err(e) = app.clone().run_on_main_thread(move || {
        use block2::RcBlock;
        use core::ptr::NonNull;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::rc::Retained;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::runtime::AnyObject;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2_app_kit::{NSWindow, NSWindowButton};
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};

        let Ok(ns_window_ptr) = window.ns_window() else {
            log::warn!("[fullscreen-observe] window.ns_window() unavailable");
            return;
        };
        let ns_window: Retained<NSWindow> =
            unsafe { Retained::retain(ns_window_ptr as *mut NSWindow).unwrap() };
        // Filter notifications to OUR window only (object: arg). `NSWindow`
        // derefs to `AnyObject`, which is the type the API expects.
        let ns_window_obj: &AnyObject = &ns_window;

        let center = unsafe { NSNotificationCenter::defaultCenter() };

        // Build one block per direction. Each emits a typed MossEvent::FullscreenWillChange
        // with the appropriate bool. The block arg type (`NonNull<NSNotification>`)
        // is the standard `RcBlock` callback shape.
        // Window pointer as a Send `usize` so the blocks can re-retain the
        // NSWindow on the main thread when they fire (the window is never
        // destroyed — so the pointer stays valid for the app lifetime).
        let win_ptr = ns_window_ptr as usize;

        let app_enter = app.clone();
        let enter_block = RcBlock::new(move |_n: NonNull<NSNotification>| {
            // Hand the buttons back to AppKit BEFORE it starts the transition,
            // and latch the "do not adopt" flag for its whole duration. macOS
            // owns the window controls in fullscreen; moss's cluster view stands
            // down until DidExit.
            crate::system::window_chrome::traffic_lights_begin_fullscreen_transition(win_ptr);
            // INFO, not debug: a Send Logs upload needs each transition on record.
            log::info!("[fullscreen] will enter (is_fullscreen=true)");
            crate::events::emit_moss_event(&app_enter, crate::events::MossEvent::FullscreenWillChange { will_be_fullscreen: true });
        });
        const TRAFFIC_LIGHTS: [NSWindowButton; 3] = [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ];

        let app_exit = app.clone();
        let exit_block = RcBlock::new(move |_n: NonNull<NSNotification>| {
            // Re-latch: a reconcile landing mid-exit reads the style mask, and
            // the FullScreen bit clears partway through the animation. Cleared
            // by DidExit below, which AppKit guarantees follows.
            crate::system::window_chrome::traffic_lights_begin_fullscreen_transition(win_ptr);
            // Hide the native traffic lights SYNCHRONOUSLY here — we are on the
            // main thread inside the notification callback, so this beats macOS's
            // own reveal. The Edit-button move (below) is webview/IPC-driven and
            // inherently trails the native reveal; hiding the lights until the
            // transition finishes (DidExit) is the only way to avoid the brief
            // overlap. Re-shown by the DidExit observer once the button has moved.
            unsafe {
                let w: Retained<NSWindow> = Retained::retain(win_ptr as *mut NSWindow).unwrap();
                for &btn in TRAFFIC_LIGHTS.iter() {
                    if let Some(b) = w.standardWindowButton(btn) {
                        b.setHidden(true);
                    }
                }
            }
            log::info!("[fullscreen] will exit (is_fullscreen=false)");
            crate::events::emit_moss_event(&app_exit, crate::events::MossEvent::FullscreenWillChange { will_be_fullscreen: false });
        });

        // DidExit fires at the END of the exit animation, by which point the
        // Edit button has long since moved. Re-show the traffic lights here so
        // they reappear in the now-vacated corner — no overlap. DidExit reliably
        // follows WillExit (AppKit contract), so the hide can't get stuck.
        let app_did_exit = app.clone();
        let did_exit_block = RcBlock::new(move |_n: NonNull<NSNotification>| {
            unsafe {
                let w: Retained<NSWindow> = Retained::retain(win_ptr as *mut NSWindow).unwrap();
                for &btn in TRAFFIC_LIGHTS.iter() {
                    if let Some(b) = w.standardWindowButton(btn) {
                        b.setHidden(false);
                    }
                }
            }
            // Unlatch and take the cluster back. Order matters: un-hide first so
            // the buttons are visible when they land in moss's view, and adopt
            // only now that the animation is over.
            crate::system::window_chrome::traffic_lights_end_fullscreen_transition(win_ptr);
            log::info!("[fullscreen] did exit (is_fullscreen=false)");
            // This IS the completion signal `hide_main` waits on when a hide
            // was requested while the window was fullscreen: a
            // no-op unless one is actually pending. Must run AFTER the traffic
            // lights are shown above, or a hide landing here would hide a
            // window that briefly had its lights visible for one frame.
            crate::system::window_controller::complete_pending_main_hide(&app_did_exit);
        });

        // The enter transition's other end. Nothing to adopt — macOS owns the
        // buttons for the whole time the window is fullscreen — but the latch
        // must not outlive the transition it guards, or a later refused EXIT
        // finds it already stuck and the buttons never come back.
        let did_enter_block = RcBlock::new(move |_n: NonNull<NSNotification>| {
            crate::system::window_chrome::traffic_lights_settle_fullscreen_transition(win_ptr);
            log::info!("[fullscreen] did enter (is_fullscreen=true)");
        });

        let enter_name = NSString::from_str("NSWindowWillEnterFullScreenNotification");
        let did_enter_name = NSString::from_str("NSWindowDidEnterFullScreenNotification");
        let exit_name = NSString::from_str("NSWindowWillExitFullScreenNotification");
        let did_exit_name = NSString::from_str("NSWindowDidExitFullScreenNotification");

        unsafe {
            // queue: None → block runs synchronously on the posting (main)
            // thread, which is what we want for an immediate chrome move.
            let enter_token = center.addObserverForName_object_queue_usingBlock(
                Some(&enter_name),
                Some(ns_window_obj),
                None,
                &enter_block,
            );
            let exit_token = center.addObserverForName_object_queue_usingBlock(
                Some(&exit_name),
                Some(ns_window_obj),
                None,
                &exit_block,
            );
            let did_enter_token = center.addObserverForName_object_queue_usingBlock(
                Some(&did_enter_name),
                Some(ns_window_obj),
                None,
                &did_enter_block,
            );
            let did_exit_token = center.addObserverForName_object_queue_usingBlock(
                Some(&did_exit_name),
                Some(ns_window_obj),
                None,
                &did_exit_block,
            );
            // Leak the observer tokens for the app lifetime. The center holds only
            // a zeroing-weak reference to each token; dropping the `Retained` here
            // would `release` it to refcount 0, dealloc the live observer, and free
            // the captured block — a use-after-free the next time the notification
            // fires. The main window is never destroyed, so app-lifetime
            // ownership is correct and there is nothing to clean up.
            std::mem::forget(enter_token);
            std::mem::forget(exit_token);
            std::mem::forget(did_enter_token);
            std::mem::forget(did_exit_token);
        }
    }) {
        log::warn!("Failed to register fullscreen transition observers: {e}");
    }
}

/// Apply rounded corners to the macOS window via NSView's CALayer.
///
/// Two surfaces are clipped with `titleBarStyle: Overlay` — see the two
/// numbered blocks below. The THIRD surface in this story, the
/// `NSTitlebarContainerView` (a **sibling** of contentView under
/// `_NSThemeFrame`, not a descendant), is not clipped here: clipping it would
/// clip the traffic lights. Silencing what it paints — its layer background AND
/// the top-edge highlight of `_NSTitlebarDecorationView` — is one concern with
/// one owner, `window_chrome::neutralize_native_titlebar`, which
/// `reconcile_chrome` applies alongside this function.
///
/// Paired config in `tauri.conf.json`: `"transparent": false, "shadow": false`.
/// We set shadow here with `setHasShadow:YES` so macOS draws it following the
/// rounded silhouette (the CALayer clips define the shape).
///
/// Refs: tauri/issues/14165, tauri/issues/9287, Wry src/wkwebview/class/wry_web_view_parent.rs.
///
/// Safe to call from any thread — internally dispatches to the main thread.
#[cfg(target_os = "macos")]
pub fn set_window_corner_radius(window: &tauri::Window, radius: f64) {
    let window = window.clone();
    let app = window.app_handle().clone();
    if let Err(e) = app.run_on_main_thread(move || {
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::msg_send;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::rc::Retained;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::runtime::AnyObject;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2_app_kit::NSWindow;

        let Ok(ns_window_ptr) = window.ns_window() else {
            log::warn!("[corner-radius] window.ns_window() unavailable");
            return;
        };
        let ns_window: Retained<NSWindow> = unsafe {
            Retained::retain(ns_window_ptr as *mut NSWindow).unwrap()
        };

        unsafe {
            // The CALayer clips below are load-bearing in BOTH opacity modes:
            // they shape the rounded corners (windowed) and tame the
            // NSTitlebarContainerView/_NSThemeFrame default-radius artifacts.
            // Opacity itself is MODE-GATED and owned by `set_window_opaque`
            // (windowed = non-opaque so this shadow follows the rounded
            // silhouette; fullscreen = opaque), applied by the reconciler.
            ns_window.setHasShadow(true);

            // Surface 1: contentView layer (Wry's WryWebViewParent).
            if let Some(content_view) = ns_window.contentView() {
                content_view.setWantsLayer(true);
                let layer: *mut AnyObject = msg_send![&*content_view, layer];
                if !layer.is_null() {
                    let _: () = msg_send![layer, setCornerRadius: radius];
                    let _: () = msg_send![layer, setMasksToBounds: true];
                }

                // Surface 2: _NSThemeFrame (contentView's superview). This is
                // the top-level view of the NSWindow and contains both the
                // contentView AND the titlebar container. Without clipping
                // it, macOS still draws the default (~10px) frame outline as
                // a visible thin line near the top of the window.
                if let Some(theme_frame) = content_view.superview() {
                    theme_frame.setWantsLayer(true);
                    let tf_layer: *mut AnyObject = msg_send![&*theme_frame, layer];
                    if !tf_layer.is_null() {
                        let _: () = msg_send![tf_layer, setCornerRadius: radius];
                        let _: () = msg_send![tf_layer, setMasksToBounds: true];
                    }
                }
            } else {
                log::warn!("[corner-radius] contentView is None");
            }

            // Force macOS to recompute the window shadow based on the new
            // rounded silhouette.
            let _: () = msg_send![&*ns_window, invalidateShadow];
        }
    }) {
        log::warn!("Failed to dispatch corner radius update: {e}");
    }
}

/// Compute the initial main-window size: 90% of the primary monitor, capped
/// at 1600x1000 and floored at 800x600. Cross-platform. Extracted so the
/// window controller and any legacy caller share one source.
pub(crate) fn initial_window_size(app: &tauri::AppHandle) -> (f64, f64) {
    app.primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| {
            let size = monitor.size();
            let scale = monitor.scale_factor();
            let logical_w = size.width as f64 / scale;
            let logical_h = size.height as f64 / scale;
            let w = (logical_w * 0.9).min(1600.0).max(800.0);
            let h = (logical_h * 0.9).min(1000.0).max(600.0);
            (w, h)
        })
        .unwrap_or((1200.0, 800.0))
}
