//! The single shutdown/close coordinator.
//!
//! Every window-close and app-quit trigger routes through `begin_shutdown`.
//! The funnel is cross-platform: it forces an editor
//! flush (awaited) before any teardown, branches on the flush result, and
//! guards against the ExitRequested re-emit (`QUITTING`) and against a
//! re-open racing a pending WorkspaceClose teardown (`SHUTDOWN_GEN`). The
//! native objc2 dock-Quit `applicationShouldTerminate:` delegate calls into the same funnel.
//! The launcher is its own persistent top-level window — it is NOT
//! a workspace resource and this funnel never closes it.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Listener, Manager};

/// Why moss is tearing down. The teardown differs only in the tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownOutcome {
    /// Close the current folder's workspace; app + tray + detached tasks live.
    WorkspaceClose,
    /// Exit the process; gracefully cancel background tasks first.
    Quit,
    /// Flush editor save, then restart the app (into an installed update).
    Restart,
}

/// The key App Settings' Quit button sends to `toast_action`.
pub const QUIT_ACTION: &str = "app:quit";

/// How long to wait for the editor to ack the forced flush before proceeding
/// (a bounded give-up). A
/// healthy save is <100ms; a 3s timeout implies a real hang.
pub(crate) const FLUSH_TIMEOUT: Duration = Duration::from_secs(3);

/// Re-open cancellation generation. Every re-open path bumps this — the tray
/// "Show Window" item and the macOS Dock-reopen handler both funnel through
/// `bring_moss_to_front`, which bumps it before any reshow; a spawned
/// WorkspaceClose teardown captures `gen0` and re-checks before acting,
/// cancelling obsolete teardowns.
/// Not a bare bool: stable webview labels mean an obsolete `close()` would
/// resolve to the freshly-remounted webview (the TOCTOU class).
pub(crate) static SHUTDOWN_GEN: AtomicU64 = AtomicU64::new(0);

/// One-shot re-entrancy guard for Quit (terminal, unless a flush-failure abort
/// clears it). The `swap(true)` that arms it lives in `begin_shutdown`'s Quit
/// prologue. The `ExitRequested` backstop only *reads* it (via
/// [`quitting_already_set`]) — it must NOT swap, or it would set the guard
/// before `begin_shutdown` runs and `begin_shutdown`'s own swap would then
/// see it already-set and bail out before the flush. `app.exit(0)` re-emits
/// `ExitRequested`; that re-emit reads `true` and is absorbed.
static QUITTING: AtomicBool = AtomicBool::new(false);

/// Read-only check for the `ExitRequested` backstop: is a Quit already in
/// flight? Returns `true` once `begin_shutdown(Quit)` has armed `QUITTING`
/// (so the `app.exit(0)` re-emit is absorbed). Does NOT set the flag — if the
/// backstop swapped `QUITTING` itself, `begin_shutdown`'s own swap would then
/// observe it already-set and bail BEFORE spawning the flush, silently skipping
/// the editor save on every programmatic exit. `begin_shutdown` is the sole
/// writer; this stays a pure read.
pub(crate) fn quitting_already_set() -> bool {
    QUITTING.load(Ordering::Acquire)
}

/// Per-call counter for a unique-enough flush token. `Date`/`rand` are not
/// available in this layer, so we derive uniqueness from a process-static
/// monotonic counter — each `flush_editor` call gets a distinct token, which
/// is all the token needs (it disambiguates this flush's ack from any other
/// in-flight handshake, e.g. the TS panel-close path).
static FLUSH_TOKEN_SEQ: AtomicU64 = AtomicU64::new(0);

/// How a `Quit` was initiated — decides the teardown TAIL only (not the flush
/// or the abort logic, so it stays out of the pure `shutdown_action` seam).
///
/// - `MenuOrProgrammatic`: ⌘Q MenuItem / tray Quit / `ExitRequested` backstop /
///   updater. The tail ends in `app.exit(0)`.
/// - `TerminateDelegate`: the native `applicationShouldTerminate:` hook
///   (dock-Quit / Apple "Quit All" / logout). AppKit is already in the
///   `NSTerminateLater` deferred-exit state and is *waiting* on
///   `replyToApplicationShouldTerminate:` — the tail must reply (not race a
///   second `app.exit(0)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuitVia {
    MenuOrProgrammatic,
    /// Only constructed under `cfg(target_os = "macos")` (the terminate
    /// delegate); on other platforms the variant exists for the exhaustive
    /// match arm but is never built — silence the dead-code lint there.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    TerminateDelegate,
}

/// The single funnel. It forces an editor flush (awaited, off the
/// event-loop closure on a spawned task), then branches on the flush result.
///
/// The caller (the window/app event arm or a menu handler) must have already
/// called `api.prevent_close()` / `prevent_exit()` synchronously, and — for
/// `WorkspaceClose` — this function hides the window synchronously up front
/// (it runs on the main thread in the arm/menu handler). The flush + teardown
/// tail is spawned so the event-loop closure returns immediately (never call
/// `app.exit()` inside the run-loop closure — https://github.com/tauri-apps/tauri/pull/8708).
pub fn begin_shutdown(app: &AppHandle, outcome: ShutdownOutcome) {
    // The Quit source defaults to MenuOrProgrammatic for every existing caller
    // (⌘Q MenuItem, tray Quit, ExitRequested backstop). WorkspaceClose ignores
    // the quit source entirely. The native dock-Quit path uses the
    // `begin_terminate_delegate_shutdown` entry below.
    begin_shutdown_impl(app, outcome, QuitVia::MenuOrProgrammatic);
}

