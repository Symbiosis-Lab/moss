use super::*;
use crate::events::DividerPointerPhase;

fn input() -> DividerPointer {
    DividerPointer { phase: DividerPointerPhase::Move, screen_x: -120.5, client_y: 72.0 }
}
fn visible() -> PanelSnapshot {
    PanelSnapshot { position: 500.0, is_full_width: false, panel_visible: true }
}

#[test]
fn relay_passes_full_height_panel_input_through_unchanged() {
    for occupant in [PanelOccupant::Editor, PanelOccupant::Composer] {
        let result = normalize_input(occupant.label(), Some(occupant), &visible(), input()).unwrap();
        assert_eq!(result.screen_x, -120.5);
        assert_eq!(result.client_y, 72.0);
        assert_eq!(result.phase, DividerPointerPhase::Move);
    }
}

#[test]
fn a_web_page_is_grabbed_as_far_left_of_the_line_as_the_editor() {
    use crate::system::utils::{panel_geometry, TITLEBAR_HEIGHT};
    let browser = PanelOccupant::Browser;
    let g = panel_geometry(Some(browser), true, false, 500.0, 1400.0, 900.0);
    let (x, y, w, h) = grab_zone(browser, &visible(), g.panel_rect.unwrap()).expect("a zone over the page");
    assert_eq!((x + w, w), (g.inset, DIVIDER_GRAB_LEFT), "ends at the line, the shared width");
    assert_eq!((y, h), (TITLEBAR_HEIGHT, 900.0 - TITLEBAR_HEIGHT), "the titlebar stays the shell's");
    assert_eq!(g.panel_rect.unwrap().2, g.inset, "the page keeps its full width, so a drag starts at the line");
    let strip = format!("var STRIP = '{DIVIDER_GRAB_LEFT}px';");
    assert!(crate::plugins::commands::DIVIDER_EDGE_SCRIPT.contains(&strip), "the editor's strip is the same width");
    let tokens = include_str!("../../../../../../packages/moss-ui/src/ui/styles/shared/tokens.css");
    assert!(tokens.contains(&format!("--moss-divider-width: {DIVIDER_GRAB_LEFT}px;")), "the shell grabs as far right of the line");
}

#[test]
fn only_a_page_beside_the_preview_gets_the_native_zone() {
    let rect = (0.0, 48.0, 500.0, 852.0);
    for occupant in [PanelOccupant::Editor, PanelOccupant::Composer] {
        assert_eq!(grab_zone(occupant, &visible(), rect), None, "its own strip relays");
    }
    for state in [PanelSnapshot { panel_visible: false, ..visible() }, PanelSnapshot { is_full_width: true, ..visible() }] {
        assert_eq!(grab_zone(PanelOccupant::Browser, &state, rect), None);
    }
}

// The native zone speaks for the page; the remote page itself never may.
#[test]
fn relay_refuses_the_web_page() {
    let browser = PanelOccupant::Browser;
    assert!(!input_enabled(browser.label(), Some(browser), &visible()));
    assert!(normalize_input(browser.label(), Some(browser), &visible(), input()).is_none());
}

#[test]
fn relay_rejects_inactive_hidden_full_width_and_invalid_input() {
    assert!(normalize_input("preview", Some(PanelOccupant::Editor), &visible(), input()).is_none());
    assert!(normalize_input(PanelOccupant::Editor.label(), Some(PanelOccupant::Browser), &visible(), input()).is_none());
    assert!(normalize_input(PanelOccupant::Editor.label(), None, &visible(), input()).is_none());
    for state in [PanelSnapshot { panel_visible: false, ..visible() }, PanelSnapshot { is_full_width: true, ..visible() }] {
        assert!(normalize_input(PanelOccupant::Editor.label(), Some(PanelOccupant::Editor), &state, input()).is_none());
    }
    for bad in [DividerPointer { screen_x: f64::NAN, ..input() }, DividerPointer { client_y: f64::INFINITY, ..input() }] {
        assert!(normalize_input(PanelOccupant::Editor.label(), Some(PanelOccupant::Editor), &visible(), bad).is_none());
    }
}

#[test]
fn relay_wire_format_round_trips_every_phase() {
    for phase in ["down", "move", "up", "cancel", "enter", "leave"] {
        let value = serde_json::json!({ "phase": phase, "screenX": 501.5, "clientY": 72.0 });
        let input: DividerPointer = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(input).unwrap(), value);
    }
}

#[test]
fn strip_availability_follows_the_same_active_split_as_the_relay() {
    let editor = PanelOccupant::Editor.label();
    assert!(input_enabled(editor, Some(PanelOccupant::Editor), &visible()));
    assert!(!input_enabled(editor, Some(PanelOccupant::Browser), &visible()));
    assert!(!input_enabled(editor, None, &visible()));
    assert!(!input_enabled(editor, Some(PanelOccupant::Editor), &PanelSnapshot { panel_visible: false, ..visible() }));
    assert!(!input_enabled(editor, Some(PanelOccupant::Editor), &PanelSnapshot { is_full_width: true, ..visible() }));
}
