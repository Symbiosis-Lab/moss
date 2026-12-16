//! Typestate manifest for the build lifecycle.
//!
//! `PendingManifest` accumulates artifact registrations during the render and
//! deferred processing phases. Calling [`PendingManifest::seal`] transitions it
//! to a [`SealedManifest`], which is the read-only deploy contract.
//!
//! The transition point is where the manifest invariant is checked:
//! every key in `blocking_keys` must also appear in `inner.files` OR
//! `inner.image_outputs`. Moving this check from per-site convention to a
//! single `seal()` call makes it impossible to deploy with a
//! partially-populated manifest.
//!
//! # Bucket semantics
//!
//! `inner.files` is always populated — it is the deploy wire manifest and every
//! registered artifact must reach the seta server. `HashBucket` controls only
//! which *additional* tracking set(s) receive the path (for stale-cleanup) and
//! whether `blocking_keys` is set (for HTML-page ordering). This is enforced
//! structurally in `register_with_hash`: the `inner.files` insert happens before
//! the match, so adding a new bucket variant cannot accidentally skip it.
//!
//! | Bucket           | `blocking_keys` | bucket set           |
//! |------------------|:---------------:|:--------------------:|
//! | `Files`          | yes             | —                    |
//! | `ImageOutputs`   | yes             | `image_outputs`      |
//! | `ImageVariants`  | no              | `image_outputs`      |
//! | `VideoOutputs`   | no              | `video_outputs`      |
//! | `NotebookOutputs`| no              | `notebook_outputs`   |
//!
//! (`inner.files` column omitted — it is always `yes` for every bucket.)
//!
//! The seal invariant is `blocking_keys ⊆ (files ∪ image_outputs)`.
//!
//! # History: three identical bugs closed by structural fix (2026-06-11)
//!
//! ImageOutputs (2026-05-15), ImageVariants (2026-05-15), and VideoOutputs
//! (2026-06-11) all had the same root cause: `inner.files.insert()` was an
//! opt-in per-bucket call that was easy to forget on new buckets. Each omission
//! caused the artifact to exist locally in `.moss/build.nosync/current/` but never reach
//! the seta server, producing 404s on the live site. The structural fix moves
//! `inner.files.insert()` unconditionally before the match statement so the
//! compiler enforces the invariant — a new bucket cannot skip deploy registration.

/// Reconstructs the published file set from the last deployed generation tree
/// when no publish record exists, so the resting change set carries a real
/// count instead of a blank. Owns the one entry point a seal calls.
pub mod backfill;
/// Publish-time classification of the hash state this module owns: which pages
/// the author added, edited or deleted since the last publish, and which moss
/// merely re-rendered. Pure — see its module docs for why it is not in `deploy`.
pub mod change_set;
/// What is LIVE — uid, URL and source path per page — read out of the publish
/// records for rename detection and duplicate-uid resolution. The record can be
/// withheld by a cloud provider, so "could not read it" is a value rather than
/// an empty map.
pub mod live_baseline;
/// Every root-relative `href`/`src` the emitted HTML asks for that this
/// manifest does not promise — a set difference nothing checked before.
/// Lives here because the sealed file set is what it reads; advisory only.
pub mod link_audit;
/// Durable record of what the last confirmed publish shipped, one per target
/// under `.moss/deploy/records/`. The other half of `change_set`'s diff.
pub mod published_record;
/// Selected-page input and required-output readiness projections for preview.
mod preview_readiness;
pub(crate) use preview_readiness::{proven_unresolved_source, required_page_outputs_present};
pub use preview_readiness::PreviewReadiness;
use preview_readiness::preview_readiness_for;
/// How `ship_phase` reads one entry's staged bytes: [`ShipSource`] and its accessors.
mod ship_source;
use ship_source::ShipSource;

use std::collections::{HashMap, HashSet};
use std::path::Path;

pub(crate) mod preview_originals;
pub(crate) mod public_output;
pub(crate) mod publish_view;
pub use publish_view::{last_publish_state, published_article, published_pages, gates, service_files, PublishState, PublishedPages, ServiceFiles};
#[cfg(any(test, feature = "test-fixtures"))]
pub use publish_view::{hold_back_for_tests, keep_articles_for_tests};

use crate::build::assets::paths::{compute_binary_hash, compute_manifest_generation_id};
use crate::types::content::{file_entry, SiteHashes};

// ---------------------------------------------------------------------------
// HashBucket
// ---------------------------------------------------------------------------

/// Which registration bucket an artifact belongs to.
///
/// The bucket controls both which field of [`SiteHashes`] receives the entry
/// and whether the path is added to `blocking_keys` (the stale-cleanup guard).
/// See the module-level bucket semantics table for the exact mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashBucket {
    /// Source-derived page artifacts: HTML, CSS, JS, XML, JSON, SVG.
    /// Tracking: `blocking_keys` (HTML-page ordering for stale-cleanup).
    Files,
    /// Generated sharing images (e.g., OG card PNGs), including deferred cards.
    /// Tracking: `image_outputs` (stale-cleanup) + `blocking_keys` (cleanup ownership).
    /// Distinct from `ImageVariants`: OG cards enter `blocking_keys` for cleanup;
    /// background `.webp` variants do not.
    ImageOutputs,
    /// Background-phase generated image variants (e.g., `.webp` from `run_image_conversion`).
    /// Tracking: `image_outputs` (stale-cleanup). NOT `blocking_keys` — stale-HTML
    /// cleanup must not treat these as HTML pages.
    ImageVariants,
    /// Transcoded video outputs (`.mp4`, `.thumb.jpg`).
    /// Tracking: `video_outputs` (stale-cleanup). NOT `blocking_keys`.
    VideoOutputs,
    /// Notebook render outputs (JupyterLite assets, viewer HTML, `.ipynb` copies).
    /// Tracking: `notebook_outputs` (stale-cleanup). NOT `blocking_keys`.
    NotebookOutputs,
}

// ---------------------------------------------------------------------------
// PendingManifest
// ---------------------------------------------------------------------------

/// Whether a newer render of the folder was admitted before this render's
/// background work finished. The asset walk then stops early and registers
/// nothing, and the site-files worker writes nothing, so such a render's
/// generation lacks them and must never be promoted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RenderOutcome {
    #[default]
    Complete,
    Superseded,
}

/// What the stage holds for a page a carry proof left in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StageBytes {
    /// The bytes the previous manifest's entry describes.
    Sealed,
    /// A newer render's final bytes: the slot pass reads them, and its receipt
    /// replaces the entry.
    Newer,
}

