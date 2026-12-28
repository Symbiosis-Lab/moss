//! What will change on the live site if the user publishes right now.
//!
//! # Why this lives beside the manifest
//!
//! The manifest owns hash state — `hashes.json`, generation identity, the
//! `(sources, source_to_output)` pair. This module is *classification of* that
//! state, not a second copy of it, so it sits next to the thing it reads rather
//! than inside `deploy/`, which is a client of the manifest API like any other.
//!
//! # Why four verbs and not "changed"
//!
//! A site-wide restyle (a theme swap, one key in `config.toml`) moves the
//! rendered output of every page while the author changed nothing. Collapsed
//! into one "changed" count that reads as *"413 changed"* — indistinguishable
//! from the author having rewritten the site. Splitting authorship (Added,
//! Edited, Deleted) from re-rendering (Restyled) is the whole point:
//!
//! - **source hash moved** → the author touched the file → Edited
//! - **source hash stable, output hash moved** → moss re-rendered it → Restyled
//!
//! This is only answerable because page source hashes are in `SiteHashes.sources`
//! (see `PendingManifest::register_page_source_hash`). The obvious substitute —
//! `FacadeCache`'s per-page hash — folds twelve site-config keys into the hash,
//! so a one-key `config.toml` edit moves every page's facade and reports the
//! restyle as 413 edits. Facade is a correct *render-invalidation* signal and a
//! wrong *authorship* signal. `config_change_is_restyled_not_edited` guards this.
//!
//! # Degraded mode is a state, not a failure
//!
//! With no local record of the last publish — first publish, or the site was
//! published from another machine — there is nothing to diff against and
//! **no classification is attempted**. `classified: false`, every verb zero,
//! and the surfaces say so. Guessing verbs from a partial record is worse than
//! showing a flat count, because a confident wrong answer is not correctable by
//! the person reading it.
//!
//! Pure: no filesystem, no network, no clock. Persistence is
//! [`super::published_record`].

use crate::build::scan::classify::ScanBucket;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use super::SealedManifest;
use crate::types::content::SiteHashes;
use crate::build::manifest::is_page_source_key;
use crate::build::served_path::{is_public_address, ServedPath, GATED_PREFIX};

/// What was live on the site as of the last successful publish.
///
/// Written by `published_record::save` only once the publish is known to have
/// landed — a publish that did not land leaves no record, so the next change
/// set still offers to ship the work. "Landed" is per-target: the server's
/// commit returning 200 for moss hosting, the receiver's `/commit` returning
/// for an OnionPress publish.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Default, PartialEq)]
pub struct PublishedSnapshot {
    /// The sealed build this publish came from, drafts included: the name of
    /// its folder here. The host's own name for it is [`Self::live_generation_id`].
    pub generation_id: String,
    /// Where this went live, as `<method>:<id>` — `moss:<site_id>`,
    /// `onionpress:<onion host>`. A label for diagnostics: nothing reads it,
    /// and the diff is target-blind. Named `site_id` on disk until 2026-08-08,
    /// when the plugin hosts started writing records too and "site id" stopped
    /// being true for half of them; the alias keeps older records loadable.
    #[serde(alias = "site_id")]
    pub target: String,
    /// RFC3339.
    pub published_at: String,
    /// Source path → source-byte hash. The page half of `SiteHashes.sources`.
    pub sources: HashMap<String, String>,
    /// Source path → output path.
    pub source_to_output: HashMap<String, String>,
    /// Output path → mode-tagged hash, as sent to the server.
    pub files: HashMap<String, String>,
    /// Source path → the note ID live at that path, as of this publish.
    ///
    /// Not part of the change set — nothing in `classify` reads it. It is here
    /// because it is the same fact, captured at the same instant, by the same
    /// writer: joined with `source_to_output` it says which uid was serving at
    /// which URL, which is what rename detection diffs against and what keeps
    /// duplicate-uid resolution from rewriting a published note's identity
    /// (`manifest::live_baseline`). It lived in a second file — a byte copy of
    /// the whole article map, 4.8 MB on a real vault to carry ~7 KB — until
    /// the uid-remint fix landed.
    ///
    /// `#[serde(default)]`, so a record written before this field still loads.
    /// An empty map on a record that exists is NOT "nothing was published": the
    /// reader reports it as unreadable-for-this-purpose rather than guessing.
    ///
    /// Superseded as the baseline's SOURCE by `triples` below (the triples migration) —
    /// kept only as the fallback `live_baseline` reads for a record that
    /// predates `triples`, and as the input `manifest::live_baseline::migrate`
    /// backfills `triples` FROM. Nothing new should read `uids` directly; read
    /// `triples`, or call `manifest::live_baseline::load`.
    #[serde(default)]
    pub uids: HashMap<String, String>,
    /// `{uid, url, source_path}` triples — everything `manifest::live_baseline`
    /// needs, computed once by the writer from a single read of the article
    /// map, and never re-derived by joining `uids` with `source_to_output` at
    /// read time.
    ///
    /// `uids` and `source_to_output` come from different sources (the article
    /// map and the sealed manifest respectively) that can advance
    /// independently, so a `HashMap<source_path, uid>` plus a join is
    /// structurally able to go half-updated: one map moves, the other doesn't,
    /// and the join's `?` then drops the uid from the baseline ENTIRELY rather
    /// than just its URL — which is what let a duplicate-uid collision fall
    /// through to the date/birth-time heuristic and mint a fresh uid into a
    /// live article's frontmatter — the uid-remint bug, reopened one level up
    /// by the gap the half-updated-shape fix closed for the one writer that
    /// could produce it. A triple
    /// cannot be half-updated: it is written whole or not written at all.
    ///
    /// `Option`, not a bare `Vec` with `#[serde(default)]`, so "this record
    /// predates triples" (`None`) is representable and distinct from "a
    /// publish landed and mapped no pages" (`Some(vec![])`) — a bare `Vec`
    /// cannot tell those apart once both deserialize to the same value.
    #[serde(default)]
    pub triples: Option<Vec<LiveEntry>>,
    /// Folder-provided (non-page) source path → the public output path it was
    /// published at: a PDF, an image, a stylesheet copied through. Outputs
    /// under `_moss/` are not recorded.
    ///
    /// It is what shows an address was an author's HTML page or notebook, and
    /// whether its source is still there. `Option` so a record written before
    /// this field (`None`, unknown) stays distinct from a site that had no
    /// folder assets (`Some` of an empty map).
    #[serde(default)]
    pub asset_source_to_output: Option<HashMap<String, String>>,
    /// Redirect stub output → the page it forwards to, for each old address
    /// of one of the author's pages this publish kept answering.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub page_stubs: HashMap<String, String>,
    /// Output path → derivation key of each rendition this publish served,
    /// for [`keep_published_renditions`]. Readable by the folder's owner
    /// alone, so the key is a plain hash of the source.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub derivations: HashMap<String, String>,
    /// Path → entry of each file only moss's service was sent. `None` in a
    /// record written before this was kept: unknown, so nothing is compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_entries: Option<HashMap<String, String>>,
    /// The id moss hosting gave this publish: a hash of the files it was sent,
    /// which `files` need not equal (a members-only file it would not take, an
    /// entry corrected during the upload). Read [`Self::live_generation_id`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_generation_id: Option<String>,
    /// Output paths of the pages whose public copy no Live verdict had
    /// confirmed when this publish landed. Moot once the folder's
    /// `last_verified_generation` names this publish; read through
    /// `deploy::public_pages`. Moss hosting only.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub unconfirmed_pages: std::collections::BTreeSet<String>,
}

