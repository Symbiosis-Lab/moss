//! App-process morph clock for the editor open/close animation.
//!
//! DESIGN RATIONALE
//! ─────────────────
//! The JS open morph (`animateEditorOpen` in `divider.ts`) drives the divider
//! sweep via `requestAnimationFrame`. WebKit suspends rAF while a webview is
//! OCCLUDED — and at ~1px the freshly-collapsed panel IS occluded (it has no
//! visible content yet). The result: the morph silently stalls, leaving the
//! panel invisible at ~1px until the 1500ms backstop fires.
//!
//! This module drives the morph from a `tokio::time::interval` clock in the
//! APP PROCESS, which is immune to webview occlusion (on by default; opt out
//! with `MOSS_RUST_MORPH=0/false/off/no/webview/""`). Each tick hops to the main
//! thread (AppKit / WKWebView bounds must be set from the main thread) and writes
//! the panel + preview geometry exactly as `set_divider_position` does. The
//! animation is an ease-out lerp matching the JS morph's ~300ms duration.
//!
//! GENERATION GUARD
//! ────────────────
//! A global `AtomicU64` generation counter ensures only ONE morph is in-flight
//! at a time. Each spawn atomically bumps the counter; each spawned task
//! captures its generation at birth and exits on the first tick where the live
//! counter has advanced past it.
//!
//! OPEN AND CLOSE
//! ──────────────
//! `spawn_morph` drives the open sweep (1px → split width). `try_slide_shut`
//! drives the close sweep (live width → 0) for the editor and a signed-in page,
//! and on its final tick runs the teardown it was given instead of committing a
//! width. Both share `spawn_sweep`; only the final-tick `FinalAction` differs. A
//! re-open's generation bump cancels an in-flight close before its teardown. A
//! close that should not slide (`slide_start`) is torn down at once by its
//! caller.
//!
//! MODULE CONVENTIONS
//! ──────────────────
//! - `morph_width` is a pure function (no Tauri, no I/O) and carries unit tests.
//! - `spawn_morph` / `try_slide_shut` are the only entry points that touch
//!   Tauri state.
//! - Geometry writes reuse `crate::plugins::runtime::set_divider_position`
//!   (commit=false for transient frames, commit=true for the final tick).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::system::utils::PanelSnapshot;

/// Global morph generation. Atomically bumped on every `spawn_morph` call.
/// A tick's captured generation vs. the live value tells it whether a newer
/// morph has superseded it.
static MORPH_GENERATION: AtomicU64 = AtomicU64::new(0);

/// True for the whole editor-CLOSE span: from `begin_close()` (BEFORE the
/// pre-teardown flush, which can take up to FLUSH_TIMEOUT) through the close
/// morph's final-tick teardown. Throughout this span `panel_visible` is still
/// true (the panel is on-screen, collapsing) but the editor is committed to
/// closing and `currentView` has already been cleared frontend-side. The flag
/// lets the two interruption points handle that span safely:
///   - a stray drag (`cancel_for_drag`) leaves the close to
///     finish instead of cancelling it into a stuck half-collapsed panel.
///   - `present_panel` (a re-open) preempts the close (cancel + re-grow) instead
///     of early-returning "already visible" and dropping the re-open.
/// `close_editor_panel` re-checks it AFTER the flush and aborts the teardown if a
/// preempt cleared it during the flush window.
/// A signed-in page's slide holds it too, from `try_slide_shut`.
/// Set true by `begin_close()` and `arm_slide`; cleared by `end_close()`, an
/// open/commit sweep, `cancel_morph`, and the close sweep's final-tick teardown.
static IS_CLOSING: AtomicBool = AtomicBool::new(false);

/// Whether a close is in progress (the editor's flush and slide, or a signed-in page's slide).
pub fn is_closing() -> bool {
    IS_CLOSING.load(Ordering::Acquire)
}

/// Mark the start of an editor close, BEFORE the pre-teardown flush, so the whole
/// commit-to-close span (not just the morph) is guarded against a racing re-open
/// or stray drag. Cleared by `end_close()` / `cancel_morph` / a superseding open.
pub fn begin_close() {
    IS_CLOSING.store(true, Ordering::Release);
}

