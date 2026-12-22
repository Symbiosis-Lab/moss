//! Plugin configuration, data I/O, and project file commands
//!
//! Provides Tauri commands for:
//! - Reading/writing plugin configuration and data
//! - Plugin file storage operations
//! - Project file access (read, write, list, symlink)
//! - Hook configuration
//! - File discovery (project files, social files, project tree)

use std::fs;
use std::path::Path;

use tauri::State;

use moss_build::identity::keystore::Scope;
use moss_build::identity::secrets::SecretStore;
use moss_build::plugins::discovery::merge_plugin_config_values;

use crate::state::AppState;
use super::commands::{PluginState, PluginConfigInfo};
use super::types::Capability;
use super::project_files::{
    list_project_files_impl,
    list_project_tree_impl,
    read_project_file_impl, read_site_file_impl,
    write_plugin_file_impl,
    list_site_files_with_sizes_impl, ProjectFileEntry, SiteFileInfo,
};

// ============================================================================
// Plugin State / Config Commands
// ============================================================================

/// Get plugin state
///
/// Returns the current state of a plugin including configuration.
///
/// # Arguments
/// * `project_path` - Absolute path to the project directory
/// * `plugin_name` - Name of the plugin
///
/// # Returns
/// * `Ok(PluginState)` - Plugin state information
/// * `Err(String)` - Error message if retrieval fails
#[tauri::command]
#[specta::specta]
pub fn get_plugin_state(
    state: State<'_, AppState>,
    plugin_name: String,
) -> Result<PluginState, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();

    if plugin_name.is_empty() {
        return Err("Plugin name cannot be empty".to_string());
    }

    let config = super::discovery::get_plugin_config(&project_path, &plugin_name)
        .map_err(|e| format!("Failed to read plugin config: {}", e))?;

    // Convert config map to JSON string
    let config_json = serde_json::to_string(&config)
        .map_err(|e| format!("Failed to serialize config: {}", e))?;

    Ok(PluginState {
        config: config_json,
    })
}

/// Settings for every installed plugin (Tauri command)
///
/// Scans `.moss/plugins/` and returns each plugin's config schema and current
/// values, whatever its capabilities — one page per installed plugin.
///
/// # Returns
/// * `Ok(Vec<PluginConfigInfo>)` - Config info for each installed plugin
/// * `Err(String)` - Error message if reading fails
#[tauri::command]
#[specta::specta]
pub fn get_installed_plugin_configs(
    state: State<'_, AppState>,
) -> Result<Vec<PluginConfigInfo>, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    collect_installed_plugin_configs(&project_path)
}

/// Core logic: every installed plugin's settings, whatever it does.
///
/// Capability decides what a plugin RUNS, never whether the user can see its
/// settings. Filtering by capability here is what left deploy plugins with no
/// settings page at all — the one place their configuration could be edited was
/// the file itself.
///
/// Separated from the Tauri command for testability.
pub(crate) fn collect_installed_plugin_configs(
    project_path: &str,
) -> Result<Vec<PluginConfigInfo>, String> {
    let plugins_dir = moss_build::moss_paths::MossPaths::new(Path::new(project_path)).plugins_dir();
    // Resolved once for the whole scan rather than per credential.
    let store = SecretStore::require("the plugin settings page").ok();

    if !plugins_dir.exists() {
        return Ok(Vec::new());
    }

    let mut results = Vec::new();

    let entries = fs::read_dir(&plugins_dir)
        .map_err(|e| format!("Failed to read plugins directory: {}", e))?;

    for entry in entries {
        let entry = entry.map_err(|e| format!("Failed to read plugin entry: {}", e))?;
        let path = entry.path();

        if !path.is_dir() {
            continue;
        }

        let manifest_path = path.join("manifest.json");
        if !manifest_path.exists() {
            continue;
        }

        // Read and parse manifest
        let manifest_content = match fs::read_to_string(&manifest_path) {
            Ok(c) => c,
            Err(e) => {
                log::warn!(target: "plugin", "Failed to read manifest at {:?}: {}", manifest_path, e);
                continue;
            }
        };

        let manifest = match super::types::PluginManifest::parse(&manifest_content) {
            Ok(m) => m,
            Err(e) => {
                log::warn!(target: "plugin", "Failed to parse manifest at {:?}: {}", manifest_path, e);
                continue;
            }
        };

        // Get current config values: persisted values (explicit user choices,
        // including explicit `false`) over the manifest's declared defaults,
        // so a field the user has never touched displays its declared default
        // instead of looking "off". Same rule hook contexts use.
        let config_values = super::discovery::get_plugin_config_with_defaults(
            project_path,
            &manifest.name,
            &manifest.config_defaults(),
        );

        let login_capable = manifest.capabilities.contains(&Capability::Login);
        // The union across contributions, not one capability's — the settings
        // page is "what does moss hold for this plugin", and a plugin that
        // both publishes and syndicates keeps both tokens in one store.
        //
        // `stored` is answered here, from the credential store itself, so the
        // page draws each field in its right state on first paint
        // instead of firing one round trip per credential to ask what this
        // scan already had in hand. No store (a platform with no data dir) is
        // "nothing is stored", which is what the page would show anyway.
        let declared_credentials = manifest
            .declared_secrets(&config_values)
            .into_iter()
            .map(|field| {
                let stored = store
                    .as_ref()
                    .and_then(|s| s.get(&Scope::plugin(&manifest.name).ok()?, &field.key).ok())
                    .flatten()
                    .is_some();
                moss_build::deploy::publish_setup::CredentialPrompt::for_field(field, stored)
            })
            .collect();
        results.push(PluginConfigInfo {
            plugin_id: manifest.name.clone(),
            plugin_name: super::registry::plugin_human_name(&manifest),
            settings: manifest.declared_settings().into_iter().filter(|f| !f.at_sign_in).cloned().collect(),
            sign_in_asks: manifest.sign_in_asks().into_iter().cloned().collect(),
            config_values,
            declared_credentials,
            login_capable,
            runs_binaries: manifest.granted_binaries(),
            runs_any_binary: manifest.grants_any_binary(),
            site_settings: manifest.contributes.as_ref().and_then(|c| c.site_settings.clone()),
            account: moss_build::plugins::contributions::provider::sign_in(&manifest),
            provider: manifest.contributes.as_ref().and_then(|c| c.provider.clone()).unwrap_or_default(),
            contributions: manifest.contribution_names(),
            translations: manifest.translations.clone(),
        });
    }

    // Sort by plugin_id for deterministic ordering across platforms
    results.sort_by(|a, b| a.plugin_id.cmp(&b.plugin_id));

    Ok(results)
}

