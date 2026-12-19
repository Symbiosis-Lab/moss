//! Panel-side divider input transport. The shell owns the gesture; this module
//! only validates the source. Panel and shell share the window's Y origin.
//! The editor's page relays its own strip; a web page has no IPC, so a native
//! view above it does (`platform::place_divider_grab`).
use tauri::Manager;
use crate::events::DividerPointer;
use crate::system::utils::{DividerState, LogicalFrame, PanelOccupant, PanelSnapshot, DIVIDER_GRAB_LEFT};

// The browser-panel may not relay: its page is remote.
fn input_enabled(caller: &str, occupant: Option<PanelOccupant>, state: &PanelSnapshot) -> bool {
    occupant.is_some_and(|occupant| caller == occupant.label() && occupant != PanelOccupant::Browser)
        && state.panel_visible && !state.is_full_width
}

fn normalize_input(
    caller: &str,
    occupant: Option<PanelOccupant>,
    state: &PanelSnapshot,
    input: DividerPointer,
) -> Option<DividerPointer> {
    (input_enabled(caller, occupant, state)
        && input.screen_x.is_finite() && input.client_y.is_finite())
        .then_some(input)
}

#[tauri::command]
#[specta::specta]
pub fn relay_divider_pointer(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    input: DividerPointer,
) -> Result<(), String> {
    let state = app.state::<DividerState>();
    let occupant = crate::system::utils::slot_occupant(
        app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL).is_some(),
        app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL).is_some(),
    );
    match normalize_input(webview.label(), occupant, &state.snapshot(), input) {
        Some(input) => forward(&app, input),
        None => Ok(()),
    }
}

/// One pointer event from the panel's side, to the native drag and the shell.
pub(crate) fn forward(app: &tauri::AppHandle, input: DividerPointer) -> Result<(), String> {
    crate::platform::divider_drag_phase(app, input.phase);
    crate::events::emit_divider_pointer(app, input).inspect_err(|e| {
        log::warn!(target: "plugin", "[divider] relay to the shell failed: {e}");
    })
}

/// The native grab zone for a panel at `panel`: a web page's last points, for
/// as long as the page shares the window with the preview.
fn grab_zone(occupant: PanelOccupant, state: &PanelSnapshot, panel: LogicalFrame) -> Option<LogicalFrame> {
    let (x, y, w, h) = panel;
    (occupant == PanelOccupant::Browser && state.panel_visible && !state.is_full_width)
        .then_some((x + w - DIVIDER_GRAB_LEFT, y, DIVIDER_GRAB_LEFT, h))
}

/// Keep the zone on the page's edge. Every writer of the panel's rect calls this
/// after its write; `None` is an empty slot.
pub(crate) fn place_zone(app: &tauri::AppHandle, panel: Option<(PanelOccupant, LogicalFrame)>) {
    let Some(state) = app.try_state::<DividerState>() else { return };
    let zone = panel.and_then(|(occupant, rect)| grab_zone(occupant, &state.snapshot(), rect));
    crate::platform::place_divider_grab(app, zone);
}

/// Re-derive availability on placement changes and after each document load.
/// Hidden warm panels and full-width occupants must not carry a grab strip.
/// A web page has no strip.
pub fn sync_input(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<DividerState>() else { return };
    let state = state.snapshot();
    let occupant = crate::system::utils::slot_occupant(
        app.get_webview(crate::plugins::commands::BROWSER_PANEL_LABEL).is_some(),
        app.get_webview(crate::plugins::commands::ACTION_PANEL_LABEL).is_some(),
    );
    let label = crate::plugins::commands::ACTION_PANEL_LABEL;
    if let Some(panel) = app.get_webview(label) {
        let enabled = input_enabled(label, occupant, &state);
        if let Err(e) = panel.eval(&format!("window.__moss_divider_enabled && window.__moss_divider_enabled({enabled})")) {
            log::warn!(target: "plugin", "[divider] strip toggle failed: {e}");
        }
    }
}

#[cfg(test)]
#[path = "divider_tests.rs"]
mod tests;
