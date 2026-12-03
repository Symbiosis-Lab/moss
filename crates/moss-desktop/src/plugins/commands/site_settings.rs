//! A plugin's `site_settings`: its tab reads and writes the plugin's own
//! `[services.<plugin>]` table of the site's `.moss/config.toml`, and its
//! action buttons make one signed call to a moss service.
//!
//! The plugin id is an argument here, so every command is for moss's own shell
//! only ([`require_app_shell`]): a plugin's webview naming another plugin
//! could otherwise write that plugin's table or sign a call for it.
//!
//! A secret it declares is `site_secret`'s. The action call is the temporary host stub: an address from moss's own
//! service table, the folder's signature, and only for moss's own plugins.
//! The broker with grants replaces it.

use crate::state::AppState;
use crate::system::window_controller::require_app_shell;
use moss_build::plugins::contributions::site_settings::{SiteAction, SiteSettingsContribution};
use moss_build::plugins::types::PluginManifest;
use std::path::Path;
use tauri::State;

pub(super) fn manifest_of(project_path: &str, plugin: &str) -> Result<(PluginManifest, std::path::PathBuf), String> {
    let dir = super::super::plugin_dir(project_path, plugin);
    let text = std::fs::read_to_string(dir.join("manifest.json")).map_err(|e| format!("plugin `{plugin}` is not installed here: {e}"))?;
    let manifest = PluginManifest::parse(&text).map_err(|e| format!("plugin `{plugin}`: {e}"))?;
    Ok((manifest, dir))
}

pub(super) fn declared(manifest: &PluginManifest) -> Result<&SiteSettingsContribution, String> {
    manifest
        .contributes
        .as_ref()
        .and_then(|c| c.site_settings.as_ref())
        .ok_or_else(|| format!("plugin `{}` declares no site settings", manifest.name))
}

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
    let (manifest, dir) = manifest_of(&project_path, &plugin)?;
    let folder = moss_build::plugins::contributions::public_data::FillContext::for_folder(&project_path);
    let (base, path, method) = resolve_action(&manifest, &dir, &action, &folder)?;
    let identity = state.resolve_identity()?;
    let client = crate::domain::seta::client::MossSetaClient::with_identity_and_url(&identity, &base);
    let answer = match method.as_str() {
        "GET" => client.get_json::<serde_json::Value>(&path).await,
        _ => client.post_json::<_, serde_json::Value>(&path, &serde_json::json!({})).await,
    }
    .map_err(|e| e.to_string())?;
    Ok(https_url(&answer))
}

/// The answer's `url`, only when it is an `https` address: the one thing a
/// signed answer may ask the tab to open.
fn https_url(answer: &serde_json::Value) -> Option<String> {
    answer.get("url").and_then(|u| u.as_str()).filter(|u| u.starts_with("https://")).map(str::to_string)
}

/// Where the call goes, or the reason it may not be made. Apart from the
/// command so the refusals are testable without a window or a network.
fn resolve_action(
    manifest: &PluginManifest,
    dir: &Path,
    action: &str,
    folder: &moss_build::plugins::contributions::public_data::FillContext,
) -> Result<(String, String, String), String> {
    let name = &manifest.name;
    let declared: &SiteAction = declared(manifest)?.action(action).ok_or_else(|| format!("plugin `{name}` declares no action `{action}`"))?;
    let (base, path) = resolve_call(manifest, dir, &declared.service, &declared.path, folder)?;
    Ok((base, path, declared.method.clone()))
}

/// Why a call moss would sign is not made, as names the tab says in the
/// reader's language: this copy is not the one moss's list holds, there is no
/// list to compare it with, or the folder has no site to name.
const NOT_LISTED: &str = "not_listed";
const NO_LIST: &str = "no_list";
pub(super) const NOT_PUBLISHED: &str = "not_published";

/// Why moss does not call a service for a plugin that is not one of its own.
fn not_own(has_list: bool) -> &'static str {
    if has_list { NOT_LISTED } else { NO_LIST }
}

/// The service's address and the route's path for a call moss signs on a
/// plugin's behalf, or why it may not be made.
pub(super) fn resolve_call(
    manifest: &PluginManifest,
    dir: &Path,
    service: &str,
    path: &str,
    folder: &moss_build::plugins::contributions::public_data::FillContext,
) -> Result<(String, String), String> {
    use moss_build::plugins::install::registry_client::enforce;
    if !enforce::is_moss_own(manifest, dir) {
        return Err(not_own(!enforce::cached_entries().is_empty()).to_string());
    }
    let base = folder.environment.service_url(service).ok_or_else(|| format!("{service} is not available for this folder yet"))?;
    let path = moss_build::plugins::contributions::site_settings::service_path(path, folder.site_id.as_deref())
        .ok_or(NOT_PUBLISHED)?;
    Ok((base.to_string(), path))
}

#[cfg(test)]
#[path = "site_settings_tests.rs"]
mod tests;
