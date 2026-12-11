//! Action-panel webview helpers.
//!
//! All Tauri commands live in the parent `runtime.rs`; this
//! module holds only the non-command implementation bodies they delegate to.

use super::super::commands::{ACTION_PANEL_LABEL, DIVIDER_BUMP_SCRIPT, DIVIDER_EDGE_SCRIPT};

/// Payload for `MossEvent::ActionPanelOpened`. Its constructors are below because
/// `PanelOccupant` is shell chrome.
pub use moss_build::types::events::ActionPanelOpened;
use moss_build::types::events::LoginKind;

/// Build from the slot occupant so the chrome fields can never drift from
/// the occupant's intrinsics (PanelOccupant SSOT).
/// `login` is `None` for non-browser occupants.
pub fn opened_for_occupant(
    width: f64,
    title: String,
    occ: crate::system::utils::PanelOccupant,
) -> ActionPanelOpened {
    ActionPanelOpened {
        width,
        title,
        shows_plugin_titlebar: occ.shows_plugin_titlebar(),
        hides_edit: occ.hides_edit_affordance(),
        is_below_titlebar: occ.is_below_titlebar(),
        login: None,
        cover: None,
    }
}

/// Build for a browser-panel open, carrying the login it shows, if any.
pub fn opened_for_browser(width: f64, title: String, login: Option<LoginKind>, cover: Option<u32>) -> ActionPanelOpened {
    use crate::system::utils::PanelOccupant;
    let occ = PanelOccupant::Browser;
    ActionPanelOpened {
        width,
        title,
        shows_plugin_titlebar: occ.shows_plugin_titlebar(),
        hides_edit: occ.hides_edit_affordance(),
        is_below_titlebar: occ.is_below_titlebar(),
        login,
        cover,
    }
}

/// Return true when `url` is a Matters login URL (matters.town or matters.icu,
/// path starting with "/login"). Used to set `login` on the
/// `ActionPanelOpened` payload so the shell can render the login chrome.
/// Pure — testable without Tauri.
pub fn is_matters_login_url(url: &url::Url) -> bool {
    let is_matters_host = url
        .host_str()
        .map(|h| h == "matters.town" || h == "matters.icu")
        .unwrap_or(false);
    is_matters_host && url.path().starts_with("/login")
}

/// Parse URL with consistent error handling.
pub fn parse_browser_url(url: &str) -> Result<url::Url, String> {
    url.parse().map_err(|e| format!("Invalid URL: {}", e))
}

