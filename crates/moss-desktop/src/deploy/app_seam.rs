//! Everything the app contributes to a publish, and nothing else.
//!
//! The publish bodies live in `moss_build::deploy` and know nothing about
//! windows. They ask this crate for exactly two things — where progress goes
//! ([`DeploySink`]) and the handful of answers only a running app has
//! ([`DeployPorts`]) — and both implementations are here, together, because
//! the useful fact about them is their size. A publish that needed a third
//! thing from the app would have to add it to this file, where it is visible;
//! spread across two files, the same growth reads as normal module churn.
//!
//! The publish read model lives here too: `record_landed` crosses whole
//! except its recompute, which is `AppState` all the way down, and a
//! one-function file holding only the port's body would have this file's
//! subject as its whole content.

use moss_build::build::manifest::change_set;
use moss_build::build::manifest::published_record;
use moss_build::build::ports::deploy::DeployPorts;
use moss_build::config::environment::HostingEnvironment;
use moss_build::deploy::progress::{DeployProgress, DeploySink, DeployStage};
use moss_build::deploy::public_pages::UnconfirmedPage;
use moss_build::deploy::view_site_url;
use moss_build::identity::Identity;
use moss_build::moss_paths::MossPaths;
use moss_build::seta::client::MossSetaClient;
use moss_build::types::events::{
    MossEvent, PageVerdict, PublishReceiptPageKind, PublishTarget, PublishVerdict, PublishVerdictOrigin,
    PublishVerdictState,
};
use std::path::Path;
use std::sync::Arc;

use crate::system::stack_serving::verify::{classify_moss_verification, ControlProbe, PublicFetch};

/// Reports a publish to the frontend.
pub struct WindowSink(tauri::AppHandle);

impl DeploySink for WindowSink {
    fn deploy_progress(&self, event: DeployProgress) {
        use tauri::Emitter;
        let _ = self.0.emit("deploy-progress", event);
    }
}

/// Passes a publish's progress on, recording each stage once: the upload
/// loop reports a stage once per file.
pub struct StagedSink<S> {
    inner: S,
    last: std::sync::Mutex<Option<DeployStage>>,
    record: fn(crate::log_report::perf::Line),
}

impl<S> StagedSink<S> {
    pub fn new(inner: S, record: fn(crate::log_report::perf::Line)) -> Self {
        Self { inner, last: Default::default(), record }
    }
}

impl<S: DeploySink> DeploySink for StagedSink<S> {
    fn deploy_progress(&self, event: DeployProgress) {
        let before = self.last.lock().unwrap_or_else(|e| e.into_inner()).replace(event.stage.clone());
        if before.as_ref() != Some(&event.stage) {
            (self.record)(crate::log_report::perf::format_publish_stage(&event.stage, event.total));
        }
        self.inner.deploy_progress(event);
    }
}

/// The sink for a publish this app handle is watching.
///
/// A publish with no window takes `progress::silent()` directly — there is no
/// `Option` here, because "no app handle" is not a kind of app sink.
pub fn for_app(app: &tauri::AppHandle) -> Arc<dyn DeploySink> {
    Arc::new(StagedSink::new(WindowSink(app.clone()), crate::log_report::stream::record))
}

/// Ports backed by the running app: `AppState` for the pins and locks, the
/// `AppHandle` for the two things that reach the frontend.
pub(crate) struct AppPorts<'a> {
    app: &'a tauri::AppHandle,
    state: &'a crate::state::AppState,
    session: Arc<crate::system::folder_session::FolderSession>,
}

impl<'a> AppPorts<'a> {
    pub(crate) fn new(app: &'a tauri::AppHandle, state: &'a crate::state::AppState, session: Arc<crate::system::folder_session::FolderSession>) -> Self {
        Self { app, state, session }
    }
}