/// Mutable manifest accumulator for the render and deferred-processing phases.
///
/// Created from a `carry_forward` snapshot (the previous build's [`SiteHashes`]).
/// The four **output buckets** (`files`, `image_outputs`, `video_outputs`,
/// `notebook_outputs`) start as the carry-forward snapshot but are
/// **mark-and-sweep pruned** at [`seal`][PendingManifest::seal] — only entries
/// whose path was registered via `register*()` (or `apply_message`) during this
/// build survive. The previous attempt at this invariant relied on the
/// on-disk stale-cleanup pass; that pass walks the output tree and cannot
/// reach into the in-memory `files` map, so orphan entries (e.g., from a
/// slug rename) leaked into successive `hashes.json` writes and broke
/// deploy with `"Manifest claims '<path>' exists but it's missing on disk."`
///
/// The **cache fields** (`sources`, `builder_fingerprint`)
/// carry forward without sweeping — they belong to a separate concern
/// (change detection across builds) and are written/updated by other paths.
/// Their cross-build consistency is out of scope for `PendingManifest`; a
/// followup will split `SiteHashes` into a proper cache vs. manifest pair.
///
/// `source_to_output` and `page_meta` are fully cleared on construction (see `new`).
///
/// Not [`Clone`] — exclusive ownership enforces that only one writer accumulates
/// into the manifest at a time. Call [`seal`][PendingManifest::seal] to finalize.
#[derive(Debug)]
pub struct PendingManifest {
    inner: SiteHashes,
    input_evidence: Option<crate::build::cloud_ledger::InputEvidence>,
    preview_embeds: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
    preview_uses_places: bool,
    preview_originals: std::collections::BTreeMap<String, Option<String>>,
    /// Variant URLs promised that this build will never encode.
    never_made: std::collections::BTreeSet<String>,
    /// Whether a page this build rendered is restricted to members.
    restricts_pages: bool,
    /// Where the process's problems stood when this build began; see [`SealedManifest::note_problems`].
    problems_at_entry: crate::build::cli_output::ProblemMark,
    /// Redirect stub output → the page it forwards to, for each old address of
    /// one of the author's pages.
    page_stubs: std::collections::BTreeMap<String, String>,
    /// Link cards this build showed with no entry in the folder.
    waiting_link_cards: std::collections::BTreeSet<String>,
    unlinked_folders: Vec<crate::build::scan::sort_inference::UnlinkedFolder>,
    /// Paths that the blocking phase generated. Must be a subset of
    /// `(inner.files ∪ inner.image_outputs)` at seal time (the manifest invariant).
    /// Consumed by stale-HTML cleanup (C1–C4).
    blocking_keys: HashSet<String>,
    /// Output-bucket paths registered during this build (mark set). At seal
    /// time, the four output buckets are pruned to retain only keys in this
    /// set. Populated unconditionally by `register_with_hash`; outside the
    /// struct it is visible only through the refusal in
    /// [`attach_final_bytes`][PendingManifest::attach_final_bytes]. See module
    /// docs for the rationale.
    touched: HashSet<String>,
    /// The PREVIOUS build's `source_to_output`, kept because `new` clears the
    /// live one. Read by [`carry_forward_deferred_page`], which is the only way
    /// to name the output of a page this build could not read — the mark-and-
    /// sweep is otherwise unconditional, and a page that emitted nothing is
    /// indistinguishable from a page that was deleted.
    ///
    /// [`carry_forward_deferred_page`]: PendingManifest::carry_forward_deferred_page
    carried_source_to_output: HashMap<String, String>,
    /// The PREVIOUS build's `page_meta`, kept for the same reason as
    /// `carried_source_to_output` (which `new` also clears the live copy of):
    /// [`carry_forward_deferred_page`] needs a deferred page's title/date from
    /// somewhere, and this build never parsed the file that would normally
    /// provide them.
    ///
    /// [`carry_forward_deferred_page`]: PendingManifest::carry_forward_deferred_page
    carried_page_meta: HashMap<String, crate::types::content::PageMeta>,
    /// The PREVIOUS build's page-source hashes — every markdown entry in
    /// `inner.sources`. Read by [`carry_forward_page_source`] for pages this
    /// build never read.
    ///
    /// Projecting through the previous `source_to_output` keys, as this once
    /// did, excluded SLOT-ONLY sources — `footer.md` and its per-language
    /// siblings register a hash and deliberately no mapping. They dropped out
    /// of `sources` on the first warm build and stayed out, after which every
    /// sweep pass read each footer as a file with no baseline entry, i.e. a
    /// CREATE, and dispatched a full rebuild that could not clear it
    /// (riverbend, 2026-08-20).
    ///
    /// [`carry_forward_page_source`]: PendingManifest::carry_forward_page_source
    carried_page_sources: HashMap<String, crate::build::types::SourceMetadata>,
    /// Page source paths whose hash THIS build registered (freshly read) or
    /// carried forward. Two jobs, both about keeping `sources` and
    /// `source_to_output` covering the same page set:
    ///
    /// 1. `replace_sources` (the deferred asset walk's bulk overwrite) restores
    ///    these entries — the walk `continue`s past markdown, so its map has no
    ///    page entries and its stale-prune would drop every one of them.
    /// 2. `seal` drops the previous build's page entries that are NOT in here,
    ///    which is exactly the set of deleted pages.
    page_sources: HashSet<String>,
    /// Outputs a producer could not verify (an I/O error that was not a
    /// positive `NotFound`), keyed by path with the error that stopped it. A
    /// generation carrying any of these is withheld — see
    /// `ship::ShipVerdict`.
    unverified: std::collections::BTreeMap<String, String>,
    /// Output path → (the entry it was derived as, its derivation key). A key
    /// describes the bytes it was bound to and goes with them: `seal` keeps it
    /// only while the path is still registered as that entry.
    derivations: HashMap<String, (String, String)>,
    /// Outputs the render declared and a background worker writes. One this
    /// build never wrote is unverified at seal: the previous build's entry
    /// would otherwise drop out of the generation, and publishing it would
    /// take the file off the site.
    promised: std::collections::BTreeSet<String>,
    /// See [`RenderOutcome`].
    outcome: RenderOutcome,
    /// The article map this render built, which its generation's publish reads
    /// (`ArticleMap::from_generation`).
    articles: Option<std::sync::Arc<crate::build::scan::article_map::ArticleMap>>,
    /// The same bytes as `articles`, already on disk under a name only this
    /// render holds.
    articles_link: Option<std::path::PathBuf>,
    /// What only moss's service is sent, kept beside the generation and never
    /// in it (`publish_view::service_files`). `None` leaves the record as it is.
    service: Option<std::sync::Arc<publish_view::ServiceFiles>>,
    /// The gate of each gated file, kept beside the generation like `service`
    /// (`publish_view::gates`).
    gates: crate::build::emit::members::Gates,
    /// Output path → how `ship_phase` should resolve these staged bytes, for
    /// entries where a producer already knows more than "read `stage_dir`".
    /// Every entry inserted here is immutable, a [`ShipSource::Cas`] or a
    /// [`ShipSource::Held`] — `Fingerprint` is stamped only after seal — but
    /// the field lives on `PendingManifest` rather than only on
    /// `SealedManifest` because [`seal`][PendingManifest::seal] carries it
    /// straight into the sealed manifest's own map of the same name.
    ///
    /// Three producers fill it: the background workers, through
    /// [`apply_message`][PendingManifest::apply_message] (the deferred-asset
    /// walk, image and video encodes), the slot pass, through
    /// [`attach_final_bytes`][PendingManifest::attach_final_bytes] (this
    /// build's HTML pages), and the derived outputs (sitemap, feed, `llms.txt`,
    /// previews), through `register_held`. The last registration of a path
    /// wins, its source included — see `register_with_hash`.
    ///
    /// In-memory only — deliberately not a field of `SiteHashes`/`hashes.json`.
    /// `ship_phase` reads a `Cas` or `Held` entry (`SealedManifest::staged_oid`
    /// / `held_bytes`) from its immutable source instead of the mutable
    /// `stage_dir` path, closing the race where a concurrent build rewrites a
    /// path between this build sealing its hash and shipping its bytes. An
    /// entry with no source here ships from `stage_dir` exactly as before.
    ship_sources: HashMap<String, ShipSource>,
    /// Rendered pages not yet written to the stage, by output path. The slot
    /// pass takes them and writes each page once, final bytes only; a later
    /// registration of the same path drops its entry, since that writer put its
    /// own bytes in the stage.
    unwritten_pages: std::collections::BTreeMap<String, String>,
    /// Pages registered by a carry proof and not registered again since, by what
    /// their stage bytes are. See [`carried_pages`][Self::carried_pages].
    carried_pages: std::collections::BTreeMap<String, StageBytes>,
    /// `Some` once the preview serves this render
    /// ([`note_shown`][Self::note_shown]): the keys registered after that with
    /// an entry other than the one they had, which are the bytes that landed
    /// after the show. `None` for a render never shown.
    late: Option<HashSet<String>>,
}

/// Is this `SiteHashes.sources` key in the page half?
///
/// The page half is NOT `source_to_output`'s key set — a slot-only source is a
/// page source with no output. The extension is the property that does
/// separate the halves: the deferred asset walk that owns the other half never
/// inserts markdown.
pub(crate) fn is_page_source_key(src: &str) -> bool {
    src.rsplit_once('.')
        .is_some_and(|(_, ext)| crate::build::incremental_gates::is_markdown_extension(ext))
}

// The vault-config/theme sources read synchronously alongside pages —
// `.moss/theme/style.css` and `.moss/theme/script.js` in
// `render::blocking::generate_blocking_content`, `.moss/config.toml` and
// `.moss/places.toml` in `build_inner` (`pipeline.rs`) — never through the
// deferred asset walk (`media/pipeline.rs`).
//
// This is a CHECKED SUBSET of `scan::classify::MOSS_INTERNAL_ALLOWLIST`, not
// a derived copy of it and not a second independent list: every key below
// must name a path the allowlist also admits into the editor's `.moss/` view
// (`synchronous_config_source_keys_are_covered_by_the_moss_internal_allowlist`,
// manifest_tests.rs, fails if the two drift), but the allowlist cannot be
// used directly as this list. Its `.moss/theme` entry is a *directory* —
// admitting every path under it would also admit theme fonts and textures,
// which the deferred asset walk hashes, not this synchronous read; the
// per-key extension check `is_page_source_key` already exists for pages
// precisely because a directory-shaped membership test cannot tell
// "read now" from "read later" on its own. Each key here also needs its own
// `register_page_source_hash` call — the list is inert without one.
pub(crate) const CONFIG_TOML_SOURCE_KEY: &str = ".moss/config.toml";
pub(crate) const PLACES_TOML_SOURCE_KEY: &str = ".moss/places.toml";
pub(crate) const USER_CSS_SOURCE_KEY: &str = ".moss/theme/style.css";
pub(crate) const USER_JS_SOURCE_KEY: &str = ".moss/theme/script.js";

/// [`CONFIG_TOML_SOURCE_KEY`], [`PLACES_TOML_SOURCE_KEY`],
/// [`USER_CSS_SOURCE_KEY`] and [`USER_JS_SOURCE_KEY`] together, for
/// [`is_reload_tracked_source_key`].
pub(crate) const SYNCHRONOUS_CONFIG_SOURCE_KEYS: &[&str] = &[
    CONFIG_TOML_SOURCE_KEY,
    PLACES_TOML_SOURCE_KEY,
    USER_CSS_SOURCE_KEY,
    USER_JS_SOURCE_KEY,
];

/// Is this `SiteHashes.sources` key one `compute_source_change_set`'s
/// modified-diff may trust?
///
/// A markdown page, or one of [`SYNCHRONOUS_CONFIG_SOURCE_KEYS`] — the two
/// populations `register_page_source_hash` writes synchronously, before the
/// deferred asset walk runs, which is what makes the diff race-free. Every
/// other `sources` entry (images, and any other css/toml/yaml/json the
/// generic passthrough walk happens to hash) is written by that walk, whose
/// timing `is_page_source_key`'s doc comment already explains is unsafe here.
pub(crate) fn is_reload_tracked_source_key(src: &str) -> bool {
    is_page_source_key(src) || SYNCHRONOUS_CONFIG_SOURCE_KEYS.contains(&src)
}

