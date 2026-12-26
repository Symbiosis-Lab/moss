//! What a publish needs from a running app, and the Tauri commands that expose
//! it — `push_site`, `setup_moss_host`, `get_deploy_config`, the deploy targets.
//!
//! The publish itself is `moss_build::deploy` and knows nothing about windows.
//! What is left here is everything in FRONT of it: draining the in-flight build
//! work a watcher may have started, the first-publish rebuild, and reading the
//! sealed manifest out of session state. None of that exists in a process that
//! builds once and exits — which is why the split falls here and not at the
//! Tauri boundary.

pub(crate) mod activity;
pub mod app_seam;
pub(crate) mod server;

pub(crate) use moss_build::deploy::{freeze, progress};
pub use moss_build::deploy::{view_site_url, PushResult, MOSSPUB_VPS_IP};
use moss_build::deploy::push::{push_site_inner, PushContext};
use moss_build::deploy::PublishError;

use crate::build::manifest::SealedManifest;
use crate::identity::Identity;
use moss_build::config::deployment::target_for_slot;
use moss_build::types::events::PublishReceipt;
use moss_build::moss_paths::MossPaths;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Push (sync) the built site to mosspub.com.
///
/// 1. Waits for background tasks (video conversion, etc.)
/// 2. Reads deploy config for site_id
/// 3. Sends file manifest to seta, uploads changed files, commits
/// 4. Saves deployment info and triggers domain orchestrator
///
/// Returns `PushAnswer::NeedsSetup` if no `site_id` is configured.
/// The terminal `DeployStage` — `Complete` or `Failed` — is emitted by
/// `with_publish_guard`, which every publish passes through, not from here.
// Implementation note: `push_site` is a thin Tauri command shim that
// resolves the deploy manifest from session state and hands off to the typed
// `push_site_inner(&SealedManifest, …)`. The split type-encodes the deploy
// contract: internal callers (CLI, tests, plugins) take the typed path; the
// frontend takes the Tauri command. The doc comment below is the user-visible
#[tauri::command]
#[specta::specta]
pub async fn push_site(
    state: tauri::State<'_, crate::state::AppState>,
    app: tauri::AppHandle,
) -> Result<PushAnswer, String> {
    let folder_path = state.require_project_path()?;
    let _owner = crate::preview::takeover::require_runtime(&app, &folder_path, crate::preview::takeover::RuntimeAction::Publish).await?;
    // Command-boundary log. This intentionally coexists with the inner
    // `=== DEPLOY START/END ===` markers in push_site_inner: those carry
    // deploy_id/site_id correlation for an actual upload, while this boundary
    // also covers the NeedsSetup / early-resolve path that short-circuits
    // before the inner markers fire. Don't dedupe by deleting one pair.
    log::info!(target: "deploy", "push_site: publish requested");
    let started = std::time::Instant::now();
    let sink = app_seam::for_app(&app);
    let result = PushAnswer::from_push(with_publish_guard(&sink, push_site_command_body(&state, &app, &sink, folder_path)).await);
    match &result {
        Ok(PushAnswer::Success { url, files_uploaded, files_removed, .. }) => {
            let ms = started.elapsed().as_millis();
            log::info!(target: "deploy", "push_site ok: url={url} uploaded={files_uploaded} removed={files_removed} ms={ms}");
        }
        Ok(PushAnswer::NeedsSetup) => {
            log::info!(target: "deploy", "push_site: no site configured, needs setup");
        }
        Ok(PushAnswer::SignInAgain) => {
            log::info!(target: "deploy", "push_site: the hosting service doesn't know this folder's sign-in");
        }
        // Rejected as a duplicate: no work started, and the in-flight deploy
        // owns the progress panel. The guard makes that structural — it returns
        // above its own terminal emit — so this arm only has to say so in the log.
        Err(e) if e == PUBLISH_IN_PROGRESS_MSG => {
            log::warn!(target: "deploy", "push_site rejected: a publish is already in flight");
        }
        // The Failed event comes from `with_publish_guard`, which sees this same
        // error. Emitting it here too would double-fire it.
        Err(e) => {
            log::warn!(target: "deploy", "push_site failed after {} ms: {e}", started.elapsed().as_millis());
        }
    }
    result
}

pub(crate) use freeze::{publish_in_flight, with_publish_guard, PUBLISH_IN_PROGRESS_MSG};

/// What a Publish click came to, for the window: the push's outcome, or the
/// sign-in it needs. The run itself has already ended Failed when the answer is
/// `SignInAgain`; the window then opens its sign-in, as it opens its setup for
/// `NeedsSetup`.
#[derive(Debug, Clone, Serialize, Deserialize, Type, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PushAnswer {
    /// `generation_id` is the one the publish's receipt names, so the window
    /// can tell this publish's receipt from a later one's.
    Success { url: String, files_uploaded: u32, files_removed: u32, generation_id: String },
    NeedsSetup,
    SignInAgain,
}

impl PushAnswer {
    /// A refusal other than the sign-in reaches the window as the same plain
    /// words the guard's Failed stage showed.
    fn from_push(result: Result<Self, PublishError>) -> Result<Self, String> {
        match result {
            Ok(answer) => Ok(answer),
            Err(PublishError::NotSignedIn { .. }) => Ok(Self::SignInAgain),
            Err(e) => Err(e.to_string()),
        }
    }
}


