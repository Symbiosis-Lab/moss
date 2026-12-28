//! Operational modes over the built site — long-running processes a host
//! starts and owns, as opposed to the one-shot pipeline under [`crate::build`].
//!
//! This family holds `ops/serve` (the preview server) and `ops/watch` (the
//! debouncer driver).

pub mod serve;
pub mod stop;
pub mod watch;

use std::sync::Arc;

use crate::build::cli_output::{finish_cli_build, install_headless_logger, preflight_cli_build, wait_for_background_tasks};
use crate::build::{run_pipeline, BuildTrigger, HostPorts, HostStore, PipelineConfig, PluginMode};
use crate::cli_eprintln;
use crate::vault::paths::VaultRoot;

/// Start the file watch for `folder` with the given rebuild plugin mode,
/// returning the shutdown sender. Host-provided because the watch host glue
/// differs per binary: the app's arm
/// (`build_shell/watch.rs::start_file_watching_headless`) layers the app-side
/// sweep over [`watch::headless::start`]; moss-cli's is that construction
/// alone. The mode is the driver's to decide, so neither host derives it.
///
/// `Fn`, not `FnOnce`: a `--watch` process that honors a `/__moss/yield`
/// request and later resumes serving calls this a second time, same as it
/// calls `HostPorts::launch_server` again — the one construction either
/// binary supplies captures nothing that a second call would double-consume.
pub type WatchStarter = Box<
    dyn Fn(
            Arc<crate::system::folder_session::FolderSession>,
            PluginMode,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = tokio::sync::oneshot::Sender<()>> + Send>,
        > + Send,
>;

impl HostPorts {
    /// The host with no shell — what `moss-cli build` and the app binary's
    /// headless `moss build` both run the pipeline with, so the two cannot
    /// drift — they used to be a twin implementation, since folded together.
    /// It lives here, beside
    /// its consumer [`HeadlessBuildRun`], because `build/` must not reach
    /// into `ops/`; the struct itself is a port shape. Every `Option` is
    /// `None`; Tier-2 events, seal announcements, the services reporter and
    /// the plugin managers all publish to the HTTP carrier's SSE bus, which
    /// with no `--serve` is a no-op plus the log lines and under `--serve` is
    /// exactly what an attached browser hears. The spawner is plain tokio:
    /// a headless process blocks on its own runtime. `launch_server` stays
    /// `None` because the headless driver (`ops::run_headless_build`) installs
    /// the serve closure itself, to hold the shutdown sender for ctrl-C.
    ///
    /// `store` is the one answer the two binaries give differently: the app
    /// binary rewrites a legacy `.moss/` on disk, moss-cli migrates in memory.
    pub fn headless(session: &Arc<crate::system::folder_session::FolderSession>, store: Arc<dyn HostStore>) -> HostPorts {
        let carrier: Arc<dyn crate::build::ports::reporter::BuildReporter> =
            Arc::new(serve::events::CarrierReporter);
        let mut services = crate::types::services::BuildServices::headless_for(Some(session.clone()));
        services.reporter = carrier.clone();
        HostPorts {
            shell: None,
            site_dir: None,
            events: carrier.clone(),
            announcer: Arc::new(serve::events::CarrierAnnouncer { reporter: carrier.clone() }),
            spawner: Arc::new(crate::build::ports::spawner::TokioSpawner),
            store,
            plugins: Arc::new(crate::plugins::manager::ManagerCache::headless(carrier)),
            launch_server: None,
            services,
        }
    }
}

/// The `moss build` flags, parsed once for both binaries. Neither argument
/// parser holds a serve or plugin policy of its own: `moss-cli build` and the
/// app binary's `moss build` both call [`BuildArgs::parse`] on everything
/// after the verb and hand the result to [`HeadlessBuildRun`]. Before this
/// the two parsers were a six-line `contains` twin edited in step by hand
/// (`--allow-plugins` was added to both that way).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BuildFlags {
    /// `--serve`: start the preview server and block until ctrl-C.
    pub serve: bool,
    /// `--watch`: also rebuild on file change (requires `serve` — refresh
    /// events have nowhere to go without the SSE carrier).
    pub watch: bool,
    /// `--strict`: exit 1 if the build reported any problems.
    ///
    /// moss prints warnings to stderr and then exits 0, which is right for a
    /// person watching the terminal and useless to an agent running
    /// unattended — it has no signal short of diffing stderr. `--strict` is
    /// that signal (Hugo's `--panicOnWarning`).
    ///
    /// **Opt-in, and it must stay opt-in.** A build that is green today has
    /// to stay green tomorrow unless the user asked for the stricter
    /// reading; the flag never changes what moss *writes*, only how it
    /// reports on what it wrote.
    pub strict: bool,
    /// `--json`: stdout carries one JSON object when the build ends, with
    /// `output`, the generation it wrote. One-shot builds only.
    pub json: bool,
    /// `--wait-plugins`: force `PluginMode::Blocking` when plugins run. Also forced by `serve && !watch`: detaching the process hook is
    /// only safe if something later renders what it writes — under `--serve`
    /// alone no watcher will, so the site would serve pre-import content
    /// forever. A Config decision at the entry point, not a fork inside the
    /// pipeline.
    pub wait_plugins: bool,
    /// `--no-plugins`: skip plugin hooks in the initial build and the watch
    /// rebuilds alike. Otherwise the initial build runs them (`NonBlocking`,
    /// or `Blocking` when waiting) and a watch rebuild replays cached slots
    /// without re-running them (`SlotsOnly`, the GUI rebuild rule). Derived
    /// once, below, for both binaries — since the manager crossed into this
    /// crate, neither has a plugin policy of its own.
    pub no_plugins: bool,
    /// `--allow-plugins`: this command is the consent for the plugins the
    /// folder carries. Without it a plugin the app has never been told to
    /// allow is refused, as it is in the app before the user clicks Allow.
    /// Meaningless under `no_plugins`.
    pub allow_plugins: bool,
    /// `--site-url=<url>`: the URL baked into og:image, canonical links,
    /// sitemap and RSS, for one-off staging builds or a site not deployed via
    /// moss. Its precedence over `.moss/state.toml [deployment]` and the
    /// `MOSS_SITE_URL` variable is `build/site_url.rs`'s.
    pub site_url_override: Option<String>,
}

