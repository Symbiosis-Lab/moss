//! Deployment state vocabulary — the typed shape of `.moss/state.toml`'s
//! `[deployment]` table.
//!
//! `DomainDeploymentConfig` and `DnsTarget`/`DnsRecord` are deployment-state
//! vocabulary (plugins *produce* DNS targets, the deployment record *stores*
//! them). The build tree threads a `DomainDeploymentConfig` value through slot
//! resolution and feature sync, so the type must be reachable from
//! `moss-build`. Reading and writing `state.toml` stays app-side: the
//! vocabulary lives here, file access does not.

use super::environment::HostingEnvironment;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A single DNS record provided by deploy plugins
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[derive(specta::Type)]
pub struct DnsRecord {
    /// Record type: "A", "AAAA", "CNAME", "TXT", etc.
    pub record_type: String,
    /// Record name, relative to the connected domain: "@" for the domain itself, "www", etc.
    pub name: String,
    /// Record value: IP address or hostname
    pub value: String,
    /// Optional TTL in seconds
    #[serde(default)]
    pub ttl: Option<u32>,
}

/// DNS configuration provided by deploy plugins
///
/// Plugins are responsible for generating the appropriate DNS records
/// for their platform, for a whole domain. [`records_for`] writes them for a name inside one.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[derive(specta::Type)]
pub struct DnsTarget {
    /// List of DNS records to configure
    pub records: Vec<DnsRecord>,
}

/// A deployer's records, written for `host` inside `zone`.
///
/// A deployer lists them for a whole domain. For a name inside a zone its `@`
/// rows would point the person's own root at the host, so the `www` CNAME's
/// target, which is where the host wants any name that isn't a root, becomes
/// the one record for the name. Names come out relative to the zone, as a DNS
/// provider's form wants them.
pub fn records_for(records: &[DnsRecord], host: &str, zone: &str) -> Vec<DnsRecord> {
    let label = match host.strip_suffix(zone).and_then(|l| l.strip_suffix('.')) {
        None | Some("www") => return records.to_vec(),
        Some(label) => label,
    };
    let alias = records.iter().find(|r| {
        let target = r.value.trim_end_matches('.');
        r.name.eq_ignore_ascii_case("www")
            && r.record_type.eq_ignore_ascii_case("CNAME")
            && target != "@"
            && !target.eq_ignore_ascii_case(zone)
    });
    let named = |r: &DnsRecord, name: String| DnsRecord { name, ..r.clone() };
    alias
        .map(|r| named(r, label.to_string()))
        .into_iter()
        .chain(records.iter().filter_map(|r| match r.name.as_str() {
            n if n.eq_ignore_ascii_case("www") => None,
            "@" if alias.is_some() => None,
            "@" => Some(named(r, label.to_string())),
            n => Some(named(r, format!("{n}.{label}"))),
        }))
        .collect()
}

/// What one address IS, which decides how moss offers it.
///
/// Closed for the kinds moss knows, open at the wire: a plugin from a newer
/// registry than this moss can name a kind we have never heard of, and that
/// must degrade to a plain labelled row rather than failing the whole deploy
/// result to deserialize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[derive(specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum AddressKind {
    /// A content identifier — immutable, names this exact publish.
    Cid,
    /// A mutable name that points at the latest publish.
    Ipns,
    /// An HTTP door onto content that is not natively HTTP.
    Gateway,
    /// A hostname the reader can type.
    Domain,
    /// A kind this moss does not know. Rendered as label + value, and
    /// persisted as `"other"` — the original word is not kept, because moss
    /// has nothing it could do with it.
    #[serde(other)]
    Other,
}

/// One way to reach the published site.
///
/// A publish produces several: the CID that names these exact bytes, the IPNS
/// name that will name the next ones too, the gateway URL that makes either
/// reachable from a browser. They are FACTS ABOUT THE SITE, not news about the
/// publish — which is why they live in the deployment record and render
/// standing in the deploy tab, instead of evaporating with the toast that
/// first announced them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[derive(specta::Type)]
pub struct DeployAddress {
    pub kind: AddressKind,
    /// Human label, the plugin's own words ("IPFS CID", "Gateway").
    pub label: String,
    /// Openable in a browser. Present for `gateway`/`domain`, usually absent
    /// for a bare `cid`.
    #[serde(default)]
    pub url: Option<String>,
    /// The literal string to copy — beside `url`, or on its own.
    #[serde(default)]
    pub value: Option<String>,
    /// One line of context the plugin wants shown beside it.
    #[serde(default)]
    pub note: Option<String>,
}

