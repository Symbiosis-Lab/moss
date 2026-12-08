//! The fullscreen-safe hide for the persistent `main` window.
//!
//! Kept apart from `window_controller.rs`: the
//! parent file already owns show/create/destroy for both persistent windows
//! and the `prod_lines_per_file` ratchet had no room left for a
//! whole hide state machine on top of that — mirrors how
//! `platform/macos/traffic_light_inset.rs` split out of `window_chrome.rs`
//! for the identical reason. `hide_main`, `complete_pending_main_hide`, and
//! `main_hide_pending_label` are re-exported from `window_controller`, so
//! every existing call site (`system/shutdown.rs`, `system/utils/chrome.rs`,
//! `system/main_window.rs`) is unchanged.
//!
//! Invariant: **the `main` window is never hidden by MOSS'S OWN CODE while
//! its native fullscreen bit is set.** `hide_main` is the sole path; see its
//! own doc and [`plan_hide_main`] for the mechanism. This module cannot cover
//! a hide the SYSTEM performs without going through moss at all — the
//! standard app-menu Hide item (`PredefinedMenuItem::hide` in
//! `startup/app_menu.rs`, AppKit's own `NSApplication hide:`) is deliberately
//! NOT intercepted here; whether that native path leaves a fullscreen window
//! in a bad state is unverified — AppKit is assumed to handle its own hide
//! correctly, and moss should not fight it. If it (or anything else outside
//! moss's control) ever does leave the window hidden-and-fullscreen,
//! `bring_to_front` detects and heals it on the next show — see
//! [`plan_bring_to_front`]'s `recovering_from_hidden_fullscreen`.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};

/// State of a hide `hide_main` deferred behind a fullscreen exit. One typed
/// value instead of a bool + scattered guards: `bring_to_front` reads it to
/// know whether there is a queued hide to cancel, and the
/// `NSWindowDidExitFullScreenNotification` observer (`did_exit_block` in
/// `system/utils/chrome.rs`) reads it to know whether the exit it just saw is
/// one `hide_main` is waiting on (most fullscreen exits are just the user
/// hitting the green button, not a pending hide).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainHidePending {
    /// Nothing queued.
    None,
    /// `hide_main` asked a fullscreen window to exit and is waiting for the
    /// exit to be confirmed before it actually hides the window.
    WaitingForFullscreenExit,
}

/// Encodes [`MainHidePending`]: 0 = `None`, 1 = `WaitingForFullscreenExit`.
static MAIN_HIDE_PENDING: AtomicU8 = AtomicU8::new(0);

/// Bumped on every `hide_main` defer and every cancel, so a stale
/// [`HIDE_PENDING_TIMEOUT`] task from an earlier defer can tell it is no
/// longer the current one (mirrors `shutdown::SHUTDOWN_GEN`'s reasoning: a
/// bare bool/flag can't distinguish "still this request" from "a new one
/// with the same pending state").
static MAIN_HIDE_GEN: AtomicU64 = AtomicU64::new(0);

pub(super) fn main_hide_pending() -> MainHidePending {
    match MAIN_HIDE_PENDING.load(Ordering::Acquire) {
        1 => MainHidePending::WaitingForFullscreenExit,
        _ => MainHidePending::None,
    }
}

/// Human-readable [`MainHidePending`] for the diagnostic snapshot
/// (`system::main_window::window_snapshot`) — mirrors `last_applied_policy`.
/// A plain atomic read, safe from any thread, so the snapshot's synchronous
/// call sites need no main-thread hop to include it.
pub fn main_hide_pending_label() -> &'static str {
    match main_hide_pending() {
        MainHidePending::None => "none",
        MainHidePending::WaitingForFullscreenExit => "waiting_for_fullscreen_exit",
    }
}

fn set_main_hide_pending(state: MainHidePending) {
    let v: u8 = match state {
        MainHidePending::None => 0,
        MainHidePending::WaitingForFullscreenExit => 1,
    };
    MAIN_HIDE_PENDING.store(v, Ordering::Release);
}

/// Cancel a pending deferred hide — the `bring_to_front` half of the
/// invariant. `pub(super)` because only `window_controller::bring_to_front`
/// calls this.
pub(super) fn cancel_pending_hide() {
    set_main_hide_pending(MainHidePending::None);
    MAIN_HIDE_GEN.fetch_add(1, Ordering::AcqRel);
}