/// Mark the end of an editor close (normal teardown completion). Idempotent.
pub fn end_close() {
    IS_CLOSING.store(false, Ordering::Release);
}

/// Ease-out quadratic: slow down as t → 1.
///
/// Uses the same family as the drag-snap easing in divider.ts (1-(1-t)^2).
/// Pure — no side effects.
#[inline]
fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t) * (1.0 - t)
}

/// Pure lerp + clamp. The single pure kernel used by the tick loop and by tests.
///
/// Returns the interpolated panel width at time parameter `t` (0.0 … 1.0).
/// - t = 0.0 → `from`
/// - t = 1.0 → `to`
/// - t outside [0,1] is clamped before easing, so the result is always in
///   `[from.min(to), from.max(to)]`.
/// - The ease-out curve makes the sweep decelerate into the target.
pub fn morph_width(from: f64, to: f64, t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    from + (to - from) * ease_out(t)
}

/// Morph duration — matches `MERGE_DURATION` in divider.ts (300 ms).
const MORPH_DURATION: Duration = Duration::from_millis(300);

/// Tick interval — ~60 fps, matching a typical rAF cadence.
const TICK_INTERVAL: Duration = Duration::from_millis(16);

/// Cancel any in-flight morph by bumping the generation counter.
///
/// Each spawned morph task captures its generation at birth and exits on the
/// first tick where the live counter has advanced past it. Bumping here makes
/// every currently-running tick see a stale generation and return immediately
/// (within at most one TICK_INTERVAL ≈ 16ms).
///
/// This is a single atomic bump — it takes no lock, cannot deadlock, and is
/// always safe to call even when no morph is running (the increment is
/// harmless).
///
/// Cancelling ABORTS an in-flight close morph (it clears `IS_CLOSING` so the
/// close's final-tick teardown never runs) — callers that cancel a close (a
/// re-open in `present_panel`, a workspace/shutdown teardown) own the resulting
/// state themselves. A stray drag does not cancel a close (`cancel_for_drag`).
///
/// Callers:
/// - `close_editor_panel`: so an in-flight open morph stops instead of ticking
///   ~300ms against the hidden panel.
/// - `cancel_for_drag`: so a user drag cancels any in-flight OPEN morph (no
///   drag-vs-morph oscillation), never a close.
/// - `present_panel` (re-open preempt) and workspace/shutdown teardown.
pub fn cancel_morph() {
    MORPH_GENERATION.fetch_add(1, Ordering::AcqRel);
    IS_CLOSING.store(false, Ordering::Release);
}

/// Spawn a tokio task that sweeps the divider from `from` to `to` over
/// ~300ms using an ease-out curve. The task runs in the app process and is
/// immune to webview occlusion (unlike rAF). Each tick hops to the main thread
/// to call the AppKit / WKWebView bounds writers.
///
/// Calling `spawn_morph` cancels any previously in-flight morph via the
/// generation guard.
///
/// # Arguments
/// * `app`  — Tauri app handle (cloned internally).
/// * `from` — Starting divider position (logical pixels).
/// * `to`   — Target divider position (logical pixels).
pub fn spawn_morph(app: &tauri::AppHandle, from: f64, to: f64) {
    spawn_sweep(app, from, to, FinalAction::Commit);
}

/// The width a close slide starts from, or `None` when the panel closes at
/// once: the morph turned off, reduced motion, no visible panel, or a panel
/// that fills the window (its collapse would start with a jump from the split
/// width). It starts where the panel is on screen, not at the committed split:
/// after a divider left-snap the JS merge has already swept the panel toward
/// the seam, and the committed width would re-expand it first.
fn slide_start(snap: Option<PanelSnapshot>, live: Option<f64>, morph: bool, reduced: bool) -> Option<f64> {
    let snap = snap?;
    (morph && !reduced && snap.panel_visible && !snap.is_full_width).then(|| live.unwrap_or(snap.position))
}

/// Decide whether a close slides and, when it does, mark it closing so a drag
/// or an arrow key leaves it to finish (`cancel_for_drag`).
fn arm_slide(snap: Option<PanelSnapshot>, live: Option<f64>, morph: bool, reduced: bool) -> Option<f64> {
    let from = slide_start(snap, live, morph, reduced)?;
    begin_close();
    Some(from)
}