/// One timestamped snapshot of what was OBSERVED about this site's domain —
/// the server's custom-domain rows, and what the DNS-verification flow last
/// concluded. Lives at `[deployment.observed]` in state.toml, written as a
/// unit and deletable at any time with no loss: it drives UI confidence only,
/// never build output (the build's address comes from the authored
/// `[site].url` in config.toml).
///
/// This replaces four fields (`dns_configured`, `dns_configured_at`,
/// `dns_target`, and the per-target copy of `dns_target`) that were written
/// at different moments by different code paths and could disagree —
/// `dns_configured: true` beside a `dns_target` from a different domain was
/// representable. One record, one `checked_at`, cleared whole when the
/// domain changes.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct DomainObservation {
    /// When any part of this snapshot was last refreshed (ISO 8601).
    pub checked_at: String,
    /// The custom-domain rows seta holds for this site, as last fetched.
    /// Stored as the DURABLE trace of what the server said: the reconcile's
    /// log line and hook-summary note are transient, so this is what a later
    /// UI-confidence surface (or a human reading state.toml) has to go on
    /// when local and server disagree. Empty means "never fetched" as well
    /// as "none" — absence of the whole record already reads as unknown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub server_domains: Vec<String>,
    /// The settled-connect verdict: the last check found every expected
    /// record serving AND the site answering over HTTPS. Written by the
    /// DNS-verification flow and by `probe_domain` when a reading settles —
    /// one field with the strict meaning, so the domain pill can seed a
    /// resting state from it on the next launch instead of replaying setup.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dns_configured: bool,
    /// seta's last word on this domain's CDN hostname (`active`,
    /// `pending_dcv`, …), as `get_domain_cdn` reported it. Stored raw; the
    /// frontend state machine owns turning it into a pill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cdn_status: Option<String>,
    /// The records the domain should carry, as the deploy target reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dns_target: Option<DnsTarget>,
}

