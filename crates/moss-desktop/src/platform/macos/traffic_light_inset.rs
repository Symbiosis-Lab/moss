//! Installing the traffic-light inset: the native mechanism behind moss's traffic-light view.
//!
//! Two modules, one subject, split by what they own. [`super::traffic_lights`]
//! owns the VIEW — `MossTrafficLightsView`, its hover answer, its hit-testing,
//! the reparenting. This one owns the MECHANISM that drives it: reading the
//! live container and button sizes out of AppKit, handing the result to the
//! seam, keeping the level-triggered re-assert alive, and latching moss out of
//! the way for a fullscreen transition.
//!
//! The NUMBERS belong to neither. `system/window_chrome.rs` is the chrome owner and holds the measured constants
//! plus the two pure functions that turn them into frames; this module imports them and never
//! invents geometry of its own.
//!
//! Kept out of `system/window_chrome.rs` to stay under its 800-prod-line ratchet, and `platform/macos/` is
//! where the module tree already sends native chrome
//! mechanism. Six files under `platform/macos/` already reach back into
//! `crate::system` the same way.
//!
//! Everything here MUST run on the main thread.

use crate::system::window_chrome::{
    quiet_native_titlebar_now, titlebar_container, traffic_light_button_origin,
    traffic_light_slot_frame, traffic_lights_view_frame, TRAFFIC_LIGHT_BUTTON_HEIGHT,
};

/// Standard window buttons, in cluster order (0 = close, 1 = miniaturize,
/// 2 = zoom). Shared by the immediate apply and the drift observer.
#[cfg(target_os = "macos")]
const STANDARD_WINDOW_BUTTONS: [objc2_app_kit::NSWindowButton; 3] = [
    objc2_app_kit::NSWindowButton::CloseButton,
    objc2_app_kit::NSWindowButton::MiniaturizeButton,
    objc2_app_kit::NSWindowButton::ZoomButton,
];

