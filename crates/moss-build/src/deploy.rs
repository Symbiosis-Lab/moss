//! The publish half that needs no window — which is the whole
//! publish.
//!
//! All three bodies live here: the prebuilt-directory path ([`prebuilt`]),
//! the moss-hosted one ([`push`]) and the plugin-owned one
//! ([`plugin_push`]), over the machinery they share — the
//! single-flight latch, the upload window and its per-file routing, the
//! mass-removal safety gate, the record a landed publish writes ([`landed`]),
//! and the progress vocabulary they report through. What the app adds is a
//! *sink* ([`progress::DeploySink`]) and four answers ([`crate::build::ports::deploy`]);
//! the app's own deploy seam module is both, in one file, deliberately.
//!
//! What stays in the app's own deploy module is everything *before* a publish
//! body, and it is app-shaped for one reason: a long-lived process with a file
//! watcher has in-flight build work to drain and a sealed manifest sitting in
//! session state. A terminal publish has neither. So the Tauri commands, that
//! resolution, and the build-liveness listener stayed.

pub(crate) mod profile;
pub mod dry_run;
pub(crate) mod removal_gate;
pub mod freeze;
pub mod mass_remove;
pub mod landed;
// The bytes and one record behind every landed publish, read from
// the same sealed-manifest pass `landed::record_landed` already makes. No CLI
// verb yet — `moss versions` and restore are later slices.
pub mod history;
// The Added/Moved/Removed page rows a publish receipt shows, merged from a
// completion's change set, its detected renames, and the article maps.
// Pure — no filesystem, no network.
pub mod change_record;
// Publishing by writing files into a destination moss writes itself: the
// upload order, the published-files record and the destinations.
pub mod direct;
// What a publish that builds its own site does AROUND the build: catch the
// seal, and answer the app-shaped ports with nothing. Shared by `push` and
// `plugin_push`, which is why it is not inside either.
pub mod one_shot;
// The deploy hook's context and the github-pages subpath guard. `pub(crate)`:
// its only user is `plugin_push`, in this crate.
pub(crate) mod plugin_context;
pub mod plugin_push;
pub mod prebuilt;
mod publish_error;
pub use publish_error::PublishError;
pub use removal_gate::{proposed_redirects, ProposedRedirect};
// The gate that reads the deploy target's declared `setup` block against this
// user's settings and credential store: what is still missing, and the refusal
// a publish gets when something is. It sits beside the other publish
// refusal, `refuse_publish` below, rather than under `plugins/contributions`:
// it reads the manifest but depends on discovery, the registry and the
// credential store, and the two refusals are asked by the same call sites.
pub mod publish_setup;
pub mod public_pages;
pub mod push;
pub mod remote_pictures;
// Cross-process exclusion for the machine-scoped OnionPress stack: the install
// lock the app takes, and the publish lease a terminal publish writes. Here
// rather than app-side because `moss publish` is the second process the
// exclusion exists for, and it cannot see the desktop app.
pub mod stack_activity;
pub mod progress;
pub mod route;
pub mod upload;
pub(crate) mod transfer;

use serde::{Deserialize, Serialize};
use specta::Type;

/// Where a moss-hosted site's apex and `www` A records point.
///
/// `domain-connect/mosspub.com.website.json` — the template a DNS provider
/// applies for the user — repeats this address, and `provider_tests.rs` fails
/// if they disagree: a stale template writes a dead address into a real zone.
pub const MOSSPUB_VPS_IP: &str = "45.76.13.224";

/// Result of a push operation.
///
/// The frontend's contract for `push_site`, and only that. A terminal
/// publish's outcome type is [`DeployReport`], which wraps this — plugin
/// outcomes do not belong here, because a plugin reports a sentence and no
/// counts and this type's counts are seta's real ones.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PushResult {
    /// Push succeeded, site is live.
    Success {
        url: String,
        /// Files this publish transferred: the client's own count of what the
        /// hosting server asked for, not the size of the site.
        files_uploaded: u32,
        files_removed: u32,
        /// The generation the live check asks the hosting server about. Not the
        /// sealed id, which covers drafts too; your own server names none, so
        /// there it is the sealed id.
        generation_id: String,
    },
    /// No site_id configured — user needs to run setup first.
    NeedsSetup,
}

impl PushResult {
    /// Whether bytes reached the target — the condition every publish path
    /// stamps the folder on. The one owner of that question: the app's
    /// moss-hosted call site asks it through here, and
    /// [`DeployReport::landed`] delegates to it.
    pub fn landed(&self) -> bool {
        match self {
            PushResult::Success { .. } => true,
            PushResult::NeedsSetup => false,
        }
    }
}

/// What a finished `moss publish` gives the terminal.
///
/// Wider than [`PushResult`] — the frontend's contract for `push_site` —
/// because the two kinds of publish moss can run know different things about
/// what they did. seta answers a commit with exactly which files it updated
/// and removed. A deploy plugin is handed a directory, uploads it however its
/// target works, and reports back one sentence plus whatever it measured;
/// moss counts nothing at the far end and cannot. Flattening the plugin route
/// onto `PushResult` is what made `files_removed: 0` a fabricated number, and
/// what dropped the plugin's own sentence on the floor.
#[derive(Debug)]
pub enum DeployReport {
    /// moss's own hosting, or a prebuilt upload — carried whole rather than
    /// re-spelled, so seta's counts and its setup refusal have one shape in
    /// the tree and this enum adds only what is genuinely new.
    Push(PushResult),
    /// A deploy plugin published. `message` is the plugin's own sentence,
    /// printed unchanged — for OnionPress it is the outcome of the receiver's
    /// dual-probe reachability check ("live on Tor at …" versus "Published to
    /// …"), which is the only reachability answer a terminal publish has,
    /// because moss runs no probe of its own on this route.
    Plugin {
        url: String,
        message: Option<String>,
    },
    /// `--dry-run`: the build ran, nothing was sent.
    DryRun(Box<dry_run::DryRun>),
    /// `--check` on your own server: each step up to the first that failed;
    /// nothing was built or sent.
    Checked(direct::check::Checked),
}

impl DeployReport {
    /// Whether bytes reached the target — [`PushResult::landed`] owns the
    /// question for everything that arrived as a push. A plugin that reported
    /// success WITH a deployment is the plugin route's own proof of landing;
    /// every other plugin outcome is an `Err` before it gets here.
    pub fn landed(&self) -> bool {
        match self {
            DeployReport::Push(result) => result.landed(),
            DeployReport::Plugin { .. } => true,
            DeployReport::DryRun(_) | DeployReport::Checked(_) => false,
        }
    }

    /// The address the publish is live at, which every copy links back to.
    pub fn site_url(&self) -> Option<&str> {
        match self {
            DeployReport::Push(PushResult::Success { url, .. }) | DeployReport::Plugin { url, .. } => Some(url),
            _ => None,
        }
    }
}

impl From<PushResult> for DeployReport {
    fn from(result: PushResult) -> Self {
        DeployReport::Push(result)
    }
}

