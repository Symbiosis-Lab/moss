//! Native menu item gating — enable/disable menu items based on app state.
//!
//! The `send_logs` menu item requires a signing identity: the open folder's,
//! or — with no folder open — a recent folder's existing key (the recent-site
//! fallback in `log_report::resolve_signing_root`). The item is built with
//! `log_report::send_logs_available` (disabled only on a true first run with
//! no identity anywhere), enabled by every `set_project()` call, and
//! re-evaluated (not blanket-disabled) when the workspace is torn down
//! (close or quit flow through `teardown_workspace_resources`).
//!
//! ## Storage
//!
//! `SEND_LOGS_ITEM` holds a `Clone` of the `MenuItem<tauri::Wry>` created at
//! menu-build time (`lib.rs`). `MenuItem<Wry>` is `Arc`-backed, `Send`, and
//! `Sync`, so storing a clone in a module-level `OnceLock<Mutex<Option<…>>>`
//! is safe and keeps this module free of Tauri-state coupling.
//!
//! ## Toggle points
//!
//! - **Enable**: every `state.set_project(…)` call site calls
//!   `menu_gates::set_send_logs_enabled(true)` immediately after.
//! - **Re-evaluate**: `teardown_workspace_resources` in `system/shutdown.rs`
//!   calls `set_send_logs_enabled(send_logs_available(None, …))` — the item
//!   stays enabled while any recent folder can sign (recent-site fallback),
//!   and grays only when no identity exists anywhere.

use std::sync::Mutex;
use tauri::menu::MenuItem;

/// Module-level handle to the `send_logs` `MenuItem`.
///
/// Set once at menu-build time via `init_send_logs_item`.
/// The `MenuItem<tauri::Wry>` is `Arc`-backed (`Clone`, `Send`, `Sync`),
/// so a clone here reflects the same underlying OS menu item.
static SEND_LOGS_ITEM: Mutex<Option<MenuItem<tauri::Wry>>> = Mutex::new(None);

/// Register the `send_logs` `MenuItem` handle once at menu-build time.
///
/// Call this immediately after `MenuItem::with_id(…)` in `lib.rs`
/// before the menu is attached to the window.
pub fn init_send_logs_item(item: MenuItem<tauri::Wry>) {
    let _ = SEND_LOGS_ITEM
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(item);
}

/// Enable or disable the `send_logs` native menu item.
///
/// - `true`  → enabled (folder open, identity available)
/// - `false` → disabled (no folder open / workspace tearing down)
///
/// No-ops silently if the item was never registered (e.g. non-macOS
/// headless test environments where the menu isn't built).
pub fn set_send_logs_enabled(enabled: bool) {
    // Off the main thread `set_enabled` waits for it, so release the lock
    // first: the main thread takes it too, on teardown and menu rebuild.
    let item = SEND_LOGS_ITEM.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(item) = item {
        if let Err(e) = item.set_enabled(enabled) {
            log::warn!("menu_gates: failed to set send_logs enabled={enabled}: {e}");
        }
    }
}

