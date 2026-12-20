//! Axum router construction and server spawn for the preview server.
//!
//! Builds the single dynamic-directory Axum router used by both GUI mode
//! (zero-flicker rebuild) and CLI mode (static path). Handles asset placeholder
//! injection, conditional-request stripping, and the HTML 404 fallback that keeps
//! the iframe-bridge script alive on missing pages.

use super::asset_rewriter;
use super::content_wrapper;
use super::iframe_bridge::inject_iframe_bridge;
use super::image_original;
use super::ownership;
use super::placeholder::{handle_asset_request, is_image_variant_url, pending_image_response};
use super::port::{verify_server_ready, MOSS_HEALTH_PATH};
use axum::{
    body::Body,
    http::{self, Request},
    middleware,
    response::Response,
    routing::get,
    Router,
};
use moss_core::media::html_escape;
use std::sync::Arc;
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

/// `/__moss/source/*path` — serve a project-scoped SOURCE file over HTTP.
///
/// The vault root is the folder the server's cell names.
///
/// `path` arrives percent-DECODED (axum's `Path` extractor decodes once), which
/// is what [`serve_source_asset`] expects and matches what the Tauri scheme
/// hands it. Do not decode again — `resolve_scoped` is the containment check,
/// and a second decode would hand it a different string than the one that was
/// checked.
pub(super) async fn source_asset_route(
    site_dir_state: crate::moss_paths::ServedCell,
    path: String,
    query: Option<String>,
) -> Response {
    use crate::editor::source_asset::{serve_source_asset, SourceAssetResponse};

    let vault = match site_dir_state.read() {
        Ok(served) => served.folder.clone(),
        Err(_) => return dress(SourceAssetResponse::not_found()),
    };
    dress(serve_source_asset(vault.path(), &path, query.as_deref()).await)
}

/// `/__moss/page/<source path>` redirects to the page that source file builds
/// to, so a host that embeds the preview can follow the file its editor has
/// open without knowing how moss names pages. A page's address is not secret
/// (the page itself is served without a token), so this route takes none. A
/// path that leaves the folder, a file with no page and a page not built yet
/// all get the same bare 404.
pub(super) async fn page_for_source_route(
    site_dir_state: crate::moss_paths::ServedCell,
    path: String,
) -> Response {
    let inside_folder = std::path::Path::new(&path).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    let page = site_dir_state.read().ok().map(|s| s.clone()).filter(|_| inside_folder).and_then(|served| {
        crate::editor::resolve::links::resolve_url_for_file_inner(&path, served.folder.path(), &served.dir).ok()?
    });
    use axum::response::IntoResponse;
    match page {
        Some(url) => axum::response::Redirect::temporary(&url).into_response(),
        None => http::StatusCode::NOT_FOUND.into_response(),
    }
}

/// A file under the search mount, from the bundle the last settle published.
///
/// The search panel loads `pagefind.js`, then the entry, on its first search
/// after a page load or a morph, and that load settles the index first, so the
/// search finds the edit on screen. A build or a seal still running (about a
/// second) is waited out, since the edit only reaches the seal's lane when it
/// ends. A picture or video batch is not: the newest bundle answers at once and
/// the settle runs behind it, so a search never waits on pictures. With no
/// bundle yet there is nothing to answer with, and the settle is awaited.
///
/// The delta's mount is answered from what that settle left, without another.
async fn search_bundle_file(
    served: &crate::moss_paths::Served,
    session: Option<&Arc<crate::system::folder_session::FolderSession>>,
    normalized: &str,
) -> Option<std::path::PathBuf> {
    use crate::build::feeds::search_lane;
    use crate::build::served_path::ServedPath;
    let vault = &served.folder;
    let mp = crate::moss_paths::MossPaths::new(vault.path());
    if let Some(rel) = normalized.strip_prefix(ServedPath::search_delta_mount_url().trim_start_matches('/')) {
        return search_lane::held_delta_file(&mp, rel);
    }
    let rel = normalized.strip_prefix(ServedPath::search_mount_url().trim_start_matches('/'))?;
    if matches!(rel, "pagefind.js" | "pagefind-entry.json") && search_lane::enabled_for(&mp) {
        let session = session.cloned().or_else(|| crate::system::folder_session::registry().current().filter(|s| s.folder == vault.path()));
        let settling = mp.clone();
        let settle = async move { search_lane::settle_preview(&settling).await };
        let converting = || session.as_ref().is_some_and(|s| s.is_converting());
        if converting() && search_lane::held_file(&mp, rel).is_some() {
            tokio::spawn(settle);
        } else {
            let started = std::time::Instant::now();
            while session.as_ref().is_some_and(|s| s.has_ui_bound()) && !converting() && started.elapsed() < SEARCH_WAITS_FOR_A_BUILD {
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            }
            settle.await;
        }
    }
    search_lane::held_file(&mp, rel)
}