/// URL for the post-publish success surfaces — the "View site" toast action,
/// the CLI "Site published:" line, and the frontend's post-website walk: the
/// custom domain once DNS is verified, otherwise the site's subdomain URL.
///
/// The custom domain only wins in the Production environment — it serves the
/// production site, so a staging/local deploy's success URL must stay on the
/// environment's own subdomain or "View site" silently shows prod content.
///
/// Reads state.toml fresh at the moment of use so a domain the orchestrator
/// verified during THIS deploy, and the address this publish just stored, are
/// already reflected. Never use this for `record_publish` — the saved
/// `last_deployment_url` must stay the subdomain URL (caption invariant, see
/// `build_deployment_status`).
pub fn view_site_url(
    folder_path: &str,
    site_id: &str,
    env: crate::config::environment::HostingEnvironment,
) -> String {
    let config = crate::build::site_config::get_domain_config(folder_path).unwrap_or_default();
    view_site_url_for(&config, site_id, env)
}

/// [`view_site_url`] for a caller already holding the folder's domain config.
pub fn view_site_url_for(
    config: &crate::config::deployment::DomainDeploymentConfig,
    site_id: &str,
    env: crate::config::environment::HostingEnvironment,
) -> String {
    let custom = (env == crate::config::environment::HostingEnvironment::Production)
        .then(|| crate::config::deployment::live_custom_domain_url(config))
        .flatten();
    custom
        .or_else(|| config.site_url.clone().filter(|url| env.serves(site_id, url)))
        .unwrap_or_else(|| env.assumed_site_url(site_id))
}

/// The address moss hosting answered a publish with, if it is this site's on
/// this environment's hosting. It is another machine's word and is baked into
/// every page's canonical link, so anything else is dropped and the caller
/// falls back to the suffix rule.
pub(crate) fn hosted_address(
    env: &crate::config::environment::HostingEnvironment,
    site_id: &str,
    answered: &str,
) -> Option<String> {
    let url = answered.trim().trim_end_matches('/');
    if env.serves(site_id, url) {
        return Some(url.to_string());
    }
    log::warn!(target: "deploy", "hosting answered an address that is not this site's ({answered}); keeping the default");
    None
}

/// The address a build of `folder` would use now, when a manifest `built` for
/// another address (`None`: built before manifests recorded one) bakes the
/// wrong one into every page. A local address never counts: there is nothing
/// better to bake. A failed resolve is the caller's to judge.
pub fn moved_site_url(built: Option<&str>, folder: &str) -> Result<Option<crate::build::site_url::SiteUrl>, String> {
    let now = crate::build::site_url::resolve_for_project(folder, None)?;
    Ok((now.is_deployed() && built != Some(now.as_str())).then_some(now))
}

#[cfg(test)]
mod hosting_address_tests {
    fn folder(site: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".moss")).unwrap();
        std::fs::write(dir.path().join(".moss/config.toml"), format!("schema_version = 6\n\n[site]\n{site}")).unwrap();
        dir
    }

    #[test]
    fn moss_hosting_refuses_an_address_with_a_path() {
        let dir = folder("url = \"https://example.edu/~alice/\"\n");
        let err = super::hosting_serves_this_address(dir.path().to_str().unwrap()).unwrap_err();
        assert!(err.contains("[site] url") && err.contains("https://example.edu/~alice/"), "{err}");
        for ok in ["url = \"https://example.org/\"\n", "domain = \"example.org\"\n", ""] {
            let dir = folder(ok);
            assert!(super::hosting_serves_this_address(dir.path().to_str().unwrap()).is_ok(), "{ok}");
        }
    }

    #[test]
    fn a_build_moved_only_when_its_address_differs_from_a_deployed_one() {
        let dir = folder("url = \"https://blog.example.org/\"\n");
        let moved = |built| super::moved_site_url(built, dir.path().to_str().unwrap()).unwrap().map(|url| url.as_str().to_string());
        let now = Some("https://blog.example.org".to_string());
        assert_eq!(moved(Some("https://blog.example.org")), None);
        assert_eq!(moved(None), now, "a manifest that recorded no address rebuilds once");
        assert_eq!(moved(Some("http://localhost")), now);
        assert_eq!(moved(Some("https://old.example.com")), now);

        let local = folder("");
        for built in [None, Some("https://blog.example.org")] {
            assert_eq!(super::moved_site_url(built, local.path().to_str().unwrap()).unwrap(), None, "never rebuild toward localhost");
        }
    }
}

#[cfg(test)]
mod view_site_url_tests {
    use super::view_site_url;
    use crate::config::deployment::DomainDeploymentConfig;
    use crate::config::environment::HostingEnvironment;

    fn folder_with(domain: Option<&str>, dns_configured: bool) -> tempfile::TempDir {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().to_str().unwrap();
        let config = DomainDeploymentConfig {
            site_id: Some("her-blog".to_string()),
            ..Default::default()
        };
        crate::vault::deployment_state::save_domain_config(path, &config).expect("write state.toml");
        crate::vault::deployment_state::record_site_id(path, "her-blog").expect("write the site id");
        // Domain is authored intent (config.toml); dns verification is an
        // observation (state.toml). Written through their real writers so
        // these tests exercise the same read path the app does.
        if let Some(domain) = domain {
            crate::vault::config::save_site_str(path, "domain", domain).expect("write config.toml");
        }
        if dns_configured {
            crate::vault::deployment_state::update_domain_observation(path, |mut o| {
                o.dns_configured = true;
                o.checked_at = "2026-01-01T00:00:00Z".to_string();
                Some(o)
            })
            .expect("write observation");
        }
        dir
    }

    #[test]
    fn prefers_custom_domain_once_dns_is_configured() {
        let dir = folder_with(Some("example.com"), true);
        assert_eq!(
            view_site_url(
                dir.path().to_str().unwrap(),
                "her-blog",
                HostingEnvironment::Production
            ),
            "https://example.com"
        );
    }

    #[test]
    fn staging_deploys_ignore_the_custom_domain() {
        // The custom domain serves the PRODUCTION site. A staging deploy's
        // "View site" must land on what was just deployed — the staging
        // subdomain — not silently show prod content.
        let dir = folder_with(Some("example.com"), true);
        assert_eq!(
            view_site_url(
                dir.path().to_str().unwrap(),
                "her-blog",
                HostingEnvironment::Staging
            ),
            "https://her-blog.staging.mosspub.com"
        );
    }

    /// Without a verified custom domain the site is where hosting last said
    /// it is, for the site and environment that publish was to.
    #[test]
    fn prefers_the_address_hosting_gave_over_the_assumed_one() {
        let dir = folder_with(None, false);
        let path = dir.path().to_str().unwrap();
        crate::vault::deployment_state::set_site_url(path, Some("https://her-blog.mosspub.com".to_string())).unwrap();
        assert_eq!(view_site_url(path, "her-blog", HostingEnvironment::Production), "https://her-blog.mosspub.com");
        assert_eq!(view_site_url(path, "her-blog", HostingEnvironment::Staging), "https://her-blog.staging.mosspub.com");
        crate::vault::deployment_state::set_site_url(path, Some("https://her-blog-test.mosspub.page".to_string())).unwrap();
        assert_eq!(view_site_url(path, "her-blog", HostingEnvironment::Staging), "https://her-blog-test.mosspub.page");
        assert_eq!(view_site_url(path, "her-blog", HostingEnvironment::Production), "https://her-blog.mosspub.page");
        assert_eq!(view_site_url(path, "other-site", HostingEnvironment::Production), "https://other-site.mosspub.page");

        let dir = folder_with(Some("example.com"), true);
        let path = dir.path().to_str().unwrap();
        crate::vault::deployment_state::set_site_url(path, Some("https://her-blog.mosspub.page".to_string())).unwrap();
        assert_eq!(view_site_url(path, "her-blog", HostingEnvironment::Production), "https://example.com");
    }