/// The flat per-project view of deployment state that every caller reads — NOT
/// the persisted shape. `get_domain_config` composes it from
/// [`DeploymentState`] (project-scoped fields + the ACTIVE target's
/// [`DeploymentRecord`]). Writers change single fields through
/// `vault::deployment_state`, never this view.
///
/// `deploy_method` is DERIVED on read, never stored: see
/// [`DeploymentState::deploy_method`]. `domain` and the
/// `dns_*` fields follow the same pattern: `domain` is
/// the host of the address authored in config.toml (`[site].url`), the `dns_*` trio derives from
/// [`DomainObservation`], and all four are dropped at write time — an
/// authored fact must not live in a file moss rewrites wholesale, and a
/// stored copy of either drifts from its source.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[derive(specta::Type)]
pub struct DomainDeploymentConfig {
    /// Custom domain for this project: the host of the address authored as
    /// `[site].url` in config.toml, filled at read time.
    pub domain: Option<String>,
    /// Whether DNS has been configured for this domain — derived from
    /// [`DomainObservation::dns_configured`] at read time.
    #[serde(default)]
    pub dns_configured: bool,
    /// When the observation was last refreshed (ISO 8601) — derived from
    /// [`DomainObservation::checked_at`] at read time.
    pub dns_configured_at: Option<String>,
    /// seta's last-seen CDN status for the domain — derived from
    /// [`DomainObservation::cdn_status`] at read time, dropped at write.
    /// With `dns_configured`, what lets the pill seed a resting state.
    #[serde(default)]
    pub cdn_status: Option<String>,
    /// The deploy method in effect NOW — derived by [`DeploymentState::deploy_method`]
    /// at read time, dropped at write time. Kept on the flat view so the
    /// ~50 existing read sites (Rust and frontend, over IPC) keep one field
    /// to consult; state.toml no longer carries a copy that could drift from
    /// a hand-edited `[hooks] deploy`.
    pub deploy_method: Option<String>,
    /// URL of the last deployment
    pub last_deployment_url: Option<String>,
    /// Where the active target said the site lives, as of its last publish:
    /// a plugin deployment's own address (e.g. an OnionPress
    /// `http://<addr>.onion`), or the address moss hosting serves the site at
    /// (`https://<site_id><suffix>`, never a custom domain). Written by
    /// `record_publish`, which clears it when the publish reports none.
    /// `resolve_site_url` consults it AFTER the authored address (a custom
    /// domain still wins → an onion becomes an Onion-Location alternate) and
    /// BEFORE `site_id`, so a build bakes the address the site answers on
    /// without asking a server. Read it through [`Self::site_url_in`]: moss
    /// hosting's address holds only in the environment that gave it.
    #[serde(default)]
    pub site_url: Option<String>,
    /// The OnionPress name claimed for this project (e.g. "her-blog", without
    /// the `.onion` suffix), if the user chose to claim one. `None` when the
    /// user skipped naming — the site still publishes at
    /// its raw onion address (`site_url`), just without a friendly name.
    /// Set by `set_onion_name` at claim time; nothing clears it on skip, since
    /// skip never sets it in the first place. Additive + serde-default so
    /// pre-existing `state.toml` files still deserialize.
    #[serde(default)]
    pub onion_name: Option<String>,
    /// Timestamp of the last deployment (ISO 8601)
    pub last_deployment_at: Option<String>,
    /// DNS target information for custom domain configuration — derived from
    /// [`DomainObservation::dns_target`] at read time.
    pub dns_target: Option<DnsTarget>,
    /// Plugin-provided deployment metadata (e.g., repo_url, platform-specific info)
    #[serde(default)]
    pub metadata: Option<HashMap<String, String>>,
    /// mosspub.com site identifier (e.g., "her-blog" → her-blog.mosspub.com)
    #[serde(default)]
    pub site_id: Option<String>,
    /// Optional path to a pre-built static site directory (relative to the
    /// project folder, or absolute). When set, `moss publish` skips its own
    /// build pipeline and uploads this directory as-is. Use for projects
    /// built by an external SSG (Quire, Hugo, Jekyll, Astro, etc.).
    #[serde(default)]
    pub prebuilt_output: Option<String>,
    /// The sealed build of the last successful publish, by the name of its
    /// folder here. A host's own id for that publish can differ (a draft is
    /// sealed and not sent) and is on the publish record
    /// (`PublishedSnapshot::live_generation_id`).
    #[serde(default)]
    pub last_deployed_generation_id: Option<String>,
    /// The last OnionPress generation moss VERIFIED live over Tor (the
    /// plugin's `moss-<unix_seconds>` id from `metadata.generation` — NOT the
    /// seal id above, which is `None` on sealless publishes). Written by
    /// `stack_serving` at the moment of the live verdict, never at commit.
    /// A deployment whose `metadata.generation` differs from this is still
    /// pending verification and resumes on folder open; the pending state is
    /// derived from that comparison, never stored. On moss hosting it is the
    /// host's id of the publish last found live, and settles the pages that
    /// publish's record owed a check (`deploy::public_pages`).
    #[serde(default)]
    pub last_verified_generation: Option<String>,
    /// Every way to reach the site, from the active target's last publish.
    /// See [`DeployAddress`].
    #[serde(default)]
    pub addresses: Vec<DeployAddress>,
}

impl DomainDeploymentConfig {
    /// The folder's site id on moss's service, when it has one. Subscribing,
    /// the visit counter and forms follow it to whichever host publishes the site.
    pub fn seta_site_id(&self) -> Option<&str> {
        self.site_id.as_deref().filter(|id| !id.trim().is_empty())
    }

    /// The moss host serves this site. A site id alone says only that the
    /// folder is signed in.
    pub fn served_by_moss(&self) -> bool {
        self.seta_site_id().is_some() && self.deploy_method.as_deref() == Some(MOSS_TARGET_ID)
    }

    /// Where a publish of this project ships now: moss while no host is chosen,
    /// as `moss publish` does, and `None` with no site id to name it by.
    /// [`Self::deploy_method`] says whether one is chosen. Delegates to
    /// [`slot_for`] — the one identity function — so the read side, both
    /// record-writing publish paths, and the
    /// `DeploymentState::targets` key all agree byte for byte. A miss there
    /// means `published_record::load_for` (in the build tree's manifest
    /// module) degrades the change set to unclassified.
    pub fn publish_target(&self) -> Option<String> {
        slot_for(self.deploy_method.as_deref().unwrap_or(MOSS_TARGET_ID), self.site_id.as_deref())
    }

