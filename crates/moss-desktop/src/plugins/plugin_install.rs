//! Plugin installation, uninstallation, and lifecycle commands
//!
//! Provides Tauri commands for:
//! - Installing and uninstalling plugins
//! - Running process and enhance hooks
//! - Plugin discovery and re-discovery helpers


use std::collections::HashMap;
use tauri::State;

use crate::state::AppState;
use crate::log_report::perf::{Hook, Kind, Outcome};
use super::commands::{close_action_panel, PluginInfo};
use super::types::Capability;

mod refused;
mod sign_in_failure;
pub mod carried;
pub use sign_in_failure::SignInFailure;
use sign_in_failure::SignInError;
pub use carried::{folder_trust, FolderTrust};

// ============================================================================
// Plugin Install / Uninstall Commands
// ============================================================================

/// Get all syndicator plugins for the current project
///
/// This is a lightweight discovery operation that only reads plugin manifests.
/// It does NOT initialize plugins (which would block and create windows).
///
/// # Arguments
/// * `project_path` - Absolute path to the project directory
///
/// # Returns
/// * `Ok(Vec<PluginInfo>)` - List of discovered syndicator plugins
/// * `Err(String)` - Error message if plugin discovery fails
#[tauri::command]
#[specta::specta]
pub async fn get_syndicator_plugins(
    _app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<PluginInfo>, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();

    let mut syndicators: Vec<PluginInfo> = Vec::new();

    // Include active built-in channels by checking channels config directly
    // (avoids the full plugin scan that get_available_channels_with_status does)
    if let Ok(channels_config) = super::discovery::get_channels_config(&project_path) {
        for builtin in super::registry::get_builtin_channel_ids() {
            if channels_config.is_installed(builtin) {
                syndicators.push(PluginInfo {
                    name: builtin.to_string(),
                    version: "builtin".to_string(),
                    description: None,
                    icon_path: None, // Built-in icons loaded via get_channel_icon
                    domain: None,
                    login_capable: false,
                    refusal: None,
                    display_name: None,
                });
            }
        }
    }

    // Discover plugin syndicators (lightweight - just reads manifests)
    let plugins = super::bundled::discover_plugins(&project_path)
        .map_err(|e| format!("Failed to discover plugins: {}", e))?;

    let builtin_ids = super::registry::get_builtin_channel_ids();

    // Filter plugins by Syndicate capability, skipping any that shadow a built-in channel
    for plugin in plugins.iter().filter(|p| {
        p.manifest.has_capability(&Capability::Syndicate)
            && !builtin_ids.contains(&p.manifest.name.as_str())
    }) {
        syndicators.push(PluginInfo::from_manifest(&plugin.manifest, &plugin.path));
    }

    syndicators.extend(refused::listed_for_display(&project_path, &syndicators));

    Ok(syndicators)
}

/// Get available plugins from the registry
///
/// Get all available channels (built-in + plugins) with status
///
/// Returns a unified list of publication channels. Built-in channels (email)
/// and plugin channels (Matters, etc.) appear in the same list. The frontend
/// renders them identically.
///
/// # Returns
/// * `Ok(Vec<AvailablePlugin>)` - Unified list of channels with installed status
/// * `Err(String)` - Error message if something fails
#[tauri::command]
#[specta::specta]
pub async fn get_available_channels(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<super::registry::AvailablePlugin>, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    // Opening the catalog re-checks the registry, off-thread and at most one
    // at a time: this list is built from what is cached right now and the next
    // open shows the result, so the kill list does not wait for a restart and
    // the catalog does not wait for the network. One exception, once a run: an
    // index cached before entries named their kinds would sort every plugin
    // moss does not ship out of the channels, so that one is fetched first,
    // and the list waits for it.
    if crate::infra::app_config::registry_refresh_allowed(&app.config().identifier) {
        use crate::plugins::install::registry_client::enforce;
        let fetched = tokio::task::spawn_blocking(enforce::refresh_once_if_index_names_no_kinds)
            .await
            .unwrap_or(false);
        if !fetched {
            enforce::refresh_in_background();
        }
    }
    Ok(super::registry::get_available_channels_with_status(
        &project_path,
        preview_features_on(app),
    ))
}