// ============================================================================
// Plugin Storage API - Plugin's private directory
// ============================================================================
// A plugin's private storage is its directory, .moss/plugins/{plugin_name}/;
// config is just a file in it. Plugins read it through the engine's host
// functions; this command is the settings page writing on a plugin's behalf.

#[tauri::command]
#[specta::specta]
pub async fn write_plugin_file(
    state: State<'_, AppState>,
    webview: tauri::Webview,
    plugin_name: String,
    relative_path: String,
    content: String,
) -> Result<(), String> {
    require_plugin_caller(&webview, &plugin_name)?;
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    write_plugin_file_impl(&project_path, &plugin_name, &relative_path, &content).await
}

// ============================================================================
// Project File Commands
// ============================================================================


/// `plugin_name` identifies the calling plugin — required for the
/// `.moss/data/social/<plugin_name>.json` door; a
/// first-party caller (moss's own frontend, not a plugin) passes `null`,
/// which simply cannot reach that door and gets the ordinary `.moss/` fence.
///
/// `plugin_name` is CLAIMED, not trusted — there is no app ACL manifest
/// scoping which webview may call which command, so any `moss-plugin://`
/// page could otherwise name a neighbour and read its file. See
/// [`verify_caller_plugin_identity`].
///
/// There is no write counterpart: a plugin writes the folder only through the
/// engine's host functions, which apply the engine's write gate.
#[tauri::command]
#[specta::specta]
pub async fn read_project_file(
    state: State<'_, AppState>,
    webview: tauri::Webview,
    plugin_name: Option<String>,
    relative_path: String,
) -> Result<String, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let verified_plugin = verify_caller_plugin_identity(&webview, plugin_name.as_deref())?;
    read_project_file_impl(&project_path, verified_plugin.as_deref(), &relative_path).await
}

/// A command that acts for a named plugin (its storage, which holds its
/// credentials, or a fill of its signed-in editor) may be called by moss's own
/// UI for any plugin, and by a plugin's page in the panel only for itself.
pub(crate) fn require_plugin_caller(webview: &tauri::Webview, plugin_name: &str) -> Result<(), String> {
    use tauri::Manager;
    let html_store: Option<crate::types::services::PluginHtmlStore> = webview
        .app_handle()
        .try_state::<crate::types::services::PluginHtmlStore>()
        .map(|s| s.inner().clone());
    storage_caller_ok(webview.label(), html_store.as_ref(), plugin_name)
}

fn storage_caller_ok(
    label: &str,
    html_store: Option<&crate::types::services::PluginHtmlStore>,
    plugin_name: &str,
) -> Result<(), String> {
    if crate::system::window_controller::is_app_ui_label(label) {
        return Ok(());
    }
    verify_caller_plugin_identity_from(label, html_store, Some(plugin_name)).map(|_| ())
}

