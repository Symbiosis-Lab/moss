//! moss library entry point. Hosts the Tauri builder chain and public `run()`.
//!
//! All feature modules are declared here so both the binary (`main.rs`) and
//! integration tests can import them via the `moss` crate root.

#![warn(clippy::undocumented_unsafe_blocks)]
// Panic-free contract: no byte-indexed `&str` slicing in production code.
// A site that must slice takes a per-site `#[allow]` with its reason.
#![cfg_attr(not(test), deny(clippy::string_slice))]

pub use moss_build::types;
pub mod advisory;
pub use moss_build::i18n;
pub mod build;
pub mod build_shell;
pub mod channels;
pub mod editor;
pub mod email;
pub mod preview;
pub mod system;
pub mod platform;
pub mod plugins;
pub mod domain;
pub mod identity;
pub mod scrape; pub mod vault; // scrape.rs = the import engine's one Tauri wrapper; the engine itself is moss_build::vault::import
pub mod scrub;
pub mod deploy;
pub mod publish_preflight;
pub mod stale_sources;
pub mod diagnostics; use crate::build::cli_output::cli_eprintln;
pub mod updater;
pub mod log_report;
pub mod project;
pub mod infra;
pub mod startup;
pub mod events;
// Single command table. Owns the
// tauri-specta Builder consumed for BOTH runtime routing and bindings gen.
pub mod registry;
#[cfg(feature = "dev-tools")]
pub use registry::generate_typescript_bindings;
pub mod panic_hook;
pub mod sentry_integration;
pub use moss_build::tasks;
pub mod task_commands;
#[cfg(any(debug_assertions, feature = "dev-tools"))]
pub mod tasks_dev;
pub mod onboarding;

// Infra modules — canonical paths are infra::*, re-exported at the old root paths for
// backward compatibility. Callers using `crate::state::…` or `crate::app_config::…`
// continue to compile unchanged.
pub use infra::state;
pub use infra::app_config;
pub use infra::log_maintenance;
pub use infra::newsletter;

// Re-export the build_sync function for integration tests
pub use build::build_sync;
pub use build::build_sync_with_trigger;

// Re-export generator functions if needed for more granular testing
pub use build::scan_folder;

// Narrow re-export for the empty-folder integration test
// (`tests/empty_folder_test.rs`) — the test verifies its predicate against
// the canonical scanner rule without the test importing the wider
// `scan::classify` module path.
pub use build::scan::classify::is_excluded_dir_name;

// Re-export RunMode from startup module
pub use startup::run_mode::RunMode;

/// Crate-wide mutex serializing every test that mutates process-global env vars
/// (`MOSS_ENV`, `MOSS_SETA_URL`, `STRIPE_PUBLISHABLE_KEY`, `MOSS_MATTERS_*`).
/// Module-local mutexes don't serialize across modules in the same test binary.
#[cfg(test)]
pub(crate) static ENV_TEST_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Wine skip guard: a test may skip under Wine ONLY via
/// this self-detection — the `HKLM\Software\Wine` registry key exists in every
/// Wine prefix and is structurally absent on real Windows, so a skip taken
/// here can never hide a real-Windows failure. Callers must eprintln! the
/// skip so it stays loud in the run log.
#[cfg(all(test, windows))]
pub(crate) fn running_under_wine() -> bool {
    std::process::Command::new("reg")
        .args(["query", r"HKLM\Software\Wine"])
        .output()
        .is_ok_and(|o| o.status.success())
}

// Re-export foundational task-routing enums from the plugins module so the
// new `tasks` module (and any future module) can reference `PluginHook` /
// `TriggerContext` directly without taking a dependency on the plugins
// module surface.
pub use plugins::types::{PluginHook, TriggerContext};

// Re-export the PanelTask primitive. Consumers (renderers,
// native callers, future plugin bridge) reach these through the crate
// root, mirroring the `PluginHook` / `TriggerContext` re-export pattern.
pub use tasks::{
    route_plugin_task, PanelTask, PluginTaskSignal, TaskHandle, TaskId, TaskKind,
    TaskRegistry, TaskScope, TaskState, TaskTone, WindowId,
};