    #[test]
    fn falls_back_to_subdomain_while_dns_unverified() {
        let dir = folder_with(Some("example.com"), false);
        assert_eq!(
            view_site_url(
                dir.path().to_str().unwrap(),
                "her-blog",
                HostingEnvironment::Production
            ),
            "https://her-blog.mosspub.page"
        );
    }

    #[test]
    fn falls_back_to_subdomain_without_custom_domain() {
        let dir = folder_with(None, true);
        assert_eq!(
            view_site_url(
                dir.path().to_str().unwrap(),
                "her-blog",
                HostingEnvironment::Production
            ),
            "https://her-blog.mosspub.page"
        );
    }

    #[test]
    fn falls_back_when_no_state_file_exists() {
        let dir = tempfile::TempDir::new().unwrap();
        assert_eq!(
            view_site_url(
                dir.path().to_str().unwrap(),
                "her-blog",
                HostingEnvironment::Staging
            ),
            "https://her-blog.staging.mosspub.com"
        );
    }
}

/// Bring publish's own inputs down from the cloud before the publish commits
/// the user to anything.
///
/// The identity key (`.moss/identity/secret-key`) lives inside the synced
/// vault, so a plain read of an evicted one returns `EDEADLK` under the
/// dataless fail-fast policy. `resolve_sealed_manifest_for_deploy` loads the
/// identity in its LAST step, after draining the whole media queue, so on the
/// reported site (the EDEADLK identity-file bug) the user waited minutes at
/// "Preparing to publish…" to be told `Resource deadlock avoided (os error 11)`.
///
/// Here, the failure arrives in seconds — and usually stops being a failure at
/// all, because asking is what makes a file arrive.
///
/// A file that is genuinely absent passes: publish has always been allowed to
/// mint an identity on first use, and `materialize_input` answers only the
/// cloud question. Only "present, but the bytes are elsewhere" stops here.
///
/// Every publish asks this, `moss publish --prebuilt` included: a plain read of
/// the same key would report the raw `EDEADLK`.
pub async fn preflight_publish_inputs(folder_path: &std::path::Path) -> Result<(), String> {
    use crate::build::cloud_readiness::{materialize_input, INTERACTIVE_DEADLINE};

    let inputs = [crate::identity::keypair::key_file_path(folder_path), crate::identity::Identity::identity_path(folder_path)];
    let stalled: Option<std::path::PathBuf> = tokio::task::spawn_blocking(move || {
        // `materialize_input` blocks for up to the deadline, so it runs off the
        // async runtime — a publish must not park a runtime worker for 15s.
        inputs
            .into_iter()
            .find(|p| materialize_input(p, INTERACTIVE_DEADLINE).is_err())
    })
    .await
    .map_err(|e| format!("Pre-publish check failed: {e}"))?;

    let Some(path) = stalled else { return Ok(()) };
    let provider = crate::build::cloud_readiness::provider::detect_from_path(folder_path)
        .and_then(|p| p.display_name())
        .unwrap_or("the cloud");
    log::warn!(
        "publish: {} is still in the cloud after the pre-flight wait — refusing to start",
        path.display()
    );
    Err(format!(
        "Your site's identity is still downloading from {provider}. \
         moss has asked for it — try publishing again in a moment."
    ))
}

/// [`publish_refusal`] as text, for the callers that only stop.
pub fn refuse_publish(folder_path: &str) -> Result<(), String> {
    let _phase = crate::build::phase::PhaseTrace::start("local_checks");
    publish_refusal(folder_path).map_or(Ok(()), |r| {
        profile::refused(r.kind);
        Err(r.text)
    })
}

/// A publish needs every data file the build read, or the published pages lack that feature.
pub fn pack_missing_refusal_text(files: &[String]) -> String {
    format!("This build is missing data files: {}. Set MOSS_PACK_DIR to a folder that holds them, or reinstall moss, then build again.", files.join(", "))
}

/// A refused publish: which rule refused it and the text a person reads.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Refusal {
    pub kind: RefusalKind,
    pub text: String,
}

/// Which rule refused a publish; `moss publish --dry-run --json` prints it in
/// snake case, and this list is the whole vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalKind {
    UnresolvedInputs,
    MissingReferences,
    /// The build went without data files, so its pages lack a feature.
    PackMissing,
    DraftsLinked,
    LinksInCloud,
    LinksInFlight,
    PendingDerivations,
    /// The last build failed, so there is no generation of it to publish.
    BuildUnfinished,
    Removals,
    StaleContent,
    OutputCollision,
    NoEnvironment,
    ForeignInputs,
    /// The server says this folder's key does not own the site.
    NotOwner,
    /// Another copy of the folder published after this one.
    StaleCopy,
    /// A folder with a site, or one that was signed in, has no usable key.
    NotSignedIn,
    /// The folder's moderation log has events and no trusted key verifies any.
    ModerationUnverified,
    /// The server says the name a first publish would register is taken.
    NameTaken,
}

impl Refusal {
    pub(crate) fn new(kind: RefusalKind, text: String) -> Self {
        Self { kind, text }
    }
}

