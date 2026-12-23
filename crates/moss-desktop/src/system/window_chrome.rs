//! Single source of truth for moss's macOS window chrome.
//!
//! `WindowMode` drives ALL native chrome. `chrome_for` is a pure derivation
//! (exhaustively testable). `reconcile_chrome` reads
//! `is_fullscreen()`, picks the mode ITSELF, and is the ONLY place that pokes the
//! NSWindow. This generalizes the `plan_open`/`MountPlan` pure-decision pattern
//! from label lifecycle to chrome.

use crate::system::utils::WINDOW_CORNER_RADIUS;

// The native half lives at `platform/macos/traffic_light_inset.rs` 
// Re-exported here so callers
// keep addressing the chrome owner rather than reaching into the platform.
#[cfg(target_os = "macos")]
pub(crate) use crate::platform::traffic_light_inset::{
    traffic_lights_begin_fullscreen_transition, traffic_lights_end_fullscreen_transition,
    traffic_lights_settle_fullscreen_transition,
};
#[cfg(target_os = "macos")]
use crate::platform::traffic_light_inset::{
    apply_traffic_light_inset_now, install_traffic_light_drift_observers,
};

/// macOS window presentation mode — the single input to `chrome_for`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMode {
    /// Normal windowed: rounded corners, inset traffic lights, hidden title.
    Windowed,
    /// macOS native fullscreen (own Space): square (corners off-screen), traffic
    /// lights macOS-managed (we do NOT reposition them), hidden title. The custom
    /// moss title bar (HTML in the webview) stays visible — VS Code / Obsidian style.
    NativeFullscreen,
}

/// Desired native chrome — a pure function of `WindowMode`. Opacity is
/// MODE-GATED: windowed is NON-opaque so the native shadow/edge follow the
/// rounded 24px silhouette (an opaque window's shadow is computed from the
/// rectangular frame rounded at the squarer SYSTEM radius — the hairline corner
/// outline); fullscreen is opaque (corners are off-screen, and staying opaque
/// through the transition keeps the half-fullscreen lockup unreachable).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesiredChrome {
    pub opaque: bool,
    pub corner_radius: f64,
    pub inset_traffic_lights: bool,
    pub hidden_title: bool,
    /// moss draws its OWN titlebar in HTML, so the native titlebar container
    /// must contribute zero pixels — in every mode. See
    /// `neutralize_native_titlebar`.
    pub quiet_native_titlebar: bool,
}

pub fn chrome_for(mode: WindowMode) -> DesiredChrome {
    match mode {
        WindowMode::Windowed => DesiredChrome {
            // Non-opaque so the native shadow/edge follow the rounded 24px
            // CALayer silhouette. An OPAQUE window's shadow is computed from the
            // rectangular frame rounded at the SYSTEM radius (squarer than our
            // 24px clip), leaving a thin hairline tracing the system corner
            // OUTSIDE our content (Apple forum 675163). Only a non-opaque window
            // lets the shadow follow the rounded content — see
            // `utils::set_window_opaque`, which pairs this with a clear window
            // background so the corner pixels outside the clip are transparent.
            opaque: false,
            corner_radius: WINDOW_CORNER_RADIUS,
            inset_traffic_lights: true,
            hidden_title: true,
            quiet_native_titlebar: true,
        },
        WindowMode::NativeFullscreen => DesiredChrome {
            // Opaque: corners are off-screen in fullscreen, and keeping the
            // window opaque through the native-fullscreen transition keeps the
            // half-fullscreen lockup unreachable. `reconcile_chrome` re-applies
            // this on the transition's `Resized` events.
            opaque: true,
            corner_radius: 0.0,
            inset_traffic_lights: false,
            hidden_title: true,
            quiet_native_titlebar: true,
        },
    }
}

/// THE single site that applies native chrome to the main NSWindow. Reads the
/// window's own fullscreen state, derives `WindowMode`, and applies `chrome_for`.
/// Call from window creation, after every `add_child`, on resize, and on every
/// fullscreen transition — never poke chrome anywhere else.
#[cfg(target_os = "macos")]
pub fn reconcile_chrome(window: &tauri::Window) {
    use crate::system::utils;
    let mode = if window.is_fullscreen().unwrap_or(false) {
        WindowMode::NativeFullscreen
    } else {
        WindowMode::Windowed
    };
    let c = chrome_for(mode);
    utils::set_window_opaque(window, c.opaque);
    if c.hidden_title {
        utils::reapply_hidden_title(window);
    }
    // BEFORE set_window_corner_radius: that call ends with `invalidateShadow`,
    // which recomputes the window shadow from the current silhouette. Clearing
    // the titlebar container's layer background changes that silhouette, and off
    // the main thread each of these becomes its own queued main-thread task — so
    // quieting after the radius call would invalidate the shadow against a
    // silhouette one task out of date, and never re-invalidate. Every mutation
    // first, the single invalidate last.
    if c.quiet_native_titlebar {
        neutralize_native_titlebar(window);
    }
    utils::set_window_corner_radius(window, c.corner_radius);
    if c.inset_traffic_lights {
        set_traffic_lights_inset_for_window(
            window,
            utils::TRAFFIC_LIGHT_X,
            utils::TRAFFIC_LIGHT_Y,
            c.quiet_native_titlebar,
        );
    }
}