impl PendingManifest {
    /// A newer render superseded this one's background work; it must not promote.
    pub(crate) fn mark_superseded(&mut self) {
        self.outcome = RenderOutcome::Superseded;
    }

    pub(crate) fn record_output_collisions(&mut self, messages: Vec<String>) {
        for message in &messages {
            crate::build::cli_output::log_warn_problem!("{}", message);
        }
        self.inner.output_collisions.extend(messages);
    }

    /// Create a new pending manifest seeded with the previous build's hashes.
    ///
    /// Pass [`SiteHashes::default()`] for first builds.
    ///
    /// `source_to_output` is cleared on construction (NOT carried forward).
    /// Every build's HTML write loop re-registers every live document, so the
    /// only way for a stale entry to persist would be for a deleted source's
    /// mapping to leak into the next manifest. Pruning at construction enforces
    /// "source_to_output reflects only this build's live documents" as a hard
    /// invariant. Drain-time consumers compare against `previous_hashes` (the
    /// PRIOR build's on-disk manifest, loaded fresh by `load_previous_hashes`),
    /// which is unaffected by this clear.
    ///
    /// The other four output buckets (`files`, `image_outputs`, `video_outputs`,
    /// `notebook_outputs`) are NOT cleared here — they carry forward so a page
    /// this build could not read can re-register its previous entry
    /// ([`carry_forward_deferred_page`][PendingManifest::carry_forward_deferred_page]).
    /// They are mark-and-sweep pruned at [`seal`][PendingManifest::seal] using
    /// the `touched` mark set, so the on-disk manifest written via
    /// `SealedManifest::write_to_disk` contains only this build's emissions.
    /// Until then they also hold the pages of deleted sources, which is why
    /// the sitemap reads [`pages_registered`][PendingManifest::pages_registered]
    /// instead.
    pub fn new(carry_forward: SiteHashes) -> Self {
        let mut inner = carry_forward;
        inner.output_collisions.clear();
        for meta in inner.sources.values_mut() {
            meta.stat = meta.stat.without_unsettled_zero_stamps(inner.captured_at);
        }
        // THIS build's racily-clean clock, not the carried-forward one: the
        // sweep compares file mtimes against the moment hashing began, and a
        // stale capture time would mark nothing suspect ever again.
        inner.captured_at = crate::build::stat::recording_clock();
        // Only this build's own record may vouch for what this build read.
        inner.build_inputs = None;
        inner.held_copies.clear();
        inner.render_id = Some(uuid::Uuid::new_v4().simple().to_string());
        let carried_source_to_output = std::mem::take(&mut inner.source_to_output);
        let carried_page_meta = std::mem::take(&mut inner.page_meta);
        let derivations = std::mem::take(&mut inner.derivations)
            .into_iter()
            .filter_map(|(path, key)| inner.files.get(&path).map(|entry| (path, (entry.clone(), key))))
            .collect();
        let carried_page_sources: HashMap<String, crate::build::types::SourceMetadata> = inner
            .sources
            .iter()
            .filter(|(src, _)| is_page_source_key(src))
            .map(|(src, meta)| (src.clone(), meta.clone()))
            .collect();
        Self {
            inner,
            input_evidence: None,
            preview_embeds: std::collections::BTreeMap::new(),
            preview_uses_places: false,
            restricts_pages: false,
            problems_at_entry: Default::default(),
            page_stubs: Default::default(),
            waiting_link_cards: Default::default(),
            unlinked_folders: Vec::new(),
            preview_originals: std::collections::BTreeMap::new(),
            never_made: std::collections::BTreeSet::new(),
            blocking_keys: HashSet::new(),
            touched: HashSet::new(),
            late: None,
            carried_source_to_output,
            carried_page_meta,
            carried_page_sources,
            page_sources: HashSet::new(),
            unverified: std::collections::BTreeMap::new(),
            derivations,
            promised: std::collections::BTreeSet::new(),
            outcome: RenderOutcome::Complete,
            articles: None,
            articles_link: None,
            service: None,
            gates: Default::default(),
            ship_sources: HashMap::new(),
            unwritten_pages: std::collections::BTreeMap::new(),
            carried_pages: Default::default(),
        }
    }

    /// Construct a render attempt with its existing input-read evidence.
    pub fn for_build(carry_forward: SiteHashes, evidence: crate::build::cloud_ledger::InputEvidence) -> Self {
        Self { input_evidence: Some(evidence), ..Self::new(carry_forward) }
    }

    /// See [`SiteHashes::render_id`].
    pub(crate) fn render_id(&self) -> Option<&str> {
        self.inner.render_id.as_deref()
    }

    pub(crate) fn input_evidence(&self) -> Option<crate::build::cloud_ledger::InputEvidence> {
        self.input_evidence.clone()
    }

    pub(crate) fn set_preview_dependencies(
        &mut self,
        embeds: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
        uses_places: bool,
    ) {
        self.preview_embeds = embeds;
        self.preview_uses_places = uses_places;
    }

    /// Record that this build restricted at least one page to members.
    pub(crate) fn mark_restricts_pages(&mut self) {
        self.restricts_pages = true;
    }

    /// Record that `stub` is an old address of the author's page at `page`.
    pub(crate) fn register_page_stub(&mut self, stub: &str, page: &str) {
        self.page_stubs.insert(stub.to_string(), page.to_string());
    }

    /// Record the link cards this build showed with no entry in the folder.
    pub(crate) fn note_waiting_link_cards(&mut self, urls: Vec<String>) {
        self.waiting_link_cards.extend(urls);
    }

    pub(crate) fn note_unlinked_folders(&mut self, folders: Vec<crate::build::scan::sort_inference::UnlinkedFolder>) {
        self.unlinked_folders = folders;
    }

    /// Record that `rel_path`'s output could not be verified this build.
    pub(crate) fn mark_unverified(&mut self, rel_path: String, detail: String) {
        self.unverified.insert(rel_path, detail);
    }

    /// Expect a background worker to register `path` before the seal.
    pub(crate) fn promise(&mut self, path: &crate::build::served_path::ServedPath) {
        self.promised.insert(path.as_str().to_string());
    }

    pub(crate) fn record_articles(&mut self, articles: std::sync::Arc<crate::build::scan::article_map::ArticleMap>, link: Option<std::path::PathBuf>) {
        self.articles = Some(articles);
        self.articles_link = link;
    }

    /// Record the gate of each gated file, which a publish declares to the host.
    pub(crate) fn record_gates(&mut self, gates: crate::build::emit::members::Gates) {
        self.gates = gates;
    }

    pub(crate) fn record_service_files(&mut self, files: publish_view::ServiceFiles) {
        self.service = Some(std::sync::Arc::new(files));
    }

    /// Keep a page's already-published HTML alive when this build could not read
    /// its source.
    ///
    /// A cloud-evicted page emits nothing, so it never reaches
    /// `register_with_hash` and the mark-and-sweep reads it as deleted — at
    /// which point three separate passes remove it: `AssetWalkTally::prune`
    /// drops the hash, `seal` prunes the bucket, and `remove_stale_files`
    /// unlinks the file. The page 404s, and because `sealed.files()` is what
    /// deploy uploads, **publishing while a page is offline un-publishes it.**
    ///
    /// Re-registering the previous build's own entry is what makes the deferral
    /// honest: the page is still live and still served, moss simply could not
    /// re-derive it this time. The source→output name is the previous build's,
    /// which is the only place it exists — this build never parsed the file.
    ///
    /// `source_rel` is project-relative, matching `register_source_mapping`'s
    /// key domain. Returns the output key when one was reinstated, and `None`
    /// when the page has no published output to protect (a first build, or a
    /// page that has never rendered) — in which case there is nothing to lose.
    ///
    /// **Covers the page, not its satellites.** An OG card is a second output of
    /// the same source, and `source_to_output` is a one-to-one map; carrying the
    /// card forward too needs the multimap that `register_source_mapping`
    /// already documents as a prerequisite. Until then a deferred page's social
    /// card 404s for one build cycle and returns when the page does.
    pub fn carry_forward_deferred_page(&mut self, source_rel: &str) -> Option<String> {
        let key = self.carried_source_to_output.get(source_rel)?.clone();
        let entry = self.inner.files.get(&key)?.clone();
        self.register_with_hash(key.clone(), &entry, HashBucket::Files, None);
        // The mapping describes what is being served, and this page still is.
        self.inner.source_to_output.insert(source_rel.to_string(), key.clone());
        // Carry the title/date too, or the page keeps its URL but drops out of
        // every nav menu and listing page that reads `page_meta` — the exact
        // gap this build's own failure to read the source would otherwise
        // leave. Best-effort: an old manifest sealed before this field existed
        // has nothing to carry, and the page simply has no nav/listing entry
        // until a build that can read it runs — no worse than before this field.
        if let Some(meta) = self.carried_page_meta.get(source_rel) {
            self.inner.page_meta.insert(source_rel.to_string(), meta.clone());
        }
        if let Some(evidence) = &self.input_evidence {
            evidence.retained(&evidence.root_path().join(source_rel));
        }
        Some(key)
    }