impl PublishedSnapshot {
    /// The id the host knows this publish by, for anything asked of or compared
    /// with it. A record without the host's answer falls back to the host's own
    /// hash over `files`.
    pub fn live_generation_id(&self) -> String {
        self.server_generation_id.clone().unwrap_or_else(|| crate::build::assets::paths::compute_manifest_generation_id(&self.files))
    }
}

/// Point each rendition whose derivation key matches the one `published`
/// served at the same path to the entry it served, and return those paths with
/// the entry the build made. A re-encode is not byte-identical, so without
/// this a lost encode cache would publish every video again unchanged.
///
/// A rendition the host turns out to lack any path of is sent again whole,
/// with its own entries (see [`restore_needed`]).
pub fn keep_published_renditions(
    files: &mut HashMap<String, String>,
    derivations: &HashMap<String, String>,
    published: Option<&PublishedSnapshot>,
) -> HashMap<String, String> {
    let Some(published) = published else { return HashMap::new() };
    let mut kept = HashMap::new();
    for (path, key) in derivations {
        if published.derivations.get(path) != Some(key) {
            continue;
        }
        let (Some(served), Some(entry)) = (published.files.get(path), files.get_mut(path)) else { continue };
        if served != entry {
            kept.insert(path.clone(), std::mem::replace(entry, served.clone()));
        }
    }
    kept
}

/// Give every kept rendition the host asked for any path of back its own
/// entries, all of its paths at once: a ladder that mixed two encodes could
/// pair an old init segment with a new one. True when any did, and the
/// manifest must be sent again.
pub fn restore_needed<'a>(
    files: &mut HashMap<String, String>,
    kept: &mut HashMap<String, String>,
    derivations: &HashMap<String, String>,
    needed: impl IntoIterator<Item = &'a str>,
) -> bool {
    let lost: HashSet<&String> = needed.into_iter().filter(|path| kept.contains_key(*path)).filter_map(|path| derivations.get(path)).collect();
    let restore: Vec<String> = kept.keys().filter(|path| derivations.get(*path).is_some_and(|key| lost.contains(key))).cloned().collect();
    for path in &restore {
        if let Some(entry) = kept.remove(path) {
            files.insert(path.clone(), entry);
        }
    }
    !restore.is_empty()
}

/// One live page: the uid that owns it, where it is served, and which source
/// file produced it.
///
/// Persisted as [`PublishedSnapshot::triples`] since the triples migration; also the type
/// `manifest::live_baseline` returns a baseline's entries as, re-exported from
/// there as `live_baseline::LiveEntry`. One type for both roles because a
/// triple needs no join to go from "on disk" to "in memory" — unlike the
/// `uids` + `source_to_output` pair it replaces as the baseline's source.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
pub struct LiveEntry {
    pub uid: String,
    /// Pretty URL, exactly as the article map keys it (no leading slash).
    pub url: String,
    /// Vault-relative source path.
    pub source_path: String,
    /// The page's title as of this publish. `#[serde(default)]` for
    /// back-compat: a record written before this field existed deserializes
    /// it as an empty string rather than failing to load.
    #[serde(default)]
    pub title: String,
}