/// How long `hide_main` waits for a requested fullscreen exit to be
/// confirmed by `NSWindowDidExitFullScreenNotification` before giving up on
/// ever completing the hide. macOS ships no notification for a REFUSED
/// transition (see `platform::traffic_light_inset::FULLSCREEN_LATCH_MAX`,
/// the sibling latch this mirrors), so without a bound a refused exit would
/// leave the pending flag set forever — harmlessly (the window stays
/// visible, which is the safe side of the invariant), but silently. This
/// bound only makes that visible in the log; the safety property does not
/// depend on it firing.
///
/// UNVERIFIED: the deferred path assumes `set_fullscreen(false)` on a window
/// macOS considers already-fullscreen reliably produces the same
/// `WillExit`/`DidExit` pair `did_exit_block` was built to handle for the
/// user's own green-button exit. That is the documented AppKit contract, but
/// it has not been confirmed on-device against `hide_main` specifically. If
/// it does not hold, this timeout is what surfaces the gap in the log
/// instead of a silently, permanently visible window.
const HIDE_PENDING_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The state this design says moss's own code never creates: fullscreen with
/// the window not visible. Every moss-driven hide goes through [`hide_main`],
/// which never hides a fullscreen+visible window directly — so the only way
/// to reach this combination is a hide moss did not perform (the system's
/// own `NSApplication hide:`, see the module doc). [`hide_main`] and
/// `bring_to_front` both check this and log a WARN when they observe it;
/// `bring_to_front` also heals it (see [`plan_bring_to_front`]).
fn is_hidden_while_fullscreen(is_fullscreen: bool, is_visible: bool) -> bool {
    is_fullscreen && !is_visible
}

/// What [`hide_main`] should do, given the window's live fullscreen and
/// visibility state. Pure — no Tauri runtime — so the whole invariant (never
/// hidden while fullscreen) is unit-testable without a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideMainPlan {
    /// Hide immediately — nothing to wait on.
    HideNow,
    /// Fullscreen and on screen: ask it to leave fullscreen first and defer
    /// the hide to the exit confirmation.
    ExitFullscreenThenHide,
}

/// A not-visible window has no on-screen fullscreen frame to get stuck, so
/// only a VISIBLE fullscreen window needs the deferred path — a window that
/// is already `is_hidden_while_fullscreen` has nothing left to protect by
/// waiting (see [`hide_main`]'s WARN for that case instead).
pub fn plan_hide_main(is_fullscreen: bool, is_visible: bool) -> HideMainPlan {
    if is_fullscreen && is_visible {
        HideMainPlan::ExitFullscreenThenHide
    } else {
        HideMainPlan::HideNow
    }
}