#[async_trait::async_trait]
impl DeployPorts for AppPorts<'_> {
    fn pin_generation_raw(&self, generation_id: &str) {
        self.state.pin_generation(generation_id);
    }

    fn unpin_generation(&self, generation_id: &str) {
        self.state.unpin_generation(generation_id);
    }

    async fn after_landing(
        &self,
        folder: &Path,
        target: &str,
        summary: &moss_build::deploy::change_record::PageChangeSummary,
    ) {
        // Stashed for `push_site_command_body` to fold into `PublishReceipt`
        // after `push_site_inner` returns. Safe unconditionally: this fires from inside
        // `record_landed`, which `push_site_inner` awaits before returning, so
        // the write always precedes the same publish's receipt build.
        self.session.extension::<crate::infra::folder_state::DesktopFolderState>()
            .stash_page_change_summary(target, summary.clone());

        if let Some(cs) = recompute_after_landing(&self.session, folder, target).await {
            crate::events::emit_moss_event_all(
                self.app,
                crate::events::MossEvent::PublishChangeSet(cs),
            );
        }
    }

    async fn ensure_domain_ready(&self, folder_path: &str) {
        // No link-failure backoff to clear here
        // (`domain::orchestrator::DomainOrchestratorGuard`'s doc): a domain
        // with a good verdict returns from the fast path before any link
        // attempt is made, and a domain without one always retries on the
        // next Deploy-triggered call regardless of caller.
        let result = crate::domain::orchestrator::ensure_domain_fully_ready(
            self.app,
            folder_path,
            crate::domain::orchestrator::DomainCheckTrigger::Deploy,
        )
        .await;

        // Best-effort by contract, but ONE failure is worth saying out loud:
        // an unverified identity leaves a configured domain with no DNS
        // management at all, and nothing else on screen would ever mention it.
        // Every other failure costs the nicer URL and is logged inside the
        // orchestrator. It belongs here, where both the plugin route and the
        // shared driver reach it.
        let Err(e) = result else { return };
        if !e.contains("Identity error") {
            return;
        }
        let Ok(config) = crate::domain::config::get_domain_config(folder_path) else {
            return;
        };
        if config.domain.is_none() {
            return;
        }
        log::warn!(target: "deploy", "Domain configured but orchestrator failed: {e}");
        crate::system::feedback_router::present_workspace_toast(
            self.app,
            crate::events::MossEvent::ShowToast(
                crate::system::utils::ToastPayload::advisory(
                    "Sign this folder in from Settings › Publishing to manage its domain.",
                    crate::advisory::Severity::NeedsAction,
                )
                .with_duration(8000),
            ),
        );
    }

    async fn begin_moss_verification(
        &self,
        identity: &Identity,
        environment: HostingEnvironment,
        site_id: &str,
        generation_id: &str,
        summary: &moss_build::deploy::change_record::PageChangeSummary,
    ) {
        // Owned copies for the spawned task: `self` and every borrowed
        // argument live only as long as this call, but the burst must
        // outlive it — that is the whole point of "fire-and-forget".
        let app = self.app.clone();
        let session = self.session.clone();
        let identity = identity.clone();
        let site_id = site_id.to_string();
        let generation_id = generation_id.to_string();
        let summary = summary.clone();
        crate::vault::ghost_import::bundle::subscribers::transfer::online::stop_asking(&session);
        *session.extension::<SiteChecks>().published.lock().unwrap() = Some((generation_id.clone(), summary.clone()));
        tokio::spawn(async move {
            run_moss_verification_burst(
                &app,
                &session,
                &identity,
                environment,
                &site_id,
                &generation_id,
                &summary,
                PublishVerdictOrigin::Publish,
            )
            .await;
        });
    }
}

/// Whether `config` calls for a moss-hosting verification resume, and the
/// inputs the burst needs if so — carved out from
/// [`resume_moss_verification`] for a direct unit test, the same reasoning
/// as [`fold_control_probe`]'s own carve-out (that function needs a live
/// identity and a running app; this decision needs neither). `None` covers
/// every reason there is nothing to verify: the folder isn't moss-hosted, no
/// site is registered yet, or moss has never published there (no generation
/// to ask the origin about).
///
/// The origin is asked by the id it gave the publish, which the publish record
/// holds; the state names the build in this folder, and the two differ beside a
/// draft. The state's stands in only where there is no record.
pub(crate) fn moss_resume_inputs(
    folder: &Path,
    config: &crate::domain::types::DomainDeploymentConfig,
) -> Option<(String, String)> {
    if config.deploy_method.as_deref() != Some("moss") {
        return None;
    }
    let site_id = config.site_id.clone()?;
    let built = config.last_deployed_generation_id.clone()?;
    let live = moss_build::deploy::publish_record_for(folder, &site_id).map_or(built, |record| record.live_generation_id());
    Some((site_id, live))
}