/// Resolve the ACTUAL plugin identity of the calling webview, refusing a
/// claimed `plugin_name` that does not match it.
///
/// `read_project_file` is reachable from every webview moss opens — there is
/// no app ACL manifest scoping a `moss-plugin://` origin to its own
/// commands — so `plugin_name` alone cannot be trusted: any plugin's
/// browser-panel page could claim `{pluginName: "matters", …}` and read a
/// neighbour's social-data file (same class as `open_action_panel`; see
/// `tauri_app_host.rs`).
///
/// The only webview that can legitimately claim a plugin identity is the
/// browser panel (`BROWSER_PANEL_LABEL`) — the sole surface that ever shows
/// `moss-plugin://` content — and only once the page it is CURRENTLY
/// SHOWING has actually committed: `PluginHtmlStore::committed_browser_panel_owner`
/// reports `None` for the entire window between a navigation being issued
/// and that exact navigation's commit event, because `webview.navigate()`
/// only dispatches — the previous page's JS stays alive until the new
/// document takes over, and could otherwise claim a sibling's name and land
/// while the store still names that sibling. The commit itself is proven by
/// wry's `on_page_load(PageLoadEvent::Started)` hook, never by reading
/// `webview.url()` directly, which `.unwrap()`s a nil `WKWebView.URL` on a
/// mid-navigation panel and can CRASH the app (see
/// `plugins/runtime/browser.rs`).
///
/// Returns the host-derived plugin id, or `None` if the calling webview has
/// no derivable identity (moss's own app UI, or a browser-panel page nobody
/// recorded an owner for) — `None` means the shared social-data exception
/// must never be granted, regardless of what `claimed_plugin_name` says. A
/// claim that does not match a derived identity — or that has nothing to
/// verify it against — is refused outright rather than silently downgraded:
/// no legitimate caller has a reason to claim an identity the host cannot
/// confirm, so refusing costs nothing and a silent downgrade would hide the
/// attempt.
fn verify_caller_plugin_identity(
    webview: &tauri::Webview,
    claimed_plugin_name: Option<&str>,
) -> Result<Option<String>, String> {
    use tauri::Manager;

    let html_store: Option<crate::types::services::PluginHtmlStore> = webview
        .app_handle()
        .try_state::<crate::types::services::PluginHtmlStore>()
        .map(|s| s.inner().clone());

    verify_caller_plugin_identity_from(webview.label(), html_store.as_ref(), claimed_plugin_name)
}

/// [`verify_caller_plugin_identity`] with the caller's label and HTML store
/// passed in, so the refusal is testable without a live `tauri::Webview`.
fn verify_caller_plugin_identity_from(
    label: &str,
    html_store: Option<&crate::types::services::PluginHtmlStore>,
    claimed_plugin_name: Option<&str>,
) -> Result<Option<String>, String> {
    let host_derived = if label == super::commands::BROWSER_PANEL_LABEL {
        // committed_browser_panel_owner, NOT the eagerly-set
        // current_browser_page: it reports None for the entire window
        // between a navigation being issued and that exact navigation's
        // commit event, closing the race where a still-alive previous page
        // could claim a sibling's name and land before the new document
        // (and the identity it will actually own) has taken over.
        html_store.and_then(|store| store.committed_browser_panel_owner())
    } else {
        None
    };

    match (claimed_plugin_name, &host_derived) {
        (Some(claimed), Some(actual)) if claimed != actual => Err(format!(
            "plugin identity mismatch: this webview belongs to '{actual}', not '{claimed}'"
        )),
        (Some(claimed), None) => Err(format!(
            "'{claimed}' could not be verified for this caller"
        )),
        _ => Ok(host_derived),
    }
}

#[cfg(test)]
mod caller_identity_tests {
    use super::*;
    use crate::types::services::PluginHtmlStore;

    /// Plugin storage: moss's own UI may open any plugin's; a plugin's page
    /// only its own, and a webview with no committed owner none.
    #[test]
    fn plugin_storage_is_opened_only_by_its_owner_or_moss() {
        let store = PluginHtmlStore::new();
        let id = store.store("<html></html>".to_string(), Some("matters".to_string()));
        store.begin_browser_panel_navigation("moss-plugin://local/x", Some(id));
        store.commit_browser_panel_navigation("moss-plugin://local/x");
        let panel = super::super::commands::BROWSER_PANEL_LABEL;

        assert!(storage_caller_ok(crate::system::window_controller::PREVIEW_LABEL, Some(&store), "github").is_ok());
        assert!(storage_caller_ok(panel, Some(&store), "matters").is_ok());
        assert!(storage_caller_ok(panel, Some(&store), "github").is_err());
        assert!(storage_caller_ok(panel, None, "matters").is_err());
        for app_ui in [crate::startup::launcher::LAUNCHER_LABEL, super::super::commands::ACTION_PANEL_LABEL] {
            assert!(storage_caller_ok(app_ui, None, "github").is_ok(), "{app_ui}");
        }
    }

