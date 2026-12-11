//! Panel-slot / divider / preview-tiling geometry: the pure planners and the
//! `DividerState`, the one owner of the divider's state.

use super::TITLEBAR_HEIGHT;
use tauri::Manager;

/// Default width of the action panel webview in pixels
pub const DEFAULT_ACTION_PANEL_WIDTH: f64 = 500.0;

/// Minimum width for either panel (matches phone viewport, 390px).
/// Below this width a panel is narrower than any real device, so the
/// divider snaps to close it. Matches MOBILE_WIDTH in divider.ts.
///
/// Both sides use the same value — symmetric snap behavior.
/// The action panel cannot grow larger than `window_width - WEBVIEW_GAP - MIN_PANEL_WIDTH`.
pub const MIN_PANEL_WIDTH: f64 = 390.0;

/// Static fallback maximum for contexts without window size (e.g., DividerState
/// persistence). Large enough to never interfere on real displays — the actual
/// constraint is computed dynamically from window width in `set_divider_position`.
pub const MAX_ACTION_PANEL_WIDTH: f64 = 10000.0;

/// Gap between action panel and preview webviews (pixels).
/// Zero: sibling NSViews touch flush. A non-zero gap shows the parent
/// NSWindow content view through, which is transparent on macOS
/// (`transparent: true`) — so any gap reads as a desktop-tinted strip
/// the CSS divider cannot reach (the hairline is rendered inside the
/// preview webview, not in the gap). Keep this at 0 so the 1px CSS
/// hairline at `.moss-webview-divider::before` is the only visible seam.
pub const WEBVIEW_GAP: f64 = 0.0;

/// Build a `tauri::Rect` from logical coordinates — the single-call form for
/// atomic webview move+resize (`Webview::set_bounds`). One native frame
/// mutation instead of the set_position+set_size pair, which transiently
/// displaces the webview's right edge between the two calls (chrome jitter).
pub(crate) fn logical_rect(x: f64, y: f64, width: f64, height: f64) -> tauri::Rect {
    tauri::Rect {
        position: tauri::LogicalPosition::new(x, y).into(),
        size: tauri::LogicalSize::new(width, height).into(),
    }
}

/// `on_page_load` handler for the `preview` child webview: re-asserts the
/// invariant after any page load (native Cmd+R reload, Vite HMR
/// full reload). The preview webview's bounds always equal the window's
/// content bounds in EVERY mode (no panel, editor split, browser-panel,
/// full-width editor) — the old per-mode branching re-shrank the preview
/// with the editor open.
pub(crate) fn preview_page_load_layout(
    webview: tauri::Webview,
    payload: tauri::webview::PageLoadPayload<'_>,
) {
    use tauri::webview::PageLoadEvent;
    crate::system::utils::preview_page::on_load(webview.app_handle(), payload.event());
    if payload.event() == PageLoadEvent::Finished {
        // Placement-driven (https://github.com/tauri-apps/wry/issues/175, preview_tiling.rs): a reload while a
        // panel is open must land back at the TILED rest bounds, not the
        // full-window rect (which re-introduced the cursor bug).
        // The PreviewTiling emit inside also re-seeds the fresh document's
        // --action-panel-width inset.
        crate::system::preview_tiling::apply_preview_placement(webview.app_handle());
    }
}

/// A named snapshot of all three `DividerState` fields — returned by
/// [`DividerState::snapshot()`].
///
/// Use the named fields (`snap.position`, `snap.is_full_width`,
/// `snap.panel_visible`) instead of positional destructuring so a future
/// field re-ordering or addition is a compile error at every reader site.
pub struct PanelSnapshot {
    pub position: f64,
    pub is_full_width: bool,
    pub panel_visible: bool,
}

/// The three-field inner state for `DividerState`.
///
/// Stored under a single `Mutex` so the three variables are atomically
/// consistent on any multi-field read or paired write — independent atomics
/// would let a reader observe `panel_visible=true` and `position=DEFAULT`
/// between two separate writes. Contention is rare: only async Tauri commands
/// on the same event ever contend.
///
/// **Lock discipline (NO DEADLOCKS):**
/// - Each getter/setter acquires the lock, reads/writes, and drops
///   the guard IMMEDIATELY before returning — no lock is held while
///   calling Tauri APIs, emitting events, scheduling tasks, or
///   re-entering any function that might also acquire this lock.
/// - `snapshot()` acquires once for a coherent triple-read, then
///   drops the guard before returning the copied values.
struct PanelLayoutInner {
    /// Panel width in logical pixels (the user's committed split, or the
    /// current morph/drag position). Clamped to `[MIN_PANEL_WIDTH,
    /// MAX_ACTION_PANEL_WIDTH]` on every write by `set_position`.
    position: f64,
    /// Full-width editor mode: panel covers the whole window; preview hidden.
    is_full_width: bool,
    /// `true` = the panel surface is visible on screen (the slot is occupied
    /// and shown); `false` = hidden/pre-warmed. The SINGLE authority — tauri
    /// `Webview` exposes no `is_visible()`.
    panel_visible: bool,
    /// `true` = the action-panel currently hosts the email COMPOSER
    /// (`editor.html?compose=`); `false` = a plain document editor (or no
    /// panel). Both share `ACTION_PANEL_LABEL` + `editor.html`, so they can't
    /// be told apart by webview existence alone.
    ///
    /// This is the SINGLE authority for the composer/editor distinction. We
    /// deliberately do NOT read `webview.url()` to tell them apart: wry's
    /// `url_from_webview` `.unwrap()`s `WKWebView.URL`, which is nil while a
    /// panel is mid-navigation (a fresh prewarm, or the composer `navigate()`)
    /// — and that nil-unwrap CRASHES the app on the event-loop thread. Set at
    /// every action-panel open (Composer => true, Editor/prewarm => false) and
    /// cleared on destroy. Read gated on the webview actually existing, so a
    /// stale `true` after a full close self-heals on the next open. Same crash
    /// class already fixed for the browser-panel in `runtime/browser.rs`.
    panel_is_composer: bool,
}

/// State for managing the divider position between action panel and preview.
///
/// Position, `is_full_width` and `panel_visible` live in a single
/// `Mutex<PanelLayoutInner>` — one lock, one consistent view. The
/// `snapshot()` method reads all three at once, for the Resized handler and
/// `reconcile_rest_overlap`.
pub struct DividerState {
    // No gesture state: the preview does not toggle Full<->Tiled per gesture
    // (it is always tiled while a panel is visible; its origin tracks the
    // boundary).
    inner: std::sync::Mutex<PanelLayoutInner>,
}

impl Default for DividerState {
    fn default() -> Self {
        Self::new()
    }
}

impl DividerState {
    pub fn new() -> Self {
        Self {
            inner: std::sync::Mutex::new(PanelLayoutInner {
                position: DEFAULT_ACTION_PANEL_WIDTH,
                is_full_width: false,
                panel_visible: false,
                panel_is_composer: false,
            }),
        }
    }