/// Reach `NSTitlebarContainerView` — the view AppKit keeps as a SIBLING of the
/// content view and orders ABOVE it, so everything it draws lands on top of the
/// webview. Walked up from the close button, the route Wry uses in
/// `wry_web_view_parent.rs`.
///
/// Matches on the CLASS rather than counting hops. A fixed
/// two-hop walk (close → `NSTitlebarView` → container), which is correct only
/// while the close button sits exactly two levels down — and moss inserts a
/// level by moving the buttons into moss's own cluster view. A miscount does
/// not fail loudly: it returns `NSTitlebarView`, whose layer background then
/// gets cleared instead of the container's, and whose direct subviews contain
/// no `_NSTitlebarDecorationView`, so `quiet_native_titlebar_now` logs at
/// `debug!` and the dark-theme top-edge hairline quietly comes back.
///
/// MUST run on the main thread — AppKit view-tree access.
#[cfg(target_os = "macos")]
pub(crate) fn titlebar_container(
    ns_window: &objc2_app_kit::NSWindow,
) -> Option<objc2::rc::Retained<objc2_app_kit::NSView>> {
    // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
    use objc2::runtime::{AnyClass, NSObjectProtocol};
    // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
    use objc2_app_kit::NSWindowButton;

    let container_class = AnyClass::get(c"NSTitlebarContainerView");
    let close = ns_window.standardWindowButton(NSWindowButton::CloseButton)?;
    // SAFETY: main-thread AppKit view-tree walk on a live retained button.
    let mut view: objc2::rc::Retained<objc2_app_kit::NSView> = unsafe { close.superview() }?;
    // Bounded: the button is 1-2 levels below the container today, and the
    // window's root frame is a handful above that. 8 is loose enough for any
    // reshuffle and tight enough that a broken tree terminates.
    for _ in 0..8 {
        if container_class.is_some_and(|c| view.isKindOfClass(c)) {
            return Some(view);
        }
        // SAFETY: as above.
        view = unsafe { view.superview() }?;
    }
    log::debug!("[titlebar] no NSTitlebarContainerView above the close button");
    None
}

/// Make the native titlebar container contribute ZERO pixels over moss's own
/// HTML titlebar. Two things paint from there, and both must be silenced:
///
/// 1. **The container's own layer background.** We can't clip the container
///    (that would clip the traffic lights), so we clear its layer background
///    instead — otherwise it paints opaque over the rounded-corner clips
///    `set_window_corner_radius` applies to the content view and `_NSThemeFrame`.
///
/// 2. **`_NSTitlebarDecorationView`** — a full-width decoration subview that
///    strokes a ~1 device-pixel highlight along the window's TOP edge. It
///    renders in the **system** appearance, not moss's: on a light-appearance
///    Mac it is white, which is invisible against moss's light chrome
///    (`#faf8f5`) and reads as a bright hairline the instant moss's own surface
///    goes dark — dark theme, or the settings-modal scrim dimming the shell.
///    The front layer follows moss's theme; this one stays light-appearance
///    white.
///
/// `NSWindow.titlebarSeparatorStyle` does NOT cover this: Wry already sets it to
/// `.none`, and it governs the separator UNDER the titlebar, not this top-edge
/// stroke.
///
/// Idempotent, and LEVEL-triggered: `isHidden` on `_NSTitlebarDecorationView`
/// is a value AppKit also writes — it is AppKit's own view — so enumerating the
/// moments it writes is the losing move (the panel prewarm
/// `add_child` schedules a titlebar layout pass ~200ms later, after the last
/// reconcile, with no `Resized` behind it). Unlike the traffic lights, this one
/// cannot be fixed by ownership — so `reconcile_chrome` re-applies it on the
/// edges it can see and an `NSWindowDidUpdateNotification` observer covers that
/// deferred pass.
///
/// No-ops on a macOS that no longer ships the class — the highlight simply
/// stays. Safe from any thread; dispatches to main internally.
#[cfg(target_os = "macos")]
fn neutralize_native_titlebar(window: &tauri::Window) {
    use tauri::Manager;
    let window = window.clone();
    let app = window.app_handle().clone();
    if let Err(e) = app.run_on_main_thread(move || {
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::rc::Retained;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2_app_kit::NSWindow;

        let Ok(ns_window_ptr) = window.ns_window() else {
            log::warn!("[titlebar] window.ns_window() unavailable");
            return;
        };
        // SAFETY: valid retained NSWindow, main thread.
        let ns_window: Retained<NSWindow> =
            unsafe { Retained::retain(ns_window_ptr as *mut NSWindow).unwrap() };
        quiet_native_titlebar_now(&ns_window);
    }) {
        log::warn!("Failed to dispatch native-titlebar quieting: {e}");
    }
}