    /// Each storage command checks its caller before touching a file; the test
    /// above covers the check, this one that every command still calls it.
    #[test]
    fn every_plugin_storage_command_checks_its_caller() {
        let src = include_str!("plugin_config.rs");
        for (command, implementation) in [
            ("write_plugin_file", "write_plugin_file_impl"),
        ] {
            let body = &src[src.find(&format!("pub async fn {command}(")).expect(command)..];
            let check = body.find("require_plugin_caller(&webview, &plugin_name)?").unwrap_or(usize::MAX);
            let work = body.find(implementation).expect(implementation);
            assert!(check < work, "{command} must check its caller before {implementation}");
        }
    }

    /// A plugin's browser-panel page may not claim to be a different plugin
    /// — the mismatch is refused before any file access is attempted. Set up via
    /// begin+commit (not `set_current_browser_page`, which is teardown-only
    /// bookkeeping and does not back an authorization decision).
    #[test]
    fn a_browser_panel_page_cannot_claim_a_different_plugins_name() {
        let store = PluginHtmlStore::new();
        let id = store.store("<html></html>".to_string(), Some("matters".to_string()));
        store.begin_browser_panel_navigation("moss-plugin://local/x", Some(id));
        store.commit_browser_panel_navigation("moss-plugin://local/x");

        let err = verify_caller_plugin_identity_from(
            super::super::commands::BROWSER_PANEL_LABEL,
            Some(&store),
            Some("github"),
        )
        .expect_err("a claim that does not match the derived owner must be refused");
        assert!(err.contains("matters"), "{err}");
        assert!(err.contains("github"), "{err}");
    }

    /// The matching case is accepted, and the host-derived id — not the
    /// client's own claim — is what gets returned to the caller.
    #[test]
    fn a_browser_panel_page_matching_its_own_name_is_accepted() {
        let store = PluginHtmlStore::new();
        let id = store.store("<html></html>".to_string(), Some("matters".to_string()));
        store.begin_browser_panel_navigation("moss-plugin://local/x", Some(id));
        store.commit_browser_panel_navigation("moss-plugin://local/x");

        let verified = verify_caller_plugin_identity_from(
            super::super::commands::BROWSER_PANEL_LABEL,
            Some(&store),
            Some("matters"),
        )
        .unwrap();
        assert_eq!(verified, Some("matters".to_string()));
    }

    /// A claim during the in-flight window — after begin, before the
    /// matching commit event — is refused, whatever it names: this is the
    /// exact race the navigate-in-place fix closes (the old page's JS stays
    /// alive until the new document commits, so it must never be able to
    /// land a claim while the store already names the incoming page).
    #[test]
    fn a_claim_during_the_cleared_in_flight_window_is_refused() {
        let store = PluginHtmlStore::new();
        let id = store.store("<html></html>".to_string(), Some("matters".to_string()));
        store.begin_browser_panel_navigation("moss-plugin://local/x", Some(id));
        // No commit yet — the window a still-alive previous page could
        // exploit.

        let err = verify_caller_plugin_identity_from(
            super::super::commands::BROWSER_PANEL_LABEL,
            Some(&store),
            Some("matters"),
        )
        .expect_err("a claim before the commit event must be refused, even naming the RIGHT plugin");
        assert!(err.contains("matters"), "{err}");
    }

    /// A claim with nothing host-derived to verify it against is refused
    /// outright, not silently downgraded: no legitimate caller has a reason
    /// to claim an identity the host cannot confirm, whether it is moss's
    /// own app UI or a browser-panel page showing an unowned page.
    #[test]
    fn a_claim_with_no_derivable_identity_is_refused() {
        for label in ["action-panel", "main", "moss-plugin-window"] {
            let err = verify_caller_plugin_identity_from(label, None, Some("matters"))
                .expect_err("an unverifiable claim must be refused");
            assert!(err.contains("matters"), "{err}");
        }

        let store = PluginHtmlStore::new();
        let id = store.store("<html></html>".to_string(), None); // webview-originated: no owner
        store.begin_browser_panel_navigation("moss-plugin://local/x", Some(id));
        store.commit_browser_panel_navigation("moss-plugin://local/x");
        let err = verify_caller_plugin_identity_from(
            super::super::commands::BROWSER_PANEL_LABEL,
            Some(&store),
            Some("matters"),
        )
        .expect_err("an unowned browser-panel page cannot back a claim either");
        assert!(err.contains("matters"), "{err}");
    }

    /// A caller that makes no claim at all is fine wherever it comes from —
    /// it simply never reaches the shared social-data door.
    #[test]
    fn no_claim_at_all_is_always_accepted_with_no_identity() {
        assert_eq!(
            verify_caller_plugin_identity_from("action-panel", None, None).unwrap(),
            None
        );
        assert_eq!(
            verify_caller_plugin_identity_from(
                super::super::commands::BROWSER_PANEL_LABEL,
                None,
                None
            )
            .unwrap(),
            None
        );
    }
}


#[tauri::command]
#[specta::specta]
pub async fn read_site_file(
    state: State<'_, AppState>,
    relative_path: String,
) -> Result<String, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    read_site_file_impl(&project_path, &relative_path).await
}

// ============================================================================
// File Discovery Commands
// ============================================================================