/// The native `applicationShouldTerminate:` delegate calls this
/// after returning `NSTerminateLater`. Identical to `begin_shutdown(Quit)`
/// except the exit tail replies to AppKit's deferred-terminate instead of
/// calling `app.exit(0)` (AppKit owns the exit once we returned NSTerminateLater).
///
/// On a flush-failure abort it replies `replyToApplicationShouldTerminate(false)`
/// (cancels just *this* terminate so the unsaved buffer + badge stay visible)
/// before the existing re-show.
#[cfg(target_os = "macos")]
pub fn begin_terminate_delegate_shutdown(app: &AppHandle) {
    begin_shutdown_impl(app, ShutdownOutcome::Quit, QuitVia::TerminateDelegate);
}

fn begin_shutdown_impl(app: &AppHandle, outcome: ShutdownOutcome, quit_via: QuitVia) {
    // ── Synchronous prologue (runs on the main thread in the event arm) ──

    // Re-entrancy / supersede.
    let gen0 = match outcome {
        ShutdownOutcome::Quit => {
            // One-shot: a second Quit (e.g. a tray/menu Quit racing an
            // in-flight Quit) is absorbed. This `swap` is the sole writer of
            // QUITTING — the ExitRequested backstop only reads it (so this
            // swap, not the backstop, decides whether the flush runs).
            if QUITTING.swap(true, Ordering::AcqRel) {
                return;
            }
            0 // unused for Quit (QUITTING is the guard, not the gen)
        }
        ShutdownOutcome::WorkspaceClose => {
            // Snapshot the generation so a re-open during the flush window
            // cancels this (now-obsolete) teardown.
            let gen0 = SHUTDOWN_GEN.load(Ordering::Acquire);
            // Hide the window synchronously up front: orderOut does NOT unload
            // child WKWebViews, so the action-panel flush IPC still works while
            // hidden (probe-confirmed). The teardown tail does not re-hide.
            //
            // Routed through `window_controller::hide_main`, never a direct
            // `window.hide()` here — a fullscreen window hidden via plain
            // `orderOut:` keeps its `NSWindowStyleMaskFullScreen` bit and comes
            // back full-screen-sized on the ordinary desktop with no traffic
            // lights on the next show.
            // `hide_main`
            // defers the hide until the window has actually left fullscreen.
            crate::system::window_controller::hide_main(app);
            gen0
        }
        ShutdownOutcome::Restart => {
            // Restart into an installed update: flush editor saves then restart.
            // Does NOT set QUITTING (this is not a user-visible Quit — the app
            // comes back immediately). No gen guard needed (we always proceed).
            0
        }
    };

    // ── Spawned tail: flush (awaited) → branch ──
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let flush = flush_editor(&app, FLUSH_TIMEOUT).await;
        match shutdown_action(&outcome, &flush) {
            ShutdownAction::Abort => {
                // The forced write erred. Keep the live editor + failure badge:
                // run NO teardown, no webview close. Re-show + re-activate so
                // the user sees the (unsaved) buffer and the badge.
                if matches!(outcome, ShutdownOutcome::Quit) {
                    QUITTING.store(false, Ordering::Release);
                }
                // The installed update's "Restarting" toast would otherwise
                // stay on a window that is not restarting.
                if matches!(outcome, ShutdownOutcome::Restart) {
                    crate::updater::restart_deferred(&app);
                }
                log::warn!(
                    "shutdown aborted: editor flush reported a failed write; \
                     re-showing the window so the unsaved buffer + badge are visible"
                );
                // AppKit (show / set_activation_policy) must run on the main
                // thread — we are on a worker thread here.
                let app_for_main = app.clone();
                let _ = app.run_on_main_thread(move || {
                    // If we deferred a native terminate (NSTerminateLater), we
                    // MUST answer AppKit or it hangs the terminate forever.
                    // Reply `false` to cancel just THIS terminate (dock-Quit),
                    // so the unsaved buffer + badge stay on screen. (On a
                    // system logout AppKit may force-quit regardless — that is
                    // the inherent best-effort limit, documented.)
                    #[cfg(target_os = "macos")]
                    if matches!(quit_via, QuitVia::TerminateDelegate) {
                        reply_to_terminate(false);
                    }
                    crate::system::window_controller::bring_to_front(&app_for_main);
                    // Reconcile policy: main is visible-with-content
                    // again, so the reconciler yields Regular (dock + app menu
                    // back) and records the shadow.
                    crate::system::window_controller::reconcile_activation_policy(
                        &app_for_main,
                    );
                });
            }
            ShutdownAction::TeardownWorkspace => {
                // Run the teardown on the main thread; the gen re-check is the
                // FIRST line so check + webview.close() are atomic w.r.t. a
                // main-thread re-open mount.
                let app_for_main = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if SHUTDOWN_GEN.load(Ordering::Acquire) != gen0 {
                        // A re-open superseded this teardown — do nothing.
                        log::info!(
                            "WorkspaceClose teardown cancelled: re-open bumped SHUTDOWN_GEN"
                        );
                        return;
                    }
                    teardown_workspace_body(&app_for_main);
                });
            }
            ShutdownAction::TeardownAndExit => {
                // Quit uses QUITTING (set in the prologue), no gen check. The
                // teardown body ends in app.exit(0) (from the worker/main
                // thread — NOT std::process::exit; QUITTING absorbs the
                // ExitRequested re-emit).
                //
                // For the native dock-Quit path (TerminateDelegate), AppKit is
                // already deferred on `NSTerminateLater` and is waiting on
                // `replyToApplicationShouldTerminate:` — the tail replies `true`
                // to let AppKit perform the exit, instead of racing a second
                // `app.exit(0)`.
                //
                // For Restart (an installed update), teardown runs identically but
                // the exit tail calls `app_handle.restart()` instead of
                // `app.exit(0)`. QUITTING is NOT set so the ExitRequested
                // re-emit from restart() is not suppressed by the guard.
                if matches!(outcome, ShutdownOutcome::Restart) {
                    let app_for_main = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        teardown_for_restart(&app_for_main);
                    });
                } else {
                    let app_for_main = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        // Defense-in-depth panic-safety for the terminate
                        // tail. A panic in the teardown BEFORE `reply_to_terminate`
                        // would strand AppKit in `NSTerminateLater` (worst at
                        // logout: the whole session hangs on us). Wrap the
                        // TerminateDelegate teardown so a panic still produces a
                        // reply. We do NOT wrap MenuOrProgrammatic: that path has no
                        // deferred terminate to strand, and the default unwind →
                        // process-abort there is the documented behavior.
                        // The `try_state` reads in the teardown are the real
                        // correctness win; this is belt-and-suspenders.
                        #[cfg(target_os = "macos")]
                        if matches!(quit_via, QuitVia::TerminateDelegate) {
                            use std::panic::AssertUnwindSafe;
                            let app_for_teardown = app_for_main.clone();
                            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                teardown_and_exit(&app_for_teardown, quit_via);
                            }));
                            if result.is_err() {
                                // Teardown panicked before it could reply. A
                                // guaranteed reply beats a zombie logout — answer
                                // AppKit so the deferred terminate proceeds. (Some
                                // resources may not have been torn down, but the
                                // process is exiting anyway.)
                                log::error!(
                                    "terminate_delegate: teardown panicked before \
                                     replying; forcing replyToApplicationShouldTerminate(true) \
                                     so AppKit does not hang the terminate"
                                );
                                reply_to_terminate(true);
                            }
                            return;
                        }
                        teardown_and_exit(&app_for_main, quit_via);
                    });
                }
            }
        }
    });
}