/// The rule that refuses this folder's publish, if one does, with its text.
///
/// First: the site points at a file that does not exist.
///
/// A published site cannot contain a broken file. moss will not paper over one
/// either — the blueprint grid the author sees locally is a preview affordance
/// and ships nowhere — so the only honest options are to fix the reference or
/// not to publish. This is the second one.
///
/// There is deliberately NO override. An override would make the refusal
/// advisory, which is the same as not having one: the damage lands on a
/// stranger's screen, and the person who chose it can never see the result,
/// because their own preview looks the same either way.
///
/// THE GATE, NOT THE MESSAGE. The app reads the same completed preflight
/// projection before it calls publish, so a user normally gets its clickable
/// occurrence list instead. This exists so the guarantee holds for every
/// other caller too: the CLI, a plugin deploy, a second call site added later.
///
/// The verdict comes from the last build's own resolver
/// (`BuildRecords`), never from a fresh scan. A second scan
/// would be a second opinion about the same question, free to disagree with the
/// site that was actually built.
///
/// Absent means "no build in this session", not "clean"; a headless build
/// records its verdict here too, so the CLI is refused on the same evidence
/// the app is.
///
/// Also refused: a generation can seal before a video it dispatched (or that
/// video's poster) has finished encoding, and a publish landing in that
/// window would otherwise ship a page referencing bytes this build never
/// wrote. `build::manifest::link_audit::dead_links_among_promises` — run on
/// every seal via `build.rs`'s `record_promise_gate` — is what tells that
/// case apart from an ordinary missing file: it is this build's OWN
/// still-pending promise, not something broken. Distinct wording,
/// `in_flight_refusal_text`: "fix this" would be the wrong thing to tell an
/// author about a video moss itself hasn't finished encoding yet.
///
/// Also refused: a structural source (a page, `config.toml`, the user
/// stylesheet) this build could not read falls back to last-known content
/// instead of failing the build. The publish it might go on to make is still
/// built on that carried-forward content, and that is what THIS rule refuses:
/// not because the site is wrong, but because shipping it without saying so
/// would let a source stay stale indefinitely with no signal that anything
/// needed attention.
///
/// Also refused: the last build produced no generation (`BuildEnd`). The one
/// still on offer is from the build before it, and publishing that would
/// drop the latest edits without saying so.
///
/// Also refused: the build would stop serving an address the last publish
/// served, and not because the author deleted its source —
/// `removal_gate`. An address is a promise to every link and subscription
/// stored elsewhere; the author keeps it working or accepts losing it
/// (`moss publish --accept-removals`), and the same set never asks twice.
pub fn publish_refusal(folder_path: &str) -> Option<Refusal> {
    use crate::system::build_records::BuildEnd;
    let records = crate::system::build_records::records();
    if let Some(projection) = records.publish_preflight(folder_path) {
        if !projection.unresolved_inputs.is_empty() {
            return Some(Refusal::new(RefusalKind::UnresolvedInputs, stale_source_refusal_text(&projection.unresolved_inputs)));
        }
        if !projection.missing_references.is_empty() {
            return Some(Refusal::new(RefusalKind::MissingReferences, refusal_text(&projection.missing_references)));
        }
        if !projection.drafts_linked.is_empty() {
            return Some(Refusal::new(RefusalKind::DraftsLinked, drafts_linked_refusal_text(&projection.drafts_linked)));
        }
    }
    let missing_packs = records.pack_misses(folder_path);
    if !missing_packs.is_empty() {
        return Some(Refusal::new(RefusalKind::PackMissing, pack_missing_refusal_text(&missing_packs)));
    }
    if let Some(promised) = records.promised_dead_links(folder_path) {
        if !promised.in_cloud.is_empty() {
            return Some(Refusal::new(RefusalKind::LinksInCloud, cloud_refusal_text(&promised.in_cloud)));
        }
        if !promised.links.is_empty() {
            return Some(Refusal::new(RefusalKind::LinksInFlight, in_flight_refusal_text(promised.links.len())));
        }
    }
    if let Some(events) = records.unverifiable_moderation(folder_path).filter(|n| *n > 0) {
        return Some(Refusal::new(
            RefusalKind::ModerationUnverified,
            crate::build::features::comment::link_block::unverifiable_text(events),
        ));
    }
    if let Some(pending) = records.pending_derivations(folder_path).filter(|n| *n > 0) {
        return Some(Refusal::new(RefusalKind::PendingDerivations, derivations_refusal_text(pending)));
    }
    // After the rules above, whose text names what to fix.
    match records.build_end(folder_path) {
        Some(BuildEnd::Failed) => return Some(Refusal::new(
            RefusalKind::BuildUnfinished,
            "Nothing published — the last build failed. Change a page to build again, then publish.".to_string(),
        )),
        Some(BuildEnd::SourcesUnread(sources)) => {
            return Some(Refusal::new(RefusalKind::UnresolvedInputs, stale_source_refusal_text(&sources)));
        }
        Some(BuildEnd::Downloading) => return Some(Refusal::new(
            RefusalKind::UnresolvedInputs,
            "Nothing published — a file is still downloading from the cloud. Publish again once it arrives.".to_string(),
        )),
        Some(BuildEnd::Publishable) | None => {}
    }
    removal_gate::refusal_for(folder_path).map(|text| Refusal::new(RefusalKind::Removals, text))
}

/// Every refusal a sealed build can earn before the first byte leaves, in the
/// order each publish route asks them. One sequence so the routes cannot
/// disagree about what is publishable.
pub(crate) fn refuse_before_upload(folder: &std::path::Path, sealed: &crate::build::manifest::SealedManifest) -> Result<(), String> {
    use profile::gate;
    gate("output_collisions", removal_gate::refuse_output_collisions(sealed))?;
    gate("stale_generation", removal_gate::refuse_stale_generation(folder, sealed))?;
    refuse_publish(&folder.to_string_lossy())?;
    let _checks = crate::build::phase::PhaseTrace::start("local_checks");
    gate("foreign_inputs", refuse_foreign_inputs(sealed, folder))?;
    gate("unresolved_inputs", refuse_unresolved_inputs(sealed))?;
    gate("place_map_pack", refuse_unusable_landscape(folder, sealed))
}

/// A site that asks for the installed place-map pack publishes only a
/// generation drawn with it; otherwise that build drew moss's own map. Judged
/// from the seal, so a pack repaired after the build still needs a rebuild. A
/// pack still in the cloud is refused earlier, as an unresolved input.
pub fn refuse_unusable_landscape(folder: &std::path::Path, sealed: &crate::build::manifest::SealedManifest) -> Result<(), String> {
    let paths = crate::moss_paths::MossPaths::new(folder);
    let Ok(Some(text)) = crate::build::site_config::read_managed_toml_no_wait(&paths.config()) else { return Ok(()) };
    let Ok(cfg) = crate::config::ConfigFile::parse(&text) else { return Ok(()) };
    if crate::build::place_map::wanted_landscape(&cfg).is_none()
        || sealed.input_evidence().is_some_and(crate::build::place_map::drew_installed_pack)
    {
        return Ok(());
    }
    Err("Nothing published — this build drew moss's own place map, not the pack in .moss/maps/ the site asks for. Install the pack with `moss migrate --apply`, build again, then publish.".to_string())
}

/// Refuse the exact generation selected for upload when it was rendered with
/// unresolved source inputs. A later arrival cannot rewrite this evidence;
/// a later seal is required to clear it.
pub fn refuse_unresolved_inputs(sealed: &crate::build::manifest::SealedManifest) -> Result<(), String> {
    if sealed.input_evidence().is_none() && !sealed.source_to_output().is_empty() {
        return Err("Nothing published — this generation has no source-read evidence. Rebuild the folder and retry.".to_string());
    }
    let stale = sealed.unresolved_inputs();
    if stale.is_empty() { Ok(()) } else { Err(stale_source_refusal_text(&stale)) }
}

/// A matching generation directory does not prove that the selected seal was
/// built from this folder: identical output bytes can occur in two vaults.
pub fn refuse_foreign_inputs(
    sealed: &crate::build::manifest::SealedManifest,
    folder: &std::path::Path,
) -> Result<(), String> {
    if sealed.belongs_to(folder) { Ok(()) } else {
        Err("Nothing published — this generation belongs to another folder. Rebuild and retry.".into())
    }
}

/// "1 file is missing" or "3 files are missing".
fn files_are(count: usize, state: &str) -> String {
    if count == 1 { format!("1 file is {state}") } else { format!("{count} files are {state}") }
}

/// The refusal a user reads. Says what did not happen, not which subsystem said
/// no, and where each missing file is named: this text is the only place a
/// driver without a problems panel learns which line to fix.
pub(crate) fn refusal_text(missing: &[crate::build::types::ReferenceOccurrence]) -> String {
    let subject = files_are(missing.len(), "missing");
    let lines = removal_gate::capped_lines(missing, |m| {
        format!("`{}` line {} names `{}`.", m.source_path, m.source_span.line, m.reference)
    });
    format!(
        "Nothing published — {subject}:\n{lines}A published site can't show a broken file. \
         Fix these, then publish again."
    )
}

/// The refusal for links from published pages to drafts and empty pages.
/// Neither is published, so each of these would be a dead link on the live site.
pub(crate) fn drafts_linked_refusal_text(links: &[crate::build::types::DraftLinkOccurrence]) -> String {
    let empty = links.iter().filter(|l| l.empty).count();
    let (one, many, fix) = if empty == links.len() {
        ("an empty page", "empty pages", "An empty page is not published. Remove the link, or write the page")
    } else if empty == 0 {
        ("a draft", "drafts", "Drafts are not published. Remove the link, or take `draft: true` off the page")
    } else {
        ("a page that is not published", "pages that are not published",
         "Drafts and empty pages are not published. Remove the link, or take `draft: true` off the page or write it")
    };
    let head = if links.len() == 1 { format!("1 link goes to {one}") } else { format!("{} links go to {many}", links.len()) };
    let lines = removal_gate::capped_lines(links, |l| {
        let why = if l.empty { "has nothing in it yet" } else { "says `draft: true`" };
        format!("`{}` links to `{}`, and `{}` {why}.", l.source_path, l.reference, l.draft_source)
    });
    format!("Nothing published — {head}:\n{lines}{fix}, then publish again.")
}