impl PublishedSnapshot {
    /// Does this record describe the target the site publishes to now?
    ///
    /// The diff itself is target-blind, which was safe while moss hosting was
    /// the only writer. It stops being safe with two: publish to OnionPress,
    /// switch the host to moss, and the onion record would say "nothing to
    /// publish" about a moss site that has zero files live — the under-report
    /// direction the author cannot correct from the UI.
    ///
    /// Compared whole, not by method: two moss-hosted sites published from one
    /// folder have different live trees for the same reason two hosts do.
    ///
    /// A record with no `<method>:` prefix predates the plugin paths writing
    /// records at all, so it can only have come from moss hosting — and its
    /// bare value is the `site_id` a `moss:` target carries.
    pub fn describes_target(&self, target: &str) -> bool {
        self.target == target
            // Pre-keyed-layout record: a bare site_id, queried by `moss:<id>`.
            || (!self.target.contains(':')
                && target.strip_prefix("moss:").is_some_and(|id| id == self.target))
            // Pre-slot plugin record (`<method>:<url>`), queried by the bare
            // method a slot now is. The URL half was the defect — a plugin's
            // URL is mutable state, content-addressed targets change it every
            // deploy — so a method match IS the target match. Keep one
            // release, like `legacy_path`.
            || (!target.contains(':')
                && self.target.split_once(':').is_some_and(|(method, _)| method == target))
    }

    /// Capture what a sealed manifest is about to ship.
    ///
    /// `sources` is narrowed to the page half because the asset half is
    /// build-cache state that says nothing about authorship and would double
    /// the record's size.
    ///
    /// Its keys are a SUBSET of `source_to_output`'s, not equal to them: a page
    /// that was mapped but never hashed (the carry-gap case at
    /// [`classify`]'s `(None, Some(_))` arm) is dropped here. So
    /// `source_to_output` — not `sources` — is the authoritative page set, and
    /// anything asking "which pages existed at the last publish?" must read
    /// that. Reading `sources` instead made deletions of unhashed pages
    /// invisible.
    ///
    /// The filter itself is [`page_source_hashes`] — factored out so
    /// `deploy::history`'s snapshot reads the same page set from the same
    /// manifest, and the two records can never drift apart.
    pub fn from_sealed(sealed: &SealedManifest, target: &str, published_at: String) -> Self {
        Self {
            generation_id: sealed.generation_id().to_string(),
            target: target.to_string(),
            published_at,
            sources: page_source_hashes(sealed.site_hashes_view()),
            source_to_output: sealed.published_source_to_output().into_owned(),
            files: sealed.files().into_owned(),
            // Filled by the caller, which is the only place that has the
            // article map — see `deploy::landed`.
            uids: HashMap::new(),
            triples: None,
            asset_source_to_output: Some(asset_sources_to_outputs(sealed.site_hashes_view())),
            page_stubs: sealed.page_stubs().iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            derivations: sealed.derivations().clone(),
            service_entries: sealed.site_hashes_view().service_entries.clone(),
            server_generation_id: None,
            unconfirmed_pages: Default::default(),
        }
    }
}

/// Each folder file with the public address it was published at: the one its
/// writer recorded, or with no entry, its source path.
///
/// A file with no shipped public output is left out: it explains no address.
pub(crate) fn asset_sources_to_outputs(sealed: &SiteHashes) -> HashMap<String, String> {
    let files = sealed.files();
    let recorded = &sealed.asset_outputs;
    sealed
        .sources
        .keys()
        .filter(|src| !is_page_source_key(src) && !sealed.source_to_output.contains_key(*src))
        .filter_map(|src| {
            let out = recorded.get(src).map_or(src.as_str(), String::as_str);
            (is_public_address(out) && files.contains_key(out)).then(|| (src.clone(), out.to_string()))
        })
        .collect()
}

/// Source path → source-byte hash, for the page half of `sealed.sources()`
/// only. `source_to_output()` is the authoritative page set (see
/// [`PublishedSnapshot::from_sealed`]'s doc for why `sources()` alone is
/// wrong), so this joins its keys against `sources()` rather than filtering
/// `sources()` directly.
///
/// Shared by [`PublishedSnapshot::from_sealed`] and `deploy::history`'s
/// publish snapshot, so the deploy baseline and the history record are always
/// reading the same page set out of the same manifest.
pub(crate) fn page_source_hashes(sealed: &SiteHashes) -> HashMap<String, String> {
    sealed
        .published_source_to_output()
        .keys()
        .filter_map(|src| sealed.sources.get(src).map(|m| (src.clone(), m.hash.clone())))
        .collect()
}

/// What happened to one page since the last publish.
///
/// Deliberately not `Unchanged` — an unchanged page is absent from the change
/// set entirely, so a caller cannot accidentally count it.
///
/// Named `PageVerb`, not `Verb`, because `tasks::Verb` already exists and both
/// are `specta::Type`: specta exports by bare type name into one flat
/// namespace, so two `Verb`s emit two `export type Verb` lines and
/// `bindings.ts` stops compiling. The collision is invisible in Rust — it only
/// appears when the bindings are regenerated.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PageVerb {
    /// The author created this page since the last publish.
    Added,
    /// The author changed this page's source bytes.
    Edited,
    /// The author removed this page.
    Deleted,
    /// The author changed nothing; moss re-rendered the page anyway (theme,
    /// config, template, or a shared component moved).
    Restyled,
}

#[derive(Clone, Debug, Serialize, specta::Type, PartialEq)]
pub struct ChangedPage {
    pub source_path: String,
    pub verb: PageVerb,
}