/// The single owner of hiding the `main` window — pairs with `bring_to_front`
/// as the owner of showing it. See the module doc for the invariant this
/// exists to enforce.
///
/// On a fullscreen, visible window this asks it to leave fullscreen
/// (`set_fullscreen(false)`) and defers the actual `hide()` to
/// [`complete_pending_main_hide`], which `did_exit_block`
/// (`system/utils/chrome.rs`) calls once
/// `NSWindowDidExitFullScreenNotification` confirms the exit really
/// happened. Otherwise it hides immediately and finishes the same way the
/// deferred path does ([`finish_main_hide`]) — dock/tray policy reconciled
/// and logged, not left for a caller to do separately (see
/// `finish_main_hide`'s own doc for the bug this closes).
///
/// Every hide of the `main` window must go through this function — enforced
/// by `no_main_hide_outside_controller` in `tests/window_invariant_test.rs`,
/// mirroring `no_main_show_outside_controller` for `bring_to_front`.
pub fn hide_main(app: &tauri::AppHandle) {
    use tauri::Manager;
    let Some(window) = app.get_window("main") else {
        return;
    };
    let is_fullscreen = window.is_fullscreen().unwrap_or(false);
    let is_visible = window.is_visible().unwrap_or(false);
    if is_hidden_while_fullscreen(is_fullscreen, is_visible) {
        // Only reachable via a hide moss did not perform — see the module
        // doc. Nothing to defer (the plan below is HideNow either way); this
        // just makes the pre-existing bad state visible in the log.
        log::warn!(
            "[window] hide_main observed the main window already hidden \
             while fullscreen — moss's own code never creates this state"
        );
    }
    match plan_hide_main(is_fullscreen, is_visible) {
        HideMainPlan::HideNow => {
            log::info!("[window] main window hidden (is_fullscreen={is_fullscreen})");
            let _ = window.hide();
            finish_main_hide(app);
        }
        HideMainPlan::ExitFullscreenThenHide => {
            log::info!(
                "[window] hide_main deferred: window is fullscreen — asking it \
                 to exit before hiding (is_fullscreen=true)"
            );
            let gen = MAIN_HIDE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
            set_main_hide_pending(MainHidePending::WaitingForFullscreenExit);
            let _ = window.set_fullscreen(false);
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(HIDE_PENDING_TIMEOUT).await;
                if MAIN_HIDE_GEN.load(Ordering::Acquire) == gen
                    && main_hide_pending() == MainHidePending::WaitingForFullscreenExit
                {
                    set_main_hide_pending(MainHidePending::None);
                    log::warn!(
                        "hide_main: fullscreen exit not confirmed within {HIDE_PENDING_TIMEOUT:?} \
                         — leaving the window visible-and-fullscreen rather than risk \
                         hidden-and-fullscreen"
                    );
                    // Not finish_main_hide: the window is still VISIBLE (the
                    // exit never confirmed), so "Window hidden" would be a
                    // false log line here. Only the policy half applies.
                    super::reconcile_activation_policy(&app);
                }
            });
        }
    }
}

/// The steps both hide paths must finish with, once the window is actually
/// hidden — dock/tray activation policy reconciled, and the same log line
/// either way.
///
/// Reconciling after a later async tail would be wrong for the DEFERRED path,
/// where the window can still be visible and mid-exit at that point: policy
/// would be computed from stale visibility, and when the real hide landed
/// (`complete_pending_main_hide`, possibly seconds later) nothing would
/// reconcile or log again. So `hide_main` and `complete_pending_main_hide`
/// both call this themselves, immediately after their own `window.hide()`, so
/// the state used to compute policy is the state live at that instant — see
/// `both_hide_paths_call_finish_main_hide` below.
fn finish_main_hide(app: &tauri::AppHandle) {
    super::reconcile_activation_policy(app);
    log::info!("Window hidden — policy reconciled");
}

/// Complete a hide that [`hide_main`] deferred behind a fullscreen exit, once
/// `NSWindowDidExitFullScreenNotification` confirms the exit actually
/// happened. Called from the `did_exit_block` observer in
/// `system/utils/chrome.rs`. A no-op when nothing is pending — the ordinary
/// case, since most fullscreen exits are the user hitting the green button,
/// not a `hide_main` waiting on one — or when `bring_to_front` already
/// cancelled the pending hide.
pub fn complete_pending_main_hide(app: &tauri::AppHandle) {
    use tauri::Manager;
    if main_hide_pending() != MainHidePending::WaitingForFullscreenExit {
        return;
    }
    set_main_hide_pending(MainHidePending::None);
    if let Some(window) = app.get_window("main") {
        log::info!(
            "[window] main window hidden (is_fullscreen=false, deferred hide \
             completing after confirmed fullscreen exit)"
        );
        let _ = window.hide();
        finish_main_hide(app);
    }
}

/// What `bring_to_front` should do, given the window's live fullscreen and
/// visibility state and any pending deferred hide. Pure — no Tauri runtime —
/// so both the "a show cancels a pending hide" rule and the "heal a window
/// found hidden-while-fullscreen" rule are unit-testable without a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BringToFrontPlan {
    /// A `hide_main` deferred behind a fullscreen exit was waiting; cancel it
    /// before showing, or the exit landing later would hide the window the
    /// caller just asked to bring to front.
    pub cancel_pending_hide: bool,
    /// Re-apply native chrome (opaque/corner-radius/traffic-light inset) so
    /// it agrees with the CURRENT fullscreen bit. The ordinary trigger for
    /// that (`Resized`, `lib.rs`) only fires on a real geometry change, which
    /// does not happen for a window that was already visible (the
    /// exit-never-confirmed fallback leaves it visible-and-fullscreen) or
    /// that is becoming visible for the first time in a while.
    pub reconcile_chrome: bool,
    /// The window was found `is_hidden_while_fullscreen` — a state only a
    /// hide moss did not perform can create (see the module doc): `hide_main`
    /// never hides a fullscreen+visible window directly, so this cannot be
    /// its doing. SOMETHING put the window here, and it is about to become
    /// visible in exactly the stuck shape from the original report unless
    /// healed: `bring_to_front` logs a WARN and leaves fullscreen after
    /// showing.
    pub recovering_from_hidden_fullscreen: bool,
}

