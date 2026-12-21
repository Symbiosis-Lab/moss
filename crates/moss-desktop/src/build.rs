//! Re-export shim + the app's entry wrappers over the moved build pipeline.
//!
//! The compiler lives in `crates/moss-build`. App-side call sites keep
//! spelling `crate::build::…` through the named re-export below.
//!
//! What stays here is the tauri-touching skin the crate must not see: the
//! boxed `run_pipeline` every app caller awaits, the legacy `build_with_options` signature (it takes
//! `tauri::ipc::Channel` + `AppHandle` and pick the reporter), and the
//! `build_sync*` test entries — all of them one `PipelineConfig` construction
//! whose `host` comes from `crate::events::host_ports`, the app side of the
//! host seam.

pub use moss_build::build::{
    assets, cache, cli_output, cloud_ledger, cloud_provider, cloud_readiness, degrade,
    deploy_video_max_size_mb, diff_settled_assets, embed_handlers, emit, enhance, features,
    feeds, folder_index, icloud, load_article_map_for_features, load_previous_hashes, manifest,
    markdown, media, null_sink, page, parse_cache, pipeline, ports, progress,
    quick_detect_homepage, render, resolve_site_name, sample_cache_keys, scan,
    scan_folder, served_path, ship, site_config, site_url, stdout_sink,
    terms, theme_lint, types, video_cap_for_build, watch, BuildReason, BuildTrigger, HostPorts, HostStore,
    PipelineConfig, PluginMode, ProgressSink, ServerFuture, ShellPorts,
};

/// [`moss_build::build::run_pipeline`], boxed. The app awaits it inside Tauri
/// commands and spawned tasks, and an unboxed await inlines the whole
/// pipeline into that future; Tauri then copies the command future several
/// times on the UI thread, which overflows Windows' 1 MB main stack
/// (`registry_tests.rs` holds the bound).
pub fn run_pipeline(
    config: PipelineConfig,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send>> {
    Box::pin(moss_build::build::run_pipeline(config))
}

use crate::types::events::ProgressUpdate;
use crate::vault::paths::VaultRoot;
use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Thin wrappers -- legacy signatures that delegate to run_pipeline()
// ---------------------------------------------------------------------------

/// Core build function with additional options.
///
/// Thin wrapper around [`run_pipeline()`]. Builds a [`PipelineConfig`] from
/// the legacy argument list and delegates.
///
/// # Arguments
/// * `folder_path` - Absolute path to the folder containing website content
/// * `auto_serve` - Whether to start preview server after build
/// * `progress_sender` - Optional channel for progress updates (None for CLI)
/// * `app` - Optional Tauri app handle (None for CLI)
/// * `wait_plugins` - If true, wait for all plugin hooks to complete before returning
/// * `no_plugins` - If true, skip all plugin hooks and use stdout progress
///
/// # Returns
/// * `Ok(String)` - Success message with build summary
/// * `Err(String)` - Error message describing what went wrong
pub async fn build_with_options(
    folder_path: &str,
    auto_serve: bool,
    progress_sender: Option<&tauri::ipc::Channel<ProgressUpdate>>,
    app: Option<&tauri::AppHandle>,
    wait_plugins: bool,
    no_plugins: bool,
    site_url_override: Option<String>,
    cli: bool,
) -> Result<String, String> {
    let source = PathBuf::from(folder_path);

    let progress = if cli {
        crate::build::stdout_sink()
    } else {
        match (progress_sender, app) {
            (Some(ch), Some(a)) => std::sync::Arc::new(crate::events::TauriReporter::new(ch.clone(), a.clone())),
            _ => crate::build::null_sink(),
        }
    };

    let plugins = if no_plugins {
        PluginMode::Skip
    } else if wait_plugins {
        PluginMode::Blocking
    } else {
        PluginMode::NonBlocking
    };

    // "This process drops its runtime when the build returns" — which decides
    // whether the seal runs inline or detached, and (through `Freshness`)
    // whether the search index is built synchronously or handed to the lane.
    // It is not inferred from `--no-plugins`: a plugin-bearing CLI build can run
    // headless, and `moss build` on a plugin vault would then write a staging
    // tree and exit before sealing it — success reported, no `current`
    // generation.
    //
    // `!auto_serve` is the second half: a serving CLI does
    // NOT exit after the build. It parks on `ctrl_c` (`start_cli_build`), and
    // with `--watch` it also runs the watcher — so claiming otherwise would make the
    // FIRST build a one-shot (inline seal, synchronous index) while every
    // rebuild after it is long-lived (detached seal, lane index): two
    // different machines in one process. The direction law says the ephemeral case is the special
    // case; a process that stays alive is never it.
    let exits_after_build = cli && !auto_serve;

    run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&source),
        progress,
        plugins,
        watch: false,
        start_server: auto_serve,
        host: crate::events::host_ports(app, &crate::infra::folder_state::session_or_standalone(std::path::Path::new(folder_path))),
        trigger: BuildTrigger::Full, reason: None,
        exits_after_build,
        // No `live_port`: the desktop shell enters via `build_folder` instead.
        site_url_override, server_port: None, live_port: None,
        admission_epoch: None,
        rename_pairs: Vec::new(),
    }).await
}

/// blocks on the pipeline with the stdout reporter and `PluginMode::Skip`.
#[allow(dead_code)] // Used in tests and re-exported from lib.rs for integration tests
pub fn build_sync(folder_path: &str, auto_serve: bool) -> Result<String, String> {
    build_sync_with_trigger(folder_path, auto_serve, BuildTrigger::Full)
}

/// `build_sync` with an explicit trigger.
///
/// Outside a live dev session the trigger is always `Full`, so this is how
/// the incremental render skip — which only ever
/// activates on the watcher's `ContentOnly` classification — is reachable
/// from a headless, single-process test.
pub fn build_sync_with_trigger(
    folder_path: &str,
    auto_serve: bool,
    trigger: BuildTrigger,
) -> Result<String, String> {
    let source = PathBuf::from(folder_path);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&source),
        progress: crate::build::stdout_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: auto_serve,
        host: crate::events::host_ports(None, &crate::infra::folder_state::session_or_standalone(std::path::Path::new(folder_path))),
        trigger, reason: None,
        // build_sync drives the snapshot-test harness and one-shot tests.
        // The runtime is dropped immediately after, so any background sync
        // task would be killed; prewarm synchronously instead.
        exits_after_build: true,
        site_url_override: None, server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }))
}

// The build entry-point tests stay app-side: they exercise
// `build_sync` and the host seam (`crate::events::host_ports`), both of
// which live in this crate, not in `moss-build`.
#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;