/// Force the editor to flush its pending autosave and await the ack.
///
/// The `editor:flush-save` / `editor:flush-save-done` token handshake with
/// `editor-main.ts`:
///
/// - Register the (token-scoped) `editor:flush-save-done` listener **before**
///   emitting.
/// - `emit_to("action-panel", …)` **only** — never `app.emit` broadcast (the
///   init IIFE runs in all webviews). The editor's ack is
///   token-matched, so a global `listen` filtered on token is safe.
/// - Await via a `oneshot` + `tokio::time::timeout`; parse `{ token, ok }`,
///   filter on token, map via `map_flush_ack`. Timeout → `map_flush_ack(None)`.
/// - No action-panel webview (no editor open) → `Saved` immediately.
///
/// With the pre-warmed panel, an action-panel webview EXISTS
/// for the whole folder session — the no-panel early-return now only covers
/// teardown windows. A hidden warm panel is clean by invariant
/// (flush-then-hide), so its handshake is a fast no-op ack; emit_to reaches
/// a hidden WKWebView (verified by experiment: delivered via the same
/// evaluateJavaScript path as eval, 3.2ms after minutes of suspension).
pub(crate) async fn flush_editor(app: &AppHandle, timeout: Duration) -> FlushOutcome {
    // Nothing to flush — no editor open.
    if app.get_webview("action-panel").is_none() {
        return FlushOutcome::Saved;
    }

    // Unique-enough token: monotonic counter (no Date/rand available here).
    let token = format!(
        "rust-flush-{}",
        FLUSH_TOKEN_SEQ.fetch_add(1, Ordering::Relaxed)
    );

    // Oneshot in a Mutex<Option<…>> so the (Fn, not FnOnce) listener closure
    // can take the sender on the first token-matching ack.
    let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
    let tx = std::sync::Mutex::new(Some(tx));
    let token_for_listener = token.clone();

    // Register BEFORE emit — the editor could ack faster than registration
    // completes otherwise.
    let event_id = app.listen("editor:flush-save-done", move |event| {
        if let Ok(payload) =
            serde_json::from_str::<FlushAck>(event.payload())
        {
            if payload.token.as_deref() == Some(token_for_listener.as_str()) {
                if let Ok(mut guard) = tx.lock() {
                    if let Some(sender) = guard.take() {
                        let _ = sender.send(payload.ok);
                    }
                }
            }
        }
    });

    // emit_to the action-panel webview ONLY (never broadcast). The label
    // resolves to the editor child webview.
    if let Err(e) = app.emit_to("action-panel", "editor:flush-save", FlushReq { token }) {
        log::warn!("flush_editor: emit_to(action-panel) failed: {e}");
        app.unlisten(event_id);
        // We could not even ask the editor to flush — treat as a timeout
        // (bounded give-up). It is NOT a confirmed write failure, so we must
        // not abort the shutdown over it.
        return map_flush_ack(None);
    }

    let ack = match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(ok)) => map_flush_ack(Some(ok)),
        // Sender dropped without sending (should not happen) → treat as timeout.
        Ok(Err(_)) => map_flush_ack(None),
        Err(_) => map_flush_ack(None),
    };

    app.unlisten(event_id);
    ack
}

/// The `editor:flush-save` request payload (Rust → editor webview).
#[derive(serde::Serialize, Clone)]
struct FlushReq {
    token: String,
}

/// The `editor:flush-save-done` ack payload (editor webview → Rust).
/// `token` is optional because the editor sources it from the incoming
/// payload (`event.payload?.token`), which could be absent for a malformed
/// emit; a missing token simply fails the filter.
#[derive(serde::Deserialize)]
struct FlushAck {
    token: Option<String>,
    ok: bool,
}

