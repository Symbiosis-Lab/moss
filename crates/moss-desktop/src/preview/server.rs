//! The desktop app's preview-server host — the GUI arm of `launch_server`.
//!
//! The server itself (router, carriers, token, trust boundary, SSE events)
//! lives in `moss_build::ops::serve`. This module keeps what only a Tauri
//! shell can do: server reuse within a folder via managed `ServerState`, and the `MOSS_HTTP_CARRIER` opt-in gate (the carrier binds
//! itself from the served dir; the app seeds nothing). The headless arm is
//! `moss_build::ops::serve::start_server_headless`; `events::host_ports`
//! holds the one branch between the two.

use moss_build::ops::serve::ownership::{HostKind, OnConflict};
use moss_build::ops::serve::{start_server, InvokeCtx, ServeConfig};
use crate::types::runtime::{redact_home_dir, ServerState, SiteDirectoryState};
use std::sync::Arc;
use std::sync::Mutex;
use tauri::Manager;

// Enumerate re-exports — NEVER `pub use child::*;` at this shim. The moved
// family keeps its old `crate::preview::server::…` spellings through these.
// Verified across every consumer of this crate, not just its own sources:
// `crates/moss-desktop/src`, `crates/moss-desktop/tests`, `crates/moss-cli`, and `tests/`.
pub use moss_build::ops::serve::{events, placeholder, port};

/// Starts (or reuses) the local HTTP preview server for the generated website —
/// GUI mode only.
///
/// ## Zero-Flicker Preview
///
/// Uses dynamic directory resolution via `SiteDirectoryState`: the build
/// switches between staging and production directories and every request
/// re-reads the pointer, so a rebuild never flickers. See `SiteDirectoryState`.
///
/// # Arguments
/// * `moss_path` - Path to the project's `.moss` directory (always-present dedup key)
///
/// # Server Reuse
/// - Checks if a server already exists for the same folder path
/// - Reuses the existing server if it's still responding (moss health check)
/// - Only creates a new server if none of the above hold, and records it in
///   app state for future reuse
pub async fn start_preview_server(
    moss_path: &str,
    app: &tauri::AppHandle,
) -> Result<u16, String> {
    use moss_build::ops::serve::port::verify_server_ready;

    let folder = std::path::Path::new(moss_path).parent().ok_or("Missing folder")?;
    let _owner = super::takeover::local_guard(app, folder).ok_or("Desktop does not own this folder")?;

    let canonical_path = std::fs::canonicalize(moss_path)
        .map_err(|e| format!("Failed to resolve .moss path: {}", e))?
        .to_string_lossy()
        .to_string();

    // Check for existing server by path in ServerState
    let existing_port = if let Some(server_state) = app.try_state::<Mutex<ServerState>>() {
        if let Ok(state) = server_state.lock() {
            state.active_servers.get(&canonical_path).map(|h| h.port)
        } else {
            None
        }
    } else {
        None
    };

    if let Some(port) = existing_port {
        // Verify existing server is still responding
        if verify_server_ready(port).await.is_ok() {
            log::info!(
                target: "preview",
                "Reusing existing server on port {} for {}",
                port, redact_home_dir(&canonical_path)
            );
            return Ok(port);
        } else {
            log::info!(
                target: "preview",
                "Existing server on port {} not responding, creating new one",
                port
            );
        }
    }

    // Get or create SiteDirectoryState for dynamic directory switching
    // This enables zero-flicker preview during rebuilds
    let site_dir_state = get_or_create_site_directory_state(app, moss_path);

    // Get AssetRegistry for placeholder support during asset processing
    let asset_registry = get_asset_registry(app);

    // Create new server with dynamic directory support and optional asset awareness.
    //
    // GUI mode mounts NO HTTP command carrier by default. One instance, one
    // carrier: the desktop frontend picks its transport in
    // `apps/desktop/app/platform/invoke.ts`, and `inTauri()` is true here, so it
    // always calls through Tauri IPC and never issues a `/__moss/` command
    // fetch. Mounting the HTTP routes anyway would ship a loopback command
    // surface with zero consumers — reachable by any script running
    // same-origin in the previewed site, which is the user's own vault but
    // routinely carries third-party embeds and imported content.
    //
    // `MOSS_HTTP_CARRIER=1` is the deliberate override for driving a RUNNING
    // desktop instance from a coding agent or a browser. It is an env var
    // rather than a persisted setting so the capability dies with the
    // process and cannot be flipped once and forgotten, and rather than a
    // build feature so it works against a shipped release binary — which is
    // the whole point (cf. `MOSS_CRASH_REPORTING`).
    //
    // Headless `moss build --serve` is unaffected: it has no desktop shell,
    // the carrier is its entire purpose, and typing the command IS the
    // opt-in. See `moss_build::ops::serve::start_server_headless`.
    let invoke_ctx = if std::env::var("MOSS_HTTP_CARRIER").as_deref() == Ok("1") {
        log::warn!(
            target: "preview",
            "MOSS_HTTP_CARRIER=1 — mounting the HTTP command carrier in the desktop app. \
             Loopback-only and token-gated, but this is a command surface the app itself \
             does not use; unset it when you are not driving moss from an agent."
        );
        Some(InvokeCtx::standalone())
    } else {
        None
    };
    let (port, _, shutdown_tx) =
        start_gui_server(moss_path, site_dir_state.clone(), asset_registry, invoke_ctx.clone())
            .await?;

    // Record new server handle in state. The handle keeps shutdown_tx alive
    // for the lifetime of the server entry.
    //
    // IMPORTANT: dropping shutdown_tx prematurely triggers graceful
    // shutdown — shutdown_rx resolves, the server stops accepting new
    // connections while the OS backlog still completes TCP handshakes,
    // producing the "curl hangs" symptom (TCP established, no HTTP
    // response). If insertion into ServerState fails, forget() keeps the
    // channel open until process exit rather than causing a premature
    // shutdown.
    if let Some(server_state) = app.try_state::<Mutex<ServerState>>() {
        match server_state.lock() {
            Ok(mut state) => {
                state.active_servers.insert(canonical_path.clone(), crate::types::runtime::ServerHandle {
                    port,
                    shutdown_tx: Some(shutdown_tx),
                    site_dir: site_dir_state,
                    carrier: invoke_ctx,
                });
            }
            Err(_) => {
                log::warn!(target: "preview", "ServerState lock poisoned; server on port {} will run until process exit", port);
                std::mem::forget(shutdown_tx);
            }
        }
    } else {
        log::warn!(target: "preview", "ServerState unavailable; server on port {} will run until process exit", port);
        std::mem::forget(shutdown_tx);
    }

    Ok(port)
}