/// Why a public address that was live is not in this build.
#[derive(Clone, Copy, Debug, Serialize, specta::Type, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RemovalReason {
    /// The source that produced it no longer exists in the site folder.
    AuthorRemoved,
    /// The page's source says `draft: true`: it is built for preview and never
    /// published, an author's act like deleting it.
    Withheld,
    /// The page's source is a cloud drive's copy of the page beside it, held
    /// back until the author answers: her own file, like `Withheld`.
    HeldCopy,
    /// Anything else: a page whose source still exists but whose address
    /// changed or that is no longer published, or an HTML file whose bytes
    /// moved to another address.
    Unexplained,
    /// The last publish served the address to members only and this build
    /// serves it to everyone.
    Opened,
    /// The page's source is in a form's inbox, which is private, and the last
    /// publish served the page.
    InInbox,
}

impl RemovalReason {
    /// Whether a publish is refused until the author accepts this change.
    pub fn refuses(self) -> bool {
        matches!(self, Self::Unexplained | Self::Opened | Self::InInbox)
    }
}

/// A page the author wrote that the last publish served and this build will
/// not, or an address that was for members and would be open to everyone.
#[derive(Clone, Debug, Serialize, specta::Type, PartialEq, Eq)]
pub struct RemovedAddress {
    /// Build output path, e.g. `a/index.html` or `scales.html`.
    pub path: String,
    pub reason: RemovalReason,
    /// Where the page served here is served now, with no redirect: under a
    /// new slug or permalink, or an HTML file whose bytes moved to another
    /// address. Lets a later step offer the redirect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_to: Option<String>,
    /// The source file the last publish recorded for this address: a
    /// markdown page or an HTML file. Absent for an opened address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Why an unexplained removal happened, with the data a message needs. The
/// one classification: the refusal text, the dry run and the build advisory
/// are all worded from it, and a caller that wants its own language renders
/// the enum itself.
#[derive(Clone, Debug, Serialize, specta::Type, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RemovalCause {
    /// A page with no recorded source: one a prebuilt upload served, which
    /// has no sources to say more.
    Generated,
    /// The page or file that lived here is now served at `to` (served form),
    /// and nothing answers at the old address.
    Moved { to: String },
    /// The source file is still in the folder but is no longer published.
    StillInFolder { source: String },
    /// The address was for members only and would be open to everyone.
    Opened,
    /// The page is public, and its source is in a form's inbox, which is
    /// private. It may be a form's entry or a page of the author's own.
    InInbox { source: String },
}

/// A removal that would refuse a publish: unexplained and not accepted.
#[derive(Clone, Debug, Serialize, specta::Type, PartialEq, Eq)]
pub struct PendingRemoval {
    /// The build output path, e.g. `a/index.html` or `scales.html`. What
    /// `accept_unexplained_removals` takes.
    pub path: String,
    /// The same, as a visitor addresses it: `/a/`, `/scales.html`.
    pub address: String,
    pub cause: RemovalCause,
}

impl RemovedAddress {
    /// The one place a removal is classified into a [`RemovalCause`].
    pub fn cause(&self) -> RemovalCause {
        if self.reason == RemovalReason::Opened {
            return RemovalCause::Opened;
        }
        if self.reason == RemovalReason::InInbox {
            return RemovalCause::InInbox { source: self.source.clone().unwrap_or_else(|| self.path.clone()) };
        }
        match (&self.moved_to, &self.source) {
            (Some(to), _) => RemovalCause::Moved { to: crate::build::served_path::served_address(to) },
            (None, Some(source)) => RemovalCause::StillInFolder { source: source.clone() },
            (None, None) => RemovalCause::Generated,
        }
    }

    pub fn pending(&self) -> PendingRemoval {
        PendingRemoval {
            path: self.path.clone(),
            address: crate::build::served_path::served_address(&self.path),
            cause: self.cause(),
        }
    }
}

/// The removals that would refuse a publish: unexplained, and not in
/// `accepted`.
pub fn pending_removals(
    removed: &[RemovedAddress],
    accepted: Option<&std::collections::BTreeSet<String>>,
) -> Vec<PendingRemoval> {
    removed
        .iter()
        .filter(|r| r.reason.refuses())
        .filter(|r| !accepted.is_some_and(|set| set.contains(&r.path)))
        .map(RemovedAddress::pending)
        .collect()
}

/// The resting answer to "what will publishing do?".
#[derive(Clone, Debug, Serialize, specta::Type, PartialEq, Default)]
pub struct ChangeSet {
    /// False when there is no local record of the last publish. The verb counts
    /// are then all zero and meaningless; `flat_upload`/`flat_remove` carry the
    /// server's own count instead, and the UI must say it is not classified.
    pub classified: bool,
    pub added: u32,
    pub edited: u32,
    pub deleted: u32,
    pub restyled: u32,
    /// Changed output files with no source mapping: published settings such as
    /// `_moss/members.json`, replaced pictures, OG cards, webp variants, feeds,
    /// and the files only moss's service is sent. Counted, never enumerated,
    /// never part of the ring: beside a page change they are its consequences,
    /// but alone they are still something to publish.
    ///
    /// Only *changed* ones. Counting every unmapped output would report
    /// "1,847 assets" on a publish that changes nothing.
    pub assets: u32,
    /// Outputs that existed at the last publish and are gone now, with no page
    /// behind them: a dropped image variant, a removed video rendition, an
    /// orphaned OG card. The publish will send a `remove` for each.
    ///
    /// Counted separately from `assets` because `assets` walks the CURRENT
    /// output set and so is structurally blind to anything that disappeared —
    /// without this, a publish whose only effect was removing files reported
    /// itself as empty.
    pub removed_assets: u32,
    /// Degraded mode only: the server's own `need` count.
    pub flat_upload: u32,
    /// Degraded mode only: the server's own `remove` count.
    pub flat_remove: u32,
    /// Per-page detail, for the progress panel's second disclosure level.
    /// Empty in degraded mode.
    pub pages: Vec<ChangedPage>,
    /// Public addresses (outside `_moss/`) the last publish on any target
    /// served that this build does not, sorted by path. Unlike the verbs it is
    /// filled in degraded mode too: it needs only a record to compare files
    /// against, not a page-level baseline. See [`removed_addresses`].
    pub removed: Vec<RemovedAddress>,
    /// A newer seal has been built but not yet classified, so every other field
    /// describes the previous generation. The UI treats it like an unclassified
    /// set; the next classified set replaces it.
    pub pending: bool,
}