/// Preview channels are unfinished work that still ships in the binary; this
/// app's own Preview features switch decides whether the catalog shows them
/// and whether an install of one is allowed, so a row shown is never refused.
fn preview_features_on(app: tauri::AppHandle) -> bool {
    crate::infra::app_config::get_app_config(app)
        .is_ok_and(|c| c.preview_features())
}

/// Get icon SVG for a channel (built-in or plugin)
///
/// The ONE icon path for every channel surface (control-panel pill and
/// catalog both call it — no source branching in the frontend). Resolution
/// order lives in registry::resolve_channel_icon, precedence-tested there.
///
/// Async so the installed-dir reads run on the runtime threadpool — a sync
/// command executes on the AppKit main thread, and a dataless iCloud file
/// would beachball the whole app for the materialization wait.
#[tauri::command]
#[specta::specta]
pub async fn get_channel_icon(
    state: State<'_, AppState>,
    channel_id: String,
) -> Result<String, String> {
    let project_path = state
        .require_project_path()
        .ok()
        .map(|p| p.to_string_lossy().to_string());
    super::registry::resolve_channel_icon(project_path.as_deref(), &channel_id)
        .ok_or_else(|| format!("Icon not found for channel '{}'", channel_id))
}

/// Install a plugin into the open project's `.moss/plugins/`, from the binary
/// or from the registry — `registry::install_plugin_allowing` decides which.
#[tauri::command]
#[specta::specta]
pub async fn install_plugin(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
) -> Result<(), String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;
    // Off the async runtime: a bundled install is a file copy, but a registry
    // install is a blocking download that retries for minutes, and holding a
    // tokio worker that long is how the rest of the app stops answering.
    let (id, path, preview_on) = (plugin_id.clone(), project_path.clone(), preview_features_on(app.clone()));
    tokio::task::spawn_blocking(move || super::registry::install_plugin_allowing(&id, &path, preview_on, None))
        .await
        .map_err(|e| format!("install did not finish: {e}"))??;
    carried::trust_on_first_install(&project_path, &plugin_id);
    super::plugin_config::heal_plugin_contributions(&project_path).await?;

    let host = crate::build_shell::watch::RebuildHost::resolve(Some(app), project_path.clone());
    activate(&host, &project_path, &plugin_id).await;
    Ok(())
}

/// Record the person's answer for the open folder, then re-discover plugins
/// and rebuild, so its plugins start or stop at once. The answer lives in app
/// data, never in the folder, so a folder shared onward carries none.
///
/// No process hook: trusting a folder is not asking a plugin to sign in.
#[tauri::command]
#[specta::specta]
pub async fn set_folder_trust(app: tauri::AppHandle, state: State<'_, AppState>, trusted: bool) -> Result<(), String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;
    super::install::registry_client::enforce::set_folder_trust(std::path::Path::new(&project_path), trusted)?;
    restart_plugins(Some(app), project_path).await;
    Ok(())
}

/// Re-discover the folder's plugins and rebuild, so the preview shows the site
/// with the plugins it now has. A change under `.moss/plugins` is invisible to
/// the watcher, which has no rule for that folder.
pub(crate) async fn restart_plugins(app: Option<tauri::AppHandle>, project_path: String) {
    if let Some(app) = &app {
        rediscover_plugins_for_project(app, &project_path);
    }
    let host = crate::build_shell::watch::RebuildHost::resolve(app, project_path);
    crate::build_shell::watch::trigger_rebuild_with_lock(&host, None, &[], crate::build::BuildTrigger::Full, crate::build::BuildReason::Plugins).await;
}

/// What happens once a plugin is installed: the manager re-discovers, and a
/// `process` plugin gets its hook — for matters, that is the login flow the
/// user just asked for.
///
/// Then the site is rebuilt: nothing in the folder changed that the watcher
/// would see (an install writes under
/// `.moss/plugins`, which it has no rule for), so without this the preview
/// keeps showing the site built without the plugin. A headless host has no
/// manager to re-discover into and no window for a hook.
pub(crate) async fn activate(host: &crate::build_shell::watch::RebuildHost, project_path: &str, plugin_id: &str) {
    if let Some(app) = host.app() {
        start_plugin(app, project_path, plugin_id);
    }
    crate::build_shell::watch::trigger_rebuild_with_lock(host, None, &[], crate::build::BuildTrigger::Full, crate::build::BuildReason::Plugins).await;
}