/// How long a search waits for a running build before indexing what is
/// current: longer than a full render of a large site, short of a hung tab.
const SEARCH_WAITS_FOR_A_BUILD: std::time::Duration = std::time::Duration::from_secs(15);

/// The file at `normalized`: the search mount from the newest bundle, the rest
/// from the served tree.
async fn serve_file(
    served: &crate::moss_paths::Served,
    session: Option<&Arc<crate::system::folder_session::FolderSession>>,
    normalized: &str,
    request: Request<Body>,
) -> Result<Response<tower_http::services::fs::ServeFileSystemResponseBody>, std::convert::Infallible> {
    match search_bundle_file(served, session, normalized).await {
        Some(held) => ServeFile::new(held).oneshot(request).await,
        None => ServeDir::new(&served.dir).oneshot(request).await,
    }
}

/// The source-asset core's answer as an axum response, with every header the core names.
fn dress(r: crate::editor::source_asset::SourceAssetResponse) -> Response {
    let mut response = Response::builder().status(r.status);
    for (name, value) in r.headers() {
        response = response.header(name, value);
    }
    response.body(Body::from(r.body)).expect("status and headers come from the core and are valid")
}

/// A page for a request `ServeDir` could not answer because the file's bytes
/// are still in the cloud. `None` for every other failure — the caller then
/// passes `ServeDir`'s own response through unchanged.
///
/// `.moss/build.nosync/` lives inside the user's vault, so the sync client is free to
/// evict moss's own output. When it does, `ServeDir`'s read fails with
/// `EDEADLK` and tower-http renders that as a bodyless 500: a white void, and
/// no `<html>` for `inject_iframe_bridge` to attach the navigation bridge to.
/// This says what actually happened, asks for the file back, and reloads on a
/// short timer so the page appears on its own when the download lands — no
/// shell wiring, and correct even if the user opened the preview in a browser.
fn cloud_offline_response(
    current_dir: &std::path::Path,
    path: &str,
    status: http::StatusCode,
) -> Option<Response<Body>> {
    if status != http::StatusCode::INTERNAL_SERVER_ERROR {
        return None;
    }
    let encoded = path.trim_start_matches('/');
    let relative = urlencoding::decode(encoded)
        .map(|s| s.into_owned())
        .unwrap_or_else(|_| encoded.to_string());
    let joined = current_dir.join(&relative);
    // Resolve the URL to the file ServeDir would actually have opened. `/` and
    // `/about/` name directories, and `is_still_in_the_cloud` is false for
    // anything that is not a regular file — so checking the joined path alone
    // answered "not evicted" for every page on the site, including the home
    // page, and passed the bodyless 500 straight through. That is the single
    // most likely way for a user to meet this function.
    let disk = if joined.is_dir() || relative.is_empty() || relative.ends_with('/') {
        joined.join("index.html")
    } else {
        joined
    };
    if !crate::build::icloud::is_still_in_the_cloud(&disk) {
        return None;
    }
    crate::build::cloud_readiness::request_download_foreground(&disk);
    Response::builder()
        // 503, not 500: the page is temporarily unavailable and will come
        // back, which is exactly what this status means.
        .status(http::StatusCode::SERVICE_UNAVAILABLE)
        .header("content-type", "text/html; charset=utf-8")
        .header("cache-control", "no-store")
        .header("retry-after", "2")
        .body(Body::from(format!(
            concat!(
                "<!DOCTYPE html>\n",
                "<html><head><meta charset=\"UTF-8\">",
                "<meta http-equiv=\"refresh\" content=\"2\">",
                "<title>Downloading…</title>\n",
                "<style>body{{font-family:system-ui,sans-serif;display:flex;",
                "align-items:center;justify-content:center;min-height:80vh;color:#888}}",
                ".msg{{text-align:center;max-width:32rem}}p{{margin:.5rem 0 0}}",
                "code{{color:#666}}</style>\n",
                "</head><body><div class=\"msg\"><p>Downloading this page from the cloud.</p>",
                "<p><code>{}</code></p></div></body></html>",
            ),
            html_escape(&relative)
        )))
        .ok()
}

/// "Is this source file cloud-evicted (data not present locally)?"
///
/// A function pointer rather than a direct call so the passthrough's
/// evicted branch is reachable from a test on a platform where no sync client
/// sets a stat-time bit. `icloud::is_evicted` is an `lstat` on macOS/Windows and
/// a hard `false` everywhere else, which would otherwise leave the branch — the
/// one that stops a truncated 200 reaching a `<picture>` — provable only by
/// reading it. Injected at construction, so there is no global to race.
pub type EvictedProbe = fn(&std::path::Path) -> bool;

