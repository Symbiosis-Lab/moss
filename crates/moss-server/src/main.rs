//! `moss-server <folder>`: the same headless build, watch and serve
//! `moss build --serve --watch` runs, with one addition — an embedded
//! browser build of the editor served at `/__moss/editor/`. Tauri-free: this
//! binary links only `moss-build`, so it builds and runs anywhere the engine
//! does, including a Linux box with no window system and no webview.
//!
//! Loopback only: `--bind`, `--host` and `--announce-token` are refused, so
//! nothing on the network reaches it and no token is printed in a URL. The
//! editor still shares the site's origin, so any script on a previewed page
//! can read the session token from `/__moss/editor/`; run it only on sites
//! whose scripts you trust, until the editor moves to its own origin.

mod editor_routes;

use std::sync::Arc;

/// Parsed command-line arguments. See [`parse_args`] for the grammar and
/// `README.md` for the operator-facing walkthrough.
#[derive(Debug)]
struct Args {
    folder: String,
    /// `--port <n>`: unset keeps the engine's own upward scan from 8080
    /// (or `MOSS_PREVIEW_PORT_BASE`).
    port: Option<u16>,
}

fn usage() -> &'static str {
    "Usage: moss-server [--port <n>] <folder>"
}

fn help_text() -> String {
    format!(
        "{usage}\n\n\
Serve a folder's preview and editor to a browser on this machine, no desktop shell.\n\
Listens on loopback only.\n\n\
Options:\n\
\x20\x20--port <n>          Start the port scan here instead of 8080 (or $MOSS_PREVIEW_PORT_BASE).\n",
        usage = usage(),
    )
}

/// Same shape as `moss-cli`'s `BuildArgs::parse` (`crates/moss-build/src/ops.rs`
/// in the pinned engine): a match over each argument, the folder is whichever
/// one argument doesn't start with `-`. Extended here for flags that take a
/// following value, since `--port` is space-separated rather than
/// `--flag=value`.
fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut folder: Option<String> = None;
    let mut port: Option<u16> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            flag @ ("--bind" | "--host" | "--announce-token") => {
                return Err(format!(
                    "error: moss-server is loopback-only; {flag} is not supported (see README)\n{}",
                    usage()
                ));
            }
            "--port" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("error: --port needs a number\n{}", usage()))?;
                port = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| format!("error: --port '{value}' is not a valid port\n{}", usage()))?,
                );
                i += 2;
            }
            a if a.starts_with('-') => return Err(format!("error: unknown option '{a}'\n{}", usage())),
            a => {
                if folder.is_some() {
                    return Err(format!("error: moss-server takes one folder\n{}", usage()));
                }
                folder = Some(a.to_string());
                i += 1;
            }
        }
    }

    match folder {
        Some(folder) => Ok(Args { folder, port }),
        None => Err(usage().to_string()),
    }
}

fn main() {
    // A release build without a seeded version panics at its first plugin check.
    moss_build::system::seed_app_version(env!("CARGO_PKG_VERSION"));
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", help_text());
        return;
    }
    let args = match parse_args(&argv) {
        Ok(a) => a,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1);
        }
    };

    // build.rs substitutes a placeholder for a missing `dist-browser/`
    // bundle so the crate still compiles in a fresh checkout; refuse to
    // bind and serve it rather than 200 a browser with no editor.
    if editor_routes::is_placeholder_bundle() {
        eprintln!(
            "moss-server was built without the editor bundle; run pnpm run build:browser and rebuild"
        );
        std::process::exit(2);
    }

    // Resolved once, up front, so the editor routes' token-file path and the
    // build pipeline's own folder_path name the same absolute root — the
    // pipeline normalizes its copy the same way internally
    // (ops::watch::headless::absolute_watch_root, not exported), so this is
    // idempotent on the value it hands back rather than a second opinion.
    let folder_path = canonicalize_folder(&args.folder);

    moss_build::ops::run_headless_build(moss_build::ops::HeadlessBuildRun {
        folder_path: folder_path.clone(),
        flags: moss_build::ops::BuildFlags {
            serve: true,
            watch: true,
            ..Default::default()
        },
        host_ports: Arc::new(|session| moss_build::cli::host::cli_host_ports(session)),
        serve: moss_build::ops::serve::HeadlessServe {
            host_routes: Some(editor_routes::editor_routes(&folder_path)),
            port_base: args.port,
            ..Default::default()
        },
        start_watch: Box::new(|session, plugins| {
            Box::pin(async move {
                moss_build::ops::watch::headless::start(
                    moss_build::ops::watch::headless::HeadlessWatchConfig {
                        folder_path: session.folder.to_string_lossy().into_owned(),
                        session,
                        host_ports: Arc::new(|s| moss_build::cli::host::cli_host_ports(s)),
                        plugins,
                    },
                )
                .await
            })
        }),
    })
}

fn canonicalize_folder(folder_arg: &str) -> String {
    let path = std::path::Path::new(folder_arg);
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| {
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                std::env::current_dir()
                    .unwrap_or_else(|_| std::path::PathBuf::from("."))
                    .join(path)
            }
        })
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plain_folder_keeps_every_flag_unset() {
        let parsed = parse_args(&args(&["my-vault"])).unwrap();
        assert_eq!(parsed.folder, "my-vault");
        assert_eq!(parsed.port, None);
    }

    #[test]
    fn port_parses() {
        let parsed = parse_args(&args(&["--port", "9000", "my-vault"])).unwrap();
        assert_eq!(parsed.port, Some(9000));
    }

    #[test]
    fn every_flag_that_widens_the_bind_is_refused() {
        for flag in [&["--bind", "0.0.0.0"][..], &["--host", "example.test"], &["--announce-token"]] {
            let mut argv = args(flag);
            argv.push("my-vault".to_string());
            let err = parse_args(&argv).unwrap_err();
            assert!(err.contains("is loopback-only"), "{flag:?} got: {err}");
        }
    }

    #[test]
    fn no_folder_is_a_usage_error() {
        let err = parse_args(&args(&["--port", "9000"])).unwrap_err();
        assert!(err.contains("Usage:"), "got: {err}");
    }
}
