//! `moss build` without a window system.
//!
//! # Why this exists
//!
//! moss is one binary that is both a desktop app and a CLI, but
//! `tauri::Builder::…::build()` initializes GTK on Linux before any window
//! exists (`tao`'s event loop): with no display it panics `Failed to initialize
//! gtk backend!`. So CLI verbs must not reach it, or `moss build` dies in a
//! container. The build pipeline itself needs no display: `build_with_options`
//! takes `app: Option<&AppHandle>`, and only the wrapper needed a window.
//!
//! # The rule
//!
//! Every CLI build runs here, with no app.
//!
//! # Every deploy route
//!
//! [`run_cli_deploy`] never returns for any route, so a publish never reaches
//! `tauri::Builder`. That covers a folder whose `[hooks] deploy` names a plugin
//! too: the plugin runtime is app-independent, and host commands take an
//! injected `HostState` rather than Tauri's managed state. A plugin
//! that reaches for something only a window has — the github plugin reads a
//! WebKit cookie jar on every deploy — fails at that host call, which names the
//! command it refused. What stays app-only is app-only by nature: a
//! live webview cookie jar, the action panel, the system browser.

use crate::startup::run_mode::RunMode;

/// Take over the process for a CLI build that needs no `AppHandle`, or return
/// and let `run` build the Tauri app as it always has.
///
/// Sits between run-mode dispatch and `tauri::Builder`, because `build()`
/// initializes GTK before any window exists: on Linux with no display the
/// alternative to this interception is not a slower build, it is a panic.
pub(crate) fn intercept(mode: &RunMode) {
    match mode {
        RunMode::CLI { folder_path, flags } => run_cli_build(folder_path, flags.clone()),
        RunMode::Deploy { folder_path, folder_arg, flags } => {
            run_cli_deploy(folder_path, folder_arg, flags)
        }
        _ => (),
    }
}

/// Publish from a terminal with no Tauri app. Never returns.
///
/// The body is `moss_build::cli::deploy`'s, the same one `moss-cli deploy`
/// runs; this side contributes `host_ports(None, …)`.
///
/// It must not return early for the plugin route: `--allow-plugins` has to
/// reach `cli::deploy::publish` so it can install the admission verdict,
/// or `start_deploy` would publish under the GUI's.
fn run_cli_deploy(
    folder_path: &str,
    folder_arg: &str,
    flags: &moss_build::cli::deploy::DeployFlags,
) -> ! {
    let path = std::path::Path::new(folder_path);
    if let Err(code) = moss_build::cli::deploy::check_folder(path, folder_arg) {
        std::process::exit(code);
    }

    let route = moss_build::deploy::route::DeployRoute::resolve(path, flags.prebuilt.as_deref());
    let result = moss_build::cli::deploy::publish(
        path,
        &route,
        &|folder| crate::events::host_ports(None, folder),
        flags,
    );
    std::process::exit(moss_build::cli::deploy::report(result, folder_arg, flags.json));
}


/// Run a CLI build with no Tauri app. Never returns.
///
/// One argument-parsing shim over `moss_build::ops::run_headless_build` — the
/// same driver `moss-cli build` runs. What this side
/// contributes is app-flavored: `host_ports(None, …)` (real plugin runtime,
/// config writers, the headless carrier publishers) and the watch starter
/// that layers the app-side sweep over the crate's headless watch
/// construction.
///
/// The driver blocks on its own plain tokio runtime. Everything on this path
/// spawns through the `Spawner` port or plain tokio. The residual `tauri::async_runtime` user reachable
/// headless is the plugin engine's dispatch pump (`plugin_engine.rs`), which
/// is self-contained and channel-fed; it initializes the (otherwise idle)
/// global lazily when a plugin runs.
pub(crate) fn run_cli_build(folder_path: &str, flags: moss_build::ops::BuildFlags) -> ! {
    moss_build::ops::run_headless_build(moss_build::ops::HeadlessBuildRun {
        folder_path: folder_path.to_string(),
        flags,
        host_ports: std::sync::Arc::new(|session| crate::events::host_ports(None, session)),
        serve: Default::default(),
        start_watch: Box::new(|session, plugins| {
            Box::pin(async move {
                crate::build_shell::watch::start_file_watching_headless(session, plugins).await
            })
        }),
    })
}
