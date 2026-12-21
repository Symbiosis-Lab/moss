// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Thin binary entry point. All application logic lives in `moss::run()`.

#[cfg(feature = "dev-tools")]
const REGENERATE_TYPES: bool = true;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Before anything prints: a release build on Windows has no console, so a
    // command typed into one would otherwise print nothing.
    if moss::startup::run_mode::wants_console(&args) {
        moss::platform::attach_parent_console();
    }
    let mut startup_timeline = moss::startup::StartupTimeline::new();
    // ring is the one TLS crypto provider; the updater and the crash reporter
    // build clients that do not install it themselves.
    moss_build::system::proxy_reqwest::install_crypto_provider();

    // Load environment variables from .env file if present.
    dotenvy::dotenv().ok();
    startup_timeline.mark("dotenv");

    moss::log_maintenance::cleanup_old_logs();
    startup_timeline.mark("log_cleanup");

    // Before dispatch, not inside `run`: a CLI verb exits from inside
    // `dispatch` and never reaches `run`, so seeding there left every
    // exits-directly verb without the app's version and language. `moss domain`
    // signs requests whose User-Agent reads that version, and in a release
    // build the unseeded read is a panic rather than a fallback.
    // First, since everything after it may read app data: which app's data
    // this binary owns is the identifier it was built with, and a local build
    // has its own.
    let context = moss::context();
    moss_build::infra::app_data::seed_app_identifier(&context.config().identifier);
    if args.len() > 1 {
        if let Err(message) = moss_build::infra::app_data::refuse_synced_running_roots() {
            eprintln!("{message}");
            std::process::exit(1);
        }
    }
    moss::startup::seed_open_half();
    startup_timeline.mark("open_half_seed");

    if let Some(mode) = moss::startup::run_mode::dispatch(&args) {
        startup_timeline.mark("mode_dispatch");
        // Only the app rotates moss.log, before tauri-plugin-log opens it: a
        // command-line run would rename the log a running app still writes.
        if matches!(mode, moss::startup::run_mode::RunMode::GUI) {
            moss::log_maintenance::rotate_log_on_update();
            startup_timeline.mark("log_rotation");
        }
        // Regenerate TypeScript bindings on a dev-tools GUI launch only (`tauri
        // dev` enables the feature via apps/desktop/scripts/dev.cjs; the exporter dependency
        // doesn't exist without it). Failures are non-fatal — CI gates
        // staleness by regenerating and diffing. A CLI launch must not write
        // into the tree: `cli_tests` alone runs this binary 46 times, and each
        // run rewrote `apps/desktop/app/bindings.ts` underneath whoever was running
        // the suite.
        #[cfg(feature = "dev-tools")]
        if REGENERATE_TYPES && matches!(mode, moss::startup::run_mode::RunMode::GUI) {
            if let Err(e) = moss::generate_typescript_bindings() {
                log::error!("{}", e);
            }
        }
        startup_timeline.mark("dev_binding_generation");
        moss::run(mode, startup_timeline, context);
    }
}
