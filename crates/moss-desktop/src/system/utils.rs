//! System utilities — module entry only.
//!
//! The code is in sibling modules:
//! [`geometry`], [`chrome`], [`picker`], [`open`], [`preview_page`], [`restore`] and [`teardown`],
//! plus the toast payloads of `moss_build::types::toast`. This file re-exports
//! every item as `crate::system::utils::`.

pub mod chrome;
pub mod dialog;
pub mod geometry;
pub mod open;
pub mod picker;
pub(crate) mod preview_page;
pub mod restore;
pub mod teardown;

pub use chrome::{
    TITLEBAR_HEIGHT, TRAFFIC_LIGHT_X, TRAFFIC_LIGHT_Y,
    WINDOW_CORNER_RADIUS,
};
#[cfg(target_os = "macos")]
pub use chrome::{
    observe_fullscreen_transitions, reapply_hidden_title, set_window_corner_radius,
    set_window_opaque,
};
pub(crate) use chrome::initial_window_size;
pub use geometry::{
    clamp_panel_width_to_window, collapsed_backstop_target, divider_commit_value,
    editor_open_width, panel_fills_window,
    golden_ratio_browser_width, motion_reduced, panel_geometry, panel_slot_geometry, plan_panel_resize,
    rust_morph_enabled, slot_occupant, DividerState, PanelGeometry, PanelOccupant, PanelResizeAction,
    PanelSnapshot, PreviewPlacement, DEFAULT_ACTION_PANEL_WIDTH, MAX_ACTION_PANEL_WIDTH,
    DIVIDER_GRAB_LEFT, LogicalFrame, MIN_PANEL_WIDTH, WEBVIEW_GAP,
};
pub(crate) use geometry::{logical_rect, preview_page_load_layout};
pub use open::{
    build_with_preview_window, generate_preview_window_title, get_short_path, validate_folder_path,
};
pub use picker::{get_last_selected_directory, pick_folder_dialog, save_last_selected_directory};
pub use restore::{
    consume_restore_state, consume_restore_state_from_dir, write_restore_state,
    write_restore_state_to_dir, RestoreState,
};
pub use teardown::{teardown_all_plugin_systems, teardown_plugin_system};
pub use moss_build::types::toast::{ToastAction, ToastActionVariant, ToastDot, ToastInlineLink, ToastPayload};