/// A parsed `moss build` command line — the folder and its flags, from the
/// one parser both binaries read.
///
/// Same shape as [`crate::cli::deploy::DeployArgs`], and for the same reason:
/// an unrecognised option must be refused rather than dropped. Ignoring it
/// silently meant `moss build site --allow-plugin` — one character short —
/// built with consent DENIED and said nothing, which is exactly the command a
/// user sent here by a refusal types next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildArgs {
    /// The folder exactly as the user typed it. Each binary resolves it
    /// itself; an error naming a resolved absolute path names something the
    /// user never wrote.
    pub folder: String,
    pub flags: BuildFlags,
}

impl BuildArgs {
    /// `args` is everything after `moss build`. `Err` is the whole text to
    /// print on stderr before exiting 1 — the shared command table's usage for
    /// a missing folder, an `error:` line for anything the command does not
    /// accept.
    ///
    /// The folder is a positional, so it cannot be recovered from a flag:
    /// `moss build --allow-plugins` with no folder used to resolve the flag
    /// itself as the folder in the app binary and print usage in the open one.
    pub fn parse(args: &[String]) -> Result<BuildArgs, String> {
        Self::parse_in(args, &std::env::current_dir().unwrap_or_default())
    }

    /// [`BuildArgs::parse`] with the working directory passed in. With no
    /// folder, the site is the one containing `cwd`, found by the same walk
    /// `moss versions` uses.
    pub fn parse_in(args: &[String], cwd: &std::path::Path) -> Result<BuildArgs, String> {
        let mut folder: Option<&str> = None;
        let mut flags = BuildFlags::default();
        let mut no_watch = false;
        for arg in args {
            match arg.as_str() {
                "--serve" => flags.serve = true,
                "--watch" => flags.watch = true,
                "--no-watch" => no_watch = true,
                "--strict" => flags.strict = true,
                "--json" => flags.json = true,
                "--wait-plugins" => flags.wait_plugins = true,
                "--no-plugins" => flags.no_plugins = true,
                "--allow-plugins" => flags.allow_plugins = true,
                a if a.starts_with("--site-url=") => {
                    flags.site_url_override = Some(a["--site-url=".len()..].to_string())
                }
                a if a.starts_with('-') => {
                    return Err(format!("error: unknown option '{}'\n{}", a, usage()))
                }
                a => {
                    if folder.is_some() {
                        return Err("error: build takes one folder".to_string());
                    }
                    folder = Some(a);
                }
            }
        }
        // Refresh events have nowhere to go without the SSE carrier
        // `--serve` starts, so a watch with no serve used to build
        // once and silently stop watching — caught only after the
        // build ran, too late for an agent to react to. Caught here
        // instead, before any build work starts.
        if flags.watch && !flags.serve {
            let shown = folder.map(|f| format!("{f} ")).unwrap_or_default();
            return Err(format!(
                "error: --watch needs --serve: moss build {shown}--watch --serve\n{}",
                usage()
            ));
        }
        if flags.watch && no_watch {
            return Err(format!("error: --watch and --no-watch contradict each other\n{}", usage()));
        }
        // A preview that never shows an edit is wrong by default.
        flags.watch |= flags.serve && !no_watch;
        if flags.json && flags.serve {
            return Err(format!("error: --json reports a build that ends; drop --serve\n{}", usage()));
        }
        let folder = match folder {
            Some(folder) => folder.to_string(),
            None => {
                let root = VaultRoot::containing_in(std::path::Path::new("."), cwd);
                root.path().to_string_lossy().into_owned()
            }
        };
        Ok(BuildArgs { folder, flags })
    }
}