#[tauri::command]
#[specta::specta]
pub async fn list_project_files(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    list_project_files_impl(&project_path).await
}

/// List all files in the active generation (`.moss/build.nosync/current/`) with their sizes.
///
/// Returns an empty list if the current generation doesn't exist yet.
#[tauri::command]
#[specta::specta]
pub async fn list_site_files_with_sizes(
    state: State<'_, AppState>,
) -> Result<Vec<SiteFileInfo>, String> {
    let project_path = state.require_project_path()?;
    Ok(list_site_files_with_sizes_impl(&project_path))
}

#[tauri::command]
#[specta::specta]
pub async fn list_project_tree(state: State<'_, AppState>) -> Result<Vec<ProjectFileEntry>, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    list_project_tree_impl(&project_path).await
}

// ============================================================================
// Channel install / uninstall (builtin channels only)
// ============================================================================
//
// Installed channels are stored as
// `[channels.<id>]` tables in .moss/config.toml. Per-page toggle is NOT here —
// it never writes to disk.
//
// These commands cover BUILTIN channels only (email, matters, ...). Plugin
// channels have a separate install path (`install_plugin`) that also fetches
// plugin files. We reject unknown ids here so the UI can't accidentally
// "install" a plugin channel through this path.

use crate::infra::config_migrations;

fn is_builtin(channel_id: &str) -> bool {
    super::registry::get_builtin_channel_ids().contains(&channel_id)
}

async fn write_channels_change<Fut>(
    project_path: &str,
    mutate: impl FnOnce(&mut toml::value::Table),
    post_action: Fut,
) -> Result<(), String>
where
    Fut: std::future::Future<Output = Result<(), String>>,
{
    edit_channels(project_path, |root| {
        let channels_table = crate::domain::config::subtable(root, "channels")?;
        mutate(channels_table);
        // Drop [channels] if it became empty.
        if channels_table.is_empty() {
            root.remove("channels");
        }
        Ok(())
    })?;

    post_action.await
}

fn edit_channels(project_path: &str, change: impl FnOnce(&mut toml::Table) -> Result<(), String>) -> Result<(), String> {
    // Installing a channel is the author's edit, so this is where a pending
    // shape migration is saved, before the edit below reads the file.
    config_migrations::persist_migration(project_path)?;

    crate::domain::config::edit_config(Path::new(project_path), |root| {
        // Only a config created from absent lands here without a version.
        if !root.contains_key("schema_version") {
            let stamp = config_migrations::stamp_for_save(0, root);
            root.insert("schema_version".to_string(), toml::Value::Integer(stamp as i64));
        }

        change(root)
    })
}

pub async fn install_builtin_channel_impl<Fut>(
    project_path: &str,
    channel_id: &str,
    post_action: Fut,
) -> Result<(), String>
where
    Fut: std::future::Future<Output = Result<(), String>>,
{
    if !is_builtin(channel_id) {
        return Err(format!(
            "'{}' is not a builtin channel. Plugin channels install via install_plugin.",
            channel_id
        ));
    }
    // Mark the deliberate user action in the timeline: this writes config.toml
    // (which wakes the file watcher) and runs the post_action (enhance hooks +
    // optimistic refresh-preview). Pairs with the [subscribe] footer-emission
    // log so Send-Logs shows the full enable → emit → refresh sequence.
    log::info!(
        "[channel] installing builtin channel '{}' → adding [channels.{}] to config.toml; \
         running enhance hooks + refresh preview",
        channel_id, channel_id
    );
    add_channel_table(project_path, channel_id, post_action).await
}

/// Called once at the end of a signed-in import. A retry must never undo an uninstall.
pub(crate) async fn install_imported_email_channel_impl(
    project_path: &str,
    post_action: impl std::future::Future<Output = Result<(), String>>,
) -> Result<bool, String> {
    let path = Path::new(project_path).join(".moss/config.toml");
    if let Some(text) = crate::domain::config::read_managed_toml(&path)? {
        let cfg = moss_build::config::ConfigFile::parse(&text)?;
        if cfg.hosted_email_channel()? { return Ok(false); }
    }
    edit_channels(project_path, |root| {
        if moss_build::config::hosted_email_channel(root)? {
            return Err("The newsletter settings changed during import.".into());
        }
        let channels = crate::domain::config::subtable(root, "channels")?;
        crate::domain::config::subtable(channels, "email")?.insert("default_footer".into(), false.into());
        Ok(())
    })?;
    post_action.await?;
    Ok(true)
}

async fn add_channel_table<Fut>(project_path: &str, channel_id: &str, post_action: Fut) -> Result<(), String>
where
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let id = channel_id.to_string();
    write_channels_change(
        project_path,
        move |channels| {
            channels.entry(id).or_insert_with(|| toml::Value::Table(toml::Table::new()));
        },
        post_action,
    )
    .await
}