/// Imperative half of `neutralize_native_titlebar`. Shared by the reconciler and
/// the drift observer so the two can never disagree about what "quiet" means.
///
/// MUST run on the main thread — it walks and mutates the AppKit view tree.
#[cfg(target_os = "macos")]
pub(crate) fn quiet_native_titlebar_now(ns_window: &objc2_app_kit::NSWindow) {
    // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
    use objc2::msg_send;
    // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
    use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol};

    let Some(container) = titlebar_container(ns_window) else {
        log::debug!("[titlebar] no titlebar container to quiet");
        return;
    };

    // SAFETY: main thread; `container` is a live retained NSView. `layer` is its
    // own autoreleased layer, and a null background color is the documented way
    // to clear a CALayer fill.
    unsafe {
        container.setWantsLayer(true);
        let layer: *mut AnyObject = msg_send![&*container, layer];
        if !layer.is_null() {
            let null_bg: *const AnyObject = std::ptr::null();
            let _: () = msg_send![layer, setBackgroundColor: null_bg];
        }
    }

    let Some(decoration_class) = AnyClass::get(c"_NSTitlebarDecorationView") else {
        log::debug!("[titlebar] _NSTitlebarDecorationView absent on this macOS");
        return;
    };
    // Direct subviews only. If a future macOS reparents the decoration deeper,
    // this finds nothing — log that case so it is distinguishable from "the
    // class is gone" in a bug report, rather than failing silently.
    let mut hidden = 0usize;
    for view in titlebar_container_subviews(&container) {
        if view.isKindOfClass(decoration_class) {
            view.setHidden(true);
            hidden += 1;
        }
    }
    if hidden == 0 {
        log::debug!(
            "[titlebar] _NSTitlebarDecorationView exists but is not a direct \
             subview of the titlebar container — top-edge highlight left as-is"
        );
    }
}

/// The titlebar container's direct subviews, as an owned snapshot — `setHidden:`
/// during iteration cannot invalidate it.
#[cfg(target_os = "macos")]
fn titlebar_container_subviews(
    container: &objc2_app_kit::NSView,
) -> Vec<objc2::rc::Retained<objc2_app_kit::NSView>> {
    container.subviews().iter().collect()
}

/// Inset ONLY the launcher window's traffic lights so they align with its
/// settings-titlebar. Unlike `reconcile_chrome`, this leaves opacity and corner
/// radius at the macOS default — the launcher is a standard `WebviewWindow`.
/// Lives here (not at the call site) so the chrome primitive stays inside the
/// applicator, per the chrome-reconciler invariant.
///
/// The launcher follows the shared app theme (`followTheme` in
/// `shared/theme.ts`), so like the main window its surface can be darker than
/// the system appearance the native titlebar decoration renders in, and the
/// decoration's light hairline shows. Quiet it, and pass `quiet_titlebar: true`
/// so the drift observers keep it quiet.
/// Both are needed because launcher.html honours the moon-toggle `data-theme`
/// override.
#[cfg(target_os = "macos")]
pub fn inset_launcher_traffic_lights(window: &tauri::Window) {
    use crate::system::utils;
    neutralize_native_titlebar(window);
    set_traffic_lights_inset_for_window(
        window,
        utils::TRAFFIC_LIGHT_X,
        utils::TRAFFIC_LIGHT_Y,
        true,
    );
}

/// Take the zoom (green) button off the launcher entirely.
///
/// The launcher is `resizable(false)`, so zoom has never done anything there —
/// it renders permanently disabled. Worse, it *moved*: the recents ⇄ settings
/// morph re-lays-out the titlebar container, and the dead button visibly
/// hopped mid-animation. A control that cannot be used and cannot hold still
/// is worth less than the space it occupies. Miniaturize is left alone — the
/// launcher minimizes fine.
///
/// Ordering: called after `inset_launcher_traffic_lights`. Neither the install
/// nor its re-assert touches `hidden` — they write parentage and origin only —
/// so the two do not fight. A hidden button keeps its slot in moss's cluster
/// so the launcher shows two discs and a gap, as it did before.
#[cfg(target_os = "macos")]
pub fn hide_zoom_button(window: &tauri::Window) {
    use tauri::Manager; // app_handle()
    let window = window.clone();
    let app = window.app_handle().clone();
    if let Err(e) = app.run_on_main_thread(move || {
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::rc::Retained;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2_app_kit::{NSWindow, NSWindowButton};

        if let Ok(ns_window_ptr) = window.ns_window() {
            // SAFETY: valid retained NSWindow, main thread.
            let ns_window: Retained<NSWindow> = unsafe {
                Retained::retain(ns_window_ptr as *mut NSWindow).unwrap()
            };
            if let Some(button) = ns_window.standardWindowButton(NSWindowButton::ZoomButton) {
                button.setHidden(true);
            }
        }
    }) {
        log::warn!("Failed to dispatch zoom-button hide: {e}");
    }
}

/// Windows: keep the Snap Layouts overlay HWND in sync with the window's real
/// geometry and z-order. `ensure_main_shell`
/// builds the shell inside `build_with_preview_window`, an `async fn` spawned
/// via `tauri::async_runtime::spawn` — a tokio worker, not the main thread — so
/// the overlay HWND `platform::sync_overlay` creates there would never pump
/// messages, and the next `Resized` (main thread) would create a second,
/// orphaned one via the same `thread_local`. Hopping through
/// `run_on_main_thread` is what makes the overlay's wndproc live no matter
/// which thread called this. Scoped to `main` (the label check): the five
/// widened call sites below fire on every window this reconciler is wired to,
/// and only the main shell ever has decorations off and an overlay to sync —
/// `launcher` (and any future window) must no-op rather than plant one.
#[cfg(target_os = "windows")]
pub fn reconcile_chrome(window: &tauri::Window) {
    use tauri::Manager;
    if window.label() != "main" {
        return;
    }
    let window = window.clone();
    let app = window.app_handle().clone();
    if let Err(e) = app.run_on_main_thread(move || {
        crate::platform::sync_overlay(&window);
    }) {
        log::warn!("[chrome] failed to dispatch overlay sync: {e}");
    }
}

