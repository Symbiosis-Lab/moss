//! The editor shell this binary adds to the served router: `/__moss/editor/`
//! plus its two static bundles. Everything else — the site, the HTTP command
//! carrier at `/__moss/{invoke,read,mutate,events}` — is already
//! `moss_build::ops::serve`'s; this module only builds the three routes that
//! `ServeConfig::host_routes` merges into that router, before its
//! `ServeDir` fallback.

use axum::{
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use std::path::PathBuf;
use std::sync::Arc;

/// The shipping editor shell's own markup — the desktop app serves the exact
/// same file from `apps/desktop/app/editor/`. Embedded (not read at request
/// time) so a stale or missing frontend checkout fails compilation here,
/// pointing at this path, rather than 404ing on first request. The editor
/// script looks up a long list of element ids in this markup (nav chrome,
/// the CM6 mount point, the heading); serving a hand-written stand-in page
/// instead would boot a script with nowhere to mount.
const EDITOR_SHELL_TEMPLATE: &str = include_str!("../../../apps/desktop/app/editor/editor.html");

/// The browser build of the editor (`pnpm run build:browser` /
/// `scripts/build-browser-editor.mjs`), copied into `OUT_DIR` by
/// `build.rs` so a `dist-browser/`-less checkout still compiles: `build.rs`
/// substitutes a placeholder (see `PLACEHOLDER_MARKER`) when the real file
/// isn't there yet, rather than failing the build outright.
const EDITOR_JS: &str = include_str!(concat!(env!("OUT_DIR"), "/editor-main.js"));
const EDITOR_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/editor.css"));

/// Keep in sync with the identical literal in `build.rs`.
const PLACEHOLDER_MARKER: &str = "__MOSS_SERVER_MISSING_BROWSER_BUNDLE__";

/// True once either embedded file is `build.rs`'s stand-in for a missing
/// `dist-browser/` bundle rather than a real `pnpm run build:browser`
/// output. `main` checks this before binding and refuses to run on it —
/// serving the placeholder would 200 a browser with no editor.
pub fn is_placeholder_bundle() -> bool {
    is_placeholder(EDITOR_JS) || is_placeholder(EDITOR_CSS)
}

fn is_placeholder(bundle: &str) -> bool {
    bundle.contains(PLACEHOLDER_MARKER)
}

/// Build the three `/__moss/editor/*` routes. `folder_path` must be the same
/// absolute vault root the pipeline builds (the binary resolves it once,
/// before constructing either), so the token path below agrees with where
/// the carrier actually publishes it. The token file is read on every shell
/// request, not captured: the router is built before the carrier writes it.
pub fn editor_routes(folder_path: &str) -> Router {
    let token_path: Arc<PathBuf> = Arc::new(moss_build::ops::serve::carrier_token::token_path(
        std::path::Path::new(folder_path),
    ));
    Router::new()
        .route("/__moss/editor/", get(serve_shell))
        .route("/__moss/editor/editor-main.js", get(serve_js))
        .route("/__moss/editor/editor.css", get(serve_css))
        .with_state(token_path)
}

/// Serves the shell HTML with the session token set on `window` before any
/// script runs, the two asset URLs pointed at the routes below instead of
/// the desktop app's relative `editor.css` / `editor-main.ts`, and without the
/// desktop's slot fills, which this host has none of. Any script on
/// the site's origin can read this page, so the token is exposed to the
/// site's own scripts (see `main.rs`).
async fn serve_shell(State(token_path): State<Arc<PathBuf>>) -> Response {
    let token = match std::fs::read_to_string(token_path.as_path()) {
        Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "moss-server: session token not published yet",
            )
                .into_response();
        }
    };
    // Minted per server start, not per page load: `no-store` keeps a cached
    // shell from handing a later tab a stale token after a restart.
    ([("cache-control", "no-store")], Html(shell_html(&token))).into_response()
}

fn shell_html(token: &str) -> String {
    let head_script = format!("\n  <script>window.__MOSS_HTTP_TOKEN__ = {token:?};</script>");
    EDITOR_SHELL_TEMPLATE
        .replacen("<head>", &format!("<head>{head_script}"), 1)
        .replace("href=\"editor.css\"", "href=\"/__moss/editor/editor.css\"")
        .replace("src=\"editor-main.ts\"", "src=\"/__moss/editor/editor-main.js\"")
        .replace("<script type=\"module\" src=\"../platform/desktop-host.ts\"></script>", "")
}

async fn serve_js() -> impl IntoResponse {
    ([("content-type", "text/javascript; charset=utf-8")], EDITOR_JS)
}

async fn serve_css() -> impl IntoResponse {
    ([("content-type", "text/css; charset=utf-8")], EDITOR_CSS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACEHOLDER_SAMPLE: &str = "/* __MOSS_SERVER_MISSING_BROWSER_BUNDLE__ */\n";
    const REAL_BUNDLE_SAMPLE: &str = "(function(){console.log('editor ready');})();\n";

    /// The shell is the desktop's editor.html text-rewritten; a page change that
    /// a rewrite no longer matches would ship the desktop's sources to a browser.
    #[test]
    fn the_shell_loads_only_the_served_bundle() {
        let html = shell_html("t0k");
        assert!(html.contains(r#"src="/__moss/editor/editor-main.js""#), "{html}");
        assert!(html.contains(r#"href="/__moss/editor/editor.css""#), "{html}");
        for desktop_only in [r#"src="editor-main.ts""#, r#"src="../platform/desktop-host.ts""#, r#"href="editor.css""#] {
            assert!(!html.contains(desktop_only), "{desktop_only} left in the shell");
        }
    }

    #[test]
    fn detects_build_rs_placeholder() {
        assert!(is_placeholder(PLACEHOLDER_SAMPLE));
    }

    #[test]
    fn does_not_flag_a_real_bundle() {
        assert!(!is_placeholder(REAL_BUNDLE_SAMPLE));
    }
}