    /// Read the committed panel width (logical pixels).
    ///
    /// Acquires the lock, copies the value, drops the guard immediately.
    pub fn get_position(&self) -> f64 {
        // LOCK — snapshot — DROP
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).position
    }

    /// Write the committed panel width.
    ///
    /// Clamps to `[MIN_PANEL_WIDTH, MAX_ACTION_PANEL_WIDTH]` (same behaviour
    /// as the former `AtomicU32` write). Acquires the lock, updates, drops.
    pub fn set_position(&self, pos: f64) {
        let clamped = pos.clamp(MIN_PANEL_WIDTH, MAX_ACTION_PANEL_WIDTH);
        // LOCK — mutate — DROP
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).position = clamped;
    }

    /// Read the full-width-editor flag.
    pub fn get_is_full_width(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).is_full_width
    }

    /// Write the full-width-editor flag.
    pub fn set_is_full_width(&self, value: bool) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).is_full_width = value;
    }

    /// Read the panel-visible flag.
    pub fn get_panel_visible(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).panel_visible
    }

    /// Write the panel-visible flag.
    pub fn set_panel_visible(&self, value: bool) {
        let changed = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let was = g.panel_visible;
            g.panel_visible = value;
            was != value
        };
        if changed {
            log_panel_visibility(value);
        }
    }

    /// Read the action-panel composer flag (see [`PanelLayoutInner::panel_is_composer`]).
    ///
    /// Callers that need "is a composer visible in the slot RIGHT NOW" must also
    /// confirm the action-panel webview exists (`get_webview(ACTION_PANEL_LABEL)`)
    /// — a stale `true` left after a full close self-heals on the next open, but
    /// gating the read on existence makes the point-in-time answer correct.
    pub fn get_panel_is_composer(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).panel_is_composer
    }

    /// Write the action-panel composer flag. Set `true` only when navigating the
    /// action-panel to the email composer (`editor.html?compose=`); set `false`
    /// for a plain editor open, a fresh prewarm, and on panel destroy.
    pub fn set_panel_is_composer(&self, value: bool) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).panel_is_composer = value;
    }

    /// Atomically read all three fields in a single lock acquisition.
    ///
    /// Returns a [`PanelSnapshot`] with named fields. Used by the Resized
    /// handler and the `reconcile_rest_overlap` fence. With three independent
    /// atomics a reader could observe `panel_visible=true` written by one
    /// task while another task's `set_position` hadn't yet committed — a
    /// transient incoherent triple. The single Mutex makes this impossible.
    ///
    /// **Always prefer this over three separate `get_*` calls** when the
    /// caller needs a consistent view of the slot state.
    pub fn snapshot(&self) -> PanelSnapshot {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let snap = PanelSnapshot {
            position: g.position,
            is_full_width: g.is_full_width,
            panel_visible: g.panel_visible,
        };
        // guard dropped here — lock released before returning
        snap
    }

    /// Atomically write both full-width and panel-visible flags in a SINGLE
    /// lock acquisition, closing the tear window that exists when the two
    /// fields are written as separate `set_is_full_width` + `set_panel_visible`
    /// calls.
    ///
    /// **Lock discipline:** the lock is acquired once, both fields written,
    /// and the guard dropped before returning. No other lock is held when
    /// calling this method. No Tauri API is called under the lock.
    pub fn set_full_width_and_visible(&self, is_full_width: bool, panel_visible: bool) {
        let changed = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let was = g.panel_visible;
            g.is_full_width = is_full_width;
            g.panel_visible = panel_visible;
            // guard dropped here — both fields committed atomically
            was != panel_visible
        };
        if changed {
            log_panel_visibility(panel_visible);
        }
    }
}

/// Record that the action panel became visible or hidden.
///
/// Every panel surface — the editor, the four onboarding cards an empty folder
/// shows, a plugin's `open_action_panel` — mounts into a webview that is
/// prewarmed HIDDEN and shown only on an explicit open. So a Send Logs upload
/// showing an empty folder and no editing could mean the user saw the
/// onboarding and ignored it, or that the panel was never presented and they
/// never saw it. Nothing distinguished those, which is the whole reason this
/// line exists: it is one bit, on transition only, and it is the bit that
/// decides whether an onboarding surface has a discoverability problem.
///
/// Outside the lock deliberately: this type's contract is that nothing else is
/// called while the guard is held.
fn log_panel_visibility(visible: bool) {
    log::info!(
        target: "editor-panel",
        "action panel {}",
        if visible { "shown" } else { "hidden" }
    );
}

/// Calculate action panel width using the golden ratio
/// The panel takes the smaller segment: width / (1 + φ)
pub fn golden_ratio_browser_width(window_width: f64) -> f64 {
    let width = (window_width / (1.0 + std::f64::consts::GOLDEN_RATIO)).round();
    let max_editor = (window_width - WEBVIEW_GAP - MIN_PANEL_WIDTH).max(MIN_PANEL_WIDTH);
    width.clamp(MIN_PANEL_WIDTH, max_editor)
}

/// Clamp a panel width so the preview keeps at least `MIN_PANEL_WIDTH` of the
/// window — the same boundary the divider drag clamps to (`MOBILE_WIDTH` in
/// divider.ts). Applied by the window-resize handler when the window shrinks
/// under an open split. Floors at `MIN_PANEL_WIDTH` so a degenerate window
/// cannot produce a sub-minimum (or negative) panel. Pure — testable without
/// Tauri.
pub fn clamp_panel_width_to_window(panel_width: f64, window_width: f64) -> f64 {
    let max_panel = (window_width - WEBVIEW_GAP - MIN_PANEL_WIDTH).max(MIN_PANEL_WIDTH);
    panel_width.min(max_panel)
}

/// How far left of the line a press grabs the divider, over every occupant:
/// the editor's script strip (`DIVIDER_EDGE_SCRIPT`) and the native zone over a
/// web page (`platform::place_divider_grab`). The line a person sees is the
/// panel's own 2pt edge, inside the zone, so 8 reaches 6 pt past it; the
/// shell's `--moss-divider-width` matches on the preview side.
pub const DIVIDER_GRAB_LEFT: f64 = 8.0;

/// What a page covering the preview leaves at the window's right edge, so the
/// shell's divider can be dragged back. Matches the covered rule in style.css.
pub const FULL_PAGE_EDGE: f64 = 12.0;

/// x, y, width, height in logical points from the window's top left.
pub type LogicalFrame = (f64, f64, f64, f64);

/// The narrowest window that holds the editor and the preview side by side,
/// each at `MIN_PANEL_WIDTH`. Matches `TWO_PANE_MIN_WIDTH` in divider.ts.
pub const TWO_PANE_MIN_WIDTH: f64 = 2.0 * MIN_PANEL_WIDTH + WEBVIEW_GAP;

/// Whether a panel opens filling the window. A loose document has no
/// preview beside it. In a window narrower than two panes (a Snap half of a
/// laptop screen) every panel and the preview take turns: a split there would
/// squeeze one of them below its minimum.
pub fn panel_fills_window(document_mode: bool, window_width: f64) -> bool {
    document_mode || window_width < TWO_PANE_MIN_WIDTH
}

/// Width a panel opens at: the whole window when [`panel_fills_window`], else
/// the saved split. Every open path
/// (cold create, warm present, both morph targets) asks here so none can size
/// the panel on its own and leave a full-window editor half-width.
pub fn editor_open_width(fills_window: bool, panel_width: f64, window_width: f64) -> f64 {
    if fills_window {
        window_width
    } else {
        clamp_panel_width_to_window(panel_width, window_width)
    }
}