impl ChangeSet {
    /// True when publishing would change nothing on the live site.
    ///
    /// Requires `classified`. In degraded mode every field is zero by
    /// construction, so without that guard this would assert "nothing will
    /// change" about precisely the state where moss knows nothing — the same
    /// confusion between an absence of data and a claim that the surfaces are
    /// built to avoid. An unclassified set is never empty; it is unknown.
    pub fn is_empty(&self) -> bool {
        self.classified
            && !self.pending
            && self.added == 0
            && self.edited == 0
            && self.deleted == 0
            && self.restyled == 0
            && self.assets == 0
            && self.removed_assets == 0
            && self.removed.is_empty()
    }

    /// Attach the removed addresses to whatever set resulted, classified or
    /// not. `removed_assets` is not touched: it is the own-target count the
    /// desktop app already reads, set by [`classify`].
    pub fn with_removed(mut self, removed: Vec<RemovedAddress>) -> Self {
        self.removed = removed;
        self
    }
}

/// Degraded construction from file counts, which say what will transfer but
/// not *why*. `classified: false` is what stops the surfaces inventing a
/// reason.
fn flat(need: usize, remove: usize) -> ChangeSet {
    ChangeSet {
        classified: false,
        flat_upload: need as u32,
        flat_remove: remove as u32,
        ..ChangeSet::default()
    }
}

/// Degraded construction from a reconstructed published FILE SET.
///
/// `previous` is output-path → mode-tagged entry, the same domain as
/// [`SealedManifest::files`]. The counts are exactly what the server's
/// `need`/`remove` would be for that pair — which is why this stays
/// `classified: false` even though it is computed locally and precisely:
/// knowing which files move says nothing about *why*, and the page-level
/// `sources`/`source_to_output` a verb needs are not in a file set.
///
/// [`super::backfill`] reconstructs `previous` by re-hashing the last deployed
/// generation; `moss publish --dry-run` takes the two halves separately
/// ([`upload_count`], [`removed_files`]) because it also names the removals.
pub fn flat_against(previous: &HashMap<String, String>, current: &SiteHashes) -> ChangeSet {
    flat(upload_count_of(previous, &current.files()), removed_files(previous, current).len())
}

/// `current`'s files as a deploy against `previous` declares them: a rendition
/// `previous` served under the same key is kept.
fn declared_files(previous: &PublishedSnapshot, current: &SiteHashes) -> HashMap<String, String> {
    let mut files = current.files().into_owned();
    keep_published_renditions(&mut files, &current.derivations, Some(previous));
    files
}

/// How many of `current`'s files a deploy against `previous` sends.
pub fn upload_count(previous: &PublishedSnapshot, current: &SiteHashes) -> usize {
    upload_count_of(&previous.files, &declared_files(previous, current))
}

/// [`upload_count`] for a plain path→entry map, such as a prebuilt folder's.
pub fn upload_count_of(previous: &HashMap<String, String>, current: &HashMap<String, String>) -> usize {
    current.iter().filter(|(path, entry)| previous.get(*path) != Some(*entry)).count()
}

/// The paths `files` holds that `current` no longer produces: the one
/// definition of "vanished", shared by [`removed_files`] and `vanished_outputs`.
fn vanished_keys<'a, 'c>(
    files: &'a HashMap<String, String>,
    current: &'c HashMap<String, String>,
) -> impl Iterator<Item = &'a str> + 'c
where
    'a: 'c,
{
    files.keys().map(String::as_str).filter(|out| !current.contains_key(*out))
}

/// The output paths `previous` has that `current` no longer produces, sorted.
pub fn removed_files(previous: &HashMap<String, String>, current: &SiteHashes) -> Vec<String> {
    removed_files_of(previous, &current.files())
}

/// [`removed_files`] for a plain path→entry map, such as a prebuilt folder's.
pub fn removed_files_of(previous: &HashMap<String, String>, current: &HashMap<String, String>) -> Vec<String> {
    let mut gone: Vec<String> = vanished_keys(previous, current).map(str::to_string).collect();
    gone.sort();
    gone
}