// Per-window sentinels, all keyed by NSWindow pointer. `thread_local` because
// ALL traffic-light work is dispatched to the main thread, which also sidesteps
// `Retained`/AppKit's non-`Send`ness.
#[cfg(target_os = "macos")]
thread_local! {
    /// Windows that already have drift observers, so repeated inset calls —
    /// every reconcile, including the many a resize drag fires — never pile
    /// observers up. Install-once is safe because `main` and `launcher` are
    /// app-lifetime.
    static TRAFFIC_LIGHT_DRIFT_OBSERVED: std::cell::RefCell<std::collections::HashSet<usize>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
    /// Windows inside a fullscreen transition, and when the latch was set. A
    /// sticky latch, not a state read: `reconcile_chrome` runs on every
    /// `Resized` and picks its mode from the style-mask `FullScreen` bit, so one
    /// landing on the wrong side of that bit would now yank the buttons out of
    /// AppKit's fullscreen titlebar and leave a fullscreen window with no
    /// controls (before the view was moss-owned, the same misfire cost one `setFrameOrigin` and
    /// self-healed).
    ///
    /// The instant is what makes the latch safe to hold. See
    /// [`FULLSCREEN_LATCH_MAX`].
    static FULLSCREEN_TRANSITION: std::cell::RefCell<
        std::collections::HashMap<usize, std::time::Instant>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
    /// Windows whose adoption warning has already been logged.
    static ADOPTION_WARNED: std::cell::RefCell<std::collections::HashSet<usize>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
    /// Windows that have already reported AppKit moving the canonical origin
    /// the slots are calibrated against. Separate from [`ADOPTION_WARNED`]
    /// because a reparent is routine here and a recalibration is not.
    static RECALIBRATED: std::cell::RefCell<std::collections::HashSet<usize>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
    /// Windows whose button size has been measured into the log once.
    static BUTTON_SIZE_LOGGED: std::cell::RefCell<std::collections::HashSet<usize>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
}
/// How long a fullscreen-transition latch may stand before it is treated as
/// abandoned.
///
/// AppKit ships exactly four fullscreen notifications — `Will`/`DidEnter` and
/// `Will`/`DidExit` (verified in the macOS 26 SDK). The two FAILURE cases are
/// `NSWindowDelegate` methods, `-windowDidFailToEnterFullScreen:` and
/// `-windowDidFailToExitFullScreen:`, with **no notification at all**, and wry
/// owns the window's delegate. So a refused transition — another window already
/// animating, a Space reconfigured mid-flight — fires `WillEnter` and then
/// nothing, and a latch cleared only by notification would stand for the life
/// of the process. Since `apply_traffic_light_inset_now` bails on the latch,
/// that stranded the buttons at AppKit's default with no heal, permanently:
/// the original bug, made unrecoverable. This bound is the only mechanism
/// available for that path.
///
/// An order of magnitude above any real transition (~0.5s), so it cannot expire
/// mid-animation; and even if it did, the enter direction is harmless — AppKit
/// sets the style-mask `FullScreen` bit at `WillEnter`, so `chrome_for` already
/// declines the inset — while the exit direction is covered by `DidExit`, which
/// AppKit does guarantee follows `WillExit`.
#[cfg(target_os = "macos")]
const FULLSCREEN_LATCH_MAX: std::time::Duration = std::time::Duration::from_secs(10);
/// Is this window mid-fullscreen-transition? Expires an abandoned latch as a
/// side effect, which is the recovery path for a refused transition.
#[cfg(target_os = "macos")]
pub(crate) fn fullscreen_transition_active(win_ptr: usize) -> bool {
    FULLSCREEN_TRANSITION.with(|f| {
        let mut map = f.borrow_mut();
        match map.get(&win_ptr) {
            Some(set_at) if set_at.elapsed() < FULLSCREEN_LATCH_MAX => true,
            Some(_) => {
                map.remove(&win_ptr);
                log::warn!(
                    "[chrome] fullscreen transition never reported a result after {}s — \
                     releasing the traffic-light latch (a refused transition posts no \
                     notification; see FULLSCREEN_LATCH_MAX)",
                    FULLSCREEN_LATCH_MAX.as_secs()
                );
                false
            }
            None => false,
        }
    })
}
/// Put the three standard window buttons in moss's cluster view at the inset
/// `(x, y_from_top)` NOW, creating the view if this window has none yet.
///
/// Idempotent and cheap to repeat — `reconcile_chrome` calls it many times
/// during a resize drag, and a pass where nothing moved writes nothing, which is
/// also what lets the drift observers call it from AppKit's own frame-change
/// notification without looping. Container height and button size are both read
/// live, so neither a titlebar of another height nor a macOS that resizes the
/// discs can misplace the cluster. MUST run on the main thread.
#[cfg(target_os = "macos")]
pub(crate) fn apply_traffic_light_inset_now(ns_window: &objc2_app_kit::NSWindow, x: f64, y_from_top: f64) {
    let win_ptr = ns_window as *const objc2_app_kit::NSWindow as usize;
    if fullscreen_transition_active(win_ptr) {
        return;
    }
    let Some(container) = titlebar_container(ns_window) else {
        return;
    };
    let Some((button_ptrs, buttons)) = standard_window_buttons(ns_window) else {
        return;
    };

    // Largest of the three, so the view bounds every one of them.
    let (mut w, mut h) = (0.0f64, 0.0f64);
    for b in &buttons {
        let size = b.frame().size;
        w = w.max(size.width);
        h = h.max(size.height);
    }
    if w <= 0.0 || h <= 0.0 {
        // Not realized yet — fall back rather than collapse the view to nothing.
        // The disc is square, so the one measured constant serves both axes.
        w = TRAFFIC_LIGHT_BUTTON_HEIGHT;
        h = TRAFFIC_LIGHT_BUTTON_HEIGHT;
    }
    if BUTTON_SIZE_LOGGED.with(|c| c.borrow_mut().insert(win_ptr)) {
        log::info!("[chrome] standard window button measures {w:.1}x{h:.1}pt");
        debug_assert!(
            (h - TRAFFIC_LIGHT_BUTTON_HEIGHT).abs() < 1.0,
            "button is {h}pt tall, not {TRAFFIC_LIGHT_BUTTON_HEIGHT}: the top \
             inset still lands at TRAFFIC_LIGHT_Y (the height cancels), but the \
             discs are a different size, so the cluster no longer sits where it \
             was calibrated against moss's HTML titlebar"
        );
    }

    // Height of the CONTAINER, where the old code used `NSTitlebarView`. The
    // height cancels out of both formulas, so the swap cannot move anything by
    // itself — but pixel identity does now additionally rest on the two views'
    // top edges coinciding, which is true today and only checkable on device.
    let container_height = container.frame().size.height;
    let view_frame = traffic_lights_view_frame(container_height, x, y_from_top, w, h);
    // AppKit's canonical origin for each button, READ rather than assumed.
    // Nothing in moss writes a button's origin any more, so whatever sits there
    // now is AppKit's own value — and the slot's job is to cancel exactly that
    // value out. Re-reading it every call is what makes the design survive an
    // AppKit that changes its mind about (9,9)/(32,9)/(55,9) in some future
    // macOS: the slot simply lands somewhere else and the disc does not move.
    let mut slot_frames = [(0.0f64, 0.0f64, 0.0f64, 0.0f64); 3];
    for (i, slot) in slot_frames.iter_mut().enumerate() {
        let canonical = buttons[i].frame().origin;
        *slot = traffic_light_slot_frame(
            traffic_light_button_origin(i),
            (canonical.x, canonical.y),
            w,
            h,
        );
    }
    let container_ptr = &*container as *const objc2_app_kit::NSView as usize;

    let report =
        crate::platform::adopt_traffic_lights(container_ptr, button_ptrs, view_frame, slot_frames);

    // Two different facts, and only one of them is bad news. Both once per
    // window, so a tug-of-war cannot flood the log.
    //
    // `reparented` — AppKit pulled a button back into `NSTitlebarView`. Measured
    // and expected on macOS 26.5; the slot's `-willRemoveSubview:` reclaims it
    // on the next runloop pass. Worth recording that it is still happening,
    // because the day it stops, the reclaim hook is dead code.
    //
    // `repositioned` — a slot had to MOVE after its first install, which can
    // only mean AppKit changed the canonical origin this design cancels out.
    // That is the premise shifting, and it is the one to hear about.
    if report.reparented && ADOPTION_WARNED.with(|w| w.borrow_mut().insert(win_ptr)) {
        log::info!(
            "[chrome] AppKit still takes the traffic lights back out of moss's \
             slots on this macOS; the reclaim hook is carrying it"
        );
    }
    if report.repositioned && RECALIBRATED.with(|w| w.borrow_mut().insert(win_ptr)) {
        log::warn!(
            "[chrome] AppKit moved the canonical traffic-light origin after \
             install — the slots have been recalibrated to match, but verify the \
             discs on this macOS"
        );
    }
}
/// The three buttons in cluster order: raw pointers for the platform seam, plus
/// the retained handles keeping them alive across the call.
#[cfg(target_os = "macos")]
pub(crate) fn standard_window_buttons(
    ns_window: &objc2_app_kit::NSWindow,
) -> Option<([usize; 3], Vec<objc2::rc::Retained<objc2_app_kit::NSButton>>)> {
    let mut buttons = Vec::with_capacity(3);
    let mut ptrs = [0usize; 3];
    for (i, &button_type) in STANDARD_WINDOW_BUTTONS.iter().enumerate() {
        let button = ns_window.standardWindowButton(button_type)?;
        ptrs[i] = &*button as *const objc2_app_kit::NSButton as usize;
        buttons.push(button);
    }
    Some((ptrs, buttons))
}
/// macOS owns the window buttons in fullscreen: hand them back at
/// `WillEnterFullScreen`, take them again only once the exit animation has
/// finished, never in between (see `FULLSCREEN_TRANSITION`).
#[cfg(target_os = "macos")]
pub(crate) fn traffic_lights_begin_fullscreen_transition(win_ptr: usize) {
    FULLSCREEN_TRANSITION.with(|f| {
        f.borrow_mut().insert(win_ptr, std::time::Instant::now());
    });
    // SAFETY: main thread; the main window is app-lifetime.
    let Some(ns_window) = (unsafe {
        objc2::rc::Retained::retain(win_ptr as *mut objc2_app_kit::NSWindow)
    }) else {
        return;
    };
    let Some(container) = titlebar_container(&ns_window) else {
        return;
    };
    let Some((button_ptrs, _keepalive)) = standard_window_buttons(&ns_window) else {
        return;
    };
    let container_ptr = &*container as *const objc2_app_kit::NSView as usize;
    crate::platform::release_traffic_lights(container_ptr, button_ptrs);
}
/// Drop the latch WITHOUT taking the cluster back — the `DidEnterFullScreen`
/// half. macOS owns the buttons for as long as the window is fullscreen, so
/// there is nothing to adopt; the point is that the latch must not outlive the
/// transition it guards. Leaving it set is what made a refused exit later on
/// unrecoverable.
#[cfg(target_os = "macos")]
pub(crate) fn traffic_lights_settle_fullscreen_transition(win_ptr: usize) {
    FULLSCREEN_TRANSITION.with(|f| {
        f.borrow_mut().remove(&win_ptr);
    });
}
/// The other end of `traffic_lights_begin_fullscreen_transition`: the exit
/// animation is over, so moss takes the cluster back.
#[cfg(target_os = "macos")]
pub(crate) fn traffic_lights_end_fullscreen_transition(win_ptr: usize) {
    traffic_lights_settle_fullscreen_transition(win_ptr);
    // SAFETY: as above.
    let Some(ns_window) = (unsafe {
        objc2::rc::Retained::retain(win_ptr as *mut objc2_app_kit::NSWindow)
    }) else {
        return;
    };
    apply_traffic_light_inset_now(
        &ns_window,
        crate::system::utils::TRAFFIC_LIGHT_X,
        crate::system::utils::TRAFFIC_LIGHT_Y,
    );
}
/// Install the level-triggered re-assert, ONCE per window. AppKit re-lays-out
/// the standard buttons on any titlebar layout pass — notably a deferred one
/// landing ~200ms after a child WKWebView is added on folder switch, long
/// after the last edge-triggered reconcile. Since moss owns the view they live
/// in, a firing observer is
/// mostly evidence rather than repair; it stays because it costs nothing, it
/// covers a macOS that reaches in anyway, and it carries the decoration heal.
/// Skips while fullscreen (macOS owns the buttons there).
///
/// The observers are app-lifetime and never removed (`main`/`launcher` are
/// never destroyed). `NSNotificationCenter` strongly retains a
/// block-observer token until `removeObserver:`, so we `std::mem::forget` ours
/// to make that permanence explicit — the classic "block observer lives until
/// you remove it" footgun, here intentional, at one leaked refcount per button.
///
/// Records its install-once sentinel ONLY after attaching ≥1 observer, so a
/// first call made before the buttons are realized retries rather than silently
/// disabling the re-assert.
#[cfg(target_os = "macos")]
pub(crate) fn install_traffic_light_drift_observers(
    win_ptr: usize,
    x: f64,
    y_from_top: f64,
    quiet_titlebar: bool,
) {
    // Install-once: bail if this window already has observers. Do NOT record
    // the sentinel here — only after ≥1 observer is genuinely attached below.
    let already = TRAFFIC_LIGHT_DRIFT_OBSERVED.with(|s| s.borrow().contains(&win_ptr));
    if already {
        return;
    }

    use block2::RcBlock;
    use core::ptr::NonNull;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSWindow, NSWindowStyleMask};
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};

    let ns_window: Retained<NSWindow> =
        unsafe { Retained::retain(win_ptr as *mut NSWindow).unwrap() };
    let center = unsafe { NSNotificationCenter::defaultCenter() };
    let name = NSString::from_str("NSViewFrameDidChangeNotification");

    let mut attached = 0usize;
    for &button_type in STANDARD_WINDOW_BUTTONS.iter() {
        let Some(button) = ns_window.standardWindowButton(button_type) else {
            continue;
        };
        // Buttons don't post frame-change notifications by default.
        button.setPostsFrameChangedNotifications(true);
        // Bound to THIS button object for the window's lifetime. AppKit
        // REPOSITIONS the standard buttons on a titlebar layout pass (the drift
        // this heals) rather than replacing them, so the object identity stays
        // valid; a hypothetical future that swaps the button instances would
        // need re-registration (guarded by the retry: this window would not be
        // in the sentinel set if its buttons were absent at install time).
        let button_obj: &AnyObject = &button;

        let block = RcBlock::new(move |_n: NonNull<NSNotification>| {
            // Re-retain the window on the main thread (app-lifetime).
            let w: Retained<NSWindow> =
                unsafe { Retained::retain(win_ptr as *mut NSWindow).unwrap() };
            // This notification IS the deferred titlebar layout pass. AppKit may
            // have re-shown its titlebar decoration in the same pass that moved
            // the buttons, so heal both here. Unlike the inset, this applies in
            // fullscreen too (`chrome_for` quiets the titlebar in every mode),
            // so it runs BEFORE the fullscreen bail-out below.
            if quiet_titlebar {
                quiet_native_titlebar_now(&w);
            }
            // macOS manages the buttons in fullscreen — never fight it there.
            let is_fullscreen = w.styleMask().0 & NSWindowStyleMask::FullScreen.0 != 0;
            if is_fullscreen {
                return;
            }
            apply_traffic_light_inset_now(&w, x, y_from_top);
        });

        // object: the specific button → the block fires only for its frame
        // changes. queue: None → runs synchronously on the posting (main)
        // thread, so the heal lands in the same layout pass that moved it.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(&name),
                Some(button_obj),
                None,
                &block,
            )
        };
        // Intentional permanent registration — see doc comment. The center
        // owns the observer; forgetting our handle guarantees no drop ever
        // releases/removes it.
        std::mem::forget(token);
        attached += 1;
    }

    // The decoration needs triggers of its OWN: the button observers above stop
    // firing once the buttons are out of AppKit's reach, but
    // `_NSTitlebarDecorationView.isHidden` is still a value AppKit writes on the
    // deferred titlebar pass, and a returning dark-theme hairline is invisible
    // to every check aimed at the buttons.
    //
    // Two triggers, because they fail in different directions:
    //
    // 1. The titlebar CONTAINER's own frame-change notification. AppKit lays the
    //    container out in the same pass that re-shows the decoration, so this
    //    fires SYNCHRONOUSLY inside that pass. It is the real level-trigger.
    // 2. `NSWindowDidUpdateNotification`. Posted from `-[NSApplication
    //    updateWindows]`, i.e. AFTER an event is dispatched — so it is at best
    //    one pass late and is not posted at all for a purely timer- or
    //    CATransaction-driven pass with no event behind it. Not a substitute
    //    for (1); it is the backstop for a pass that relaid the decoration
    //    without resizing the container.
    //
    // Neither is a guarantee — AppKit publishes no contract that the decoration
    // pass touches either. Verify by sampling the top edge at +0.5s and +1.5s
    // after a folder switch via `screencapture`, which generates no in-process
    // events.
    if attached > 0 && quiet_titlebar {
        let quiet_block = RcBlock::new(move |_n: NonNull<NSNotification>| {
            let w: Retained<NSWindow> =
                unsafe { Retained::retain(win_ptr as *mut NSWindow).unwrap() };
            quiet_native_titlebar_now(&w);
        });
        if let Some(container) = titlebar_container(&ns_window) {
            container.setPostsFrameChangedNotifications(true);
            let container_obj: &AnyObject = &container;
            let token = unsafe {
                center.addObserverForName_object_queue_usingBlock(
                    Some(&name),
                    Some(container_obj),
                    None,
                    &quiet_block,
                )
            };
            std::mem::forget(token);
        }
        let update_name = NSString::from_str("NSWindowDidUpdateNotification");
        let window_obj: &AnyObject = &ns_window;
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(&update_name),
                Some(window_obj),
                None,
                &quiet_block,
            )
        };
        // Permanent registration, same rationale as the per-button tokens.
        std::mem::forget(token);
    }

    // Only now — with observers genuinely attached — mark this window done.
    // If the buttons weren't realized yet (attached == 0), leave it unrecorded
    // so the next inset call retries instead of silently disabling the heal.
    if attached > 0 {
        TRAFFIC_LIGHT_DRIFT_OBSERVED.with(|s| {
            s.borrow_mut().insert(win_ptr);
        });
    }
}