/// Body of the `push_site` Tauri command. Holds the `DetachedScope` across
/// the whole publish (resolve + push_site_inner) so `deregister_detached` fires
/// on every exit path. Pulled out as a function so the surrounding
/// `push_site` Tauri shim can wrap it in a `Failed`-emitting error guard.
async fn push_site_command_body(
    state: &tauri::State<'_, crate::state::AppState>,
    app: &tauri::AppHandle,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
    folder_path: PathBuf,
) -> Result<PushAnswer, PublishError> {
    use tauri::Manager;

    // Read deploy config and short-circuit if no site_id (NeedsSetup). Read
    // ahead of everything below: clearing the moss-hosting verdict needs the
    // folder it belongs to, since the stash is per-folder.
    let folder_path_str = folder_path.to_string_lossy().to_string();

    // Clear last publish's moss-hosting verdict — this one hasn't
    // been verified yet, and `get_publish_verdict("moss", folder_path)` must
    // not hand the email composer a stale "live" answer for an article that
    // hasn't published under the new generation.
    let session = crate::infra::folder_state::session_for(&folder_path)
        .ok_or_else(|| "The open folder has changed".to_string())?;
    let folder_state = session.extension::<crate::infra::folder_state::DesktopFolderState>();
    folder_state.set_latest_moss_verdict(None);

    // Register this entire publish as a Detached background task. From the
    // moment the user clicks Publish, they expect the work to complete even
    // if they close the window mid-flight. DetachedScope's Drop ensures
    // deregister_detached fires on every exit path — success, error,
    // panic-free return.
    let _deploy_scope = crate::system::detached_registry::DetachedScope::new(
        app.state::<std::sync::Arc<crate::system::detached_registry::DetachedRegistry>>().inner().clone(),
        crate::system::detached_registry::DetachedKind::Deploy,
        crate::system::detached_registry::DetachedOwner::Project,
        "Deploying site",
    );

    // Emit "Preparing" progress — the user-visible entry point for the whole
    // publish. Covers waiting on in-flight media conversion and the rebuild
    // decision below. Emitting it here guarantees the progress panel has a task
    // row as soon as push_site starts, instead of silently running until the
    // first `Syncing` event ~100s later on large sites.
    sink.stage(progress::DeployStage::Preparing, 0, 0, "Preparing to publish...");

    // Publish's own inputs, before anything expensive. See
    // `preflight_publish_inputs`: the identity key is read at the very END of
    // resolve, after the whole background media queue has drained, so an
    // evicted key was reported minutes into a publish that never had a chance.
    moss_build::deploy::preflight_publish_inputs(&folder_path).await?;

    // NOT `unwrap_or_default()`: an unparsable or evicted `state.toml` would
    // default to `site_id: None`, and the frontend routes `NeedsSetup` into the
    // first-publish modal — so a folder that HAS published would be told it has
    // no site and offered a second one. The same read on the terminal route
    // propagates for the same reason.
    let config = crate::domain::config::get_domain_config(&folder_path_str)?;
    let first_publish = config.last_deployment_url.is_none(); // per-target: never published to moss yet
    let site_id = match config.site_id {
        Some(id) => id,
        None => return Ok(PushAnswer::NeedsSetup),
    };
    // Before the drain and the rebuild: a folder the hosting service would
    // refuse is knowable now, not minutes in.
    let identity = state.publish_identity(&folder_path, Some(&site_id))?;

    let sealed = resolve_sealed_manifest_for_deploy(app, &session, &folder_path_str, &folder_path, sink).await?;

    let ports = app_seam::AppPorts::new(app, state, session.clone());
    let events_lock = folder_state.events_sync_lock(&site_id);
    let cx = PushContext { folder_path: &folder_path, identity: &identity, site_id: &site_id, sink, ports: &ports, events_lock: &events_lock };
    // Called when hosting answers with an address the pages were not built
    // with: the stored address has moved, so `rebuild_if_stale` builds again.
    let rebuild = || async { Ok(resolve_sealed_manifest_for_deploy(app, &session, &folder_path_str, &folder_path, sink).await?) };
    let pushed = push_site_inner(sealed, &cx, rebuild).await?;
    // What the services had not taken when the publish finished is tried again without holding it up.
    crate::plugins::live_sync::kick(app, folder_path.clone());
    let Some((mut receipt, answer)) = receipt_and_answer(pushed, first_publish) else {
        return Ok(PushAnswer::NeedsSetup);
    };

    // `AppPorts::after_landing` (inside `push_site_inner`, above) already
    // stashed this target's page-change summary before returning — fold
    // it in here, leaving `pages`/counts at their zero defaults on a miss.
    if let Some(target) = moss_build::config::deployment::slot_for("moss", Some(&site_id)) {
        fold_page_change_summary(&mut receipt, &folder_state, &target);
    }
    crate::system::feedback_router::announce_publish_receipt(app, receipt);
    Ok(answer)
}

/// What the window is told of a push: the receipt, which takes the place of the
/// deploy toast, and the command's answer. Both name the generation the live
/// check asks about, or the window drops its verdict. `None` when nothing was
/// pushed.
fn receipt_and_answer(pushed: PushResult, first_publish: bool) -> Option<(PublishReceipt, PushAnswer)> {
    let PushResult::Success { url, files_uploaded, files_removed, generation_id } = pushed else { return None };
    let receipt = PublishReceipt::from_moss_push(&url, files_uploaded, files_removed, first_publish, generation_id.clone());
    Some((receipt, PushAnswer::Success { url, files_uploaded, files_removed, generation_id }))
}

/// Read-and-clear `target`'s stashed page-change summary and fold it into
/// `receipt`, leaving `receipt.pages` and its `uploaded.pages_*` counts at
/// their zero defaults on a miss.
fn fold_page_change_summary(receipt: &mut PublishReceipt, state: &crate::infra::folder_state::DesktopFolderState, target: &str) {
    let Some(summary) = state.take_page_change_summary(target) else { return };
    receipt.uploaded.pages_added = summary.pages_added;
    receipt.uploaded.pages_updated = summary.pages_updated;
    receipt.uploaded.pages_moved = summary.pages_moved;
    receipt.uploaded.pages_removed = summary.pages_removed;
    // Which removed-address rows fit the receipt's cap is decided once, in the
    // public half, and the post-publish check probes the same ones.
    let rows = moss_build::deploy::change_record::capped_rows(&summary.records, &summary.removed_addresses);
    receipt.removed_public_addresses = rows.addresses.iter().map(|r| r.path.clone()).collect();
    receipt.hidden_rows = rows.hidden as u32;
    receipt.pages = summary.records.into_iter().map(page_change_record_to_receipt_page).collect();
}

/// A stashed page-change row to the wire shape `PublishReceipt::pages` carries.
fn page_change_record_to_receipt_page(
    record: moss_build::deploy::change_record::PageChangeRecord,
) -> moss_build::types::events::PublishReceiptPage {
    moss_build::types::events::PublishReceiptPage {
        kind: record.kind.into(),
        title: record.title,
        path: record.path,
        old_path: record.old_path,
    }
}

/// What publishing right now would change on the live site.
///
/// The same value `MossEvent::PublishChangeSet` pushes at every seal — this is
/// the pull side, for a webview that boots between builds and would otherwise
/// render its publish button blank until the next rebuild happens to occur.
///
/// Before the first seal of the session — and for a stash describing a folder
/// other than the open one, which a session's own state cannot hold — the
/// answer is `ChangeSet::default()`:
/// unclassified, all zero, the empty shape the surfaces already handle.
///
/// Lives here, not in `build::manifest::change_set`, for two reasons. That
/// module is pure and rides to `moss-build` with the manifest, where
/// `tauri` is forbidden (CI-asserted), so a `tauri::State` signature could not
/// go with it. And deploy is where the publish commands already live: it is a
/// *client* of manifest state and the owner of the publish
/// surface the UI calls.
#[tauri::command]
#[specta::specta]
pub async fn get_publish_change_set(
    _state: tauri::State<'_, crate::state::AppState>,
) -> Result<crate::build::manifest::change_set::ChangeSet, String> {
    let Some(session) = crate::system::folder_session::registry().current() else { return Ok(Default::default()) };
    Ok(session.extension::<crate::infra::folder_state::DesktopFolderState>().change_set().await)
}