/// The path→hash diff two flat maps can answer on their own: Added (in
/// `current`, absent from `previous`), Edited (present in both, hash
/// differs), Deleted (in `previous`, absent from `current`). Never produces
/// [`PageVerb::Restyled`] — that verb needs an output path and an
/// output-hash pair neither map carries, which is exactly why this function
/// takes two `HashMap<String, String>` rather than two `SealedManifest`s or
/// `PublishedSnapshot`s: it has no opinion about where a hash comes from.
///
/// Shared by [`classify`], which layers its own output-hash restyle pass and
/// its own `source_to_output`-based deletion loop on top (a hash-only diff
/// cannot see a page that was mapped without a hash, at either end — see
/// `classify`'s carry-gap handling), and by `deploy::history`'s page and
/// site comparisons, whose flat publish records have no such gap: every
/// entry always carries a real hash, so this function alone is the whole
/// answer there.
pub(crate) fn diff_hashes(
    previous: &HashMap<String, String>,
    current: &HashMap<String, String>,
) -> Vec<ChangedPage> {
    let mut pages: Vec<ChangedPage> = current
        .iter()
        .filter_map(|(path, hash)| match previous.get(path) {
            None => Some(ChangedPage { source_path: path.clone(), verb: PageVerb::Added }),
            Some(prev_hash) if prev_hash != hash => {
                Some(ChangedPage { source_path: path.clone(), verb: PageVerb::Edited })
            }
            Some(_) => None,
        })
        .collect();
    pages.extend(previous.keys().filter(|path| !current.contains_key(path.as_str())).map(|path| ChangedPage {
        source_path: path.clone(),
        verb: PageVerb::Deleted,
    }));
    pages.sort_by(|a, b| a.source_path.cmp(&b.source_path));
    pages
}

/// Diff a sealed manifest against the last publish.
///
/// Pure. `previous == None` ⇒ degraded (`classified: false`, zero verbs); see
/// the module docs on why that is not a fallback to guessing.
///
/// | Verb | Test |
/// |---|---|
/// | Added | in `cur.source_to_output`, not in `prev.sources` |
/// | Deleted | in `prev.sources`, not in `cur.source_to_output` |
/// | Edited | source hash differs |
/// | Restyled | source hash equal, mapped output hash differs |
/// | (none) | source hash equal, output hash equal |
///
/// Added/Edited come from [`diff_hashes`] over two plain maps built so a
/// carry-gap page (mapped this build with no source hash) never appears
/// "changed": its current-side value is forward-filled from `prev.sources`
/// when a prior hash exists, which makes the pair compare equal and defers
/// it — same as an ordinary unchanged page — to the restyle pass below.
/// Deleted stays classify's own loop over `source_to_output`, never
/// `diff_hashes`'s: a page mapped without a hash at the LAST publish is
/// absent from `prev.sources` too, so a hash-only diff cannot see it
/// disappear (`deletion_is_reported_even_when_the_page_was_never_hashed`).
pub fn classify(previous: Option<&PublishedSnapshot>, current: &SiteHashes) -> ChangeSet {
    let Some(prev) = previous else {
        return ChangeSet::default();
    };

    let cur_sources = &current.sources;
    let cur_map = &*current.published_source_to_output();
    let cur_files = &declared_files(prev, current);

    let mut set = ChangeSet { classified: true, ..ChangeSet::default() };

    let cur_hashes: HashMap<String, String> = cur_map
        .keys()
        .map(|src| {
            let hash = cur_sources
                .get(src)
                .map(|m| m.hash.clone())
                .unwrap_or_else(|| prev.sources.get(src).cloned().unwrap_or_default());
            (src.clone(), hash)
        })
        .collect();

    let mut handled: std::collections::HashSet<String> = std::collections::HashSet::new();
    for changed in diff_hashes(&prev.sources, &cur_hashes) {
        match changed.verb {
            PageVerb::Added => {
                set.added += 1;
                handled.insert(changed.source_path.clone());
                set.pages.push(changed);
            }
            PageVerb::Edited => {
                set.edited += 1;
                handled.insert(changed.source_path.clone());
                set.pages.push(changed);
            }
            // Deleted here would only be a page absent from `cur_map`
            // entirely — already covered, more completely, by the loop
            // below. Restyled is never produced by `diff_hashes`.
            PageVerb::Deleted | PageVerb::Restyled => {}
        }
    }

    // Everything not already Added/Edited: unchanged hash (real or
    // forward-filled carry-gap) can still be a Restyle if the render moved.
    // Pages whose source hash never made it into this manifest are reported
    // once, in aggregate — never as a verb.
    let mut carry_gaps = 0u32;
    for (src, out) in cur_map {
        if handled.contains(src) {
            continue;
        }
        if !cur_sources.contains_key(src) && prev.sources.contains_key(src) {
            carry_gaps += 1;
        }
        if output_moved(prev, cur_files, src, out) {
            set.restyled += 1;
            set.pages.push(ChangedPage { source_path: src.clone(), verb: PageVerb::Restyled });
        }
    }

    // Walk `source_to_output`, NOT `sources`: the latter drops pages that were
    // mapped without a hash (see `from_sealed`), and a page dropped here is a
    // deletion that never gets reported. The publish would remove the page from
    // the live site while the change set said nothing was being deleted.
    for src in prev.source_to_output.keys() {
        if !cur_map.contains_key(src) {
            set.deleted += 1;
            set.pages.push(ChangedPage { source_path: src.clone(), verb: PageVerb::Deleted });
        }
    }

    if carry_gaps > 0 {
        log::info!(
            "publish change set: {carry_gaps} page(s) have an output mapping but no source \
             hash, so they were classified by output alone. A register_source_mapping call \
             is missing its paired source-hash registration."
        );
    }

    set.assets = changed_unmapped_outputs(prev, cur_files, cur_map) + changed_service_files(prev, current);
    set.removed_assets = vanished_outputs(prev, current).iter().filter(|(_, is_page)| !is_page).count() as u32;
    set.pages.sort_by(|a, b| a.source_path.cmp(&b.source_path));
    set
}