/// Folder-open counterpart to [`AppPorts::begin_moss_verification`], called
/// from `stack_serving::resume_publish_verification` on every folder open.
///
/// Re-runs the two probes from scratch rather than persisting a verdict
/// and re-arming it the way OnionPress's supervisor does. OnionPress needs a
/// persisted watch because Tor bootstrap is slow; moss hosting's Live row is
/// one control-probe request and one home-page GET, and a remembered "live"
/// from yesterday says nothing about whether the site is up now. No state.toml
/// schema, one network round trip per open. Only readers who wait for the site
/// make moss ask again, for a limited time (`transfer/online.rs`).
///
/// Fire-and-forget like `begin_moss_verification`'s own spawn — this is
/// reached from a command the frontend `await`s on every folder switch, and
/// a live round trip (up to [`MOSS_VERIFY_FETCH_TIMEOUT`] twice: control
/// probe, then home-page fetch) must not hold that up. A no-op when
/// `moss_resume_inputs` finds nothing to verify, or when no identity is
/// resolvable (defensive — `resume_publish_verification` is only ever called
/// for the folder that just opened, whose identity service `set_project`
/// already initialized).
pub(crate) fn resume_moss_verification(app: &tauri::AppHandle, session: &Arc<crate::system::folder_session::FolderSession>) {
    let (app, session) = (app.clone(), session.clone());
    tokio::spawn(async move { check_moss_site(&app, &session).await });
}

/// Checks the generation this folder has published now, and announces what the site answered.
pub(crate) async fn check_moss_site(app: &tauri::AppHandle, session: &Arc<crate::system::folder_session::FolderSession>) {
    use tauri::Manager;
    let folder_path = &*session.folder.to_string_lossy();
    let Ok(config) = crate::domain::config::get_domain_config(folder_path) else { return };
    let Some((site_id, generation_id)) = moss_resume_inputs(&session.folder, &config) else { return };
    let Ok(identity) = app.state::<crate::state::AppState>().resolve_identity_for(&session.folder) else { return };
    let environment = crate::domain::config::resolve_environment(folder_path);
    let summary = session.extension::<SiteChecks>().summary_of(&generation_id);
    run_moss_verification_burst(
        app, session, &identity, environment, &site_id, &generation_id, &summary, PublishVerdictOrigin::Resume,
    )
    .await;
}

/// One check of a site at a time, and what its last publish changed, so that a
/// later check can still answer for each page of that publish.
#[derive(Default)]
struct SiteChecks {
    turn: tokio::sync::Mutex<()>,
    published: std::sync::Mutex<Option<(String, moss_build::deploy::change_record::PageChangeSummary)>>,
}

impl SiteChecks {
    fn summary_of(&self, generation_id: &str) -> moss_build::deploy::change_record::PageChangeSummary {
        let published = self.published.lock().unwrap();
        published.as_ref().filter(|(id, _)| id == generation_id).map(|(_, summary)| summary.clone()).unwrap_or_default()
    }
}