fn start_plugin(app: &tauri::AppHandle, project_path: &str, plugin_id: &str) {
    // Re-discover plugins in the existing manager (preserves runtime window)
    rediscover_plugins_for_project(app, project_path);

    // The installed manifest, not the bundled one: a plugin that came from the
    // registry has no bundled copy to ask, and asking would silently skip its
    // process hook.
    let dir = super::plugin_dir(project_path, plugin_id);
    if let Some(manifest) = super::bundled::read_installed_manifest(&dir) {
        if manifest.capabilities.iter().any(|c| c == &super::types::Capability::Process) {
            let app_clone = app.clone();
            let path_clone = project_path.to_string();
            let id_clone = plugin_id.to_string();
            tokio::spawn(async move {
                if let Err(e) = run_plugin_process_hook(&app_clone, &path_clone, &id_clone).await {
                    log::error!(target: "plugin", "Failed to run process hook for '{}': {}", id_clone, e);
                }
            });
        }
    }
}

/// Take the newer version the catalog offers for an installed plugin.
///
/// Separate from `install_plugin` because the intent is different and must be
/// stated: that one returns `Ok` for a plugin already on disk, and making it
/// silently take an update instead would put an automatic update behind every
/// caller that ever installs. Returns the version now installed, which the
/// caller shows rather than re-deriving from a catalog it would have to
/// refetch.
///
/// No process hook afterwards. That hook exists to start a login the user just
/// asked for by connecting the plugin; a plugin being updated is already
/// connected, and re-running it would reopen that flow over their work.
#[tauri::command]
#[specta::specta]
pub async fn update_plugin(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
) -> Result<String, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;
    let (id, path) = (plugin_id.clone(), project_path.clone());
    // Off the async runtime for the same reason the install is: this is a
    // download that can retry for minutes.
    let version = tokio::task::spawn_blocking(move || super::registry::update_plugin(&id, &path))
        .await
        .map_err(|e| format!("update did not finish: {e}"))??;

    restart_plugins(Some(app), project_path).await;
    Ok(version)
}

/// Run a single plugin's process hook as the person's own act, after an
/// install. Unlike a hook a build starts, it may write the folder;
/// `OnboardingFlow` routes its tasks to the breadcrumb hairline.
async fn run_plugin_process_hook(
    app: &tauri::AppHandle,
    project_path: &str,
    plugin_id: &str,
) -> Result<(), String> {
    let _owner = crate::preview::takeover::local_guard(app, std::path::Path::new(project_path))
        .ok_or_else(|| crate::preview::takeover::RuntimeAction::Plugins.message().to_string())?;
    use tauri::Manager;

    let manager = super::tauri_app_host::managers(app).get_or_create(project_path)?;
    let context = super::types::ProcessContext::new(
        project_path.to_string(),
        super::types::ProjectInfo {
            total_files: 0,
            homepage_file: None,
            folder_name: crate::vault::paths::VaultRoot::resolve(project_path).name_opt().map(str::to_string),
            site_name: None,
            lang: "en".into(),
        },
        super::types::TriggerContext::OnboardingFlow,
    );

    // Execute process hook for just this plugin
    manager.execute_process_for_plugin(plugin_id, &context).await
}

/// Remove a plugin from the open project, and from the hooks that named it.
#[tauri::command]
#[specta::specta]
pub async fn uninstall_plugin(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
) -> Result<(), String> {
    log::info!(target: "plugin", "uninstall_plugin: plugin={plugin_id}");
    let outcome = async {
        let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;

        // 1. Close action panel webview if open (process hook may have opened it)
        let _ = close_action_panel(app.clone()).await;

        // 2. Remove plugin files and config
        super::registry::uninstall_plugin(&plugin_id, &project_path)?;
        super::plugin_config::remove_plugin_channel_table(&project_path, &plugin_id).await?;

        // 3. Drop it from the list and from the preview
        restart_plugins(Some(app.clone()), project_path).await;

        Ok(())
    }.await;
    match &outcome {
        Ok(_) => log::info!(target: "plugin", "uninstall_plugin ok: plugin={plugin_id}"),
        Err(e) => log::warn!(target: "plugin", "uninstall_plugin failed: plugin={plugin_id}: {e}"),
    }
    outcome
}