    /// Register an artifact by computing its xxHash3 and routing it to the
    /// appropriate bucket(s) according to [`HashBucket`] semantics.
    ///
    /// `bytes` is the raw artifact content. The caller is responsible for
    /// writing the file to disk before (or after) calling this method —
    /// `register` only updates the in-memory manifest.
    ///
    /// `rel_path` is `&ServedPath` (not `String`) so the manifest cannot
    /// receive a non-normalized path. This is the public chokepoint that
    /// makes the deploy-time canonicalize match what's on disk regardless
    /// of source case. See `build::served_path` for design.
    pub fn register(&mut self, rel_path: &crate::build::served_path::ServedPath, bytes: &[u8], bucket: HashBucket) {
        // Under a mount a stylesheet or page ships with its URLs prefixed, and
        // the manifest records what ships. At the root nothing here changes.
        let mount = self.mount();
        let hash = if mount.is_root() {
            compute_binary_hash(bytes)
        } else {
            crate::build::ship::shipped_hash(rel_path.as_str(), &mount, bytes)
        };
        self.register_with_hash(rel_path.as_str().to_string(), &hash, bucket, None);
    }

    /// [`register`][Self::register] a rendered page and leave its stage write to
    /// the slot pass, which takes it with [`take_unwritten_pages`][Self::take_unwritten_pages].
    pub(crate) fn register_unwritten_page(&mut self, rel_path: &crate::build::served_path::ServedPath, html: String) {
        self.register(rel_path, html.as_bytes(), HashBucket::Files);
        self.unwritten_pages.insert(rel_path.as_str().to_string(), html);
    }

    /// [`register_hashed`][Self::register_hashed] a page the render left in place,
    /// remembering what its stage bytes are.
    pub(crate) fn register_carried_page(&mut self, rel_path: &crate::build::served_path::ServedPath, hash: &str, stage: StageBytes) {
        self.register_hashed(rel_path, hash, HashBucket::Files);
        self.carried_pages.insert(rel_path.as_str().to_string(), stage);
    }

    /// Carried pages whose stage bytes `hash` describes, with that entry, for the
    /// slot pass to vouch for without reading them.
    pub(crate) fn carried_pages(&self) -> std::collections::BTreeMap<String, String> {
        self.carried_pages
            .iter()
            .filter(|(_, stage)| **stage == StageBytes::Sealed)
            .filter_map(|(path, _)| Some((path.clone(), self.inner.files.get(path)?.clone())))
            .collect()
    }

    /// Carried pages of [`StageBytes::Newer`] no receipt has replaced the entry of.
    pub(crate) fn rereads_left(&self) -> impl Iterator<Item = &String> {
        self.carried_pages.iter().filter(|(_, stage)| **stage == StageBytes::Newer).map(|(path, _)| path)
    }

    pub(crate) fn take_unwritten_pages(&mut self) -> std::collections::BTreeMap<String, String> {
        std::mem::take(&mut self.unwritten_pages)
    }

    /// Mark the moment the preview starts serving this render. The slot pass
    /// has written the rendered pages by then, so every key registered so far
    /// is bytes on disk; from here on a registration that changes a key's
    /// entry is recorded as landing late.
    pub(crate) fn note_shown(&mut self) {
        debug_assert!(self.unwritten_pages.is_empty(), "a page shown before the slot pass wrote it");
        self.late = Some(HashSet::new());
    }

    /// Apply a manifest registration from a pre-computed xxHash3 hex digest.
    ///
    /// Coordinator-only escape hatch: the `ManifestCoordinator` owns the
    /// `PendingManifest` exclusively and receives `EmitMessage`s that already
    /// carry a pre-computed hash (the background worker computed it before
    /// sending). This method is NOT part of the public API — use
    /// [`register`][PendingManifest::register] everywhere else.
    ///
    /// `oid` is `Some` only when the sender already knows the CAS object
    /// backing these exact staged bytes (the deferred-asset walk and the image
    /// and video encodes); see `ship_sources`.
    pub(crate) fn apply_message(&mut self, rel_path: String, hash: &str, bucket: HashBucket, oid: Option<String>) {
        self.register_with_hash(rel_path, hash, bucket, oid);
    }

    /// Bulk-replace the change-detection cache (`SiteHashes::sources`) with
    /// the map produced by this build's deferred-asset walk, and with it the
    /// address each of those files was published at.
    ///
    /// `sources` is **cache state**, not output state — it records
    /// `(source_path, SourceMetadata)` so the next build can skip re-hashing
    /// unchanged files. It is NOT subject to mark-and-sweep at `seal()`.
    ///
    /// Coordinator-only escape hatch (same access pattern as `apply_message`):
    /// in a build, `ManifestCoordinator::run_until_drained` calls it on
    /// `EmitMessage::SourcesReplace`; tests call it to stand in for the walk.
    ///
    /// **Page entries survive the replacement.** The walk `continue`s past
    /// markdown, so the map it sends carries no page hashes and its own
    /// stale-prune (`media/pipeline.rs`, against the walk's key set) would drop
    /// the ones `register_page_source_hash` just wrote. Re-inserting them here
    /// keeps the fix inside the type that owns the invariant, rather than
    /// asking the asset walk to know about pages.
    /// Outputs recorded for a page source (a notebook's copy, which the
    /// render phase places) survive this replacement.
    pub(crate) fn replace_sources(&mut self, sources: HashMap<String, crate::build::types::SourceMetadata>, asset_outputs: HashMap<String, String>) {
        let page_outputs: Vec<(String, String)> = self
            .page_sources
            .iter()
            .filter_map(|k| self.inner.asset_outputs.get(k).map(|o| (k.clone(), o.clone())))
            .collect();
        self.inner.asset_outputs = asset_outputs;
        self.inner.asset_outputs.extend(page_outputs);
        let pages: Vec<(String, crate::build::types::SourceMetadata)> = self
            .page_sources
            .iter()
            .filter_map(|k| self.inner.sources.get(k).map(|m| (k.clone(), m.clone())))
            .collect();
        self.inner.sources = sources;
        self.inner.sources.extend(pages);
    }

    /// Record that the folder file `source` was published at `out`.
    pub(crate) fn record_asset_output(&mut self, source: &str, out: &str) {
        self.inner.record_output(source, out);
    }

    /// Register a source-path → output-path mapping for a markdown page.
    ///
    /// Lets future consumers answer "what output did this source produce?"
    /// without re-deriving slug rules, language-suffix stripping, frontmatter
    /// `url:` overrides, or page_map promotion. Used by the file watcher's
    /// rename-hint resolver — see `build::watch::build_rebuild_event_with_renames`.
    ///
    /// Call this from the HTML write loop in `render::blocking` for every
    /// `ParsedDocument` whose `source_path` is `Some` (skip synthetic pages).
    ///
    /// `source_path` legitimately keeps source case (it's a key for lookup
    /// from a source path back to its output). `served_path` is `&ServedPath`
    /// so the right-hand value matches what's on disk after slug normalization.
    ///
    /// **Invariant: one source → one output.** Callers must not register the
    /// same source twice in one build; duplicate keys silently last-write-win
    /// here. The slug-change pairing in `build_rebuild_event_with_renames`
    /// assumes this — if a single source ever produces multiple outputs
    /// (paginated archives, per-tag variants), `source_to_output` must move to
    /// a multimap and the pairing loop in `watch.rs` must change in lockstep.
    pub fn register_source_mapping(&mut self, source_path: String, served_path: &crate::build::served_path::ServedPath) {
        self.inner.source_to_output.insert(source_path, served_path.as_str().to_string());
    }

    /// Register a page's title/date, keyed identically to
    /// [`register_source_mapping`][PendingManifest::register_source_mapping].
    ///
    /// Call this everywhere `register_source_mapping` is called for a real
    /// (non-synthetic) page — see `SiteHashes::page_meta` for why it exists
    /// and `carry_forward_deferred_page` for the other writer.
    pub fn register_page_meta(&mut self, source_path: String, meta: crate::types::content::PageMeta) {
        self.inner.page_meta.insert(source_path, meta);
    }

    /// Record the sources held back as a drive's copy, for the publish gate.
    pub fn register_held_copies(&mut self, sources: impl IntoIterator<Item = String>) {
        self.inner.held_copies.extend(sources);
    }

    /// Record a page's raw-source-byte hash, keyed identically to
    /// [`register_source_mapping`][PendingManifest::register_source_mapping].
    ///
    /// The pair (`sources`, `source_to_output`) is what publish-time
    /// classification diffs: `source_to_output` says a page exists, `sources`
    /// says whether the author changed it. **Call these two in lockstep.** A
    /// page with a mapping and no hash has no previous hash to compare against,
    /// so the classifier can only read it as added or deleted — and on a
    /// watch-loop rebuild, where most of a large site is skipped, that renders
    /// as "400 deleted". See `carry_forward_page_source` for the skip paths.
    ///
    /// `sources` is asset-only otherwise: the deferred asset walk skips markdown
    /// before it ever inserts. This is the only writer of page entries.
    pub fn register_page_source_hash(&mut self, source_path: String, meta: crate::build::types::SourceMetadata) {
        if let Some(evidence) = &self.input_evidence {
            evidence.read(&evidence.root_path().join(&source_path), meta.hash.clone());
        }
        self.page_sources.insert(source_path.clone());
        self.inner.sources.insert(source_path, meta);
    }