/// Starts the app's server only after acquiring the folder. Contention
/// never requests yield or binds a second server.
/// Returns what [`start_server`] returns. `pub` for `tests/owner_takeover_test.rs`.
pub async fn start_gui_server(
    moss_path: &str,
    site_dir_state: moss_build::moss_paths::ServedCell,
    asset_registry: Option<Arc<crate::types::assets::AssetRegistry>>,
    invoke_ctx: Option<InvokeCtx>,
) -> Result<(u16, Option<u16>, tokio::sync::oneshot::Sender<()>), String> {
    let folder = std::path::Path::new(moss_path).parent().ok_or("Missing folder")?;
    let _owner = match moss_build::ops::serve::ownership::resolve_owner(
        folder, HostKind::Desktop, env!("CARGO_PKG_VERSION").into(), String::new(), None,
    ).await? {
        moss_build::ops::serve::ownership::Ownership::Acquired(guard) => guard,
        _ => return Err("Another moss engine owns this folder".into()),
    };
    start_server(ServeConfig {
        asset_registry,
        invoke: invoke_ctx,
        kind: HostKind::Desktop,
        on_conflict: OnConflict::Refuse,
        ..ServeConfig::new(site_dir_state, moss_build::ops::serve::port::env_port_base())
    })
    .await
}


