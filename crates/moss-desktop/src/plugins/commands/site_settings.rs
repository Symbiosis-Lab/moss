//! A plugin's `site_settings`: its tab reads and writes the plugin's own
//! `[services.<plugin>]` table of the site's `.moss/config.toml`, and its
//! action buttons make one signed call to a moss service.
//!
//! The plugin id is an argument here, so every command is for moss's own shell
//! only ([`require_app_shell`]): a plugin's webview naming another plugin
//! could otherwise write that plugin's table or sign a call for it.
//!
//! A secret it declares is `site_secret`'s. The action call is moss-build's
//! `site_action`, shared with `moss plugin action`; the broker with grants
//! replaces it.

use crate::state::{AppState, Session};
use crate::system::window_controller::require_app_shell;
use moss_build::plugins::contributions::live_settings;
use moss_build::plugins::contributions::site_action::{self, declared, manifest_of};
use tauri::State;

/// The plugin's table as JSON; an absent table is an empty object.
#[tauri::command]
#[specta::specta]
pub fn read_plugin_site_settings(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    plugin: String,
) -> Result<serde_json::Value, String> {
    require_app_shell(webview.label(), "reading a plugin's site settings")?;
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    moss_build::vault::config::plugin_settings(&project_path, &plugin)
}

/// Write `changes` into the plugin's table in one save, each a key path and
/// its value or `null` to remove it. Every path, and every key inside a
/// value, must be one the manifest draws.
#[tauri::command]
#[specta::specta]
pub async fn save_plugin_site_settings(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, AppState>,
    plugin: String,
    changes: Vec<(Vec<String>, Option<serde_json::Value>)>,
) -> Result<(), String> {
    require_app_shell(webview.label(), "writing a plugin's site settings")?;
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    save_in(&project_path, &plugin, &changes)?;
    super::super::plugin_install::rebuild_after_config_write(&app, &project_path).await
}

fn save_in(project_path: &str, plugin: &str, changes: &[(Vec<String>, Option<serde_json::Value>)]) -> Result<(), String> {
    let (manifest, _) = manifest_of(project_path, plugin)?;
    moss_build::vault::config::save_plugin_settings(project_path, plugin, declared(&manifest)?, changes)
}

/// Add an entry to the map at `path` under a name, and answer the id the
/// engine made for it. The entry, its name and its place go in one save.
#[tauri::command]
#[specta::specta]
pub async fn add_plugin_site_entry(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, AppState>,
    plugin: String,
    path: Vec<String>,
    name: String,
    entry: serde_json::Value,
) -> Result<String, String> {
    require_app_shell(webview.label(), "writing a plugin's site settings")?;
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let (manifest, _) = manifest_of(&project_path, &plugin)?;
    let id = moss_build::vault::config::add_plugin_entry(&project_path, &plugin, declared(&manifest)?, &path, &name, entry)?;
    super::super::plugin_install::rebuild_after_config_write(&app, &project_path).await?;
    Ok(id)
}

/// Where the plugin's `live` settings stand at its service, after sending what
/// is unsent; `keep` is the person's answer to a conflict. `None` for a plugin
/// with none, or a folder that has set none.
#[tauri::command]
#[specta::specta]
pub async fn plugin_live_settings(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    plugin: String,
    keep: Option<live_settings::Keep>,
) -> Result<Option<live_settings::LiveStatus>, String> {
    require_app_shell(webview.label(), "a plugin's service call")?;
    let session = Session::resolve(None, crate::system::folder_session::registry().current()).map_err(|e| e.to_string())?;
    let folder = &session.0.folder;
    live_settings::status(&folder.to_string_lossy(), &plugin, keep, |_| state.resolve_identity_for(folder)).await
}

/// Make the action's call to its service. The answer's `url` comes back only
/// when it is an `https` address, for the tab to open.
#[tauri::command]
#[specta::specta]
pub async fn call_plugin_action(
    webview: tauri::Webview,
    state: State<'_, AppState>,
    plugin: String,
    action: String,
) -> Result<Option<String>, String> {
    require_app_shell(webview.label(), "a plugin's service call")?;
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let answer = site_action::call(&project_path, &plugin, &action, |_| state.resolve_identity()).await?;
    Ok(site_action::https_url(&answer))
}

#[cfg(test)]
#[path = "site_settings_tests.rs"]
mod tests;