    /// Carry a page's source hash forward from the previous manifest, for a
    /// page this build neither read nor replayed because the cloud deferred it.
    /// Its bytes are unknown, so the last recorded hash stands until a build
    /// can read them.
    ///
    /// `source_rel` is project-relative, matching `register_source_mapping`'s
    /// key domain. Returns `None` when the previous manifest has no hash for
    /// this page (a first build, or one that predates page hashing), which
    /// leaves the page unclassifiable rather than misclassified — see the
    /// hash-carry-gap valve in `deploy::change_set`.
    pub fn carry_forward_page_source(&mut self, source_rel: &str) -> Option<()> {
        let meta = self.carried_page_sources.get(source_rel)?.clone();
        if let Some(evidence) = &self.input_evidence {
            evidence.known_unchanged(&evidence.root_path().join(source_rel), meta.hash.clone());
        }
        self.page_sources.insert(source_rel.to_string());
        self.inner.sources.insert(source_rel.to_string(), meta);
        Some(())
    }

    /// Record the `.moss/` inputs measured before this build read any of them,
    /// with this build's options over `carried_env`, the record of the pages
    /// this build carried; [`seal`][PendingManifest::seal] adds the
    /// environment this process read. `None` leaves the manifest proving
    /// nothing.
    pub(crate) fn set_build_inputs(
        &mut self,
        inputs: Option<crate::build::inputs::BuildInputs>,
        carried_env: Option<std::collections::BTreeMap<String, String>>,
        problems_at_entry: crate::build::cli_output::ProblemMark,
    ) {
        self.problems_at_entry = problems_at_entry;
        self.inner.build_inputs = inputs.map(|mut inputs| {
            let options = std::mem::take(&mut inputs.env);
            inputs.env = carried_env.unwrap_or_default().into_iter().chain(options).collect();
            inputs
        });
    }

    /// What the render was as of: its day, and whether its output is
    /// complete; see [`BuildInputs`](crate::build::inputs::BuildInputs).
    pub(crate) fn set_render_facts(&mut self, day: crate::build::inputs::BuildDay, complete: bool) {
        if let Some(inputs) = self.inner.build_inputs.as_mut() {
            inputs.day = Some(day);
            inputs.complete = complete;
        }
    }

    /// Set the plugin and builder fingerprints on the pending manifest. These
    /// flow through to the `SealedManifest::write_to_disk` output so the next
    /// build's `load_previous_hashes` can detect plugin/builder changes.
    ///
    /// Before this, the fingerprints were set on `site_result.hashes` and
    /// `deferred.site_hashes`, then written to `hashes.json` by the legacy
    /// on-disk fallback in `media/pipeline.rs::copy_deferred_assets`. With
    /// the fallback gone, the only writer is the seal+persist task, so the
    /// fingerprints must reach the pending manifest before it's sealed.
    pub fn set_builder_fingerprint(&mut self, builder_fingerprint: Option<String>) {
        self.inner.builder_fingerprint = builder_fingerprint;
    }

    /// Record the site URL this build resolved. Every page head, feed, and
    /// qr/*.svg embeds it, so the deploy guard compares this against the
    /// URL a publish would use NOW and rebuilds on mismatch.
    pub fn set_site_url(&mut self, url: &str) {
        self.inner.site_url = Some(url.to_string());
    }

    /// The site URL recorded by [`set_site_url`][Self::set_site_url].
    pub(crate) fn site_url(&self) -> Option<&str> {
        self.inner.site_url.as_deref()
    }

    /// See [`SiteHashes::mount`].
    pub(crate) fn mount(&self) -> crate::build::site_meta::mount::Mount {
        self.inner.mount()
    }

    /// Snapshot the accumulated hashes before the background phase seals them.
    pub(crate) fn hashes_clone(&self) -> SiteHashes { self.inner.clone() }

    pub(crate) fn blocking_keys(&self) -> &HashSet<String> { &self.blocking_keys }

    /// Read-only access to the accumulated `files` map — this build's
    /// registrations AND, until `seal` sweeps them, every entry the previous
    /// build left, including the pages of sources deleted since. To list what
    /// this build serves, use [`pages_registered`][Self::pages_registered].
    pub(crate) fn files(&self) -> &HashMap<String, String> {
        &self.inner.files
    }

    /// The `.html` pages this build has registered so far, whether rendered or
    /// deliberately carried (an unchanged page, a page still in the cloud) —
    /// never a leftover of the previous build. What `sitemap.xml` is built from.
    pub(crate) fn pages_registered(&self) -> impl Iterator<Item = &String> {
        self.touched.iter().filter(|k| k.ends_with(".html"))
    }

    /// This build wrote or carried `key` — unlike `files()`, never a leftover.
    pub(crate) fn is_registered(&self, key: &str) -> bool {
        self.touched.contains(key)
    }

    /// This build wrote or carried something under the folder `prefix` (ends
    /// in `/`) besides the folder's own front page.
    pub(crate) fn has_registered_under(&self, prefix: &str) -> bool {
        let front = format!("{prefix}index.html");
        self.touched.iter().any(|k| k.starts_with(prefix) && *k != front)
    }

    /// Read-only access to the accumulated `source_to_output` map.
    ///
    /// Used by `generate_blocking_content`'s post-emission debug-assert that
    /// catches missed registration — if a future HTML emission path emits
    /// for a `ParsedDocument` with `source_path: Some` but forgets to call
    /// `register_source_mapping`, this is how we'd detect it.
    pub(crate) fn source_to_output(&self) -> &HashMap<String, String> {
        &self.inner.source_to_output
    }

    /// The page source paths this build hashed or carried forward. Read by
    /// `generate_blocking_content`'s post-emission debug-assert, which checks
    /// that this set and `source_to_output`'s key set are the same — the
    /// lockstep invariant `register_page_source_hash` documents.
    pub(crate) fn page_sources(&self) -> &HashSet<String> {
        &self.page_sources
    }

    /// Read-only access to the accumulated `notebook_outputs` set.
    ///
    /// Read by `build_inner`'s stale-HTML sweep, which must not delete a
    /// JupyterLite asset carried forward from the previous build before
    /// `run_notebook_processing` has re-registered it.
    pub(crate) fn notebook_outputs(&self) -> &HashSet<String> {
        &self.inner.notebook_outputs
    }

    /// Re-mark the previous build's notebook outputs, for a build whose notebook
    /// run was cancelled before it produced any.
    ///
    /// Cancellation is not deletion, but `seal`'s mark-and-sweep drops every
    /// carry-forward key this build did not re-register, and the post-seal staging
    /// sweep then unlinks the files — so a folder switch mid-build would take a live
    /// JupyterLite bundle off the published site. Entries go back verbatim rather
    /// than through `register_with_hash`, which would prepend a second `100644:` to
    /// an already-prefixed one; verbatim is what keeps the sealed manifest
    /// byte-identical to the previous build here. Cancel only: a run that finished
    /// with fewer outputs really did lose a notebook. Before this, the deferred
    /// asset walk masked both cases, re-emitting every key that survived its prune.
    pub(crate) fn carry_forward_notebook_outputs(&mut self, previous: &SiteHashes) {
        for key in &previous.notebook_outputs {
            let Some(entry) = previous.files.get(key) else { continue };
            self.touched.insert(key.clone());
            self.inner.files.insert(key.clone(), entry.clone());
            self.inner.notebook_outputs.insert(key.clone());
        }
    }

    /// Force a key into `blocking_keys` without a corresponding `files` entry.
    /// **Test-only.** Used to trigger the seal-time invariant violation.
    #[cfg(test)]
    pub(crate) fn force_blocking_key_for_test(&mut self, key: String) {
        self.blocking_keys.insert(key);
    }

    /// Register a path whose hash the caller already holds.
    ///
    /// Two callers, one shape. A **receipt**: the writer hashed the bytes as it
    /// wrote them (the notebook bundle's ~440 files, an injected page, a
    /// rasterized OG card), so re-reading them to recompute a digest moss
    /// already knows would be waste — and a read that can fail.
    /// A **carry-forward**: the previous build's manifest entry, verbatim, for
    /// an artifact this build did not re-emit (an
    /// incrementally skipped page keeps `index.html` exactly as the previous
    /// build wrote it, and without re-registration `remove_stale_html` deletes
    /// it). Same family as
    /// [`carry_forward_deferred_page`][PendingManifest::carry_forward_deferred_page]:
    /// an output that is on disk and is this build's responsibility, without
    /// its bytes being in hand.
    ///
    /// `hash` must be the digest [`register`][PendingManifest::register] would
    /// have produced (or a previous entry, mode prefix and all); a wrong one
    /// makes the deploy diff read an unchanged file as changed, or the reverse.
    /// **Callers must have established that the file is on disk** — this method
    /// cannot, and a manifest entry with no file fails the whole publish.
    pub fn register_hashed(
        &mut self,
        rel_path: &crate::build::served_path::ServedPath,
        hash: &str,
        bucket: HashBucket,
    ) {
        self.register_with_hash(rel_path.as_str().to_string(), hash, bucket, None);
    }

    /// Give a page this build already registered its final bytes: the manifest
    /// hash of what the site will serve, and the CAS object holding exactly
    /// those bytes (`None` when the store could not take them, which leaves the
    /// page to the stage-path fingerprint). Returns the entry now on record, or
    /// `None` and changes nothing for a path this build does not own.
    ///
    /// Attach, not register, and the refusal is the point. The slot pass walks
    /// every `.html` under `stage_dir`, and the stage keeps what the previous
    /// build left there: `sweep_staging` spares anything the previous manifest
    /// listed, and `remove_stale_html` runs AFTER the pass, and only when the
    /// output changed. Registering a stale page would mark it `touched`, keep it
    /// through `seal`, and — because a live CAS blob counts as present to
    /// `drop_absent_outputs` — ship a deleted page from the CAS for good.
    ///
    /// A path is this build's own when its registrations already name it: the
    /// `touched` mark set `seal` prunes by, and nothing carried in from the
    /// previous manifest. That is what separates a page this build produced from
    /// one that merely still sits in `stage_dir`.
    pub(crate) fn attach_final_bytes(
        &mut self,
        rel_path: &crate::build::served_path::ServedPath,
        hash: &str,
        oid: Option<String>,
    ) -> Option<String> {
        if !self.touched.contains(rel_path.as_str()) {
            return None;
        }
        self.register_with_hash(rel_path.as_str().to_string(), hash, HashBucket::Files, oid);
        self.inner.files.get(rel_path.as_str()).cloned()
    }

