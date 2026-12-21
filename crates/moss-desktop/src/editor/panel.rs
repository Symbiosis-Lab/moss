//! Persistent (pre-warmed) editor action-panel lifecycle.
//!
//! Created HIDDEN right after the preview mounts at folder-open, navigated to
//! editor.html with no source (file tree mounts, CM6 bundle warms). Open =
//! show() + eval (`__moss_editor_open`); close = flush-then-hide; destroy only
//! in teardown_workspace_resources / the plugin-slot paths (unchanged).
//!
//! Webview behaviour this module relies on:
//! - Webview::hide() = WKWebView.setHidden (wry set_visible); ~10µs; no focus
//!   steal; JS/CM6 state survives 6.5min continuous hide with zero unloads.
//! - eval AND emit_to execute in a hidden panel (same evaluateJavaScript
//!   delivery); spontaneous TIMER work parks — hence flush-before-hide.
//! - add_child + hide must share ONE main-thread turn to deterministically
//!   exclude a sub-frame blank-layer flash (no builder-level visible(false)
//!   for child webviews in tauri 2.10.2).

use tauri::Manager;

use crate::plugins::commands::{ACTION_PANEL_LABEL, DIVIDER_BUMP_SCRIPT, DIVIDER_EDGE_SCRIPT};
use crate::system::utils::{
    clamp_panel_width_to_window, editor_open_width, panel_fills_window, logical_rect, rust_morph_enabled, DividerState,
    DEFAULT_ACTION_PANEL_WIDTH,
};

/// Substring the editor/composer bake into the action-panel URL
/// (`build_editor_url` / `build_composer_url`). The navigate-in-place
/// reuse keys on it so editor<->composer switches navigate the SAME webview.
///
/// No longer read at runtime to classify the panel — see
/// [`panel_is_editor_surface`] for why reading `webview.url()` is unsafe.
/// Kept (and asserted by the URL-builder unit tests) as the documented,
/// load-bearing contract those builders must honour.
pub(crate) const EDITOR_SURFACE_MARKER: &str = "editor/editor.html";

/// Evaled on EVERY panel show (present_panel): level-triggered reset of the
/// transient divider paint (`__moss_bump`/`__moss_conseq` membrane SVGs +
/// `__moss_edge` accent line, injected by the two divider scripts). The
/// shell's one-shot clear evals can be lost — an interrupted close morph, or
/// a clear overtaken by a late frame eval — and a persistent warm panel
/// (close=hide) would then re-show carrying a stranded full-height membrane
/// stroke . Re-deriving "no transient paint"
/// at show time makes the guarantee independent of past eval delivery.
/// Idempotent; guarded so a pre-bump-script document is a no-op.
pub(crate) const PRESENT_RESET_TRANSIENTS_SCRIPT: &str =
    "if(window.__moss_reset_transients)window.__moss_reset_transients();";

/// The editor webview base URL (dev server in dev, tauri://localhost in
/// prod). Shared by open_editor / open_email_composer / prewarm.
pub(crate) fn editor_base_url(app: &tauri::AppHandle) -> String {
    #[cfg(dev)]
    {
        app.config()
            .build
            .dev_url
            .as_ref()
            .map(|u| u.to_string())
            .unwrap_or_else(|| "tauri://localhost/".to_string())
    }
    #[cfg(not(dev))]
    {
        let _ = app;
        "tauri://localhost/".to_string()
    }
}