// ── Pure decision functions ─────────────────────────────────────────────────
//
// The testable seam of the flush+teardown branch: no `AppHandle`, no I/O, no
// async. They translate the editor's `{ ok }` flush ack into a `FlushOutcome`,
// then combine that with the `ShutdownOutcome` to pick the teardown branch.
// Unit-tested exhaustively below: map_flush_ack (3 ack cases),
// shutdown_action (3 outcome × 3 flush = 9 combinations).

/// The result of the forced editor flush.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlushOutcome {
    /// The forced write succeeded (or there was nothing to write).
    Saved,
    /// The forced write erred — abort the shutdown and surface the failure.
    Failed,
    /// The editor did not ack within the deadline (hung). Proceed bounded.
    TimedOut,
}

/// Which teardown branch `begin_shutdown` should take after the flush.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShutdownAction {
    /// Flush failed — keep the live editor + failure badge, run no teardown.
    Abort,
    /// Tear down the current folder's workspace; leave the app alive.
    TeardownWorkspace,
    /// Tear down everything and exit the process.
    TeardownAndExit,
}

/// Map the editor's `editor:flush-save-done` `{ ok }` ack to a `FlushOutcome`.
///
/// `Some(true)` = the forced write succeeded (`Saved`); `Some(false)` = the
/// forced write erred (`Failed`); `None` = no ack arrived within the deadline
/// (`TimedOut`).
pub(crate) fn map_flush_ack(ack: Option<bool>) -> FlushOutcome {
    match ack {
        Some(true) => FlushOutcome::Saved,
        Some(false) => FlushOutcome::Failed,
        None => FlushOutcome::TimedOut,
    }
}

/// Decide the teardown branch from the shutdown reason and the flush result.
///
/// - A `Failed` flush aborts **both** outcomes (the write erred; never tear
///   down over unsaved-and-unsavable content — re-show the window + badge).
/// - `Saved` or `TimedOut` proceeds: `WorkspaceClose` → `TeardownWorkspace`,
///   `Quit` | `Restart` → `TeardownAndExit`. (`TimedOut` is a bounded give-up,
///   not a save guarantee.)
pub(crate) fn shutdown_action(outcome: &ShutdownOutcome, flush: &FlushOutcome) -> ShutdownAction {
    match (outcome, flush) {
        (_, FlushOutcome::Failed) => ShutdownAction::Abort,
        (ShutdownOutcome::WorkspaceClose, FlushOutcome::Saved | FlushOutcome::TimedOut) => {
            ShutdownAction::TeardownWorkspace
        }
        (
            ShutdownOutcome::Quit | ShutdownOutcome::Restart,
            FlushOutcome::Saved | FlushOutcome::TimedOut,
        ) => ShutdownAction::TeardownAndExit,
    }
}

/// Signal registered file watchers to stop and remove them from the map.
/// Returns how many were signalled.
///
/// `keep: None` drains EVERY registered watcher. Used by WorkspaceClose and
/// Quit/Restart: teardown scope there is "everything registered", never "the
/// active folder" (an in-flight folder switch mutates
/// `AppState.project` before it mounts, so any active-folder-keyed teardown
/// can miss the folder that actually owns live resources).
///
/// `keep: Some(folder)` drains every OTHER folder's watcher, leaving
/// `folder`'s own entry untouched. `open::replace_folder_session` uses this
/// instead of the full drain: a same-folder reopen or a switch-back must not
/// kill a watcher that `start_file_watching` will shortly replace in place
/// on its own — doing so here just re-opens the "drained, never re-armed"
/// window on a build failure or a joined singleflight build.
pub(crate) fn drain_watchers(
    state: &crate::types::runtime::FileWatcherState,
    keep: Option<&str>,
) -> usize {
    let Ok(mut senders) = state.shutdown_senders.lock() else {
        return 0;
    };
    let keys: Vec<String> = senders
        .keys()
        .filter(|k| keep != Some(k.as_str()))
        .cloned()
        .collect();
    let mut signalled = 0;
    for key in keys {
        if let Some(sender) = senders.remove(&key) {
            if sender.send(()).is_ok() {
                signalled += 1;
            }
        }
    }
    signalled
}

