//! "Bring moss back" — the tray-driven path from tray-only / Accessory mode
//! into an interactive surface again.
//!
//! After a user close, moss hides the main window rather than destroying it
//! and flips activation policy to Accessory. The tray icon is the only
//! surface left. The tray "Show Window" item, the macOS Dock-reopen handler
//! (`RunEvent::Reopen` in `lib.rs`), and the e2e `show_window` action all funnel
//! through [`bring_moss_to_front`].
//! Left-clicking the tray icon itself drops the menu down (Tauri 2
//! default) and does NOT call into this module; that keeps a menu read
//! from triggering a window show.
//!
//! This module deliberately sits beside `startup::launcher` rather than
//! inside it: the launcher (persistent top-level window) is one of
//! the *outcomes* of bringup (the `ShowLauncher` arm), but bringup is not
//! "about" the launcher. Putting it here keeps `launcher.rs` focused on the
//! launcher window's lifecycle.
//!
//! ## Concurrency
//!
//! The fast path (already interactive → plain `show + set_focus`) is
//! synchronous and unguarded. The slow path (launcher show) is gated by
//! a module-private [`BRINGUP_IN_PROGRESS`] flag cleared by a
//! [`BringupGuard`] Drop impl so a panic mid-show doesn't silently
//! disable the slow path forever. A double tray-click during a show is
//! skipped with a debug log rather than queued.

use super::launcher::show_launcher;

/// What [`bring_moss_to_front`] should do, given the main-window liveness state.
/// Factored out as a pure function so it's testable without a Tauri runtime.
/// See [`decide_bringup_action`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BringupAction {
    /// Main window + preview are alive — plain `show + set_focus`.
    Reshow,
    /// No live preview — surface the persistent launcher window for the user
    /// to pick a folder. moss never silently re-opens the last folder from the
    /// tray: "Show Window" with no active preview lands on the launcher, the
    /// same surface a Dock reopen lands on.
    ShowLauncher,
}

/// Decide how to bring moss back, given the main-window liveness state. Pure.
/// A window with content on it — a live preview (`Interactive`) or a loose
/// document (`Document`) — is reshown; a content-less state (`Dormant`
/// post-close shell, or `Absent`) surfaces the launcher. There is deliberately
/// NO recent-folder auto-open — a tray "Show Window" / Dock click with no
/// content presents the launcher, never rebuilds the last project behind the
/// user's back.
pub fn decide_bringup_action(state: crate::system::MainWindowState) -> BringupAction {
    if state.has_content() {
        BringupAction::Reshow
    } else {
        BringupAction::ShowLauncher
    }
}

/// Module-private gate so two rapid tray clicks don't race two show pipelines
/// against each other. The slow path sets this to `true` before spawning and
/// clears it via [`BringupGuard`]'s Drop; further concurrent calls are skipped
/// with a debug log rather than queued.
///
/// The fast path doesn't take the gate — it's synchronous and cheap.
static BRINGUP_IN_PROGRESS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Drop-guard that clears [`BRINGUP_IN_PROGRESS`] regardless of how the
/// spawned task exits — normal return, error path, or panic. Without it,
/// a panic inside the launcher show would leak the flag set to `true` and
/// silently disable the slow path until the user relaunched.
struct BringupGuard;

impl Drop for BringupGuard {
    fn drop(&mut self) {
        BRINGUP_IN_PROGRESS.store(false, std::sync::atomic::Ordering::Release);
    }
}

/// Bring moss to the front, used by the tray menu's "Show Window" item. Picks
/// the cheapest path that surfaces moss:
///
/// 1. Main window AND its preview webview are alive (e.g. user Cmd+H'd
///    without closing) → show + focus. Runs on the calling thread (the
///    tray-menu thread, which is the macOS main thread); no disk I/O.
/// 2. Otherwise (no live preview) → take the gate, then surface the persistent
///    launcher window via [`show_launcher`] on the Tauri async
///    runtime.
///
/// Concurrent slow-path calls are gated by an `AtomicBool` — a double
/// tray-click won't queue a second show on top of the first. A
/// [`BringupGuard`] Drop impl clears the flag even on panic. The
/// synchronous fast path is unguarded: if a tray click arrives while
/// a show is in flight, `main_window_state` can return `Interactive`
/// against the freshly-mounted window, and the fast path will show + focus
/// it. No crash; left as-is because the alternative (queueing the fast path
/// under the gate) hurts common-case responsiveness more than it protects
/// this corner case.
pub fn bring_moss_to_front(app: &tauri::AppHandle) {
    use std::sync::atomic::Ordering;

    // Cancel any pending WorkspaceClose teardown: bumping the shutdown gen at
    // the EARLIEST re-open signal (before the Interactive fast-path branch
    // below) makes the spawned teardown tail no-op on its gen re-check. The
    // fast path re-shows a still-hidden window whose preview is still alive —
    // exactly the case a stale teardown would clobber. See
    // crate::system::shutdown::SHUTDOWN_GEN.
    crate::system::shutdown::SHUTDOWN_GEN.fetch_add(1, Ordering::AcqRel);

    let state = crate::system::main_window_state(app);

    // Fast path — synchronous, no spawn, no gate. Covers a document window too:
    // it is already mounted, so reshowing it is the same cheap operation.
    if state.has_content() {
        crate::system::window_controller::bring_to_front(app);
        return;
    }

    // Slow path — gate the launcher show against concurrent tray clicks.
    if BRINGUP_IN_PROGRESS
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        log::debug!("[Tray] bringup already in progress; skipping");
        return;
    }

    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        // Held for the body of the spawn — clears the flag on every exit
        // path, including panic via stack unwind.
        let _guard = BringupGuard;

        match decide_bringup_action(state) {
            // Reshow should not appear here — we checked Interactive before
            // taking the gate. If the state flipped from Dormant/Absent
            // to Interactive between the check and now (e.g. another caller
            // re-mounted concurrently), we still want to make moss visible.
            BringupAction::Reshow => {
                crate::system::window_controller::bring_to_front(&app_handle);
            }
            BringupAction::ShowLauncher => {
                log::info!("[Tray] No live preview; showing launcher");
                if let Err(e) = show_launcher(&app_handle) {
                    log::error!("[Tray] Failed to show launcher: {e}");
                }
            }
        }

        // _guard drops here, clearing BRINGUP_IN_PROGRESS.
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::MainWindowState;

    // Covers the four-state main-window routing: the two content states
    // (Interactive, Document) reshow; the two content-less ones (Dormant
    // post-close shell, Absent) land on the launcher — no recent-folder
    // auto-open.

    #[test]
    fn document_window_reshows_rather_than_surfacing_the_launcher() {
        // A loose file open in the editor is content on screen, so
        // tray "Show Window" / a Dock click must bring THAT back. Routing it to
        // the launcher would hide the user's open document behind a chooser.
        assert_eq!(
            decide_bringup_action(MainWindowState::Document),
            BringupAction::Reshow
        );
    }

    #[test]
    fn interactive_state_reshows() {
        assert_eq!(
            decide_bringup_action(MainWindowState::Interactive),
            BringupAction::Reshow
        );
    }

    #[test]
    fn dormant_shell_shows_launcher() {
        assert_eq!(
            decide_bringup_action(MainWindowState::Dormant),
            BringupAction::ShowLauncher
        );
    }

    #[test]
    fn absent_main_shows_launcher() {
        assert_eq!(
            decide_bringup_action(MainWindowState::Absent),
            BringupAction::ShowLauncher
        );
    }
}