/// No-op on Linux (macOS and Windows both have their own body above).
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn reconcile_chrome(_window: &tauri::Window) {}

// ── Traffic-light inset: pure math + adoption + belt-and-braces re-assert ──
//
// The inset lives here (the chrome owner), not in the `utils.rs`
// god-file. Moss OWNS the view the buttons live in rather than
// racing AppKit on their origins; the level-triggered drift observers below
// stay as a re-assert and as the field signal that ownership stopped holding.

/// Standard window-button metrics, measured on macOS 26.5.
///
/// The height paired with `TRAFFIC_LIGHT_Y`: it was 12 against a 14pt disc,
/// cancelling that 20 down to the 18pt inset moss renders. Correcting either
/// one ALONE moves the titlebar — they were re-encoded together, at identical
/// pixels. It is also only a fallback: the cluster is sized from the buttons'
/// live `frame().size` below, so a macOS that resizes the disc is loud.
///
/// The spacing is a deliberate deviation, not a stale reading — macOS 26 spaces
/// the native cluster 23pt apart, and moss's is a differently-shaped cluster
/// (20pt from the left too, against AppKit's 9).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // macOS-only fallback + tests
pub(crate) const TRAFFIC_LIGHT_BUTTON_HEIGHT: f64 = 14.0;
pub(crate) const TRAFFIC_LIGHT_BUTTON_SPACING: f64 = 20.0;

/// Frame origin of button `index` (0 = close, 1 = miniaturize, 2 = zoom) INSIDE
/// moss's cluster view — a plain run along its bottom edge, since
/// the window-relative placement is entirely `traffic_lights_view_frame`'s.
/// Pure, and the single source for both the install and the re-assert.
pub(crate) fn traffic_light_button_origin(index: usize) -> (f64, f64) {
    (index as f64 * TRAFFIC_LIGHT_BUTTON_SPACING, 0.0)
}

/// Frame of the per-button slot view that holds standard window button `index`,
/// in cluster-local coordinates, NSView bottom-up: `(x, y, width, height)`.
///
/// AppKit re-asserts a button's own canonical titlebar origin — (9,9), (32,9),
/// (55,9) — into **whatever superview the button currently has**, without
/// consulting that superview, and moss cannot win by writing the origin back
/// (a write-back is one paint behind by construction). So moss never writes
/// button origins: it parks the slot at `desired - canonical`, and AppKit's
/// write lands exactly where moss wanted it. Electron settled for one shared
/// container (https://github.com/electron/electron/issues/21781), which can offset the cluster but not
/// change the 23pt spacing between the discs; a slot PER BUTTON absorbs a
/// different correction for each one, which is what buys moss its 20pt.
///
/// `canonical` is observed, never assumed.
///
/// The size spans from the slot's own origin out to the far corner of the
/// button sitting at `canonical` inside it. It is deliberately not the button's
/// size: `hitTest:` rejects a point outside a view's bounds BEFORE testing its
/// subviews, so a slot sized to the button alone would leave every click on the
/// disc landing outside its parent and falling through to the titlebar.
pub(crate) fn traffic_light_slot_frame(
    desired: (f64, f64),
    canonical: (f64, f64),
    button_width: f64,
    button_height: f64,
) -> (f64, f64, f64, f64) {
    (
        desired.0 - canonical.0,
        desired.1 - canonical.1,
        canonical.0.max(0.0) + button_width,
        canonical.1.max(0.0) + button_height,
    )
}

/// Frame of moss's cluster view inside the titlebar container, NSView bottom-up:
/// `(x, y, width, height)`. Pure, and the only place the rendered top inset is
/// expressed. The width is the cluster's exact extent because `hitTest:` rejects
/// a point outside a view's bounds BEFORE testing its subviews — a view narrower
/// than the cluster silently clips a button's click area.
pub(crate) fn traffic_lights_view_frame(
    container_height: f64,
    x_inset: f64,
    y_inset_from_top: f64,
    button_width: f64,
    button_height: f64,
) -> (f64, f64, f64, f64) {
    (
        x_inset,
        container_height - y_inset_from_top - button_height,
        2.0 * TRAFFIC_LIGHT_BUTTON_SPACING + button_width,
        button_height,
    )
}

// ---------------------------------------------------------------------------
// Windows: the Snap Layouts overlay's pure geometry.
// Unrelated to the
// macOS `WindowMode`/`DesiredChrome` system above it — it lives in this file
// for the same reason `traffic_light_slot_frame` does: arithmetic that a
// scale-factor or button-index mistake could silently break belongs where
// `cargo test` already runs it on every host, not behind the `platform.rs`
// `imp` per-OS swap (`platform/windows.rs` compiles only under
// `cfg(windows)`, so a pure fn nested there would never run on this Mac).
// The imperative half that owns the real HWND lives in `platform/windows.rs`
// and imports `overlay_rect`/`CaptionButton` from here.