/// Per-folder **resource** teardown — steps {1,2,4} of the close body
/// (WorkspaceClose → tray-only). Cancels + off-thread-drains every registered
/// `FolderSession`, closes the child webviews, and tears down every plugin
/// manager / file watcher / preview server / progress channel still registered.
///
/// Does **NOT** touch the dock icon or activation policy — the caller owns that
/// tail. Does NOT touch the `launcher` window (its own persistent top-level
/// window, not a workspace resource). Runs on the main thread.
/// NEVER destroys the `main` window.
///
/// Teardown scope is everything REGISTERED, never "the active folder".
/// Closing the workspace means no folder remains open, so any
/// still-registered watcher/server/manager/session would be a leak. And
/// `AppState.project` is unreliable here: an in-flight folder switch sets it
/// long before mounting, so keying teardown on it tore down a never-mounted
/// folder and leaked the mounted folder's watcher + preview server past close
/// The "never a captured path" rule still holds —
/// the registries ARE the live state; nothing is captured.
fn teardown_workspace_resources(app: &AppHandle) {
    // With the folder closed, Send Logs stays enabled as long as SOME recent
    // folder can sign the upload (recent-site fallback in log_report); it only
    // disables on a true no-identity-anywhere state. open_project=None because
    // this IS the close path — the stale `AppState.project` must not count.
    {
        use tauri::Manager;
        let app_data_dir = app.path().app_data_dir().ok();
        crate::system::menu_gates::set_send_logs_enabled(
            crate::log_report::send_logs_available(None, app_data_dir.as_deref()),
        );
    }

    // 1. Fire every registered session's cancel token. Single source of
    //    truth — bridges propagate to the legacy *ConversionState consumers.
    //    drain() (not remove(active_folder)): the registry, not AppState, is
    //    what actually holds live sessions.
    crate::preview::takeover::retire(app, None);
    let sessions = crate::system::folder_session::registry().drain();
    for s in &sessions {
        s.cancel.cancel();
    }

    // 2. Tear down UI infrastructure (synchronous, fast). Child webview close()
    //    does not need the folder path.
    // The ephemeral browser-panel is a workspace
    // resource — closed on every outcome that funnels through here
    // (workspace close AND shrink-to-launcher; quit/restart have their own
    // sites below). Reason User: the user closed the workspace mid-flow —
    // moss-api BrowserHandle.closed must resolve; the emit
    // now lives with the browser panel, not the editor panel).
    crate::plugins::runtime::browser::destroy_browser_panel(
        app,
        crate::plugins::commands::BrowserCloseReason::User,
        None,
    );
    if let Some(browser) = app.get_webview("action-panel") {
        let _ = crate::platform::close_webview(&browser);
    }
    if let Some(preview) = app.get_webview("preview") {
        let _ = crate::platform::close_webview(&preview);
    }
    // No launcher close here: the launcher is a persistent top-level window
    // not a workspace resource — never torn down.
    // The panel webview is gone — clear its surface
    // flags so a future pre-warm starts from a normalized DividerState.
    if let Some(state) = app.try_state::<crate::system::utils::DividerState>() {
        state.set_full_width_and_visible(false, false);
    }
    // 3. Folder-keyed resources: drain the registries themselves (every
    //    entry), mirroring the Quit path — not a lookup by "active" folder.
    crate::system::utils::teardown_all_plugin_systems(app);
    if let Some(state) = app.try_state::<crate::types::runtime::FileWatcherState>() {
        drain_watchers(state.inner(), None);
    }
    if let Some(server_state) = app.try_state::<std::sync::Mutex<crate::types::runtime::ServerState>>() {
        if let Ok(mut state) = server_state.lock() {
            crate::preview::server::shutdown_all_servers(&mut state);
        }
    }
    if let Some(state) = app.try_state::<crate::build_shell::ProgressChannelState>() {
        if let Ok(mut guard) = state.channel.lock() {
            *guard = None;
        }
    }

    // 4. Drain the FolderSession(s) off the UI thread (2s grace). Independent
    //    of the dock decision (the caller's tail), so it is safe here in the
    //    shared body.
    for s in sessions {
        tauri::async_runtime::spawn(async move {
            // Complete this folder's pending seal before the grace-bounded
            // drain below — this is the one path where "complete rather than
            // abandon" is load-bearing rather than a nicety: unlike a folder
            // switch, the process may actually EXIT shortly after this
            // (Quit, or WorkspaceClose followed by app exit), and the
            // debounced materialize phase (moss_build::build::seal_phase)
            // has no other chance to run once that happens. Bounded by
            // nothing of its own — a real materialize is normally fast, and
            // this task is already off the UI thread and blocks no other
            // teardown step. Settling first also lets `shutdown` below drop
            // the folder's debounce lane, which it declines while a seal is
            // still pending.
            moss_build::build::seal_phase::settle(&moss_build::moss_paths::MossPaths::new(&s.folder)).await;
            let leaked = s.shutdown(std::time::Duration::from_secs(2)).await;
            if leaked > 0 {
                log::warn!("FolderSession dropped {} task(s) past grace window", leaked);
            }
        });
    }
}

/// WorkspaceClose tail — per-folder resource teardown only. NEVER destroys
/// the `main` window.
///
/// Does NOT reconcile activation policy or touch the window itself.
/// `begin_shutdown`'s prologue already called `window_controller::hide_main`,
/// which — on a fullscreen window — may not have hidden it YET (the hide
/// defers until a confirmed fullscreen exit, `system/utils/chrome.rs`'s
/// `did_exit_block`). Either way, `hide_main`'s own completion
/// (`fullscreen_hide::finish_main_hide`, run from the immediate path or the
/// deferred one) is what reconciles policy and logs it, at the moment the
/// window actually becomes hidden.
///
/// It does not reconcile or log itself: for the deferred hide the window can
/// still be visible-and-exiting-fullscreen here, so a reconcile would run
/// against stale visibility. The hide paths reconcile when the window is
/// actually hidden.
///
/// Runs on the main thread (the gen re-check in `begin_shutdown` is the first
/// line of the enclosing `run_on_main_thread` closure).
fn teardown_workspace_body(app: &AppHandle) {
    teardown_workspace_resources(app); // steps 1, 2, 4
    crate::system::feedback_router::forget_folder_surfaces();
    // project_path outlives the close, so the log stream is told here.
    crate::log_report::stream::reread();
}