/// Should this `set_divider_position` call persist into
/// `DividerState.position` (the user's chosen split width)?
///
/// Two write classes share the command:
/// - TRANSIENT frames (`commit=false`): drag mousemoves and morph sweeps —
///   they move the native webview bounds only. Persisting them is the
///   split-width-corruption bug class (a close morph's sweep always left
///   `position` at its last frame ≥ MIN_PANEL_WIDTH, degrading the saved
///   split toward the minimum on every close).
/// - COMMITS (`commit=true`): drag release, open-morph finalize, the
///   collapsed-open backstop — a deliberate "this is the split now".
///
/// A commit below MIN_PANEL_WIDTH is not a real split (collapsed/degenerate)
/// and is ignored, preserving the previous split for the next open.
/// Pure — testable without Tauri.
pub fn divider_commit_value(commit: bool, clamped_position: f64) -> Option<f64> {
    (commit && clamped_position >= MIN_PANEL_WIDTH).then_some(clamped_position)
}

/// The Resized handler's action-panel job, expressed as data (house op-list
/// style — see window_controller::ops_for). A HIDDEN panel's bounds
/// are still written (so show() lands at fresh geometry) but geometry must
/// NOT propagate to the shell (DividerPositionChanged → --action-panel-width
/// would inset the preview iframe under no visible panel — the reproduced
/// resize-while-hidden bug class). A hidden panel is also never full-width
/// (close_editor_panel normalizes at hide; this demotion is the backstop).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PanelResizeAction {
    /// Visible full-width panel: `apply_preview_placement` writes its rect; no
    /// emit.
    FullWindow,
    /// Split geometry: write clamped bounds; emit only when visible.
    Split { clamped: f64, emit: bool },
}

/// Pure — testable without Tauri.
pub fn plan_panel_resize(
    panel_visible: bool,
    is_full_width: bool,
    panel_width: f64,
    window_width: f64,
) -> PanelResizeAction {
    if is_full_width && panel_visible {
        PanelResizeAction::FullWindow
    } else {
        PanelResizeAction::Split {
            clamped: clamp_panel_width_to_window(panel_width, window_width),
            emit: panel_visible,
        }
    }
}

/// Where the preview webview sits, as data (house op-list style, the
/// PanelResizeAction pattern). The wry cursor constraint:
/// AppKit
/// mouse-tracking ignores sibling occlusion, so a full-window preview under
/// a visible panel re-asserts the ARROW cursor whenever the pointer stops —
/// CSS/JS-forcing/ObjC-swizzling all fail; geometry separation is the
/// only proven fix.
///
/// > Whenever a panel is visible, no two webviews overlap — including mid-drag.
///
/// A visible non-full-width panel is ALWAYS `Tiled`; the
/// preview's native origin tracks the boundary continuously (set_divider_position,
/// move-only). There is no `Full`-with-CSS-inset "gesture" placement — so the
/// boundary never migrates between the native origin and a CSS inset, which is
/// what eliminated the drag start/release flash.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PreviewPlacement {
    /// Bounds = the window's content bounds. Reached ONLY when no panel is
    /// visible (a visible panel always tiles).
    Full,
    /// At rest beside a visible split panel: starts at the panel's clamped
    /// right edge. No native hit-test overlap — each webview owns its cursor.
    Tiled { x: f64, width: f64 },
    /// Below-titlebar occupant (browser-panel): the preview stays FULL-WINDOW
    /// (origin 0) so the shell paints the opaque title strip above the panel;
    /// the CONTENT is inset from the LEFT by x (--action-panel-width). The
    /// panel overlays the preview's left region [0..x]×[titlebar..h] (the
    /// accepted L-shaped overlap). The cursor is not separated here
    /// (the accepted state for external pages).
    InsetLeft { x: f64 },
    /// Under a visible FULL-WIDTH panel: a zero-width tile is not a thing,
    /// and only a hidden NSView stops mouse-tracking (the shell's
    /// display:none on the iframe never did).
    Hidden,
}

/// Test-only seam. Production derives PreviewPlacement from panel_geometry() (the SSOT calculator).
///
/// Pure planner for the preview webview's placement. Mirrors
/// `plan_panel_resize`'s clamp so the two rects stay complementary — the
/// tiling must never disagree with the panel about the boundary. Stale
/// flags on a HIDDEN panel leave the preview alone (Full), mirroring
/// `hidden_full_width_is_demoted_to_silent_split`.
///
/// Origin-driven continuous tile: a VISIBLE non-full-width
/// panel always yields `Tiled` — even mid-drag. The preview's native origin
/// tracks the boundary (set_divider_position) instead of swapping between a
/// Full placement and a CSS inset, so there is no Full<->Tiled transition and
/// thus no drag start/release flash (the irreducible cross-process
/// AppKit<->WebKit commit skew that fires at every crossing). There is no longer
/// a `gesture_active` input — the placement is a pure function of visibility,
/// full-width, and the boundary.
#[cfg(test)]
pub fn plan_preview_placement(
    panel_visible: bool,
    is_full_width: bool,
    panel_width: f64,
    window_width: f64,
) -> PreviewPlacement {
    if !panel_visible {
        return PreviewPlacement::Full;
    }
    if is_full_width {
        return PreviewPlacement::Hidden;
    }
    let clamped = clamp_panel_width_to_window(panel_width, window_width);
    PreviewPlacement::Tiled { x: clamped, width: (window_width - clamped).max(0.0) }
}

/// Geometry of the single panel slot's occupant.
/// Returns (x, y, width, height). The ephemeral browser-panel sits below
/// the titlebar (external pages don't paint the shell's titlebar strip);
/// the editor action-panel owns the full height (it has its own nav
/// surface). This replaces the DividerState.below_titlebar flag — the
/// y-offset is intrinsic to WHICH label occupies the slot, not a mode.
/// Pure — testable without Tauri.
pub fn panel_slot_geometry(
    is_browser: bool,
    width: f64,
    window_height: f64,
) -> (f64, f64, f64, f64) {
    if is_browser {
        (0.0, TITLEBAR_HEIGHT, width, window_height - TITLEBAR_HEIGHT)
    } else {
        (0.0, 0.0, width, window_height)
    }
}

/// Who occupies the single left panel slot — the `PanelOccupant` SSOT.
/// The slot holds exactly one of these at a time, and
/// everything that lays out the panel or reacts in the chrome reads these
/// INTRINSICS instead of re-deciding "is the editor the live webview?" at each
/// site. Those per-site branches are the *occupant axis* whose omission let the
/// browser-panel skip preview-tiling + the pencil-hide. The ONLY `match self` on the variant lives in this impl —
/// adding a variant is then a compile error until every intrinsic answers, so a
/// future occupant cannot silently skip tiling or chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelOccupant {
    /// The persistent editor surface (editor.html): full window height; it draws
    /// its own nav surface, so the shell shows no plugin titlebar for it.
    Editor,
    /// The ephemeral external/plugin page (matters draft, OAuth, plugin HTML):
    /// sits below the titlebar and gets the shell's plugin titlebar + spinner.
    Browser,
    /// The email composer (editor.html?compose): full-height editor geometry, but
    /// shows the shell's plugin titlebar + spinner (its title lives there, not in
    /// its own chrome).
    Composer,
}

