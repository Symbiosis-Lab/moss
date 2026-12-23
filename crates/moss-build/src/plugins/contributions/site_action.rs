//! A plugin's site-settings action: one call to a moss service, signed with
//! the folder's identity and made only for moss's own plugins. The app's
//! action button and `moss plugin action` both make it here.

use std::path::{Path, PathBuf};

use crate::identity::Identity;
use crate::plugins::contributions::public_data::FillContext;
use crate::plugins::contributions::site_settings::{SiteAction, SiteSettingsContribution};
use crate::plugins::install::registry_client::enforce;
use crate::plugins::types::PluginManifest;
use crate::seta::client::MossSetaClient;

pub fn manifest_of(project_path: &str, plugin: &str) -> Result<(PluginManifest, PathBuf), String> {
    let dir = crate::plugins::plugin_dir(project_path, plugin);
    let text = std::fs::read_to_string(dir.join("manifest.json")).map_err(|e| format!("plugin `{plugin}` is not installed here: {e}"))?;
    let manifest = PluginManifest::parse(&text).map_err(|e| format!("plugin `{plugin}`: {e}"))?;
    Ok((manifest, dir))
}

pub fn declared(manifest: &PluginManifest) -> Result<&SiteSettingsContribution, String> {
    manifest
        .contributes
        .as_ref()
        .and_then(|c| c.site_settings.as_ref())
        .ok_or_else(|| format!("plugin `{}` declares no site settings", manifest.name))
}

/// Make the action's call to its service and answer what it said. The
/// identity is asked for, with the folder's site id, only once the call is
/// allowed, so a refused plugin never makes the folder an identity.
pub async fn call(
    project_path: &str,
    plugin: &str,
    action: &str,
    identity: impl FnOnce(Option<&str>) -> Result<Identity, String>,
) -> Result<serde_json::Value, String> {
    let (manifest, dir) = manifest_of(project_path, plugin)?;
    let folder = FillContext::for_folder(project_path);
    let (base, path, method) = resolve_action(&manifest, &dir, action, &folder)?;
    send(&identity(folder.site_id.as_deref())?, &base, &path, &method).await
}

/// One call to `base` + `path`, signed with `identity`.
async fn send(identity: &Identity, base: &str, path: &str, method: &str) -> Result<serde_json::Value, String> {
    let client = MossSetaClient::with_identity_and_url(identity, base);
    match method {
        "GET" => client.get_json::<serde_json::Value>(path).await,
        _ => client.post_json::<_, serde_json::Value>(path, &serde_json::json!({})).await,
    }
    .map_err(|e| e.to_string())
}

/// The answer's `url`, only when it is an `https` address: the one thing a
/// signed answer may ask a person to open.
pub fn https_url(answer: &serde_json::Value) -> Option<String> {
    answer.get("url").and_then(|u| u.as_str()).filter(|u| u.starts_with("https://")).map(str::to_string)
}

/// Where the call goes (base, path, method), or the reason it may not be made.
fn resolve_action(manifest: &PluginManifest, dir: &Path, action: &str, folder: &FillContext) -> Result<(String, String, String), String> {
    let name = &manifest.name;
    let declared: &SiteAction = declared(manifest)?.action(action).ok_or_else(|| format!("plugin `{name}` declares no action `{action}`"))?;
    let (base, path) = resolve_call(manifest, dir, &declared.service, &declared.path, folder)?;
    Ok((base, path, declared.method.clone()))
}

/// Why a call moss would sign is not made, as keys the app translates: this copy is not the one moss's list holds, there is no
/// list to compare it with, or the folder has no site to name.
pub const NOT_LISTED: &str = "not_listed";
pub const NO_LIST: &str = "no_list";
pub const NOT_PUBLISHED: &str = "not_published";

/// Why moss does not call a service for a plugin that is not one of its own.
fn not_own(has_list: bool) -> &'static str {
    if has_list { NOT_LISTED } else { NO_LIST }
}

/// The service's address and the route's path for a call moss signs on a
/// plugin's behalf, or why it may not be made.
pub fn resolve_call(manifest: &PluginManifest, dir: &Path, service: &str, path: &str, folder: &FillContext) -> Result<(String, String), String> {
    if !enforce::is_moss_own(manifest, dir) {
        return Err(not_own(!enforce::cached_entries().is_empty()).to_string());
    }
    let base = folder.environment.service_url(service).ok_or_else(|| format!("{service} is not available for this folder yet"))?;
    let path = crate::plugins::contributions::site_settings::service_path(path, folder.site_id.as_deref()).ok_or(NOT_PUBLISHED)?;
    Ok((base, path))
}

#[cfg(test)]
#[path = "site_action_tests.rs"]
mod tests;