    /// `site_url` as a build for `env` may use it: a plugin's own address
    /// always, moss hosting's only while it is this site's address in `env`.
    /// A folder published to one environment and built for another would
    /// otherwise bake the first one's address into every page.
    pub fn site_url_in(&self, env: &HostingEnvironment) -> Option<&str> {
        let url = self.site_url.as_deref()?;
        let usable = self.deploy_method.as_deref().is_some_and(|m| m != MOSS_TARGET_ID)
            || self.site_id.as_deref().is_some_and(|id| env.serves(id, url));
        usable.then_some(url)
    }

    /// The bare `.onion` host persisted in `site_url` (`http://<addr>.onion`
    /// → `<addr>.onion`), or `None` when `site_url` is absent or not an onion
    /// URL — a seta-hosted `site_url` must never masquerade as an onion
    /// address. This crate owns the `site_url` format (see the field doc), so
    /// the parse lives here rather than at each consumer.
    pub fn onion_host(&self) -> Option<String> {
        let raw = self.site_url.as_deref()?.trim();
        let host = raw.trim_start_matches("http://").trim_start_matches("https://").split('/').next()?;
        (host.ends_with(".onion") && host.len() > ".onion".len()).then(|| host.to_string())
    }
}

/// The stable id for moss's own hosting, as it appears in a deploy method,
/// a target id, and `[hooks] deploy`. It is written into config.toml and read
/// back, so renaming it would strand every site already pointing at it.
pub const MOSS_TARGET_ID: &str = "moss";

/// Your own server, which moss publishes to itself over SSH rather than
/// through a deploy plugin. Reserved now so no plugin can take the name;
/// this version of moss cannot publish there yet.
pub const SERVER_TARGET_ID: &str = "server";

/// Every target moss publishes to itself, read by the publish route and the
/// plugin loader, so a new built-in target is added here once. A plugin may
/// not take any of these names.
pub const BUILT_IN_TARGET_IDS: &[&str] = &[MOSS_TARGET_ID, SERVER_TARGET_ID];

/// Whether `id` names one of [`BUILT_IN_TARGET_IDS`].
pub fn is_built_in_target(id: &str) -> bool {
    BUILT_IN_TARGET_IDS.contains(&id)
}

/// Whether `id` names a built-in target moss writes files into itself:
/// every built-in but its own hosting, which has its own publish route.
pub fn is_direct_target(id: &str) -> bool {
    id != MOSS_TARGET_ID && is_built_in_target(id)
}

/// The slot naming one publish target: `moss:<site_id>` for moss hosting,
/// the bare method for a plugin target. This is the ONE identity function —
/// the state map key, the publish-record filename, and `publish_target()`
/// all derive from it, and nothing may compose a target from `site_url`
/// (a content-addressed target like IPFS changes its URL on every deploy,
/// so URL-as-identity orphans the record it just wrote).
///
/// The surviving `match` arm encodes a real distinction: moss hosting
/// multiplexes sites per folder (`moss publish --site-id=<name>` can register
/// a second site over the folder's lifetime), so the id half is load-bearing
/// there and half a target is no target. A plugin target does not multiplex;
/// if one ever needs to, it supplies its own durable id — nothing today does.
pub fn slot_for(method: &str, site_id: Option<&str>) -> Option<String> {
    match method {
        MOSS_TARGET_ID => site_id.map(moss_slot),
        _ => Some(method.to_string()),
    }
}

/// [`slot_for`] a site on moss hosting.
pub fn moss_slot(site_id: &str) -> String {
    format!("{MOSS_TARGET_ID}:{site_id}")
}

/// The method a slot names — `slot_for` read backwards, and it lives here so
/// the two cannot drift. Only the moss arm appends an id, so only a slot that
/// starts `moss:` is split; a plugin name is passed through whole, because
/// `[hooks] deploy` is user-authored and `deploy = "my:deployer"` would
/// otherwise be filed under a target called `my`.
pub fn target_for_slot(slot: &str) -> &str {
    match slot.split_once(':') {
        Some(("moss", _)) => "moss",
        _ => slot,
    }
}