/// How long the home-page GET may take before it counts as unreachable —
/// generous next to the receiver's own probe timeouts, because this fetch
/// crosses the public internet rather than hitting a loopback receiver.
const MOSS_VERIFY_FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// The real work behind [`AppPorts::begin_moss_verification`], run on its own
/// spawned task. Constructs a fresh `MossSetaClient` mirroring `push.rs`'s own
/// (same identity, same environment — re-verified at each call, never cached,
/// since a relaunch or an environment switch between publishes must not reuse
/// a stale client), runs the control probe and the public fetch, folds them
/// through `classify_moss_verification`, and announces the
/// result. Never returns early on a probe failure — `classify_moss_verification`
/// is the one place that interprets `ControlProbe`/`PublicFetch`, so both
/// probes always run and both outcomes always reach it, even when one of them
/// alone would already decide the verdict.
///
/// The page-row probes run only once the control probe confirms this
/// generation. An `Offline`/`Incomplete` verdict has nothing trustworthy to
/// say about any one page either, so `verdict.pages` stays empty and every
/// page row the receipt shows stays `pending`, exactly as honest as the Live
/// row itself in that state.
async fn run_moss_verification_burst(
    app: &tauri::AppHandle,
    session: &Arc<crate::system::folder_session::FolderSession>,
    identity: &Identity,
    environment: HostingEnvironment,
    site_id: &str,
    generation_id: &str,
    summary: &moss_build::deploy::change_record::PageChangeSummary,
    origin: PublishVerdictOrigin,
) {
    let checks = session.extension::<SiteChecks>();
    let _turn = checks.turn.lock().await;
    let folder_path = &*session.folder.to_string_lossy();
    let client = MossSetaClient::for_environment(identity, &environment);

    let live = client.live_generation(site_id).await.map(|live| live.generation_id);
    let control = fold_control_probe(&live, generation_id);

    // The trailing slash matches what a browser actually requests at the
    // site root; `view_site_url` itself never carries one.
    let home_url = format!("{}/", view_site_url(folder_path, site_id, environment));
    let owed = moss_build::deploy::public_pages::unconfirmed_pages(&session.folder, site_id);
    let PublicLook { state, public, http_code, pages } =
        look_at_public_site(&home_url, control, summary, &owed, STILL_SERVED_RETRY_DELAY).await;
    if state == PublishVerdictState::Live {
        remember_confirmed(folder_path, generation_id);
    }
    log::info!(
        target: "deploy",
        "{}",
        verify_burst_log_line(&home_url, generation_id, &live, public, http_code.as_deref(), state)
    );
    let verdict =
        build_moss_verdict(state, folder_path, generation_id, home_url, http_code, pages, origin);

    // Stashed for `get_publish_verdict("moss", folder_path)`: the
    // email composer is a separate webview booted from a fresh URL, so it
    // cannot receive this verdict as an in-memory argument the way
    // `deploy-handler.ts` does — it has to pull it. Written just before the
    // announce, not after, so a composer boot racing this burst never reads
    // a stash one tick staler than the event it also subscribes to. Keyed by
    // `folder_path` — this same function runs both from a
    // just-completed publish and from `resume_moss_verification` on folder
    // open, and a global slot would let either one answer for the wrong
    // folder.
    let folder_state = session.extension::<crate::infra::folder_state::DesktopFolderState>();
    let changed = folder_state.latest_moss_verdict().map(|v| v.state) != Some(state);
    folder_state.set_latest_moss_verdict(Some(verdict.clone()));
    crate::vault::ghost_import::bundle::subscribers::transfer::online::answered(app, session, state, changed);
    crate::events::emit_moss_event_all(app, MossEvent::PublishVerdict(verdict));
}

/// What the public address showed, and the verdict that follows from it.
struct PublicLook {
    state: PublishVerdictState,
    public: PublicFetch,
    http_code: Option<String>,
    pages: Vec<PageVerdict>,
}

/// Everything the burst asks of the public address, folded with the control
/// probe's answer into the verdict. Takes the address and the pages owed a
/// check instead of a session, so a test can stand in for the edge.
async fn look_at_public_site(
    home_url: &str,
    control: ControlProbe,
    summary: &moss_build::deploy::change_record::PageChangeSummary,
    owed: &[UnconfirmedPage],
    retry_delay: std::time::Duration,
) -> PublicLook {
    let (mut public, mut http_code, mut pages) = (PublicFetch::Unreachable, None, Vec::new());
    if let Some(clients) = ProbeClients::new() {
        (public, http_code) = fetch_home_page(&clients, home_url).await;
        if control == ControlProbe::ServingNewGeneration {
            let base_url = home_url.trim_end_matches('/');
            (pages, public) = tokio::join!(
                verify_page_rows(&clients, base_url, summary, retry_delay),
                fetch_changed_pages(&clients, base_url, public, owed, retry_delay),
            );
        }
    }
    PublicLook { state: classify_moss_verification(control, public), public, http_code, pages }
}

/// Record that `generation_id` was found live, which settles the pages its
/// publish record still owed a check. A lost write costs one repeated check.
fn remember_confirmed(folder_path: &str, generation_id: &str) {
    let saved = crate::domain::config::get_domain_config(folder_path).and_then(|mut config| {
        if config.last_verified_generation.as_deref() == Some(generation_id) {
            return Ok(());
        }
        config.last_verified_generation = Some(generation_id.to_string());
        crate::domain::config::save_domain_config(folder_path, &config)
    });
    if let Err(e) = saved {
        log::warn!(target: "deploy", "could not record the confirmed publish: {e}");
    }
}