/// True when the live action-panel webview is an editor.html surface
/// (editor or email composer).
///
/// **Invariant:** the action-panel (`ACTION_PANEL_LABEL`) only ever
/// hosts an `editor.html` surface — the plain document editor or the email
/// composer. Plugin / external pages live in the separate ephemeral
/// `browser-panel` (`open_action_panel` → `browser::open_browser_panel`),
/// never here. `open_action_panel_impl` is called only with `Editor`/`Composer`
/// occupants, and `open_editor`'s "non-editor surface → destroy" branch is
/// documented as unreachable. So the mere PRESENCE of the
/// webview is exactly "is an editor surface".
///
/// **Why not `webview.url()`.** We must NOT read `webview.url()` to answer this.
/// wry's `url_from_webview` `.unwrap()`s `WKWebView.URL`, which is nil while the
/// panel is mid-navigation — a fresh prewarm's `editor.html` load, or the
/// composer `navigate()`. That nil-unwrap panics on the event-loop thread and
/// CRASHES the whole app (`.ok()` cannot catch a panic unwinding from inside
/// `url()`). The folder-switch prewarm reliably opened that nil window: the old
/// editor panel closes, a fresh one is prewarmed, and this predicate then ran on
/// the not-yet-committed panel. Same crash class already fixed for the
/// browser-panel in `plugins/runtime/browser.rs::destroy_browser_panel` — this
/// applies the identical "track state, never sniff the URL" remedy here.
pub(crate) fn panel_is_editor_surface(app: &tauri::AppHandle) -> bool {
    app.get_webview(ACTION_PANEL_LABEL).is_some()
}

/// Create the action-panel webview HIDDEN, navigated to editor.html with NO
/// source. Idempotent + fire-and-forget: queues one main-thread turn that
/// re-checks every precondition at run time (a sibling create may have
/// landed, the folder may have closed mid-queue).
pub fn prewarm_editor_panel(app: &tauri::AppHandle) {
    let app = app.clone();
    let handle = app.clone();
    let _ = handle.run_on_main_thread(move || {
        let Some(window) = app.get_window("main") else { return };
        // Z-order invariant: any preview (re)mount
        // precedes panel creation, so the panel always overlays. Document mode
        // is the one state where there is no preview to overlay, which
        // makes the invariant vacuous rather than violated — without this arm
        // the panel was never created at all and a double-clicked loose file
        // opened an empty window.
        if app.get_webview("preview").is_none()
            && !crate::system::main_window::in_document_mode(&app)
        {
            return;
        }
        // Idempotent: visible editor, plugin panel, or sibling prewarm — bail.
        if app.get_webview(ACTION_PANEL_LABEL).is_some() {
            return;
        }

        let Ok((logical_width, logical_height)) = crate::platform::content_logical_size(&window) else {
            return;
        };

        let url = format!(
            "{}{EDITOR_SURFACE_MARKER}",
            editor_base_url(&app).trim_end_matches('/').to_owned() + "/"
        );
        let Ok(parsed) = url.parse() else { return };

        // Same init scripts as the legacy editor create: locale for
        // initLocale(), bump script for the divider SVG. No TITLE_OBSERVER
        // (browser-panel-only).
        let locale_script = crate::infra::app_config::locale_init_script(&app);
        let builder = crate::system::window_controller::webview_builder(
            ACTION_PANEL_LABEL,
            tauri::WebviewUrl::External(parsed),
        )
        .initialization_script(&locale_script)
        .initialization_script(DIVIDER_BUMP_SCRIPT)
        .initialization_script(DIVIDER_EDGE_SCRIPT)
        .on_page_load(|webview, payload| {
            use tauri::webview::PageLoadEvent;
            if payload.event() == PageLoadEvent::Finished {
                crate::events::emit_moss_event(
                    &webview,
                    crate::events::MossEvent::ActionPanelLoaded,
                );
            }
        });

        // Pre-lay-out the hidden editor at the REAL split width (clamped to
        // the current window) so show() never relayouts. The Resized handler
        // keeps these bounds fresh while hidden (plan_panel_resize: bounds
        // write stays, shell propagation gated).
        let width = app
            .try_state::<DividerState>()
            .map(|s| clamp_panel_width_to_window(s.get_position(), logical_width))
            .unwrap_or(DEFAULT_ACTION_PANEL_WIDTH);

        if let Some(state) = app.try_state::<DividerState>() {
            state.set_full_width_and_visible(false, false);
            // A fresh prewarm is always a plain document editor, never the
            // composer. Clearing here also self-heals a stale composer flag left
            // by a prior composer that was closed without re-warming in place.
            state.set_panel_is_composer(false);
        }

        let panel = match window.add_child(
            builder,
            tauri::LogicalPosition::new(0.0, 0.0),
            tauri::LogicalSize::new(width, logical_height),
        ) {
            Ok(p) => p,
            Err(e) => {
                log::warn!("[editor-panel] prewarm add_child failed: {e}");
                return;
            }
        };
        crate::platform::place_new_child_webview(&panel, crate::system::utils::logical_rect(0.0, 0.0, width, logical_height));
        // SAME main-thread turn as add_child — no frame can paint between.
        if let Err(e) = panel.hide() {
            log::warn!("[editor-panel] prewarm hide failed: {e}");
        }

        #[cfg(target_os = "macos")]
        crate::system::window_chrome::reconcile_chrome(&window);

        log::info!(
            "[editor-panel] pre-warmed hidden editor panel ({width}x{logical_height})"
        );
    });
}

