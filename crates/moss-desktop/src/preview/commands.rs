//! Tauri commands for main window functionality
//!
//! Provides the backend API for main window operations including
//! deployment, editing, syndication, and DNS auto-configuration.

use moss_build::moss_paths::MossPaths;
use crate::plugins::{DeployResult, HookResult};
use crate::state::AppState;
use moss_build::types::events::PublishReceipt;
use std::path::PathBuf;
use tauri::State;

fn preview_gate_phase(
    readiness: moss_build::build::manifest::PreviewReadiness,
    route_present: bool,
) -> &'static str {
    use moss_build::build::manifest::PreviewReadiness;
    match (readiness, route_present) {
        (PreviewReadiness::Pending, false) => "home_waiting",
        _ => "home_ready",
    }
}

/// The phase a navigation announces, recorded where the next build looks. A
/// build lowers only a gate it knows is up, so a wait raised here, for a page
/// still downloading, would otherwise outlive the download until the next
/// navigation.
fn announce_navigation_gate(
    folder: &str,
    readiness: moss_build::build::manifest::PreviewReadiness,
    route_present: bool,
) -> &'static str {
    use moss_build::build::cloud_readiness::{mark_gated, take_gate};
    let phase = preview_gate_phase(readiness, route_present);
    if phase == "home_waiting" { mark_gated(folder); } else { take_gate(folder); }
    phase
}

pub(crate) fn require_same_canonical_folder(active: &std::path::Path, reported: &std::path::Path) -> Result<(), String> {
    let active = active.canonicalize().map_err(|err| err.to_string())?;
    let reported = reported.canonicalize().map_err(|err| err.to_string())?;
    if active != reported {
        return Err("Preview target belongs to a different folder".into());
    }
    Ok(())
}

/// Which source backs `url_path`, asked of the resolver the editor already
/// uses. Resolved here, in the same step that records the page, so a build
/// never sees a page whose source the app simply had not looked up yet.
/// `Unresolved` is left meaning one thing: the resolver itself says the
/// source is still arriving from the cloud.
pub(crate) fn preview_source_for(
    folder: &std::path::Path,
    url_path: &str,
) -> moss_build::system::folder_session::PreviewSource {
    match moss_build::editor::page_source::resolve_page_source(url_path, folder) {
        Ok(page) => preview_source_of(page, folder, url_path),
        // `Generated` still has to prove the URL was emitted, so an error here
        // fails safe; `Unresolved` would hold the waiting screen up for good.
        Err(err) => {
            log::warn!("[preview-requirement] could not resolve {url_path}: {err}; treating it as a generated page");
            moss_build::system::folder_session::PreviewSource::Generated
        }
    }
}

/// The resolver's answer as the build's requirement.
fn preview_source_of(
    page: moss_build::editor::resolve::links::PageSource,
    folder: &std::path::Path,
    url_path: &str,
) -> moss_build::system::folder_session::PreviewSource {
    use moss_build::system::folder_session::PreviewSource;
    match page.source_path {
        Some(source) => match std::path::Path::new(&source).strip_prefix(folder) {
            Ok(relative) if moss_core::source_edit::policy::is_page_path(relative) => PreviewSource::File(relative.to_string_lossy().into_owned()),
            // A served file that is no page (a PDF, a picture): the build's map from sources to outputs holds pages only.
            Ok(_) => PreviewSource::Generated,
            Err(_) => {
                log::warn!("[preview-requirement] source for {url_path} is outside the folder; treating it as a generated page");
                PreviewSource::Generated
            }
        },
        None if page.source_pending => PreviewSource::Unresolved,
        // Read only by the build's preview requirement (`folder_session::set_preview_requirement`), never the editor pane or the pencil.
        None => PreviewSource::Generated,
    }
}