/// Wait for the folder's background build work (video conversion, image
/// variants, seal+persist) to drain before publishing. The 600s literal this
/// replaces was work-scaling in disguise: seal+persist
/// walks and reads **every file in the site**, and two of these waits can run
/// in one publish (before and after a first-publish rebuild) — 1200s spent
/// before a byte is uploaded, then "Push blocked: Timed out waiting for
/// background tasks to complete" on a perfectly healthy machine. The same failure
/// mode as a work-proportional deadline, one phase earlier.
///
/// `Duration::MAX` is "no deadline of its own": the bound is the stall
/// watchdog, fed by the `BuildLiveness` listener the caller holds. Work that
/// reports is never cancelled; wedged work fails in STALL_TIMEOUT — sooner
/// than the 600s did, without punishing large sites.
async fn drain_in_flight_work(
    session: &crate::system::folder_session::FolderSession,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
) -> Result<(), String> {
    // No "Push blocked:" prefix: the only reachable error is the stall message,
    // already a complete user-facing sentence.
    activity::bounded_by_stall(
        crate::build_shell::wait_for_in_flight_work(session, sink, Duration::MAX),
        activity::STALL_TIMEOUT,
        "waiting for background build tasks",
    )
    .await
}

/// Resolve the deploy contract: drain in-flight build work, run any
/// first-publish rebuild, read the `SealedManifest` from session state, and
/// refuse a site the drained build left with unresolved inputs.
///
/// Owned by `push_site` because all of these steps require `tauri::State`
/// and `AppHandle` access; the typed `push_site_inner` only needs the
/// resolved values.
///
/// Deploy requires the in-session sealed manifest populated by the build's
/// seal+persist task. If that slot is still empty, publish fails fast rather
/// than falling back to disk and risking an empty or stale deploy.
async fn resolve_sealed_manifest_for_deploy(
    app: &tauri::AppHandle,
    session: &std::sync::Arc<crate::system::folder_session::FolderSession>,
    folder_path_str: &str,
    folder_path: &Path,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
) -> Result<SealedManifest, String> {
    use tauri::Manager;

    // Build-progress events on the typed bus bump the stall clock while this
    // scope lives — what lets the two waits below be bounded by *silence*
    // rather than a wall clock. `has_ui_bound()` and the rebuild flags are
    // booleans that cannot tell a 97s rebuild from a wedged one; the build's
    // own progress events can.
    let _liveness = activity::BuildLiveness::attach(app);

    // Watch mode keeps the output fresh, so this drains and rebuilds only
    // what a publish needs that it cannot (`rebuild_if_stale`).
    let moss_paths = MossPaths::new(folder_path);
    rebuild_if_stale(app, session, &moss_paths, folder_path, sink).await?;

    // `rebuild_if_stale` drained whatever sealed last. An empty slot now means
    // the build's materialize failed; never fall back to hashes.json, which is
    // the empty/stale-manifest race. `require_sealed` is the one refusal every
    // publish route shares.
    let sealed = {
        let folder_state = session.extension::<crate::infra::folder_state::DesktopFolderState>();
        let slot = folder_state.current_sealed_manifest.lock().await;
        moss_build::deploy::one_shot::require_sealed(slot.clone())?
    };

    // Only now: the drain above left nothing in flight, so anything still
    // unresolved is unresolvable. Asking earlier reads a half-encoded site as
    // a broken one.
    moss_build::deploy::refuse_publish(folder_path_str)?;
    Ok(sealed)
}

/// Rebuild the sealed output before a publish if it's missing, was baked
/// against a different site URL than this publish will use, or the search
/// index hasn't caught up to it. Watch mode already keeps output
/// fresh on every source change, so this is a no-op in the common case —
/// which is the point: a deploy path that skips this gate and rebuilds
/// unconditionally instead (as the plugin path once did) reseals unchanged
/// content on every publish, and that reseal fires a classified
/// PublishChangeSet mid-ship that blocks the post-publish badge reset.
/// Shared by both push_site (moss-hosted) and the generic plugin deploy
/// (OnionPress, GitHub Pages) so neither duplicates or skips it.
pub(crate) async fn rebuild_if_stale(
    app: &tauri::AppHandle,
    session: &std::sync::Arc<crate::system::folder_session::FolderSession>,
    moss_paths: &MossPaths,
    folder_path: &Path,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
) -> Result<(), String> {
    use tauri::Manager;

    let folder_path_str = &folder_path.to_string_lossy();
    ready_to_publish(app, session, folder_path, sink).await?;
    // `metadata` follows the `current` symlink, so a dangling one reads as no
    // output and rebuilds instead of failing at upload.
    let output_missing = std::fs::metadata(moss_paths.current_ptr()).is_err();
    // A generation built before the site had its URL bakes http://localhost
    // into every page head: compare the URL it was built with to this publish's.
    let url_mismatch = if output_missing {
        false // the rebuild below re-resolves anyway
    } else {
        let built = moss_build::deploy::one_shot::require_sealed(session.extension::<crate::infra::folder_state::DesktopFolderState>().current_sealed_manifest.lock().await.as_ref())?.site_url().map(str::to_string);
        let moved = site_url_moved(built, folder_path_str)?;
        if let Some((built, expected)) = &moved {
            log::info!("deploy: generation was built for {}, publishing at {expected}; rebuilding", built.as_deref().unwrap_or("<unknown>"));
        }
        moved.is_some()
    };
    // The index is built when it is read, so `current` may ship an
    // older bundle: settle indexes it and says so, and the rebuild below ships
    // the fresh one. The publish freeze makes the wait safe.
    let index_stale = !output_missing
        && crate::build::feeds::search_lane::settle(
            moss_paths,
            crate::build::feeds::search_lane::enabled_for(moss_paths),
        )
        .await;
    if let Some((label, trigger)) = publish_rebuild(moss_paths, output_missing, url_mismatch, index_stale).await {
        log::info!("deploy: {label} before publishing (no output: {output_missing}, stale search: {index_stale})");
        sink.stage(progress::DeployStage::Rebuilding, 0, 0, label);
        run_publish_rebuild(app, session, folder_path, trigger, sink).await?;
    } else {
        sink.stage(progress::DeployStage::Rebuilding, 1, 1, "No rebuild needed");
    }
    Ok(())
}