/// The last line of a build that ends: the folder to upload, for a person
/// on stderr and, under `--json`, as `{"output": ..., "problems": [...]}` on
/// stdout, each problem the line stderr printed for it.
fn report_output(folder: &str, json: bool, problems: &[String], unwritten: bool, code: i32) -> i32 {
    let paths = crate::moss_paths::MossPaths::new(std::path::Path::new(folder));
    let generation = paths.current_generation_id().ok().filter(|_| !unwritten);
    let output = match generation.map(|id| crate::build::manifest::public_output::public_output(&paths, &id)).transpose() {
        Ok(output) => output,
        Err(e) => return report_failure(&e, json),
    };
    match (output, json) {
        (Some(output), true) => {
            println!("{}", serde_json::json!({ "output": output, "problems": problems }));
            code
        }
        (Some(output), false) => {
            cli_eprintln!("Output: {}", output.display());
            code
        }
        (None, true) => {
            println!("{}", crate::cli::list::json_error("the build wrote no site"));
            1
        }
        (None, false) => code,
    }
}

fn report_failure(error: &impl std::fmt::Display, json: bool) -> i32 {
    cli_eprintln!("Build failed: {}", error);
    if json {
        println!("{}", crate::cli::list::json_error(&format!("Build failed: {error}")));
    }
    if error.to_string().starts_with("this folder is already served") { serve::ownership::ALREADY_SERVED_EXIT_CODE } else { 1 }
}

/// The usage line both binaries print, from the shared command table, so it
/// cannot drift from `moss build --help` or from `moss describe`.
fn usage() -> String {
    crate::cli::commands::help_for("build").expect("build is in the command table")
}