use tauri::Manager;
use std::sync::Mutex;
use types::runtime::{redact_home_dir, RebuildState, ServerState, SiteDirectoryState};

/// Register states needed by both CLI and GUI modes.
/// These states are required for plugin execution and server management.
fn register_shared_states(app: &tauri::App) {
    app.manage(state::AppState::new());
    app.manage(crate::domain::orchestrator::DomainOrchestratorGuard::new());
    app.manage(std::sync::Arc::new(
        crate::domain::connect::contradiction::ContradictionTracker::new(),
    ));
    app.manage(Mutex::new(ServerState::default()));
    app.manage(preview::takeover::EngineState::default());
    app.manage(plugins::tauri_app_host::new_manager_cache(app.handle().clone()));
    app.manage(plugins::commands::PluginHookState::new());
    app.manage(build_shell::ProgressChannelState {
        channel: Mutex::new(None),
    });
    app.manage(RebuildState::default());
    app.manage(crate::types::runtime::FileWatcherState::default());
    app.manage(SiteDirectoryState::new(build_shell::nothing_served()));
    app.manage(std::sync::Arc::new(crate::types::runtime::ChildProcessRegistry::new()));
    app.manage(std::sync::Arc::new(crate::types::runtime::VideoConversionState::default()));
    app.manage(std::sync::Arc::new(crate::types::runtime::ImageConversionState::default()));
    app.manage(std::sync::Arc::new(crate::types::runtime::NotebookConversionState::default()));
    app.manage(system::utils::DividerState::new());
    app.manage(crate::system::cadence::CadenceState::from_env(&app.config().identifier));
    app.manage(crate::system::detached_registry::DetachedRegistry::new());
    // Without this the registry records progress that nothing ever reads: the
    // `detached-tasks` event is emitted from here and nowhere else, so a stack
    // install sat at the 0% the frontend paints before the invoke and only
    // moved when it finished. Both ends were unit-tested; the wire between
    // them was not.
    crate::system::detached_registry::spawn_frontend_forwarder(
        app.handle().clone(),
        app.state::<std::sync::Arc<crate::system::detached_registry::DetachedRegistry>>()
            .inner()
            .clone(),
    );
    app.manage(std::sync::Arc::new(crate::types::assets::AssetRegistry::new()));
    app.manage(crate::domain::setup_commands::DeploymentSetupState::new());
    app.manage(std::sync::Arc::new(
        crate::build::cache::Singleflight::<crate::build::media::video::VideoConversionOutcome>::new(),
    ));
    app.manage(std::sync::Arc::new(
        crate::build::cache::Singleflight::<Option<crate::build::media::image::ImageConversionOutcome>>::new(),
    ));
    app.manage(std::sync::Arc::new(
        crate::build::cache::Singleflight::<crate::types::content::MediaMetadata>::new(),
    ));
    app.manage(crate::types::services::PluginHtmlStore::new());
    app.manage(updater::PendingUpdateState::new());

    // PanelTask registry. Lives as `Arc<TaskRegistry>` so handles
    // can outlive a single command invocation. The emitter is wired here
    // because we need an `AppHandle` to call `emit_moss_event` — Tauri's
    // typed bus carries the wire snapshot through `MossEvent::PanelTaskUpdate`
    // to the frontend Ambient/Inline/Narrated renderers.
    let task_registry = std::sync::Arc::new(crate::tasks::TaskRegistry::new());
    let emit_handle = app.handle().clone();
    task_registry.set_emitter(Box::new(move |wire| {
        crate::events::emit_moss_event(
            &emit_handle,
            crate::events::MossEvent::PanelTaskUpdate(wire),
        );
    }));
    app.manage(task_registry);

    // Deferred source-structure reads can settle independently of a preview
    // build or sweep. Forward their typed completion event through the same
    // app-scoped Moss event bus used by the editor tree.
    let settlement_handle = app.handle().clone();
    moss_build::build::cloud_readiness::storage::set_settlement_emitter(
        std::sync::Arc::new(move |event| {
            crate::events::emit_moss_event(&settlement_handle, event);
        }),
    );

    // Plugin-side PanelTask handle store. Maps `TaskId` minted by
    // `startTask()` in plugin TS → live `TaskHandle`, so later lifecycle
    // commands mutate the right task; terminal ones drop the handle. `Arc` so
    // the engine's `HostState` shares this exact store, not a second.
    app.manage(std::sync::Arc::new(crate::plugins::plugin_runtime::PluginTaskHandleStore::new()));
}