    /// Bind `key` to the bytes `rel_path` is registered as now; nothing when
    /// it is not registered.
    pub(crate) fn bind_derivation(&mut self, rel_path: String, key: String) {
        if let Some(entry) = self.inner.files.get(&rel_path) {
            self.derivations.insert(rel_path, (entry.clone(), key));
        }
    }

    /// Ship `rel_path` from `oid` if `entry` is still what it is registered as:
    /// a later registration of other bytes wins.
    pub(crate) fn attach_blob(&mut self, rel_path: String, entry: &str, oid: String) {
        if self.inner.files.get(&rel_path).is_some_and(|current| current == entry) {
            self.ship_sources.insert(rel_path, ShipSource::Cas(oid));
        }
    }

    fn register_with_hash(&mut self, rel_path: String, hash: &str, bucket: HashBucket, oid: Option<String>) {
        // Mark-and-sweep mark step: record that this build owns `rel_path`.
        // Every output-bucket entry must pass through this chokepoint
        // (`register`, `apply_message`, and the bucket arms below all call
        // `register_with_hash`). At seal time, the four output buckets are
        // pruned to retain only paths in `touched`, so any carry-forward
        // entry from the previous build that this build did not re-register
        // is dropped. See module docs.
        self.touched.insert(rel_path.clone());
        self.unwritten_pages.remove(&rel_path);
        self.carried_pages.remove(&rel_path);

        // The last registration of a path wins, its CAS object included: an oid
        // is valid only for the (path, hash) pair it was registered with. A
        // later registration that carries no oid describes bytes nobody has a
        // blob for, so it drops the one on record instead of leaving it to ship
        // the OLD bytes under the NEW hash — which deploy refuses whole.
        //
        // A path is registered more than once per build. The notebook step
        // rewrites viewer pages (`notebooks/x.html`) after the slot pass has
        // seen the previous build's copy of them; and a page the render phase
        // registered can be re-registered by anything that later learns better.
        // `ship_sources` holds only `Cas`/`Held` here (`Fingerprint` is stamped
        // after seal, on `SealedManifest`), so removing is dropping one of them.
        // `SealedManifest::stamp_ship_fingerprints` remains the one place an
        // immutable entry is replaced after seal.
        match oid {
            Some(oid) => {
                self.ship_sources.insert(rel_path.clone(), ShipSource::Cas(oid));
            }
            None => {
                self.ship_sources.remove(&rel_path);
            }
        }

        // Unconditional: every artifact must reach the deploy wire manifest.
        // `inner.files` is the single source `deploy.rs` reads via `sealed.files()`.
        // Inserting here — before the match — makes it structurally impossible for
        // a new bucket to accidentally skip deploy registration.
        //
        // A hash may arrive already carrying a mode prefix: verbatim from the
        // previous manifest (a carry-forward), or `120000:` for a symlink sent
        // by `copy_deferred_assets`. `file_entry()` unconditionally prepends
        // `100644:`, which would make that a malformed `100644:120000:<hash>`,
        // so an existing prefix is preserved instead. A freshly computed hash
        // is 32 hex characters and can never match, in any bucket.
        let entry = if hash.starts_with("100644:") || hash.starts_with("120000:") {
            hash.to_string()
        } else {
            file_entry(hash)
        };
        if let Some(late) = self.late.as_mut() {
            if self.inner.files.get(&rel_path) != Some(&entry) {
                late.insert(rel_path.clone());
            }
        }
        self.inner.files.insert(rel_path.clone(), entry);

        // Bucket-specific tracking: stale-cleanup sets and blocking_keys only.
        match bucket {
            HashBucket::Files => {
                // A card drawn again may have been an image output before.
                if rel_path.starts_with(crate::build::served_path::OG_CARD_PREFIX) {
                    self.inner.image_outputs.remove(&rel_path);
                }
                self.blocking_keys.insert(rel_path);
            }
            HashBucket::ImageOutputs => {
                // OG cards: image_outputs (stale-cleanup) + blocking_keys (cleanup ownership).
                self.inner.image_outputs.insert(rel_path.clone());
                self.blocking_keys.insert(rel_path);
            }
            HashBucket::ImageVariants => {
                // Background .webp variants: image_outputs (stale-cleanup), no blocking_keys.
                self.inner.image_outputs.insert(rel_path);
            }
            HashBucket::VideoOutputs => {
                // video_outputs for stale-cleanup; not blocking (not an HTML page).
                self.inner.video_outputs.insert(rel_path);
            }
            HashBucket::NotebookOutputs => {
                // notebook_outputs for stale-cleanup; not blocking (not an HTML page).
                self.inner.notebook_outputs.insert(rel_path);
            }
        }
    }

    /// Seal the manifest, enforcing the `blocking_keys ⊆ (files ∪ image_outputs)`
    /// invariant and mark-and-sweep pruning the four output buckets.
    ///
    /// The debug-assert fires in test / debug builds if any key was added to
    /// `blocking_keys` without a matching entry in either `inner.files` or
    /// `inner.image_outputs`. OG cards (Sites 4, 14b) land in `image_outputs` +
    /// `blocking_keys` but NOT `files`, so the invariant must cover both sets.
    /// In release builds the assert is compiled out.
    ///
    /// After the invariant check, the four output buckets (`files`,
    /// `image_outputs`, `video_outputs`, `notebook_outputs`) are pruned
    /// to retain only entries whose path was registered via `register*` /
    /// `apply_message` during this build (the `touched` mark set). Carry-forward
    /// entries from the previous build that this build did not re-emit are
    /// dropped here, so the sealed manifest reflects only this build's
    /// emissions. The fingerprint cache fields and `source_to_output` /
    /// `page_meta` (both cleared at construction and re-populated on every
    /// live document) are not pruned.
    /// `sources` is pruned only of its **page** half — see the loop below; its
    /// asset half is change-detection cache with its own prune in the asset walk.
    pub fn seal(self) -> SealedManifest {
        debug_assert!(
            self.blocking_keys.iter().all(|k| {
                self.inner.files.contains_key(k) || self.inner.image_outputs.contains(k)
            }),
            "blocking_keys ⊆ (files ∪ image_outputs) invariant violated at seal time"
        );
        let input_root = self.input_evidence.as_ref().map(|e| e.root_path().to_path_buf());
        let input_evidence = self.input_evidence.as_ref().map(|e| e.snapshot());
        let mut inner = self.inner;
        if let Some(inputs) = inner.build_inputs.as_mut() {
            inputs.env.extend(crate::build::inputs::env_read());
            if let Some(evidence) = &self.input_evidence {
                crate::build::inputs::restamp(inputs, evidence.root_path(), &evidence.moss_files_left());
            }
        }
        let touched = self.touched;
        let mut unverified = self.unverified;
        // Superseded or not: a tail that does not yield to the newer render
        // seals this one, and must find it unverified.
        for key in self.promised.into_iter().filter(|key| !touched.contains(key)) {
            unverified.entry(key).or_insert_with(|| "promised by the render and never written".to_string());
        }
        // A page the previous build hashed and this build neither re-read nor
        // carried forward is a deleted page. Its hash must go with it, or the
        // classifier reports the same deletion on every publish forever.
        // Restricted to the previous build's page keys, so asset entries — which
        // are cache state with their own prune in the asset walk — are untouched.
        for src in self.carried_source_to_output.keys() {
            if !self.page_sources.contains(src) {
                inner.sources.remove(src);
            }
        }
        inner.files.retain(|k, _| touched.contains(k));
        inner.image_outputs.retain(|k| touched.contains(k));
        inner.video_outputs.retain(|k| touched.contains(k));
        inner.notebook_outputs.retain(|k| touched.contains(k));
        // Mirrors the output-bucket prune above: a ship source registered for
        // a path this build ultimately did not keep must not survive into the
        // sealed manifest either — `register_with_hash` unconditionally marks
        // the path `touched` in the same call that records one, so this can
        // only drop entries the output-bucket prune above also dropped.
        inner.derivations = self
            .derivations
            .into_iter()
            .filter(|(path, (entry, _))| inner.files.get(path) == Some(entry))
            .map(|(path, (_, key))| (path, key))
            .collect();
        let mut ship_sources = self.ship_sources;
        ship_sources.retain(|k, _| touched.contains(k));
        let generation_id = compute_manifest_generation_id(&inner.files);
        SealedManifest {
            inner,
            input_root,
            input_evidence,
            preview_embeds: self.preview_embeds,
            preview_uses_places: self.preview_uses_places,
            preview_originals: self.preview_originals,
            restricts_pages: self.restricts_pages,
            problems_at_entry: self.problems_at_entry,
            page_stubs: self.page_stubs,
            waiting_link_cards: self.waiting_link_cards,
            unlinked_folders: self.unlinked_folders,
            blocking_keys: self.blocking_keys,
            generation_id,
            unverified,
            outcome: self.outcome,
            articles: self.articles,
            articles_link: self.articles_link,
            service: self.service,
            gates: self.gates,
            removed: HashSet::new(),
            ship_sources,
            late: self.late,
        }
    }
}