impl PanelOccupant {
    /// The wry label of the webview that realizes this occupant.
    pub fn label(&self) -> &'static str {
        match self {
            PanelOccupant::Editor => crate::plugins::commands::ACTION_PANEL_LABEL,
            PanelOccupant::Browser => crate::plugins::commands::BROWSER_PANEL_LABEL,
            PanelOccupant::Composer => crate::plugins::commands::ACTION_PANEL_LABEL,
        }
    }

    /// Below-titlebar (browser) vs full-height (editor) — the intrinsic y-origin.
    pub fn is_below_titlebar(&self) -> bool {
        match self {
            PanelOccupant::Editor => false,
            PanelOccupant::Browser => true,
            PanelOccupant::Composer => false,
        }
    }

    /// The panel's native rect for a split `width` + window height. Flush with
    /// the preview tile at `width` by construction (panel right edge == width).
    pub fn panel_rect(&self, width: f64, window_height: f64) -> (f64, f64, f64, f64) {
        panel_slot_geometry(self.is_below_titlebar(), width, window_height)
    }

    /// Whether opening this occupant hides the corner Edit (pencil) affordance.
    /// All occupants are an action-in-progress → all hide it. A future occupant
    /// MUST answer this (compile-enforced); it cannot default to "show".
    pub fn hides_edit_affordance(&self) -> bool {
        match self {
            PanelOccupant::Editor => true,
            PanelOccupant::Browser => true,
            PanelOccupant::Composer => true,
        }
    }

    /// Whether the shell paints the plugin titlebar strip (title + loading
    /// spinner) above the panel: exactly when the panel sits below the
    /// titlebar, since a full-height occupant would cover the strip, and the
    /// editor and composer draw their own headers.
    pub fn shows_plugin_titlebar(&self) -> bool {
        self.is_below_titlebar()
    }
}

/// The slot's current occupant, derived from which panel webviews exist. A live
/// browser-panel takes precedence (a single slot; a live browser-panel IS what
/// plugins mean by "the panel" — same precedence as `set_divider_position` and
/// `update_action_panel_bump`). `None` = empty slot. Pure — testable without Tauri.
///
/// Returns Editor (not Composer) for an action-panel surface — geometry is identical
/// (both full-height), and the Composer distinction is only needed at the chrome emit
/// site (open_email_composer).
pub fn slot_occupant(browser_exists: bool, action_exists: bool) -> Option<PanelOccupant> {
    if browser_exists {
        Some(PanelOccupant::Browser)
    } else if action_exists {
        Some(PanelOccupant::Editor)
    } else {
        None
    }
}

/// The complete derived geometry for the panel slot + preview (the
/// single CALCULATOR). Every writer of panel/preview bounds — `apply_preview_
/// placement`, `set_divider_position`, the `Resized` handler,
/// `restore_preview_full_width`, `set_panel_full_width` — derives its rects from
/// THIS one function, so the panel's right edge, the preview's left edge, and the
/// shell `--preview-width-inset` are all the SAME boundary by construction: a gap
/// or overlap is unrepresentable, for every occupant. (The move-only rule
/// — preview kept at FULL window width, only its origin shifted — is applied by
/// the writer from `preview`; the placement's `width` is the VISIBLE band, used by
/// tests/the fence, not the native width.) Pure — testable without Tauri.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelGeometry {
    /// The slot occupant when shown; `None` ⇒ empty slot (preview owns the window).
    pub occupant: Option<PanelOccupant>,
    /// The occupant panel's native rect (x, y, w, h) to write, when shown.
    pub panel_rect: Option<(f64, f64, f64, f64)>,
    /// Where the preview webview sits (Full | Tiled{x,width} | Hidden).
    pub preview: PreviewPlacement,
    /// The shell `--preview-width-inset` — the boundary while tiled, else 0.
    pub inset: f64,
}

/// Derive the full panel+preview geometry from the divider state + live occupant.
/// Mirrors `plan_preview_placement` for the preview term and `PanelOccupant::
/// panel_rect` for the panel term, unified so the two can never disagree. Stale
/// flags on an empty slot fall back to `Full` (preview owns the window).
pub fn panel_geometry(
    occupant: Option<PanelOccupant>,
    panel_visible: bool,
    is_full_width: bool,
    position: f64,
    window_width: f64,
    window_height: f64,
) -> PanelGeometry {
    // Empty / hidden slot: the preview owns the full window (auto-resize tracks).
    let Some(occ) = occupant.filter(|_| panel_visible) else {
        return PanelGeometry {
            occupant: None,
            panel_rect: None,
            preview: PreviewPlacement::Full,
            inset: 0.0,
        };
    };
    if is_full_width && occ.is_below_titlebar() {
        // The shell still paints the titlebar and the divider's edge.
        return PanelGeometry {
            occupant: Some(occ),
            panel_rect: Some(occ.panel_rect(window_width - FULL_PAGE_EDGE, window_height)),
            preview: PreviewPlacement::InsetLeft { x: window_width },
            inset: window_width,
        };
    }
    if is_full_width {
        // Full-window panel: preview hidden underneath; the panel covers the window.
        return PanelGeometry {
            occupant: Some(occ),
            panel_rect: Some((0.0, 0.0, window_width, window_height)),
            preview: PreviewPlacement::Hidden,
            inset: window_width,
        };
    }
    let clamped = clamp_panel_width_to_window(position, window_width);
    // Below-titlebar occupants (browser-panel) keep the preview FULL-WINDOW so
    // the shell's #moss-titlebar (which lives in the preview webview) paints the
    // opaque 48px strip above the panel. The content is inset from the left by
    // `clamped` via --action-panel-width. Full-height occupants (editor, composer)
    // use the origin-shift Tiled model — unchanged.
    let preview = if occ.is_below_titlebar() {
        PreviewPlacement::InsetLeft { x: clamped }
    } else {
        PreviewPlacement::Tiled { x: clamped, width: (window_width - clamped).max(0.0) }
    };
    PanelGeometry {
        occupant: Some(occ),
        panel_rect: Some(occ.panel_rect(clamped, window_height)),
        preview,
        inset: clamped,
    }
}

/// Whether the Rust-driven morph clock is active for this process.
///
/// The app-process tokio-interval morph drives the editor-OPEN sweep from the
/// app process (immune to the webview's requestAnimationFrame stalling while the
/// just-mounted panel is occluded).
/// On by default. The env var is an opt-OUT
/// escape hatch back to the legacy JS rAF open morph:
/// `MOSS_RUST_MORPH=0` (also `false`/`off`/`no`/`webview`) restores the JS path.
///
/// Frontend reads this via `window.__MOSS_RUST_MORPH__` (injected in the same
/// init-script path as `window.__MOSS_LOCALE__`). When true:
///   - `animateEditorOpen` early-returns (Rust drives the OPEN visual sweep via
///     `panel_animator::spawn_morph`).
///   - `spawn_collapsed_open_backstop` becomes a no-op (occlusion safety is moot).
///   - The editor and a signed-in page close by sliding shut
///     (`panel_animator::try_slide_shut`); a full-width panel or reduced motion
///     closes at once.
///
/// Default ON. Opt out by setting
/// `MOSS_RUST_MORPH=0` (or `false` / `off` / `no` / `webview` / empty string) to
/// restore the JS rAF open morph and the instant close.
pub fn rust_morph_enabled() -> bool {
    morph_enabled_from(std::env::var("MOSS_RUST_MORPH").ok().as_deref())
}

/// The person asked the system to reduce motion (System Settings ›
/// Accessibility › Display), the setting WebKit reports as
/// `prefers-reduced-motion: reduce`. Elsewhere moss has no reading and slides,
/// while the webview may still report reduced motion: the drop then holds
/// still and the panel slides.
pub fn motion_reduced() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Pure parse helper — contains the MOSS_RUST_MORPH flag logic with no env
/// side effects. Factored out so unit tests can exercise every opt-out token
/// without touching the real environment (which would cause parallel-test races).
///
/// - `None`  → no env var set → **true** (default ON).
/// - `Some(v)` → false if `v.trim().to_lowercase()` is one of
///   `"0"`, `"false"`, `"off"`, `"no"`, `"webview"`, `""` (empty / blank);
///   true for any other value (e.g. `"1"`, `"true"`, `"yes"`).
fn morph_enabled_from(value: Option<&str>) -> bool {
    match value {
        Some(v) => !matches!(
            v.trim().to_lowercase().as_str(),
            "0" | "false" | "off" | "no" | "webview" | ""
        ),
        None => true,
    }
}