/// Every installed plugin's contributions are present in the folder's config:
/// a plugin that contributes a channel has its `[channels.<id>]`, which is what
/// the copy engine reads. Run when a
/// folder opens and after an install. Add-only: an existing table and its values
/// are left as they are, and a folder with nothing missing is not written.
pub async fn heal_plugin_contributions(project_path: &str) -> Result<(), String> {
    let plugins = moss_build::moss_paths::MossPaths::new(Path::new(project_path)).plugins_dir();
    let Ok(entries) = std::fs::read_dir(&plugins) else { return Ok(()) };
    let installed = super::discovery::get_channels_config(project_path)?;
    let mut missing: Vec<String> = entries
        .flatten()
        .filter_map(|e| super::bundled::read_installed_manifest(&e.path()))
        .filter(|m| m.contributes.as_ref().is_some_and(|c| c.channel.is_some()))
        .map(|m| m.name)
        .filter(|id| !installed.is_installed(id))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    missing.sort();
    log::info!("[channel] installed plugin channels without a table: {missing:?} → adding them to config.toml");
    write_channels_change(
        project_path,
        move |channels| {
            for id in missing {
                channels.entry(id).or_insert_with(|| toml::Value::Table(toml::value::Table::new()));
            }
        },
        async { Ok(()) },
    )
    .await
}

/// An uninstalled plugin leaves no `[channels.<id>]` behind; a config without one is not rewritten.
pub(super) async fn remove_plugin_channel_table(project_path: &str, plugin_id: &str) -> Result<(), String> {
    if !super::discovery::get_channels_config(project_path)?.is_installed(plugin_id) {
        return Ok(());
    }
    let id = plugin_id.to_string();
    write_channels_change(project_path, move |channels| { channels.remove(&id); }, async { Ok(()) }).await
}

pub async fn uninstall_builtin_channel_impl<Fut>(
    project_path: &str,
    channel_id: &str,
    post_action: Fut,
) -> Result<(), String>
where
    Fut: std::future::Future<Output = Result<(), String>>,
{
    if !is_builtin(channel_id) {
        return Err(format!(
            "'{}' is not a builtin channel. Plugin channels uninstall via uninstall_plugin.",
            channel_id
        ));
    }
    log::info!(
        "[channel] uninstalling builtin channel '{}' → removing [channels.{}] from config.toml",
        channel_id, channel_id
    );
    remove_plugin_channel_table(project_path, channel_id).await?;
    post_action.await
}

/// Install a builtin channel (e.g., email). Writes `[channels.<id>]` to
/// `.moss/config.toml`, then runs enhance hooks + refreshes the preview so
/// channel-specific slots (e.g., the email subscribe form) render.
#[tauri::command]
#[specta::specta]
pub async fn install_builtin_channel(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    channel_id: String,
) -> Result<(), String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;
    let app_for_post = app.clone();
    let project_for_post = project_path.clone();

    install_builtin_channel_impl(&project_path, &channel_id, async move {
        super::plugin_install::rebuild_after_config_write(&app_for_post, &project_for_post).await
    })
    .await
}

/// Uninstall a builtin channel. Removes the `[channels.<id>]` table, then
/// re-runs enhance hooks + refreshes the preview so channel-specific slots
/// disappear.
#[tauri::command]
#[specta::specta]
pub async fn uninstall_builtin_channel(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    channel_id: String,
) -> Result<(), String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;
    let app_for_post = app.clone();
    let project_for_post = project_path.clone();

    uninstall_builtin_channel_impl(&project_path, &channel_id, async move {
        super::plugin_install::rebuild_after_config_write(&app_for_post, &project_for_post).await
    })
    .await
}

/// Check if a builtin channel is currently installed.
#[tauri::command]
#[specta::specta]
pub fn is_builtin_channel_installed(
    state: State<'_, AppState>,
    channel_id: String,
) -> Result<bool, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let channels = super::discovery::get_channels_config(&project_path)?;
    Ok(channels.is_installed(&channel_id))
}

#[cfg(test)]
#[path = "plugin_config_tests.rs"]
mod tests;

#[cfg(test)]
mod install_tests {
    use super::*;
    use tempfile::TempDir;

    fn project(dir: &TempDir) -> String {
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        dir.path().to_string_lossy().to_string()
    }

    async fn noop() -> Result<(), String> {
        Ok(())
    }

    #[tokio::test]
    async fn imported_channel_is_installed_once_without_a_public_form() {
        let dir = TempDir::new().unwrap();
        let site = project(&dir);
        assert!(install_imported_email_channel_impl(&site, noop()).await.unwrap());
        let installed = super::super::discovery::get_channels_config(&site).unwrap();
        assert!(installed.is_installed("email"));
        assert!(!installed.email_footer());
        let html = crate::email::commands::email_preview_render(
            site.clone(), "post.md".into(), "Hello".into(), String::new(), "Spring letter".into(),
            "https://example.test".into(), "Garden".into(), String::new(),
        ).await.unwrap();
        assert!(html.contains("Spring letter"));
        assert!(!dir.path().join(".moss/data/email/outbox.jsonl").exists());
        let before = config(&dir);
        assert!(!install_imported_email_channel_impl(&site, async { panic!("duplicate rebuild") }).await.unwrap());
        assert_eq!(config(&dir), before);
        uninstall_builtin_channel_impl(&site, "email", noop()).await.unwrap();
        assert!(!has_table(&site, "email"));
        install_builtin_channel_impl(&site, "email", noop()).await.unwrap();
        assert!(super::super::discovery::get_channels_config(&site).unwrap().email_footer());
    }