/// Get or create SiteDirectoryState from app state
fn get_or_create_site_directory_state(
    app: &tauri::AppHandle,
    site_path: &str,
) -> moss_build::moss_paths::ServedCell {
    if let Some(state) = app.try_state::<SiteDirectoryState>() {
        // Return existing state's Arc
        state.current_dir.clone()
    } else {
        // This shouldn't happen if main.rs registers the state properly
        // Fall back to creating a new Arc (won't be shared with build.rs)
        log::warn!(target: "preview", "SiteDirectoryState not found in app state, creating temporary");
        moss_build::ops::serve::serve_dir_for_site_path(site_path).into_cell()
    }
}

/// Get AssetRegistry from app state if available
fn get_asset_registry(app: &tauri::AppHandle) -> Option<Arc<crate::types::assets::AssetRegistry>> {
    app.try_state::<Arc<crate::types::assets::AssetRegistry>>()
        .map(|state| (*state).clone())
}

/// Sends every tracked server its shutdown signal.
pub fn shutdown_all_servers(state: &mut ServerState) {
    for (path, mut handle) in state.active_servers.drain() {
        log::info!(target: "preview", "Shutting down preview server on port {} ({})", handle.port, redact_home_dir(&path));
        handle.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `ServeConfig` this repo's own headless/test call sites build —
    /// `events::host_ports`'s in-process launch closure and the `--serve`
    /// test harnesses in `build_shell/watch/relay_tests.rs` and below — relies
    /// on `ServeConfig::new`'s default `kind` rather than setting one
    /// explicitly. This pins that default to `Cli`, the value the real
    /// headless `--serve` path (`moss_build::ops::serve::start_server_headless`)
    /// also uses: if the engine ever changed its default, every one of those
    /// call sites would silently start registering as the wrong kind of
    /// owner, and this is what would catch it.
    #[test]
    fn serve_config_default_kind_matches_the_headless_cli() {
        let cell = crate::build_shell::nothing_served().into_cell();
        let config = ServeConfig::new(cell, 0);
        assert_eq!(config.kind, HostKind::Cli);
    }

    // Characterization: the WorkspaceClose teardown now relies on this
    // Close scope is every registered server, never one keyed by
    // the "active" folder. Locks: every handle signalled, map emptied.
    #[test]
    fn shutdown_all_servers_signals_every_handle_and_empties_the_map() {
        let mk = || {
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let handle = crate::types::runtime::ServerHandle {
                port: 0,
                shutdown_tx: Some(tx),
                site_dir: crate::build_shell::nothing_served().into_cell(),
                carrier: None,
            };
            (handle, rx)
        };
        let (handle_a, rx_a) = mk();
        let (handle_b, rx_b) = mk();
        let mut state = crate::types::runtime::ServerState {
            active_servers: std::collections::HashMap::from([
                ("/folder/a".to_string(), handle_a),
                ("/folder/b".to_string(), handle_b),
            ]),
        };

        shutdown_all_servers(&mut state);

        assert!(rx_a.blocking_recv().is_ok());
        assert!(rx_b.blocking_recv().is_ok());
        assert!(state.active_servers.is_empty());
    }

    #[test]
    fn test_server_handle_shutdown() {
        // Test the ServerHandle::shutdown() method
        let (tx, mut rx) = tokio::sync::oneshot::channel::<()>();
        let mut handle = crate::types::runtime::ServerHandle {
            port: 9999,
            shutdown_tx: Some(tx),
            site_dir: crate::build_shell::nothing_served().into_cell(),
            carrier: None,
        };

        // First shutdown should succeed
        assert!(handle.shutdown(), "First shutdown should return true");
        // Receiver should get the signal
        assert!(rx.try_recv().is_ok(), "Receiver should get shutdown signal");

        // Second shutdown should return false (already consumed)
        assert!(!handle.shutdown(), "Second shutdown should return false");
    }

    /// The desktop reaches moss-build's command table through `engine_invoke`
    /// alone: a Tauri command of an engine command's name would be a second
    /// route to it. Reads `registry.rs`, as the `command_surface_parity`
    /// ratchet does.
    #[test]
    fn engine_commands_reach_the_app_only_through_engine_invoke() {
        use moss_build::commands::{public_read, session_read, write};
        let registry = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/registry.rs"));
        // A command entry is a `[crate::]mod::…::name,` path on its own line
        // (mirrors the ratchet's parse). Collect the final segment of each.
        let mut listed = std::collections::HashSet::new();
        for line in registry.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with("//") {
                continue;
            }
            if let Some(path) = l.strip_suffix(',') {
                if path
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == ':')
                    && path.contains("::")
                {
                    if let Some(name) = path.split("::").last() {
                        listed.insert(name.to_string());
                    }
                }
            }
        }
        assert!(listed.contains("engine_invoke"), "the UI's one route to the engine is not a registered Tauri command");
        for cmd in public_read::COMMANDS.iter().chain(session_read::COMMANDS).chain(write::COMMANDS) {
            assert!(!listed.contains(*cmd), "engine command '{cmd}' is also a Tauri command in registry.rs");
        }
    }

    // ── Versions (publish history) ───────────────────────────────────────
    //
    // The five Versions commands reach the carrier through
    // `moss_build::deploy::history::panel`. What the two tests below pin is
    // everything the shared body cannot: that each name is mounted on the
    // tier it belongs to, and that the answer coming back over HTTP is the
    // panel's answer field for field.

    /// A scratch vault the carrier will bind, holding one page, and the
    /// directory it serves.
    fn versions_vault(body: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let vault = tempfile::Builder::new()
            .prefix("versions")
            .tempdir_in(env!("CARGO_MANIFEST_DIR"))
            .unwrap();
        std::fs::create_dir_all(vault.path().join(".moss")).unwrap();
        let site_dir = moss_build::moss_paths::MossPaths::new(vault.path()).current_ptr();
        std::fs::create_dir_all(&site_dir).unwrap();
        std::fs::write(vault.path().join("index.md"), body).unwrap();
        (vault, site_dir)
    }

    /// A sealed manifest describing one page, as though a build had just
    /// rendered it — enough to seed a history record without running one.
    fn one_page_manifest(source: &str, bytes: &[u8]) -> moss_build::build::manifest::SealedManifest {
        use sha2::Digest;
        let mut pending = moss_build::build::manifest::PendingManifest::new(Default::default());
        let served = moss_build::build::served_path::ServedPath::from_source("index.html").unwrap();
        pending.register(&served, bytes, moss_build::build::manifest::HashBucket::Files);
        pending.register_source_mapping(source.to_string(), &served);
        pending.register_page_source_hash(
            source.to_string(),
            moss_build::build::types::SourceMetadata::from_stat(
                format!("{:x}", sha2::Sha256::digest(bytes)),
                moss_build::build::stat::FileStat::whole_second(bytes.len() as u64, 1),
            ),
        );
        pending.seal()
    }

    /// Start the carrier over `site_dir` and return the port, its token, and
    /// the shutdown sender.
    async fn carrier_on(
        folder: &std::path::Path,
        site_dir: std::path::PathBuf,
        port_base: u16,
    ) -> (u16, String, tokio::sync::oneshot::Sender<()>) {
        let ctx = InvokeCtx::standalone();
        let (port, _, shutdown_tx) = start_server(ServeConfig {
            invoke: Some(ctx.clone()),
            ..ServeConfig::new(
                moss_build::moss_paths::Served::of(&moss_build::moss_paths::MossPaths::new(folder), site_dir).into_cell(),
                port_base,
            )
        })
        .await
        .expect("Server should start");
        let token = ctx.token().expect("start_server binds the served vault").to_string();
        (port, token, shutdown_tx)
    }

    /// `POST /__moss/<tier>/<cmd>`, returning `(status, body)`. `token` is
    /// `None` to send no `X-Moss-Token` at all, which is how the gate itself
    /// gets tested.
    fn carrier_post(
        port: u16,
        tier: &str,
        cmd: &str,
        token: Option<&str>,
        body: serde_json::Value,
    ) -> (u16, serde_json::Value) {
        let mut req = ureq::post(&format!("http://localhost:{port}/__moss/{tier}/{cmd}"))
            .set("Content-Type", "application/json")
            .timeout(std::time::Duration::from_secs(120));
        if let Some(token) = token {
            req = req.set("X-Moss-Token", token);
        }
        let null = serde_json::Value::Null;
        match req.send_string(&body.to_string()) {
            Ok(r) => (r.status(), r.into_json().unwrap_or(null)),
            Err(ureq::Error::Status(code, r)) => (code, r.into_json().unwrap_or(null)),
            Err(e) => panic!("carrier transport error on {tier}/{cmd}: {e}"),
        }
    }

    /// The three non-writing Versions commands answer over `/__moss/read/`
    /// with exactly what the command path returns — compared as whole JSON
    /// documents, not field by field, so a field added to `VersionList` that
    /// the arm forgets to carry cannot pass.
    ///
    /// `reveal_history_store` is asserted by tier and gate only. Running it
    /// opens the developer's file manager, which a test may not do — but the
    /// two things that can actually go wrong with it (mounted on the wrong
    /// tier, or reachable without the token) are both visible without it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn dual_path_parity_versions_reads_match_the_real_command_path() {
        use moss_build::deploy::history::{panel, HistoryStore, RestoreMode, VersionScope};

        let (vault, site_dir) = versions_vault(b"hello");
        let store = HistoryStore::in_vault(vault.path());
        store
            .snapshot(
                vault.path(),
                &moss_build::deploy::history::SourceTree::from_sealed(&one_page_manifest("index.md", b"hello")),
                "moss",
                "2026-01-01T00:00:00Z",
            )
            .expect("seed one version");
        let (version_id, _) = store.list_records().pop().expect("one record");

        // Path A — the panel body itself.
        let a_site = panel::list_versions(vault.path(), VersionScope::Site, None).expect("site timeline");
        let a_page = panel::list_versions(vault.path(), VersionScope::Page("index.md".to_string()), None)
            .expect("page timeline");
        let a_read =
            panel::read_version(vault.path(), &version_id, "index.md").expect("read a version");

        // Path B — the same three over the real carrier on a real server.
        let (port, token, shutdown_tx) = carrier_on(vault.path(), site_dir, 63310).await;
        let read = |cmd: &str, body: serde_json::Value| {
            carrier_post(port, "read", cmd, Some(&token), body)
        };

        let (status, b_site) = read("list_versions", serde_json::json!({ "scope": { "kind": "site" } }));
        assert_eq!(status, 200, "{b_site}");
        assert_eq!(serde_json::to_value(&a_site).unwrap(), b_site);

        let (status, b_page) =
            read("list_versions", serde_json::json!({ "scope": { "kind": "page", "path": "index.md" } }));
        assert_eq!(status, 200, "{b_page}");
        assert_eq!(serde_json::to_value(&a_page).unwrap(), b_page);
        assert_eq!(b_page["rows"].as_array().map(|r| r.len()), Some(1), "{b_page}");

        let (status, b_read) =
            read("read_version", serde_json::json!({ "id": version_id, "path": "index.md" }));
        assert_eq!(status, 200, "{b_read}");
        assert_eq!(serde_json::to_value(&a_read).unwrap(), b_read);
        assert_eq!(b_read["text"], "hello");

        // The tier is the URL path: a read is absent from the mutation route
        // (404, not 403), and present-but-gated on its own (401 with no token).
        for cmd in ["list_versions", "read_version", "reveal_history_store"] {
            let (status, _) = carrier_post(port, "mutate", cmd, Some(&token), serde_json::json!({}));
            assert_eq!(status, 404, "{cmd} must be absent from the mutation tier");
            let (status, _) = carrier_post(port, "read", cmd, None, serde_json::json!({}));
            assert_eq!(status, 401, "{cmd} must refuse a request with no token");
        }

        let _ = shutdown_tx.send(());
    }

    /// The two writing Versions commands do the same thing over
    /// `/__moss/mutate/` that the command path does.
    ///
    /// Both paths run against ONE vault in sequence, which is what makes the
    /// comparison exact: the two saves describe the same tree, so the records
    /// they write must agree on every field but their own id, timestamp and
    /// label. Across two vaults the generation id would differ for reasons
    /// that have nothing to do with the carrier.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn dual_path_parity_versions_mutations_match_the_real_command_path() {
        use moss_build::deploy::history::{panel, HistoryStore, RestoreMode, VersionScope};

        let (vault, site_dir) = versions_vault(b"---\ntitle: Home\n---\n\noriginal\n");
        let store = HistoryStore::in_vault(vault.path());
        let page = vault.path().join("index.md");

        let (port, token, shutdown_tx) = carrier_on(vault.path(), site_dir, 63320).await;
        let mutate = |cmd: &str, body: serde_json::Value| {
            carrier_post(port, "mutate", cmd, Some(&token), body)
        };

        // ── save_version ──
        // Path A: the body the command wraps.
        let a_row = panel::save_version(vault.path(), Some("parity".to_string()))
            .expect("command-path save must succeed");
        // Path B: the same over HTTP.
        let (status, b_row) = mutate("save_version", serde_json::json!({ "label": "parity" }));
        assert_eq!(status, 200, "{b_row}");

        let by_id: std::collections::HashMap<String, _> = store.list_records().into_iter().collect();
        let a_record = by_id.get(&a_row.id).expect("path A's record");
        let b_record = by_id.get(b_row["id"].as_str().expect("an id")).expect("path B's record");
        assert_eq!(a_record.trigger, b_record.trigger);
        assert_eq!(a_record.target, b_record.target);
        assert_eq!(a_record.generation_id, b_record.generation_id);
        assert_eq!(a_record.entries, b_record.entries);
        assert_eq!(b_record.label.as_deref(), Some("parity"), "the arm must carry `label` through");

        // The row each path answers with, field for field (the id and the
        // moment it was taken are the only two that may differ).
        let mut a_json = serde_json::to_value(&a_row).unwrap();
        let mut b_json = b_row.clone();
        for j in [&mut a_json, &mut b_json] {
            j["id"] = serde_json::Value::Null;
            j["published_at"] = serde_json::Value::Null;
        }
        assert_eq!(a_json, b_json);

        // ── restore_version ──
        // Each path restores the page after the same edit, from its own save.
        let saved = std::fs::read(&page).unwrap();
        std::fs::write(&page, b"edited\n").unwrap();
        let a_report = panel::restore_version(
            vault.path(),
            &a_row.id,
            VersionScope::Page("index.md".to_string()),
            RestoreMode::InPlace,
        )
        .expect("command-path restore must succeed");
        assert_eq!(a_report.restored, vec!["index.md".to_string()], "{:?}", a_report.failed);
        let a_bytes = std::fs::read(&page).unwrap();

        std::fs::write(&page, b"edited\n").unwrap();
        let (status, b_report) = mutate(
            "restore_version",
            serde_json::json!({ "id": b_row["id"], "scope": { "kind": "page", "path": "index.md" }, "mode": "in_place" }),
        );
        assert_eq!(status, 200, "{b_report}");
        assert_eq!(b_report["restored"], serde_json::json!(["index.md"]), "{b_report}");
        let b_bytes = std::fs::read(&page).unwrap();

        // Equal EFFECT: byte-identical files, and the bytes the version held.
        assert_eq!(a_bytes, b_bytes, "the command path and the HTTP arm must restore the same bytes");
        assert_eq!(a_bytes, saved, "and the bytes are the ones the version kept");

        // Both writers are absent from the read tier — the mutation gate is
        // the URL path, not a runtime flag.
        for cmd in ["save_version", "restore_version"] {
            let (status, _) = carrier_post(port, "read", cmd, Some(&token), serde_json::json!({}));
            assert_eq!(status, 404, "{cmd} must be absent from the read tier");
            let (status, _) = carrier_post(port, "mutate", cmd, None, serde_json::json!({}));
            assert_eq!(status, 401, "{cmd} must refuse a request with no token");
        }

        let _ = shutdown_tx.send(());
    }
}