/// Restart tail — runs the same resource teardown as `teardown_and_exit` but
/// ends with `app_handle.restart()` instead of `app.exit(0)`.
///
/// Used by `ShutdownOutcome::Restart`: the updater has already put the new
/// version in place, and the restarted process is that version. QUITTING is NOT set
/// (not a user-visible quit; the app comes back immediately).
fn teardown_for_restart(app: &AppHandle) {
    // Same reasoning as `teardown_and_exit`'s own step 0: a restart re-execs
    // the process, so a pending seal gets exactly as little chance to finish
    // as a real quit does.
    settle_all_pending_before_exit();

    // Stop file watchers.
    if let Some(watcher_state) = app.try_state::<crate::types::runtime::FileWatcherState>() {
        drain_watchers(watcher_state.inner(), None);
    }

    if let Some(registry) =
        app.try_state::<std::sync::Arc<crate::types::runtime::ChildProcessRegistry>>()
    {
        registry.kill_all();
    }

    if let Some(server_state) = app.try_state::<std::sync::Mutex<crate::types::runtime::ServerState>>() {
        if let Ok(mut state) = server_state.lock() {
            crate::preview::server::shutdown_all_servers(&mut state);
        }
    }

    if let Some(preview) = app.get_webview("preview") {
        #[allow(clippy::disallowed_methods, reason = "the process ends")]
        let _ = preview.close(); // allow:webview-close the process ends
    }
    if let Some(panel) = app.get_webview("action-panel") {
        #[allow(clippy::disallowed_methods, reason = "the process ends")]
        let _ = panel.close(); // allow:webview-close the process ends
    }
    crate::plugins::runtime::browser::destroy_browser_panel(
        app,
        crate::plugins::commands::BrowserCloseReason::User,
        None,
    );

    // Relaunches the process with the same arguments.
    app.request_restart();
}

/// Longest a quit waits for a stopped import to write its fetched pages.
const STOP_IMPORTS_BEFORE_EXIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// Upper bound on how long `settle_all_pending_before_exit` blocks the exit
/// tail. A real materialize is normally fast; this exists so a vault stuck
/// behind a cloud-provider stall can never turn "the user quit" into "the
/// app cannot quit". The timeout can fire mid-copy only because
/// `moss_build::build::seal_phase` runs the copy on `spawn_blocking`.
const SETTLE_BEFORE_EXIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Block the calling thread (the main thread, via `run_on_main_thread`)
/// until every folder's pending seal settles, or
/// [`SETTLE_BEFORE_EXIT_TIMEOUT`] elapses, whichever comes first.
///
/// Both `teardown_and_exit` and `teardown_for_restart` call this as their
/// first step, before anything else runs — the seal's own materialize phase
/// (`moss_build::build::seal_phase`) is debounced, so without this the last
/// edit before a quit or restart would sit un-materialized with no later
/// chance to run at all, not just late (contrast `teardown_workspace_resources`,
/// which stays a live process and can afford `settle`'s own no-deadline
/// wait per session).
///
/// When the timeout fires, this returns and the exit proceeds while the copy
/// is still running; the process exit ends it. `current` still points at a
/// complete generation (the previous one, unless the copy happens to finish
/// before the process is gone), because the seal swaps it only after the
/// copy returns. The exit also releases the copy's write lock but leaves its
/// lock file, which marks the partial generation directory as abandoned;
/// the next generation GC for that folder removes it
/// (`moss_build::build::store_gc::gc_old_generations`).
///
/// `tauri::async_runtime::block_on`, not a plain tokio `Runtime`: this always
/// runs from a `run_on_main_thread` closure, which is not itself async, and
/// the seal's work (filesystem I/O, `spawn_blocking`, tokio tasks) needs a
/// runtime to drive it. Construct runtime-bound futures inside the async
/// block so timer creation happens after entering that runtime.
fn settle_all_pending_before_exit() {
    // Construct the timer after entering the runtime; teardown runs on the AppKit thread.
    let timed_out = tauri::async_runtime::block_on(async {
        tokio::time::timeout(
            SETTLE_BEFORE_EXIT_TIMEOUT,
            moss_build::build::seal_phase::settle_all_pending(),
        ).await
    }).is_err();
    if timed_out {
        log::warn!(
            "shutdown: settle_all_pending did not finish within {:?} — exiting anyway rather \
             than hang the quit on a wedged materialize",
            SETTLE_BEFORE_EXIT_TIMEOUT
        );
    }
    // A cache record still queued for a synced folder is lost at exit and its
    // work redone by the next build; moss caps this wait itself.
    moss_build::build::cloud_readiness::storage::drain_record_publications_before_exit();
}