/// The progress line and trigger of the one rebuild a publish needs, or `None`.
/// Link cards the generation showed with no title or picture are fetched first,
/// so a publish right after an open ships their covers whatever the reason.
pub(crate) async fn publish_rebuild(moss_paths: &MossPaths, output_missing: bool, url_mismatch: bool, index_stale: bool) -> Option<(&'static str, crate::build::BuildTrigger)> {
    let cards = if output_missing {
        Default::default()
    } else {
        let mp = MossPaths::from_moss_dir(moss_paths.root().to_path_buf());
        tauri::async_runtime::spawn_blocking(move || moss_build::build::page::link_meta::settle(&mp))
            .await
            .ok()
            .flatten()
            .unwrap_or_default()
    };
    if cards.waiting > 0 {
        log::info!("deploy: {} link cards still have no title or picture; they publish as plain links", cards.waiting);
    }
    rebuild_label(output_missing, url_mismatch, index_stale, cards.fetched > 0)
}

/// Named by the first reason that holds, and full if any holding reason is. A
/// stale search index alone moves no page, so that rebuild proves every page from
/// the seal and only adopts the bundle.
fn rebuild_label(output_missing: bool, url_mismatch: bool, index_stale: bool, cards_came_in: bool) -> Option<(&'static str, crate::build::BuildTrigger)> {
    use crate::build::BuildTrigger::{Full, Unobserved};
    let mut holding = [
        (output_missing, "Rebuilding site", Full),
        (url_mismatch, "Updating site addresses", Full),
        (index_stale, "Updating search", Unobserved),
        (cards_came_in, "Updating link cards", Full),
    ]
    .into_iter()
    .filter(|(holds, ..)| *holds);
    let (_, label, first) = holding.next()?;
    let full = first == Full || holding.any(|(.., trigger)| trigger == Full);
    Some((label, if full { Full } else { Unobserved }))
}

/// The pipeline run of a publish's rebuild, buildable without an AppHandle.
pub(crate) fn publish_rebuild_config(
    folder_path: &Path,
    host: crate::build::HostPorts,
    live_port: Option<crate::build::ports::LivePortResolver>,
    trigger: crate::build::BuildTrigger,
) -> crate::build::PipelineConfig {
    crate::build::PipelineConfig {
        root: crate::vault::paths::VaultRoot::resolve(folder_path),
        progress: crate::build::null_sink(),
        plugins: crate::build::PluginMode::SlotsOnly,
        watch: false,
        start_server: false,
        host,
        trigger, reason: Some(crate::build::BuildReason::Publish),
        // The app stays open, so the build's link-card fetch may finish after it.
        exits_after_build: false,
        site_url_override: None,
        admission_epoch: None,
        server_port: None,
        live_port,
        rename_pairs: Vec::new(),
    }
}

/// [`publish_rebuild_config`], drained and settled before it returns, so the
/// slot holds what it sealed.
async fn run_publish_rebuild(
    app: &tauri::AppHandle,
    session: &std::sync::Arc<crate::system::folder_session::FolderSession>,
    folder_path: &Path,
    trigger: crate::build::BuildTrigger,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
) -> Result<(), String> {
    let folder_path_str = &folder_path.to_string_lossy();
    crate::build::run_pipeline(publish_rebuild_config(
        folder_path,
        crate::events::host_ports(Some(app), session),
        crate::build_shell::live_port_resolver(Some(app), folder_path_str),
        trigger,
    ))
    .await
    .map_err(|e| format!("Pre-deploy rebuild failed: {}", e))?;

    // The seal task this build spawned is detached: a slot read before it
    // drains can still name the previous generation.
    drain_in_flight_work(session, sink).await?;
    // The drain waits only for the seal's per-build half; materialize is debounced.
    moss_build::build::seal_phase::settle(&MossPaths::new(folder_path)).await;
    Ok(())
}

/// Make the folder ready to publish before any gate reads its last build: drain
/// in-flight work and parked saves and force the debounced seal, so `current`
/// and the slot name the last edit's generation; then, if the process-wide slot
/// cannot speak for the folder ([`stale_slot`]), build again.
pub(crate) async fn ready_to_publish(
    app: &tauri::AppHandle,
    session: &std::sync::Arc<crate::system::folder_session::FolderSession>,
    folder_path: &Path,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
) -> Result<(), String> {
    let _liveness = activity::BuildLiveness::attach(app);
    let folder_path_str = folder_path.to_string_lossy();
    drain_in_flight_work(session, sink).await?;
    let host = crate::build_shell::watch::RebuildHost::resolve(Some(app.clone()), session);
    wait_for_rebuild_quiet(&host, sink).await?;
    let moss_paths = MossPaths::new(folder_path);
    moss_build::build::seal_phase::settle(&moss_paths).await;
    // After the settle: it is what records how a pending seal ended.
    let Some((reason, trigger)) = stale_slot(session.extension::<crate::infra::folder_state::DesktopFolderState>().current_sealed_manifest.lock().await.as_ref(), &moss_paths) else { return Ok(()) };
    log::info!("deploy: {reason}; building again before publishing");
    sink.stage(progress::DeployStage::Rebuilding, 0, 0, "Rebuilding site");
    run_publish_rebuild(app, session, folder_path, trigger, sink).await
}

/// The address a manifest was `built` for and the one `folder` publishes at,
/// when they differ enough to rebuild. Takes the address rather than the
/// manifest, so no caller holds the manifest's lock across the config read.
pub(crate) fn site_url_moved(built: Option<String>, folder: &str) -> Result<Option<(Option<String>, String)>, String> {
    let moved = moss_build::deploy::moved_site_url(built.as_deref(), folder).map_err(|e| format!("Pre-deploy site-URL check failed: {e}"))?;
    Ok(moved.map(|now| (built, now.as_str().to_string())))
}

/// Why `slot` cannot speak for `paths`' folder and the build that mends it, or
/// `None` when the folder's last build did not fail and the slot holds a
/// manifest of it whose generation is on disk and whose pages were built from
/// the folder's present `.moss/` files: a settings edit or a sign-in writes
/// one before any build has seen it.
fn stale_slot(slot: Option<&SealedManifest>, paths: &MossPaths) -> Option<(&'static str, crate::build::BuildTrigger)> {
    use crate::build::BuildTrigger::{Full, Unobserved};
    let folder = paths.project_root();
    // Nothing retries a build that rendered and could not write its site, and
    // the slot still holds the one before it. Full: its seal proves nothing.
    if moss_build::system::build_records::records().last_build_failed(&folder.to_string_lossy()) {
        return Some(("the last build failed", Full));
    }
    let Some(sealed) = slot.filter(|sealed| sealed.belongs_to(folder)) else { return Some(("no sealed build of this folder in this session", Unobserved)) };
    if !paths.generation_dir(sealed.generation_id()).is_dir() {
        return Some(("the sealed generation is gone from disk", Unobserved));
    }
    sealed.inputs_moved(folder).then_some(("a .moss file changed since the build sealed", Unobserved))
}