/// Unified application entry point for both GUI and CLI modes.
///
/// All modes go through this function, maximising code sharing and ensuring
/// CLI tests cover GUI code paths.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// The Tauri context this binary was built with. Generated once: `main` reads
/// its identifier before dispatch and [`run`] builds the app from it.
pub fn context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

pub fn run(mode: RunMode, mut startup_timeline: startup::StartupTimeline, context: tauri::Context<tauri::Wry>) {
    // Install the panic hook before constructing the Tauri builder so any
    // panic anywhere in the process — including during plugin init or in
    // background threads — is captured into the log pipeline before the
    // runtime aborts. See `panic_hook` for design notes.
    crate::panic_hook::install();

    // Opt this process out of implicit dataless (cloud-evicted) file
    // materialization, before any vault I/O happens anywhere in the process.
    // Reads of a dataless file then fail fast with EDEADLK instead of
    // blocking on fileproviderd — which can hang forever if the OS abandons
    // a download without retrying. Child processes inherit this.
    // MOSS_MATERIALIZE_ON_READ=1 is a field escape hatch to bisect a
    // regression without a rebuild; not exposed as a user-facing setting.
    if std::env::var("MOSS_MATERIALIZE_ON_READ").as_deref() != Ok("1") {
        crate::platform::set_dataless_fail_fast();
    }
    startup_timeline.mark("run_preflight");


    // Must run AFTER panic_hook::install() so the hook chain is: sentry-panic
    // (outermost) → moss panic_hook → OS default (innermost).
    crate::sentry_integration::update_consent(crate::infra::app_config::send_reports_early());
    crate::sentry_integration::init();
    startup_timeline.mark("config_and_sentry");

    // Exits for a CLI build or a publish, either of which needs no
    // `AppHandle` — the app is never built, which is what lets `moss build`
    // and `moss deploy` run in a container. See `startup::headless`.
    //
    // That is EVERY route of both verbs, so nothing below is
    // conditional on being a terminal invocation: a `RunMode::Deploy` cannot
    // reach this line.
    startup::headless::intercept(&mode);

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_drag::init())
        .plugin({
            let log_level = match std::env::var("MOSS_LOG_LEVEL").ok().as_deref() {
                Some("error") => log::LevelFilter::Error,
                Some("warn") => log::LevelFilter::Warn,
                Some("debug") => log::LevelFilter::Debug,
                Some("info") => log::LevelFilter::Info,
                None if cfg!(debug_assertions) => log::LevelFilter::Debug,
                _ => log::LevelFilter::Info,
            };

            tauri_plugin_log::Builder::new()
                .targets([
                    // Broken-pipe-resilient stdout (NOT the built-in
                    // `TargetKind::Stdout`, whose fern output panics and aborts
                    // the app when the stdout/stderr pipe is closed early, e.g.
                    // `moss build | head`). See `diagnostics::stdout_target`.
                    tauri_plugin_log::Target::new(crate::diagnostics::stdout_target()),
                    tauri_plugin_log::Target::new(crate::log_maintenance::file_target()),
                    tauri_plugin_log::Target::new(crate::diagnostics::dispatch_target()),
                    tauri_plugin_log::Target::new(crate::log_report::stream::sink()),
                ])
                .max_file_size(5_000_000)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepAll)
                .format(crate::diagnostics::format_line)
                .level(log_level)
                .level_for("rustls", log::LevelFilter::Warn)
                .level_for("hyper_util", log::LevelFilter::Warn)
                .level_for("reqwest", log::LevelFilter::Warn)
                .level_for("tauri_plugin_updater", log::LevelFilter::Info)
                .level_for("tao", log::LevelFilter::Warn)
                .level_for("ureq", log::LevelFilter::Warn)
                .level_for("h2", log::LevelFilter::Warn)
                .level_for("hyper", log::LevelFilter::Warn)
                .level_for("tokio_util", log::LevelFilter::Warn)
                // html5ever and selectors emit per-token / per-selector DEBUG lines
                // during HTML parsing; they produce ~50 % of cold-start log volume
                // with zero diagnostic value for moss. Cap at Info.
                .level_for("html5ever", log::LevelFilter::Info)
                .level_for("selectors", log::LevelFilter::Info)
                // usvg WARNs on every missing-font substitution in OG cards,
                // favicons and math PNGs, from a call site moss cannot change.
                .level_for("usvg", log::LevelFilter::Error)
                .build()
        });

    #[cfg(feature = "mcp")]
    {
        // MCP_BRIDGE_PORT seeds the bridge plugin's port scan. Default 9223;
        // Claude sessions seed higher so a human's `pnpm run dev` keeps 9223 free.
        let base_port: u16 = match std::env::var("MCP_BRIDGE_PORT") {
            Ok(s) => match s.parse() {
                Ok(p) => p,
                Err(_) => {
                    cli_eprintln!("[MOSS_MCP] WARN: MCP_BRIDGE_PORT='{}' is not a valid u16; falling back to 9223", s);
                    9223
                }
            },
            Err(_) => 9223,
        };
        cli_eprintln!("[MOSS_MCP] Enabling MCP bridge (WebSocket :{})", base_port);
        builder = builder.plugin(
            tauri_plugin_mcp_bridge::Builder::new()
                .base_port(base_port)
                .build(),
        );
        cli_eprintln!("[MOSS_MCP] MCP bridge plugin registered");
    }

    builder = builder
        .plugin(
            // No .target() override: the updater auto-detects
            // "darwin-aarch64"/"darwin-x86_64" from the slice actually
            // running (the machine's arch, even in a universal binary), so
            // each Mac downloads only its own thinned artifact. Older
            // clients pin "darwin-universal", so release.yml
            // keeps publishing that latest.json key forever.
            tauri_plugin_updater::Builder::new().build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init());

    #[cfg(not(debug_assertions))]
    {
        // on_single_instance, NOT handle_single_instance_args — see its doc comment.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            startup::deep_link::on_single_instance(app, args, &cwd);
        }));
    }

    #[cfg(target_os = "macos")]
    {
        // Menu bar built from the app language. Extracted to
        // startup::app_menu::build_app_menu so `set_app_locale` can rebuild it
        // at runtime (live language switch). Uses language_sans_path_resolver()
        // — app.path() panics inside this closure (Tauri 2.10).
        builder = builder.menu(|app| {
            crate::startup::app_menu::build_app_menu(
                app,
                crate::infra::app_config::language_sans_path_resolver(),
            )
        }).on_menu_event(|app, event| {
            log::info!("[Menu] event fired: id={:?}", event.id());
            if event.id() == "import_from_url" {
                crate::startup::deep_link::request_import(app, String::new(), true);
                return;
            }
            if event.id() == "app_settings" {
                // App-menu "Settings" → the launcher in EVERY state, as tray
                // Settings does; NOT MainWindowState-routed.
                crate::startup::launcher::open_app_settings(app);
                return;
            }
            if event.id() == "quit" {
                // ⌘Q / app-menu Quit — route through the unified coordinator
                // so the editor flush is awaited before exit. begin_shutdown
                // spawns its tail, so this handler returns immediately (never
                // exit synchronously inside the run-loop — https://github.com/tauri-apps/tauri/pull/8708).
                crate::system::shutdown::begin_shutdown(
                    app,
                    crate::system::shutdown::ShutdownOutcome::Quit,
                );
                return;
            }
            if crate::startup::app_menu::route_edit_history(app, event.id()) {
                return;
            }
            if crate::startup::app_menu::route_view(app, event.id()) {
                return;
            }
            if event.id() == "check_for_updates" {
                crate::updater::start_manual_check(app);
            }

            // File → Open Recent ▸ <folder N> handler.
            // Menu items are built at app-launch time; the click handler
            // re-reads the recents list and indexes into it so we always
            // operate on the *current* JSON state. Worst case (race with
            // a concurrent record): the path is stale → opens the wrong
            // folder → user can correct. No crash, no data loss.
            let event_id_str = event.id().as_ref().to_string();
            if let Some(rest) = event_id_str.strip_prefix("open_recent_") {
                if rest == "clear" {
                    // Rust owns recent.json (startup::recent_folders is
                    // the single writer), so clear it directly — no JS
                    // round trip, and it works even when no app-shell
                    // webview is mounted to listen.
                    match app.path().app_data_dir() {
                        Ok(dir) => {
                            if let Err(e) =
                                crate::startup::recent_folders::clear_recents(&dir)
                            {
                                log::warn!("[Menu] Failed to clear recents: {e}");
                            }
                            crate::startup::recent_folders::site_list_changed(app);
                        }
                        Err(e) => {
                            log::warn!("[Menu] Failed to resolve app data dir for clear: {e}");
                        }
                    }
                } else if rest != "empty" {
                    if let Ok(idx) = rest.parse::<usize>() {
                        let app_data_dir = app.path().app_data_dir().ok();
                        let recents = app_data_dir
                            .as_deref()
                            .map(crate::startup::recent_folders::load_recent_folder_paths)
                            .unwrap_or_default();
                        if let Some(path) = recents.get(idx).cloned() {
                            let app_handle = app.clone();
                            tauri::async_runtime::spawn(async move {
                                if let Err(e) = crate::system::build_with_preview_window(
                                    &app_handle, &path, None,
                                ).await {
                                    log::error!("[Menu] Open Recent failed for {}: {}", redact_home_dir(&path), e);
                                }
                            });
                        } else {
                            log::warn!("[Menu] Open Recent index {} out of bounds (recents has {})", idx, recents.len());
                        }
                    }
                }
            }

            if event.id() == "send_logs" {
                // Spawned: the menu callback is synchronous; the flow owns all feedback.
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = crate::log_report::run_send_logs_flow(&app_handle).await;
                });
            }
        });
    }

    let builder = builder.register_asynchronous_uri_scheme_protocol(
        "moss-plugin",
        |ctx, request, responder| {
            use tauri::Manager;

            let url = request.uri();
            let path = url.path();
            let id = path.trim_start_matches('/').to_string();
            let app_handle = ctx.app_handle().clone();

            tauri::async_runtime::spawn(async move {
                if let Some(html_store) = app_handle.try_state::<crate::types::services::PluginHtmlStore>() {
                    match html_store.get(&id) {
                        Some(html) => {
                            let response = tauri::http::Response::builder()
                                .status(200)
                                .header("Content-Type", "text/html; charset=utf-8")
                                .body(html.into_bytes())
                                .expect("Failed to build response");
                            responder.respond(response);
                        }
                        None => {
                            let response = tauri::http::Response::builder()
                                .status(404)
                                .body(b"Not Found".to_vec())
                                .expect("Failed to build 404 response");
                            responder.respond(response);
                        }
                    }
                } else {
                    log::error!("PluginHtmlStore state not available in protocol handler");
                    let response = tauri::http::Response::builder()
                        .status(500)
                        .body(b"Internal Server Error".to_vec())
                        .expect("Failed to build 500 response");
                    responder.respond(response);
                }
            });
        }
    );

    let builder = crate::editor::source_asset_protocol::register(builder);
    let builder = onboarding::starters::register(builder);

    // Runtime command routing. The single command table lives in
    // `registry::specta_builder()` — the very builder that also generates
    // `apps/desktop/app/bindings.ts`. Its `invoke_handler()` routes the ~220 bound
    // commands. The invoke-only commands carry no specta binding
    // (`e2e_window` / `e2e_panel` are bridge-only harness commands;
    // `starter_snapshot_rect` returns a raw binary `ipc::Response`), so they
    // route through a small `generate_handler!` fallback. `Invoke` is not
    // `Clone`, so the two handlers cannot be tried in sequence — the command
    // name is matched up front to pick one.
    let specta = registry::specta_builder();
    let specta_handler = specta.invoke_handler();
    // `generate_handler!` yields a non-capturing closure (commands are referenced
    // by path), so it coerces to an `fn` pointer. The explicit type pins the
    // runtime to `Wry` — without it, binding to a `let` (rather than passing the
    // macro straight into `.invoke_handler`) leaves `Invoke<R>` unconstrained.
    let fallback_handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
        startup::launcher_commands::e2e_window,
        editor::panel::e2e_panel,
        onboarding::starters::starter_snapshot_rect,
    ];

    startup_timeline.mark("builder_configuration");
    builder
        .setup(move |app| {
            specta.mount_events(app);
            startup_timeline.finish();

            if let Err(message) = moss_build::infra::app_data::refuse_synced_running_roots() {
                use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
                let handle = app.handle().clone();
                app.dialog().message(message).kind(MessageDialogKind::Error).show(move |_| handle.exit(1));
                return Ok(());
            }

            log::info!(
                "{}",
                crate::infra::log_maintenance::session_start_line(
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    env!("GIT_SHA"),
                    env!("MOSS_RELEASE_BUILD") == "1",
                    std::process::id(),
                )
            );

            // Prune rotated logs older than the disk budget. Best-effort —
            // failures are logged inside the function. With 7-day retention
            // and 5 MB rotation, a chatty user could otherwise accumulate
            // GBs of rotated logs.
            {
                use tauri::Manager;
                if let Ok(log_dir) = app.path().app_log_dir() {
                    let _ = crate::log_report::prune_old_rotated_logs(&log_dir);
                }
            }

            register_shared_states(app);

            // The 300s CPU/memory/rebuild-count diagnostic — spawned once here, unconditional
            // of cadence, alongside the other setup-time spawns.
            crate::system::resource_heartbeat::spawn(app.handle().clone());
            crate::preview::watchdog::spawn(app.handle().clone());
            // A browser watching the preview (a page load, or the event stream) counts as looking.
            crate::system::cadence::spawn_viewer_watch(app.handle().clone());

            // What decides whether a plugin may run — the registry's kill
            // list and the `min_moss_version` floor — installed before
            // anything can load one, cache first and refresh off-thread, so a
            // withdrawn plugin stays refused on an offline launch.
            // Folder answers live in this app's own non-roaming data directory,
            // so a build with its own identifier never reads or writes the
            // shipped app's, and its headless commands read the same file.
            let trust_root = moss_build::infra::app_data::AppRoots::for_identifier(&app.config().identifier)
                .map(|roots| plugins::install::registry_client::trust::root(&roots));
            if trust_root.is_none() {
                log::warn!(target: "registry", "no app-data directory: folder trust cannot be recorded, so every folder's plugins run");
            }
            if crate::infra::app_config::registry_refresh_allowed(&app.config().identifier) {
                plugins::install::registry_client::enforce::install_and_refresh(trust_root.as_deref());
            } else {
                plugins::install::registry_client::enforce::install(
                    crate::infra::app_config::app_data_dir_early().as_deref(),
                    trust_root.as_deref(),
                );
            }

            if let Err(e) = startup::gui_setup::setup_gui_elements(app) {
                log::warn!("⚠️ Failed to setup GUI elements: {}", e);
            }

            let did_restore = if let Some(restore) = system::utils::consume_restore_state(app.handle()) {
                let app_handle = app.handle().clone();
                let folder_path = restore.folder_path;
                startup::first_surface::claim();
                tauri::async_runtime::spawn(async move {
                    match system::build_with_preview_window(&app_handle, &folder_path, None).await {
                        Ok(_) => log::info!("Restored preview after update: {}", redact_home_dir(&folder_path)),
                        Err(e) => log::error!("Failed to restore preview: {}", e),
                    }
                });
                true
            } else {
                false
            };

            // Launcher dispatch for "no folder argument" GUI startup. We
            // deliberately suppress this when:
            //   * A pending update-relaunch consumed a restore state above.
            //   * The CLI provided a deep link or folder path — handled by
            //     the matches on `RunMode` further down (Preview / Deploy)
            //     or by `startup::gui_setup`'s deep-link arg sweep.
            //   * The single-instance plugin will route a `moss preview
            //     <folder>` from a sibling terminal — that path lands in
            //     `handle_single_instance_args` AFTER setup() returns, so
            //     showing the launcher here is the right cold-start
            //     default. If a folder lands right after, the launcher
            //     is HIDDEN by `build_with_preview_window`'s success tail
            //     (`hide_launcher_after_open`).
            if !did_restore && matches!(mode, RunMode::GUI) {
                let has_deep_link_arg = std::env::args().skip(1).any(|a| a.starts_with("moss://"));
                if !has_deep_link_arg {
                    let app_handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        // Grace: give a concrete folder intent (NSServices Preview Website /
                        // deep link / single-instance) time to arrive and claim,
                        // suppressing a launcher flash. Longer than the old 150ms
                        // because NSServices delivery on cold launch isn't instant.
                        // (Late intents open fine over a shown launcher — the open
                        // hides it after mounting; this only avoids the
                        // flash.)
                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                        if startup::first_surface::is_claimed() {
                            log::info!("[Launcher] Concrete intent claimed first surface; launcher yields");
                            return;
                        }

                        log::info!("[Launcher] Showing launcher");
                        if let Err(e) = startup::launcher::show_launcher(&app_handle) {
                            log::error!("[Launcher] Failed to show launcher: {e}");
                        }
                    });
                }
            }

            // Clear any installer a previous session parked, BEFORE the
            // preference gate below and before anything this session could
            // park. A manual "Check now" downloads an installer regardless
            // of the auto-update preference, so leaving this inside the
            // background check meant the one configuration that never
            // swept — `Never` — was also a configuration that can park
            // 38 MB. Running it here rather than 5s in also removes the
            // window where a fast manual check parked bytes the timer then
            // deleted.
            updater::spool::purge_spooled_installers(app.handle());
            log_report::stream::spawn(app.handle());

            updater::schedule::spawn(app.handle());

            // The three "put something on screen" modes. Bodies live in
            // `startup::open`, which keeps `lib.rs` composition-only.
            let handle = app.handle().clone();
            match mode {
                RunMode::Preview { ref folder_path, ref target_file } => {
                    startup::open::start_preview(&handle, folder_path.clone(), target_file.clone());
                }
                RunMode::Edit { ref folder_path, ref target_file } => {
                    startup::open::start_edit(&handle, folder_path.clone(), target_file.clone());
                }
                // A loose .md file with no site behind it.
                RunMode::Document { ref file_path } => {
                    startup::open::start_document(&handle, file_path.clone());
                }
                _ => {}
            }
            // A Finder double-click that cold-launched us arrived before this
            // setup ran; open it now that state exists.
            startup::open::drain_deferred_opens(&handle);

            Ok(())
        })
        .on_window_event(|window, event| {
            use tauri::WindowEvent;

            if let WindowEvent::Resized(_) = event {
                if let Ok(is_fullscreen) = window.is_fullscreen() {
                    crate::events::emit_moss_event(
                        window,
                        crate::events::MossEvent::FullscreenChanged { is_fullscreen },
                    );
                }

                #[cfg(any(target_os = "macos", target_os = "windows"))]
                crate::system::window_chrome::reconcile_chrome(window);
            }
            // The window's own paint follows the OS look when no theme is chosen.
            #[cfg(target_os = "macos")]
            if let WindowEvent::ThemeChanged(_) = event {
                crate::system::utils::chrome::paint_backing(window);
            }
        })
        .invoke_handler(move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
            // `Invoke` is not `Clone`, so the handler is chosen by name before
            // either sees it; the `Invoke<Wry>` annotation pins both handlers'
            // runtime type.
            match route(invoke.message.webview_ref().label(), invoke.message.command()) {
                Route::Refused(err) => {
                    invoke.resolver.reject(err);
                    true
                }
                Route::Fallback => fallback_handler(invoke),
                Route::Bound => specta_handler(invoke),
            }
        })
        .build(context)
        .expect("error while running tauri application")
        .run(|app_handle, event| {
            // macOS: the Dock-icon click / "open moss.app again from Finder while
            // running" path. AppKit fires applicationShouldHandleReopen →
            // RunEvent::Reopen. tao returns the raw `has_visible_windows` flag to
            // AppKit, so when no window is visible AppKit does NOT auto-restore —
            // without handling this, the reopen is a silent no-op. When nothing is
            // visible we route through the SAME helper as the tray "Show Window"
            // item: it reshows a live workspace merely hidden (⌘H'd) or surfaces
            // the launcher when there's no live preview. Reusing it (rather than
            // duplicating the state match) is also load-bearing — it bumps
            // SHUTDOWN_GEN to cancel any in-flight WorkspaceClose teardown, so a
            // Dock click mid-close can't leave a torn-down preview, and it takes
            // the bringup concurrency gate. When a window is already visible we do
            // nothing and let AppKit bring it forward.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { has_visible_windows, .. } = &event {
                if !*has_visible_windows {
                    crate::startup::bringup::bring_moss_to_front(app_handle);
                }
            }

            // macOS: a Finder double-click / Dock drop arrives as an Apple
            // Event → RunEvent::Opened, never argv — the single-instance
            // forwarding cannot see it. Body in `startup::open`.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &event {
                crate::startup::open::open_first_opened_url(app_handle, urls);
            }

            // Backstop for PROGRAMMATIC exit (e.g. the updater's AppHandle::exit).
            // macOS ⌘Q / dock-Quit BYPASS ExitRequested (on-device probe), so
            // those are handled by the custom Quit MenuItem + the
            // native applicationShouldTerminate: delegate — this arm is only the
            // programmatic-exit catch. begin_shutdown(Quit) spawns its tail, so
            // this closure returns immediately (never call app.exit() inside the
            // run-loop closure — https://github.com/tauri-apps/tauri/pull/8708). QUITTING absorbs the re-emit
            // that begin_shutdown's own app.exit(0) triggers. Note: restart()
            // ignores prevent_exit(), so an updater restart cannot be
            // flush-gated here (documented limitation).
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                if crate::system::shutdown::quitting_already_set() {
                    return;
                }
                api.prevent_exit();
                crate::system::shutdown::begin_shutdown(
                    app_handle,
                    crate::system::shutdown::ShutdownOutcome::Quit,
                );
            }
        });
}