/// The refusal for text a render showed as a placeholder because the file was
/// still being read. Reads as "wait": nothing is broken.
pub(crate) fn derivations_refusal_text(count: usize) -> String {
    let subject = files_are(count, "still being read");
    format!("Nothing published — {subject}. Publish again in a moment.")
}

/// The refusal for this build's own in-flight media — see the second rule on
/// [`refuse_publish`]. The reference is not broken, it is a moment early, so
/// this reads as "wait" rather than "fix" — the wording is the only thing
/// that tells the two refusals apart, and getting it backwards would send an
/// author hunting for a broken file that does not exist.
pub(crate) fn in_flight_refusal_text(count: usize) -> String {
    let subject = files_are(count, "still being prepared");
    format!(
        "Nothing published — {subject}. moss is still finishing a video in the background. \
         Publish again in a moment."
    )
}

/// The refusal for a promise whose source is still in the cloud: the bytes are
/// being downloaded, not encoded, and may never arrive, so the author decides
/// whether to wait, download in Finder, or remove the reference. Names at most
/// three files.
pub(crate) fn cloud_refusal_text(names: &[String]) -> String {
    const SHOWN: usize = 3;
    let mut list = names.iter().take(SHOWN).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > SHOWN {
        list.push_str(&format!(", and {} more", names.len() - SHOWN));
    }
    format!(
        "Not published yet: these files are still downloading from the cloud — {list}. \
         moss publishes as soon as they arrive. If they don't, download them in Finder or remove them from the page."
    )
}

/// The refusal for the third rule on [`refuse_publish`]: a structural source
/// this build carried forward rather than read. Names the sources rather than
/// only counting them — unlike the preflight report, there is no separate "list
/// what's wrong" call a driver makes first, so this message is the only place
/// an author learns which file.
pub(crate) fn stale_source_refusal_text(stale: &[String]) -> String {
    let subject = if stale.len() == 1 {
        format!("{} could not be read for this build", stale[0])
    } else {
        format!(
            "{} sources could not be read for this build: {}",
            stale.len(),
            stale.join(", ")
        )
    };
    format!("Nothing published — {subject}, so moss is still showing what it built last time. Publish again once it's readable.")
}

/// The refusal for a publish from a copy of the site that is behind the live
/// site, or `None` to go ahead.
///
/// The publish record is tracked by git and synced with the folder, so a copy
/// that has pulled the one that published last holds that publish's record
/// too. A live generation this folder's record does not name, which went live
/// after the record was written, came from a copy this folder has not caught
/// up with — and publishing from here would undo it.
///
/// Anything short of that evidence goes ahead: no live generation, no time for
/// it, the record's own generation, or a record time that does not parse.
pub(crate) fn stale_copy_refusal(
    record: &crate::build::manifest::change_set::PublishedSnapshot,
    live: &crate::seta::sites::LiveGeneration,
) -> Option<String> {
    if live.generation_id.as_deref()? == record.live_generation_id() {
        return None;
    }
    let deployed_at = live.deployed_at?;
    let live_at = chrono::DateTime::from_timestamp(deployed_at, 0)?;
    let recorded_at = chrono::DateTime::parse_from_rfc3339(&record.published_at).ok()?;
    (live_at > recorded_at).then(|| stale_copy_text(deployed_at))
}

/// Why a copy behind the live site is refused, from the time the live site
/// went live (Unix seconds): the dry run's own check and the server's
/// `stale_copy` answer say the same.
pub(crate) fn stale_copy_text(deployed_at: i64) -> String {
    let when = live_since(deployed_at, false);
    format!(
        "Nothing published — the live site was published from another copy of this folder on {when}, \
         after this folder last published. Deploying from here would undo that publish. \
         Bring this folder up to date with the copy that published (for example, git pull), \
         then deploy again — or pass --overwrite-newer to replace the live site anyway."
    )
}

/// When the live site went live (Unix seconds): in UTC for the terminal, in
/// this computer's zone for the app.
pub(crate) fn live_since(deployed_at: i64, local: bool) -> String {
    chrono::DateTime::from_timestamp(deployed_at, 0).map_or_else(
        || deployed_at.to_string(),
        |t| if local {
            t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string()
        } else {
            t.format("%Y-%m-%d %H:%M UTC").to_string()
        },
    )
}

/// [`stale_copy_refusal`] against this folder's record of its last publish
/// to `site_id`; `None` when there is no record.
pub(crate) fn stale_copy_against(
    folder: &std::path::Path,
    site_id: &str,
    live: &crate::seta::sites::LiveGeneration,
) -> Option<String> {
    stale_copy_refusal(&publish_record_for(folder, site_id)?, live)
}

pub fn publish_record_for(folder: &std::path::Path, site_id: &str) -> Option<crate::build::manifest::change_set::PublishedSnapshot> {
    crate::build::manifest::published_record::load_for(
        &crate::moss_paths::MossPaths::new(folder),
        Some(&crate::config::deployment::moss_slot(site_id)),
    )
}

#[cfg(test)]
mod build_end_tests {
    use crate::system::build_records::{records, BuildEnd};

    #[test]
    fn a_build_held_for_unread_sources_is_refused_by_name() {
        let folder = "/tmp/a-vault-held-for-sources";
        records().record_build_end(folder, u64::MAX, BuildEnd::SourcesUnread(vec!["about.md".into()]));
        let refusal = super::publish_refusal(folder).expect("refused");
        assert_eq!(refusal.kind, super::RefusalKind::UnresolvedInputs);
        assert!(refusal.text.contains("about.md"), "{}", refusal.text);
    }

    #[test]
    fn a_build_waiting_for_a_download_is_refused_as_waiting_not_as_failed() {
        let folder = "/tmp/a-vault-waiting-for-a-download";
        records().record_build_end(folder, u64::MAX, BuildEnd::Downloading);
        let refusal = super::publish_refusal(folder).expect("refused");
        assert_eq!(refusal.kind, super::RefusalKind::UnresolvedInputs);
        assert!(refusal.text.contains("still downloading"), "{}", refusal.text);
        assert!(!records().last_build_failed(folder), "a host must not rebuild into the same wait");
    }
}

#[cfg(test)]
mod stale_copy_tests {
    use super::stale_copy_refusal;
    use crate::build::manifest::change_set::PublishedSnapshot;
    use crate::seta::sites::LiveGeneration;

    /// This folder last published generation `ours` at 2026-09-20 09:12 UTC.
    /// Sealed with a draft, so the build's own id is another.
    fn record() -> PublishedSnapshot {
        PublishedSnapshot {
            generation_id: "ours-with-draft".to_string(),
            server_generation_id: Some("ours".to_string()),
            target: "moss:blog".to_string(),
            published_at: "2026-09-20T09:12:30.123456+00:00".to_string(),
            ..Default::default()
        }
    }

    fn live(generation_id: Option<&str>, deployed_at: Option<&str>) -> LiveGeneration {
        LiveGeneration {
            generation_id: generation_id.map(str::to_string),
            deployed_at: deployed_at.map(|t| {
                chrono::DateTime::parse_from_rfc3339(t).unwrap().timestamp()
            }),
        }
    }