/// The three trailing-edge caption buttons, in the order moss draws them
/// (Windows' own left-to-right order): minimize,
/// then maximize/restore, then close at the outer edge. Only `Maximize` ever
/// gets a real overlay HWND — the other two are still computable so
/// a test can prove the maximize rect lands in ITS OWN slot rather than a
/// neighbour's, which is exactly the class of bug that would silently
/// disable the Snap Layouts flyout.
// `#[cfg(test)]` is the only caller on every platform but Windows (the real
// caller, `platform::sync_overlay`, is `cfg(target_os = "windows")`), so a
// plain `cargo check`/`build` elsewhere sees these as unused — same reason
// `TRAFFIC_LIGHT_BUTTON_HEIGHT` above carries the identical `cfg_attr`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptionButton {
    Minimize,
    Maximize,
    Close,
}

impl CaptionButton {
    /// How many of the three caption buttons sit to this one's right — Close
    /// has none, Minimize has two. Drives the `x` term in [`overlay_rect`].
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    fn slots_from_right(self) -> i32 {
        match self {
            CaptionButton::Close => 0,
            CaptionButton::Maximize => 1,
            CaptionButton::Minimize => 2,
        }
    }
}

/// DIP metrics for one caption button: Windows' 46 px width, as tall as the
/// 48 px title row so the glyph sits on its midline. The same two numbers are
/// `--moss-caption-btn-w`/`--moss-caption-btn-h` in
/// `@symbiosis-lab/moss-ui/ui/styles/shared/tokens.css`, pinned by
/// `overlay_rect_pins_the_dip_metrics_tokens_css_ships`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) const CAPTION_BTN_W_DIP: f64 = 46.0;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) const CAPTION_BTN_H_DIP: f64 = 48.0;

/// Where the invisible `HTMAXBUTTON` overlay must sit, in PHYSICAL pixels
/// relative to the window's own client origin. Pure arithmetic, no Win32
/// type crosses this function — it runs as an ordinary host test on any
/// platform, which matters because this is exactly where a scale-factor or
/// button-index mistake would silently kill the Snap Layouts flyout with no
/// error anywhere.
///
/// `client_w_px` is the window's CLIENT width in physical pixels — the same
/// value Tauri's `Resized` event and `Window::inner_size()` already carry, no
/// `GetClientRect` round-trip needed. `scale_factor` is the same DPI scale
/// `Window::scale_factor()` returns (1.0, 1.25, 1.5, 2.0, ...). `button`
/// selects which of the three trailing-edge slots to compute.
///
/// Formula — `x = client_right − button_width × (buttons_to_the_right + 1)`
/// — is the one verified against a shipped Tauri app at
/// <https://dev.to/zbrooklyn/windows-11-snap-layouts-in-a-frameless-tauri-app-the-part-every-guide-gets-wrong-2fjh>.
/// The row sits flush at the window's top-right corner (`y = 0`): moss draws
/// its own caption there, the same anchor Windows' own caption
/// buttons use. Maximizing or restoring the window changes `client_w_px` but
/// never this formula — the reserve is constant across window state,
/// which is why there is no separate "maximized" branch or
/// parameter; the caller simply passes the current client width, whatever
/// state produced it.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn overlay_rect(
    client_w_px: i32,
    scale_factor: f64,
    button: CaptionButton,
) -> (i32, i32, i32, i32) {
    let btn_w = (CAPTION_BTN_W_DIP * scale_factor).round() as i32;
    let btn_h = (CAPTION_BTN_H_DIP * scale_factor).round() as i32;
    let x = client_w_px - btn_w * (button.slots_from_right() + 1);
    (x, 0, btn_w, btn_h)
}

/// Pure press decision for the overlay's `WM_NCLBUTTONDOWN` in
/// `platform/windows.rs`'s `snap_overlay_wndproc` — arms `pressed`,
/// never itself a click. Returns `next_pressed` (always `true`).
///
/// Split from a single `down: bool`-parameterized function.
/// The down arm never read `pressed` or
/// `cursor_within`, so carrying them was two dead parameters at every call
/// site. See [`overlay_release_decision`] for the release half and the
/// mechanism this pair exists for.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn overlay_press_decision() -> bool {
    true
}

/// Pure release decision for the overlay's (capture-rerouted) `WM_LBUTTONUP`
/// gesture in `platform/windows.rs`'s `snap_overlay_wndproc`. `pressed` is
/// whether a matching press was already recorded; `cursor_within` is
/// whether the release point is still inside the button's rect (drag-off
/// cancels, same as a native caption button). Returns
/// `(next_pressed, should_emit_click)` — `next_pressed` is always `false`.
///
/// Exists because Windows silently drops the button's own `WM_NCLBUTTONUP`
/// once anything else holds mouse capture — the Snap Layouts flyout's own
/// hover/dismiss tracking, chiefly. Documented on `WM_NCLBUTTONUP` itself:
/// "If a window has captured the mouse, this message is not posted." The
/// fix, matching Chromium's `HWNDMessageHandler::HandleMouseEventInternal`
/// (the same `HTMAXBUTTON`/`HTCLOSE`/`HTMINBUTTON` case), is to claim
/// capture on the button's own `WM_NCLBUTTONDOWN` — capture is exclusive,
/// so claiming it first denies it to the flyout — which reroutes the
/// matching release to `WM_LBUTTONUP` (a CLIENT message) instead of the
/// `WM_NCLBUTTONUP` Windows was dropping. Only the VM can prove Windows
/// actually reroutes the message this way while the flyout is open; this
/// function only proves the decision built on top of that reroute is
/// correct once it arrives.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn overlay_release_decision(pressed: bool, cursor_within: bool) -> (bool, bool) {
    (false, pressed && cursor_within)
}