/// What moss knows about ONE publish target — everything a successful deploy
/// to that target writes. Lives at `[deployment.targets.<slot>]` in
/// state.toml, keyed by [`slot_for`], so publishing to target B structurally
/// cannot overwrite target A's record. Field meanings are documented on
/// [`DomainDeploymentConfig`], whose per-target half this is.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct DeploymentRecord {
    #[serde(default)]
    pub site_url: Option<String>,
    #[serde(default)]
    pub last_deployment_url: Option<String>,
    #[serde(default)]
    pub last_deployment_at: Option<String>,
    /// Legacy (read-only): DNS targets describe the DOMAIN, which is
    /// project-scoped — storing one per publish target was the modeling
    /// error this field's retirement fixes. Lifted into
    /// `[deployment.observed]` by [`DeploymentState::migrate_legacy`];
    /// `skip_serializing` retires it from disk on the next save.
    #[serde(default, skip_serializing)]
    pub dns_target: Option<DnsTarget>,
    #[serde(default)]
    pub metadata: Option<HashMap<String, String>>,
    #[serde(default)]
    pub last_deployed_generation_id: Option<String>,
    #[serde(default)]
    pub last_verified_generation: Option<String>,
    /// Every way to reach the site this target published, as the plugin
    /// reported them. Replaced wholesale by each publish: an address list is
    /// a snapshot of one deploy, never an accumulation across deploys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub addresses: Vec<DeployAddress>,
}

impl DeploymentRecord {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a publish to this target ever landed. A first one that was
    /// stopped can leave the address the host answered with, and nothing else.
    fn landed(&self) -> bool {
        self.last_deployment_url.is_some() || self.last_deployed_generation_id.is_some()
    }
}

/// The persisted shape of `.moss/state.toml [deployment]`: project-scoped
/// fields once, plus one [`DeploymentRecord`] per target ever published.
/// Only `get_domain_config` and the writers in `vault::deployment_state` touch this —
/// every other caller works on the flat [`DomainDeploymentConfig`] view.
///
/// The legacy flat fields at the bottom are the pre-targets schema
/// (one shared record that every target overwrote). They are read so
/// [`Self::migrate_legacy`] can lift them into `targets[<slot>]`, and
/// `skip_serializing` means the next save drops them from disk.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct DeploymentState {
    /// Legacy (read-only): the domain is authored intent and lives in
    /// config.toml (`[site].url`) — state.toml is a file
    /// moss rewrites wholesale, and an authored fact must not live there
    /// (a site whose copy is absent locally while the server has the real
    /// domain bakes a mosspub canonical). Read
    /// so the project-open migration can adopt it into config.toml;
    /// `skip_serializing` retires it from disk on the next save.
    #[serde(default, skip_serializing)]
    pub domain: Option<String>,
    /// Legacy (read-only): lifted into [`Self::observed`] by
    /// [`Self::migrate_legacy`], retired from disk on the next save.
    #[serde(default, skip_serializing)]
    dns_configured: bool,
    #[serde(default, skip_serializing)]
    dns_configured_at: Option<String>,
    /// What was last observed about this site's domain — see
    /// [`DomainObservation`]. Replaced as a unit, deletable with no loss.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed: Option<DomainObservation>,
    #[serde(default, deserialize_with = "non_empty")]
    pub site_id: Option<String>,
    #[serde(default)]
    pub onion_name: Option<String>,
    #[serde(default)]
    pub prebuilt_output: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub targets: BTreeMap<String, DeploymentRecord>,

    // ---- legacy flat schema (read-only; never written back) ----
    #[serde(default, skip_serializing)]
    deploy_method: Option<String>,
    #[serde(default, skip_serializing)]
    site_url: Option<String>,
    #[serde(default, skip_serializing)]
    last_deployment_url: Option<String>,
    #[serde(default, skip_serializing)]
    last_deployment_at: Option<String>,
    #[serde(default, skip_serializing)]
    dns_target: Option<DnsTarget>,
    #[serde(default, skip_serializing)]
    metadata: Option<HashMap<String, String>>,
    #[serde(default, skip_serializing)]
    last_deployed_generation_id: Option<String>,
    #[serde(default, skip_serializing)]
    last_verified_generation: Option<String>,
    /// Set by [`Self::migrate_legacy`] when a legacy record or stored
    /// selection existed but named no slot to file it under. The record is
    /// gone from the struct, but it WAS publish evidence — see
    /// [`Self::records_publish_evidence`]. Persisted (unlike the legacy
    /// fields it summarizes), so the evidence survives the save that retires
    /// them from disk.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    legacy_trace: bool,
}