/// [`ready_to_publish`], awaited by the publish button before its first gate.
#[tauri::command]
#[specta::specta]
pub async fn ready_to_publish_folder(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    folder_path: String,
) -> Result<(), String> {
    let _owner = crate::preview::takeover::require_runtime(&app, Path::new(&folder_path), crate::preview::takeover::RuntimeAction::Publish).await?;
    // Silent: the push re-runs this readiness inside its guard with the real
    // sink. Reported here, a click that ends before any push (a gate stops it,
    // or no site is pushed) leaves the panel on Preparing with no exit.
    let session = crate::infra::folder_state::session_for(Path::new(&folder_path)).ok_or("The open folder has changed")?;
    ready_to_publish(&app, &session, Path::new(&folder_path), &progress::silent()).await
}

/// How long deploy waits on an in-flight watch rebuild that reports NO progress
/// at all — not a cap on how long a rebuild may take. The 120s cap this
/// replaces was 1.24x the 97s rebuild measured in
/// `resolve_sealed_manifest_for_deploy` step 2's comment, so a slightly larger
/// site could never publish from watch mode. Rebuild duration scales with site
/// size; the deadline must not. A stuck watch pipeline looks like flags
/// set with no build events behind them — which is what this bounds, via the
/// stall clock `BuildLiveness` feeds from the build's own progress events.
const REBUILD_STALL_TIMEOUT: std::time::Duration = activity::STALL_TIMEOUT;

/// Polling interval for the wait loop. Short enough that a 1-2s rebuild
/// doesn't add perceptible latency, long enough that we're not hot-looping.
const REBUILD_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

/// Wait-loop: poll a `still_rebuilding` predicate until it returns false, or
/// until nothing has proved progress for `stall`. Separated from the
/// Tauri-aware wrapper so it can be unit-tested without an `AppHandle`.
/// "Proved progress" is any change in the shared activity clock — typically a
/// build progress event via `activity::BuildLiveness` — so a rebuild that
/// keeps reporting is never cancelled, however long it runs.
async fn wait_until_quiet<F>(
    mut still_rebuilding: F,
    stall: std::time::Duration,
    poll_interval: std::time::Duration,
) -> Result<(), String>
where
    F: FnMut() -> bool,
{
    let mut last_seen = activity::bump_count();
    let mut quiet_since = std::time::Instant::now();
    while still_rebuilding() {
        let now = activity::bump_count();
        if now != last_seen {
            last_seen = now;
            quiet_since = std::time::Instant::now();
        }
        if quiet_since.elapsed() >= stall {
            return Err(format!(
                "Watch rebuild reported no progress for {}s — aborting deploy",
                stall.as_secs()
            ));
        }
        tokio::time::sleep(poll_interval).await;
    }
    Ok(())
}

/// Wait until no watch-mode rebuild is in flight or pending, so the
/// `.moss/build.nosync/current` generation is stable before we read and upload it.
///
/// Rides the two flags on `RebuildState` (see `build/watch.rs`):
/// - `is_rebuilding` — a rebuild is executing right now
/// - `rebuild_pending` — a follow-up rebuild is queued (file event arrived
///    mid-rebuild)
///
/// Waiting on both means deploy always uploads the result of the latest
/// source state, not a stale output snapshot. When `RebuildState` isn't
/// registered (CLI-only build with no watch), that wait is a no-op.
///
/// Then the saves the worker parked while nobody was looking
/// (`system::cadence`) are built here, now: the flags do not show them, and
/// inside a publish's freeze the worker would not run them. Every reader of a
/// sealed generation — publish, and save/restore/list versions — passes
/// through this, so none reads one missing the user's last saves.
pub(crate) async fn wait_for_rebuild_quiet(
    host: &crate::build_shell::watch::RebuildHost,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
) -> Result<(), String> {
    if let Some(rebuild_state) = host.rebuild_state() {
        wait_for_rebuild_flags(&rebuild_state, sink).await?;
    }
    if let Some(req) = crate::build_shell::watch::take_parked_while_hidden(host).await {
        sink.stage(progress::DeployStage::Rebuilding, 0, 0, "Rebuilding site");
        crate::build_shell::watch::build_parked_now(host, req).await?;
    }
    Ok(())
}

async fn wait_for_rebuild_flags(
    rebuild_state: &crate::types::runtime::RebuildState,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
) -> Result<(), String> {
    use std::sync::atomic::Ordering;

    // Announce the wait only if we actually need to wait, so the common
    // "nothing rebuilding" path doesn't flash a misleading progress event.
    let any_pending = || {
        rebuild_state.is_rebuilding.load(Ordering::SeqCst)
            || rebuild_state.rebuild_pending.load(Ordering::SeqCst)
    };
    if !any_pending() {
        return Ok(());
    }
    log::info!("deploy: waiting for in-flight watch rebuild to finish");
    sink.stage(progress::DeployStage::Rebuilding, 0, 0, "Waiting for rebuild");
    let started = std::time::Instant::now();

    let result = wait_until_quiet(
        || {
            rebuild_state.is_rebuilding.load(Ordering::SeqCst)
                || rebuild_state.rebuild_pending.load(Ordering::SeqCst)
        },
        REBUILD_STALL_TIMEOUT,
        REBUILD_POLL_INTERVAL,
    )
    .await;

    match &result {
        Ok(()) => log::info!(
            "deploy: rebuild settled after {}ms",
            started.elapsed().as_millis()
        ),
        Err(_) => {
            // Include which flag(s) were still set so "stuck rebuild" is
            // distinguishable from "follow-up keeps re-queuing" in the logs.
            log::warn!(
                "deploy: rebuild wait saw no progress for {}s (is_rebuilding={}, rebuild_pending={})",
                REBUILD_STALL_TIMEOUT.as_secs(),
                rebuild_state.is_rebuilding.load(Ordering::SeqCst),
                rebuild_state.rebuild_pending.load(Ordering::SeqCst),
            );
        }
    }
    result
}

/// Check if a site ID is available on mosspub.com.
///
/// Performs client-side format validation, then queries the seta API, as the
/// folder's own account when it can: a name that account holds is available to it.
///
/// `state` is injected by Tauri and excluded from the generated TypeScript
/// binding signature — the call site remains `checkSiteIdAvailable(siteId)`.
#[tauri::command]
#[specta::specta]
pub async fn check_site_id_available(
    state: tauri::State<'_, crate::state::AppState>,
    site_id: String,
) -> Result<bool, String> {
    let session = crate::system::folder_session::registry().current();
    name_is_usable(&state, session.as_ref().map(|s| s.folder.as_path()), &site_id).await
}