/// Slide the panel's occupant shut and run `finish` on the last frame, the one
/// close sweep for the editor and a signed-in page. False when it should close
/// at once instead (`slide_start`). A re-open's sweep cancels it before
/// `finish` runs, because the panel must stay up to re-grow.
pub fn try_slide_shut(app: &tauri::AppHandle, finish: Box<dyn FnOnce(&tauri::AppHandle) + Send>) -> bool {
    use crate::system::utils::{motion_reduced, rust_morph_enabled, DividerState};
    use tauri::Manager;
    let snap = app.try_state::<DividerState>().map(|s| s.snapshot());
    let live = crate::plugins::runtime::live_panel_logical_width(app);
    let Some(from) = arm_slide(snap, live, rust_morph_enabled(), motion_reduced()) else { return false };
    spawn_sweep(app, from, 0.0, FinalAction::Close(finish));
    true
}

/// A drag or a programmatic divider move stops an open sweep; a close is left
/// to finish, since cancelling it would strand the panel half shut. False when
/// a close is in progress.
pub fn cancel_for_drag() -> bool {
    if is_closing() {
        return false;
    }
    cancel_morph();
    true
}

/// What a sweep does on its FINAL tick — the only behavioral difference between
/// the open and close morphs.
enum FinalAction {
    /// Open / resize: persist the final width as the user's chosen split
    /// (`write_divider_tick` with `commit = true`).
    Commit,
    /// Close: run the occupant's teardown (hide or destroy, restore, emit).
    Close(Box<dyn FnOnce(&tauri::AppHandle) + Send>),
}

/// Shared sweep driver for the open (`spawn_morph`) and close
/// (`try_slide_shut`) morphs. Runs a tokio interval in the app process
/// (immune to webview rAF occlusion), writing geometry on the main thread each
/// tick via `write_divider_tick`; the FINAL tick runs `final_action`. Each call
/// bumps the generation, so a newer sweep (or `cancel_morph`) supersedes any
/// in-flight one.
fn spawn_sweep(app: &tauri::AppHandle, from: f64, to: f64, final_action: FinalAction) {
    // An open sweep supersedes any in-flight close; a close sweep was marked
    // closing by `arm_slide`.
    if matches!(final_action, FinalAction::Commit) {
        IS_CLOSING.store(false, Ordering::Release);
    }
    // Bump the generation. Any older tick that checks MORPH_GENERATION will see
    // a stale value and exit.
    let gen = MORPH_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    let app = app.clone();
    let closes = matches!(final_action, FinalAction::Close(_));
    let mut final_action = Some(final_action);

    tauri::async_runtime::spawn(async move {
        let start = Instant::now();
        let mut interval = tokio::time::interval(TICK_INTERVAL);
        // The first tick fires immediately; we want to skip it and start with
        // the actual elapsed time from `start`. Use `MissedTickBehavior::Skip`
        // so a slow main-thread hop doesn't cause burst ticks on catch-up.
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            interval.tick().await;

            // Generation guard: a newer morph has taken over — exit immediately.
            if MORPH_GENERATION.load(Ordering::Acquire) != gen {
                return;
            }

            let elapsed = start.elapsed();
            let t = (elapsed.as_secs_f64() / MORPH_DURATION.as_secs_f64()).clamp(0.0, 1.0);
            let w = morph_width(from, to, t);
            let is_final = t >= 1.0;
            let last = if is_final { final_action.take() } else { None };

            // Geometry writes MUST happen on the main thread (AppKit constraint).
            // Clone once for the closure capture; call run_on_main_thread via
            // &self (it doesn't consume) so `app` is reused across loop iters.
            let app_for_closure = app.clone();
            let dispatch = app.run_on_main_thread(move || {
                // Re-check generation on the main thread (a superseding morph
                // may have been queued between the async check and the dispatch).
                if MORPH_GENERATION.load(Ordering::Acquire) != gen {
                    return;
                }
                match last {
                    Some(FinalAction::Commit) => write_divider_tick(&app_for_closure, w, true),
                    Some(FinalAction::Close(finish)) => {
                        finish(&app_for_closure);
                        IS_CLOSING.store(false, Ordering::Release);
                    }
                    // Transient frame: native bounds only, nothing persisted.
                    None => write_divider_tick(&app_for_closure, w, false),
                }
            });

            // If the FINAL close tick could not be dispatched to the main thread
            // (event loop gone — only happens at app teardown), the closure never
            // ran to clear IS_CLOSING. Clear it here so the flag isn't left stuck
            // true. Safe: a failed dispatch means the loop is dying, so no newer
            // close can be racing this clear.
            if is_final && dispatch.is_err() && closes {
                IS_CLOSING.store(false, Ordering::Release);
            }

            if is_final {
                return;
            }
        }
    });
}