impl DeploymentState {
    /// Parse a `[deployment]` table (or its absence) into the persisted
    /// shape, migration included. The ONLY way to obtain a `DeploymentState`
    /// from TOML — both app-side readers go through here, so a caller cannot
    /// parse without migrating.
    pub fn from_toml(deployment: Option<&toml::Value>) -> Result<Self, String> {
        let mut state: Self = deployment
            .cloned()
            .map(|v| v.try_into())
            .transpose()
            .map_err(|e| format!("Failed to parse deployment config: {}", e))?
            .unwrap_or_default();
        state.migrate_legacy();
        Ok(state)
    }

    /// Lift a legacy flat `[deployment]` into `targets[<slot>]`. The slot is
    /// derived from the legacy `deploy_method` (the last stored selection),
    /// falling back to moss when only a `site_id` exists. A `targets` map
    /// already on disk wins — the legacy fields are then stale leftovers a
    /// pre-migration moss wrote, and lifting them would clobber a real record.
    /// Legacy fields are cleared either way; `skip_serializing` retires them
    /// from disk on the next save.
    fn migrate_legacy(&mut self) {
        // The flat legacy `dns_target` feeds the observation, not a target
        // record — DNS targets describe the domain, which is project-scoped.
        let legacy_flat_dns_target = self.dns_target.take();
        self.lift_targets(legacy_flat_dns_target.is_some());
        self.lift_observation(legacy_flat_dns_target);
    }

    /// The pre-targets flat-record lift (see [`Self::migrate_legacy`]'s doc).
    /// `had_dns_target` keeps the publish-evidence reading of the old schema:
    /// a flat block whose only content was a `dns_target` still counted.
    fn lift_targets(&mut self, had_dns_target: bool) {
        let legacy = DeploymentRecord {
            site_url: self.site_url.take(),
            last_deployment_url: self.last_deployment_url.take(),
            last_deployment_at: self.last_deployment_at.take(),
            dns_target: None,
            metadata: self.metadata.take(),
            last_deployed_generation_id: self.last_deployed_generation_id.take(),
            last_verified_generation: self.last_verified_generation.take(),
            // Never persisted by a pre-targets moss — the field is newer than
            // the schema this migration reads.
            addresses: Vec::new(),
        };
        let method = self.deploy_method.take();
        if !self.targets.is_empty() {
            return;
        }
        if legacy.is_empty() {
            // A stored legacy selection with nothing recorded still marks the
            // folder as deployment-touched — evidence, with nothing to file.
            // So does a flat block whose only content was a `dns_target`,
            // which now files under the observation rather than a record.
            // `|=`: the flag only ever latches on — a re-parse of state that
            // already carries `legacy_trace = true` must not clear it.
            self.legacy_trace |= method.is_some() || had_dns_target;
            return;
        }
        let method = match method {
            Some(m) => m,
            None if self.site_id.is_some() => "moss".to_string(),
            // Per-target fields with no method and no site_id name half a
            // target; there is no slot to file them under.
            None => {
                self.legacy_trace = true;
                return;
            }
        };
        match slot_for(&method, self.site_id.as_deref()) {
            Some(slot) => {
                self.targets.insert(slot, legacy);
            }
            None => self.legacy_trace = true,
        }
    }

    /// Lift the scattered legacy DNS fields into ONE [`DomainObservation`].
    ///
    /// Sources, in trust order: the flat legacy `dns_target` (pre-targets
    /// schema), then any per-target record's copy (an earlier
    /// schema; project-scoped data misfiled per-target, so the first one
    /// found is the only one there ever was in practice). All copies are
    /// cleared either way — after this, the observation is the single home
    /// and `skip_serializing` retires the old fields from disk on save.
    fn lift_observation(&mut self, legacy_flat_dns_target: Option<DnsTarget>) {
        let record_dns_target = self
            .targets
            .values_mut()
            .find_map(|r| r.dns_target.take());
        for record in self.targets.values_mut() {
            record.dns_target = None;
        }
        let dns_configured = std::mem::take(&mut self.dns_configured);
        let checked_at = self.dns_configured_at.take();
        if self.observed.is_some() {
            return; // already migrated; the legacy leftovers are stale copies
        }
        let dns_target = legacy_flat_dns_target.or(record_dns_target);
        if dns_configured || checked_at.is_some() || dns_target.is_some() {
            self.observed = Some(DomainObservation {
                checked_at: checked_at.unwrap_or_default(),
                server_domains: Vec::new(),
                dns_configured,
                cdn_status: None,
                dns_target,
            });
        }
    }