pub fn plan_bring_to_front(
    is_fullscreen: bool,
    is_visible: bool,
    pending: MainHidePending,
) -> BringToFrontPlan {
    BringToFrontPlan {
        cancel_pending_hide: pending == MainHidePending::WaitingForFullscreenExit,
        reconcile_chrome: !is_visible || is_fullscreen,
        recovering_from_hidden_fullscreen: is_hidden_while_fullscreen(is_fullscreen, is_visible),
    }
}

/// Everything `bring_to_front` (`window_controller.rs`) must do BEFORE
/// showing the window: read the live state, compute [`plan_bring_to_front`],
/// and apply the plan's non-visual side effects (cancelling a pending hide,
/// warning about a hidden-while-fullscreen find). The caller still applies
/// `reconcile_chrome` and `recovering_from_hidden_fullscreen`'s heal AFTER
/// its own `show()`, since both need the window visible first.
pub(super) fn prepare_bring_to_front(window: &tauri::Window) -> BringToFrontPlan {
    let is_fullscreen = window.is_fullscreen().unwrap_or(false);
    let is_visible = window.is_visible().unwrap_or(false);
    let plan = plan_bring_to_front(is_fullscreen, is_visible, main_hide_pending());
    if plan.cancel_pending_hide {
        cancel_pending_hide();
        log::info!("[window] bring_to_front cancelled a pending fullscreen-exit hide");
    }
    if plan.recovering_from_hidden_fullscreen {
        // Only a hide OUTSIDE moss's control reaches this — see the module doc.
        log::warn!(
            "[window] bring_to_front found main hidden-while-fullscreen, \
             healing it"
        );
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── plan_hide_main: the fullscreen-hide invariant, pure ────────────────

    /// The bug this whole change exists to prevent: a fullscreen, visible
    /// window must never be handed a plain hide. Ablate `plan_hide_main` to
    /// always return `HideNow` and this goes red.
    #[test]
    fn fullscreen_and_visible_defers_the_hide() {
        assert_eq!(
            plan_hide_main(true, true),
            HideMainPlan::ExitFullscreenThenHide
        );
    }

    #[test]
    fn not_fullscreen_hides_immediately_regardless_of_visibility() {
        assert_eq!(plan_hide_main(false, true), HideMainPlan::HideNow);
        assert_eq!(plan_hide_main(false, false), HideMainPlan::HideNow);
    }

    #[test]
    fn fullscreen_but_not_visible_hides_immediately() {
        // Nothing on screen to get stuck full-screen-sized — no exit to wait on.
        assert_eq!(plan_hide_main(true, false), HideMainPlan::HideNow);
    }

    // ── plan_bring_to_front: cancelling a deferred hide, pure ──────────────

    /// The other half of the invariant: a show arriving while a hide is
    /// waiting on a fullscreen exit must cancel it, or the exit landing a
    /// moment later would hide the window the caller just asked to bring to
    /// front. Ablate to always return `cancel_pending_hide: false` and this
    /// goes red.
    #[test]
    fn bring_to_front_cancels_a_pending_fullscreen_exit_hide() {
        let plan = plan_bring_to_front(true, true, MainHidePending::WaitingForFullscreenExit);
        assert!(plan.cancel_pending_hide);
    }

    #[test]
    fn bring_to_front_does_not_cancel_when_nothing_is_pending() {
        let plan = plan_bring_to_front(false, true, MainHidePending::None);
        assert!(!plan.cancel_pending_hide);
    }

    #[test]
    fn bring_to_front_reconciles_chrome_when_fullscreen_or_not_yet_visible() {
        assert!(plan_bring_to_front(true, true, MainHidePending::None).reconcile_chrome);
        assert!(plan_bring_to_front(false, false, MainHidePending::None).reconcile_chrome);
        assert!(!plan_bring_to_front(false, true, MainHidePending::None).reconcile_chrome);
    }

    // ── plan_bring_to_front: healing a window found hidden-while-fullscreen ─

    /// The state only a hide OUTSIDE moss's control can create (the system
    /// Hide menu item — see the module doc). Ablate
    /// `recovering_from_hidden_fullscreen` to always `false` and this goes
    /// red: a window found in that shape would be shown still fullscreen,
    /// reproducing the original stuck-window report by a different route.
    #[test]
    fn bring_to_front_heals_a_window_found_hidden_while_fullscreen() {
        let plan = plan_bring_to_front(true, false, MainHidePending::None);
        assert!(plan.recovering_from_hidden_fullscreen);
    }

    #[test]
    fn bring_to_front_does_not_heal_an_ordinary_visible_fullscreen_window() {
        // Fullscreen-and-visible is the NORMAL steady state (the user is
        // just using fullscreen) — healing here would kick a legitimate
        // fullscreen session out every time "Show Window" fires.
        let plan = plan_bring_to_front(true, true, MainHidePending::None);
        assert!(!plan.recovering_from_hidden_fullscreen);
    }

    #[test]
    fn bring_to_front_does_not_heal_a_normal_hidden_windowed_shell() {
        // Not fullscreen at all — the ordinary post-close Dormant shell.
        let plan = plan_bring_to_front(false, false, MainHidePending::None);
        assert!(!plan.recovering_from_hidden_fullscreen);
    }

    // ── Structural: both hide paths must finish the same way ───────────────

    /// Neither `hide_main`'s immediate path nor `complete_pending_main_hide`'s
    /// deferred path can be driven by a real `Window` in this crate's unit
    /// tests (there is no `tauri::test` mock-app harness here), so this
    /// proves the two agree the way the repo's other structural invariant
    /// tests do (`tests/window_invariant_test.rs`), by scanning THIS file's
    /// own source. Ablate by deleting either `finish_main_hide(app);` call to
    /// watch this fail: a deferred path that finishes silently leaves
    /// dock/tray policy unreconciled and unlogged.
    #[test]
    fn both_hide_paths_call_finish_main_hide() {
        let src = include_str!("fullscreen_hide.rs");
        let hide_main_body = function_source(src, "pub fn hide_main(");
        let complete_body = function_source(src, "pub fn complete_pending_main_hide(");
        assert!(
            hide_main_body.contains("finish_main_hide(app)"),
            "hide_main's immediate path must call finish_main_hide after hide()"
        );
        assert!(
            complete_body.contains("finish_main_hide(app)"),
            "complete_pending_main_hide's deferred path must call finish_main_hide after hide()"
        );
    }

    /// The third way a deferred hide can end: the fullscreen exit is never
    /// confirmed and the `HIDE_PENDING_TIMEOUT` give-up fires. The window
    /// stays visible, so this path must NOT call `finish_main_hide` (its
    /// "Window hidden" log line would be false) — but it must still reconcile
    /// activation policy, or a window that gave up on hiding is left with
    /// dock/tray policy computed from the pre-hide-attempt state. Ablate by
    /// deleting the `reconcile_activation_policy(&app)` call in the timeout
    /// branch to watch this fail.
    #[test]
    fn timeout_giveup_path_reconciles_activation_policy_without_finish_main_hide() {
        let src = include_str!("fullscreen_hide.rs");
        let hide_main_body = function_source(src, "pub fn hide_main(");
        assert!(
            hide_main_body.contains("reconcile_activation_policy(&app)"),
            "hide_main's timeout give-up branch must reconcile activation policy"
        );
    }

    /// Grabs one top-level function's source text by its signature, up to the
    /// closing brace at column 0 — a simple heuristic, adequate for a single
    /// small file this test also owns the formatting of (mirrors the
    /// line-based heuristics `tests/window_invariant_test.rs` already uses).
    fn function_source<'a>(src: &'a str, signature: &str) -> &'a str {
        let start = src
            .find(signature)
            .unwrap_or_else(|| panic!("{signature} not found in fullscreen_hide.rs"));
        let rest = &src[start..];
        let end = rest
            .find("\n}")
            .unwrap_or_else(|| panic!("no top-level closing brace found after {signature}"));
        &rest[..end]
    }
}