/// Show a hidden warm editor panel COLLAPSED at the seam (~1px), mirroring
/// the legacy collapsed create: the shell's animateEditorOpen() then grows
/// it via set_divider_position ticks (app.ts ActionPanelOpened handler).
/// Bounds + flags + show() in one main-thread turn. No-op when the panel is
/// already visible (re-opening a live editor keeps its
/// geometry). show() never touches firstResponder, so it cannot steal focus.
pub(crate) fn present_editor_panel_collapsed(app: &tauri::AppHandle) {
    present_panel(app, true);
}

/// Show a hidden panel at the CURRENT DividerState width (no morph) — the
/// navigate-in-place presentation used when open_email_composer or a plugin
/// open_action_panel claims a hidden warm panel by navigating it.
pub(crate) fn present_action_panel_at_split(app: &tauri::AppHandle) {
    present_panel(app, false);
}

/// Whether a panel opened now fills the window ([`panel_fills_window`]),
/// and the width it opens at: the window, or the saved split (or the default).
pub(crate) fn open_layout(app: &tauri::AppHandle, logical_width: f64) -> (bool, f64) {
    let fills = panel_fills_window(crate::system::main_window::in_document_mode(app), logical_width);
    let split = app
        .try_state::<DividerState>()
        .map(|s| s.get_position())
        .unwrap_or(DEFAULT_ACTION_PANEL_WIDTH);
    (fills, editor_open_width(fills, split, logical_width))
}

fn present_panel(app: &tauri::AppHandle, morph: bool) {
    let app = app.clone();
    let handle = app.clone();
    let _ = handle.run_on_main_thread(move || {
        let Some(panel) = app.get_webview(ACTION_PANEL_LABEL) else { return };
        let Some(window) = app.get_window("main") else { return };
        let already_visible = app
            .try_state::<DividerState>()
            .map(|s| s.get_panel_visible())
            .unwrap_or(true);
        if already_visible {
            // A re-open while a CLOSE morph is animating the panel away: the
            // panel reads visible (the close keeps panel_visible true until its
            // final tick), but the editor is on its way out and currentView was
            // cleared frontend-side. Preempt the close — cancel it (so its
            // final-tick teardown never hides the panel we're re-presenting) and
            // fall through to re-grow. Otherwise this is a genuine already-open
            // panel → idempotent no-op.
            if crate::system::panel_animator::is_closing() {
                crate::system::panel_animator::cancel_morph();
                show_closing_drop(&app, false);
                // The close morph left the preview origin mid-collapse; re-tile it
                // to the (current) panel now so there's no stale-origin frame
                // before the re-grow morph's first tick takes over.
                crate::system::preview_tiling::apply_preview_placement(&app);
            } else {
                return;
            }
        }
        // A panel that fills the window (a document, or a window too narrow
        // for two panes) has no preview to grow beside: never
        // collapse-and-morph, open at the full window and stay full-width.
        let size = crate::platform::content_logical_size(&window).ok();
        let (fills, width) = match size {
            Some((w, _)) => open_layout(&app, w),
            None => (crate::system::main_window::in_document_mode(&app), DEFAULT_ACTION_PANEL_WIDTH),
        };
        let collapsed = morph && !fills;
        if let Some((_, logical_height)) = size {
            let bounds_width = if collapsed { 1.0 } else { width };
            let _ = crate::platform::set_child_webview_bounds(&panel, logical_rect(0.0, 0.0, bounds_width, logical_height));
        }
        if let Some(state) = app.try_state::<DividerState>() {
            state.set_full_width_and_visible(fills, true);
            // No gesture pre-arm needed for a collapsed/grow-morph
            // open: the preview is always tiled and its origin tracks the
            // boundary per tick (set_divider_position), so an open from 1px
            // grows the tile continuously with no Full<->Tiled transition. The
            // old `divider_gesture_active` pre-arm (which kept the preview Full
            // until a settle) is gone.
        }
        // Reset transient divider paint BEFORE the panel becomes visible, so
        // a stranded membrane stroke from a dead morph can never paint a
        // frame. eval executes in hidden webviews.
        let _ = panel.eval(PRESENT_RESET_TRANSIENTS_SCRIPT);
        let _ = panel.show();
        if !collapsed {
            // https://github.com/tauri-apps/wry/issues/175: a visible panel over a full-window preview re-asserts
            // the arrow cursor at pointer-rest — tile the preview beside the
            // panel (navigate-in-place: the panel is at split width now).
            crate::system::preview_tiling::apply_preview_placement(&app);
        } else if rust_morph_enabled() {
            // The Rust morph clock takes over the open sweep when the flag
            // is on. The JS animateEditorOpen early-returns (window.__MOSS_RUST_MORPH__),
            // so we drive the 1px → target_width sweep entirely from a tokio interval
            // here — immune to rAF occlusion throttling, to the split width above.
            crate::system::panel_animator::spawn_morph(&app, 1.0, width);
        }
    });
}