/// The moss-hosting burst's own verdict construction, carved out of
/// `run_moss_verification_burst` so `target` is set on a path a
/// unit test can reach directly — the burst itself stays untestable without
/// a live network per the comment on the module's own test section.
fn build_moss_verdict(
    state: PublishVerdictState,
    folder_path: &str,
    generation_id: &str,
    url: String,
    http_code: Option<String>,
    pages: Vec<PageVerdict>,
    origin: PublishVerdictOrigin,
) -> PublishVerdict {
    PublishVerdict {
        target: PublishTarget::Moss,
        folder: folder_path.to_string(),
        state,
        origin,
        generation: generation_id.to_string(),
        url,
        http_code,
        // Tor bootstrap percentage is OnionPress-only; moss hosting has no
        // equivalent staged-connection signal.
        bootstrap_pct: None,
        pages,
    }
}

/// The control-probe half of the burst: does seta's own record of the live
/// generation agree with the one this process just published. Pure — carved
/// out of `run_moss_verification_burst` so
/// the fold that actually decides `ControlProbe` has a direct test instead of
/// only being exercised end-to-end against a live network.
fn fold_control_probe(
    live_generation: &Result<Option<String>, moss_build::seta::client::SetaError>,
    generation_id: &str,
) -> ControlProbe {
    match live_generation {
        Err(_) => ControlProbe::Unreachable,
        // A server that cannot yet say which generation is live, moments
        // after this process's own commit succeeded, carries the same
        // "can't confirm this publish" doubt as one that names an older
        // generation outright, so both fold into the same arm rather than
        // inventing a sixth verdict state for it.
        Ok(None) => ControlProbe::ServingOlderGeneration,
        Ok(Some(live_gen)) if live_gen == generation_id => ControlProbe::ServingNewGeneration,
        Ok(Some(_)) => ControlProbe::ServingOlderGeneration,
    }
}