/// Everything [`run_headless_build`] needs, resolved by the host's argument
/// parser. Both CLI entry points — `moss-cli build` and the app binary's
/// headless `moss build` interception — build one of these and nothing else;
/// the ~130-line build-run/wait/exit body they used to mirror
/// (`startup/headless.rs::run_cli_build` and its documented moss-cli twin)
/// lives once, below (slice C1's headline deletion).
pub struct HeadlessBuildRun {
    /// The vault to build.
    pub folder_path: String,
    /// Everything after the folder on the command line.
    pub flags: BuildFlags,
    /// See [`watch::headless::HostPortsFactory`] — called once for the
    /// initial build (after the folder session is registered, which is why
    /// this is a factory and not a value) and once per watch rebuild.
    pub host_ports: watch::headless::HostPortsFactory,
    /// See [`WatchStarter`].
    pub start_watch: WatchStarter,
    /// Everything the host decides about the server this driver starts under
    /// `--serve` — routes, bind address, sign-in landing, port. The driver
    /// fills `on_conflict` and `yield_notify` itself.
    pub serve: serve::HeadlessServe,
}

/// Run a headless CLI build — the one driver behind both `moss-cli build`
/// and the app binary's `moss build`. Never returns.
///
/// Owns the whole process shape: logger, preflight, the per-folder session
/// (the stage-write lock every concurrent-build path reaches for), one plain
/// tokio runtime, the pipeline call, the problem summary, and — under
/// `--serve` — the watch start and the ctrl-C wait that shuts the server
/// down. The serve arm wraps the host's `launch_server` port with a closure
/// over [`serve::start_server_headless`] so the driver holds the server's
/// shutdown sender; the pipeline still owns the serve-dir cell handoff (it
/// passes its own cell to the closure — the contract `ops/serve.rs`
/// documents: the build must own the cell or `--serve` 404s forever).
pub fn run_headless_build(mut run: HeadlessBuildRun) -> ! {
    install_headless_logger();
    // Keep every process-global folder key in one coordinate system. Notify
    // reports absolute paths, and watch rebuilds therefore use an absolute
    // root; registering the initial build's session under a relative CLI
    // argument would split its stage lock and task registries from rebuilds.
    run.folder_path = watch::headless::absolute_watch_root(&run.folder_path);
    // Reads on this process's own threads fail fast on a cloud-only file
    // instead of blocking until the OS gives up; the download pool's readers
    // are the only threads that wait on a provider. Then no build starts while
    // source files are still in the cloud and the provider is not delivering.
    crate::platform::set_dataless_fail_fast();
    let folder = std::path::Path::new(&run.folder_path);
    if folder.is_dir() {
        if let Err(message) = crate::build::cloud_readiness::fetch::require_sources_local(
            folder,
            &crate::build::cloud_readiness::fetch::Wait::production,
            &mut |line| cli_eprintln!("{}", line),
        ) {
            cli_eprintln!("{}", message);
            std::process::exit(1);
        }
    }
    preflight_cli_build(&run.folder_path);

    // The admission verdict, before anything can load a plugin. Set-once for
    // the process, so it is installed here rather than by each host.
    if !run.flags.no_plugins {
        crate::plugins::install::registry_client::enforce::install_headless_for_running_app(run.flags.allow_plugins);
    }

    let wait_plugins = run.flags.wait_plugins || (run.flags.serve && !run.flags.watch);
    let (plugins, watch_plugins) = match run.flags.no_plugins {
        true => (PluginMode::Skip, PluginMode::Skip),
        false if wait_plugins => (PluginMode::Blocking, PluginMode::SlotsOnly),
        false => (PluginMode::NonBlocking, PluginMode::SlotsOnly),
    };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to start the tokio runtime for a headless build");
    let code = runtime.block_on(async move {
        // The driver holds the server's shutdown sender (filled by the launch
        // closure below) so ctrl-C can shut the server down deliberately —
        // the graceful replacement for the `mem::forget` this path carried
        // when its only exit was `std::process::exit`.
        let server_shutdown: Arc<
            std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
        > = Arc::default();
        // Fires when `POST /__moss/yield` is admitted on whichever server is
        // live right now. One `Notify` for the whole process: every
        // relaunch after honoring a yield passes this SAME `Arc` back into
        // `start_server_headless`, so the ctrl-c `select!` below always waits
        // on the one object any current or future server's yield route wakes.
        let yield_requested: Arc<tokio::sync::Notify> = Arc::new(tokio::sync::Notify::new());

        // Open the session before any build work: the pipeline, the seal tail
        // and the watcher's admission probe all reach for it to take the
        // per-folder stage-write lock. `--serve --watch` — the one CLI shape
        // with concurrent builds — is exactly the shape that needs it.
        let mut session = crate::system::folder_session::registry().open(std::path::Path::new(&run.folder_path)).await;
        // A watched folder's encodes share the folder-open core budget from the
        // first build on, though the watch itself starts only after that build.
        if run.flags.serve && run.flags.watch {
            session.follow_cadence(tokio::sync::watch::channel(crate::ops::watch::cadence::Cadence::Live).1);
        }

        let mut host = (run.host_ports)(&session);
        // Kept alongside `host.launch_server` (not just inside it) so a
        // yielded `--watch` process can call it again to resume serving —
        // `HostPorts::launch_server` is an `Arc<dyn Fn>`, not `FnOnce`, for
        // exactly this reuse.
        let launch_server_fn: Option<Arc<dyn Fn(String, Option<crate::moss_paths::ServedCell>) -> crate::build::ServerFuture + Send + Sync>> =
            if run.flags.serve {
            let slot = server_shutdown.clone();
            // The same registry this build fills, so the server can answer for
            // a variant that is still encoding.
            let assets = host.services.assets.clone();
            // Standing by for an existing owner only makes sense for a
            // long-lived watcher; `--no-watch` serves one fixed build, which
            // refuses instead.
            let on_conflict = if run.flags.watch { serve::ownership::OnConflict::StandBy } else { serve::ownership::OnConflict::Refuse };
            let yield_notify = yield_requested.clone();
            let host_serve = std::mem::take(&mut run.serve);
            let watch_root = run.folder_path.clone();
            let launch: Arc<dyn Fn(String, Option<crate::moss_paths::ServedCell>) -> crate::build::ServerFuture + Send + Sync> =
                Arc::new(move |moss_dir, cell| {
                let slot = slot.clone();
                let assets = assets.clone();
                let yield_notify = yield_notify.clone();
                let host_serve = host_serve.clone();
                let watch_root = watch_root.clone();
                Box::pin(async move {
                    match serve::start_server_headless(
                        &moss_dir,
                        cell,
                        assets,
                        serve::HeadlessServe { on_conflict, yield_notify, ..host_serve },
                    )
                    .await {
                        Ok((port, _ui_port, shutdown_tx)) => {
                            *slot.lock().unwrap_or_else(std::sync::PoisonError::into_inner) =
                                Some(shutdown_tx);
                            // Re-run after a yield, so the worker learns the new port.
                            if let Some(worker) = watch::worker::get(&watch_root) {
                                worker.set_served_port(port);
                            }
                            Ok(port)
                        }
                        Err(e) => Err(e),
                    }
                })
            });
            host.launch_server = Some(launch.clone());
            Some(launch)
        } else {
            None
        };

        let exits_after_build = !run.flags.serve;

        // Before the first build: the server it starts serves the editor
        // while it is still sealing.
        if run.flags.serve && run.flags.watch {
            watch::headless::register_worker(&run.folder_path, &session, &run.host_ports, watch_plugins);
        }

        let result = run_pipeline(PipelineConfig {
            root: VaultRoot::resolve(std::path::Path::new(&run.folder_path)),
            progress: crate::build::stdout_sink(),
            plugins,
            watch: run.flags.watch,
            start_server: run.flags.serve,
            host,
            // Nothing was watched before this build: the gates prove from the
            // last seal what changed, and render everything when they cannot.
            // `--strict` renders everything, since it fails on problems only a
            // render reports.
            trigger: if run.flags.strict { BuildTrigger::Full } else { BuildTrigger::Unobserved }, reason: None,
            // A serving process stays alive (it parks on ctrl-C below), so
            // only the plain build seals inline and fetches its link cards first.
            exits_after_build,
            site_url_override: run.flags.site_url_override,
            server_port: None,
            live_port: None,
            rename_pairs: Vec::new(),
            admission_epoch: None,
        })
        .await;

        match result {
            Ok(msg) => {
                // The build that exits writes its site before the pipeline
                // returns, so the record is final here.
                let unwritten = exits_after_build && crate::system::build_records::records().last_build_failed(&run.folder_path);
                let problem_lines = crate::build::cli_output::printed_since_take();
                let problems = finish_cli_build(&msg, &run.folder_path, run.flags.strict, unwritten);
                let missing_packs = crate::system::build_records::records().pack_misses(&run.folder_path);
                for file in &missing_packs {
                    cli_eprintln!("moss: pack-missing {file}");
                }
                if exits_after_build {
                    wait_for_background_tasks(Some(&session)).await;
                } else {
                    // Still says when the pictures are done, without holding the watcher back.
                    let session = session.clone();
                    tokio::spawn(async move { wait_for_background_tasks(Some(&session)).await });
                }

                // Held until a replacement is started (yield) or dropped for
                // good (ctrl-c): dropping the sender stops the watch. Rebuild
                // events reach an attached browser over the SSE carrier
                // (`ops/serve/events.rs`).
                let mut watch_shutdown = if run.flags.serve && run.flags.watch {
                    cli_eprintln!("Watching for file changes (Ctrl+C to stop)");
                    Some((run.start_watch)(session.clone(), watch_plugins).await)
                } else {
                    None
                };

                if run.flags.serve {
                    // Shared by both arms below: stop the watch, then the
                    // server, through the exact two senders either shutdown
                    // path holds — `watch_shutdown` as a parameter (not a
                    // capture) so reassigning it after a yield-triggered
                    // relaunch is never fighting a closure's own borrow of it.
                    let shut_down_current = |watch_shutdown: &mut Option<tokio::sync::oneshot::Sender<()>>| {
                        if let Some(tx) = watch_shutdown.take() { let _ = tx.send(()); }
                        if let Some(tx) = server_shutdown
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .take()
                        {
                            let _ = tx.send(());
                        }
                    };
                    // A yielded `--watch` process stands by this long for a
                    // new owner before giving up and resuming service itself
                    // — a yield is a courtesy, not a guarantee the requester
                    // follows through.
                    const YIELD_STANDBY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

                    loop {
                        cli_eprintln!("Press Ctrl+C to stop the server");
                        tokio::select! {
                            _ = stop::requested() => {
                                cli_eprintln!("Stopping...");
                                shut_down_current(&mut watch_shutdown);
                                cli_eprintln!("Stopped");
                                break;
                            }
                            // `POST /__moss/yield` was admitted on the live
                            // server. Stop exactly as ctrl-c does above, then
                            // either exit (no `--watch` — nothing would ever
                            // restart serving) or stand by for whoever claims
                            // the folder next and resume once they leave, the
                            // same standby a fresh process already runs on a
                            // startup conflict — falling back to serving the
                            // folder itself if nobody claims it in time.
                            _ = yield_requested.notified() => {
                                cli_eprintln!("{}", serve::ownership::yielded_message(&run.folder_path));
                                shut_down_current(&mut watch_shutdown);
                                if !run.flags.watch {
                                    break;
                                }
                                let folder = std::path::Path::new(&run.folder_path);
                                if serve::ownership::stand_by_after_yield(folder, YIELD_STANDBY_TIMEOUT).await {
                                    cli_eprintln!("Stopping...");
                                    cli_eprintln!("Stopped");
                                    break;
                                }
                                let Some(launch) = &launch_server_fn else { break };
                                // Stopping the watch cancelled the session: on it no sweep runs
                                // and no build reaches the preview.
                                session = crate::system::folder_session::registry().open(folder).await;
                                // The stop dropped the worker; the server records its port on the new one.
                                watch::headless::register_worker(&run.folder_path, &session, &run.host_ports, watch_plugins);
                                // Rebuilds move the adopted cell, so the new server must serve from it.
                                let paths = crate::moss_paths::MossPaths::new(folder);
                                let cell = crate::moss_paths::Served::initial(&paths).into_cell();
                                let _ = crate::build::lifecycle::adopt_server(&paths, &cell);
                                match launch(paths.root().to_string_lossy().into_owned(), Some(cell)).await {
                                    // The port can differ from the first one, and a host reads this line to find the page.
                                    Ok(port) => cli_eprintln!("{}", serve::ownership::preview_ready_line(&format!("http://localhost:{port}"))),
                                    Err(e) => {
                                        cli_eprintln!("Could not resume serving after yielding: {}", e);
                                        break;
                                    }
                                }
                                cli_eprintln!("Watching for file changes (Ctrl+C to stop)");
                                watch_shutdown = Some((run.start_watch)(session.clone(), watch_plugins).await);
                            }
                        }
                    }
                }

                let code = if unwritten || (run.flags.strict && problems > 0) {
                    1
                } else if !missing_packs.is_empty() {
                    serve::ownership::PACK_MISSING_EXIT_CODE
                } else {
                    0
                };
                if exits_after_build { report_output(&run.folder_path, run.flags.json, &problem_lines, unwritten, code) } else { code }
            }
            Err(e) => report_failure(&e, run.flags.json),
        }
    });
    use crate::build::cloud_readiness::storage::{cache_publication_counts, drain_cache_publications};
    let unpublished = drain_cache_publications(&mut |_| {
        let (admitted, finished) = cache_publication_counts();
        cli_eprintln!("Saving cache records to the synced folder · {finished} of {admitted}");
    });
    if unpublished > 0 {
        log::info!("[cache] {unpublished} cache record(s) had not landed in the synced folder at exit; the next build redoes their work");
    }
    std::process::exit(code);
}