/// Close the editor panel: the drop at once, the save while the panel is on
/// screen, then the slide shut (`run_close`). A Failed/TimedOut flush still
/// hides: hiding keeps the live document and its failure badge for the next
/// open, unlike shutdown, whose teardown would destroy the buffer.
#[tauri::command]
#[specta::specta]
pub async fn close_editor_panel(app: tauri::AppHandle) -> Result<(), String> {
    if app.get_webview(ACTION_PANEL_LABEL).is_none() {
        return Ok(()); // nothing open — idempotent
    }

    // A non-editor surface (plugin URL) cannot be "hidden warm" — delegate
    // to the destroy path (which re-warms a fresh editor panel), after stopping
    // an open sweep that would otherwise tick against it.
    if !panel_is_editor_surface(&app) {
        crate::system::panel_animator::cancel_morph();
        return crate::plugins::runtime::close_action_panel(app).await;
    }

    run_close(&AppClose(&app)).await;
    Ok(())
}

/// The steps of an editor close, behind a seam so `run_close`'s order is tested
/// as production runs it.
trait CloseSteps {
    /// Stop an open sweep, then mark the close committed. In that order:
    /// `cancel_morph` clears the flag `begin_close` sets. Committed before the
    /// flush, a re-open in the flush window preempts the close (present_panel)
    /// and a stray drag is ignored (set_divider_position).
    fn commit(&self);
    /// Answer the press: the breathing drop at the panel's centre.
    fn show_drop(&self);
    /// Save the editor's pending text while the panel is on screen. WebKit
    /// parks timers in a hidden webview (the 2 s auto-save debounce can be
    /// suspended indefinitely), so a hidden panel never holds dirty state.
    async fn flush(&self);
    /// False when a re-open or a teardown took the panel during the flush.
    fn still_closing(&self) -> bool;
    /// Slide the panel shut, or tear it down at once, then hide it.
    fn collapse(&self);
}

async fn run_close(steps: &impl CloseSteps) {
    steps.commit();
    steps.show_drop();
    steps.flush().await;
    if steps.still_closing() {
        steps.collapse();
    }
}

struct AppClose<'a>(&'a tauri::AppHandle);