// ---------------------------------------------------------------------------
// SealedManifest
// ---------------------------------------------------------------------------

/// Read-only manifest produced by [`PendingManifest::seal`].
///
/// The type-level transition from `PendingManifest` → `SealedManifest`
/// is the deploy contract: callers that accept `&SealedManifest` know all
/// artifact registrations are complete and the invariant has been checked.
#[derive(Debug, Clone)]
pub struct SealedManifest {
    inner: SiteHashes,
    input_root: Option<std::path::PathBuf>,
    input_evidence: Option<std::collections::BTreeMap<String, crate::build::cloud_ledger::InputEntry>>,
    preview_embeds: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
    preview_uses_places: bool,
    preview_originals: std::collections::BTreeMap<String, Option<String>>,
    restricts_pages: bool,
    problems_at_entry: crate::build::cli_output::ProblemMark,
    page_stubs: std::collections::BTreeMap<String, String>,
    waiting_link_cards: std::collections::BTreeSet<String>,
    unlinked_folders: Vec<crate::build::scan::sort_inference::UnlinkedFolder>,
    blocking_keys: HashSet<String>,
    /// Content-derived identity computed at seal time. 16 lowercase hex chars
    /// (xxh3_64 over BTreeMap-sorted `"{path}\x00{entry_value}\n"` pairs).
    /// Same `files()` content → same id across sessions and build modes.
    generation_id: String,
    /// Every output a producer or the presence pass could not verify, with the
    /// error — never persisted; it exists to withhold this generation.
    unverified: std::collections::BTreeMap<String, String>,
    outcome: RenderOutcome,
    /// The render's own article map, written beside the generation when it is
    /// materialized; never persisted with the manifest.
    articles: Option<std::sync::Arc<crate::build::scan::article_map::ArticleMap>>,
    articles_link: Option<std::path::PathBuf>,
    service: Option<std::sync::Arc<publish_view::ServiceFiles>>,
    gates: crate::build::emit::members::Gates,
    /// Output path → how `ship_phase` resolves this entry's bytes. An entry
    /// carries a `Cas` source or a `Fingerprint`, never both — that is a
    /// property of the map itself now, rather than two same-keyed maps kept
    /// disjoint by discipline at their two write sites. See [`PendingManifest::ship_sources`] for the `Cas` half
    /// (carried through `seal()` unchanged apart from the mark-and-sweep
    /// prune every other bucket also gets) and
    /// [`stamp_all_ship_fingerprints`][Self::stamp_all_ship_fingerprints] /
    /// [`stamp_ship_fingerprints`][Self::stamp_ship_fingerprints] for the
    /// `Fingerprint` half: stamped once right after seal for every `100644:`
    /// entry with no live `Cas` source, and re-stamped for any key a
    /// post-seal rewrite touches. `ship_phase` re-stats a `Fingerprint` entry
    /// immediately before copying and demotes to a real hash comparison on
    /// any disagreement — see `ship::verify_ship_integrity`. Never
    /// persisted; exists only to make a seal-to-ship race audible.
    ship_sources: HashMap<String, ShipSource>,
    /// See [`PendingManifest::late`].
    late: Option<HashSet<String>>,
    /// Keys `remove_entries` took out after seal: bytes this build may have
    /// staged that no manifest names.
    removed: HashSet<String>,
}

impl SealedManifest {
    /// Whether the preview served this render when it was shown.
    pub fn was_shown(&self) -> bool {
        self.late.is_some()
    }

    /// Whether `key`'s bytes landed after the show: written or rewritten
    /// since, or any key of a render never shown.
    pub fn landed_after_show(&self, key: &str) -> bool {
        self.late.as_ref().is_none_or(|late| late.contains(key))
    }

    /// Whether this generation restricted at least one page to members.
    pub fn restricts_pages(&self) -> bool {
        self.restricts_pages
    }

    /// The folders this build found without the previous and next links an
    /// older moss drew from their order: what `moss migrate` gives `series: true`.
    pub(crate) fn unlinked_folders(&self) -> &[crate::build::scan::sort_inference::UnlinkedFolder] {
        &self.unlinked_folders
    }

    /// Redirect stubs this build serves for old addresses of the author's
    /// pages, each with the page it forwards to.
    pub fn page_stubs(&self) -> &std::collections::BTreeMap<String, String> {
        &self.page_stubs
    }

    /// Whether this selected generation has an exact route backed by the
    /// requested source. An unresolved navigation may keep a previously
    /// selected route only when this seal proves its source or generated inputs.
    pub fn preview_route_present(
        &self,
        requirement: &crate::system::folder_session::PreviewRequirement,
    ) -> bool {
        use crate::system::folder_session::PreviewSource;
        let Some(output) = self.inner.files.keys()
            .find(|key| crate::build::served_path::served_address(key) == requirement.url_path)
        else { return false; };
        match &requirement.source {
            // A proven `File` is the source mapped to this very output.
            PreviewSource::Unresolved => match self.input_evidence.as_ref()
                .and_then(|evidence| proven_unresolved_source(&self.inner.source_to_output, evidence, Some(output)))
            {
                Some(PreviewSource::File(_)) => true,
                Some(source) => self.preview_readiness(&crate::system::folder_session::PreviewRequirement {
                    source, ..requirement.clone()
                }) == PreviewReadiness::Usable,
                None => false,
            },
            PreviewSource::Generated => self.preview_readiness(requirement) == PreviewReadiness::Usable,
            PreviewSource::File(source) => self.inner.source_to_output.get(source) == Some(output),
        }
    }

    pub fn preview_readiness(
        &self,
        requirement: &crate::system::folder_session::PreviewRequirement,
    ) -> PreviewReadiness {
        preview_readiness_for(
            &self.inner.files, &self.inner.source_to_output, self.input_evidence.as_ref(),
            &self.preview_embeds, self.preview_uses_places, requirement, |_| true,
        )
    }

    pub fn input_evidence(&self) -> Option<&std::collections::BTreeMap<String, crate::build::cloud_ledger::InputEntry>> {
        self.input_evidence.as_ref()
    }

    /// The vault whose source bytes this exact seal consumed. Legacy seals
    /// have no origin and cannot prove ownership of an active folder.
    pub fn input_origin(&self) -> Option<&Path> { self.input_root.as_deref() }

    pub fn belongs_to(&self, root: &Path) -> bool {
        self.input_origin()
            .and_then(|origin| std::fs::canonicalize(origin).ok())
            .zip(std::fs::canonicalize(root).ok())
            .is_some_and(|(origin, active)| origin == active)
    }

    pub fn unresolved_inputs(&self) -> Vec<String> {
        self.input_evidence.iter().flat_map(|entries| entries.iter())
            .filter(|(_, entry)| entry.role.required_for_publish()
                && matches!(entry.state, crate::build::cloud_ledger::InputState::Pending { .. } | crate::build::cloud_ledger::InputState::ReadError { .. }))
            .map(|(path, _)| path.clone())
            .collect()
    }
    /// Outputs this generation could not verify, path → error. Non-empty means
    /// the generation must not be promoted (`ship::ShipVerdict`).
    pub fn unverified(&self) -> &std::collections::BTreeMap<String, String> {
        &self.unverified
    }

    /// See [`RenderOutcome`].
    pub(crate) fn outcome(&self) -> RenderOutcome {
        self.outcome
    }

    /// Record an output the presence pass could not verify. Its entry is kept:
    /// an unreadable output is not a missing one.
    pub(crate) fn mark_unverified(&mut self, rel_path: String, detail: String) {
        self.unverified.insert(rel_path, detail);
    }

    /// Source-relative path → hash of the bytes that produced it.
    ///
    /// Two populations share this map: **pages** (written by
    /// [`PendingManifest::register_page_source_hash`], keyed identically to
    /// [`source_to_output`][SealedManifest::source_to_output]) and **assets**
    /// (written by the deferred media walk, which is where the map started).
    /// Publish-time classification reads the page half; the asset half is
    /// change-detection cache. Both are SHA-256 hex, one hash domain.
    pub fn sources(&self) -> &HashMap<String, crate::build::types::SourceMetadata> {
        &self.inner.sources
    }

    /// Folder file source path → the address the copy step published it at.
    pub fn asset_outputs(&self) -> &HashMap<String, String> {
        &self.inner.asset_outputs
    }

    /// Source-relative path → the output path that page was rendered to.
    ///
    /// Its key set is the site's live page set: publish-time classification
    /// reads "in here, not in the previous snapshot" as *added* and the
    /// converse as *deleted*, so a page missing a mapping is invisible to the
    /// change set rather than misreported.
    pub fn source_to_output(&self) -> &HashMap<String, String> {
        &self.inner.source_to_output
    }

    /// The site URL this generation was built with; `None` when the
    /// manifest predates the field (pre-upgrade hashes.json).
    pub fn site_url(&self) -> Option<&str> {
        self.inner.site_url.as_deref()
    }

    /// Whether a `.moss/` file a page reads holds something this generation
    /// was not built with: a settings edit no build has seen yet, a sign-in or
    /// sign-out, a removed file. A publish's own bookkeeping does not count. A
    /// manifest with no record of its inputs answers `false`.
    pub fn inputs_moved(&self, folder: &std::path::Path) -> bool {
        self.inner.build_inputs.as_ref().is_some_and(|inputs| crate::build::inputs::moved_since(folder, inputs))
    }