/// The one INFO line a verification burst leaves in the log. Production logs
/// keep INFO and above and are what "Send Logs" uploads, so this is what lets
/// a user's log say what the probes actually answered. 
///
/// Fixed `key=value` fields, each safe to upload: the site's host (never a
/// path or query), the first 8 characters of each generation id, the KIND of
/// a failed live-generation call (never its message), and the public fetch's
/// outcome and status. `live=none` (an answer carrying no generation) and
/// `live=err(..)` (no answer) are different things and stay different here.
/// Pure, so a test pins the format without a network.
fn verify_burst_log_line(
    home_url: &str,
    generation_id: &str,
    live_generation: &Result<Option<String>, moss_build::seta::client::SetaError>,
    public: PublicFetch,
    http_code: Option<&str>,
    state: PublishVerdictState,
) -> String {
    use moss_build::seta::client::SetaError;

    let short = |id: &str| id.chars().take(8).collect::<String>();
    let host = url::Url::parse(home_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .unwrap_or_else(|| "?".to_string());
    let live = match live_generation {
        Ok(Some(id)) => format!("some({})", short(id)),
        Ok(None) => "none".to_string(),
        // Named by hand and never `{e}` / `{e:?}`: both carry the server's
        // message, which would put a response body into an uploaded log.
        Err(e) => {
            let kind = match e {
                SetaError::Http(_) => "http",
                SetaError::Identity(_) => "identity",
                SetaError::Api { .. } => "api",
                SetaError::Parse(_) => "parse",
                SetaError::Io(_) => "io",
                SetaError::Challenge { .. } => "challenge",
                SetaError::SiteLimitReached { .. } => "site_limit_reached",
                SetaError::NotSignedIn { .. } => "not_signed_in",
                SetaError::KeyHasOtherSite { .. } => "key_has_other_site",
                SetaError::TooSoon { .. } => "too_soon",
                SetaError::StorageCapExceeded { .. } => "storage_cap_exceeded",
                SetaError::DeploySuperseded { .. } => "deploy_superseded",
                SetaError::MassRemoval { .. } => "mass_removal",
                SetaError::UpdateRequired { .. } => "update_required",
                SetaError::GatedNotEnforceable { .. } => "gated_not_enforceable",
                SetaError::StaleCopy { .. } => "stale_copy",
            };
            format!("err({kind})")
        }
    };
    let public = match public {
        PublicFetch::Reachable => "reachable",
        PublicFetch::Outdated => "outdated",
        PublicFetch::Unreachable => "unreachable",
    };
    format!(
        "verify_burst: host={host} committed={} live={live} public={public} http={} verdict={state:?}",
        short(generation_id),
        http_code.unwrap_or("none"),
    )
}

/// The HTTP clients of one burst, built once so its requests share
/// connections: a publish can change a thousand pages. Redirects are the one
/// thing the probes disagree about: a Moved row has to SEE a 3xx, every other
/// probe wants the final answer behind one.
struct ProbeClients {
    following: reqwest::Client,
    not_following: reqwest::Client,
}

impl ProbeClients {
    fn new() -> Option<Self> {
        let build = |redirect| {
            crate::system::proxy_reqwest::client_builder()
                .user_agent(crate::system::user_agent())
                .timeout(MOSS_VERIFY_FETCH_TIMEOUT)
                .redirect(redirect)
                .build()
                .ok()
        };
        Some(Self {
            following: build(reqwest::redirect::Policy::default())?,
            not_following: build(reqwest::redirect::Policy::none())?,
        })
    }

    /// GET `url` as a visitor's browser would: redirects followed, no cookies,
    /// no cache bypass. `None` when the request itself failed.
    async fn fetch(&self, url: &str) -> Option<reqwest::Response> {
        self.following.get(url).send().await.ok()
    }
}

/// The attribute moss stamps on the `<html>` element of every page it
/// renders (`assets/templates/shell.html`, versioned per the HTML/CSS
/// contract). It is what the public fetch recognises the site by, chosen
/// because it survives the trip out through a CDN: an edge that rewrites
/// HTML appends to the body — which is why byte identity is not provable
/// from here — but leaves the root element's attributes alone.
const MOSS_PAGE_MARKER: &[u8] = b"data-moss-html-version=";

/// Did this body come out of a moss build? A substring test for the marker
/// above, so a 2xx from a parked domain, a captive portal or a host's own
/// placeholder page cannot read as "your site is live".
fn looks_like_a_moss_page(body: &[u8]) -> bool {
    body.windows(MOSS_PAGE_MARKER.len()).any(|window| window == MOSS_PAGE_MARKER)
}

/// GET the public home page and report whether the public address reaches
/// this site.
/// `Reachable` is a 2xx final response carrying a page moss rendered;
/// everything else is `Unreachable`: a transport failure, a non-2xx answer,
/// or a body no moss build produced.
///
/// Whether the home page is this publish's is asked only when the publish
/// changed it, with every other changed page, by [`fetch_changed_pages`].
async fn fetch_home_page(clients: &ProbeClients, url: &str) -> (PublicFetch, Option<String>) {
    let Some(response) = clients.fetch(url).await else { return (PublicFetch::Unreachable, None) };
    let status = response.status();
    let body = response.bytes().await.unwrap_or_default();
    let outcome = if status.is_success() && looks_like_a_moss_page(&body) {
        PublicFetch::Reachable
    } else {
        PublicFetch::Unreachable
    };
    (outcome, Some(status.as_u16().to_string()))
}

/// How many changed pages are fetched at once.
const CHANGED_PAGE_FETCHES: usize = 8;

/// Fold the pages this publish changed into `home`, the home page's outcome:
/// `Reachable` only when each address answers a plain GET, as a browser sends
/// it, with the page as published. A page that does not is asked once more
/// after `retry_delay`, as a removed row is. An unreachable home page already
/// decides the verdict, so nothing more is asked.
async fn fetch_changed_pages(
    clients: &ProbeClients,
    base_url: &str,
    home: PublicFetch,
    owed: &[UnconfirmedPage],
    retry_delay: std::time::Duration,
) -> PublicFetch {
    use futures::StreamExt;

    if home != PublicFetch::Reachable {
        return home;
    }
    let mut left: Vec<(UnconfirmedPage, PublicFetch)> = owed.iter().map(|page| (page.clone(), PublicFetch::Outdated)).collect();
    for delay in [std::time::Duration::ZERO, retry_delay] {
        if left.is_empty() {
            return PublicFetch::Reachable;
        }
        tokio::time::sleep(delay).await;
        left = futures::stream::iter(left)
            .map(|(page, _)| async move {
                let outcome = fetch_changed_page(clients, &page_url(base_url, &page.address), &page).await;
                (page, outcome)
            })
            .buffered(CHANGED_PAGE_FETCHES)
            .filter(|(_, outcome)| std::future::ready(*outcome != PublicFetch::Reachable))
            .collect()
            .await;
    }
    if left.iter().any(|(_, outcome)| *outcome == PublicFetch::Outdated) {
        PublicFetch::Outdated
    } else if left.is_empty() {
        PublicFetch::Reachable
    } else {
        PublicFetch::Unreachable
    }
}

/// An answer that is not the published page is `Outdated`, a 404 for a page
/// just added included: the address still shows the site as it was. A server
/// error or no answer says nothing about which version is there.
async fn fetch_changed_page(clients: &ProbeClients, url: &str, page: &UnconfirmedPage) -> PublicFetch {
    let Some(response) = clients.fetch(url).await else { return PublicFetch::Unreachable };
    let status = response.status();
    if status.is_server_error() {
        return PublicFetch::Unreachable;
    }
    match response.bytes().await {
        Ok(body) if status.is_success() && page.is_served_by(&body) => PublicFetch::Reachable,
        Ok(_) => PublicFetch::Outdated,
        Err(_) => PublicFetch::Unreachable,
    }
}

/// GET `url` and hand back the status it answered with, or `None` when the
/// request itself failed. Two of the three page-row kinds differ only in
/// what they make of that number — an Added row wants any 2xx, a Removed
/// row wants exactly 404 — so the IO lives here once and each row's own
/// promise stays a one-line test at the call site. `None` is never evidence
/// in either direction: unreachable says nothing about the site.
async fn fetch_status(clients: &ProbeClients, url: &str) -> Option<reqwest::StatusCode> {
    clients.fetch(url).await.map(|r| r.status())
}

/// A Moved row's own check: the old URL must still lead to the new one.
/// moss's own redirect stub is a real file answering 200 with a
/// meta-refresh, and a host that turned the rename into a server-side
/// redirect answers 3xx naming the new path — both keep the promise the row
/// makes, so this probe must see the 3xx instead of quietly following it.
async fn fetch_leads_to(clients: &ProbeClients, url: &str, new_path: &str) -> bool {
    let Ok(response) = clients.not_following.get(url).send().await else { return false };
    if response.status().is_success() {
        return true;
    }
    if !response.status().is_redirection() {
        return false;
    }
    response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|location| location_points_at(location, new_path))
}