/// Asks as the folder's own account when it has a key, else anonymously. Naming
/// the site keeps a folder without a key from being given one by the question.
async fn name_is_usable(
    state: &crate::state::AppState,
    folder: Option<&Path>,
    site_id: &str,
) -> Result<bool, String> {
    moss_build::deploy::validate_site_id(site_id)?;
    let env = state.active_environment();
    let identity = folder.and_then(|f| state.publish_identity(f, Some(site_id)).ok());
    let client = match &identity {
        Some(identity) => crate::domain::seta::client::MossSetaClient::for_environment(identity, &env),
        None => crate::domain::seta::client::MossSetaClient::new_for_environment(&env),
    };
    client.can_use_site_id(site_id).await.map_err(|e| e.to_string())
}

/// What registering a site came to.
#[derive(Debug, Clone, Serialize, Deserialize, Type, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MossHostSetup {
    /// The confirmed site_id from the server, which may differ from the requested one.
    Registered { site_id: String },
    /// The server no longer knows this folder's sign-in: the window signs it in again,
    /// instead of showing the command-line sentence that says how.
    SignInAgain,
}

impl MossHostSetup {
    /// A taken name and every other refusal reach the window as plain words.
    fn from_registration(result: Result<String, PublishError>) -> Result<Self, String> {
        match result {
            Ok(site_id) => Ok(Self::Registered { site_id }),
            Err(PublishError::NotSignedIn { .. }) => Ok(Self::SignInAgain),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Register the folder's site with its hosting service and save the config:
/// the first-publish window's click, over [`moss_build::deploy::register_moss_host_site`].
#[tauri::command]
#[specta::specta]
pub async fn setup_moss_host(
    state: tauri::State<'_, crate::state::AppState>,
    site_id: String,
) -> Result<MossHostSetup, String> {
    let folder_path = state.require_project_path()?;
    // The same door the terminal publish opens, and for the same reason: this
    // is the second and last place `.moss/identity/` is read without one, and
    // on an evicted vault a plain read answers `Resource deadlock avoided`
    // instead of waiting for the file to arrive.
    moss_build::deploy::preflight_publish_inputs(&folder_path).await?;
    let registered = match state.publish_identity(&folder_path, None) {
        Ok(identity) => register_on_moss(&folder_path, &site_id, &identity).await,
        Err(refusal) => Err(refusal),
    };
    MossHostSetup::from_registration(registered)
}

/// Register the site and record moss as its host. The registration alone is
/// also how a folder signs in for subscribers, so without the record a first
/// publish that fails after it would leave Publish with no host to go to.
async fn register_on_moss(
    folder: &std::path::Path,
    site_id: &str,
    identity: &moss_build::identity::Identity,
) -> Result<String, PublishError> {
    let site_id = moss_build::deploy::register_moss_host_site(folder, site_id, identity).await?;
    set_deploy_hook(&folder.to_string_lossy(), Some(MOSS_TARGET_ID))?;
    Ok(site_id)
}

/// Read the current deploy configuration.
#[tauri::command]
#[specta::specta]
pub async fn get_deploy_config(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<crate::domain::types::DomainDeploymentConfig, String> {
    let folder_path = state.require_project_path()?;
    crate::domain::config::get_domain_config(&folder_path.to_string_lossy())
}

/// A single selectable deploy target for the Host row: moss's own hosting, or an
/// installed deploy-capable plugin. `id` is the stable key persisted to config
/// (`"moss"` or the plugin's manifest name); `name` is the display label.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DeployTargetInfo {
    pub id: String,
    pub name: String,
    /// Whether this site has ever landed on this target.
    ///
    /// Read from `[deployment.targets.<slot>]`, which holds one record per
    /// target ever published — so this is the whole history, not the active
    /// target's status. A single `has_deployment` bool would learn only one
    /// target and get the answer wrong after a host switch.
    pub published: bool,
}

/// The deploy targets available for this project plus the one in effect now.
/// `current` mirrors exactly what a Publish click would do
/// (deploy-handler.handleDeployClick), so the Host row never advertises a
/// target the actual deploy wouldn't use.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DeployTargets {
    pub targets: Vec<DeployTargetInfo>,
    pub current: String,
}

/// List the deploy targets for the open project and which one is current.
///
/// Targets = moss hosting + every installed plugin with the `Deploy` capability.
/// `current` is resolved by [`current_deploy_target`], which mirrors the
/// frontend's `handleDeployClick` routing so the row and the Publish button
/// always agree.
#[tauri::command]
#[specta::specta]
pub async fn get_deploy_targets(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<DeployTargets, String> {
    let folder_path = state.require_project_path()?;
    Ok(resolve_deploy_targets(&folder_path.to_string_lossy()))
}

/// Select the deploy target for the open project.
///
/// `[hooks] deploy` in config.toml is the selector's only home, so this
/// writes exactly one thing:
/// - `"moss"` clears any plugin deploy hook; the derived `deploy_method` then
///   reads `Some("moss")` when the site is already published (`site_id`
///   present) or `None` otherwise (so the next publish opens the
///   first-publish modal instead of silently auto-deploying to a dangling
///   plugin). Never touches `site_id`.
/// - a plugin id validates that the plugin is installed AND deploy-capable
///   and pins `[hooks] deploy = "<id>"`; publish routes to it immediately.
#[tauri::command]
#[specta::specta]
pub async fn set_deploy_target(
    state: tauri::State<'_, crate::state::AppState>,
    target_id: String,
) -> Result<(), String> {
    let folder_path = state.require_project_path()?;
    apply_deploy_target(&folder_path.to_string_lossy(), &target_id)?;
    // The serving watch derives the host per tick; a wake makes a switch to OnionPress warm up now.
    crate::system::stack_serving::wake();
    Ok(())
}

/// Save the site's address and rebuild: it lives in `.moss/state.toml`, which
/// the watcher does not follow, and every page's canonical and social links
/// are built from it.
pub(crate) async fn save_site_url(app: Option<tauri::AppHandle>, folder_path: String, url: String) -> Result<(), String> {
    crate::domain::config::set_site_url(&folder_path, Some(url))?;
    let host = crate::build_shell::watch::RebuildHost::resolve_open(app, &folder_path);
    crate::build_shell::watch::trigger_rebuild_with_lock(&host, None, &[], crate::build::BuildTrigger::Full, crate::build::BuildReason::SiteAddress).await;
    Ok(())
}

/// Persist a plugin-supplied canonical `site_url` for the active project.
///
/// The OnionPress name flow calls this after registering the onionname and
/// BEFORE the deploy, so the pre-deploy rebuild bakes the onion URL into the
/// first generation's canonical/OG.
#[tauri::command]
#[specta::specta]
pub async fn set_deployment_site_url(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    url: String,
) -> Result<(), String> {
    save_site_url(Some(app), state.require_project_path()?.to_string_lossy().to_string(), url).await
}

/// Persist the claimed OnionPress name for the active project.
///
/// Called alongside `set_deployment_site_url` after a successful name
/// registration. Never called on skip.
#[tauri::command]
#[specta::specta]
pub async fn set_deployment_onion_name(
    state: tauri::State<'_, crate::state::AppState>,
    name: String,
) -> Result<(), String> {
    let folder_path = state.require_project_path()?;
    crate::domain::config::set_onion_name(&folder_path.to_string_lossy(), Some(name))
}

/// The published base URL of the active project (e.g.
/// `https://her-blog.mosspub.com`), or `None` when the site has never been
/// deployed and resolution would fall back to localhost.
///
/// Backed by `site_url::resolve_for_project` — the ONE resolution path shared
/// with the render pipeline and the deploy guard — so what the preview's
/// "Copy link" puts on the clipboard is exactly the host a build bakes into
/// canonical links, never a hand-rebuilt approximation.
#[tauri::command]
#[specta::specta]
pub async fn get_published_site_url(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Option<String>, String> {
    let folder_path = state.require_project_path()?;
    let url = crate::build::site_url::resolve_for_project(&folder_path.to_string_lossy(), None)?;
    Ok(url.is_deployed().then(|| url.as_str().to_string()))
}

/// Ask the hosts of the pictures a page shows from other sites whether each is
/// still there, after a publish to `site_url` landed. It never fails: a host
/// that does not answer leaves its picture unmarked.
#[tauri::command]
#[specta::specta]
pub async fn check_remote_pictures(folder_path: String, site_url: String) -> moss_build::deploy::remote_pictures::RemotePictureReport {
    moss_build::deploy::remote_pictures::check_published(std::path::Path::new(&folder_path), &site_url).await
}

pub(crate) use moss_build::config::deployment::{MOSS_TARGET_ID, SERVER_TARGET_ID};
/// The built-in host's name wherever the app names it, in the app's language.
/// Staging is moss hosting too; a local server is named by its address.
pub(crate) fn moss_target_name(env: &moss_build::config::environment::HostingEnvironment) -> String {
    match env {
        moss_build::config::environment::HostingEnvironment::Local => env.host().to_string(),
        _ => crate::infra::app_advisory::t("moss_hosting"),
    }
}

/// Pure resolver behind [`get_deploy_targets`], split out so it is unit-testable
/// without a `tauri::State`. Reads config + plugin discovery from disk only.
fn resolve_deploy_targets(project_path: &str) -> DeployTargets {
    // Every target this site has published to, read back through the inverse
    // of the function that wrote the keys.
    let published: std::collections::HashSet<String> =
        crate::build::site_config::read_deployment_state(project_path)
            .map(|state| {
                state
                    .targets
                    .keys()
                    .map(|s| target_for_slot(s).to_string())
                    .collect()
            })
            .unwrap_or_default();

    let mut targets = vec![DeployTargetInfo {
        published: published.contains(MOSS_TARGET_ID),
        id: MOSS_TARGET_ID.to_string(),
        name: moss_target_name(&crate::domain::config::resolve_environment(project_path)),
    }];
    targets.push(DeployTargetInfo {
        published: published.contains(SERVER_TARGET_ID),
        id: SERVER_TARGET_ID.to_string(),
        name: "Your own server".to_string(),
    });

    // Every installed deploy plugin is a target: id = manifest name (persisted), label = where the site lands ("GitHub Pages", not "GitHub").
    use crate::plugins::types::Capability;
    if let Ok(plugins) = crate::plugins::bundled::discover_plugins(project_path) {
        for plugin in plugins {
            if plugin.manifest.has_capability(&Capability::Deploy)
                && !moss_build::config::deployment::is_built_in_target(&plugin.manifest.name)
            {
                targets.push(DeployTargetInfo {
                    published: published.contains(&plugin.manifest.name),
                    id: plugin.manifest.name.clone(),
                    name: crate::plugins::registry::contribution_display_name(&plugin.manifest, &Capability::Deploy),
                });
            }
        }
    }

    DeployTargets {
        current: current_deploy_target(project_path),
        targets,
    }
}

pub(crate) use crate::build::site_config::current_deploy_plugin;

/// [`current_deploy_plugin`] as the id the Host row persists and displays,
/// where moss's own hosting is spelled `MOSS_TARGET_ID` rather than `None`.
pub(crate) fn current_deploy_target(project_path: &str) -> String {
    current_deploy_plugin(project_path).unwrap_or_else(|| MOSS_TARGET_ID.to_string())
}

/// Pure implementation behind [`set_deploy_target`], split out for unit tests.
fn apply_deploy_target(project_path: &str, target_id: &str) -> Result<(), String> {
    if target_id == MOSS_TARGET_ID {
        // Clear any plugin deploy hook so build/deploy routes through moss.
        // That is the whole write: the derived deploy_method then reads
        // "moss" once a publish of this site landed on moss, or None
        // (→ FirstPublishModal, never a silent plugin auto-deploy) otherwise;
        // a site_id alone is a sign-in and chooses no host. site_id is never
        // touched.
        return set_deploy_hook(project_path, None);
    }

    if target_id == SERVER_TARGET_ID {
        return set_deploy_hook(project_path, Some(target_id));
    }

    // Plugin target: it must be installed AND declare the Deploy capability.
    let plugins = crate::plugins::bundled::discover_plugins(project_path)?;
    let is_valid_deploy_plugin = plugins.iter().any(|p| {
        p.manifest.name == target_id
            && p.manifest
                .has_capability(&crate::plugins::types::Capability::Deploy)
    });
    if !is_valid_deploy_plugin {
        return Err(format!(
            "\"{}\" is not an installed deploy plugin",
            target_id
        ));
    }

    // Pin the deploy hook to this plugin. The selection is effective
    // immediately — the derived deploy_method reads the hook, so
    // `hasDeployConfig` is true and publish routes to the plugin (row honest,
    // even pre-first-publish). site_id is never touched.
    set_deploy_hook(project_path, Some(target_id))
}

/// Write `[hooks] deploy`. The save rewrites the whole `[hooks]` table, so
/// settings that cannot be read are an error and never an empty table.
fn set_deploy_hook(project_path: &str, target_id: Option<&str>) -> Result<(), String> {
    let mut hooks = crate::plugins::discovery::get_hook_config(project_path)?;
    hooks.deploy = target_id.map(str::to_string);
    crate::domain::config::save_hook_config(project_path, &hooks)
}

/// Check the current user's subscription status, from `/auth/whoami`.
///
/// `Ok(None)` when seta reports no subscription: the frontend then clears the
/// Subscription row and any cached trial text. `Err` only when the request
/// fails, which the frontend shows as the offline hint.
#[tauri::command]
#[specta::specta]
pub async fn check_subscription_status(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Option<crate::domain::types::SubscriptionStatus>, String> {
    let identity = state.resolve_identity()?;
    let client =
        crate::domain::seta::client::MossSetaClient::for_environment(&identity, &state.active_environment());
    subscription_from_whoami(client.whoami()).await
}

async fn subscription_from_whoami(
    whoami: impl std::future::Future<
        Output = Result<moss_build::seta::client::WhoamiResponse, moss_build::seta::client::SetaError>,
    >,
) -> Result<Option<crate::domain::types::SubscriptionStatus>, String> {
    whoami
        .await
        .map(|w| w.subscription)
        .map_err(|e| format!("Failed to check subscription: {}", e))
}

/// Pull remote site data for a moss-hosted project, refreshing + reconciling
/// the domain observation on the way. Called by the project-open hook
/// coordinator. Identity
/// is resolved by the caller (the coordinator resolves it ONCE for all hooks).
///
/// Returns:
///   - `Ok(None)` — site is not moss-hosted; nothing to pull.
///   - `Ok(Some(summary))` — pull succeeded; summary is a short human string.
///   - `Err(msg)` — pull failed.
pub(crate) async fn pull_site_data_if_hosted_impl(
    project_path: &std::path::Path,
    identity: &crate::identity::Identity,
) -> Result<Option<String>, String> {
    let project_path_str = project_path.to_string_lossy().to_string();
    let config =
        crate::domain::config::get_domain_config(&project_path_str).unwrap_or_default();

    if config.deploy_method.as_deref() != Some("moss") {
        return Ok(None);
    }
    let site_id = config.site_id.ok_or("No site_id configured")?;

    let environment = crate::domain::config::resolve_environment(&project_path_str);
    let client = crate::domain::seta::client::MossSetaClient::for_environment(identity, &environment);
    sync_hosted_site(&client, &environment, project_path, &site_id, config.domain.as_deref()).await
}

/// The authorization probe, then the folder's records home, for one hosted site.
async fn sync_hosted_site(
    client: &crate::domain::seta::client::MossSetaClient,
    environment: &crate::domain::types::HostingEnvironment,
    project_path: &std::path::Path,
    site_id: &str,
    domain: Option<&str>,
) -> Result<Option<String>, String> {
    let project_path_str = project_path.to_string_lossy().to_string();
    client.pull_site_data(site_id).await.map_err(|e| format!("Failed to pull site data: {}", e))?;

    // Refresh the domain observation from the server's custom-domain rows and
    // reconcile with config.toml. A fetch failure must not fail project open.
    let domain_note = match client.list_site_domains(site_id).await {
        Ok(server_domains) => crate::domain::config::record_server_domains(
            &project_path_str,
            domain,
            server_domains,
        ),
        Err(e) => {
            log::warn!("failed to list server domains for {}: {}", site_id, e);
            None
        }
    };

    // The pull above is this hook's authorization probe: its `?` decides the
    // outcome the frontend renders as the Analytics section's "not authorized"
    // state (`app-hooks.ts`). Its *payload* has had no reader since the
    // email-channel migration removed `overwrite_from_server_subscribers`
    // — subscribers flow through the dedicated email-channel commands now.

    // Records come home on open too, so a site that stopped publishing keeps
    // its folder current. A failed part never fails the hook.
    let sources = moss_build::vault::read_back::Sources::new(client, environment, site_id, project_path);
    let mut records = 0;
    for (part, pulled) in moss_build::vault::read_back::pull(&sources, project_path, &moss_build::vault::read_back::Part::ALL).await {
        match pulled {
            Ok(n) => records += n,
            Err(e) => log::warn!("read-back of {} for {} failed: {}", part.name(), site_id, e),
        }
    }

    let note = domain_note.map(|n| format!(" ({})", n)).unwrap_or_default();
    let home = if records > 0 { format!(", {} records home", records) } else { String::new() };
    Ok(Some(format!("synced {}{}{}", site_id, home, note)))
}

/// Sync raw analytics events for the currently-open moss-hosted project.
///
/// Pages through `GET /api/sites/{id}/events` from where the last sync stopped
/// until caught up, and appends new events to `.moss/data/events.jsonl`.
/// Returns the total count of newly-appended events.
///
/// A site whose `[services.analytics]` names a plugin reads that plugin's
/// counts instead, and returns how many days it read.
///
/// Returns `Ok(0)` silently if the site is not moss deployed.
#[tauri::command]
#[specta::specta]
pub async fn sync_analytics_events(
    state: tauri::State<'_, crate::state::AppState>,
    app: tauri::AppHandle,
) -> Result<usize, crate::domain::events_sync::SyncFailure> {
    use crate::domain::events_sync::SyncFailure;
    let folder_path = state.require_project_path().map_err(|message| SyncFailure::Unreachable { message })?;
    let folder_path_str = folder_path.to_string_lossy().to_string();
    if let Some(read) = crate::domain::events_sync::read_from_plugin(&app, &folder_path_str).await {
        return read.map_err(|words| SyncFailure::Refused { words });
    }
    let session = crate::infra::folder_state::session_for(&folder_path)
        .ok_or_else(|| SyncFailure::Unreachable { message: "The open folder has changed".into() })?;
    sync_hosted_events(&state, &session, &folder_path, &folder_path_str).await.map_err(|message| SyncFailure::Unreachable { message })
}

async fn sync_hosted_events(state: &crate::state::AppState, session: &crate::system::folder_session::FolderSession, folder_path: &std::path::Path, folder_path_str: &str) -> Result<usize, String> {
    let config = crate::domain::config::get_domain_config(folder_path_str).unwrap_or_default();

    // Only sync if deployed to moss
    if config.deploy_method.as_deref() != Some("moss") {
        return Ok(0);
    }

    let site_id = config.site_id.ok_or("No site_id configured")?;

    let identity = state.resolve_identity()?;

    let client = crate::domain::seta::client::MossSetaClient::for_environment(&identity, &state.active_environment());

    // Serialize concurrent sync calls for the same site to prevent duplicate
    // events in events.jsonl (both this command and the post-publish path can
    // race on the same cursor value).
    let lock = session.extension::<crate::infra::folder_state::DesktopFolderState>().events_sync_lock(&site_id);
    let _guard = lock.lock().await;

    moss_build::vault::analytics::sync_events(&client, folder_path, &site_id)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "deploy_tests.rs"]
mod tests;