    #[tokio::test]
    async fn imported_channel_preserves_existing_settings_and_refuses_other_providers() {
        for (setting, conflict) in [("default_footer = true", false), ("provider = \"other\"", true)] {
            let dir = TempDir::new().unwrap();
            let site = project(&dir);
            let original = format!("# keep this\n[channels.email]\n{setting}\n");
            std::fs::write(dir.path().join(".moss/config.toml"), &original).unwrap();
            let result = install_imported_email_channel_impl(&site, async { panic!("unexpected rebuild") }).await;
            if conflict { assert!(result.is_err()); } else { assert!(!result.unwrap()); }
            assert_eq!(config(&dir).unwrap(), original);
        }
    }

    /// The write creates `.moss/` itself (`infra::atomic_write` makes the
    /// parent), so installing into a folder that has never been opened works.
    #[tokio::test]
    async fn install_builtin_channel_creates_the_moss_dir() {
        let dir = TempDir::new().unwrap();
        let project_path = dir.path().to_string_lossy().to_string();

        install_builtin_channel_impl(&project_path, "email", noop()).await.unwrap();

        let content = std::fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap();
        assert!(content.contains("[channels.email]"), "content = {}", content);
    }

    #[tokio::test]
    async fn install_builtin_channel_adds_table() {
        let dir = TempDir::new().unwrap();
        let project_path = project(&dir);

        install_builtin_channel_impl(&project_path, "email", noop()).await.unwrap();

        let content = std::fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap();
        assert!(content.contains("[channels.email]"), "content = {}", content);
        assert!(content.contains("schema_version"), "content = {}", content);
    }

    #[tokio::test]
    async fn install_builtin_channel_is_idempotent() {
        let dir = TempDir::new().unwrap();
        let project_path = project(&dir);

        install_builtin_channel_impl(&project_path, "email", noop()).await.unwrap();
        install_builtin_channel_impl(&project_path, "email", noop()).await.unwrap();

        let content = std::fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap();
        let occurrences = content.matches("[channels.email]").count();
        assert_eq!(occurrences, 1);
    }

    #[tokio::test]
    async fn uninstall_builtin_channel_removes_table() {
        let dir = TempDir::new().unwrap();
        let project_path = project(&dir);
        std::fs::write(
            dir.path().join(".moss/config.toml"),
            format!(
                "schema_version = {}\n\n[channels.email]\n",
                crate::infra::config_migrations::CURRENT_VERSION
            ),
        )
        .unwrap();

        uninstall_builtin_channel_impl(&project_path, "email", noop()).await.unwrap();

        let content = std::fs::read_to_string(dir.path().join(".moss/config.toml")).unwrap();
        assert!(!content.contains("[channels.email]"), "content = {}", content);
    }

