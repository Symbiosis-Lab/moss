//! One Edit or View zoom menu press reaches the frontend once, however many webviews are open.
#![cfg(target_os = "macos")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use moss::startup::app_menu::{route_edit_history, route_view};
use tauri::{Listener, WebviewUrl, WebviewWindowBuilder};

/// Deliveries to untargeted listeners for one press, with three webviews open
/// (shell, editor, launcher).
fn deliveries(item: &str) -> usize {
    let app = tauri::test::mock_app();
    for label in ["main", "editor", "launcher"] {
        WebviewWindowBuilder::new(&app, label, WebviewUrl::default()).build().unwrap();
    }
    let seen = Arc::new(AtomicUsize::new(0));
    let signals = [
        "menu:edit-undo",
        "menu:edit-redo",
        "menu:edit-insert",
        "menu:edit-embed",
        "menu:edit-select-all",
        "menu:view-zoom-in",
        "menu:view-zoom-out",
        "menu:view-zoom-actual",
    ];
    for signal in signals {
        let seen = seen.clone();
        app.listen_any(signal, move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
        });
    }
    let id = tauri::menu::MenuId::new(item);
    assert!(route_edit_history(app.handle(), &id) || route_view(app.handle(), &id));
    seen.load(Ordering::SeqCst)
}

#[test]
fn one_press_is_one_delivery_however_many_webviews_are_open() {
    let items = [
        "edit_undo",
        "edit_redo",
        "edit_insert",
        "edit_embed",
        "edit_select_all",
        "view_zoom_in",
        "view_zoom_out",
        "view_zoom_actual",
    ];
    for item in items {
        assert_eq!(deliveries(item), 1, "{item}");
    }
}

#[test]
fn an_item_that_is_not_an_edit_command_is_not_routed() {
    let app = tauri::test::mock_app();
    assert!(!route_edit_history(app.handle(), &tauri::menu::MenuId::new("quit")));
}