// Origin-driven continuous tile: write_boundary natively resizes the PANEL to
// [0,0,clamped,h] AND moves the preview's ORIGIN to `clamped` (full width held —
// move-only, no realloc → no IOSurface realloc, no blank). The preview is always
// tiled, so there is no Full<->Tiled transition and thus no drag start/release
// flash (cross-process AppKit<->WebKit skew). The shell holds
// --action-panel-width at 0 and slides the visible band via
// --preview-width-inset (body inset), written locally by divider.ts on the same
// tick; origin + (window - inset) == window is invariant, so the right-anchored
// pills stay put.
//
// The natively-resized view is whichever panel occupies the single slot —
// browser-panel when open (below-titlebar frame), else the editor action-panel
// (full height). `slot_occupant` carries the choice as data so BOTH occupants
// flow through the same tiling.
//
// The preview origin only moves over a VISIBLE, non-full-width, FULL-HEIGHT
// (non-below-titlebar) panel: the collapsed-open backstop / full-width editor
// must not pull the preview onto the screen, and the below-titlebar
// browser-panel keeps the preview at full-window (origin 0) — the frontend
// updates --action-panel-width per drag tick for the content inset instead
// (InsetLeft model, PreviewTiling{tiled:false}).
//
// One lock → coherent pair snapshot; guard dropped before the set_bounds call so
// the lock is never held across Tauri APIs.
//
// The y position is invariant per occupant (exactly what creation wrote);
// writing it again via set_bounds is an identity move that keeps the whole
// update a single atomic native frame mutation.

/// Write the divider boundary geometry to the native webview bounds.
///
/// This is the single shared writer for both the JS drag/sweep command
/// (`set_divider_position`) and the Rust morph tick (`write_divider_tick`).
///
/// Steps:
///   1. Clamp `x` to `[0, win_w]`.
///   2. If `commit`, persist as the user's chosen split (`DividerState.position`).
///   3. Resize the occupant panel webview (occupant-aware).
///   4. Move the preview origin under the full triple guard:
///      `visible && !full_width && !occ.is_below_titlebar()`.
///
/// Does NOT read the window size (caller passes `win_w`/`win_h`) and does NOT
/// emit any event — both are call-site responsibilities that differ between the
/// two callers.
///
/// Returns `Err` if the panel `set_bounds` call fails; the preview write is
/// best-effort (`let _`). The caller decides whether to propagate (`?`) or
/// swallow (`let _`) the error.
///
/// MUST be called from the main thread (AppKit / WKWebView constraint).
pub(crate) fn write_boundary(
    app: &tauri::AppHandle,
    x: f64,
    win_w: f64,
    win_h: f64,
    commit: bool,
) -> Result<(), String> {
    use crate::system::utils::{divider_commit_value, logical_rect, DividerState};
    use tauri::Manager;

    let clamped = x.clamp(0.0, win_w);

    if let Some(value) = divider_commit_value(commit, clamped) {
        if let Some(state) = app.try_state::<DividerState>() {
            state.set_position(value);
        }
    }

    if let Some(occ) = crate::system::utils::slot_occupant(
        app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL).is_some(),
        app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL).is_some(),
    ) {
        let (px, py, pw, ph) = occ.panel_rect(clamped, win_h);
        if let Some(panel) = app.get_webview(occ.label()) {
            crate::platform::set_child_webview_bounds(&panel, logical_rect(px, py, pw, ph))
                .map_err(|e| format!("Failed to set {} webview bounds: {}", occ.label(), e))?;
        }
        crate::plugins::runtime::browser::divider::place_zone(app, Some((occ, (px, py, pw, ph))));

        let (visible, full_width) = app
            .try_state::<DividerState>()
            .map(|s| { let snap = s.snapshot(); (snap.panel_visible, snap.is_full_width) })
            .unwrap_or((false, false));
        if visible && !full_width && !occ.is_below_titlebar() {
            if let Some(preview) = app.get_webview("preview") {
                let _ = preview.set_auto_resize(false);
                let _ = crate::platform::set_child_webview_bounds(&preview, logical_rect(clamped, 0.0, win_w, win_h));
            }
        }
    }

    Ok(())
}