    #[test]
    fn a_generation_published_elsewhere_after_this_folders_last_publish_is_refused() {
        let refusal = stale_copy_refusal(&record(), &live(Some("theirs"), Some("2026-09-24T14:03:00Z")))
            .expect("the live site is newer than anything this folder has seen");
        assert!(refusal.contains("2026-09-24 14:03 UTC"), "names when the live site was published: {refusal}");
        assert!(refusal.contains("git pull"), "names the fix: {refusal}");
        assert!(refusal.contains("--overwrite-newer"), "names the override: {refusal}");
    }

    #[test]
    fn the_generation_this_folder_published_goes_ahead() {
        assert_eq!(stale_copy_refusal(&record(), &live(Some("ours"), Some("2026-09-24T14:03:00Z"))), None);
    }

    #[test]
    fn a_foreign_generation_that_went_live_before_this_folders_publish_goes_ahead() {
        assert_eq!(stale_copy_refusal(&record(), &live(Some("theirs"), Some("2026-09-19T00:00:00Z"))), None);
    }

    #[test]
    fn a_site_with_no_live_generation_goes_ahead() {
        assert_eq!(stale_copy_refusal(&record(), &live(None, None)), None);
        assert_eq!(stale_copy_refusal(&record(), &LiveGeneration::default()), None);
    }

    #[test]
    fn a_live_generation_with_no_time_goes_ahead() {
        assert_eq!(stale_copy_refusal(&record(), &live(Some("theirs"), None)), None);
    }

    #[test]
    fn a_record_whose_time_does_not_parse_goes_ahead() {
        let record = PublishedSnapshot { published_at: "yesterday".to_string(), ..record() };
        assert_eq!(stale_copy_refusal(&record, &live(Some("theirs"), Some("2026-09-24T14:03:00Z"))), None);
    }
}

/// What every publish needs before it can start: the site it publishes to, and
/// the key it signs with.
///
/// `Ok(None)` is `NeedsSetup`, meaning one specific thing: the folder has no
/// environment set, so moss will not mint a site for it. A folder
/// that HAS one and no `site_id` yet is registered here rather than refused —
/// the first publish is a step of the route, not a route of its own, and
/// putting it here is what lets both drivers and both binaries reach it.
/// `requested_site_id` is `--site-id=<name>`; without it the name is derived
/// from the folder.
///
/// One owner for both [`prebuilt::run_prebuilt_deploy`] and
/// [`push::run_hosted_deploy`], so a gate added to a publish goes in exactly
/// one place rather than two call sites that can drift apart.
///
/// The base it returns is how both routes refuse a copy behind the live site,
/// unless `overwrite_newer` (`--overwrite-newer`) is set. Both callers are
/// `moss publish` routes; the app's own publish does not come through here, and
/// does not refuse yet, because a refusal in a window needs a designed way to
/// explain itself.
/// Whether moss may mint a site for a folder that has never published.
///
/// Registering is irreversible external state at seta — a site ID cannot be
/// un-minted — so it happens only when the environment was named DELIBERATELY.
/// `moss env <staging|production|local>` writes the top-level `environment` key
/// in `.moss/config.toml`; a folder without it reads as Production by default,
/// and defaulting into a real production site nobody asked for is not a default
/// anyone can undo.
///
/// `Err` is not `false`. An evicted `.moss/config.toml` fails to parse, and
/// answering that with "you never ran `moss env`" sends the author to fix a
/// thing that is not wrong. The read's own error carries what happened.
///
/// Pure and separate from [`resolve_publish_inputs`] so a test can assert it
/// without entering a function that, if the gate regressed, would go on to call
/// a real server. A test whose failure mode is the irreversible action is the
/// wrong shape however green it is.
fn hosting_serves_this_address(folder_str: &str) -> Result<(), String> {
    let Some(url) = crate::build::site_config::read_project_config(folder_str)?.site_address()? else {
        return Ok(());
    };
    if crate::build::site_meta::mount::Mount::of_site_url(&url).is_root() {
        return Ok(());
    }
    Err(format!(
        "[site] url in .moss/config.toml is \"{url}\", an address with a path; moss hosting serves a site at the root \
         of its address, so every link would miss. Take the path out of url, or publish with another host."
    ))
}

fn first_publish_is_permitted(folder_str: &str) -> Result<bool, String> {
    Ok(crate::build::site_config::get_environment_field(folder_str)?.is_some())
}

/// Where a folder signs in: its site's address once it has one, else the
/// hosting service it would register with.
pub(crate) fn sign_in_host(folder_str: &str, site_id: Option<&str>) -> String {
    let env = crate::build::site_config::resolve_environment(folder_str);
    match site_id {
        Some(id) => {
            let url = view_site_url(folder_str, id, env);
            url.split_once("://").map_or(url.clone(), |(_, host)| host.to_string())
        }
        None => env.host().to_string(),
    }
}

/// The folder's signing identity for a publish to `site_id`, or for a first
/// one. A folder that has a site, or was signed in, and has no usable key is
/// refused as not signed in, never given a key the hosting service has not
/// seen (see `IdentityService::ensure_signing_key`).
pub fn publish_identity(
    service: &mut crate::identity::service::IdentityService,
    folder: &std::path::Path,
    site_id: Option<&str>,
) -> Result<crate::identity::Identity, PublishError> {
    let not_signed_in = || PublishError::NotSignedIn { host: sign_in_host(&folder.to_string_lossy(), site_id) };
    if site_id.is_some() && !crate::identity::Identity::exists(folder) {
        return Err(not_signed_in());
    }
    service.ensure_signing_key().map_err(|e| match e {
        crate::identity::keypair::IdentityError::PrivateKeyNotFound => not_signed_in(),
        e => e.to_string().into(),
    })?;
    Ok(service.get_or_create().map_err(|e| e.to_string())?.clone())
}

pub async fn resolve_publish_inputs(
    folder: &std::path::Path,
    requested_site_id: Option<&str>,
    overwrite_newer: bool,
    sink: &std::sync::Arc<dyn progress::DeploySink>,
) -> Result<Option<PublishInputs>, PublishError> {
    let _phase = crate::build::phase::PhaseTrace::start("resolve_inputs");
    let folder_str = folder.to_string_lossy().to_string();
    // NOT `unwrap_or_default()`: this read is what decides whether to register,
    // and a default has `site_id: None` — "this folder never published". A
    // registered folder whose config or state is evicted would pass the gate and
    // mint a SECOND site. Missing files are `Ok(Default)`, so a genuine first
    // publish is unaffected.
    let config = crate::build::site_config::get_domain_config(&folder_str)?;
    hosting_serves_this_address(&folder_str)?;

    // Every pure refusal first, so nothing below is paid for by a publish that
    // was never going to happen. A name the server would reject is knowable at
    // t=0, and saying so after a 15-second materialize wait and a freshly
    // minted key is the ordering this function exists to avoid — which is why
    // the DERIVED name is checked here too, not only the one a flag supplied.
    refuse_another_site(config.site_id.as_deref(), requested_site_id)?;
    let requested = match &config.site_id {
        Some(_) => None,
        None => {
            if !first_publish_is_permitted(&folder_str)? {
                return Ok(None);
            }
            let chosen = first_publish_site_id(folder, requested_site_id);
            validate_site_id(&chosen)?;
            Some(chosen)
        }
    };

    // Before anything expensive, and before the key is read: asking the cloud
    // for a file is usually what makes it arrive.
    //
    // Ahead of the registration below, not after it, and the difference is a
    // reachable bug rather than tidiness. A refused publish leaves an identity
    // behind (see the note under it), so a folder can hold a key and no
    // `site_id`; reading that key on the retry with no materialize wait is the
    // raw `Resource deadlock avoided` the identity-file bug was closed for.
    preflight_publish_inputs(folder).await?;

    // A first publish mints the folder's key here, before the build, so a
    // `moss publish` refused later (a broken file, say) still leaves
    // `.moss/identity/` in a first-time vault: failing after a multi-minute
    // build to say something knowable at t=0 is the worse trade.
    let mut service = crate::identity::service::IdentityService::new(folder);
    let identity = publish_identity(&mut service, folder, config.site_id.as_deref())?;

    let site_id = match (config.site_id, requested) {
        (Some(id), _) => id,
        (None, Some(chosen)) => {
            // The only step in here that can take seconds AND is not the
            // caller's own stage. Without it a first publish shows nothing
            // between the command and the build — the prebuilt route used to
            // say this from its own registrar, and losing the line with the
            // registrar would have been a silent regression.
            sink.stage(
                progress::DeployStage::Preparing,
                0,
                0,
                &crate::infra::app_advisory::t("registering_site"),
            );
            register_moss_host_site(folder, &chosen, &identity).await?
        }
        // Unreachable by construction: `requested` is `Some` on exactly the
        // branch where `site_id` was `None` and the gate let it through.
        (None, None) => return Ok(None),
    };

    let base = if overwrite_newer { None } else { publish_record_for(folder, &site_id) };
    Ok(Some(PublishInputs { site_id, identity, base }))
}