/// Does a `Location` header name `new_path`? Hosts write the same
/// destination as an absolute URL, a root-relative path, with or without a
/// trailing slash, so the comparison is on the path's tail with the
/// decoration stripped.
fn location_points_at(location: &str, new_path: &str) -> bool {
    let target = new_path.trim_matches('/');
    let seen = location.split(['?', '#']).next().unwrap_or(location).trim_end_matches('/');
    !target.is_empty() && seen.ends_with(target)
}

/// Join a site's base URL (no trailing slash) with one of its pretty page
/// paths. `PageChangeRecord` paths come straight off the article map, which
/// — per `redirects::generate_redirect_html`'s own comment — never carries a
/// leading slash; tolerating one anyway costs nothing and avoids a doubled
/// slash if that ever changes.
fn page_url(base: &str, pretty_path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), pretty_path.trim_start_matches('/'))
}

/// The page-row half of the verification burst: probe exactly the rows the
/// receipt shows — the page rows and the removed-address rows `change_record::capped_rows` selects, the same
/// selection the receipt payload is filled from — one GET per row, judged by
/// what its own kind promises. `path` on every returned [`PageVerdict`]
/// echoes the record's own `path` (never the URL that was actually fetched),
/// so the frontend can match a verdict back to its row by `(kind, path)`
/// alone.
///
/// One rule for page and address rows: a removed row
/// that does not answer 404 is probed once more after `retry_delay`, and
/// only that second answer settles it. The verdict is emitted once, after
/// both passes, so a row awaiting its re-check stays pending on screen.
async fn verify_page_rows(
    clients: &ProbeClients,
    base_url: &str,
    summary: &moss_build::deploy::change_record::PageChangeSummary,
    retry_delay: std::time::Duration,
) -> Vec<PageVerdict> {
    use moss_build::deploy::change_record::{capped_rows, PageChangeKind};

    let rows = capped_rows(&summary.records, &summary.removed_addresses);
    let mut out = Vec::new();
    for record in rows.pages {
        let ok = match record.kind {
            // Reachability, not byte identity, as for the home page. An added
            // page's URL answering
            // is what the row promises; what it serves is the origin's
            // business, and the control probe has already vouched for that.
            PageChangeKind::Added => {
                let url = page_url(base_url, &record.path);
                fetch_status(clients, &url).await.is_some_and(|status| status.is_success())
            }
            PageChangeKind::Moved => {
                let old_path = record.old_path.as_deref().unwrap_or_default();
                let url = page_url(base_url, old_path);
                fetch_leads_to(clients, &url, &record.path).await
            }
            // The one row whose promise is the inverse of every other's: the
            // old URL is expected to be gone, so only an actual 404 counts.
            PageChangeKind::Removed => {
                let url = page_url(base_url, &record.path);
                fetch_status(clients, &url).await == Some(reqwest::StatusCode::NOT_FOUND)
            }
        };
        out.push(PageVerdict {
            kind: record.kind.into(),
            path: record.path.clone(),
            ok,
        });
    }
    // Removed addresses are judged like a removed page: the old address is
    // expected to be gone, so only a 404 counts. They answer under the same
    // `Removed` kind; the receipt tells the two row shapes apart by the row.
    for address in rows.addresses {
        let url = page_url(base_url, &address.path);
        out.push(PageVerdict {
            kind: PublishReceiptPageKind::Removed,
            path: address.path.clone(),
            ok: fetch_status(clients, &url).await == Some(reqwest::StatusCode::NOT_FOUND),
        });
    }
    let still: Vec<usize> = (0..out.len())
        .filter(|&i| out[i].kind == PublishReceiptPageKind::Removed && !out[i].ok)
        .collect();
    if !still.is_empty() {
        tokio::time::sleep(retry_delay).await;
        for i in still {
            let url = page_url(base_url, &out[i].path);
            out[i].ok = fetch_status(clients, &url).await == Some(reqwest::StatusCode::NOT_FOUND);
        }
    }
    out
}