/// Record the page the preview requests for the active folder, with its source
/// resolved here. The session revision prevents an older build from
/// acknowledging a newer page.
#[tauri::command]
#[specta::specta]
pub async fn set_preview_requirement(
    folder_path: String,
    url_path: String,
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let folder = state.require_project_path()?;
    let reported_folder = PathBuf::from(folder_path);
    require_same_canonical_folder(&folder, &reported_folder)?;
    let folder_str = folder.to_str().ok_or("Project path is not valid UTF-8")?;
    let session = moss_build::system::folder_session::registry()
        .get(folder_str)
        .ok_or("No active preview session for this folder")?;
    // Disk reads (the article map, existence probes) stay off the async
    // runtime, and finish before the sealed-manifest lock below is taken.
    let source = {
        let (folder, url) = (folder.clone(), url_path.clone());
        tokio::task::spawn_blocking(move || preview_source_for(&folder, &url))
            .await
            .map_err(|err| err.to_string())?
    };
    if !session.set_preview_requirement(url_path, source)? {
        return Ok(());
    }
    let requirement = session.preview_requirement()
        .ok_or("Preview target was not recorded")?;
    // The selected seal is a snapshot of the bytes currently served. A route
    // that this exact seal proves usable, or proves genuinely missing, can
    // lower a previous wait without rebuilding the entire folder.
    // Hold the selected-seal slot through the synchronous verdict and emit:
    // a newer build must not replace it between the check and the gate event.
    let selected = state.current_sealed_manifest.lock().await;
    if let Some(sealed) = selected.as_ref() {
        let paths = MossPaths::new(&folder);
        if sealed.belongs_to(&folder) && paths.generation_dir(sealed.generation_id()).is_dir() {
            let verdict = sealed.preview_readiness(&requirement);
            let route_present = sealed.preview_route_present(&requirement);
            let still_current = session.preview_requirement().as_ref() == Some(&requirement)
                && state.require_project_path().ok().as_ref() == Some(&folder)
                && moss_build::system::folder_session::registry().get(folder_str)
                    .is_some_and(|active| std::sync::Arc::ptr_eq(&active, &session));
            if still_current {
                let phase = announce_navigation_gate(folder_str, verdict, route_present);
                crate::events::emit_cloud_sync(&app, &moss_build::build::ports::reporter::CloudSync {
                    folder: folder_str,
                    phase,
                    provider: None,
                    total: 0,
                    downloaded: 0,
                    remaining: 0,
                    blocking: None,
                    unavailable: &[],
                    unavailable_count: 0,
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod preview_requirement_tests {
    use super::{announce_navigation_gate, preview_gate_phase, preview_source_for, preview_source_of, require_same_canonical_folder};
    use moss_build::build::manifest::PreviewReadiness;

    #[test]
    fn a_page_whose_file_is_on_disk_is_never_reported_unresolved() {
        use moss_build::system::folder_session::PreviewSource;
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("article.md"), "# Article").unwrap();
        assert_eq!(preview_source_for(root.path(), "/article/"), PreviewSource::File("article.md".into()));
    }

    #[test]
    fn the_resolvers_answer_maps_onto_the_requirement() {
        use moss_build::system::folder_session::PreviewSource;
        use moss_build::editor::resolve::links::PageSource;
        let folder = std::path::Path::new("/site");
        let page = |source_path: Option<&str>, source_pending: bool| PageSource {
            source_path: source_path.map(str::to_string),
            is_dir: true,
            is_article: false,
            syndicated: vec![],
            syndicate: None,
            takeover: None,
            source_pending,
            source_known: true,
        };
        assert_eq!(preview_source_of(page(None, true), folder, "/x/"), PreviewSource::Unresolved);
        assert_eq!(preview_source_of(page(None, false), folder, "/x/"), PreviewSource::Generated);
        assert_eq!(preview_source_of(page(Some("/elsewhere/a.md"), false), folder, "/x/"), PreviewSource::Generated);
        assert_eq!(preview_source_of(page(Some("/site/posts/a.md"), false), folder, "/x/"), PreviewSource::File("posts/a.md".into()));
    }

    #[test]
    fn a_served_file_that_is_no_page_is_required_as_a_generated_address() {
        use moss_build::system::folder_session::PreviewSource;
        use moss_build::editor::resolve::links::PageSource;
        let pdf = PageSource {
            source_path: Some("/site/doc.pdf".into()),
            is_dir: false,
            is_article: false,
            syndicated: vec![],
            syndicate: None,
            takeover: None,
            source_pending: false,
            source_known: true,
        };
        assert_eq!(preview_source_of(pdf, std::path::Path::new("/site"), "/doc.pdf"), PreviewSource::Generated);
    }

    #[test]
    fn selected_route_controls_the_navigation_gate() {
        assert_eq!(preview_gate_phase(PreviewReadiness::Pending, false), "home_waiting");
        assert_eq!(preview_gate_phase(PreviewReadiness::Pending, true), "home_ready");
        assert_eq!(preview_gate_phase(PreviewReadiness::Usable, true), "home_ready");
        assert_eq!(preview_gate_phase(PreviewReadiness::Missing, false), "home_ready");
    }

    #[test]
    fn a_wait_raised_by_a_navigation_is_one_the_next_build_can_lower() {
        use moss_build::build::cloud_readiness::take_gate;
        let folder = "/tmp/navigation-gate-latch-test";
        assert_eq!(announce_navigation_gate(folder, PreviewReadiness::Pending, false), "home_waiting");
        assert!(take_gate(folder), "the build must find the gate this navigation raised");
        announce_navigation_gate(folder, PreviewReadiness::Pending, false);
        assert_eq!(announce_navigation_gate(folder, PreviewReadiness::Usable, true), "home_ready");
        assert!(!take_gate(folder), "a navigation that lowers the gate clears it for the next build");
    }

    #[test]
    fn folder_query_accepts_the_active_folder_and_rejects_another_folder() {
        let active = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        require_same_canonical_folder(active.path(), active.path()).unwrap();
        assert!(require_same_canonical_folder(active.path(), other.path()).is_err());
    }
}

/// Wraps a plugin-target deploy's raw `DeployResult` with the
/// `PublishReceipt` the addresses feature renders.
/// `DeployResult` lives in moss-build, which crates/moss-desktop depends on — not the
/// reverse — so the receipt can't be added as a field on it there; this
/// wrapper is assembled one layer up instead, in `deploy_site_body`.
/// `receipt` is `None` on any failure or `no_plugin` outcome; the frontend
/// still reads `.result` for those.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct DeploySiteResult {
    pub result: DeployResult,
    pub receipt: Option<PublishReceipt>,
}

/// Tauri command: Deploy built site via the configured deploy plugin
///
/// Routes deployment to whatever deploy plugin is loaded (e.g., GitHub Pages,
/// Netlify, etc.). Saves deployment config and triggers domain orchestrator
/// on success. This is the path an OnionPress publish takes.
///
/// Runs under the same publish guard the moss-hosted path holds, so the two
/// are one publish surface as far as the rest of the app is concerned: the
/// build freezes for the duration (a file saved mid-publish would otherwise
/// trigger a rebuild racing the plugin reading the generation), a second
/// publish is rejected rather than interleaved, and a catch-up rebuild runs on
/// thaw.
///
/// # Arguments
/// * `state` - App state containing the current project path
/// * `app` - Tauri app handle for plugin manager access
///
/// # Returns
/// * `Ok(DeploySiteResult)` - The plugin's raw result plus a `PublishReceipt`
///   for the addresses feature.
///   `receipt` is `None` on any failure or `no_plugin` outcome.
/// * `Err(String)` - Error message
///
/// # Assumptions
/// - A deploy plugin is configured in .moss/config.toml
/// - Site has been built (.moss/build.nosync/current exists)
#[tauri::command]
#[specta::specta]
pub async fn deploy_site(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<DeploySiteResult, String> {
    let folder_path = state.require_project_path()?;
    let _owner = super::takeover::require_runtime(&app, &folder_path, super::takeover::RuntimeAction::Publish).await?;
    let app_for_body = app.clone();

    // A plugin reports failure INSIDE an `Ok`: `DeployResult::Completed` with
    // `success: false`, because the command's contract carries the plugin's own
    // toast back to the frontend. `with_publish_guard` decides the terminal
    // stage from Ok/Err alone, so left as-is a failed OnionPress publish would
    // finish the progress panel green while the plugin's error toast said the
    // opposite. Fail it INSIDE the guard, where the terminal stage is decided,
    // and hand the DeployResult back on the way out so the frontend sees
    // exactly what it saw before.
    let outcome: std::sync::Mutex<Option<DeploySiteResult>> = std::sync::Mutex::new(None);
    let sink = crate::deploy::app_seam::for_app(&app);
    let guarded = crate::deploy::freeze::with_publish_guard(&sink, async {
        let deployed = Box::pin(deploy_site_body(state, app_for_body, &sink, folder_path)).await?;
        let failure = match &deployed.result {
            DeployResult::Completed { result } if !result.success => Some(
                result
                    .message
                    .clone()
                    .unwrap_or_else(|| crate::infra::app_advisory::t("publish_failed")),
            ),
            // Nothing was published, so the panel must not say it was.
            DeployResult::NoPlugin { message } => Some(message.clone()),
            _ => None,
        };
        *outcome.lock().unwrap() = Some(deployed);
        match failure {
            Some(message) => Err(message),
            None => Ok(()),
        }
    })
    .await;

    let recovered = outcome.lock().unwrap().take();
    match guarded {
        Ok(()) => {
            let deployed = recovered.expect("the guarded body always stores its result");
            // The guard emitted `Complete`; when this publish is still
            // being verified, `Verifying` must land after it (see the hook).
            crate::system::stack_serving::emit_verifying_stage(&app, &deployed.result);
            Ok(deployed)
        }
        // The body ran and reported failure its own way; the panel already got
        // Failed above. Return what the frontend expects.
        Err(_) if recovered.is_some() => Ok(recovered.unwrap()),
        Err(e) => {
            // Rejected as a duplicate: no work started, and the in-flight
            // publish owns the progress panel. Log it the way `push_site` does
            // rather than let it read as this publish failing.
            if e == crate::deploy::freeze::PUBLISH_IN_PROGRESS_MSG {
                log::warn!(target: "deploy", "deploy_site rejected: a publish is already in flight");
            }
            Err(e)
        }
    }
}


async fn deploy_site_body(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
    sink: &std::sync::Arc<dyn crate::deploy::progress::DeploySink>,
    folder_path_buf: PathBuf,
) -> Result<DeploySiteResult, String> {
    use tauri::Manager;

    // Register this plugin-based deploy as a Detached background task.
    // Mirrors push_site_inner in deploy.rs — the window close handler
    // hides the window (instead of tearing the process down) while the
    // plugin + orchestrator run, so a user closing the preview
    // mid-upload doesn't abandon the deploy. DetachedScope's
    // Drop ensures deregister_detached fires on every exit path.
    let _preview_scope = crate::system::detached_registry::DetachedScope::new(
        app.state::<std::sync::Arc<crate::system::detached_registry::DetachedRegistry>>().inner().clone(),
        crate::system::detached_registry::DetachedKind::Deploy,
        crate::system::detached_registry::DetachedOwner::Project,
        "Building preview for deploy",
    );

    // The panel's stage machine is entered on Preparing, so this path must
    // leave it too, or a publish here lights the panel up and never brings it
    // down. These are the stages the moss-hosted path emits, from the
    // equivalent points; the terminal one comes from `with_publish_guard`. No
    // counts: the plugin surfaces no byte or file totals, and a fabricated
    // fraction is worse than none.
    use crate::deploy::progress::DeployStage;
    sink.stage(
        DeployStage::Preparing,
        0,
        0,
        &crate::infra::app_advisory::t("preparing_to_publish"),
    );

    let folder_path = folder_path_buf.to_string_lossy().to_string();

    // Read BEFORE the plugin runs — `run_plugin_deploy_inner` below calls
    // `record_publish`, which overwrites `last_deployment_url` on success.
    // Same per-target state and target-derivation `push_site_command_body`
    // reads for the moss-hosted path (`deploy.rs`'s `first_publish`); this
    // is the plugin path's equivalent.
    let first_publish = crate::domain::config::get_domain_config(&folder_path)?
        .last_deployment_url
        .is_none();

    // The setup gate FIRST — unlike missing media, a credential the target
    // declared and moss does not hold is knowable at t=0, and refusing after
    // the drain and the rebuild would spend minutes to say something that was
    // true before any of it. The frontend modal is where a person
    // answers this; the call here is what makes it true for the headless
    // publish and any call site added later.
    moss_build::deploy::publish_setup::refuse_publish(&folder_path)?;

    // Pre-flight the Tor stack BEFORE any bytes move, and before the rebuild,
    // so a stack that has to start does it while the build runs rather than
    // making the user wait for both in series. No-ops for every
    // other host, and refuses nothing.
    crate::system::stack_serving::preflight_publish(&app, &folder_path).await;

    let moss_paths = MossPaths::new(&folder_path_buf);

    // Drains in-flight build work (video conversion, asset copying) first, so
    // nothing ships a placeholder, then rebuilds only when staging/ can be
    // stale. Never unconditionally: a reseal of unchanged content fires a
    // classified PublishChangeSet mid-ship that blocks the post-publish badge
    // reset on every plugin publish.
    crate::deploy::rebuild_if_stale(&app, &state, &moss_paths, &folder_path_buf, &sink).await?;

    // What that rebuild sealed, so a landed publish can record what went live
    // (and so the next build can diff against it instead of shrugging). Read
    // AFTER the drain: `advertise_sealed` fills the slot as its step 5, and
    // only when the generation materialized.
    //
    // Required, not optional: the plugin uploads the generation DIRECTORY,
    // but the directory it uploads is
    // `.moss/build.nosync/current`, and without the manifest nothing can say which
    // generation that is. `run_plugin_deploy_inner` refuses an empty slot for
    // that reason (`one_shot::require_sealed`), which is the same refusal this
    // binary's moss-hosted route gives: step 3 of
    // `deploy::resolve_sealed_manifest_for_deploy` reads this same slot and
    // hard-errors on it, from the same point and after the same
    // `rebuild_if_stale`. Both raise it through `require_sealed`, so the
    // author meets one sentence either way.
    //
    // The slot is app-global and NOT folder-keyed (a known gap — see
    // `AppState::current_sealed_manifest`), and a folder switch does not clear
    // it. So make the manifest prove it belongs to THIS folder before trusting
    // it: publishing site B while the slot still holds site A's seal would
    // otherwise record A's tree under B, and B's next change set would report
    // every A page deleted and every B page added. Failing the check refuses
    // the publish rather than shipping a tree nothing can name.
    let sealed: Option<crate::build::manifest::SealedManifest> = {
        let slot = state.current_sealed_manifest.lock().await;
        slot.clone()
    }
    .filter(|s| moss_paths.generation_dir(s.generation_id()).is_dir());

    // Everything below the preamble is `plugin_push::run_plugin_deploy_inner`,
    // which `moss deploy` enters on this same route with the manifest IT just
    // sealed. What a long-lived process has and a one-shot does not is above:
    // the detached scope, the Tor pre-flight, the in-flight drain, the
    // staleness rebuild, and a seal a watcher put in `AppState`.
    let ports = crate::deploy::app_seam::AppPorts::new(&app, &state);
    let route = moss_build::deploy::route::DeployRoute::resolve(&folder_path_buf, None);
    let mut counts = None;
    let published = if let moss_build::deploy::route::DeployRoute::Direct { .. } = route {
        let (deployment, published) = crate::deploy::server::publish(&folder_path_buf, sealed.as_ref(), &ports, sink).await?;
        counts = Some(published);
        crate::deploy::server::landed(deployment)
    } else {
        let managers = crate::plugins::tauri_app_host::managers(&app);
        moss_build::deploy::plugin_push::run_plugin_deploy_inner(
            &moss_build::deploy::plugin_push::PluginDeployContext {
                folder: &folder_path_buf,
                sealed: sealed.as_ref(),
                managers: &managers,
                sink,
                ports: &ports,
            },
        )
        .await?
    };

    // The two things that need a window, on the shared body's own proof that
    // the publish landed — the plugin reported success WITH a deployment.
    if let DeployResult::Completed { result } = &published {
        if result.success {
            if let Some(deployment) = &result.deployment {
                // Publish ≠ verified live: an OnionPress commit only proves the
                // receiver HOLDS the bytes, so arm the serving supervisor's
                // verification; the green success moment belongs to its live
                // verdict (no-op for every other target). It stays app-side
                // and is NOT a port: it arms a supervisor loop that only a
                // folder session runs, so a one-shot calling it would arm
                // nothing. A terminal publish prints the
                // plugin's own reachability verdict instead, and gets this
                // one the next time the folder is opened in the app: the
                // plugin's `metadata.generation` is persisted and
                // `record_publish` never writes `last_verified_generation`,
                // which is exactly the pair `pending_verification` derives
                // work from, so `resume_publish_verification` finds some.
                crate::system::stack_serving::begin_deploy_verification(
                    &app,
                    &folder_path,
                    deployment,
                );
            }
        }
    }

    let receipt = match &published {
        DeployResult::Completed { result } => plugin_publish_receipt(result, first_publish).map(|mut receipt| {
            if let Some(published) = counts {
                receipt.uploaded.files_uploaded = published.uploaded;
                receipt.uploaded.files_removed = published.removed;
            }
            receipt
        }),
        DeployResult::NoPlugin { .. } => None,
    };
    Ok(DeploySiteResult { result: published, receipt })
}

/// Assemble the plugin-target `PublishReceipt` from a completed deploy's
/// `HookResult` — `None` on any failure or when the plugin reported success
/// without a `deployment`. Pulled out
/// as a pure function so a synthetic `HookResult` can exercise it without a
/// Tauri `AppHandle`. `generation_id`/`uploaded`/`pages` stay at their
/// moss-only defaults — no plugin reports file counts or joins the
/// publish-history record; `live` is `Unverifiable`, the only value step 3's
/// verification burst ever assigns a non-moss target.
fn plugin_publish_receipt(result: &HookResult, first_publish: bool) -> Option<PublishReceipt> {
    if !result.success {
        return None;
    }
    let deployment = result.deployment.as_ref()?;
    let target = match deployment.method.as_str() {
        "onionpress" => moss_build::types::events::PublishTarget::Onionpress,
        "github-pages" => moss_build::types::events::PublishTarget::GithubPages,
        _ => moss_build::types::events::PublishTarget::Other,
    };
    // Same derivation `PublishReceipt::from_moss_push` uses — the receipt's
    // `host` is always the URL's authority, however the URL was earned.
    let host = moss_build::types::events::host_from_url(&deployment.url);
    Some(PublishReceipt {
        target,
        url: deployment.url.clone(),
        host,
        first_publish,
        generation_id: String::new(),
        uploaded: moss_build::types::events::PublishReceiptUploaded {
            files_uploaded: 0,
            files_removed: 0,
            pages_added: 0,
            pages_updated: 0,
            pages_moved: 0,
            pages_removed: 0,
        },
        pages: Vec::new(),
        removed_public_addresses: Vec::new(),
        hidden_rows: 0,
        live: moss_build::types::events::PublishReceiptLive::Unverifiable,
        newsletter: None,
        domain: None,
        addresses: deployment.addresses.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    // deploy_site's caller-label gating moved to the central plugin-panel
    // allowlist (system::window_controller::PLUGIN_PANEL_ALLOWED_COMMANDS) —
    // it is not on it, so a browser-panel caller is refused before this
    // function body ever runs. See
    // window_controller.rs's own gate tests.

    #[test]
    fn plugin_publish_receipt_carries_addresses_and_first_publish() {
        let addresses = vec![crate::plugins::DeployAddress {
            kind: crate::plugins::AddressKind::Domain,
            label: "Domain".to_string(),
            url: Some("https://her-blog.onion".to_string()),
            value: None,
            note: None,
        }];
        let result = HookResult {
            success: true,
            message: None,
            toast: None,
            context: None,
            deployment: Some(crate::plugins::DeploymentInfo {
                method: "onionpress".to_string(),
                url: "https://her-blog.onion".to_string(),
                deployed_at: "2026-09-13T00:00:00Z".to_string(),
                metadata: std::collections::HashMap::new(),
                dns_target: None,
                addresses: addresses.clone(),
            }),
            setup: None,
            copy: None,
        };

        let receipt = plugin_publish_receipt(&result, true)
            .expect("a successful HookResult with a deployment yields a receipt");

        assert!(receipt.first_publish);
        assert_eq!(receipt.addresses, addresses);
        assert_eq!(receipt.target, moss_build::types::events::PublishTarget::Onionpress);
        assert_eq!(receipt.url, "https://her-blog.onion");
        assert_eq!(receipt.host, "her-blog.onion");
    }

}