/// Write one morph tick's geometry to the native webview bounds.
///
/// Reads the live window size, delegates the clamp+commit+bounds writes to
/// `write_boundary`, then re-snapshots `(visible, full_width)` and emits
/// `DividerPositionChanged` so the shell CSS inset tracks the growing panel.
///
/// The emit is ABSENT from `write_boundary` and from `set_divider_position`
/// (its JS caller drives the inset via divider.ts on the same tick). It lives
/// here because the Rust morph has no frontend rAF driver — without it the
/// content jumps to the target inset while the native panel is still growing.
///
/// MUST be called from the main thread.
fn write_divider_tick(app: &tauri::AppHandle, w: f64, commit: bool) {
    use crate::system::utils::DividerState;
    use tauri::Manager;

    let Some(main_window) = app.get_window("main") else { return };
    let Ok((logical_width, logical_height)) = crate::platform::content_logical_size(&main_window) else { return };

    let _ = write_boundary(app, w, logical_width, logical_height, commit);

    // Re-clamp here so the emit uses the same value that write_boundary wrote
    // to the native bounds (write_boundary clamps internally, but its clamped
    // local is not returned — re-derive rather than duplicate the logic inside).
    let clamped = w.clamp(0.0, logical_width);

    // Drive the shell CSS inset per tick so the preview content band tracks
    // the growing native panel. The JS morph did this via updateWebviewSizes
    // → setPanelWidthVar each rAF; the Rust morph has no frontend driver, so
    // emit DividerPositionChanged — the shell's handler runs
    // updateDividerPosition → setPanelWidthVar (--preview-width-inset for the
    // editor's tiled model). Without this the content jumps to the target inset
    // while the native panel is still growing.
    //
    // Guard: visible && !full_width (no is_below_titlebar — the inset matters
    // even for the browser-panel slot, where the frontend uses InsetLeft).
    // This guard is LOOSER than write_boundary's preview-origin guard
    // (which also excludes is_below_titlebar) — intentionally so, matching
    // the original write_divider_tick behaviour.
    if let Some(state) = app.try_state::<DividerState>() {
        let snap = state.snapshot();
        if snap.panel_visible && !snap.is_full_width {
            crate::events::emit_moss_event(
                app,
                crate::events::MossEvent::DividerPositionChanged { position: clamped },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── morph_width: pure lerp + ease-out ────────────────────────────────────

    #[test]
    fn morph_width_at_t0_returns_from() {
        assert_eq!(morph_width(1.0, 640.0, 0.0), 1.0);
        assert_eq!(morph_width(100.0, 500.0, 0.0), 100.0);
    }

    #[test]
    fn morph_width_at_t1_returns_to() {
        assert!((morph_width(1.0, 640.0, 1.0) - 640.0).abs() < 1e-10);
        assert!((morph_width(640.0, 1.0, 1.0) - 1.0).abs() < 1e-10);
    }

    #[test]
    fn morph_width_clamps_below_zero() {
        // t < 0 → same as t=0 → from
        assert_eq!(morph_width(1.0, 640.0, -0.5), 1.0);
    }

    #[test]
    fn morph_width_clamps_above_one() {
        // t > 1 → same as t=1 → to
        assert!((morph_width(1.0, 640.0, 1.5) - 640.0).abs() < 1e-10);
    }

    #[test]
    fn morph_width_midpoint_is_between_from_and_to() {
        let mid = morph_width(1.0, 640.0, 0.5);
        assert!(mid > 1.0, "midpoint must be > from");
        assert!(mid < 640.0, "midpoint must be < to");
    }

    #[test]
    fn morph_width_is_monotone_opening() {
        // For an open morph (from < to) the value must be strictly non-decreasing.
        let steps: Vec<f64> = (0..=20).map(|i| morph_width(1.0, 640.0, i as f64 / 20.0)).collect();
        for w in steps.windows(2) {
            assert!(
                w[1] >= w[0] - 1e-12,
                "monotone violation: {} then {}",
                w[0],
                w[1]
            );
        }
    }

    #[test]
    fn morph_width_is_monotone_closing() {
        // For a close morph (from > to) the value must be strictly non-increasing.
        let steps: Vec<f64> = (0..=20).map(|i| morph_width(640.0, 1.0, i as f64 / 20.0)).collect();
        for w in steps.windows(2) {
            assert!(
                w[1] <= w[0] + 1e-12,
                "monotone violation (close): {} then {}",
                w[0],
                w[1]
            );
        }
    }

    // ── generation guard: stateless logic test ────────────────────────────────
    // The full async generation guard involves tokio + Tauri handles, so we
    // test the *decision* logic in isolation. `MORPH_GENERATION` is
    // process-global; cargo test runs tests in parallel, so we must use
    // RELATIVE delta assertions (not absolute values) to stay isolation-safe.

    #[test]
    fn generation_bump_makes_old_gen_stale() {
        // Snapshot the current generation before any bump.
        let before = MORPH_GENERATION.load(Ordering::Acquire);

        // One bump (via the public cancel_morph API) must advance the counter
        // by exactly 1, regardless of any concurrent test activity.
        cancel_morph();
        let after_one = MORPH_GENERATION.load(Ordering::Acquire);
        assert!(
            after_one >= before + 1,
            "cancel_morph must advance MORPH_GENERATION (before={before}, after={after_one})"
        );

        // A second bump must advance again — the counter is strictly monotone.
        cancel_morph();
        let after_two = MORPH_GENERATION.load(Ordering::Acquire);
        assert!(
            after_two >= after_one + 1,
            "second cancel_morph must advance again (after_one={after_one}, after_two={after_two})"
        );

        // A task born at `before` would see after_two != before → stale → exit.
        assert_ne!(
            before, after_two,
            "a task born at {before} must see the final value {after_two} as stale"
        );
    }

    const SPLIT: PanelSnapshot = PanelSnapshot { position: 400.0, is_full_width: false, panel_visible: true };

    #[test]
    fn a_close_slides_from_where_a_visible_split_panel_is() {
        assert_eq!(slide_start(Some(SPLIT), Some(380.0), true, false), Some(380.0));
        assert_eq!(slide_start(Some(SPLIT), None, true, false), Some(400.0));
        assert_eq!(slide_start(Some(SPLIT), Some(380.0), false, false), None, "morph off");
        assert_eq!(slide_start(Some(SPLIT), Some(380.0), true, true), None, "reduced motion");
        let full = PanelSnapshot { is_full_width: true, ..SPLIT };
        assert_eq!(slide_start(Some(full), Some(380.0), true, false), None, "fills the window");
        let hidden = PanelSnapshot { panel_visible: false, ..SPLIT };
        assert_eq!(slide_start(Some(hidden), Some(380.0), true, false), None, "not on screen");
        assert_eq!(slide_start(None, Some(380.0), true, false), None);
    }

    // The only test that writes IS_CLOSING.
    #[test]
    fn a_drag_during_a_slide_leaves_it_to_finish() {
        end_close();
        assert_eq!(arm_slide(Some(SPLIT), Some(380.0), true, false), Some(380.0));
        assert!(!cancel_for_drag(), "a drag mid-slide must not evict the sweep");
        assert!(is_closing(), "the slide still owns the panel");
        end_close();
        assert!(cancel_for_drag(), "with no close running, a drag stops an open sweep");
        assert_eq!(arm_slide(Some(SPLIT), Some(380.0), true, true), None);
        assert!(!is_closing(), "a close that does not slide is not marked");
    }
}