impl CloseSteps for AppClose<'_> {
    fn commit(&self) {
        crate::system::panel_animator::cancel_morph();
        crate::system::panel_animator::begin_close();
    }

    fn show_drop(&self) {
        show_closing_drop(self.0, true);
    }

    async fn flush(&self) {
        let started = std::time::Instant::now();
        let outcome = crate::system::shutdown::flush_editor(
            self.0,
            crate::system::shutdown::FLUSH_TIMEOUT,
        )
        .await;
        log::info!(
            "editor close: save {outcome:?} in {} ms",
            started.elapsed().as_millis()
        );
    }

    fn still_closing(&self) -> bool {
        crate::system::panel_animator::is_closing()
    }

    fn collapse(&self) {
        let app = self.0;
        if crate::system::panel_animator::try_slide_shut(app, Box::new(finish_editor_close)) {
            // The drop dries to a dot early in the slide, before the narrowing
            // panel can cut it (closing-drop.ts).
            crate::events::emit_signal_to(app, ACTION_PANEL_LABEL, "editor:sliding");
        } else {
            // Re-check is_closing() ON the main thread, serialized with
            // present_panel's preempt, so a re-open that landed just after the
            // post-flush check still wins (no hide of a re-presented editor).
            let app2 = app.clone();
            let _ = app.run_on_main_thread(move || {
                if crate::system::panel_animator::is_closing() {
                    finish_editor_close(&app2);
                    crate::system::panel_animator::end_close();
                }
            });
        }
    }
}

/// Show or remove the breathing drop over the editor (`closing-drop.ts`).
/// Removed before every hide and on a preempted close, so a re-opened panel
/// never shows it.
pub(crate) fn show_closing_drop(app: &tauri::AppHandle, on: bool) {
    let signal = if on { "editor:closing" } else { "editor:close-ended" };
    crate::events::emit_signal_to(app, ACTION_PANEL_LABEL, signal);
}

/// Editor-close teardown — MUST run on the main thread. Normalizes the divider
/// state (a hidden panel is never full-width — the Resized handler would
/// otherwise size it to the full window), hides the (now-collapsed) action
/// panel, restores the preview to the full window (https://github.com/tauri-apps/wry/issues/175), and emits
/// `ActionPanelClosed` so the shell tears down its split chrome (hideDivider
/// resets the inset var, clearCurrentView, pencil re-sync — app.ts handler).
///
/// Shared by the instant close path and the slide's last frame
/// (`panel_animator::try_slide_shut`).
pub(crate) fn finish_editor_close(app: &tauri::AppHandle) {
    // No panel → nothing to hide, and whoever destroyed it already announced the
    // close. Returning here (rather than emitting unconditionally) avoids a second
    // ActionPanelClosed when a concurrent teardown destroyed the panel first.
    let Some(panel) = app.get_webview(ACTION_PANEL_LABEL) else {
        return;
    };
    if let Some(state) = app.try_state::<DividerState>() {
        state.set_full_width_and_visible(false, false);
    }
    show_closing_drop(app, false);
    let _ = panel.hide();
    crate::system::preview_tiling::apply_preview_placement(app);
    crate::events::emit_moss_event(app, crate::events::MossEvent::ActionPanelClosed);
}