/// Quit tail — moved verbatim from `utils::graceful_shutdown`.
///
/// # Architecture Decision
///
/// We use `app.exit(0)` instead of `std::process::exit(0)` because:
/// 1. Tauri needs to run its own cleanup procedures (webviews, plugins, etc.)
/// 2. std::process::exit() terminates immediately, potentially leaving zombie processes
/// 3. Proper shutdown via the framework API is essential
///
/// `app.exit(0)` re-emits `ExitRequested`, which the `QUITTING` one-shot guard
/// absorbs (it was set in `begin_shutdown`'s prologue for this Quit).
///
/// # Shutdown Sequence
///
/// 1. Stop all file watchers (prevents new rebuilds from triggering)
/// 2. Kill all tracked FFmpeg processes (ChildProcessRegistry)
/// 3. Stop preview servers via graceful shutdown
/// 4. Close webviews explicitly (preview, action-panel, browser-panel)
/// 5. Exit:
///    - `MenuOrProgrammatic`: `app.exit(0)` (Tauri-driven cleanup; unchanged).
///    - `TerminateDelegate`: `replyToApplicationShouldTerminate(true)` — AppKit
///      is in the deferred `NSTerminateLater` state and performs the exit
///      itself. We do NOT also call `app.exit(0)`: that would re-enter the
///      terminate machinery while AppKit is mid-terminate.
///      Verified on-device: `reply(true)`
///      ALONE cleanly exits the tao/Tauri process — verified twice with a
///      sub-debounce dirty buffer (the edit flushed AND the process exited; no
///      `app.exit(0)` on this path). The reply IS the exit on the dock-Quit /
///      Quit-All path.
///
/// State lookups for the watcher + ChildProcessRegistry use
/// `try_state` (not `state()`). `state()` PANICS if the type is unmanaged; a
/// panic here — before the `reply_to_terminate(true)` on the TerminateDelegate
/// path — would strand AppKit's `NSTerminateLater` (a hung logout). `try_state`
/// degrades to a logged warn instead. (The `ServerState` lookup just below
/// already used `try_state`; this brings the other two in line.)
fn teardown_and_exit(app: &AppHandle, quit_via: QuitVia) {
    // An import mid-crawl writes the pages it fetched before the process ends.
    tauri::async_runtime::block_on(crate::scrape::running::stop_all(STOP_IMPORTS_BEFORE_EXIT_TIMEOUT));

    // 0. Complete any pending seal before anything else. Unlike
    //    WorkspaceClose (`teardown_workspace_resources`), this path actually
    //    exits the process afterward — the debounced materialize phase
    //    (moss_build::build::seal_phase) gets no later chance to run, so the
    //    last edit before Quit would otherwise never materialize at all, not
    //    just late. See `settle_all_pending_before_exit`'s own doc for the
    //    block_on/timeout tradeoff.
    settle_all_pending_before_exit();

    // 1. Stop file watchers
    if let Some(watcher_state) = app.try_state::<crate::types::runtime::FileWatcherState>() {
        drain_watchers(watcher_state.inner(), None);
    } else {
        log::warn!(
            "teardown_and_exit: FileWatcherState unmanaged — skipping watcher \
             shutdown (no watchers to stop, or state not yet registered)"
        );
    }

    // 2. Kill FFmpeg processes
    if let Some(registry) =
        app.try_state::<std::sync::Arc<crate::types::runtime::ChildProcessRegistry>>()
    {
        registry.kill_all();
    } else {
        log::warn!(
            "teardown_and_exit: ChildProcessRegistry unmanaged — skipping \
             FFmpeg child kill (none tracked, or state not yet registered)"
        );
    }

    // 3. Stop preview servers via graceful shutdown
    if let Some(server_state) = app.try_state::<std::sync::Mutex<crate::types::runtime::ServerState>>() {
        if let Ok(mut state) = server_state.lock() {
            crate::preview::server::shutdown_all_servers(&mut state);
        }
    }

    // 4. Close webviews explicitly before exit. The "quit" tray menu bypasses
    //    CloseRequested, so webviews need explicit cleanup here too.
    if let Some(preview) = app.get_webview("preview") {
        #[allow(clippy::disallowed_methods, reason = "the process ends")]
        let _ = preview.close(); // allow:webview-close the process ends
    }
    if let Some(panel) = app.get_webview("action-panel") {
        #[allow(clippy::disallowed_methods, reason = "the process ends")]
        let _ = panel.close(); // allow:webview-close the process ends
    }
    crate::plugins::runtime::browser::destroy_browser_panel(
        app,
        crate::plugins::commands::BrowserCloseReason::User,
        None,
    );

    // 5. Exit.
    //
    // The TerminateDelegate path
    // exits via AppKit's `terminate:` → `exit()`; `[NSApp run]` never returns,
    // so wry emits NO `RunEvent::Exit`. Any plugin that does its child-reaping
    // / cleanup in `RunEvent::Exit` will NOT run on dock-Quit. Today this is
    // LATENT only: `tauri-plugin-shell` is registered (lib.rs) but has ZERO
    // call sites (no shell child is ever spawned), so nothing leaks. The
    // moment anyone spawns a shell child, dock-Quit would orphan it (⌘Q would
    // not — that path is `app.exit(0)`, and moss's own ffmpeg children are
    // covered by `ChildProcessRegistry::kill_all` above on BOTH arms). This is
    // a follow-up DECISION — remove the unused plugin, or reap its children on
    // this terminate path — not something to silently work around by dropping
    // a dependency that may be staged.
    match quit_via {
        QuitVia::MenuOrProgrammatic => {
            // Tauri's exit for proper cleanup (re-emits ExitRequested, absorbed
            // by QUITTING).
            app.exit(0);
        }
        #[cfg(target_os = "macos")]
        QuitVia::TerminateDelegate => {
            // AppKit is waiting on the deferred-terminate reply; YES lets it
            // proceed with the exit it already started.
            log::info!(
                "terminate_delegate: flush complete — replying \
                 replyToApplicationShouldTerminate(true)"
            );
            reply_to_terminate(true);
        }
        #[cfg(not(target_os = "macos"))]
        QuitVia::TerminateDelegate => {
            // TerminateDelegate is macOS-only; on other platforms this arm is
            // unreachable, but keep the match exhaustive.
            app.exit(0);
        }
    }
}