/// Refresh slot content and trigger a rebuild
///
/// Invalidates the slot cache and triggers a recompile so plugin slot content
/// is re-collected. Called after plugin config changes (e.g., saving an API key)
/// so effects appear immediately.
/// Pure async implementation of `refresh_slot_content`, without State extraction.
/// Used by channel install/uninstall commands and the Tauri command.
///
/// The work is a `PluginMode::SlotsOnly` rebuild of moss's own native slots
/// (comments, subscribe form, analytics).
pub async fn refresh_slot_content_impl(
    app: &tauri::AppHandle,
    project_path: &str,
) -> Result<(), String> {
    let _owner = crate::preview::takeover::local_guard(app, std::path::Path::new(project_path))
        .ok_or("Stop moss in the terminal to activate plugins.")?;
    let moss_paths = moss_build::moss_paths::MossPaths::new(std::path::Path::new(project_path));

    // Verify built output exists (current_ptr = active frozen generation).
    // A presence check only — safe under the seal's debounced materialize
    // (moss_build::build::seal_phase): ANY already-materialized
    // generation answers "has this folder ever been built" correctly, even
    // one that is several debounced edits behind the latest.
    let current_ptr = moss_paths.current_ptr();
    if current_ptr.symlink_metadata().is_err() {
        return Err("No built site found. Please build first.".to_string());
    }

    // Trigger a slots-only rebuild (output to staging; async seal task materializes gen_dir).
    let handle = crate::build::run_pipeline(crate::build::PipelineConfig {
        root: crate::vault::paths::VaultRoot::resolve(project_path),
        progress: crate::build::null_sink(),
        plugins: crate::build::PluginMode::SlotsOnly,
        watch: false,
        start_server: false,
        host: crate::events::host_ports(Some(app), project_path),
        trigger: crate::build::BuildTrigger::Full, reason: Some(crate::build::BuildReason::Plugins),
        // GUI plugin-install rebuild — runtime stays alive, async sync handles prewarm.
        exits_after_build: false,
        site_url_override: None,
        admission_epoch: None,
        server_port: None,
        live_port: crate::build_shell::live_port_resolver(Some(app), project_path),
        rename_pairs: Vec::new(),
    });
    handle.await.map_err(|e| format!("Slot refresh failed: {}", e))?;
    Ok(())
}