/// Which webview owns the caption row right now, and so must be the sole
/// recipient of the overlay's `SnapOverlayHover`/`SnapOverlayClick` events
/// (`platform/windows.rs`'s `emit_click`/`set_hovering`, sent with
/// `emit_moss_event_to` rather than broadcast.
/// A plain `AppHandle` broadcast reached the
/// action-panel webview too, prewarmed hidden alongside preview, and both
/// called `toggleMaximize()` for one physical click).
///
/// `full_width` is `DividerState::get_is_full_width()` — the SAME flag
/// `set_panel_full_width` (the full-width toggle) and `start_document`
/// (document mode has no preview webview at all, and sets this
/// flag unconditionally) already write, so this needs no new state and no
/// separate "is this document mode" check.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn caption_owner_label(full_width: bool) -> &'static str {
    if full_width {
        crate::plugins::commands::ACTION_PANEL_LABEL
    } else {
        crate::system::window_controller::PREVIEW_LABEL
    }
}




/// Sets the traffic light (window control buttons) inset position on macOS,
/// and installs a level-triggered heal so a later AppKit titlebar layout pass
/// can't leave them at the default
///
/// Tauri's `traffic_light_position` builder method is broken with the `unstable`
/// feature (https://github.com/tauri-apps/tauri/issues/14072), so we position them manually via AppKit APIs.
///
/// Must be called after `window.build()`, after adding child webviews
/// (which can reset positions), and on resize/fullscreen transitions.
///
/// The `y_from_top` parameter uses Tauri's top-down coordinate system.
/// We convert to NSView's bottom-up coordinate system internally.
///
/// Safe to call from any thread — internally dispatches to the main thread
/// via `run_on_main_thread` (AppKit requires main-thread access).
#[cfg(target_os = "macos")]
pub fn set_traffic_lights_inset_for_window(
    window: &tauri::Window,
    x: f64,
    y_from_top: f64,
    quiet_titlebar: bool,
) {
    use tauri::Manager; // app_handle()
    let window = window.clone();
    let app = window.app_handle().clone();
    if let Err(e) = app.run_on_main_thread(move || {
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2::rc::Retained;
        // allow:platform-objc2 window chrome — migrates to platform/macos/ with its Windows twin later
        use objc2_app_kit::NSWindow;

        if let Ok(ns_window_ptr) = window.ns_window() {
            let ns_window: Retained<NSWindow> = unsafe {
                Retained::retain(ns_window_ptr as *mut NSWindow).unwrap()
            };
            apply_traffic_light_inset_now(&ns_window, x, y_from_top);
            install_traffic_light_drift_observers(
                ns_window_ptr as usize,
                x,
                y_from_top,
                quiet_titlebar,
            );
        }
    }) {
        log::warn!("Failed to dispatch traffic light update: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The three device-measured facts these tests are pinned to (measured on macOS 26.5).
    // Written out
    // here rather than reused from the constants, because a test that reads the
    // same constant as the code under test proves only that the code is
    // self-consistent — which is exactly how a 12pt disc and a 20pt inset
    // survived in the tree while rendering a 14pt disc at 18pt.
    const MEASURED_DISC: f64 = 14.0;
    const MEASURED_TOP_INSET: f64 = 18.0;
    const MEASURED_CLUSTER_WIDTH: f64 = 54.0;
    const MEASURED_CONTAINER_HEIGHT: f64 = 32.0;
    /// Disc centres in window coordinates, from the same measurement.
    const MEASURED_CENTRES_X: [f64; 3] = [26.75, 46.75, 66.75];

    #[test]
    fn traffic_light_origins_run_20pt_apart_along_the_cluster_view() {
        assert_eq!(traffic_light_button_origin(0), (0.0, 0.0));
        assert_eq!(traffic_light_button_origin(1), (20.0, 0.0));
        assert_eq!(traffic_light_button_origin(2), (40.0, 0.0));
    }

    /// The property that makes the cluster view work: wherever AppKit puts
    /// the button inside the slot, the slot's placement cancels it out and the
    /// button renders where moss asked for it. Checked against the origins
    /// actually measured on macOS 26.5, including the 23pt AppKit spacing that
    /// the slots convert to moss's 20pt.
    #[test]
    fn a_slot_cancels_out_whatever_origin_appkit_asserts() {
        let appkit = [(9.0, 9.0), (32.0, 9.0), (55.0, 9.0)];
        for i in 0..3 {
            let desired = traffic_light_button_origin(i);
            let (sx, sy, sw, sh) = traffic_light_slot_frame(desired, appkit[i], 14.0, 14.0);
            // Slot origin + AppKit's write == where moss wanted the button.
            assert_eq!((sx + appkit[i].0, sy + appkit[i].1), desired);
            // And the slot is big enough to contain the button it is holding,
            // or `hitTest:` drops the click before it reaches the disc.
            assert!(sw >= appkit[i].0 + 14.0);
            assert!(sh >= appkit[i].1 + 14.0);
        }
    }

    /// A slot must survive an AppKit that stops offsetting at all: the
    /// degenerate (0,0) case is a plain identity, not a negative size.
    #[test]
    fn a_slot_degrades_to_the_button_when_appkit_asserts_the_origin_moss_wanted() {
        let (sx, sy, sw, sh) = traffic_light_slot_frame((40.0, 0.0), (40.0, 0.0), 14.0, 14.0);
        assert_eq!((sx, sy), (0.0, 0.0));
        assert_eq!((sw, sh), (54.0, 14.0));
    }

    #[test]
    fn cluster_view_renders_the_measured_top_inset_and_width() {
        let (x, y, w, h) = traffic_lights_view_frame(
            MEASURED_CONTAINER_HEIGHT,
            20.0,
            crate::system::utils::TRAFFIC_LIGHT_Y,
            MEASURED_DISC,
            MEASURED_DISC,
        );
        // y is bottom-up; what the user sees is the distance from the container
        // top to the top of the cluster.
        assert_eq!(
            MEASURED_CONTAINER_HEIGHT - (y + h),
            MEASURED_TOP_INSET,
            "the cluster must render at the measured 18pt top inset"
        );
        assert_eq!(x, 20.0);
        assert_eq!(w, MEASURED_CLUSTER_WIDTH);
    }

    #[test]
    fn the_install_keeps_the_measured_disc_centres() {
        // The whole change is supposed to be invisible. Compose the two pure
        // functions the way the install does and land on the measured disc
        // centres.
        let (view_x, view_y, _, h) = traffic_lights_view_frame(
            MEASURED_CONTAINER_HEIGHT,
            crate::system::utils::TRAFFIC_LIGHT_X,
            crate::system::utils::TRAFFIC_LIGHT_Y,
            MEASURED_DISC,
            MEASURED_DISC,
        );
        for i in 0..3 {
            let (bx, by) = traffic_light_button_origin(i);
            let centre_x = view_x + bx + MEASURED_DISC / 2.0;
            // Bottom-up y of the disc centre, converted to top-down.
            let centre_y_top_down =
                MEASURED_CONTAINER_HEIGHT - (view_y + by + MEASURED_DISC / 2.0);
            // The photograph resolves to a quarter point; the model is exact.
            assert!(
                (centre_x - MEASURED_CENTRES_X[i]).abs() <= 0.25,
                "button {i} centre x {centre_x} != measured {}",
                MEASURED_CENTRES_X[i]
            );
            assert!(
                (centre_y_top_down - 24.75).abs() <= 0.25,
                "button {i} centre y {centre_y_top_down} != measured 24.75"
            );
            assert_eq!(h, MEASURED_DISC);
        }
    }

    #[test]
    fn windowed_is_non_opaque_rounded_with_inset_lights() {
        // Non-opaque is what makes the native shadow follow the rounded 24px
        // corner; an opaque windowed window traces the squarer system corner
        // (the hairline outline). See `set_window_opaque`.
        let c = chrome_for(WindowMode::Windowed);
        assert!(!c.opaque, "windowed: non-opaque so the shadow follows the rounded corner");
        assert_eq!(c.corner_radius, WINDOW_CORNER_RADIUS);
        assert!(c.inset_traffic_lights);
        assert!(c.hidden_title);
    }

    #[test]
    fn fullscreen_is_opaque_square_no_inset() {
        let c = chrome_for(WindowMode::NativeFullscreen);
        assert!(c.opaque);
        assert_eq!(c.corner_radius, 0.0);
        assert!(!c.inset_traffic_lights, "macOS manages the buttons in fullscreen");
        assert!(c.hidden_title);
    }

    #[test]
    fn every_mode_quiets_the_native_titlebar() {
        // moss draws its own titlebar in HTML, so the native titlebar container
        // must contribute zero pixels in EVERY mode. The mode that forgets this
        // gets `_NSTitlebarDecorationView`'s top-edge highlight painted over the
        // webview — a system-appearance (light) hairline that is invisible on
        // moss's light chrome and obvious the moment the shell goes dark
        // (dark theme, or the settings-modal scrim). See
        // `neutralize_native_titlebar`.
        for mode in [WindowMode::Windowed, WindowMode::NativeFullscreen] {
            assert!(
                chrome_for(mode).quiet_native_titlebar,
                "{mode:?} must quiet the native titlebar"
            );
        }
    }

    #[test]
    fn opacity_is_mode_gated_windowed_transparent_fullscreen_opaque() {
        // The invariant that replaced the old "always opaque" keystone: opacity
        // is gated by mode. Windowed must be non-opaque (rounded shadow);
        // fullscreen must be opaque (corners off-screen + transition-safe).
        assert!(!chrome_for(WindowMode::Windowed).opaque,
            "windowed: non-opaque for the rounded shadow");
        assert!(chrome_for(WindowMode::NativeFullscreen).opaque,
            "fullscreen: opaque (corners off-screen, transition stays safe)");
    }

    // -----------------------------------------------------------------------
    // Windows: Snap Layouts overlay geometry.
    // -----------------------------------------------------------------------

    /// Independently recomputed per scale factor, not by calling
    /// `overlay_rect` at 1.0 and multiplying its output — a test that shares
    /// arithmetic with the code under test only proves self-consistency (see
    /// the `MEASURED_*` discipline above). 1.25 and 1.5 are the two
    /// non-integer factors Windows actually ships (125%/150% scaling); 2.0 is
    /// a 200% 4K panel.
    #[test]
    fn overlay_rect_scales_with_dpi() {
        let client_w = 1600;
        let cases: [(f64, i32, i32, i32); 4] = [
            // (scale, expected_btn_w, expected_btn_h, expected_x)
            (1.0, 46, 48, 1600 - 46 * 2),
            (1.25, 58, 60, 1600 - 58 * 2), // 46*1.25=57.5 rounds up, 48*1.25=60 exact
            (1.5, 69, 72, 1600 - 69 * 2),
            (2.0, 92, 96, 1600 - 92 * 2),
        ];
        for (scale, w, h, x) in cases {
            let (rx, ry, rw, rh) = overlay_rect(client_w, scale, CaptionButton::Maximize);
            assert_eq!((rx, ry, rw, rh), (x, 0, w, h), "scale {scale} mismatch");
        }
    }

    /// THE ablation this whole function exists to survive: prove the
    /// maximize rect lands in the maximize slot, not minimize's or close's.
    /// Swapping `Maximize` and `Minimize` in `slots_from_right` makes this
    /// fail while `overlay_rect_scales_with_dpi` above keeps passing,
    /// because that test only ever asks for `Maximize` — this is the one
    /// that would have caught it (verified by hand; see caption-overlay.md).
    #[test]
    fn maximize_slot_sits_between_minimize_and_close_not_on_either() {
        let client_w = 1000;
        let scale = 1.0;
        let min = overlay_rect(client_w, scale, CaptionButton::Minimize);
        let max = overlay_rect(client_w, scale, CaptionButton::Maximize);
        let close = overlay_rect(client_w, scale, CaptionButton::Close);
        // Strict left-to-right ordering: minimize, maximize, close.
        assert!(min.0 < max.0, "minimize must sit left of maximize");
        assert!(max.0 < close.0, "maximize must sit left of close");
        // Contiguous, no gap and no overlap: each slot's right edge is the
        // next slot's left edge, and close's right edge is the window edge.
        assert_eq!(min.0 + min.2, max.0, "minimize/maximize must tile exactly");
        assert_eq!(max.0 + max.2, close.0, "maximize/close must tile exactly");
        assert_eq!(close.0 + close.2, client_w, "close must sit flush at the edge");
    }

    /// The ablation this test exists to survive: a version of the decision
    /// that emits the click straight from the down arm (the shape of the bug
    /// this pair replaced, before capture rerouted the release to a message
    /// these functions could even see) makes this test fail while leaving
    /// the geometry tests above untouched — verified by hand, see the VM
    /// report.
    #[test]
    fn down_arms_but_never_clicks() {
        assert!(overlay_press_decision());
    }

    #[test]
    fn release_inside_the_button_after_a_press_clicks() {
        assert_eq!(overlay_release_decision(true, true), (false, true));
    }

    #[test]
    fn dragging_off_the_button_before_release_cancels_the_click() {
        assert_eq!(overlay_release_decision(true, false), (false, false));
    }

    #[test]
    fn a_release_with_no_matching_press_never_clicks() {
        // Defensive: a stray WM_LBUTTONUP with no prior WM_NCLBUTTONDOWN on
        // this overlay (capture held by someone else, then released) must
        // not be read as a click just because the cursor happens to sit
        // inside the button.
        assert_eq!(overlay_release_decision(false, true), (false, false));
        assert_eq!(overlay_release_decision(false, false), (false, false));
    }

    /// The ablation this test exists to survive: a version of
    /// `caption_owner_label` hardcoded to `PREVIEW_LABEL` (the shape of the
    /// bug this function fixes — a broadcast that ignored ownership
    /// entirely) makes this test fail while `caption_owner_is_preview_when_
    /// not_full_width` below keeps passing, because that test only ever
    /// asks for `full_width: false`.
    #[test]
    fn caption_owner_is_the_action_panel_when_full_width_or_document_mode() {
        assert_eq!(
            caption_owner_label(true),
            crate::plugins::commands::ACTION_PANEL_LABEL
        );
    }

    #[test]
    fn caption_owner_is_preview_when_not_full_width() {
        assert_eq!(
            caption_owner_label(false),
            crate::system::window_controller::PREVIEW_LABEL
        );
    }

    /// Pins the two DIP literals against what `tokens.css` actually ships
    /// (`--moss-caption-btn-w: 46px`, `--moss-caption-btn-h: 48px`).
    /// Reads the CSS file at compile time to enforce the pairing.
    #[test]
    fn overlay_rect_pins_the_dip_metrics_tokens_css_ships() {
        let tokens_css = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../apps/desktop/node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css"
        ));

        let px = |name: &str| -> f64 {
            tokens_css
                .lines()
                .find(|l| l.contains(&format!("{name}:")))
                .and_then(|l| l.split(':').nth(1))
                .and_then(|v| v.trim().split("px").next())
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or_else(|| panic!("{name} missing or unparsable in tokens.css"))
        };
        assert_eq!(px("--moss-caption-btn-w"), CAPTION_BTN_W_DIP, "tokens.css --moss-caption-btn-w must equal CAPTION_BTN_W_DIP");
        assert_eq!(px("--moss-caption-btn-h"), CAPTION_BTN_H_DIP, "tokens.css --moss-caption-btn-h must equal CAPTION_BTN_H_DIP");
    }

}