/// Answer AppKit's deferred terminate (`NSTerminateLater`) on the main thread.
///
/// MUST be called on the main thread (AppKit requirement); every caller here is
/// already inside a `run_on_main_thread` closure. `should_terminate = true`
/// lets the in-progress terminate proceed; `false` cancels just this terminate
/// request (the app keeps running — used on a flush-failure abort).
#[cfg(target_os = "macos")]
fn reply_to_terminate(should_terminate: bool) {
    // allow:platform-objc2 activation/terminate — migrates to platform/macos/ with its Windows twin later
    use objc2_app_kit::NSApplication;
    // allow:platform-objc2 activation/terminate — migrates to platform/macos/ with its Windows twin later
    use objc2_foundation::MainThreadMarker;

    let Some(mtm) = MainThreadMarker::new() else {
        log::error!(
            "reply_to_terminate({should_terminate}) called off the main thread — \
             AppKit terminate reply skipped (terminate may hang)"
        );
        return;
    };
    let ns_app = NSApplication::sharedApplication(mtm);
    ns_app.replyToApplicationShouldTerminate(should_terminate);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settle_before_exit_without_runtime_context() {
        assert!(tokio::runtime::Handle::try_current().is_err());
        settle_all_pending_before_exit();
    }

    // ── drain_watchers: keep = None drains every registered watcher ───────

    #[test]
    fn close_drains_every_watcher_not_just_one_active_folder() {
        let state = crate::types::runtime::FileWatcherState {
            shutdown_senders: std::sync::Mutex::new(std::collections::HashMap::new()),
        };
        let (tx_a, rx_a) = tokio::sync::oneshot::channel::<()>();
        let (tx_b, rx_b) = tokio::sync::oneshot::channel::<()>();
        {
            let mut senders = state.shutdown_senders.lock().unwrap();
            senders.insert("/folder/a".to_string(), tx_a);
            senders.insert("/folder/b".to_string(), tx_b);
        }

        assert_eq!(drain_watchers(&state, None), 2);

        // BOTH watchers got the shutdown signal. A teardown keyed to one
        // "active" folder would leave the other listening — the leaked-watcher
        // class behind the wedge race.
        assert!(rx_a.blocking_recv().is_ok());
        assert!(rx_b.blocking_recv().is_ok());
        assert!(state.shutdown_senders.lock().unwrap().is_empty());
    }

    // ── drain_watchers: keep = Some(folder) leaves that folder untouched ──

    /// `open::replace_folder_session` calls this with `Some(folder_path)` so
    /// a same-folder reopen doesn't kill the watcher `start_file_watching`
    /// is about to replace in place.
    #[test]
    fn keep_leaves_that_folders_watcher_registered_and_unsignalled() {
        let state = crate::types::runtime::FileWatcherState {
            shutdown_senders: std::sync::Mutex::new(std::collections::HashMap::new()),
        };
        let (tx_a, rx_a) = tokio::sync::oneshot::channel::<()>();
        let (tx_keep, mut rx_keep) = tokio::sync::oneshot::channel::<()>();
        {
            let mut senders = state.shutdown_senders.lock().unwrap();
            senders.insert("/folder/a".to_string(), tx_a);
            senders.insert("/folder/keep".to_string(), tx_keep);
        }

        assert_eq!(drain_watchers(&state, Some("/folder/keep")), 1);

        assert!(rx_a.blocking_recv().is_ok());
        // The kept folder's sender is still registered — never removed, so it
        // resolves neither by drop nor by signal.
        assert!(state.shutdown_senders.lock().unwrap().contains_key("/folder/keep"));
        assert!(rx_keep.try_recv().is_err());
    }

    // ── map_flush_ack: the 3 ack cases ────────────────────────────────────

    #[test]
    fn ack_some_true_is_saved() {
        assert_eq!(map_flush_ack(Some(true)), FlushOutcome::Saved);
    }

    #[test]
    fn ack_some_false_is_failed() {
        assert_eq!(map_flush_ack(Some(false)), FlushOutcome::Failed);
    }

    #[test]
    fn ack_none_is_timed_out() {
        assert_eq!(map_flush_ack(None), FlushOutcome::TimedOut);
    }

    // ── shutdown_action: all 9 (outcome × flush) combinations ─────────────

    #[test]
    fn workspace_close_saved_tears_down_workspace() {
        assert_eq!(
            shutdown_action(&ShutdownOutcome::WorkspaceClose, &FlushOutcome::Saved),
            ShutdownAction::TeardownWorkspace
        );
    }

    #[test]
    fn workspace_close_timed_out_tears_down_workspace() {
        // Timeout is a bounded give-up — proceed with teardown, do not abort.
        assert_eq!(
            shutdown_action(&ShutdownOutcome::WorkspaceClose, &FlushOutcome::TimedOut),
            ShutdownAction::TeardownWorkspace
        );
    }

    #[test]
    fn workspace_close_failed_aborts() {
        assert_eq!(
            shutdown_action(&ShutdownOutcome::WorkspaceClose, &FlushOutcome::Failed),
            ShutdownAction::Abort
        );
    }

    #[test]
    fn quit_saved_tears_down_and_exits() {
        assert_eq!(
            shutdown_action(&ShutdownOutcome::Quit, &FlushOutcome::Saved),
            ShutdownAction::TeardownAndExit
        );
    }

    #[test]
    fn quit_timed_out_tears_down_and_exits() {
        // Timeout proceeds for Quit too — bounded give-up, not a save guarantee.
        assert_eq!(
            shutdown_action(&ShutdownOutcome::Quit, &FlushOutcome::TimedOut),
            ShutdownAction::TeardownAndExit
        );
    }

    #[test]
    fn quit_failed_aborts() {
        // A failed write must never be torn down over — abort even for Quit.
        assert_eq!(
            shutdown_action(&ShutdownOutcome::Quit, &FlushOutcome::Failed),
            ShutdownAction::Abort
        );
    }

    // ── Restart outcome ───────────────────────────────────────────────────────

    #[test]
    fn restart_saved_tears_down_and_exits() {
        assert_eq!(
            shutdown_action(&ShutdownOutcome::Restart, &FlushOutcome::Saved),
            ShutdownAction::TeardownAndExit
        );
    }

    #[test]
    fn restart_timed_out_tears_down_and_exits() {
        assert_eq!(
            shutdown_action(&ShutdownOutcome::Restart, &FlushOutcome::TimedOut),
            ShutdownAction::TeardownAndExit
        );
    }

    #[test]
    fn restart_failed_aborts() {
        assert_eq!(
            shutdown_action(&ShutdownOutcome::Restart, &FlushOutcome::Failed),
            ShutdownAction::Abort
        );
    }
}