/// The rebuild half of `refresh_slot_content_impl`, for a caller that has just
/// written `.moss/config.toml` — and only if nobody else will do it.
///
/// A channel install writes config.toml and does not always run its own
/// slots-only rebuild: config.toml is watched (`watch::should_watch_moss_file`, so
/// that a hand edit or a CLI write recompiles), which means the write already
/// schedules a rebuild of its own ~`DEBOUNCE_MS` later. Two rebuilds per
/// install is not merely wasteful: with two of them in flight, "which one
/// finished the install" has no principled answer, so the tile's install ring
/// can seal on the first while the second is still changing the page.
///
/// One user action, one rebuild. When a watcher is subscribed, it owns the
/// rebuild — and it also pushes the preview refresh when the build lands, so
/// an optimistic `refresh-preview` emitted alongside would not just be
/// redundant but early: it would show the page as it was before the change.
/// When nothing is watching (a CLI write, or a folder with no live preview),
/// the writer is the only candidate and rebuilds itself.
///
/// The cache invalidation is NOT here — it belongs before the write, so that
/// whichever rebuild the write triggers already sees a cleared cache.
pub async fn rebuild_after_config_write(
    app: &tauri::AppHandle,
    project_path: &str,
) -> Result<(), String> {
    if crate::preview::takeover::local_guard(app, std::path::Path::new(project_path)).is_none() { return Ok(()); }
    use tauri::Manager;
    let watched = app
        .try_state::<crate::types::runtime::FileWatcherState>()
        .map(|w| w.is_watching(project_path))
        .unwrap_or(false);
    if watched {
        log::info!(
            "[channel] config.toml write is watched — the file watcher owns the rebuild \
             and the refresh; not scheduling a second one"
        );
        return Ok(());
    }
    refresh_slot_content_impl(app, project_path).await?;
    use tauri::Emitter;
    let _ = app.emit("refresh-preview", ());
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub async fn refresh_slot_content(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;
    refresh_slot_content_impl(&app, &project_path).await
}

// ============================================================================
// Internal Helpers
// ============================================================================

// ============================================================================
// Standalone Login Command
// ============================================================================

/// Invoke a plugin's `login` export on demand — NOT as part of a build.
///
/// Dispatches the named plugin's exported `login(context)` function via the
/// existing plugin-JS engine, using the plugin name `"matters"` and hook name
/// `"login"`. The `login` export creates its own PanelTask and
/// immediately calls `task.awaiting()`, so the Rust inactivity watchdog is
/// permanently suppressed for the life of the call. The user may take as long
/// as they need; login ends only on success or panel close.
///
/// `asked` answers the settings the sign-in row asks for: moss writes them to
/// the plugin's `config.toml` before `login` runs.
///
/// Cancellation: closing the browser-panel resolves `BrowserHandle.closed` inside
/// `waitForToken`, exiting the poll loop cleanly. No orphaned tasks.
#[tauri::command]
#[specta::specta]
pub async fn connect_account(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
    asked: HashMap<String, String>,
) -> Result<(), SignInFailure> {
    use SignInError::{Failed, Host};
    sign_in_account(app, state, &plugin_id, &asked).await.map_err(|raw| {
        let (Host(text) | Failed(text)) = &raw;
        log::warn!(target: "plugin", "[connect_account] {plugin_id} sign-in failed: {text}");
        raw.shown()
    })
}

async fn sign_in_account(app: tauri::AppHandle, state: State<'_, AppState>, plugin_id: &str, asked: &HashMap<String, String>) -> Result<(), SignInError> {
    let plugin_id = plugin_id.to_string();

    let started = std::time::Instant::now();
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;

    log::info!(
        target: "plugin",
        "[connect_account] invoked — plugin: {}, project: {}",
        plugin_id,
        project_path
    );

    let manager = super::tauri_app_host::managers(&app).get_or_create(&project_path)?;

    let context_json = settings_context(&project_path)?;
    let plugin = installed(&manager, &plugin_id)?;

    // Concurrent calls share one `login` run (the singleflight key is
    // `<plugin>::login`), so two clicks open one sign-in panel.
    let signed = manager.sign_in_asking(&plugin, &context_json, asked).await;
    crate::log_report::stream::plugin_action(&plugin_id, Hook::Login, crate::log_report::perf::login_outcome(&signed), started);
    let signed = signed?;
    if let moss_build::plugins::manager::accounts::LoginOutcome::Failed { message } = signed.outcome {
        return Err(SignInError::Failed(message));
    }

    Ok(())
}

/// The context of a hook the person started from Settings: its task routes to
/// the action panel. Only `folder_name` of the project is read by these hooks.
fn settings_context(project_path: &str) -> Result<String, String> {
    let context = super::types::ProcessContext::new(
        project_path.to_string(),
        super::types::ProjectInfo {
            total_files: 0,
            homepage_file: None,
            folder_name: crate::vault::paths::VaultRoot::resolve(project_path).name_opt().map(str::to_string),
            site_name: None,
            lang: "en".into(),
        },
        super::types::TriggerContext::SettingsManual,
    );
    serde_json::to_string(&context).map_err(|e| format!("Failed to serialize the hook context: {e}"))
}

fn installed(manager: &moss_build::plugins::manager::PluginManager, plugin_id: &str) -> Result<super::types::Plugin, String> {
    manager
        .plugins()
        .iter()
        .find(|p| p.manifest.name == plugin_id)
        .cloned()
        .ok_or_else(|| format!("Plugin '{plugin_id}' not found or not installed"))
}

/// The account row of a channel's settings: the folder's binding read against
/// this computer's session. It only reads, so it never asks for the runtime:
/// when this window does not hold it, the row is drawn from the binding alone.
#[tauri::command]
#[specta::specta]
pub async fn channel_account(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
) -> Result<moss_build::plugins::manager::accounts::AccountState, String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let Some(_local) = crate::preview::takeover::local_guard(&app, std::path::Path::new(&project_path)) else {
        return Ok(moss_build::plugins::manager::accounts::account_unread(&project_path, &plugin_id, None));
    };
    let manager = super::tauri_app_host::managers(&app).get_or_create(&project_path)?;
    Ok(manager.account_state(&plugin_id).await)
}