#[cfg(test)]
mod build_args_tests {
    use super::BuildArgs;

    fn args(strs: &[&str]) -> Vec<String> {
        strs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn watch_without_serve_is_a_parse_error_naming_the_fix() {
        let err = BuildArgs::parse(&args(&["site", "--watch"])).unwrap_err();
        assert!(
            err.contains("--watch needs --serve: moss build site --watch --serve"),
            "error must name the exact corrected command, got: {err}"
        );
    }

    #[test]
    fn json_is_for_a_build_that_ends() {
        assert!(BuildArgs::parse(&args(&["site", "--json"])).unwrap().flags.json);
        let err = BuildArgs::parse(&args(&["site", "--json", "--serve"])).unwrap_err();
        assert!(err.contains("drop --serve"), "{err}");
    }

    #[test]
    fn watch_with_serve_parses() {
        let parsed = BuildArgs::parse(&args(&["site", "--watch", "--serve"])).unwrap();
        assert!(parsed.flags.watch);
        assert!(parsed.flags.serve);
    }

    #[test]
    fn serve_alone_watches() {
        let parsed = BuildArgs::parse(&args(&["site", "--serve"])).unwrap();
        assert!(parsed.flags.watch);
        assert!(parsed.flags.serve);
    }

    #[test]
    fn no_watch_serves_a_fixed_build() {
        let parsed = BuildArgs::parse(&args(&["site", "--serve", "--no-watch"])).unwrap();
        assert!(!parsed.flags.watch);
        assert!(parsed.flags.serve);
        let err = BuildArgs::parse(&args(&["site", "--serve", "--watch", "--no-watch"])).unwrap_err();
        assert!(err.contains("contradict"), "{err}");
    }
}