    /// See [`SiteHashes::mount`].
    pub(crate) fn mount(&self) -> crate::build::site_meta::mount::Mount {
        self.inner.mount()
    }

    /// The content-derived generation identity computed at seal time.
    /// 16 lowercase hex characters. Stable: same `files()` content always
    /// produces the same `generation_id` regardless of insertion order.
    pub fn generation_id(&self) -> &str {
        &self.generation_id
    }

    /// Paths generated by the blocking phase. Used by stale-HTML cleanup.
    pub fn blocking_keys(&self) -> &HashSet<String> {
        &self.blocking_keys
    }

    /// Paths of generated image variants (`.webp`, OG card PNGs, …).
    pub fn image_outputs(&self) -> &HashSet<String> {
        &self.inner.image_outputs
    }

    /// Output path → derivation key, for each rendition this manifest's bytes
    /// were derived as.
    pub fn derivations(&self) -> &HashMap<String, String> {
        &self.inner.derivations
    }

    /// Paths of generated video outputs (`.mp4`, `.thumb.jpg`, …).
    pub fn video_outputs(&self) -> &HashSet<String> {
        &self.inner.video_outputs
    }

    /// Paths of notebook render outputs (JupyterLite assets, viewer HTML, …).
    pub fn notebook_outputs(&self) -> &HashSet<String> {
        &self.inner.notebook_outputs
    }

    /// Borrow the inner [`SiteHashes`] for read-only consumers like
    /// `remove_stale_files` that need the full bucket-set view.
    ///
    /// Used by the seal+persist side task in `build.rs` to run stale-file
    /// cleanup AFTER background workers' EmitMessages have been merged into
    /// the manifest, closing the deferred-phase race.
    pub fn site_hashes_view(&self) -> &SiteHashes {
        &self.inner
    }

    /// Apply post-seal HTML rewrites (honest degradation): update
    /// the hash entry for each rewritten page and recompute `generation_id`
    /// so the corrected content becomes deploy-visible.
    ///
    /// `rewrites` maps served path → the raw (unprefixed) content hash of
    /// the bytes the SITE will serve — that is, the new staged bytes after
    /// `ship::apply_transform`, not the staged bytes themselves. Staging
    /// keeps the preview annotations the generation strips, so hashing what
    /// was just written to `stage_dir` describes a file that never exists
    /// and deploy's integrity check refuses the whole upload.
    ///
    /// Otherwise mirrors `register_with_hash`'s `Files`-bucket path (never
    /// carries a pre-existing `100644:`/`120000:` prefix; HTML pages are
    /// always freshly generated, never copied verbatim like a symlink). A
    /// no-op (generation_id unchanged) when `rewrites` is empty.
    pub fn apply_post_seal_rewrites(&mut self, rewrites: HashMap<String, String>) {
        if rewrites.is_empty() {
            return;
        }
        for (path, hash) in rewrites {
            self.inner.files.insert(path, file_entry(&hash));
        }
        self.generation_id = compute_manifest_generation_id(&self.inner.files);
    }

    /// Drop pruned image-variant keys from the manifest: the
    /// bytes were deleted from `stage_dir` by `media::orphan_prune` because
    /// nothing in the emitted output references them, so the manifest must
    /// stop advertising them too — otherwise the NEXT build's incremental
    /// diff sees a `files`/`image_outputs` entry for a path that no longer
    /// exists in the generation. Recomputes `generation_id` for the same
    /// reason [`apply_post_seal_rewrites`] does: the file set changed.
    ///
    /// Must run BEFORE [`write_to_disk`][Self::write_to_disk] — the whole
    /// point is that the persisted manifest matches what
    /// `ship::materialize_and_promote` actually copies.
    /// Record the ship-time prune's verdict for the next build's producers —
    /// see `SiteHashes::pruned_image_outputs`.
    ///
    /// Deliberately NOT folded into `remove_entries`: that call
    /// carries only what THIS build removed, and a converged build removes
    /// nothing. Accumulating is the caller's job, since only the caller also
    /// knows what is still unreferenced.
    pub fn set_pruned_image_outputs(&mut self, keys: HashSet<String>) {
        self.inner.pruned_image_outputs = keys;
    }

    /// Drop `keys` from the generation, from every bucket — an entry left in
    /// one the caller did not think of names a path the generation does not
    /// contain, and deploy refuses the whole upload on one of those. The
    /// generation id is recomputed so a manifest that loses an entry after
    /// seal gets a new identity.
    pub fn remove_entries(&mut self, keys: &HashSet<String>) {
        if keys.is_empty() {
            return;
        }
        for key in keys {
            self.inner.files.remove(key);
            self.inner.image_outputs.remove(key);
            self.inner.video_outputs.remove(key);
            self.inner.notebook_outputs.remove(key);
            self.blocking_keys.remove(key);
            self.ship_sources.remove(key);
        }
        self.removed.extend(keys.iter().cloned());
        self.generation_id = compute_manifest_generation_id(&self.inner.files);
    }

    /// The keys `remove_entries` took out: bytes this build may have staged
    /// that no manifest names.
    pub(crate) fn dropped(&self) -> &HashSet<String> {
        &self.removed
    }

    /// The pictures only preview pages show; see `SiteHashes::preview_media`.
    pub(crate) fn set_preview_media(&mut self, media: std::collections::BTreeSet<String>) {
        self.inner.preview_media = media;
    }

    /// See [`BuildInputs::media_settled`](crate::build::inputs::BuildInputs::media_settled).
    pub(crate) fn set_media_settled(&mut self, settled: bool) {
        if let Some(inputs) = self.inner.build_inputs.as_mut() {
            inputs.media_settled = settled;
        }
    }

    /// See [`BuildInputs::problems`](crate::build::inputs::BuildInputs::problems).
    pub(crate) fn note_problems(&mut self) {
        if let Some(inputs) = self.inner.build_inputs.as_mut() {
            let since = crate::build::cli_output::problems_since(&self.problems_at_entry);
            inputs.pack_misses = crate::build::phase::pack_misses();
            inputs.warned = since.is_none() || !inputs.pack_misses.is_empty();
            inputs.problems = since.unwrap_or_default();
        }
    }

    /// See [`BuildInputs::pack_misses`](crate::build::inputs::BuildInputs::pack_misses).
    pub(crate) fn pack_misses(&self) -> Vec<String> {
        self.inner.build_inputs.as_ref().map(|inputs| inputs.pack_misses.clone()).unwrap_or_default()
    }

    /// See [`BuildInputs::evidence`](crate::build::inputs::BuildInputs::evidence).
    /// The render's half comes in; the seal's own reads and members flag are
    /// added here, and a seal without read evidence keeps none.
    pub(crate) fn set_evidence(&mut self, evidence: Option<crate::build::inputs::SealEvidence>) {
        let (read, root, restricts_pages) = (self.input_evidence.clone(), self.input_root.clone(), self.restricts_pages);
        let unlinked_folders = Some(self.unlinked_folders.clone());
        if let Some(inputs) = self.inner.build_inputs.as_mut() {
            inputs.evidence = evidence.zip(read).map(|(evidence, read)| crate::build::inputs::SealEvidence { inputs: read, root, restricts_pages, unlinked_folders, ..evidence });
        }
    }

    /// The generation the last seal kept, as a build that ended at its entry
    /// hands it over: `None` unless that seal left its evidence.
    pub(crate) fn kept(inner: SiteHashes) -> Option<Self> {
        let evidence = inner.build_inputs.as_ref()?.evidence.clone()?;
        let unlinked_folders = evidence.unlinked_folders?;
        let generation_id = compute_manifest_generation_id(&inner.files);
        Some(SealedManifest {
            inner,
            input_root: evidence.root,
            input_evidence: Some(evidence.inputs),
            preview_embeds: Default::default(),
            preview_uses_places: false,
            preview_originals: Default::default(),
            restricts_pages: evidence.restricts_pages,
            problems_at_entry: Default::default(),
            page_stubs: Default::default(),
            waiting_link_cards: Default::default(),
            unlinked_folders,
            blocking_keys: Default::default(),
            generation_id,
            unverified: Default::default(),
            outcome: RenderOutcome::default(),
            articles: None,
            articles_link: None,
            service: None,
            gates: Default::default(),
            removed: HashSet::new(),
            ship_sources: Default::default(),
            late: None,
        })
    }

    /// Serialize `inner` as pretty JSON and write to `path`.
    ///
    /// Matches the format written by the existing pipeline
    /// (`serde_json::to_string_pretty(&site_hashes)` in `media/pipeline.rs`).
    pub fn write_to_disk(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(&self.inner)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        // Beside the manifest and in the same step, so it describes the same generation;
        // first, so a crash between the writes over-reports instead of leaving a stale list.
        let waiting = serde_json::to_string(&self.waiting_link_cards).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        crate::build::io_utils::write_output(&crate::build::page::link_meta::waiting_path(path), waiting.as_bytes())?;
        crate::build::io_utils::write_output(path, json.as_bytes())
    }

    /// Unwrap into the underlying [`SiteHashes`].
    ///
    /// For compatibility with call sites that still expect raw `SiteHashes`.
    /// `blocking_keys` is dropped here — it is not part of `SiteHashes`.
    pub fn into_inner(self) -> SiteHashes {
        self.inner
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "manifest_tests.rs"]
mod tests;