    /// The deploy method in effect — derived, never stored. `[hooks] deploy` in
    /// config.toml is the user's decision and wins outright (pass the RAW key
    /// here, not `get_hook_config`'s output, which injects the build-time
    /// `DEFAULT_DEPLOYER` fallback). With no hook, a site published to moss
    /// stays on moss. A `site_id` without a publish is a sign-in, for
    /// subscribers, visits or forms, and chooses no host: the next publish asks.
    ///
    /// Nothing stores a copy: one would drift the moment someone hand-edits
    /// config.toml, a supported way to drive moss.
    pub fn deploy_method(&self, hooks_deploy: Option<&str>) -> Option<String> {
        if let Some(hook) = hooks_deploy.map(str::trim).filter(|m| !m.is_empty()) {
            return Some(hook.to_string());
        }
        let hosted = slot_for(MOSS_TARGET_ID, self.site_id.as_deref())?;
        self.targets.get(&hosted).is_some_and(DeploymentRecord::landed).then(|| MOSS_TARGET_ID.to_string())
    }

    /// Any trace that a publish happened: a filed target record, or a legacy
    /// flat record that could not be filed under a slot. The nested-site
    /// guard reads this so an unfileable record still fails toward rename,
    /// never delete — the flat view alone would show nothing.
    pub fn records_publish_evidence(&self) -> bool {
        !self.targets.is_empty() || self.legacy_trace
    }

    /// Whether no publish to moss ever landed. A site live elsewhere counts, and
    /// so does a stopped first publish; a legacy trace may have been moss.
    pub fn never_published_to_moss(&self) -> bool {
        !self.legacy_trace && self.deploy_method(None).is_none()
    }

    /// Compose the flat view every caller reads: project-scoped fields plus
    /// the active target's record. `deploy_method` is the derived selector
    /// (see [`Self::deploy_method`]); `domain` is the host of the address
    /// authored as config.toml `[site].url`, passed in by the reader that parsed that
    /// file; the `dns_*` trio derives from [`Self::observed`]. A target the
    /// selector names that has never published reads as an empty record,
    /// exactly like a fresh folder.
    pub fn flat_view(
        &self,
        deploy_method: Option<String>,
        domain: Option<String>,
    ) -> DomainDeploymentConfig {
        let record = slot_for(deploy_method.as_deref().unwrap_or(MOSS_TARGET_ID), self.site_id.as_deref())
            .and_then(|slot| self.targets.get(&slot))
            .cloned()
            .unwrap_or_default();
        let observed = self.observed.as_ref();
        DomainDeploymentConfig {
            domain,
            dns_configured: observed.map_or(false, |o| o.dns_configured),
            dns_configured_at: observed
                .filter(|o| !o.checked_at.is_empty())
                .map(|o| o.checked_at.clone()),
            cdn_status: observed.and_then(|o| o.cdn_status.clone()),
            deploy_method,
            site_id: self.site_id.clone(),
            onion_name: self.onion_name.clone(),
            prebuilt_output: self.prebuilt_output.clone(),
            site_url: record.site_url,
            last_deployment_url: record.last_deployment_url,
            last_deployment_at: record.last_deployment_at,
            dns_target: observed.and_then(|o| o.dns_target.clone()),
            metadata: record.metadata,
            last_deployed_generation_id: record.last_deployed_generation_id,
            last_verified_generation: record.last_verified_generation,
            addresses: record.addresses,
        }
    }