/// Bridge-only observability + drivers for the panel-lifecycle e2e probes.
/// NOT in collect_commands! (no binding) — debug builds only, mirroring
/// startup::launcher_commands::e2e_window. tauri::Webview has no
/// is_visible(), so probes read DividerState.panel_visible here.
#[tauri::command]
pub fn e2e_panel(app: tauri::AppHandle, action: String) -> Result<String, String> {
    #[cfg(not(debug_assertions))]
    {
        let _ = (app, action);
        Err("e2e_panel is disabled in release builds".to_string())
    }
    #[cfg(debug_assertions)]
    {
        match action.as_str() {
            "state" => {
                // Never read `webview.url()` here — wry `.unwrap()`s a nil
                // `WKWebView.URL` and crashes a mid-navigation panel (see
                // `panel_is_editor_surface`). Synthesize the action-panel's
                // surface from tracked state instead: which editor.html variant
                // it hosts is fully determined by the composer flag. The probes
                // only need to distinguish editor vs composer vs absent.
                let is_composer = app
                    .try_state::<DividerState>()
                    .map(|s| s.get_panel_is_composer())
                    .unwrap_or(false);
                let url = app.get_webview(ACTION_PANEL_LABEL).map(|_| {
                    if is_composer {
                        format!("{EDITOR_SURFACE_MARKER}?compose=")
                    } else {
                        EDITOR_SURFACE_MARKER.to_string()
                    }
                });
                // The browser-panel's page id is tracked in PluginHtmlStore
                // (browser.rs), likewise to avoid `webview.url()`. Report only
                // its existence here; probes read `browserExists`.
                let browser_url: Option<String> = None;
                let snap = app
                    .try_state::<DividerState>()
                    .map(|s| s.snapshot());
                let (visible, full, pos) = snap
                    .map(|s| (s.panel_visible, s.is_full_width, s.position))
                    .unwrap_or((false, false, 0.0));
                Ok(serde_json::json!({
                    "exists": app.get_webview(ACTION_PANEL_LABEL).is_some(),
                    "visible": visible,
                    "isFullWidth": full,
                    "position": pos,
                    "url": url,
                    // The ephemeral browser-panel, for the probes.
                    "browserExists": app
                        .get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL)
                        .is_some(),
                    "browserUrl": browser_url,
                })
                .to_string())
            }
            // https://github.com/tauri-apps/wry/issues/175 rest invariant: planned preview placement + ACTUAL
            // webview frames, so the e2e harness can assert no two visible
            // webviews overlap at rest (window-coordination probes).
            "tiling" => Ok(crate::system::preview_tiling::tiling_report(&app)),
            // "resize_window:<w>x<h>" — drive a real window resize so the
            // probe can assert the resize-while-hidden gate.
            other if other.starts_with("resize_window:") => {
                let dims = other.trim_start_matches("resize_window:");
                let (w, h) = dims
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))
                    .ok_or_else(|| format!("bad dims: {dims}"))?;
                let window = app.get_window("main").ok_or("no main window")?;
                window
                    .set_size(tauri::LogicalSize::new(w, h))
                    .map_err(|e| e.to_string())?;
                Ok("ok".to_string())
            }
            other => Err(format!("unknown e2e_panel action: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::future::Future;
    use std::task::{Context, Waker};

    /// Records each step; its save resolves only when the test sends `saved`.
    struct Recorded {
        steps: RefCell<Vec<&'static str>>,
        saved: RefCell<Option<tokio::sync::oneshot::Receiver<()>>>,
        closing: bool,
    }

    impl CloseSteps for Recorded {
        fn commit(&self) {
            self.steps.borrow_mut().push("commit");
        }
        fn show_drop(&self) {
            self.steps.borrow_mut().push("drop");
        }
        async fn flush(&self) {
            self.steps.borrow_mut().push("save");
            let saved = self.saved.borrow_mut().take().unwrap();
            let _ = saved.await;
            self.steps.borrow_mut().push("saved");
        }
        fn still_closing(&self) -> bool {
            self.closing
        }
        fn collapse(&self) {
            self.steps.borrow_mut().push("collapse");
        }
    }

    fn recorded(closing: bool) -> (Recorded, tokio::sync::oneshot::Sender<()>) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let steps = Recorded { steps: RefCell::default(), saved: RefCell::new(Some(rx)), closing };
        (steps, tx)
    }

    #[test]
    fn the_drop_shows_on_the_press_and_the_panel_closes_only_after_the_save() {
        let (steps, saved) = recorded(true);
        let mut close = std::pin::pin!(run_close(&steps));
        let mut cx = Context::from_waker(Waker::noop());

        assert!(close.as_mut().poll(&mut cx).is_pending());
        assert_eq!(*steps.steps.borrow(), ["commit", "drop", "save"]);

        saved.send(()).unwrap();
        assert!(close.as_mut().poll(&mut cx).is_ready());
        assert_eq!(*steps.steps.borrow(), ["commit", "drop", "save", "saved", "collapse"]);
    }

    /// The re-open that took the panel removed the drop (`present_panel`);
    /// the close must not hide it again.
    #[test]
    fn a_close_preempted_during_the_save_leaves_the_panel_alone() {
        let (steps, saved) = recorded(false);
        let mut close = std::pin::pin!(run_close(&steps));
        let mut cx = Context::from_waker(Waker::noop());

        assert!(close.as_mut().poll(&mut cx).is_pending());
        saved.send(()).unwrap();
        assert!(close.as_mut().poll(&mut cx).is_ready());
        assert_eq!(*steps.steps.borrow(), ["commit", "drop", "save", "saved"]);
    }
}
