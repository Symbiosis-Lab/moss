//! Plugin-system teardown (ex `system/utils.rs`).
//! It stays a sibling here until the plugin engine is reshaped.

/// Tears down plugin system for a project (runtime window + PluginManager)
///
/// Call this before re-publishing to ensure plugins are reinitialized fresh.
/// The PluginManager will be recreated during the next build_folder() call.
///
/// This function removes the PluginManager from state, which allows fresh
/// discovery on the next build. Dropping it drops the engine, and with it every
/// live QuickJS Context — there is no window to close since the hidden
/// plugin-runtime webview no longer exists.
///
/// # Arguments
/// * `app` - Tauri application handle for window and state access
/// * `folder_path` - Absolute path to the project folder
pub fn teardown_plugin_system(app: &tauri::AppHandle, folder_path: &str) {
    // Clear PluginManager for this project so it's recreated on next build
    if let Some(mgr) = crate::plugins::tauri_app_host::managers(app).remove(folder_path) {
        teardown_plugin_manager(mgr);
    }
}

/// Tear down EVERY registered plugin manager — the workspace-close / quit
/// scope. Closing the workspace leaves no folder open, so a manager keyed to
/// any folder is stale; draining the whole map (rather than looking one up by
/// the "active" folder) is the registry-scoped teardown this needs: the
/// active-folder lookup missed the mounted folder during an in-flight switch.
pub fn teardown_all_plugin_systems(app: &tauri::AppHandle) {
    for mgr in crate::plugins::tauri_app_host::managers(app).drain() {
        teardown_plugin_manager(mgr);
    }
}

/// Explicit engine teardown for one manager: cancel timers, drop
/// Contexts, end the engine thread — don't rely on Drop order (a build task's
/// `Arc` of the manager can outlive folder close). Shared by the per-folder
/// and drain-all teardown paths.
fn teardown_plugin_manager(mgr: std::sync::Arc<crate::plugins::PluginManager>) {
    let engine = mgr.engine_handle();
    tauri::async_runtime::spawn(async move { engine.teardown().await; });
}