/// Create the EDITOR-SURFACE action panel as a webview within the main window
/// (multi-webview mode). This create is editor/composer-
/// only — external URLs live in the ephemeral browser-panel
/// (plugins/runtime/browser.rs). Full height at y=0, no TITLE_OBSERVER.
///
/// Uses Tauri's unstable multi-webview feature to add the action panel as a
/// webview on the LEFT side of the main window, pushing the preview to the RIGHT.
pub(super) async fn create_action_panel_multiwebview(
    app: &tauri::AppHandle,
    url: &str,
    title: &str,
    animate_open: bool,
    occupant: crate::system::utils::PanelOccupant,
) -> Result<(), String> {
    use crate::system::utils::DividerState;
    use tauri::{LogicalPosition, LogicalSize, Manager};

    let main_window = app
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let (logical_width, logical_height) = crate::platform::content_logical_size(&main_window)?;

    let browser_width = crate::system::utils::golden_ratio_browser_width(logical_width);

    // A document has no split to remember; don't persist the golden-ratio one.
    if !crate::system::main_window::in_document_mode(app) {
        if let Some(state) = app.try_state::<DividerState>() {
            state.set_position(browser_width);
        }
    }

    let parsed_url = parse_browser_url(url)?;

    let mut browser_builder = crate::system::window_controller::webview_builder(
        ACTION_PANEL_LABEL,
        tauri::WebviewUrl::External(parsed_url),
    )
    .on_page_load(|webview, payload| {
        use tauri::webview::PageLoadEvent;
        if payload.event() == PageLoadEvent::Finished {
            crate::events::emit_moss_event(&webview, crate::events::MossEvent::ActionPanelLoaded);
        }
    });

    // Inject the app-shell locale so initLocale() in editor-main.ts reads the
    // correct language. Without this, window.__MOSS_LOCALE__ is undefined and
    // the editor panel falls back to 'en' for all users regardless of their
    // language selection.
    let locale_script = crate::infra::app_config::locale_init_script(app);
    browser_builder = browser_builder.initialization_script(&locale_script);
    browser_builder = browser_builder
        .initialization_script(DIVIDER_BUMP_SCRIPT)
        .initialization_script(DIVIDER_EDGE_SCRIPT);

    // Editor surface: full height at y=0 (panel_slot_geometry(false, ..)) —
    // the browser-panel owns the below-titlebar frame now.
    let (y_offset, browser_height) = (0.0, logical_height);

    // Z-order invariant: any preview (re)mount precedes
    // panel creation, so the panel (added later via add_child) always overlays
    // the full-window preview. With the persistent shell, a non-Interactive
    // state (Dormant or Launcher) can exist for the whole process — reaching
    // here without a live preview is a real bug; fail loudly in ALL builds.
    // Document mode is the sanctioned exception: a loose file with no
    // site has no preview to overlay, so the invariant is vacuous, not violated.
    // Every other preview-less state reaching here is still a real bug.
    if app.get_webview("preview").is_none() && !crate::system::main_window::in_document_mode(app) {
        return Err(
            "action-panel mount requires a live preview child (z-order invariant: \
             preview mounts before the panel so the panel always overlays)"
                .to_string(),
        );
    }

    // Idempotent against the empty-folder watch-rebuild burst race.
    // `open_action_panel` checks `get_webview(ACTION_PANEL_LABEL)` and only
    // calls this function when the panel is absent — but it is async, and so is
    // this function (the macOS branch awaits a 100ms sleep before we get here).
    // When empty-folder WATCH rebuilds fire `open_editor` in a rapid burst,
    // two calls can both observe "no action-panel" up there and both reach this
    // `add_child(ACTION_PANEL_LABEL, ...)`, creating a SECOND `action-panel`
    // webview — `list_windows` then shows two, the duplicate-webview case. A fresh check immediately before `add_child` closes
    // the gap: if a sibling call already registered the panel, treat this call
    // as a no-op success (the webview the caller asked for now exists).
    if app.get_webview(ACTION_PANEL_LABEL).is_some() {
        return Ok(());
    }

    // When the editor opens with `animate_open`, create the panel COLLAPSED at
    // the seam (≈1px) and leave the preview full-width below. The frontend's
    // `animateEditorOpen()` then grows the panel and shrinks the preview
    // frame-by-frame — flash-free, since the full-width panel never paints.
    // A panel that fills the window (a document, or a window too
    // narrow for two panes) has no preview beside it: open full-window, no morph.
    let document = crate::system::main_window::in_document_mode(app);
    let fills = crate::system::utils::panel_fills_window(document, logical_width);
    let collapsed = animate_open && !fills;
    let browser_width = crate::system::utils::editor_open_width(fills, browser_width, logical_width);
    let initial_width = if collapsed { 1.0 } else { browser_width };

    let panel = main_window
        .add_child(
            browser_builder,
            LogicalPosition::new(0.0, y_offset),
            LogicalSize::new(initial_width, browser_height),
        )
        .map_err(|e| format!("Failed to add action panel webview: {}", e))?;
    crate::platform::place_new_child_webview(&panel, crate::system::utils::logical_rect(0.0, y_offset, initial_width, browser_height));

    // The legacy create IS a shown surface.
    if let Some(state) = app.try_state::<DividerState>() {
        if fills {
            state.set_full_width_and_visible(true, true);
        } else {
            state.set_panel_visible(true);
        }
        // No gesture pre-arm for a collapsed create: the preview
        // is always tiled and tracks the boundary by origin, so a grow-morph
        // open from ~1px grows the tile continuously — no Full<->Tiled
        // transition, nothing for the fence to catch.
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    crate::system::window_chrome::reconcile_chrome(&main_window);

    // Geometry: the preview webview is NOT touched on
    // panel creation — it always spans the window's content bounds in every
    // mode. The shell insets the visible iframe via --action-panel-width
    // (divider.ts / the ActionPanelOpened handler write it); the panel, added
    // after the preview, natively overlays the inset region.

    crate::events::emit_moss_event(
        app,
        crate::events::MossEvent::ActionPanelOpened(opened_for_occupant(
            browser_width,
            title.to_string(),
            occupant,
        )),
    );

    if collapsed {
        if crate::system::utils::rust_morph_enabled() {
            // Default on; opt out with MOSS_RUST_MORPH=0:
            // __MOSS_RUST_MORPH__ is true by default so the JS animateEditorOpen
            // early-returns and Rust drives the open sweep. spawn_collapsed_open_backstop
            // is a no-op in this mode — so without an explicit Rust morph the panel
            // would strand at ~1px. Spawn the morph here to grow it, mirroring exactly
            // how present_panel (editor/panel.rs) computes the target + spawns.
            let target = app
                .try_state::<DividerState>()
                .map(|s| {
                    crate::system::utils::clamp_panel_width_to_window(s.get_position(), logical_width)
                })
                .unwrap_or(browser_width);
            crate::system::panel_animator::spawn_morph(app, 1.0, target);
        } else {
            spawn_collapsed_open_backstop(app);
        }
    }

    Ok(())
}

/// Robustness backstop for a collapsed (~1px) editor open. The frontend's
/// animateEditorOpen() is supposed to grow the panel; if that morph never
/// runs (handler races/throws, or the window is occluded so BOTH rAF and its
/// JS setTimeout fallback are paused), the editor would be stranded invisible
/// at ~1px. A tokio timer is immune to WebKit's occlusion throttling. Gated
/// on "still collapsed AND still visible" (`collapsed_backstop_target`) so
/// it never overrides a completed morph, a user drag, or a panel the user
/// already closed — close=hide keeps the webview alive at its
/// collapsed bounds, so an open-then-fast-close looks exactly like "still
/// collapsed" to a width-only check; the `panel_visible` gate is what keeps
/// this from re-inseting the preview under a hidden panel. Shared by the
/// legacy collapsed create and the warm open (present-collapsed +
/// show).
pub(crate) fn spawn_collapsed_open_backstop(app: &tauri::AppHandle) {
    // When the Rust morph clock is active, the tokio interval handles
    // the open sweep itself — it is immune to rAF occlusion (the exact failure
    // this backstop was guarding against). The backstop is therefore a no-op in
    // that mode; its side effects (set_divider_position + DividerPositionChanged)
    // would fight the in-flight morph. Leave the flag-off path unchanged.
    if crate::system::utils::rust_morph_enabled() {
        return;
    }
    let app_bg = app.clone();
    tokio::spawn(async move {
        use tauri::Manager;
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        // Everything is re-derived from the LIVE window at fire time (not
        // captured at create) so a window resize during the deadline can't
        // force a stale width, and a close during the deadline can't be
        // missed. The decision itself is the pure
        // `collapsed_backstop_target` (system::utils — tested next to
        // plan_panel_resize): act only on a VISIBLE panel still collapsed
        // below MIN_PANEL_WIDTH; a hidden panel (closed during the
        // deadline) and a destroyed panel (webview gone → None) are no-ops.
        let target = (|| {
            let webview = app_bg.get_webview(ACTION_PANEL_LABEL)?;
            let main = app_bg.get_window("main")?;
            let visible = app_bg
                .try_state::<crate::system::utils::DividerState>()
                .map(|s| s.get_panel_visible())
                .unwrap_or(false);
            let scale = main.scale_factor().ok()?;
            let logical_width = crate::platform::content_logical_size(&main).ok()?.0;
            let panel_logical = crate::platform::child_webview_frame(&webview)?.1.width as f64 / scale;
            crate::system::utils::collapsed_backstop_target(visible, panel_logical, logical_width)
        })();
        if let Some(target) = target {
            log::warn!(
                "[action-panel] open morph never grew the panel; forcing to target width {target}"
            );
            // commit=true: the backstop is establishing the split, not animating.
            let _ = super::set_divider_position(app_bg.clone(), target, true).await;
            // Rust-initiated geometry change: push the width to the shell
            // so the CSS inset var + JS width mirror follow (the morph that
            // would normally write them never ran).
            crate::events::emit_moss_event(
                &app_bg,
                crate::events::MossEvent::DividerPositionChanged { position: target },
            );
        }
    });
}

/// Panel-closed notification (+ defensive geometry re-assert).
///
/// Geometry: the preview always spans the window's
/// content bounds, so closing the panel needs no geometry "restore" — the
/// full-bounds set below is a self-healing no-op unless something drifted.
/// The load-bearing part is the `ActionPanelClosed` emit: the shell tears
/// down its split chrome (hideDivider resets --action-panel-width to 0px,
/// so the iframe un-insets).
pub(super) fn restore_preview_full_width(app: &tauri::AppHandle) {
    // Single calculator: derive the preview's full-window placement
    // from `panel_geometry` via `apply_preview_placement` instead of writing the
    // bounds inline. Callers reset panel_visible=false BEFORE calling this
    // (destroy_browser_panel / close_action_panel_inner), so the placement is
    // Full — show + auto_resize(true) + bounds(0,0,W,H), the same write this used
    // to do by hand (incl. the auto_resize restore out of a tiled close).
    // The load-bearing part remains the ActionPanelClosed emit: the shell tears
    // down its split chrome (hideDivider resets --action-panel-width to 0px).
    crate::system::preview_tiling::apply_preview_placement(app);
    log::info!(target: "plugin", "[browser-panel] ActionPanelClosed");
    crate::events::emit_moss_event(app, crate::events::MossEvent::ActionPanelClosed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(u: &str) -> url::Url {
        u.parse().expect("valid url")
    }

    #[test]
    fn login_url_matters_town() {
        assert!(is_matters_login_url(&parse("https://matters.town/login")));
    }

    #[test]
    fn login_url_matters_town_with_query() {
        assert!(is_matters_login_url(&parse("https://matters.town/login?redirect=%2F")));
    }

    #[test]
    fn login_url_matters_icu() {
        assert!(is_matters_login_url(&parse("https://matters.icu/login")));
    }

    #[test]
    fn not_login_url_draft_room() {
        assert!(!is_matters_login_url(&parse("https://matters.town/drafts/abc123")));
    }

    #[test]
    fn not_login_url_other_host() {
        assert!(!is_matters_login_url(&parse("https://github.com/login")));
    }

    #[test]
    fn not_login_url_root() {
        assert!(!is_matters_login_url(&parse("https://matters.town/")));
    }

    #[test]
    fn browser_open_names_the_login() {
        assert_eq!(opened_for_browser(400.0, String::new(), Some(LoginKind::Ghost), None).login, Some(LoginKind::Ghost));
        assert_eq!(opened_for_browser(400.0, String::new(), None, None).login, None);
    }
}