/// Everything one preview-server start needs, as plain constructor values —
/// the single entry shape [`start_server`] takes. [`ServeConfig::new`] fills
/// the defaults every production caller wants (the real eviction probe, no
/// registry, no carrier); the port base is resolved by the caller — see
/// [`super::port::env_port_base`] — and callers override other fields with
/// struct-update syntax.
pub struct ServeConfig {
    /// Shared live directory pointer. The build atomically switches it during
    /// rebuilds (zero-flicker), and every request re-reads it.
    pub site_dir_cell: crate::moss_paths::ServedCell,
    /// When present, the server serves SVG placeholders (and source
    /// passthrough) for assets still being processed.
    pub asset_registry: Option<Arc<crate::types::assets::AssetRegistry>>,
    /// The folder's open session, which a search waits on while a build
    /// runs. Absent, the open session is used when it is this folder's.
    pub session: Option<Arc<crate::system::folder_session::FolderSession>>,
    /// When present, mounts the `/__moss/{invoke,read,mutate,events}` HTTP
    /// command carrier; absent ⇒ the routes do not exist (404, never a gate).
    pub invoke: Option<super::invoke::InvokeCtx>,
    /// First port of the upward scan. Written only by [`Self::new`].
    pub start_port: u16,
    /// Cloud-eviction probe. Only a test passes anything but the real one —
    /// see [`EvictedProbe`] for why the branch it guards cannot otherwise be
    /// reached on a Linux CI box.
    pub is_evicted: EvictedProbe,
    /// Which kind of host is starting this server, recorded in the folder's
    /// [`super::ownership::OwnerRecord`]. [`Self::new`] defaults this to
    /// [`super::ownership::HostKind::Cli`] — every caller in this crate is
    /// moss-cli or a test standing in for it; the desktop app's `launch_server`
    /// impl (app crate, not a call site here) overrides it to `Desktop` via
    /// struct-update syntax, the same way it already would `invoke`.
    pub kind: super::ownership::HostKind,
    /// What to do when another process serves the folder.
    pub on_conflict: super::ownership::OnConflict,
    /// Fires on an admitted `POST /__moss/yield` — see `super::yield_route`.
    pub yield_notify: Arc<tokio::sync::Notify>,
    /// Routes an embedding host contributes. A host route wins over a site
    /// file at the same path, sits behind the trust boundary, and gets none
    /// of the site's content layers (bridge injection, wrapping, asset
    /// rewriting). `None` merges nothing.
    pub host_routes: Option<Router>,
    /// Optional UI listener, isolated from author scripts on the preview origin.
    pub ui: Option<super::ui::UiOriginConfig>,
}

impl ServeConfig {
    /// Defaults for everything but the two things every caller must decide:
    /// the site-dir cell and the first port of the scan. Callers resolve the
    /// port base *before* construction (tests pass a literal; the app passes
    /// [`super::port::env_port_base`]) so building a config never reads the
    /// environment.
    pub fn new(site_dir_cell: crate::moss_paths::ServedCell, start_port: u16) -> Self {
        Self {
            site_dir_cell,
            asset_registry: None,
            session: None,
            invoke: None,
            start_port,
            is_evicted: crate::build::icloud::is_evicted,
            kind: super::ownership::HostKind::Cli,
            on_conflict: super::ownership::OnConflict::Refuse,
            yield_notify: Arc::new(tokio::sync::Notify::new()),
            host_routes: None,
            ui: None,
        }
    }
}