    /// Split a modified flat view back out: project-scoped fields overwrite
    /// in place, per-target fields land in the active target's record and
    /// nowhere else. With no target to name, the per-target fields are dropped.
    ///
    /// The derived fields — `deploy_method`, `domain`, and the `dns_*` trio —
    /// are dropped here: config.toml owns the first two, the observation owns
    /// the third (written via its own setter, never through this view). So is
    /// `site_id`: `record_site_id` is its one writer.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn absorb(&mut self, flat: &DomainDeploymentConfig) {
        self.onion_name = flat.onion_name.clone();
        self.prebuilt_output = flat.prebuilt_output.clone();
        let record = DeploymentRecord {
            site_url: flat.site_url.clone(),
            last_deployment_url: flat.last_deployment_url.clone(),
            last_deployment_at: flat.last_deployment_at.clone(),
            dns_target: None,
            metadata: flat.metadata.clone(),
            last_deployed_generation_id: flat.last_deployed_generation_id.clone(),
            last_verified_generation: flat.last_verified_generation.clone(),
            addresses: flat.addresses.clone(),
        };
        match flat.publish_target() {
            // An all-None record can only come from an empty or absent slot
            // (the flat view IS the active record), so filing it would mint a
            // `targets` entry for a target that never published — which
            // `records_publish_evidence` would then read as a publish.
            Some(slot) if record.is_empty() => {
                self.targets.remove(&slot);
            }
            Some(slot) => {
                self.targets.insert(slot, record);
            }
            None if !record.is_empty() => {
                log::warn!(
                    "deployment state: per-target fields written with no active target; dropped"
                );
            }
            None => {}
        }
    }
}

/// What to do about the authored domain given what the server reports.
///
/// Reconciliation is a VISIBLE event with exactly one silent case: no local
/// intent and the server naming exactly one domain — then there is nothing
/// to conflict with and the server's answer is adopted (a
/// domain configured on the server, absent locally, every page
/// baking the mosspub canonical). Everything else either needs no action
/// or needs a human.
#[derive(Debug, Clone, PartialEq)]
pub enum DomainReconciliation {
    /// Nothing to change: agreement, nothing authored and nothing (or too
    /// much) to adopt, or an authored domain the server simply doesn't know
    /// yet (normal mid-setup).
    Settled,
    /// No authored domain and the server names exactly one — adopt it into
    /// config.toml, and log that it happened.
    Adopt(String),
    /// The two disagree. Surfaced, never auto-resolved: both sides are
    /// claims about where a real site should live.
    Conflict { authored: String, server: Vec<String> },
}

/// Pure decision half of the project-open domain reconcile; the caller owns
/// the fetch and the writes.
pub fn reconcile_domain(authored: Option<&str>, server: &[String]) -> DomainReconciliation {
    match authored.map(str::trim).filter(|a| !a.is_empty()) {
        None => match server {
            [one] => DomainReconciliation::Adopt(one.clone()),
            _ => DomainReconciliation::Settled,
        },
        Some(a) => {
            if server.is_empty() || server.iter().any(|d| d == a) {
                DomainReconciliation::Settled
            } else {
                DomainReconciliation::Conflict {
                    authored: a.to_string(),
                    server: server.to_vec(),
                }
            }
        }
    }
}

/// The custom-domain URL to surface for a LIVE site, when one is actually
/// serving: requires a non-empty authored domain (the host of `[site].url` in
/// config.toml) AND an observation with `dns_configured`.
/// Callers fall back to the mosspub subdomain URL when this returns `None`.
///
/// This is the one domain-preference rule shared by the publish surfaces
/// ("View site" toast, CLI success line, syndication). Do NOT feed the result
/// into [`crate::vault::deployment_state::record_publish`] — `last_deployment_url` must stay the
/// original subdomain URL (see `build_deployment_status`'s pass-through
/// invariant: the publish-panel caption derives "Also redirects from …"
/// from it).
pub fn live_custom_domain_url(config: &DomainDeploymentConfig) -> Option<String> {
    match (config.domain.as_deref(), config.dns_configured) {
        (Some(domain), true) if !domain.trim().is_empty() => {
            Some(format!("https://{}", domain.trim()))
        }
        _ => None,
    }
}

/// An empty `site_id` names no site, so it reads as none: nothing then
/// publishes to, links a domain to, or files a target under site "".
fn non_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(d)?.filter(|id| !id.is_empty()))
}

#[cfg(test)]
#[path = "deployment_tests.rs"]
mod tests;

/// Static site deployment configuration.
///
/// Specifies where and how the generated site should be published,
/// supporting multiple hosting providers and custom domains.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, specta::Type)]
pub struct DeploymentConfig {
    /// Hosting provider identifier ("mosspub.com", "github", "netlify", etc.)
    pub provider: String,
    /// Custom domain name for the published site
    pub custom_domain: Option<String>,
    /// Whether to automatically republish when content changes
    pub auto_publish: bool,
}