/// Sign this computer out of a channel's account and forget it in this folder.
/// The sign-in panel and its pop-ups close first, so no page holds the old
/// session while it is cleared; the platform's cookies go last, after the
/// plugin's `logout` has used them. A channel that declares no domain has no
/// cookies of its own. Every step runs; the error names each that failed.
#[tauri::command]
#[specta::specta]
pub async fn sign_out_account(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    plugin_id: String,
) -> Result<(), String> {
    let started = std::time::Instant::now();
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    let _owner = crate::preview::takeover::require_runtime(&app, std::path::Path::new(&project_path), crate::preview::takeover::RuntimeAction::Plugins).await?;
    let manager = super::tauri_app_host::managers(&app).get_or_create(&project_path)?;
    let plugin = installed(&manager, &plugin_id)?;
    log::info!(target: "plugin", "[sign_out_account] {plugin_id} started by the person");
    let secrets = moss_build::identity::secrets::SecretStore::require("sign_out_account")?;
    let context_json = settings_context(&project_path)?;
    let mut failed = Vec::new();
    if let Err(e) = super::runtime::browser::close_browser_panel(&app, None).await {
        failed.push(format!("the sign-in panel did not close: {e}"));
    }
    failed.extend(manager.sign_out(&plugin, &context_json, &secrets).await);
    if !plugin.manifest.declared_domains().is_empty() {
        if let Err(e) = super::cookie_store::clear_plugin_cookies(&app, &plugin_id, &project_path).await {
            failed.push(format!("the {plugin_id} session was not cleared: {e}"));
        }
    }
    let outcome = if failed.is_empty() { (Outcome::Ok, Kind::None) } else { (Outcome::Failed, Kind::Steps) };
    crate::log_report::stream::plugin_action(&plugin_id, Hook::Logout, outcome, started);
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// Re-discover plugins on disk and update the existing manager's plugin list.
///
/// Called after installing or uninstalling a plugin. The runtime window and
/// initialized JS instances are preserved — only the Rust-side plugin list
/// is refreshed and the enhance cache is cleared.
fn rediscover_plugins_for_project(app: &tauri::AppHandle, project_path: &str) {
    use tauri::Manager;

    if let Some(manager) = super::tauri_app_host::managers(app).get_existing(project_path) {
        manager.rediscover_plugins();
    }
}

// ============================================================================
// Login dismiss flag commands
// ============================================================================

/// Write `login_dismissed: true` into the plugin's per-folder config.json.
///
/// Called when a person closes a sign-in page (a left drag or Enter on the
/// divider, `closeBrowserPanel`) so that the auto-open-once
/// latch suppresses future auto-opens for this folder, even after rebuild.
/// The flag is per-folder because `config.json` lives inside the project's
/// `.moss/plugins/<plugin_id>/` directory.
///
/// The dismiss flag is distinct from "never logged in" (absence of
/// `boundUserName`): it signals deliberate user choice to defer login,
/// not just unconnected state. Clearing it (via `clear_login_dismissed`)
/// re-enables auto-open on the next folder preview.
///
/// Errors are logged but not propagated — a failed write is non-fatal;
/// the TS latch still prevents immediate re-open within the session.
#[tauri::command]
#[specta::specta]
pub fn set_login_dismissed(
    state: tauri::State<'_, crate::state::AppState>,
    plugin_id: String,
) -> Result<(), String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    merge_login_dismissed_flag(&project_path, &plugin_id, true)
}

/// Clear `login_dismissed` from the plugin's per-folder config.json.
///
/// Called by the "Connect to Matters" button in the plugin settings section
/// so that the next folder preview can auto-open login again (if the user
/// still has no valid session).
#[tauri::command]
#[specta::specta]
pub fn clear_login_dismissed(
    state: tauri::State<'_, crate::state::AppState>,
    plugin_id: String,
) -> Result<(), String> {
    let project_path = state.require_project_path()?.to_string_lossy().to_string();
    merge_login_dismissed_flag(&project_path, &plugin_id, false)
}