/// Build the router (optionally with the HTTP command carrier) and spawn the
/// listener loops. Returns the preview port, optional UI port, and one shutdown
/// sender for both origins.
///
/// The server can start even for empty folders (no index.html): `ServeDir`
/// returns 404 for missing files, which lets plugins with `before_build` hooks
/// download content that a subsequent rebuild turns into pages.
pub async fn start_server(
    config: ServeConfig,
) -> Result<(u16, Option<u16>, tokio::sync::oneshot::Sender<()>), String> {
    if let Some(ui) = &config.ui {
        ui.validate(&config.site_dir_cell.read().map_err(|_| "serve directory lock poisoned")?.dir)?;
    }
    // === SETUP PHASE ===
    // Note: We don't check for index.html here - the server can start even for empty folders.
    // ServeDir will return 404 for missing files, and when content is generated (e.g., by
    // a before_build plugin), the file watcher will trigger a rebuild and index.html will exist.

    // Bind BOTH IPv4 + IPv6 loopback up-front. This is the authoritative
    // collision check: the bind itself is the source of truth for "is this
    // port free?", which closes the TOCTOU window that an earlier
    // `is_port_available()` → `bind` sequence used to leave open (a foreign
    // server could slip in between the probe and the bind, leaving moss with
    // a useless half-bind and a confusing "server failed readiness check"
    // error). If neither stack can be bound at any port in the scan range,
    // we return Err synchronously, before spawning anything.
    let (port, listener_v4, listener_v6) =
        super::port::bind_preview(config.start_port, config.ui.as_ref().is_some_and(|ui| ui.public_url.is_some())).await?;

    let ui_listener = super::ui::bind(&config, port).await?;
    let ui_port = ui_listener.as_ref().map(|listener| listener.port);

    let mint_routes = super::ui::routes::preview_mint_router(&config, ui_port);

    let ServeConfig {
        site_dir_cell: site_dir_state,
        asset_registry,
        session,
        invoke: invoke_ctx,
        is_evicted,
        kind,
        on_conflict,
        yield_notify,
        host_routes,
        ..
    } = config;
    let origins = Arc::new(super::trust_boundary::Admission::new(port, config.ui.as_ref(), invoke_ctx.clone().map(|ctx| (ctx, site_dir_state.clone()))));

    // Create shutdown channel for graceful server termination
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

    // === EXECUTION PHASE ===
    // Start server in background with dynamic directory resolution

    // Build the router (shared between both code paths)
    //
    // `/__moss/source/*path` is the HTTP mount of the SAME source-asset core the
    // `moss-source://` Tauri scheme uses (`editor::source_asset_protocol::serve_source_asset`).
    // One implementation, two carriers — not two implementations kept in step by a test.
    // It exists so a host with no custom-scheme support (a browser, an Obsidian
    // pane) can still render the editor's SOURCE assets, which come from the
    // vault, or for a raster image from its built rung (`editor::source_asset`).
    //
    // Internal moss endpoints live under the `/__moss_*` namespace. They MUST
    // be registered as explicit `.route(...)` entries BEFORE the
    // `.fallback(ServeDir)` so a user file at the same path cannot shadow
    // them. Add future moss-internal HTTP endpoints under this prefix,
    // following the same ordering rule.
    let build_router = |session: Option<Arc<crate::system::folder_session::FolderSession>>,
                        state: crate::moss_paths::ServedCell,
                        registry: Option<Arc<crate::types::assets::AssetRegistry>>,
                        invoke: Option<super::invoke::InvokeCtx>,
                        is_evicted: EvictedProbe,
                        host_routes: Option<Router>,
                        origins: Arc<super::trust_boundary::Admission>| {
        let state_for_viewed = state.clone();
        let registry_for_layer = registry.clone();
        // The `/__moss_health/` route is registered BEFORE `.fallback()` so it
        // always wins over `ServeDir`. The endpoint emits a moss-specific JSON
        // body that `verify_server_ready` checks before accepting a port as
        // moss-owned.
        let state_for_source = state.clone();
        let state_for_health = state.clone();
        let mut router = Router::new()
            .route(
                MOSS_HEALTH_PATH,
                get(move || {
                    let site_dir = state_for_health.clone();
                    async move { super::port::moss_health_handler(site_dir).await }
                }),
            )
            .route(
                "/__moss/source/*path",
                get(move |axum::extract::Path(p): axum::extract::Path<String>, axum::extract::RawQuery(query): axum::extract::RawQuery| {
                    source_asset_route(state_for_source.clone(), p, query)
                }),
            )
            .route("/__moss/page/*path", get({
                let site_dir = state.clone();
                move |axum::extract::Path(p): axum::extract::Path<String>| page_for_source_route(site_dir.clone(), p)
            }))
            // Preview-only comment stub: answers the comment list read and the
            // form's POST in Artalk's shape without real-server traffic.
            // Registered before .fallback() so a user file cannot shadow it.
            // The serve-time shim (comment-preview-shim.js) rewrites the
            // form's data-server-url to "/__moss/comments"; the client then
            // POSTs to `/__moss/comments/api/v2/comments`.
            .route(
                "/__moss/comments/api/v2/comments",
                axum::routing::post(super::comment_stub::handle_comment_stub)
                    .get(super::comment_stub::handle_comment_list_stub),
            )
            .route("/__moss/reload", get(super::events::handle_reload))
            // Unconditional like health/source/comments — see `yield_route`.
            .route(
                "/__moss/yield",
                axum::routing::post({
                    let (site_dir, invoke, notify) =
                        (state.clone(), invoke.clone(), yield_notify.clone());
                    move |r: Request<Body>| async move {
                        super::yield_route::handle_yield(invoke, site_dir, kind, notify, r).await
                    }
                }),
            )
            // Unconditional like health/source/comments/yield, but the
            // one mutating infrastructure route — see `upload_route`. The gate
            // runs INSIDE the handler (same `carrier_token::admit` the
            // mutation carrier uses) rather than as a `route_layer`, because
            // it must stay in front of the multipart body: an unadmitted
            // caller's upload is refused before a single byte of it is parsed.
            // The `.layer(...)` below is attached to THIS route's own method
            // router, not via a trailing `route_layer` — `Router::route_layer`
            // applies to every route added so far in the chain, not just the
            // last one, so a trailing call here would have raised every
            // earlier `/__moss/*` route's body cap too. `upload_route::TOTAL_MAX_UPLOAD_BYTES`
            // replaces axum's 2 MiB default for this route alone;
            // `upload_route::MAX_UPLOAD_PART_BYTES` is the real, smaller limit,
            // enforced per part while streaming.
            .route(
                "/__moss/upload",
                axum::routing::post({
                    let (site_dir, invoke) = (state.clone(), invoke.clone());
                    move |r: Request<Body>| async move {
                        super::upload_route::handle_upload(invoke, site_dir, r).await
                    }
                })
                .layer(axum::extract::DefaultBodyLimit::max(
                    super::upload_route::TOTAL_MAX_UPLOAD_BYTES,
                )),
            );

        if let Some(mint) = mint_routes.clone() { router = router.merge(mint); }

        // Read-only HTTP command carrier (`POST /__moss/invoke/*cmd`). Registered
        // BEFORE `.fallback()` (same `/__moss/` ordering rule) and only when a
        // carrier context was threaded in — an absent carrier means the route
        // does not exist (404), never a runtime gate. It inherits the outermost
        // `validate_host_origin` layer and the loopback bind added below, so it
        // needs no auth of its own. See `super::invoke`.
        if let Some(ctx) = invoke {
            // Three carriers share one InvokeCtx (one vault-bound session: the
            // project root and the token that unlocks it, replaced together on
            // a folder switch): read-only (`/__moss/invoke`, token-FREE),
            // authed-read (`/__moss/read`, token-GATED), and mutation
            // (`/__moss/mutate`, token-GATED). The gates bind and compare at
            // request time, never at router-build time, and hand the admitted
            // session to the handler as a request extension — so a folder
            // switch retires the previous vault's token immediately and no
            // request straddles two vaults. Clone what each route needs
            // BEFORE the closures consume their copies.
            let gate_for_read = (ctx.clone(), state.clone());
            let gate_for_mutate = (ctx.clone(), state.clone());
            let gate_for_events = (ctx.clone(), state.clone());
            let ctx_for_invoke = ctx;
            let state_for_invoke = state.clone();

            router = router
                .route(
                    "/__moss/invoke/*cmd",
                    axum::routing::post(
                        move |axum::extract::Path(cmd): axum::extract::Path<String>,
                              axum::Json(args): axum::Json<serde_json::Value>| {
                            let ctx = ctx_for_invoke.clone();
                            let site_dir = state_for_invoke.clone();
                            async move {
                                super::invoke::handle_invoke(ctx, site_dir, cmd, args).await
                            }
                        },
                    ),
                )
                .route(
                    "/__moss/read/*cmd",
                    axum::routing::post(
                        |session: axum::Extension<Arc<super::invoke::Session>>,
                         axum::extract::Path(cmd): axum::extract::Path<String>,
                         axum::Json(args): axum::Json<serde_json::Value>| async move {
                            super::invoke::handle_authed_read(session, cmd, args).await
                        },
                    )
                    // SAME token gate as the mutation route: booting the editor is
                    // a session-scoped capability. `route_layer` runs after the
                    // outer trust boundary and method routing (foreign Origin →
                    // 403, GET → 405), then this → 401 / 415.
                    .route_layer(middleware::from_fn(move |request, next| {
                        let (ctx, site_dir) = gate_for_read.clone();
                        async move { super::carrier_token::require_carrier_token(ctx, site_dir, request, next).await }
                    })),
                )
                .route(
                    "/__moss/mutate/*cmd",
                    axum::routing::post(
                        |session: axum::Extension<Arc<super::invoke::Session>>,
                         axum::extract::Path(cmd): axum::extract::Path<String>,
                         axum::Json(args): axum::Json<serde_json::Value>| async move {
                            super::invoke::handle_mutate(session, cmd, args).await
                        },
                    )
                    // Token + content-type gate on the mutation route ONLY.
                    // `route_layer` runs after the outer trust boundary and after
                    // method routing, so: foreign Origin → 403, GET → 405, then
                    // this → 401 (bad token) / 415 (wrong media type).
                    .route_layer(middleware::from_fn(move |request, next| {
                        let (ctx, site_dir) = gate_for_mutate.clone();
                        async move { super::carrier_token::require_carrier_token(ctx, site_dir, request, next).await }
                    })),
                )
                // The event carrier: one long-lived SSE stream carrying the
                // same typed bus the desktop frontend gets over Tauri IPC.
                // Token-gated like `/__moss/read` — these events describe the
                // vault — but with the media-type half of that gate dropped,
                // since a GET has no body. See `super::events`.
                .route(
                    "/__moss/events",
                    axum::routing::get(super::events::handle_events).route_layer(
                        middleware::from_fn(move |request, next| {
                            let (ctx, site_dir) = gate_for_events.clone();
                            async move { super::carrier_token::require_carrier_token_only(ctx, site_dir, request, next).await }
                        }),
                    ),
                );
        }

        let site = router
            .fallback(move |request: Request<Body>| {
                let state = state.clone();
                let session = session.clone();
                let registry = registry.clone();
                async move {
                    // Read current directory from shared state
                    // This is the key to zero-flicker: we resolve the path on each request
                    let served = state.read().unwrap().clone();
                    if let Some(expected) = request.extensions().get::<super::iframe_bridge::RetryFolder>() {
                        if expected.0 != served.folder { return axum::response::IntoResponse::into_response(http::StatusCode::CONFLICT); }
                    }
                    let current_dir = served.dir.clone();
                    let path = request.uri().path().to_string();
                    let encoded = path.trim_start_matches('/');
                    let normalized = urlencoding::decode(encoded)
                        .map(|s| s.into_owned())
                        .unwrap_or_else(|_| encoded.to_string());
                    // Service directories hold what only the host reads, such as a list's addresses.
                    if crate::build::emit::members::is_service_path(&normalized) {
                        return axum::response::IntoResponse::into_response(axum::http::StatusCode::NOT_FOUND);
                    }
                    // While `current` serves an older page, a missing image is
                    // answered from that generation first. What it cannot
                    // answer falls through to the registry: the page on screen
                    // may come from a newer render whose pictures it never held.
                    let valid_image = is_image_variant_url(&normalized)
                        .then(|| crate::build::served_path::ServedPath::from_source(&normalized).ok())
                        .flatten().filter(|served| served.as_str() == normalized);
                    let serves_current = valid_image.is_some()
                        && image_original::serves_current(&served);
                    let image_output = valid_image.as_ref().map(|served| current_dir.join(served.as_str()));
                    if serves_current && image_output.as_ref().is_some_and(|output|
                        !output.exists() || crate::build::icloud::is_still_in_the_cloud(output)) {
                        if let Some(original) = image_original::recorded_original(&served, &normalized).await {
                            return original.serve(request, is_evicted)
                                .await.unwrap_or_else(pending_image_response);
                        }
                        if let Some(original) = image_original::original_in_served_root(&current_dir, &normalized) {
                            return image_original::serve_original(&original, request, is_evicted)
                                .await.unwrap_or_else(pending_image_response);
                        }
                        if let Some(output) = image_output.as_ref().filter(|output|
                            crate::build::icloud::is_still_in_the_cloud(output)) {
                            return image_original::serve_original(output, request, is_evicted)
                                .await.unwrap_or_else(pending_image_response);
                        }
                    }

                    // The registry serves original images while they arrive
                    // and keeps video placeholders during processing.
                    if let Some(ref reg) = registry {
                        // SOURCE PASSTHROUGH (instant sharp preview).
                        //
                        // The rule: **the preview shows the author their real
                        // file.** For a promised-but-not-yet-encoded variant URL
                        // (image webp/avif or video mp4) whose encoded output is
                        // not yet on disk, serve the FULL ORIGINAL source bytes.
                        // Not a blurred LQIP — that is a PUBLISHED-site
                        // technique, aimed at a visitor waiting on a network, and
                        // it is exactly wrong here: an author looking at their
                        // photo to judge it cannot tell a low-quality stand-in
                        // from a badly-encoded result. `ServeFile` is Range-aware
                        // → video seeking + Content-Length. This takes PRECEDENCE
                        // over the Pending placeholder branch below, and that
                        // order is the rule, not an accident.
                        //
                        // Path-traversal-safe: `src_abs` is a pre-registered
                        // absolute path (set in the same set_pending loop), never
                        // client-joined. A terminally FAILED variant is EXCLUDED
                        // so its warning SVG (handle_asset_request) still wins —
                        // the encode failure stays visible.
                        let is_failed = matches!(
                            reg.get(&normalized),
                            Some(crate::types::assets::AssetState::Failed(_))
                        );
                        if !is_failed && !current_dir.join(&normalized).exists() {
                            if let Some(src_abs) = reg.source_passthrough(&normalized) {
                                if is_image_variant_url(&normalized) {
                                    return image_original::serve_original(&src_abs, request, is_evicted)
                                        .await.unwrap_or_else(pending_image_response);
                                }
                                // A cloud-evicted original is NOT servable, and
                                // finding that out from `ServeFile` is too late:
                                // it opens the file (a plain `open` succeeds
                                // under the dataless-fail-fast policy), sizes it
                                // from `stat`, and returns 200 with a streaming
                                // body that then dies mid-read on `EDEADLK`. A
                                // truncated 200 on a chosen `<source>` is as
                                // unrecoverable as the 404 the promise model forbids. The
                                // `SF_DATALESS` bit is an `lstat` — no download,
                                // no block — so ask before opening and let the
                                // placeholder handler stand in until the
                                // download lands (false on Linux, where no
                                // sync client sets a stat-time bit).
                                if is_evicted(&src_abs) {
                                    crate::build::cloud_readiness::request_download_foreground(
                                        &src_abs,
                                    );
                                    log::debug!(
                                        "[preview] source passthrough for {} skipped — {} is cloud-evicted",
                                        normalized,
                                        src_abs.display()
                                    );
                                    return handle_asset_request(&path, reg, &current_dir)
                                        .unwrap_or_else(pending_image_response);
                                }
                                // Strip conditional headers so we always return a
                                // fresh 200/206 with the real bytes (mirrors the
                                // ServeDir path below).
                                let (mut parts, body) = request.into_parts();
                                parts.headers.remove(http::header::IF_MODIFIED_SINCE);
                                parts.headers.remove(http::header::IF_NONE_MATCH);
                                let request = Request::from_parts(parts, body);
                                match ServeFile::new(&src_abs).oneshot(request).await {
                                    Ok(resp) if resp.status().is_success() => {
                                        // These bytes are a STAND-IN that a later
                                        // request at this same URL must not get.
                                        // The encoder lands the real variant
                                        // seconds later and the bridge re-fetches
                                        // the URL; without this header the
                                        // browser is free to keep the original,
                                        // because `ServeFile` dates its
                                        // `Last-Modified` from the SOURCE file —
                                        // a photo shot last year earns a
                                        // heuristic freshness lifetime of weeks
                                        // (RFC 9111 § 4.2.2), so the swap never
                                        // happens and the preview shows the
                                        // uncompressed original until a reload.
                                        let mut resp = resp.map(Body::new);
                                        resp.headers_mut().insert(
                                            http::header::CACHE_CONTROL,
                                            http::HeaderValue::from_static(
                                                "no-cache, no-store, must-revalidate",
                                            ),
                                        );
                                        return resp;
                                    }
                                    // A video source cannot be read. Keep its
                                    // registry placeholder without making a
                                    // synchronous materialization call here.
                                    _ => {
                                        log::debug!(
                                            "[preview] source passthrough for {} could not read {} — \
                                             serving a placeholder until the encode lands",
                                            normalized,
                                            src_abs.display()
                                        );
                                        return handle_asset_request(&path, reg, &current_dir)
                                            .unwrap_or_else(pending_image_response);
                                    }
                                }
                            }
                        }

                        if let Some(response) = handle_asset_request(&path, reg, &current_dir) {
                            return response;
                        }
                    }

                    // Strip conditional request headers to prevent 304 Not Modified responses.
                    // This is critical because:
                    // 1. 304 responses have no body, so bridge script can't be injected
                    // 2. Without bridge script, navigation events aren't sent
                    // 3. Preview mode needs fresh content on every request
                    let (mut parts, body) = request.into_parts();
                    parts.headers.remove(http::header::IF_MODIFIED_SINCE);
                    parts.headers.remove(http::header::IF_NONE_MATCH);
                    let frame = parts.method == http::Method::GET && super::iframe_bridge::has_shell_marker(parts.uri.query());
                    let request = Request::from_parts(parts, body);

                    match serve_file(&served, session.as_ref(), &normalized, request).await {
                        Ok(response) => {
                            if response.status() == http::StatusCode::NOT_FOUND {
                                super::log_preview_404(&served, &path);
                                // Return a proper HTML 404 page so the iframe-bridge
                                // middleware can inject its script and keep navigation alive.
                                // Without this, the iframe gets a bare 404 with no body,
                                // the bridge script isn't injected, and navigation is dead.
                                Response::builder()
                                    .status(404)
                                    .header("content-type", "text/html; charset=utf-8")
                                    .body(Body::from(format!(
                                        concat!(
                                            "<!DOCTYPE html>\n",
                                            // `moss-not-found` is the machine-readable marker the
                                            // iframe-bridge reports back to the shell so it can
                                            // distinguish this synthetic 404 from a real page
                                            // titled "Not Found" — drives the rename 404-retry
                                            // (preview-actions.ts `decideRenameRetry`). Do not
                                            // rename without updating the bridge + retry consumer.
                                            "<html><head><meta charset=\"UTF-8\">",
                                            "<meta name=\"moss-not-found\" content=\"1\">",
                                            "<title>Not Found</title>\n",
                                            "<style>body{{font-family:system-ui,sans-serif;display:flex;",
                                            "align-items:center;justify-content:center;min-height:80vh;color:#888}}",
                                            ".msg{{text-align:center}}h1{{font-size:4rem;margin:0;font-weight:200}}",
                                            "p{{margin:.5rem 0 0}}</style>\n",
                                            "</head><body><div class=\"msg\"><h1>404</h1><p>{}</p></div></body></html>",
                                        ),
                                        html_escape(&path)
                                    )))
                                    .unwrap()
                            } else {
                                // `ServeDir` turns every non-NotFound io error into a
                                // bodyless 500 — including the `EDEADLK` a page gets when
                                // the cloud has evicted moss's own build output, which is
                                // possible because `.moss/build.nosync/` lives inside the user's
                                // vault. A bodyless 500 renders as a white void with no
                                // bridge script injected, so navigation dies with it.
                                match cloud_offline_response(&current_dir, &path, response.status()) {
                                    Some(offline) => offline,
                                    None => {
                                        let mut response = response.map(Body::new);
                                        if frame && response.status() == http::StatusCode::OK {
                                            super::iframe_bridge::track_frame(&mut response, state, served, normalized);
                                        }
                                        response
                                    }
                                }
                            }
                        },
                        Err(_) => Response::builder().status(500).body(Body::empty()).unwrap(),
                    }
                }
            })
            .layer(middleware::from_fn(content_wrapper::wrap_non_html_content))
            .layer({
                let registry = registry_for_layer.clone();
                middleware::from_fn(move |request, next| {
                    let registry = registry.clone();
                    async move {
                        match registry {
                            Some(reg) => asset_rewriter::rewrite_ready_assets(request, next, reg).await,
                            None => Ok(next.run(request).await),
                        }
                    }
                })
            })
            .layer(middleware::from_fn(inject_iframe_bridge));

        // Host routes join after the site's content layers, so a host's own
        // pages get no bridge script (whose plain-tab reload would reload the
        // host's page on every save), and before the trust boundary below,
        // which covers both. A route beats the fallback, so a host route
        // wins over a site file at the same path.
        host_routes.into_iter().fold(site, |site, host| site.merge(host))
            // A navigation — a page, not one of its assets — means someone is
            // looking (`super::events::viewer_activity`). Inside the trust
            // boundary, so a refused request is not a viewer.
            .layer({
                let site_dir = state_for_viewed.clone();
                middleware::from_fn(move |request, next| super::events::track_viewer(site_dir.clone(), request, next))
            })
            // Outermost layer: added last, so it runs FIRST, ahead of routing,
            // ServeDir and bridge injection; see `trust_boundary::validate_host_origin`.
            .layer({
                let origins = origins.clone();
                middleware::from_fn(move |request, next| {
                    let origins = origins.clone();
                    async move {
                        super::trust_boundary::validate_host_origin(origins, request, next).await
                    }
                })
            })
    };

    // Record this process as the folder's owner — the ONE server entry both
    // the CLI and the desktop reach, so this is the one place an acquire on
    // behalf of either host can live. See `ownership::acquire_for_site_dir`
    // for what `None` and `Err` mean here; a conflict fails before the
    // carrier binds or anything spawns, same error channel as any other
    // start failure.
    let owner_guard = ownership::acquire_for_site_dir(
        &site_dir_state,
        kind,
        crate::system::app_version().to_string(),
        format!("http://127.0.0.1:{port}"),
        on_conflict,
        ui_port.map(|port| format!("http://127.0.0.1:{port}")),
    )
    .await?;

    // Bind the carrier to the served vault before the first request, which
    // mints the session token and publishes it to the vault's loopback-readable
    // file — so a local client (coding agent / Playwright) can authenticate
    // before it makes its first request. A server not rooted in a vault (some
    // headless CLI cases) simply binds nothing: the read-only carrier is
    // unaffected, and any gated request is 401. NEVER logs the token value.
    if let Some(ctx) = &invoke_ctx {
        ctx.listening(Some(port));
        ctx.bind(&site_dir_state);
    }
    let stopping = invoke_ctx.clone();
    // Spawn the server task. We use a helper closure to avoid duplicating the
    // serve logic — both code paths run the same axum::serve with graceful shutdown.
    let app = build_router(
        session,
        site_dir_state.clone(),
        asset_registry,
        invoke_ctx,
        is_evicted,
        host_routes,
        origins.clone(),
    );

    // Both listeners were bound above. Hand them straight to `port::drive`'s
    // serve loop — no further chance for a foreign process to slip in.
    let serve_future = async move {
        let (preview_tx, preview_rx) = tokio::sync::oneshot::channel();
        let (ui_tx, ui_rx) = tokio::sync::oneshot::channel();
        let shutdown = async move {
            let _ = shutdown_rx.await;
            let _ = stopping.inspect(|ctx| ctx.listening(None));
            // Released at the stop signal, before the drain: a response still
            // being sent must not keep the next owner out.
            drop(owner_guard);
            let _ = preview_tx.send(());
            let _ = ui_tx.send(());
        };
        tokio::join!(
            super::port::drive(listener_v4, listener_v6, app, preview_rx),
            super::ui::drive(ui_listener, ui_rx),
            shutdown
        );
    };

    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(serve_future);
    } else {
        // Fallback for test environment — spawn a thread with its own runtime
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(serve_future);
        });
    }

    // Verify server is ready before returning
    log::debug!(target: "preview", "Verifying server is ready on port {}", port);
    if verify_server_ready(port).await.is_err() {
        return Err(format!(
            "Server started but failed readiness check on port {}",
            port
        ));
    }

    log::info!(target: "preview", "Preview server ready on http://localhost:{}", port);
    Ok((port, ui_port, shutdown_tx))
}

#[cfg(test)]
#[path = "router_tests.rs"]
mod tests;
