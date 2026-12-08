//! The app-side half of the build: everything a build does that needs a window.
//!
//! The build itself is in moss-build, which may not depend on tauri
//! (`check-crate-dag.mjs`). Here are the commands the frontend invokes, the
//! managed state a build reads, the preview server's port, and the file
//! watcher's driver.

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::Manager;

use crate::build::{run_pipeline, BuildTrigger, PipelineConfig, PluginMode};
use crate::types::events::ProgressUpdate;
use crate::types::runtime::{redact_home_dir, ServerState};
use crate::vault::paths::VaultRoot;

pub mod watch;

/// State for storing the progress channel for reuse during rebuilds.
///
/// This allows the file watcher to send progress updates through the same
/// channel that was established during initial build.
pub struct ProgressChannelState {
    pub channel: Mutex<Option<tauri::ipc::Channel<ProgressUpdate>>>,
}

/// The port `state` is serving `folder_path` from, if any.
///
/// The server is keyed by the canonical `.moss` dir (matches
/// `start_preview_server`), NOT the folder path. Split out of
/// [`resolve_preview_server_port`] so the key derivation — the part that can
/// drift — is reachable from a test without a live `AppHandle`.
pub(crate) fn port_in(state: &ServerState, folder_path: &str) -> Option<u16> {
    let moss_dir = format!("{}/.moss", folder_path);
    let canonical_path = std::fs::canonicalize(&moss_dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    state.active_servers.get(&canonical_path).map(|h| h.port)
}

/// Resolve the live preview server's port for `folder_path` from `ServerState`.
///
/// Returns `None` if no server is running for this folder (state absent, lock
/// poisoned, or key missing). Shared by `build_folder`'s watcher startup and the
/// detached process-hook defensive rebuild so both resolve the port identically.
pub(crate) fn resolve_preview_server_port(
    app: &tauri::AppHandle,
    folder_path: &str,
) -> Option<u16> {
    let server_state = app.try_state::<Mutex<ServerState>>()?;
    let state = server_state.lock().ok()?;
    port_in(&state, folder_path)
}

/// The app side of [`crate::build::ports::LivePortResolver`]: a closure that
/// asks the live `ServerState` what port is serving `folder_path`.
///
/// This direction is the whole point. `build.rs` travels into `moss-build`;
/// this file, by construction, never can — `resolve_preview_server_port`
/// reaches `tauri::AppHandle` and `Mutex<ServerState>`. So the build does not
/// call in here to find out; the shell hands it a way to ask, and the build
/// asks at the moment the answer is used. `build.rs`'s `deploy_video_max_size_mb`
/// records the same rule from the other side: a `build.rs` -> `build_shell`
/// call would be "permanently wrong-directioned rather than merely early".
///
/// `None` when there is no `AppHandle` — the CLI and headless builds, where
/// nothing is registered and nothing can be asked.
pub(crate) fn live_port_resolver(
    app: Option<&tauri::AppHandle>,
    folder_path: &str,
) -> Option<crate::build::ports::LivePortResolver> {
    let app = app?.clone();
    let folder = folder_path.to_string();
    Some(std::sync::Arc::new(move || {
        resolve_preview_server_port(&app, &folder)
    }))
}

/// A cell that serves no folder yet: the app's before its first folder opens.
/// Every build adopts it, since no folder compares equal to the empty one.
pub(crate) fn nothing_served() -> moss_build::moss_paths::Served {
    moss_build::moss_paths::Served {
        folder: moss_build::vault::paths::VaultRoot::resolve(""),
        dir: PathBuf::new(),
    }
}

/// The directory `state`'s server for `folder_path` is actually serving right
/// now, if a server is running for it.
///
/// Same canonical `.moss`-dir key as [`port_in`], split out for the same
/// reason: reachable from a test without a live `AppHandle`.
pub(crate) fn served_dir_in(state: &ServerState, folder_path: &str) -> Option<PathBuf> {
    let moss_dir = format!("{}/.moss", folder_path);
    let canonical_path = std::fs::canonicalize(&moss_dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let handle = state.active_servers.get(&canonical_path)?;
    handle.site_dir.read().ok().map(|served| served.dir.clone())
}

/// The directory the live preview server is ACTUALLY serving for
/// `folder_path` right now, falling back to
/// [`moss_build::moss_paths::MossPaths::initial_serve_dir`] — current if it
/// exists, else staging — when no server is running for this folder (CLI,
/// tests, or the brief window before a folder's first preview server starts).
///
/// Callers that need "what does the preview show right now" (editor→preview
/// resolve, address-bar autocomplete) must go through this, not call
/// `initial_serve_dir()` themselves: that heuristic is cold-start-only and
/// goes stale the moment a vault has sealed once — `current` then always
/// exists, but the live server rests on `staging/` after every completed
/// rebuild (`SiteDirectoryState::switch_to`, `build/pipeline.rs`) and visits
/// `current/` only mid-rebuild. A page staged by a later rebuild, before the
/// article map resaves, would otherwise never resolve. `initial_serve_dir()`
/// covers the pre-seal cold-start window only; this covers the one after.
pub(crate) fn resolve_served_dir(
    app: &tauri::AppHandle,
    folder_path: &std::path::Path,
) -> PathBuf {
    let folder_str = folder_path.to_string_lossy();
    let live = app.try_state::<Mutex<ServerState>>().and_then(|server_state| {
        server_state
            .lock()
            .ok()
            .and_then(|state| served_dir_in(&state, &folder_str))
    });
    live.unwrap_or_else(|| {
        moss_build::moss_paths::MossPaths::from_moss_dir(folder_path.join(".moss")).initial_serve_dir()
    })
}

/// Wait for all in-flight build work (video/image conversion, asset copying,
/// AND the seal+persist side task that finalizes hashes.json + populates
/// `AppState.current_sealed_manifest`) to drain.
///
/// Reports `Preparing` to `sink` while it waits, so a publish's panel shows
/// progress and a silent sink shows none.
/// Returns `Err` if `timeout` is exceeded.
///
/// Not the deploy gate — that is the typestate barrier on `&SealedManifest`.
/// This helper's purpose is the narrower "drain pre-existing in-flight work
/// before we read the slot."
///
/// The seal+persist side task spawned by `run_pipeline` increments the
/// `FolderSession`'s UiBound counter BEFORE spawning and decrements after
/// completion, so this gate blocks until both:
///   (a) hashes.json on disk reflects all deferred-phase entries, AND
///   (b) `AppState.current_sealed_manifest` is populated for deploy to read.
///
/// This helper is also retained for the preview CLI path (`preview/commands.rs`)
/// which does not go through the GUI deploy flow.
///
/// Deploy passes `Duration::MAX`: this wait has no deadline of its own because
/// its duration scales with the site, and `moss_build::infra::liveness` forbids a
/// deadline proportional to the work. The bound is the stall watchdog, fed by
/// the `BuildLiveness` listener the caller holds — reporting work is never
/// cancelled, wedged work fails at `STALL_TIMEOUT`.
///
/// Waiting on the *level* terminates because the build is frozen for the
/// duration of a publish (`build_shell/watch.rs::attempt_admitted_rebuild`):
/// no watcher batch can admit new work behind this drain, so the set it waits
/// on only shrinks.
///
/// This is a UX/perf gate, not a correctness one: the counter can read zero in
/// the gap between a video run dropping its hold and the follow-up rebuild's
/// admission. A publish landing in that gap cannot ship a page linking to
/// media this build promised and did not deliver — moss-build's
/// `link_audit::dead_links_among_promises` records that case per generation,
/// and `refuse_publish` refuses on it regardless of this counter. The wait
/// still skips a redundant upload and shows the "waiting for background
/// tasks" row for its one caller, `deploy.rs`'s `drain_in_flight_work`.
pub async fn wait_for_in_flight_work(
    session: &crate::system::folder_session::FolderSession,
    sink: &std::sync::Arc<dyn crate::deploy::progress::DeploySink>,
    timeout: std::time::Duration,
) -> Result<(), String> {
    use std::time::Instant;

    let start = Instant::now();
    let mut logged = false;

    while session.has_ui_bound() {
        if start.elapsed() > timeout {
            return Err("Timed out waiting for background tasks to complete".into());
        }

        if !logged {
            log::info!("⏳ Waiting for background tasks...");
            logged = true;
        }

        sink.stage(crate::deploy::progress::DeployStage::Preparing, 0, 0, "Waiting for background tasks");

        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }

    if logged {
        log::info!("✅ Background tasks complete");
    }

    Ok(())
}

/// Whether `folder_path`'s build should arm (or keep) its file watcher,
/// given the live [`crate::system::folder_session::FolderSessionRegistry`]:
/// true only when `folder_path` still owns an uncancelled session.
///
/// Extracted out of `build_folder` so the gate is a pure, `AppHandle`-free
/// decision a test can drive against a real (not fabricated) registry —
/// `FolderSessionRegistry` is plain data, so no Tauri runtime is needed. See
/// the tests in `build_shell_tests.rs`.
///
/// Guards against arming a watcher for a folder the user has already left: a
/// build whose folder was superseded mid-flight can still land here, either
/// as `Ok(cancelled: true)` (moss pipeline.rs's own "folder closed during the
/// build — not switching the preview" return) or, if `watch::request_rebuild`
/// skips that outer `Ok`/`Err` framing, simply as a build that finishes after
/// the user moved on. Reuses `FolderSessionRegistry`'s existing
/// one-session-at-a-time invariant (`register_session_in_registry` drains
/// every prior entry before inserting the new one) rather than adding a new
/// flag: a folder that lost the registry's entry, or whose entry's token was
/// separately cancelled (the registry's own "belt-and-suspenders" case), both
/// read as "don't arm."
pub(crate) fn should_arm_watcher(
    registry: &crate::system::folder_session::FolderSessionRegistry,
    folder_path: &str,
) -> bool {
    registry.get(folder_path).is_some_and(|s| !s.cancel.is_cancelled())
}

/// Mint `mint()`'s epoch, then invoke `run` with it — never the reverse.
///
/// `build_folder` needs its own promotion epoch to be minted before anything
/// `run` (the pipeline call) can do, including yield to a concurrent worker
/// admission that mints its own — see the call site's comment. Pulled out of
/// `build_folder` so this specific ordering — as opposed to `try_promote`'s
/// already-tested epoch *comparison* — has a test that can go red on its own;
/// see `admission_epoch_is_minted_before_run_starts` in `build_shell_tests.rs`.
pub(crate) fn run_with_admission_epoch<R>(
    mint: impl FnOnce() -> u64,
    run: impl FnOnce(u64) -> R,
) -> R {
    let epoch = mint();
    run(epoch)
}

/// Tauri command for folder build with real-time progress channel.
///
/// Thin wrapper around [`run_pipeline()`]. Handles Tauri-specific concerns
/// (AppState, ProgressChannelState, file watching) and delegates the actual
/// build to the unified pipeline.
///
/// # Arguments
/// * `app` - Tauri app handle for preview URL communication
/// * `folder_path` - Absolute path to the folder containing website content
/// * `auto_serve` - Whether to automatically start preview server after build (default: false)
/// * `watch` - Whether to start file watching for live development mode (default: false)
/// * `on_progress` - Channel for real-time progress updates
///
/// # Returns
/// * `Ok(String)` - Success message with build summary (and server info if started)
/// * `Err(String)` - Error message describing what went wrong
///
/// # File Watching Mode
/// When `watch = true`:
/// - Monitors source folder for content file changes (.md, .pages, .docx, images)
/// - Ignores generated files in .moss/ directory
/// - Triggers rebuild on file changes (same as initial build)
/// - Automatically refreshes browser preview if server is running
#[tauri::command]
#[specta::specta]
pub async fn build_folder(
    app: tauri::AppHandle,
    folder_path: String,
    auto_serve: Option<bool>,
    watch: Option<bool>,
    on_progress: tauri::ipc::Channel<crate::types::events::ProgressUpdate>,
) -> Result<String, String> {
    let engine = crate::preview::takeover::resolve(&app, std::path::Path::new(&folder_path)).await?;
    let _owner = match engine.local() {
        Some(guard) => guard,
        None => {
            let view = engine.view();
            if let Some(port) = view.preview_port {
                let _ = on_progress.send(ProgressUpdate {
                    step: "server_ready".into(), message: String::new(), percentage: 100,
                    completed: true, port: Some(port), is_empty: Some(false), reloads: None,
                });
            }
            return Ok(format!("{:?}", view.mode));
        }
    };
    let session = crate::system::folder_session::registry().get(&folder_path)
        .unwrap_or_else(|| crate::system::folder_session::register_session(&folder_path));
    // The open build's picture batch takes encode cores before the watcher
    // arms; with no cadence attached it would take every core, not the
    // window's quarter.
    session.follow_cadence(crate::system::cadence::receiver_for(Some(&app)));
    _owner.bind_session(session);
    if moss_build::ops::watch::worker::get(&folder_path).is_none() {
        crate::build_shell::watch::ensure_rebuild_worker(Some(app.clone()), folder_path.clone());
    }
    let auto_serve = auto_serve.unwrap_or(false);

    // Set project path in AppState.
    //
    // This is the canonical entry point where we learn which project the user
    // is working with. All subsequent commands (domain search, identity, etc.)
    // will access this path via AppState rather than receiving it as a parameter.
    //
    // Why here and not in open_preview_window()?
    // - build_folder is a Tauri command with access to app state
    // - It's called early in the publish flow, before any domain operations
    // - The path is validated and ready to use at this point
    if let Some(state) = app.try_state::<crate::state::AppState>() {
        state.set_project(PathBuf::from(&folder_path));
        crate::system::menu_gates::set_send_logs_enabled(true);
        // A domain setup that was mid-flight when the app last quit persists
        // in `[deployment_setup]` (state.toml); respawn its runtime so the
        // setup panel and tab dot pick up where they left off. No-op when
        // nothing is persisted or a runtime is already live.
        crate::domain::setup_commands::resume_setup_on_open(&app, &folder_path);
    }

    // Store channel in state for reuse by file watcher rebuilds
    if let Some(state) = app.try_state::<crate::build_shell::ProgressChannelState>() {
        if let Ok(mut guard) = state.channel.lock() {
            *guard = Some(on_progress.clone());
        }
    }

    let source = PathBuf::from(&folder_path);

    // Minted before the pipeline runs, rather than left `None` for
    // `run_pipeline`'s post-build fallback. That fallback mints "at the last
    // point still ordered against the next build of this folder" — sound
    // only when this call and any concurrent rebuild are strictly serialized,
    // which is not true for the folder's OPEN build:
    // `ensure_rebuild_worker` (see `system::utils::open`) now registers the
    // worker before this call, so a trigger landing while this build is
    // still rendering can be admitted by the worker — and mint ITS epoch —
    // before this function would otherwise reach a post-build mint point.
    // `run_with_admission_epoch` pins the mint-before-run ordering that keeps
    // this build's epoch the lowest of the folder's session regardless of
    // which one finishes first, so `try_promote`'s "refuse an epoch not newer
    // than the recorded one" guard cannot be fooled into promoting (and
    // stale-sweeping `stage_dir` for) a build that is actually older.
    let pipeline_result = run_with_admission_epoch(
        crate::build::ship::next_promotion_epoch,
        |admission_epoch| {
            run_pipeline(PipelineConfig {
                root: VaultRoot::resolve(&source),
                progress: std::sync::Arc::new(crate::events::TauriReporter::new(on_progress, app.clone())),
                plugins: PluginMode::NonBlocking,
                watch: watch.unwrap_or(false),
                start_server: auto_serve,
                host: crate::events::host_ports(Some(&app), &folder_path),
                // A session's first build: prove from the last seal what
                // changed since, as `moss preview` does.
                trigger: BuildTrigger::Unobserved, reason: Some(crate::build::BuildReason::Open),
                // GUI build — runtime stays alive, async sync handles prewarm.
                exits_after_build: false,
                site_url_override: None,
                admission_epoch: Some(admission_epoch),
                server_port: None,
                live_port: live_port_resolver(Some(&app), &folder_path),
                rename_pairs: Vec::new(),
            })
        },
    )
    .await;

    // Arm the watcher regardless of build outcome — moved ahead of the `?`
    // below (applied to `pipeline_result` further down) so a failed first
    // build still leaves a live watcher instead of stranding the folder on
    // the sweep's up-to-20s fallback. Safe to run here specifically because
    // the folder's own first `run_pipeline` call has already happened
    // (successfully or not) by this point — nothing has been watching
    // before now, so nothing could have dispatched a pipeline ahead of it
    // Arming any earlier, at open time, would reopen the pre-first-build race.
    //
    // Gated on `should_arm_watcher`, not just `watch`: a build whose folder
    // was superseded by a later open/switch can still land here, and arming
    // for it would leak a session-less watcher — see that function's doc.
    if watch.unwrap_or(false)
        && should_arm_watcher(crate::system::folder_session::registry(), &folder_path)
    {
        log::info!("🔄 Starting file watching for: {}", redact_home_dir(&folder_path));
        // Retrieve port from ServerState (recorded by start_preview_server during initial build)
        // NOTE: start_preview_server stores the port keyed by the canonical .moss dir, not folder_path
        let port = if auto_serve {
            crate::build_shell::resolve_preview_server_port(&app, &folder_path)
        } else {
            None
        };
        crate::build_shell::watch::start_file_watching(app.clone(), folder_path.clone(), port).await;
    }

    let result = pipeline_result?;

    // Background: ensure domain DNS is ready (idempotent, self-healing)
    // See domain::orchestrator module docs for guiding principles.
    // Preview trigger: a GUI build is a PREVIEW — read-only. The
    // orchestrator does the local config read + live probe only; it never calls
    // the ownership-gated seta API or spawns a Job row, so a previewed site
    // whose committed config points at an unowned domain surfaces no
    // "verify your email" advisory. Deploy paths pass DomainCheckTrigger::Deploy.
    {
        let app_bg = app.clone();
        let folder_bg = folder_path.clone();
        tauri::async_runtime::spawn(async move {
            match crate::domain::orchestrator::ensure_domain_fully_ready(&app_bg, &folder_bg, crate::domain::orchestrator::DomainCheckTrigger::Preview).await
            {
                Ok(result) => {
                    log::debug!(target: "dns", "Domain orchestrator result: {:?}", result);
                }
                Err(e) => {
                    // "already in progress" is expected when build triggers while polling
                    log::debug!(target: "dns", "Domain orchestrator: {}", e);
                }
            }
        });
    }

    Ok(result)
}

#[cfg(test)]
#[path = "build_shell_tests.rs"]
mod tests;