    fn installed_plugin(dir: &TempDir, id: &str, contributes: &str) {
        let plugin = dir.path().join(".moss/plugins").join(id);
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(
            plugin.join("manifest.json"),
            format!(r#"{{"name":"{id}","version":"0.1.0","display_name":"{id}","entry":"main.bundle.js","global_name":"P","contributes":{contributes}}}"#),
        )
        .unwrap();
    }

    const CHANNEL: &str = r#"{"channel":{"display_name":"Matters","syndication":{"forms":["short"],"max_chars":300}}}"#;

    fn config(dir: &TempDir) -> Option<String> {
        std::fs::read_to_string(dir.path().join(".moss/config.toml")).ok()
    }

    fn has_table(project_path: &str, id: &str) -> bool {
        super::super::discovery::get_channels_config(project_path).unwrap().is_installed(id)
    }

    #[tokio::test]
    async fn a_folder_with_a_channel_plugin_and_no_table_gets_one_and_a_second_run_changes_nothing() {
        let dir = TempDir::new().unwrap();
        let project_path = project(&dir);
        std::fs::write(dir.path().join(".moss/config.toml"), "# my site\ntitle = \"Notes\"\n").unwrap();
        installed_plugin(&dir, "matters", CHANNEL);

        heal_plugin_contributions(&project_path).await.unwrap();
        assert!(has_table(&project_path, "matters"));
        let once = config(&dir).unwrap();
        assert!(once.contains("# my site") && once.contains("title = \"Notes\""), "once = {once}");

        heal_plugin_contributions(&project_path).await.unwrap();
        assert_eq!(config(&dir).unwrap(), once);
    }

    #[tokio::test]
    async fn a_table_the_person_already_has_keeps_every_value_exactly() {
        let dir = TempDir::new().unwrap();
        let project_path = project(&dir);
        let mine = format!(
            "schema_version = {}\n\n[channels.matters]\nauthor = \"ana\" # her account\n",
            crate::infra::config_migrations::CURRENT_VERSION
        );
        std::fs::write(dir.path().join(".moss/config.toml"), &mine).unwrap();
        installed_plugin(&dir, "matters", CHANNEL);

        heal_plugin_contributions(&project_path).await.unwrap();
        assert_eq!(config(&dir).unwrap(), mine);
    }

    #[tokio::test]
    async fn a_plugin_that_is_no_channel_leaves_the_config_alone() {
        let dir = TempDir::new().unwrap();
        let project_path = project(&dir);
        installed_plugin(&dir, "localdir", r#"{"deploy_target":{}}"#);

        heal_plugin_contributions(&project_path).await.unwrap();
        remove_plugin_channel_table(&project_path, "localdir").await.unwrap();
        assert_eq!(config(&dir), None);
    }

    #[tokio::test]
    async fn an_uninstalled_channel_plugin_leaves_no_table() {
        let dir = TempDir::new().unwrap();
        let project_path = project(&dir);
        installed_plugin(&dir, "matters", CHANNEL);
        heal_plugin_contributions(&project_path).await.unwrap();

        remove_plugin_channel_table(&project_path, "matters").await.unwrap();
        assert!(!has_table(&project_path, "matters"));
    }

    #[tokio::test]
    async fn install_rejects_unknown_channel_id() {
        let dir = TempDir::new().unwrap();
        let project_path = project(&dir);

        let err = install_builtin_channel_impl(&project_path, "not-a-real-channel", noop())
            .await
            .unwrap_err();
        assert!(
            err.contains("not a builtin channel") || err.contains("not-a-real-channel"),
            "err = {}",
            err
        );

        // Config file should not have been created.
        assert!(!dir.path().join(".moss/config.toml").exists());
    }

    /// The merge touches only the submitted keys, creates the file when there
    /// is none, and a JSON null clears its key.
    #[test]
    fn merging_setting_values_preserves_what_was_not_submitted() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path().to_str().unwrap();
        let config = tmp.path().join(".moss/plugins/ipfs/config.toml");

        merge_plugin_config_values(
            project,
            "ipfs",
            &[("provider".to_string(), serde_json::json!("pinata"))].into(),
        )
        .unwrap();
        std::fs::write(
            &config,
            format!("{}gateway = \"https://gw.example\"\n", std::fs::read_to_string(&config).unwrap()),
        )
        .unwrap();

        merge_plugin_config_values(
            project,
            "ipfs",
            &[
                ("provider".to_string(), serde_json::json!("local")),
                ("gateway".to_string(), serde_json::Value::Null),
            ]
            .into(),
        )
        .unwrap();

        let table: toml::value::Table =
            toml::from_str(&std::fs::read_to_string(&config).unwrap()).unwrap();
        assert_eq!(table["provider"].as_str(), Some("local"));
        assert!(!table.contains_key("gateway"), "a null submit clears the key");
    }

    /// A plugin's config.toml is a file the user may open and edit. Saving one
    /// setting from the settings form must not re-emit the whole document, or a
    /// comment or a chosen spacing would not survive the next save.
    #[test]
    fn merging_setting_values_keeps_the_users_comments_and_spacing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path().to_str().unwrap();
        let config = tmp.path().join(".moss/plugins/ipfs/config.toml");
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        let original = "# the pinning service, ask before changing\nprovider   =   \"pinata\"\ngateway = \"https://gw.example\"\n";
        std::fs::write(&config, original).unwrap();

        merge_plugin_config_values(
            project,
            "ipfs",
            &[("gateway".to_string(), serde_json::json!("https://gw2.example"))].into(),
        )
        .unwrap();

        let after = std::fs::read_to_string(&config).unwrap();
        assert!(after.contains("# the pinning service"), "comment lost:\n{after}");
        assert!(after.contains("provider   =   \"pinata\""), "spacing lost:\n{after}");
        assert!(after.contains("https://gw2.example"), "got:\n{after}");

        // And a save that changes nothing performs no write at all. Equal
        // bytes would not prove that — the writer renders the original back
        // exactly — so this checks the inode, which a rename always replaces.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let before = std::fs::metadata(&config).unwrap().ino();
            merge_plugin_config_values(
                project,
                "ipfs",
                &[("gateway".to_string(), serde_json::json!("https://gw2.example"))].into(),
            )
            .unwrap();
            assert_eq!(
                std::fs::metadata(&config).unwrap().ino(),
                before,
                "an unchanged save must not replace the file"
            );
            assert_eq!(std::fs::read_to_string(&config).unwrap(), after);
        }
    }
}