/// Read–merge–write the `login_dismissed` flag in the plugin's config.json.
///
/// Merges atomically: reads existing JSON (if any), sets/clears the flag,
/// writes back. Preserves all other fields. The config file path is
/// `<project>/.moss/plugins/<plugin_id>/config.json`.
pub(crate) fn merge_login_dismissed_flag(
    project_path: &str,
    plugin_id: &str,
    dismissed: bool,
) -> Result<(), String> {
    use serde_json::Value;

    let config_path = super::plugin_dir(project_path, plugin_id).join("config.json");

    // Read existing config (or start fresh).
    let mut config: serde_json::Map<String, Value> = if config_path.exists() {
        let raw = std::fs::read_to_string(&config_path)
            .map_err(|e| format!("Failed to read {}: {}", config_path.display(), e))?;
        match serde_json::from_str(&raw) {
            Ok(Value::Object(map)) => map,
            _ => serde_json::Map::new(),
        }
    } else {
        serde_json::Map::new()
    };

    if dismissed {
        config.insert("login_dismissed".to_string(), Value::Bool(true));
    } else {
        config.remove("login_dismissed");
    }

    // Ensure parent directory exists.
    if let Some(parent) = config_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create plugin dir: {}", e))?;
    }

    let content = serde_json::to_string_pretty(&Value::Object(config))
        .map_err(|e| format!("Failed to serialize config: {}", e))?;
    std::fs::write(&config_path, content)
        .map_err(|e| format!("Failed to write {}: {}", config_path.display(), e))?;

    log::debug!(
        target: "plugin",
        "[login_dismissed] {} → {} for plugin '{}' in {}",
        if dismissed { "set" } else { "cleared" },
        config_path.display(),
        plugin_id,
        project_path
    );
    Ok(())
}


// The plugin lifecycle commands' (install/update/uninstall_plugin,
// connect_account) caller-label gating moved to the central plugin-panel
// allowlist (system::window_controller::PLUGIN_PANEL_ALLOWED_COMMANDS) —
// none of them are on it, so a browser-panel caller is refused before any
// of these function bodies run. See
// window_controller.rs's own gate tests.

#[cfg(test)]
mod login_dismiss_tests {
    use super::*;
    use tempfile::TempDir;
    use moss_build::plugins::discovery::plugin_needs_connection;

    /// Repo-relative temp base (gitignored), portable across machines and CI.
    /// `CARGO_MANIFEST_DIR` is `crates/moss-desktop/`; the workspace `target/` is its sibling.
    /// Matches the idiom used in `build.rs` / `newsletter.rs`.
    fn test_tmp_base() -> std::path::PathBuf {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent().and_then(std::path::Path::parent)
            .unwrap()
            .join("target")
            .join("test-tmp");
        std::fs::create_dir_all(&base).unwrap();
        base
    }

    /// Helper: write a raw config.json for a plugin in a temp project.
    fn write_plugin_config(project: &TempDir, plugin_id: &str, json: &str) {
        let plugin_dir = project.path().join(".moss").join("plugins").join(plugin_id);
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(plugin_dir.join("config.json"), json).unwrap();
    }

    #[test]
    fn a_failed_sign_in_shows_the_plugins_sentence_and_never_the_hosts_text() {
        let refused = "'set_plugin_secret' refused: plugin 'mastodon' does not declare 'app-indieweb.social' as a hidden `secret` setting";
        assert_eq!(SignInError::Host(refused.into()).shown(), SignInFailure::Unsaid);
        assert_eq!(SignInError::Host("Hook 'mastodon::login' timed out - no progress for 60 seconds".into()).shown(), SignInFailure::Unsaid);
        assert_eq!(SignInError::Failed(refused.into()).shown(), SignInFailure::Unsaid, "a host error the plugin forwarded as its own");
        assert_eq!(SignInError::Failed("'execute_binary' refused: the working directory is outside the folder".into()).shown(), SignInFailure::Unsaid);
        let said = "indieweb.social answered a different sign-in";
        assert_eq!(SignInError::Failed(said.into()).shown(), SignInFailure::Said { message: said.into() });
        let quoted = "Bluesky didn't accept 'ana.bsky.social' as a handle";
        assert_eq!(SignInError::Failed(quoted.into()).shown(), SignInFailure::Said { message: quoted.into() });
    }

    // ─── merge_login_dismissed_flag ─────────────────────────────────────────────