/// How long a removed row that still answers, or a changed page that is not
/// current, waits before its one re-check.
/// The host purges its edge cache asynchronously after a commit, so a file
/// removed a moment ago can answer 200 for a short while; one settled
/// verdict taken too early would show a correct publish as failed. The burst
/// had no timer of its own (the control probe is a single read), so this is
/// the only one.
const STILL_SERVED_RETRY_DELAY: std::time::Duration = std::time::Duration::from_secs(3);

/// Re-derive the publish read model now that the record has moved, and stash it.
///
/// Returns what the caller should PUSH — `None` when there is nothing new to
/// say, either because no manifest is advertised or because
/// the session is no longer the open folder.
///
/// Split from `record_landed` so the state transition is testable without a
/// `tauri::AppHandle`; the emit is the only thing left outside it.
async fn recompute_after_landing(
    session: &crate::system::folder_session::FolderSession,
    folder: &Path,
    target: &str,
) -> Option<change_set::ChangeSet> {
    let folder_state = session.extension::<crate::infra::folder_state::DesktopFolderState>();
    let mp = MossPaths::new(folder);

    // A publish landing changes one of the change set's two inputs — the
    // publish record — so it must recompute the read model exactly as a seal
    // does. Clearing the stash instead would leave the frontend to invent the
    // answer, but both inputs are readable right now and `classify` is pure.
    //
    // Read the record back from DISK rather than taking the snapshot the caller
    // just built, so a failed save and the plugin path (which may have no
    // manifest to record at all) take this same branch instead of special cases.
    //
    // Diff against the LIVE sealed manifest, not the one that was published:
    // they differ exactly when the author edited during the publish, and then
    // the recompute yields the true remainder — the case no arrival-order
    // heuristic in the UI could ever get right.
    let record = published_record::load_for(&mp, Some(target));
    let recomputed = {
        let live = folder_state.current_sealed_manifest.lock().await;
        live.as_ref().map(|m| change_set::classify(record.as_ref(), m.site_hashes_view()))
    };

    match recomputed {
        // The event payload names no folder, so only the open folder's answer
        // is pushed; a session that was replaced keeps its own stash.
        Some(cs) => folder_state.apply_change_set(Some(cs)).await.filter(|_| session.is_current()),
        // No manifest is advertised, so there is nothing to diff against and no
        // honest answer to give. `None` ("no answer yet") beats the pre-publish
        // one, which describes work that is now live.
        None => {
            folder_state.clear_change_set().await;
            None
        }
    }
}

#[cfg(test)]
#[path = "app_seam_tests.rs"]
mod tests;