/// Where `invoke_handler` sends a command. The plugin-panel refusal is part
/// of the routing decision, so no command reaches a handler without it.
#[derive(Debug, PartialEq)]
enum Route {
    Refused(String),
    /// The invoke-only commands, outside the specta-bound table.
    Fallback,
    Bound,
}

fn route(label: &str, command: &str) -> Route {
    if let Err(err) = system::window_controller::guard_plugin_hosting_caller(label, command) {
        return Route::Refused(err);
    }
    if matches!(command, "e2e_window" | "e2e_panel" | "starter_snapshot_rect") {
        Route::Fallback
    } else {
        Route::Bound
    }
}

#[cfg(test)]
mod tests {
    use super::{route, Route};
    use crate::plugins::commands::BROWSER_PANEL_LABEL;
    use crate::system::window_controller::PREVIEW_LABEL;

    #[test]
    fn a_plugin_page_is_refused_before_any_handler_and_app_ui_is_routed() {
        for command in ["get_hosting_environment", "plugin_message", "fetch_url", "e2e_window"] {
            assert!(
                matches!(route(BROWSER_PANEL_LABEL, command), Route::Refused(_)),
                "{command} reached a handler from a plugin page"
            );
        }
        assert_eq!(route(PREVIEW_LABEL, "e2e_window"), Route::Fallback);
        assert_eq!(route(PREVIEW_LABEL, "get_hosting_environment"), Route::Bound);
    }

    #[test]
    fn test_content_analysis_homepage_detection() {
        use crate::types::content::FileInfo;
        use crate::build::scan::scan::detect_homepage_file;

        let files = vec![
            FileInfo { path: "about.md".to_string(), file_type: "md".to_string(), size: 100, modified: None },
            FileInfo { path: "README.md".to_string(), file_type: "md".to_string(), size: 200, modified: None },
            FileInfo { path: "index.md".to_string(), file_type: "md".to_string(), size: 150, modified: None },
        ];
        assert_eq!(detect_homepage_file(&files), Some("index.md".to_string()));

        let files_no_index = vec![
            FileInfo { path: "about.md".to_string(), file_type: "md".to_string(), size: 100, modified: None },
            FileInfo { path: "README.md".to_string(), file_type: "md".to_string(), size: 200, modified: None },
        ];
        assert_eq!(detect_homepage_file(&files_no_index), Some("README.md".to_string()));
    }
}