    /// Setting dismissed=true writes the flag; subsequent check returns false.
    #[test]
    fn test_set_dismiss_flag() {
        let dir = TempDir::new_in(test_tmp_base()).unwrap();
        let project_path = dir.path().to_str().unwrap();

        // Initially needs connection.
        assert!(plugin_needs_connection(project_path, "matters"));

        // Dismiss.
        merge_login_dismissed_flag(project_path, "matters", true).unwrap();

        // Should no longer need connection.
        assert!(!plugin_needs_connection(project_path, "matters"));
    }

    /// Clearing dismissed=false after it was set re-enables needs-connection.
    #[test]
    fn test_clear_dismiss_flag() {
        let dir = TempDir::new_in(test_tmp_base()).unwrap();
        let project_path = dir.path().to_str().unwrap();

        // Set then clear.
        merge_login_dismissed_flag(project_path, "matters", true).unwrap();
        assert!(!plugin_needs_connection(project_path, "matters"));

        merge_login_dismissed_flag(project_path, "matters", false).unwrap();
        assert!(plugin_needs_connection(project_path, "matters"),
            "Clearing dismiss flag should re-enable needs_connection");
    }

    /// merge_login_dismissed_flag preserves existing fields (e.g. lastSyncedAt).
    #[test]
    fn test_dismiss_flag_preserves_existing_fields() {
        let dir = TempDir::new_in(test_tmp_base()).unwrap();
        let project_path = dir.path().to_str().unwrap();

        write_plugin_config(
            &dir,
            "matters",
            r#"{"lastSyncedAt":"2026-06-23T00:00:00Z","sync_drafts":true}"#,
        );
        merge_login_dismissed_flag(project_path, "matters", true).unwrap();

        // Read back and verify both fields preserved.
        let config = crate::plugins::discovery::get_plugin_config(project_path, "matters").unwrap();
        assert_eq!(
            config.get("lastSyncedAt").and_then(|v| v.as_str()),
            Some("2026-06-23T00:00:00Z"),
            "lastSyncedAt should be preserved"
        );
        assert_eq!(
            config.get("sync_drafts").and_then(|v| v.as_bool()),
            Some(true),
            "sync_drafts should be preserved"
        );
        assert_eq!(
            config.get("login_dismissed").and_then(|v| v.as_bool()),
            Some(true),
            "login_dismissed should be set"
        );
    }

    // ─── Rebuild-loop latch proof ──────────────────────────────────────────────

    /// Prove: calling plugin_needs_connection twice in a row (simulating two
    /// consecutive rebuild runs) returns true both times because the flag is
    /// ONLY set by merge_login_dismissed_flag (intentional close), not by the
    /// check itself. The once-per-session dedup lives in the TS frontend
    /// (mattersLoginAutoOpenedFolder latch). This test proves the Rust layer
    /// does NOT auto-dismiss itself.
    #[test]
    fn test_rebuild_loop_does_not_auto_dismiss() {
        let dir = TempDir::new_in(test_tmp_base()).unwrap();
        let project_path = dir.path().to_str().unwrap();

        // First "rebuild" check.
        let first = plugin_needs_connection(project_path, "matters");
        // Second "rebuild" check — simulates the background process hook
        // running again on a file-save rebuild WITHOUT the user closing the login.
        let second = plugin_needs_connection(project_path, "matters");

        assert!(
            first && second,
            "plugin_needs_connection is idempotent — returns true on both runs \
             until explicitly dismissed; the TS latch prevents double-open"
        );
    }

    /// Prove: after set_login_dismissed fires (intentional close), the check
    /// returns false on ALL subsequent calls — including a full rebuild loop.
    #[test]
    fn test_after_dismiss_rebuild_loop_stays_false() {
        let dir = TempDir::new_in(test_tmp_base()).unwrap();
        let project_path = dir.path().to_str().unwrap();

        // User closes the login → dismiss fires.
        merge_login_dismissed_flag(project_path, "matters", true).unwrap();

        // Simulate 3 subsequent rebuild runs.
        for _ in 0..3 {
            assert!(
                !plugin_needs_connection(project_path, "matters"),
                "After dismiss, rebuild loops must NOT emit MattersNeedsConnection"
            );
        }
    }
}