/// What a `moss publish` route to moss hosting publishes as.
#[derive(Debug)]
pub struct PublishInputs {
    pub site_id: String,
    pub identity: crate::identity::Identity,
    /// This folder's record of its last publish, which the server refuses the
    /// deploy against when another copy published since; `None` with
    /// `--overwrite-newer` or before a first publish.
    pub base: Option<crate::build::manifest::change_set::PublishedSnapshot>,
}

#[cfg(test)]
mod registration_gate_tests {
    use super::first_publish_is_permitted;

    /// The gate on the only irreversible thing a publish does.
    #[test]
    fn only_a_top_level_environment_key_permits_a_first_publish() {
        let dir = tempfile::tempdir().expect("tempdir");
        let moss = dir.path().join(".moss");
        std::fs::create_dir_all(&moss).expect("mkdir .moss");
        let folder = dir.path().to_string_lossy().to_string();
        let permitted = |body: &str| {
            std::fs::write(moss.join("config.toml"), body).expect("write");
            first_publish_is_permitted(&folder).expect("a parsable config.toml")
        };

        assert!(
            !first_publish_is_permitted(&folder).expect("a missing file is not an error"),
            "a folder with no config.toml at all must not be registrable"
        );
        assert!(
            !permitted("[site]\nenvironment = \"staging\"\n"),
            "the key is TOP-LEVEL; `moss env` does not write it under `[site]`, and reading \
             one there would let a folder that never ran it mint a production site"
        );
        assert!(permitted("environment = \"staging\"\n"), "`moss env` writes exactly this");
    }

    /// A name the server would refuse is knowable with no server. The folder
    /// name is the default site ID, so a folder called `www` is a real case —
    /// and before the check moved up front, it was answered only after a
    /// materialize wait and a freshly minted signing key.
    #[tokio::test]
    async fn a_reserved_folder_name_is_refused_before_anything_expensive() {
        let base = tempfile::tempdir().expect("tempdir");
        let vault = base.path().join("www");
        std::fs::create_dir_all(vault.join(".moss")).expect("mkdir");
        std::fs::write(vault.join(".moss").join("config.toml"), "environment = \"staging\"\n")
            .expect("write");

        let sink = super::progress::silent();
        let err = super::resolve_publish_inputs(&vault, None, false, &sink)
            .await
            .expect_err("a reserved name must refuse");
        assert!(err.to_string().contains("reserved"), "{err}");
        assert!(
            !vault.join(".moss").join("identity").exists(),
            "the refusal must land before a signing key is minted"
        );
    }
}

/// Reserved site IDs that conflict with existing subdomains/services.
/// Must match the server's RESERVED_SITE_IDS in seta/src/db/client.ts.
const RESERVED_SITE_IDS: &[&str] = &[
    "api", "staging", "www", "moss", "mail", "ftp", "admin", "static",
];

/// Validate a site_id: lowercase alphanumeric + hyphens, 3-63 chars, no
/// leading/trailing hyphens, not a reserved word.
pub fn validate_site_id(site_id: &str) -> Result<(), String> {
    if site_id.len() < 3 || site_id.len() > 63 {
        return Err("Site ID must be 3-63 characters".to_string());
    }
    if !site_id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err("Site ID must contain only lowercase letters, digits, and hyphens".to_string());
    }
    if site_id.starts_with('-') || site_id.ends_with('-') {
        return Err("Site ID must not start or end with a hyphen".to_string());
    }
    if RESERVED_SITE_IDS.contains(&site_id) {
        return Err(format!("\"{}\" is a reserved name", site_id));
    }
    Ok(())
}

/// A `--site-id` naming another site than the one this folder publishes is
/// refused: the folder's own site would be published in its place.
pub(crate) fn refuse_another_site(bound: Option<&str>, requested: Option<&str>) -> Result<(), String> {
    match (bound, requested) {
        (Some(bound), Some(other)) if bound != other => Err(format!(
            "This folder publishes the site \"{bound}\", and --site-id names \"{other}\". Leave out --site-id to publish \"{bound}\"."
        )),
        _ => Ok(()),
    }
}

/// The site a folder with no `site_id` registers on its first publish:
/// `--site-id`, else the one derived from the folder's name.
pub(crate) fn first_publish_site_id(folder: &std::path::Path, requested: Option<&str>) -> String {
    requested.map(str::to_string).unwrap_or_else(|| derive_site_id_from_root(&crate::vault::paths::VaultRoot::resolve(folder)))
}

/// Derive a valid moss-host site ID from a resolved vault root.
///
/// Lowercases the root NAME, replaces every character that is not `[a-z0-9]` with
/// `-`, collapses consecutive `-`, and trims leading/trailing `-`. If the result is
/// shorter than 3 characters the string is prefixed with `"site-"` to guarantee it
/// passes [`validate_site_id`].
///
/// A site ID is irreversible external state at seta, so the name must be the ONE
/// resolved name. The previous `components().filter_map(Normal).last()` walk was a
/// seventh basename algorithm and answered `/Sites/blog/..` with "blog" — the folder
/// the user asked to leave. For a plain absolute path `components().last()` and
/// `file_name()` agree, so every site ID minted to date is preserved.
pub fn derive_site_id_from_root(root: &crate::vault::paths::VaultRoot) -> String {
    let base = root.name();

    // Lowercase and replace non-alnum chars with hyphens.
    let lower: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                c
            } else if c.is_ascii_uppercase() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();

    // Collapse consecutive hyphens into one.
    let mut collapsed = String::new();
    let mut prev_hyphen = false;
    for c in lower.chars() {
        if c == '-' {
            if !prev_hyphen {
                collapsed.push(c);
            }
            prev_hyphen = true;
        } else {
            collapsed.push(c);
            prev_hyphen = false;
        }
    }

    // Trim leading/trailing hyphens.
    let trimmed = collapsed.trim_matches('-').to_string();

    // Ensure minimum length (validate_site_id requires >= 3 chars).
    let result = if trimmed.len() < 3 {
        format!("site-{}", if trimmed.is_empty() { "pub".to_string() } else { trimmed })
    } else {
        trimmed
    };

    // Ensure maximum length (validate_site_id requires <= 63 chars).
    if result.len() > 63 {
        result.get(..63).unwrap_or(&result).trim_matches('-').to_string()
    } else {
        result
    }
}

