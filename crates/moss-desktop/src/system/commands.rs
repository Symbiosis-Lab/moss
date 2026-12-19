//! Tauri commands for system integration
//!
//! This module contains Tauri commands that require app handle access
//! and interact with the Tauri runtime.

use crate::types::runtime::ServerState;
use std::sync::Mutex;
use tauri::Manager;

use super::utils::build_with_preview_window;

/// Tauri command for folder build with GUI directory picker.
///
/// Tray-publish workflow:
/// 1. Surfaces the launcher window (Regular activation policy, centered, focused)
/// 2. Sheets the native directory picker off the visible launcher
/// 3. Builds the selected folder and opens the preview in the persistent shell
///    (the launcher hides on success); on cancel the launcher stays visible
///
/// # Dialog Positioning
/// The launcher window is pre-created at startup (`ensure_launcher_window`), so
/// there is no async window creation here — creating windows inside async
/// commands contends on XPC and makes `openPanel()` return NULL, which a
/// `show()` of an existing window avoids. The picker sheets off the visible
/// launcher (`pick_folder_dialog`); cancel leaves the launcher up so the user
/// can retry.
///
/// # Error Handling
/// - User cancellation: Returns success with "canceled" message
/// - Picker never appeared: fail-fast error (verify-then-wait probe)
#[tauri::command]
#[specta::specta]
pub async fn build_with_directory_picker(app: tauri::AppHandle) -> Result<String, String> {
    // The tray item surfaces the launcher and sheets the picker
    // off it. show_launcher_window flips policy to Regular pre-show; keep the
    // 100ms XPC settle before NSOpenPanel (history: the panel service needs the
    // policy change propagated or openPanel() returns NULL). A fixed sleep, not
    // prepare_to_show's time-left settle: the dispatch below is fire-and-forget,
    // so the change may not be recorded yet when the wait starts.
    let app_for_show = app.clone();
    app.run_on_main_thread(move || {
        if let Err(e) = crate::system::window_controller::show_launcher_window(&app_for_show, false) {
            log::error!("build_with_directory_picker: show_launcher_window failed: {e}");
        }
    })
    .map_err(|e| format!("main-thread dispatch failed: {e}"))?;
    tokio::time::sleep(std::time::Duration::from_millis(
        crate::system::window_controller::ACTIVATION_POLICY_DELAY_MS,
    ))
    .await;

    let picked = crate::system::utils::pick_folder_dialog(
        &app,
        crate::infra::app_strings::app_t(
            crate::infra::app_config::app_language(),
            "picker_select_folder",
        ),
    )
    .await;

    match picked {
        Ok(Some(path_str)) => {
            let folder_name = crate::vault::paths::VaultRoot::resolve(&path_str)
                .name_opt()
                .unwrap_or_default()
                .to_string();
            // The success tail of build_with_preview_window hides the launcher
            // (hide_launcher_after_open) and records the recents entry.
            build_with_preview_window(&app, &path_str, None).await?;
            Ok(format!("Directory selected: {folder_name}"))
        }
        // Cancel: the launcher STAYS visible so the user can retry.
        Ok(None) => Ok("Directory selection canceled".to_string()),
        Err(e) => Err(e),
    }
}

/// Tauri command: Stop all active preview servers
///
/// Manually stops all preview servers currently tracked in the application state.
/// Useful for debugging and manual cleanup when servers are not automatically stopped.
#[tauri::command]
#[specta::specta]
pub async fn stop_all_preview_servers(app: tauri::AppHandle) -> Result<String, String> {
    if let Some(server_state) = app.try_state::<Mutex<ServerState>>() {
        if let Ok(mut state) = server_state.lock() {
            let count = state.active_servers.len();
            if count == 0 {
                return Ok("No active preview servers to stop".to_string());
            }

            crate::preview::server::shutdown_all_servers(&mut state);
            Ok(format!("Successfully stopped {} preview server(s)", count))
        } else {
            Err("Failed to acquire server state lock".to_string())
        }
    } else {
        Err("Server state not initialized".to_string())
    }
}