/// Fire-time decision of the collapsed-open backstop
/// (`plugins::runtime::window::spawn_collapsed_open_backstop`), as data —
/// pure, testable without Tauri.
///
/// `Some(target)` = the open morph never grew the panel: force it to the
/// golden-ratio split width. `None` = leave everything alone.
///
/// The `panel_visible` gate is load-bearing: a HIDDEN panel is
/// never "stranded collapsed and needs growing" — `close_editor_panel`
/// hides the warm panel WITHOUT resetting its ~1px collapsed bounds, so an
/// open-then-fast-close (close before the ~300ms morph crosses
/// `MIN_PANEL_WIDTH`) leaves exactly the width<MIN state this backstop keys
/// on. Acting on it would `set_divider_position` a hidden webview AND emit
/// `DividerPositionChanged` → `--action-panel-width` insets the preview
/// iframe under no visible panel — the same resize-while-hidden bug class
/// `plan_panel_resize` gates for the Resized handler; the backstop is the
/// second emit site.
pub fn collapsed_backstop_target(
    panel_visible: bool,
    panel_logical_width: f64,
    window_logical_width: f64,
) -> Option<f64> {
    if panel_visible && panel_logical_width < MIN_PANEL_WIDTH {
        Some(golden_ratio_browser_width(window_logical_width))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logical_rect_round_trips_position_and_size() {
        let r = super::logical_rect(10.0, 20.0, 300.0, 400.0);
        assert!(matches!(r.position, tauri::Position::Logical(p) if p.x == 10.0 && p.y == 20.0));
        assert!(
            matches!(r.size, tauri::Size::Logical(s) if s.width == 300.0 && s.height == 400.0)
        );
    }

    #[test]
    fn clamp_panel_width_noop_when_window_fits() {
        assert_eq!(clamp_panel_width_to_window(500.0, 1200.0), 500.0);
    }

    #[test]
    fn clamp_panel_width_shrinks_to_preserve_preview_min() {
        // 1000 window: max panel = 1000 - WEBVIEW_GAP(0) - MIN_PANEL_WIDTH(390) = 610
        assert_eq!(clamp_panel_width_to_window(700.0, 1000.0), 610.0);
    }

    #[test]
    fn clamp_panel_width_floors_at_min_panel_width_on_degenerate_window() {
        // 600 window: raw max = 210 < MIN_PANEL_WIDTH → floored at 390
        assert_eq!(clamp_panel_width_to_window(500.0, 600.0), MIN_PANEL_WIDTH);
    }

    // ── divider_commit_value: transient frames vs committed split width ──

    #[test]
    fn divider_commit_persists_an_explicit_commit_of_a_real_split() {
        assert_eq!(divider_commit_value(true, 500.0), Some(500.0));
    }

    #[test]
    fn divider_transient_frames_never_persist() {
        // A close-morph sweep frame at a legal width must NOT become the
        // saved split (the split-width-corruption bug: every close degraded
        // the saved width toward MIN_PANEL_WIDTH).
        assert_eq!(divider_commit_value(false, 429.0), None);
    }

    #[test]
    fn divider_commit_below_min_panel_width_is_ignored() {
        // A commit of a sub-minimum width (collapsed/degenerate) is not a
        // real split; the previous split survives.
        assert_eq!(divider_commit_value(true, 100.0), None);
    }

    // ── plan_panel_resize: the Resized handler's panel job as data ──

    #[test]
    fn hidden_panel_resize_writes_bounds_but_never_emits() {
        // The reproduced bug class: a hidden pre-warmed panel triggered
        // DividerPositionChanged → shell inset var → preview iframe inset with
        // no visible panel. Bounds are still written (show() lands at fresh
        // geometry) but emit must be false.
        assert_eq!(
            plan_panel_resize(false, false, 500.0, 1400.0),
            PanelResizeAction::Split { clamped: 500.0, emit: false }
        );
    }

    #[test]
    fn visible_split_panel_resize_emits() {
        assert_eq!(
            plan_panel_resize(true, false, 500.0, 1400.0),
            PanelResizeAction::Split { clamped: 500.0, emit: true }
        );
    }

    #[test]
    fn visible_full_width_panel_fills_window() {
        assert_eq!(plan_panel_resize(true, true, 500.0, 1400.0), PanelResizeAction::FullWindow);
    }

    #[test]
    fn hidden_full_width_is_demoted_to_silent_split() {
        // close_editor_panel normalizes is_full_width at hide; this is the
        // defense-in-depth for a stale flag: a hidden panel must never be sized
        // to the full window (it would occlude... nothing, but show() would
        // then land full-window unexpectedly) and must never emit.
        assert_eq!(
            plan_panel_resize(false, true, 700.0, 1000.0),
            PanelResizeAction::Split { clamped: 610.0, emit: false }
        );
    }

    #[test]
    fn resize_clamp_still_applies_when_hidden() {
        // 1000 window: max panel = 1000 - WEBVIEW_GAP(0) - MIN_PANEL_WIDTH(390) = 610
        assert_eq!(
            plan_panel_resize(false, false, 700.0, 1000.0),
            PanelResizeAction::Split { clamped: 610.0, emit: false }
        );
    }

    // ── plan_preview_placement: no two VISIBLE webviews overlap, ever ────────
    // (wry cursor constraint: an occluded webview's mouse-tracking
    // re-asserts the arrow when the pointer stops. The
    // preview tiles with the panel WHENEVER a panel is visible — including
    // mid-drag, where its native origin tracks the boundary. There is no
    // full-window "gesture" placement anymore, so there is no Full<->Tiled
    // transition to flash.)

    #[test]
    fn preview_fills_window_when_no_panel() {
        assert_eq!(
            plan_preview_placement(false, false, 500.0, 1400.0),
            PreviewPlacement::Full
        );
    }

    #[test]
    fn preview_tiles_beside_a_visible_split_panel_at_rest() {
        // THE cursor fix: at rest the preview starts at the panel's right edge
        // — no native hit-test overlap, each webview owns its own cursor.
        assert_eq!(
            plan_preview_placement(true, false, 500.0, 1400.0),
            PreviewPlacement::Tiled { x: 500.0, width: 900.0 }
        );
    }

    #[test]
    fn preview_tile_uses_the_clamped_panel_width() {
        // Same clamp as the panel itself (1000 window → max panel 610), so the
        // two rects stay complementary — tiling must never disagree with
        // plan_panel_resize about the boundary.
        assert_eq!(
            plan_preview_placement(true, false, 700.0, 1000.0),
            PreviewPlacement::Tiled { x: 610.0, width: 390.0 }
        );
    }

    #[test]
    fn visible_panel_always_tiles_there_is_no_gesture_full_mode() {
        // The planner has no "Full during a
        // divider gesture" branch. A visible non-full-width panel ALWAYS tiles,
        // so the preview's native origin can track the boundary mid-drag with
        // NO Full<->Tiled transition (the crossing that flashed on both the
        // untile and the retile). The placement kind is a pure function of
        // (visible, full_width); the boundary only sets where the tile sits.
        assert_eq!(
            plan_preview_placement(true, false, 800.0, 1400.0),
            PreviewPlacement::Tiled { x: 800.0, width: 600.0 }
        );
    }

    #[test]
    fn preview_hides_under_a_full_width_panel() {
        // A zero-width tile is not a thing; a hidden NSView stops mouse-
        // tracking (the full-width editor had the cursor bug too — the shell
        // only display:none'd the IFRAME, the webview kept tracking).
        assert_eq!(
            plan_preview_placement(true, true, 500.0, 1400.0),
            PreviewPlacement::Hidden
        );
    }

    #[test]
    fn hidden_panel_never_hides_or_tiles_the_preview() {
        // Mirrors hidden_full_width_is_demoted_to_silent_split: stale flags on
        // a hidden panel must leave the preview alone (Full).
        assert_eq!(
            plan_preview_placement(false, true, 500.0, 1400.0),
            PreviewPlacement::Full
        );
        assert_eq!(
            plan_preview_placement(false, false, 500.0, 1400.0),
            PreviewPlacement::Full
        );
    }

    // ── collapsed_backstop_target: the 1500ms open-backstop's fire-time gate ──

    #[test]
    fn backstop_grows_a_visible_stranded_collapsed_panel() {
        // The morph never ran (occluded window): visible + ~1px → force to
        // the golden-ratio split width.
        assert_eq!(
            collapsed_backstop_target(true, 1.0, 1600.0),
            Some(golden_ratio_browser_width(1600.0))
        );
    }

    #[test]
    fn backstop_never_acts_on_a_hidden_panel() {
        // Open-then-fast-close: close_editor_panel hid the warm panel at its
        // ~1px collapsed bounds before the morph crossed MIN_PANEL_WIDTH.
        // Width-only gating would re-grow the hidden webview and emit
        // DividerPositionChanged → preview iframe inset under no visible
        // panel (second emit site of the resize-while-hidden bug class).
        assert_eq!(collapsed_backstop_target(false, 1.0, 1600.0), None);
    }

    #[test]
    fn backstop_never_overrides_a_completed_morph_or_user_drag() {
        // ≥ MIN width covers a completed morph, a user drag, and full-width.
        assert_eq!(collapsed_backstop_target(true, MIN_PANEL_WIDTH, 1600.0), None);
        assert_eq!(collapsed_backstop_target(true, 800.0, 1600.0), None);
    }

    // ── panel_slot_geometry: the single slot's occupant geometry ──

    #[test]
    fn browser_slot_sits_below_titlebar() {
        // The browser-panel hosts external pages that don't paint the shell's
        // titlebar strip — it sits below the titlebar (the old below_titlebar
        // mode, now intrinsic to the label instead of a DividerState flag).
        assert_eq!(
            panel_slot_geometry(true, 500.0, 1000.0),
            (0.0, TITLEBAR_HEIGHT, 500.0, 1000.0 - TITLEBAR_HEIGHT)
        );
    }

    #[test]
    fn editor_slot_owns_full_height() {
        // The editor panel has its own nav surface — full height, y = 0.
        assert_eq!(panel_slot_geometry(false, 500.0, 1000.0), (0.0, 0.0, 500.0, 1000.0));
    }

    // ── PanelOccupant: who fills the single panel slot (SSOT)

    #[test]
    fn slot_occupant_prefers_browser_then_editor_then_empty() {
        // Single slot: a live browser-panel IS the occupant (precedence over the
        // editor), mirroring set_divider_position / update_action_panel_bump.
        assert_eq!(slot_occupant(true, true),  Some(PanelOccupant::Browser));
        assert_eq!(slot_occupant(true, false), Some(PanelOccupant::Browser));
        assert_eq!(slot_occupant(false, true), Some(PanelOccupant::Editor));
        assert_eq!(slot_occupant(false, false), None);
    }

    #[test]
    fn panel_occupant_intrinsics_map_to_label_and_chrome() {
        assert_eq!(PanelOccupant::Browser.label(), crate::plugins::commands::BROWSER_PANEL_LABEL);
        assert_eq!(PanelOccupant::Editor.label(), crate::plugins::commands::ACTION_PANEL_LABEL);
        // Browser sits below the titlebar + gets the plugin chrome; editor is full-height.
        assert!(PanelOccupant::Browser.is_below_titlebar() && PanelOccupant::Browser.shows_plugin_titlebar());
        assert!(!PanelOccupant::Editor.is_below_titlebar() && !PanelOccupant::Editor.shows_plugin_titlebar());
        // Both occupants hide the corner Edit affordance (an action is in progress).
        assert!(PanelOccupant::Editor.hides_edit_affordance() && PanelOccupant::Browser.hides_edit_affordance());
        // Composer: same webview label + geometry as Editor. The composer owns its
        // own header in the frontend — the shell must NOT paint the plugin titlebar
        // strip (that would leak "Email" onto the preview pane).
        assert_eq!(PanelOccupant::Composer.label(), crate::plugins::commands::ACTION_PANEL_LABEL);
        assert!(!PanelOccupant::Composer.is_below_titlebar());
        assert!(!PanelOccupant::Composer.shows_plugin_titlebar());
        assert!(PanelOccupant::Composer.hides_edit_affordance());
    }

    #[test]
    fn panel_right_edge_equals_the_boundary_for_every_occupant() {
        // The core invariant the regression broke: the panel's right edge equals
        // the boundary (inset) for EVERY occupant, regardless of preview MODEL
        // (editor/composer = origin-shift Tiled; browser = full-window InsetLeft).
        // Panel-to-boundary flush is occupant-agnostic; the preview model is what
        // differs (covered by the panel_geometry_{tiled,inset_left} tests). Uses
        // the PRODUCTION calculator, not the legacy occupant-blind helper.
        let (win_w, win_h) = (1400.0, 900.0);
        for occ in [PanelOccupant::Editor, PanelOccupant::Composer, PanelOccupant::Browser] {
            let g = panel_geometry(Some(occ), true, false, 500.0, win_w, win_h);
            let (px, py, pw, _ph) = g.panel_rect.expect("panel shown");
            assert_eq!(px + pw, g.inset, "panel.right must equal the boundary for {occ:?}");
            assert_eq!(py, if occ.is_below_titlebar() { TITLEBAR_HEIGHT } else { 0.0 });
        }
    }

    // ── panel_geometry: the single calculator ──────────────────────

    #[test]
    fn a_document_opens_full_window_and_a_site_at_its_split() {
        assert!(panel_fills_window(true, 1400.0));
        assert_eq!(editor_open_width(panel_fills_window(true, 1400.0), 500.0, 1400.0), 1400.0);
        assert_eq!(editor_open_width(panel_fills_window(false, 1400.0), 500.0, 1400.0), 500.0);
    }

    #[test]
    fn every_panel_fills_a_window_too_narrow_for_two_panes() {
        // Half of a 1920 px screen at 150 %, the window floor: the editor, the
        // composer and a network's editor (Matters) each take the whole window.
        assert!(panel_fills_window(false, 640.0));
        // One pixel short of two panes still takes turns; at the boundary both fit.
        assert!(panel_fills_window(false, TWO_PANE_MIN_WIDTH - 1.0));
        assert!(!panel_fills_window(false, TWO_PANE_MIN_WIDTH));
        assert_eq!(editor_open_width(false, 500.0, TWO_PANE_MIN_WIDTH), MIN_PANEL_WIDTH);
    }

    #[test]
    fn panel_geometry_empty_slot_gives_full_preview() {
        // No occupant, or panel not visible → preview owns the window, no panel.
        let g = panel_geometry(None, false, false, 500.0, 1400.0, 900.0);
        assert_eq!(g.panel_rect, None);
        assert_eq!(g.preview, PreviewPlacement::Full);
        assert_eq!(g.inset, 0.0);
        // Stale occupant but not visible → still Full.
        let g2 = panel_geometry(Some(PanelOccupant::Editor), false, false, 500.0, 1400.0, 900.0);
        assert_eq!(g2.preview, PreviewPlacement::Full);
        assert_eq!(g2.panel_rect, None);
    }

    #[test]
    fn panel_geometry_tiled_for_full_height_occupants() {
        // Full-height occupants (Editor, Composer) use the origin-shift Tiled
        // model — panel.right == preview tile x == inset.
        let (win_w, win_h) = (1400.0, 900.0);
        for occ in [PanelOccupant::Editor, PanelOccupant::Composer] {
            let g = panel_geometry(Some(occ), true, false, 500.0, win_w, win_h);
            let (px, py, pw, _ph) = g.panel_rect.expect("panel shown");
            let PreviewPlacement::Tiled { x, .. } = g.preview else {
                panic!("expected Tiled for {occ:?}, got {:?}", g.preview)
            };
            assert_eq!(px + pw, x, "panel.right == preview.left for {occ:?}");
            assert_eq!(x, g.inset, "inset == boundary for {occ:?}");
            assert_eq!(py, 0.0, "full-height occupant starts at y=0");
        }
    }

    #[test]
    fn the_covered_divider_edge_in_style_css_is_the_one_rust_leaves() {
        let css = include_str!("../../../../../apps/desktop/app/style.css");
        assert!(css.contains(&format!("left: calc(100% - {FULL_PAGE_EDGE}px);\n    width: {FULL_PAGE_EDGE}px;")));
    }

    #[test]
    fn a_full_width_page_keeps_the_titlebar_and_the_divider_edge() {
        let g = panel_geometry(Some(PanelOccupant::Browser), true, true, 500.0, 1400.0, 900.0);
        assert_eq!(g.panel_rect, Some((0.0, TITLEBAR_HEIGHT, 1400.0 - FULL_PAGE_EDGE, 900.0 - TITLEBAR_HEIGHT)));
        assert_eq!(g.preview, PreviewPlacement::InsetLeft { x: 1400.0 }, "the shell paints the titlebar");
        assert_eq!(g.inset, 1400.0);
    }

    #[test]
    fn panel_geometry_inset_left_for_browser() {
        // Browser (below-titlebar) uses InsetLeft: preview stays full-window
        // (origin 0); content is inset by --action-panel-width=x.
        // The panel's right edge still equals the inset boundary (flush invariant
        // for the panel itself; the preview does not shift its origin here).
        let (win_w, win_h) = (1400.0, 900.0);
        let width = 500.0;
        let g = panel_geometry(Some(PanelOccupant::Browser), true, false, width, win_w, win_h);
        let (px, py, pw, _ph) = g.panel_rect.expect("panel shown");
        // Preview is InsetLeft (not Tiled).
        let PreviewPlacement::InsetLeft { x } = g.preview else {
            panic!("expected InsetLeft for Browser, got {:?}", g.preview)
        };
        // inset == x == panel width (the boundary).
        assert_eq!(x, g.inset, "inset == boundary for Browser");
        // Panel right edge == clamped width (flush invariant on the panel side).
        assert_eq!(px + pw, x, "panel.right == inset boundary for Browser");
        // Browser sits below the titlebar.
        assert_eq!(py, TITLEBAR_HEIGHT, "browser panel starts at TITLEBAR_HEIGHT");
    }

    #[test]
    fn panel_geometry_full_width_hides_preview() {
        let g = panel_geometry(Some(PanelOccupant::Editor), true, true, 500.0, 1400.0, 900.0);
        assert_eq!(g.preview, PreviewPlacement::Hidden);
        assert_eq!(g.panel_rect, Some((0.0, 0.0, 1400.0, 900.0)));
        assert_eq!(g.inset, 1400.0);
    }

    #[test]
    fn panel_geometry_clamps_oversized_position() {
        // Position beyond the window keeps MIN_PANEL_WIDTH of preview (same clamp
        // as plan_preview_placement / the panel writers).
        let g = panel_geometry(Some(PanelOccupant::Editor), true, false, 99999.0, 1000.0, 800.0);
        let (_x, _y, pw, _h) = g.panel_rect.unwrap();
        assert_eq!(pw, clamp_panel_width_to_window(99999.0, 1000.0));
        assert_eq!(g.inset, clamp_panel_width_to_window(99999.0, 1000.0));
    }

    // ── DividerState: Mutex<PanelLayoutInner> ───────────────────
    // Verifies the facade API is API-identical to the old atomic version and
    // that snapshot() returns a coherent consistent triple.

    #[test]
    fn divider_state_defaults_to_expected_initial_values() {
        let s = DividerState::new();
        assert_eq!(s.get_position(), DEFAULT_ACTION_PANEL_WIDTH);
        assert!(!s.get_is_full_width());
        assert!(!s.get_panel_visible());
        // Fresh state hosts no composer (no panel at all).
        assert!(!s.get_panel_is_composer());
    }

    #[test]
    fn divider_state_set_get_panel_is_composer() {
        // Tracks the composer/editor distinction WITHOUT reading webview.url()
        // (which crashes a mid-navigation panel). Set true only for the email
        // composer; false for a plain editor / prewarm / destroy.
        let s = DividerState::new();
        s.set_panel_is_composer(true);
        assert!(s.get_panel_is_composer());
        s.set_panel_is_composer(false);
        assert!(!s.get_panel_is_composer());
    }

    #[test]
    fn divider_state_composer_flag_is_independent_of_layout() {
        // The composer flag must not perturb the layout triple, and vice versa —
        // they are orthogonal fields under the one lock.
        let s = DividerState::new();
        s.set_position(500.0);
        s.set_full_width_and_visible(true, true);
        s.set_panel_is_composer(true);
        let snap = s.snapshot();
        assert_eq!(snap.position, 500.0);
        assert!(snap.is_full_width);
        assert!(snap.panel_visible);
        assert!(s.get_panel_is_composer());

        s.set_panel_is_composer(false);
        // Flipping composer leaves the layout untouched.
        let snap = s.snapshot();
        assert_eq!(snap.position, 500.0);
        assert!(snap.is_full_width);
        assert!(snap.panel_visible);
        assert!(!s.get_panel_is_composer());
    }

    #[test]
    fn divider_state_set_get_position_round_trips() {
        let s = DividerState::new();
        s.set_position(600.0);
        assert_eq!(s.get_position(), 600.0);
    }

    #[test]
    fn divider_state_set_position_clamps_to_min() {
        let s = DividerState::new();
        s.set_position(10.0); // below MIN_PANEL_WIDTH
        assert_eq!(s.get_position(), MIN_PANEL_WIDTH);
    }

    #[test]
    fn divider_state_set_position_clamps_to_max() {
        let s = DividerState::new();
        s.set_position(MAX_ACTION_PANEL_WIDTH + 1.0);
        assert_eq!(s.get_position(), MAX_ACTION_PANEL_WIDTH);
    }

    #[test]
    fn divider_state_set_get_is_full_width() {
        let s = DividerState::new();
        s.set_is_full_width(true);
        assert!(s.get_is_full_width());
        s.set_is_full_width(false);
        assert!(!s.get_is_full_width());
    }

    #[test]
    fn divider_state_set_get_panel_visible() {
        let s = DividerState::new();
        s.set_panel_visible(true);
        assert!(s.get_panel_visible());
        s.set_panel_visible(false);
        assert!(!s.get_panel_visible());
    }

    #[test]
    fn divider_state_snapshot_returns_coherent_triple() {
        // snapshot() must return a consistent view: here we set all three and
        // verify the triple matches. The key invariant is that snapshot() uses
        // a SINGLE lock acquisition so the three values are always from the
        // same atomic snapshot (no tearing between reads).
        let s = DividerState::new();
        s.set_position(750.0);
        s.set_is_full_width(true);
        s.set_panel_visible(true);
        let snap = s.snapshot();
        assert_eq!(snap.position, 750.0);
        assert!(snap.is_full_width);
        assert!(snap.panel_visible);
    }

    #[test]
    fn divider_state_snapshot_reflects_partial_updates() {
        let s = DividerState::new();
        s.set_panel_visible(true);
        // Only panel_visible is set; is_full_width stays false.
        let snap = s.snapshot();
        assert!(!snap.is_full_width, "is_full_width should still be false");
        assert!(snap.panel_visible, "panel_visible should now be true");
    }

    /// Concurrent-write coherence test for the SSOT invariant.
    ///
    /// Spawns N writer threads hammering `set_full_width_and_visible` and
    /// `set_position` while M reader threads call `snapshot()` and assert
    /// that every observed snapshot is one of the WRITTEN coherent
    /// combinations — never a torn/never-written state.
    ///
    /// The two written (is_full_width, panel_visible) pairs are:
    ///   - OPEN  : (false, true)  — panel visible, not full-width
    ///   - CLOSED: (false, false) — panel hidden
    ///
    /// A torn read would produce (true, false) or (true, true) which
    /// neither writer ever writes — or a position that is neither 400.0
    /// nor 700.0 (the two clamped values the writers commit).
    #[test]
    fn divider_state_concurrent_ssot_invariant() {
        use std::sync::Arc;

        const N_WRITERS: usize = 4;
        const N_READERS: usize = 4;
        const ITERS: usize = 2_000;

        let state = Arc::new(DividerState::new());

        // Seed a known position first so readers have a valid starting point.
        state.set_position(400.0);
        state.set_full_width_and_visible(false, false);

        let mut handles = Vec::with_capacity(N_WRITERS + N_READERS);

        // Writers: alternate between two coherent (fw, pv) pairs and two
        // valid positions. Neither pair contains is_full_width=true, so any
        // snapshot with is_full_width=true is a torn write.
        for i in 0..N_WRITERS {
            let s = Arc::clone(&state);
            handles.push(std::thread::spawn(move || {
                for iter in 0..ITERS {
                    if (i + iter) % 2 == 0 {
                        // OPEN combination
                        s.set_full_width_and_visible(false, true);
                        s.set_position(700.0);
                    } else {
                        // CLOSED combination
                        s.set_full_width_and_visible(false, false);
                        s.set_position(400.0);
                    }
                }
            }));
        }

        // Readers: every snapshot must satisfy the coherence invariant.
        // is_full_width is NEVER written true by any writer above; a torn
        // read of the two booleans could produce (true, *) — that's the
        // canary for a lock tear.
        for _ in 0..N_READERS {
            let s = Arc::clone(&state);
            handles.push(std::thread::spawn(move || {
                for _ in 0..ITERS {
                    let snap = s.snapshot();
                    assert!(
                        !snap.is_full_width,
                        "snapshot() returned is_full_width=true — torn write detected! \
                         snap=(pos={}, fw={}, pv={})",
                        snap.position, snap.is_full_width, snap.panel_visible
                    );
                    // Position must be one of the two values the writers commit
                    // (after clamping: 400.0 and 700.0 are both in [MIN, MAX]).
                    let pos = snap.position;
                    assert!(
                        (pos - 400.0).abs() < f64::EPSILON
                            || (pos - 700.0).abs() < f64::EPSILON,
                        "snapshot() returned unexpected position {} — should be 400.0 or 700.0",
                        pos
                    );
                }
            }));
        }

        for h in handles {
            h.join().expect("thread panicked");
        }
    }
}

#[cfg(test)]
mod golden_ratio_tests {
    use super::*;

    #[test]
    fn test_golden_ratio_width_standard_1440() {
        let width = golden_ratio_browser_width(1440.0);
        // 1440 / (1 + 1.618) = 1440 / 2.618 ≈ 550.04
        assert!((width - 550.0).abs() < 2.0, "Expected ~550 for 1440px, got {}", width);
    }

    #[test]
    fn test_golden_ratio_width_standard_1920() {
        let width = golden_ratio_browser_width(1920.0);
        // 1920 / 2.618 ≈ 733.4
        assert!((width - 733.0).abs() < 2.0, "Expected ~733 for 1920px, got {}", width);
    }

    #[test]
    fn test_golden_ratio_width_clamped_min() {
        let width = golden_ratio_browser_width(300.0);
        // 300 / 2.618 ≈ 114.6, should be clamped to MIN_PANEL_WIDTH (390)
        assert_eq!(width, MIN_PANEL_WIDTH, "Should clamp to minimum");
    }

    #[test]
    fn test_golden_ratio_width_clamped_max() {
        let width = golden_ratio_browser_width(5000.0);
        // 5000 / 2.618 ≈ 1910, dynamic max = 5000 - 4 - 100 = 4896
        // Golden ratio result (1910) is within range, so no clamping needed
        assert!((width - 1910.0).abs() < 2.0, "Expected ~1910 for 5000px, got {}", width);
    }

    #[test]
    fn test_golden_ratio_width_is_smaller_segment() {
        let window = 1440.0;
        let browser = golden_ratio_browser_width(window);
        let preview = window - browser;
        // Browser should be the smaller segment (< 50% of window)
        assert!(browser < preview, "Browser ({}) should be narrower than preview ({})", browser, preview);
    }
}

#[cfg(test)]
mod rust_morph_tests {
    use super::morph_enabled_from;

    // ── Default (no env var) ──────────────────────────────────────────────────

    #[test]
    fn none_is_default_on() {
        assert!(morph_enabled_from(None), "None → default ON");
    }

    // ── Opt-out tokens ────────────────────────────────────────────────────────

    #[test]
    fn zero_opts_out() {
        assert!(!morph_enabled_from(Some("0")));
    }

    #[test]
    fn false_opts_out() {
        assert!(!morph_enabled_from(Some("false")));
    }

    #[test]
    fn off_opts_out() {
        assert!(!morph_enabled_from(Some("off")));
    }

    #[test]
    fn no_opts_out() {
        assert!(!morph_enabled_from(Some("no")));
    }

    #[test]
    fn webview_opts_out() {
        assert!(!morph_enabled_from(Some("webview")));
    }

    #[test]
    fn empty_string_opts_out() {
        assert!(!morph_enabled_from(Some("")));
    }

    #[test]
    fn whitespace_and_mixed_case_false_opts_out() {
        // Whitespace trimming + case folding must both apply.
        assert!(!morph_enabled_from(Some("  FALSE  ")));
    }

    // ── Opt-in tokens ─────────────────────────────────────────────────────────

    #[test]
    fn one_opts_in() {
        assert!(morph_enabled_from(Some("1")));
    }

    #[test]
    fn true_str_opts_in() {
        assert!(morph_enabled_from(Some("true")));
    }

    #[test]
    fn yes_opts_in() {
        assert!(morph_enabled_from(Some("yes")));
    }

    #[test]
    fn arbitrary_non_opt_out_opts_in() {
        assert!(morph_enabled_from(Some("anything")));
    }
}