#[cfg(test)]
mod validate_site_id_tests {
    use super::validate_site_id;

    #[test]
    fn accepts_lowercase_alnum_and_inner_hyphens() {
        for id in ["her-blog", "my-site-123", "abc"] {
            assert!(validate_site_id(id).is_ok(), "{id} should be valid");
        }
    }

    #[test]
    fn refuses_what_the_server_would_refuse() {
        // Length, character set, hyphen placement, and the reserved list.
        // The client-side check exists to say no BEFORE a round trip, not
        // instead of one — seta refuses the same names in `db/client.ts`,
        // and the constant this reads carries that pointer.
        for id in [
            "ab", "", "Her-Blog", "my site", "my_site", "my.site", "-my-site", "my-site-", "www",
        ] {
            assert!(validate_site_id(id).is_err(), "{id:?} should be refused");
        }
    }
}

#[cfg(test)]
mod derive_site_id_tests {
    use super::{derive_site_id_from_root, validate_site_id};
    use crate::vault::paths::VaultRoot;

    fn id_for(path: &str) -> String {
        let id = derive_site_id_from_root(&VaultRoot::resolve(path));
        validate_site_id(&id).unwrap_or_else(|e| panic!("derived {id:?} is not a valid site id: {e}"));
        id
    }

    /// A site ID is IRREVERSIBLE external state at seta — once minted it names
    /// the user's site forever. The old walk (`components().filter_map(Normal)
    /// .last()`) answers `/Sites/blog/..` with "blog": the folder the user
    /// asked to LEAVE. Only the filesystem knows the real answer, which is why
    /// the resolver canonicalizes for `..` and this function starts from the
    /// resolved name.
    #[test]
    fn a_parent_dir_argument_names_the_parent() {
        let base = std::env::temp_dir().join(format!("moss_siteid_{}", uuid::Uuid::new_v4()));
        let site = base.join("Sites").join("blog");
        std::fs::create_dir_all(&site).unwrap();

        let root = VaultRoot::resolve_in(std::path::Path::new(".."), &site);
        let id = derive_site_id_from_root(&root);
        assert_eq!(id, "sites", "`..` must name the parent, not `blog` and not `site-pub`");
        assert!(validate_site_id(&id).is_ok());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn folder_names_are_lowercased_hyphenated_and_padded() {
        assert_eq!(id_for("/Users/alice/My Blog"), "my-blog");
        assert_eq!(id_for("/projects/Stage2 Verify!"), "stage2-verify");
        assert_eq!(id_for("/tmp/--Foo--"), "foo");
        assert_eq!(id_for("/tmp/ab"), "site-ab", "under 3 chars is padded, not rejected");
        assert_eq!(id_for("/Users/bob/my-site-123"), "my-site-123", "already valid passes through");
    }
}

/// Register a new site with moss hosting and write the returned id into
/// `.moss/state.toml`. Returns the confirmed id, which the server may differ
/// from the requested one.
///
/// Registering signs the folder in and chooses no host: the publish that lands
/// on moss does that, by its record.
///
/// Needs no `tauri::AppHandle`, so a first publish needs no window and the
/// deploy route model has two variants rather than three.
pub async fn register_moss_host_site(
    folder: &std::path::Path,
    site_id: &str,
    identity: &crate::identity::Identity,
) -> Result<String, PublishError> {
    validate_site_id(site_id)?;
    let folder_str = folder.to_string_lossy().to_string();

    // The signing identity is the caller's, because both callers already hold
    // one: a publish resolves it through the cloud-aware door in
    // `resolve_publish_inputs`, and the app command through `AppState`. Reading
    // it a second time here would be the second read that made the first one's
    // materialize wait pointless.
    let env = crate::build::site_config::resolve_environment(&folder_str);
    let client = crate::seta::client::MossSetaClient::for_environment(identity, &env);
    let result = match client.register_site(site_id).await {
        Ok(r) => r,
        // The service counts sites before it looks at the name, so an account
        // at its limit is refused its own site too.
        Err(crate::seta::client::SetaError::SiteLimitReached { .. }) if client.owns_site(site_id).await => {
            crate::seta::sites::RegisterSiteResponse { site_id: site_id.to_string(), url: None }
        }
        Err(crate::seta::client::SetaError::SiteLimitReached { limit, contact }) => {
            profile::refusal("site_limit");
            return Err(site_limit_message(limit, contact.as_deref()).into());
        }
        Err(e) => return Err(register_failure(folder, site_id, e)),
    };

    // Refuses a `state.toml` it cannot parse (an evicted iCloud file, most
    // often) rather than replacing what the folder had recorded.
    crate::vault::deployment_state::record_site_id(&folder_str, &result.site_id)?;

    Ok(result.site_id)
}

/// Sort seta's registration refusals into the ones a person can act on.
fn register_failure(folder: &std::path::Path, site_id: &str, e: crate::seta::client::SetaError) -> PublishError {
    let folder_str = folder.to_string_lossy();
    // Seta checks the key's email before its ACLs, so this is the typical
    // first publish of a new folder.
    if matches!(&e, crate::seta::client::SetaError::Api { status, message } if crate::seta::client::asks_to_verify_email(*status, message)) {
        profile::seta_error(&e);
        return PublishError::NotSignedIn { host: sign_in_host(&folder_str, None) };
    }
    let msg = e.to_string();
    if msg.contains("already taken") || msg.contains("must be fresh") {
        profile::seta_error(&e);
        let env = crate::build::site_config::resolve_environment(&folder_str);
        return PublishError::NameTaken { address: format!("{site_id}{}", env.site_suffix()) };
    }
    match profile::profiled_refusal(e) {
        PublishError::Other(text) => format!("Could not register the site: {text}").into(),
        refusal => refusal,
    }
}

/// The "your plan's site quota is used up" message. The contact address is
/// whatever the server sent; with none, the message ends after the first sentence.
/// A limit of 0 is the server's off switch: hosting is taking no new sites, so
/// the message says that instead of quoting a quota of zero.
pub fn site_limit_message(limit: u32, contact: Option<&str>) -> String {
    use crate::infra::app_advisory::fmt;
    let (first, follow_up) = match limit {
        0 => (fmt("site_limit_closed", &[]), "site_limit_closed_contact"),
        1 => (fmt("site_limit_one", &[]), "site_limit_contact"),
        n => (fmt("site_limit_many", &[("limit", &n.to_string())]), "site_limit_contact"),
    };
    contact.map_or(first.clone(), |c| format!("{first} {}", fmt(follow_up, &[("contact", c)])))
}

#[cfg(test)]
#[path = "deploy/site_limit_message_tests.rs"]
mod site_limit_message_tests;

#[cfg(test)]
#[path = "deploy/publish_preflight_gate_tests.rs"]
mod publish_preflight_gate_tests;

#[cfg(test)]
#[path = "deploy/promised_dead_links_gate_tests.rs"]
mod promised_dead_links_gate_tests;

#[cfg(test)]

#[cfg(test)]
#[path = "deploy/removal_gate_tests.rs"]
mod removal_gate_tests;