/// Every output the baseline served that `current` does not, flagged when it
/// was a page's. The one definition of "vanished" behind both
/// `removed_assets` (non-pages, own-target record, `_moss/` included) and
/// [`removed_addresses`] (public addresses only, address baseline).
fn vanished_outputs<'a>(baseline: &'a PublishedSnapshot, current: &SiteHashes) -> Vec<(&'a str, bool)> {
    let page_outputs: std::collections::HashSet<&str> =
        baseline.source_to_output.values().map(String::as_str).collect();
    vanished_keys(&baseline.files, &current.files()).map(|out| (out, page_outputs.contains(out))).collect()
}

/// A path the last publish served under a decomposed spelling that this build
/// serves composed: the same file, now addressed one way on every machine.
/// No copy can keep the old spelling answering, since a Mac disk holds the
/// two spellings as one name.
fn composes_to_served(out: &str, files: &HashMap<String, String>) -> bool {
    let composed = crate::build::scan::path_collision::logical_path(out);
    composed != out && files.contains_key(&composed)
}

/// Addresses of pages the author wrote that the baseline served and `current`
/// does not, each with why, plus addresses that were for members and would be
/// open to everyone, sorted by path. A written page is one the baseline
/// recorded as a markdown page's output, an author's HTML file or a notebook's
/// viewer page; generated files and the folder's other files never count,
/// since a person hands out links to pages. An old address the last publish
/// kept answering for one of those pages counts as the page while the page is
/// served, moved to where it is now. An old address the new build still serves
/// (a redirect stub, an alias) is not removed; nothing under `_moss/` is
/// public, and a storage folder's own address is moss's, not a page.
///
/// `AuthorRemoved` needs evidence: the recorded source of the output no longer
/// exists, and for an HTML file, no address new to this build serves its
/// bytes. `source_exists` answers from the site folder, not this build's source
/// lists, since an unreadable page drops out of the build while its file is
/// still there. Anything else is `Unexplained`, the cautious answer, and
/// `moved_to` says where a moved page went.
///
/// Pure, and independent of [`classify`]: the baseline may be another
/// target's record, which must feed this and nothing else.
pub fn removed_addresses(
    baseline: &PublishedSnapshot,
    current: &SiteHashes,
    source_exists: impl Fn(&str) -> bool,
) -> Vec<RemovedAddress> {
    fn by_output(map: &HashMap<String, String>) -> HashMap<&str, Vec<&str>> {
        let mut m: HashMap<&str, Vec<&str>> = HashMap::new();
        for (src, out) in map {
            m.entry(out.as_str()).or_default().push(src.as_str());
        }
        m.values_mut().for_each(|srcs| srcs.sort_unstable());
        m
    }
    // Every page the author wrote, by output, with its recorded sources. The
    // record files an HTML page, and the notebook whose viewer page the build
    // writes beside it, with the folder's other files. A record with no sources
    // at all (a prebuilt upload's) can show only that an HTML file was served.
    let mut written: HashMap<String, Vec<&str>> =
        by_output(&baseline.source_to_output).into_iter().map(|(out, srcs)| (out.to_string(), srcs)).collect();
    match &baseline.asset_source_to_output {
        Some(assets) => {
            for (out, srcs) in by_output(assets) {
                for src in &srcs {
                    match bucket(src) {
                        ScanBucket::Html => { written.insert(out.to_string(), srcs.clone()); }
                        ScanBucket::Notebook => {
                            if let Ok(page) = crate::build::notebook::viewer_of(out) {
                                written.insert(page.as_str().to_string(), vec![*src]);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        None if written.is_empty() => {
            written.extend(baseline.files.keys().filter(|out| matches!(bucket(out), ScanBucket::Html)).map(|out| (out.clone(), Vec::new())));
        }
        None => {}
    }
    let exists = |src: &&str| source_exists(src);
    let withheld = current.withheld_by_author();
    let files = current.files();
    // A moved folder file keeps its bytes but loses its recorded source. The
    // same bytes at an address the last publish did not serve are that file.
    let mut arrived: HashMap<&str, Vec<&str>> = HashMap::new();
    for (out, hash) in files.iter().filter(|(out, _)| !baseline.files.contains_key(*out) && is_public_address(out)) {
        arrived.entry(hash.as_str()).or_default().push(out.as_str());
    }
    let arrival = |out: &str| {
        let name = out.rsplit('/').next();
        let arrivals = arrived.get(baseline.files.get(out)?.as_str())?;
        arrivals.iter().min_by_key(|c| (c.rsplit('/').next() != name, **c)).map(|c| c.to_string())
    };
    // Where the page an old address forwarded to is served now, if anywhere.
    let stub_page = |out: &str| {
        let page = baseline.page_stubs.get(out)?;
        if files.contains_key(page) {
            return Some(page.clone());
        }
        written.get(page.as_str())?.iter().find_map(|src| current.source_to_output.get(*src)).cloned()
    };
    // A storage folder's address served what moss made there (a listing, or
    // the forward home), never a page. Read only where the record names no
    // source for it: a prebuilt record's HTML files, and forwards filed to the home page.
    let triple_pages: std::collections::HashSet<&str> = baseline.triples.iter().flatten().map(|t| t.url.as_str()).collect();
    // A draft gives its folder no page, so it does not make the folder more than storage.
    let published = current.published_source_to_output();
    let pages_now: Vec<&str> = published.keys().map(String::as_str).collect();
    let moss_made = |out: &str| {
        let Some(dir) = out.strip_suffix("/index.html") else { return false };
        crate::build::scan::classify::holds_only_storage(dir, &pages_now)
            && written.get(out).is_none_or(Vec::is_empty)
            && baseline.page_stubs.get(out).is_none_or(|to| to == "index.html")
            && !withheld.contains(out)
            && !triple_pages.contains(format!("{dir}/").as_str())
    };
    let mut removed: Vec<RemovedAddress> = vanished_outputs(baseline, current)
        .into_iter()
        .filter(|(out, _)| is_public_address(out) && !composes_to_served(out, &files) && !moss_made(out))
        // An address that became members-only still answers, for members.
        .filter(|(out, _)| !files.contains_key(&format!("{GATED_PREFIX}{out}")))
        .filter_map(|(out, is_page)| {
            let Some(srcs) = written.get(out) else {
                // An old address of a page that is still served is that page's.
                return stub_page(out).map(|to| RemovedAddress {
                    path: out.to_string(), reason: RemovalReason::Unexplained, moved_to: Some(to), source: None,
                });
            };
            let renamed = srcs.iter().filter_map(|src| current.source_to_output.get(*src)).find(|now| now.as_str() != out).cloned();
            // A page is matched by its source, never by bytes another page renders alike.
            let moved_to = if is_page { renamed } else { renamed.or_else(|| arrival(out)) };
            let reason = if withheld.contains(out) {
                RemovalReason::Withheld
            } else if moved_to.is_none() && !srcs.is_empty() && srcs.iter().all(|src| current.held_copies.contains(*src)) {
                RemovalReason::HeldCopy
            } else if moved_to.is_none() && !srcs.is_empty() && !srcs.iter().any(exists) {
                RemovalReason::AuthorRemoved
            } else {
                RemovalReason::Unexplained
            };
            // A record with no sources still names a file published as-is: one
            // in the folder at its address, such as an alias the build skipped.
            let source = srcs.first().map(|s| s.to_string())
                .or_else(|| (srcs.is_empty() && source_exists(out)).then(|| out.to_string()));
            Some(RemovedAddress { path: out.to_string(), reason, moved_to, source })
        })
        .collect();
    removed.extend(opened_addresses(&baseline.files, &files).into_iter().map(|path| RemovedAddress {
        path, reason: RemovalReason::Opened, moved_to: None, source: None,
    }));
    removed.sort_by(|a, b| a.path.cmp(&b.path));
    removed
}

/// The addresses `previous` held a members-only version of that `current`
/// serves with none: what was for members would be open to everyone.
pub fn opened_addresses(previous: &HashMap<String, String>, current: &HashMap<String, String>) -> Vec<String> {
    previous.keys()
        .filter(|gated| !current.contains_key(*gated))
        .filter_map(|gated| gated.strip_prefix(GATED_PREFIX))
        .filter(|address| current.contains_key(*address))
        .map(str::to_string)
        .collect()
}

/// What the folder scan reads `path` as, by its extension.
pub(crate) fn bucket(path: &str) -> ScanBucket {
    let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    crate::build::scan::classify::classify_extension(&ext)
}

/// Public HTML pages the baseline served that a tree with these `files` does
/// not, plus opened addresses, sorted: [`removed_addresses`] for an upload
/// that has no sources, where a served HTML file is the only sign of a page.
pub fn removed_public_paths(baseline: &PublishedSnapshot, files: &HashMap<String, String>) -> Vec<String> {
    let mut gone: Vec<String> = vanished_keys(&baseline.files, files)
        .filter(|out| is_public_address(out) && matches!(bucket(out), ScanBucket::Html))
        .map(str::to_string)
        .chain(opened_addresses(&baseline.files, files))
        .collect();
    gone.sort();
    gone
}

/// Did the output this page renders to change since the last publish?
///
/// Reads the *previous* output path for the page, not the current one, so a
/// page that moved (slug override, retitle) compares like for like instead of
/// looking unchanged against an empty slot.
fn output_moved(
    prev: &PublishedSnapshot,
    cur_files: &HashMap<String, String>,
    src: &str,
    cur_out: &str,
) -> bool {
    let prev_out = prev.source_to_output.get(src).map(String::as_str).unwrap_or(cur_out);
    if prev_out != cur_out {
        return true;
    }
    prev.files.get(prev_out) != cur_files.get(cur_out)
}

/// Outputs with no page behind them — variants, feeds, cards — counted only
/// when they actually changed.
fn changed_unmapped_outputs(
    prev: &PublishedSnapshot,
    cur_files: &HashMap<String, String>,
    cur_map: &HashMap<String, String>,
) -> u32 {
    let mapped: std::collections::HashSet<&str> = cur_map.values().map(String::as_str).collect();
    cur_files
        .iter()
        .filter(|(out, hash)| !mapped.contains(out.as_str()) && prev.files.get(*out) != Some(*hash))
        .count() as u32
}

/// Files only moss's service is sent that differ from the last publish: new,
/// changed or gone (a reply-to taken away is sent as its absence).
fn changed_service_files(prev: &PublishedSnapshot, current: &SiteHashes) -> u32 {
    let (Some(before), Some(now)) = (&prev.service_entries, &current.service_entries) else { return 0 };
    (upload_count_of(before, now) + vanished_keys(before, now).count()) as u32
}

#[cfg(test)]
#[path = "change_set_tests.rs"]
mod tests;
