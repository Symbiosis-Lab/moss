//! `RenderVerdict` — the one authority on "which pages must this build
//! re-render".
//!
//! Moved here verbatim from `render/blocking.rs`, where the computation was
//! produced, logged, and then consumed by exactly one `partition` fifty lines
//! below. Nothing else in the build could learn it, which is why three
//! separate deltas exist in the pipeline and none is authoritative.
//!
//! The verdict is **unforgeable**: `RenderVerdict` has no public constructor
//! from a raw set, so a downstream pass can ask it but cannot invent one — the
//! same discipline `BuildStopped::Deferred` uses.
//!
//! Produces the set of SOURCE paths whose page the render loop may leave
//! alone because nothing about this build can have changed their HTML.
//!
//! Escape hatches, checked before any page is spared, each falling back to
//! "render everything" (Bazel/Make's over-approximate-never-under-approximate
//! discipline) and each **named** rather than folded into one boolean — a site
//! permanently taking the full path used to look identical to one that never
//! needs it:
//!
//!   * [`FullCause::SkipDisabled`] — `IncrementalPolicy::skip_unchanged_renders`
//!     false: every entry point except a markdown-only watch rebuild, plus the
//!     `MOSS_NO_INCREMENTAL` kill switch.
//!   * [`FullCause::ColdCache`] — a cold or unreadable cache; nothing to diff.
//!   * [`FullCause::FolderPageMoved`] — a folder, home or generated page
//!     appeared or disappeared. An article entering or leaving is not one:
//!     the parse re-asked every link, and what it changes elsewhere has a
//!     digest below (listing groups, nav, home title, breadcrumbs, global
//!     contributions, card answers, site features) or is written onto the
//!     reading page before fingerprints. A folder or home page also moves
//!     breadcrumb labels and stands in for, or steps aside from, a generated
//!     folder page, which nothing here models.
//!   * [`FullCause::SiteFeaturesMoved`] — the set of page features the site
//!     carries moved, so the sheets and scripts every page links did too.
//!   * [`FullCause::SurfaceChanged`] — a page's cross-page-visible surface
//!     moved by a field NOT in the classified set
//!     ([`dependents::field_is_classified`]). The design's six non-graph
//!     render dependencies (site nav, breadcrumbs, series siblings, homepage
//!     title, folder-embed listings, translation counterparts) all read
//!     surface fields, but only translation counterparts is unmodeled —
//!     the other five each have a narrower render set below, so a classified
//!     move no longer costs the whole site. An unclassified field (anything
//!     [`dependents::field_is_classified`] does not name) still falls back to
//!     this, unchanged from before this module existed.
//!   * [`FullCause::GlobalInvalidator`] — a page whose BODY feeds every other
//!     page's HTML changed.
//!   * [`FullCause::AssetVersionsMoved`] — a content-addressed asset moved, so
//!     the hashed filename every page references moved with it.
//!   * [`FullCause::ListingGlobalsMoved`] — a build-global input to card
//!     rendering moved.
//!   * [`FullCause::LangGlobalsMoved`] — a build-global input to the nav
//!     language switcher or the subscribe-form language sections moved
//!     (`render::lang_roots::lang_switcher_globals`).
//!
//! Past those, the facade-changed pages, their graph dependents, and the
//! listing hosts whose group digests moved render. Cache load/save is
//! best-effort: a failure logs and yields an empty skip set, i.e. today's
//! behavior.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::build::facade::{self, DigestMap, FacadeCache, PageFingerprints, PageKey};
use crate::build::phase::PhaseTrace;
use crate::build::types::ParsedDocument;
use crate::types::content::ProjectStructure;

use super::dependents;
use super::listing::{self, ListingGroups};
use super::policy::IncrementalPolicy;

/// Why a build rendered everything. Named, not counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullCause {
    SkipDisabled,
    ColdCache,
    FolderPageMoved,
    SurfaceChanged,
    SiteFeaturesMoved,
    GlobalInvalidator,
    AssetVersionsMoved,
    ListingGlobalsMoved,
    LangGlobalsMoved,
}

impl FullCause {
    fn as_str(self) -> &'static str {
        match self {
            FullCause::SkipDisabled => "skip disabled",
            FullCause::ColdCache => "cold cache",
            FullCause::FolderPageMoved => "a folder, home or generated page appeared or disappeared",
            FullCause::SurfaceChanged => "a page surface moved",
            FullCause::SiteFeaturesMoved => "the features the site's pages carry moved",
            FullCause::GlobalInvalidator => "a global-invalidator page changed",
            FullCause::AssetVersionsMoved => "asset versions moved",
            FullCause::ListingGlobalsMoved => "listing globals moved",
            FullCause::LangGlobalsMoved => "language-switcher globals moved",
        }
    }
}

/// How the verdict was reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerdictBasis {
    /// Everything rendered, and the EVIDENCE for it.
    ///
    /// The cause alone says a page surface moved; it does not say which page,
    /// and on a 226-page vault that is the difference between a one-line log
    /// read and a bisect. `witness` names up to three of the paths (or inputs)
    /// that forced the full render — `None` for causes that are about no
    /// particular path (`SkipDisabled`, `ColdCache`).
    Full(FullCause, Option<String>),
    Incremental {
        tracked: usize,
        changed: usize,
        surface_changed: usize,
        by_backlink: usize,
        by_listing_group: usize,
        groups: usize,
        /// Pages added solely by a classified surface move: the nav/homepage
        /// -title/breadcrumb-enable per-language widen, plus the breadcrumb
        /// ancestor descendant scan. Zero on a build with no surface move at
        /// all, and on one whose surface moves were all backlink/listing-
        /// group reachable anyway.
        by_dependents: usize,
        /// Pages added because an image they show gained or changed its
        /// dominant colour or LQIP (`listing::image_placeholders`).
        by_image_placeholder: usize,
        /// Pages left to the settled build that would have been added by
        /// image placeholder (`IncrementalPolicy::defer_image_placeholders`).
        deferred_to_settle: usize,
        /// Pages unchanged since the last render, which a render after the
        /// manifest the carry reads from left on the stage.
        by_unsealed: usize,
    },
}

impl VerdictBasis {
    fn defers_to_settle(&self) -> bool {
        matches!(self, VerdictBasis::Incremental { deferred_to_settle, .. } if *deferred_to_settle > 0)
    }
}

/// The one authority on "which pages must this build re-render".
///
/// Constructed only by [`compute`]; there is no public constructor from a raw
/// set.
#[derive(Debug, Clone)]
pub struct RenderVerdict {
    skip: HashSet<String>,
    /// Skipped pages whose stage bytes are a render newer than the manifest:
    /// the slot pass re-reads them for their entry.
    reread: HashSet<String>,
    basis: VerdictBasis,
}

impl RenderVerdict {
    /// True when this build may leave `source_path`'s page alone.
    ///
    /// Callers must still PROVE the skip is safe (the file is on disk, the
    /// previous manifest still carries the entry) — this answers only the
    /// diff's half of the question.
    pub fn may_skip(&self, source_path: &str) -> bool {
        self.skip.contains(source_path)
    }

    /// True when this build may leave this document's output alone. Generated
    /// documents use a private cache identity derived from their served URL;
    /// that identity is never exposed as source provenance.
    pub fn may_skip_document(&self, doc: &ParsedDocument) -> bool {
        // A listing drawn from its children's bodies is not covered by the
        // listing digests, which ignore bodies, and a plugin's files are
        // registered by the pass that draws it: it is rendered every build.
        !doc.reads_child_bodies()
            && self.skip
            .contains(crate::build::facade::PageKey::for_document(doc).cache_key().as_ref())
    }

    /// True when this document's page is skipped but its manifest entry must
    /// come from the stage, which a render after the manifest wrote.
    pub fn rereads_document(&self, doc: &ParsedDocument) -> bool {
        self.reread.contains(crate::build::facade::PageKey::for_document(doc).cache_key().as_ref())
    }

    pub fn basis(&self) -> &VerdictBasis {
        &self.basis
    }

    /// Whether this build left pages to the settled build, which it then owes
    /// a promise of (`media::image::promise_settled_build`).
    pub fn defers_to_settle(&self) -> bool {
        self.basis.defers_to_settle()
    }

    /// A verdict that is not logged is a third copy of Finding 1 (FM-5).
    pub fn log(&self) {
        match &self.basis {
            VerdictBasis::Full(cause, witness) => log::info!(
                target: "incremental",
                "full render: {}{}",
                cause.as_str(),
                match witness {
                    Some(w) => format!(" — {w}"),
                    None => String::new(),
                },
            ),
            VerdictBasis::Incremental {
                tracked,
                changed,
                surface_changed,
                by_backlink,
                by_listing_group,
                groups,
                by_dependents,
                by_image_placeholder,
                deferred_to_settle,
                by_unsealed,
            } => log::info!(
                target: "incremental",
                "{tracked} tracked pages, {changed} changed ({surface_changed} by surface), \
                 +{by_backlink} by backlink/embed, +{by_listing_group} by listing group \
                 ({groups} groups), +{by_dependents} by surface dependents, \
                 +{by_image_placeholder} by image placeholder ({deferred_to_settle} left to the settled build), \
                 +{by_unsealed} not yet sealed, skipping {} \
                 ({} re-read from the stage)",
                self.skip.len(),
                self.reread.len(),
            ),
        }
    }
}

/// Everything the verdict needs that is not a document.
pub struct VerdictInputs<'a> {
    pub policy: IncrementalPolicy,
    pub project: &'a ProjectStructure,
    pub cache_path: &'a Path,
    /// Where the previous build's pages are, for finding which of them show
    /// an image whose placeholder moved.
    pub output_dir: &'a Path,
    pub asset_versions: &'a str,
    pub dir_overrides: &'a HashMap<String, String>,
    pub site_lang: crate::i18n::Language,
    pub math: bool,
    /// The site's layout: its typesetting and nav-bar term kinds feed the
    /// listing and nav globals, and each page's island is in its fingerprint.
    pub layout: &'a crate::build::page::layout::LayoutConfig,
    /// The day this build is as of; see `listing::listing_globals`.
    pub build_day: chrono::NaiveDate,
    /// This build's render ([`SiteHashes::render_id`]), saved with the cache.
    ///
    /// [`SiteHashes::render_id`]: crate::types::content::SiteHashes::render_id
    pub render_id: Option<&'a str>,
    /// The render of the manifest a carried page takes its entry from.
    pub sealed_render_id: Option<&'a str>,
    /// The render whose final bytes the stage holds, once its slot pass ended.
    pub staged_render_id: Option<&'a str>,
    /// The content graph rendering resolves page links with, so the verdict
    /// finds the cards a page draws the way rendering does.
    pub graph: Option<&'a moss_core::content_graph::ContentGraph>,
    /// Sharing cards the previous manifest owes again.
    pub unsettled_cards: &'a [String],
    /// The sheets and scripts every page's shell links this build.
    pub site_assets: &'a crate::build::types::SiteAssets,
}

/// Name up to three of the paths behind a full-render cause, sorted so the
/// line is stable across `HashMap` iteration orders and diffable between runs.
fn name_a_few(mut items: Vec<String>, noun: &str) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    items.sort();
    let total = items.len();
    let shown = items
        .iter()
        .take(3)
        .map(|p| format!("\"{}\"", PageKey::display_cache_key(p)))
        .collect::<Vec<_>>()
        .join(", ");
    Some(if total > 3 {
        format!("{total} {noun}(s), e.g. {shown}")
    } else {
        format!("{total} {noun}(s): {shown}")
    })
}

/// Name the pages whose surface moved AND the fields that moved on them.
///
/// The page alone was all this line used to say, and it was not enough: a
/// surface is a hash of ~60 fields, so "this page's surface moved" sends the
/// reader to guess which one. Three separate diagnoses of one 223-page full
/// render each guessed a different field, and two of them were wrong, before
/// `hero_html` turned out to be the answer. Now the verdict says it.
///
/// Fields are unioned across the named pages rather than listed per page —
/// what a reader needs first is *which field* is doing this, and one moved
/// field on many pages is the common shape.
fn name_surface_movers(
    changed: &[String],
    previous: &FacadeCache,
    current: &HashMap<String, PageFingerprints>,
) -> Option<String> {
    let pages = name_a_few(changed.to_vec(), "page")?;
    let names = facade::surface_field_names();
    let mut fields: Vec<String> = changed
        .iter()
        .filter_map(|path| current.get(path).map(|fp| (path, fp)))
        .flat_map(|(path, fp)| {
            facade::moved_surface_fields(previous.surface_fields_of(path), &fp.fields, &names)
        })
        .collect();
    fields.sort();
    fields.dedup();
    Some(if fields.is_empty() {
        pages
    } else {
        format!("{pages} — field(s): {}", fields.join(", "))
    })
}

/// Compute the verdict and persist this build's fingerprints for the next one.
pub fn compute(documents: &[ParsedDocument], inputs: &VerdictInputs<'_>) -> RenderVerdict {
    use rayon::prelude::*;
    let _phase_facade = PhaseTrace::start("incremental_facade_diff");

    // Each page's fingerprint is a pure function of that page alone (no
    // cross-page state), same independence the markdown-parse and html-render
    // loops already exploit with par_iter — this loop was the one left serial,
    // and at 216+ pages it dominated wall time on a single core (follow-up,
    // 2026-08-01).
    let trail = moss_core::page::nav::TrailRule::of(documents, inputs.project.has_content_folders);
    let current: HashMap<String, PageFingerprints> = documents
        .par_iter()
        .map(|doc| (
            crate::build::facade::PageKey::for_document(doc).cache_key().into_owned(),
            PageFingerprints::of(doc, crate::build::render::page_chrome::shell_facts(inputs.layout, &trail, doc)),
        ))
        .collect();

    let previous = FacadeCache::load_kept(inputs.cache_path);
    let changed = previous.changed_paths(&current);
    let surface_changed = previous.surface_changed_paths(&current);

    // Cache identity -> document, for the two lookups the dependents narrowing below
    // needs: which fields moved on a given surface-changed page, and which
    // folder document a breadcrumb-ancestor scan starts from. Built once
    // rather than at each call site, since `documents` is scanned linearly
    // either way.
    let doc_by_path: HashMap<String, &ParsedDocument> = documents
        .iter()
        .map(|doc| (
            crate::build::facade::PageKey::for_document(doc).cache_key().into_owned(),
            doc,
        ))
        .collect();
    let surface_field_names = facade::surface_field_names();

    // Which fields moved on each surface-changed page — computed once here
    // and read by both this section (is the move unclassified?) and the
    // breadcrumb-ancestor scan below (did `label` move?), rather than
    // re-running the same diff for the same page twice. A page missing from
    // `doc_by_path` has no entry here either if an identity is missing.
    let moved_fields_by_path: HashMap<&str, Vec<String>> = surface_changed
        .iter()
        .filter_map(|path| {
            doc_by_path.get(path.as_str())?;
            let moved = facade::moved_surface_fields(
                previous.surface_fields_of(path),
                current.get(path.as_str()).map(|fp| fp.fields.as_str()).unwrap_or(""),
                &surface_field_names,
            );
            Some((path.as_str(), moved))
        })
        .collect();

    // Which surface-changed pages moved a field this build cannot narrow —
    // see `dependents::field_is_classified`'s doc comment for what "cannot
    // narrow" means and why it is not a flat field-name allow-list. A page
    // whose move cannot be attributed to any field at all (a legacy cache, or
    // a names/current width mismatch — see `moved_surface_fields`) counts as
    // unclassified too: "cannot tell you what moved" is not evidence it was
    // safe, it is the absence of the evidence this whole mechanism runs on.
    let (entered, folder_pages_moved) = previous.membership(&current);
    let site_features = site_features(documents, inputs.site_assets);
    let site_features_changed = previous.digests_moved(DigestMap::SiteFeatures, &site_features);

    // An entered page has no earlier surface to compare; what it reaches is
    // judged by membership above.
    let unclassified_surface_movers: Vec<String> = surface_changed
        .iter()
        .filter(|path| entered.binary_search(path).is_err())
        .filter(|path| {
            let Some(doc) = doc_by_path.get(path.as_str()) else { return true };
            match moved_fields_by_path.get(path.as_str()) {
                Some(moved) => moved.is_empty() || moved.iter().any(|f| !dependents::field_is_classified(doc, f)),
                None => true,
            }
        })
        .cloned()
        .collect();

    // A page whose BODY feeds every other page's HTML. Three kinds exist, all
    // found by auditing every cross-page read of another document's
    // `content`/`html_content`: the root homepage, a language home, and any
    // slot page (`footer.md` and friends, injected into every page by
    // `build/footer.rs`). None of these edges is a link, so no graph carries
    // them.
    //
    // What is compared is the CONTRIBUTION, not the page. A home page's whole
    // facade used to invalidate the site, but the only thing other pages read
    // out of its body is the extracted excerpt that lands in their
    // `<meta name="description">` (rung 6 of the chain in
    // `page/meta.rs::resolve_page_description_with_fallbacks`). Its other
    // cross-page reads — `hero_image_url`, `description`,
    // `hero_overlay_text` — are frontmatter or hoisted fields, so they are
    // already in the SURFACE and already force a full render one branch up.
    // Editing a homepage paragraph below the excerpt therefore now costs the
    // pages that link to it, not the whole site (223 pages per keystroke on
    // riverbend). A slot page has no such narrowing: its rendered body IS
    // spliced into every page, so its whole facade stays the contribution.
    //
    // SEE ALSO — there are TWO whole-build bypasses, not one, and they are
    // computed by entirely separate code paths. This one is POST-parse and
    // CONTENT-based; its pre-parse, input-SHAPE-based sibling is
    // `build::parse_cache::inputs_fingerprint`, which bypasses the Loop A
    // parse cache when `dir_overrides`, `external_url_map` or a site scalar
    // moves (each page's own recorded reads are its narrower sibling). If you
    // are bisecting a stale-page report, check both — neither one subsumes
    // the other.
    let contributions = global_contributions(documents, inputs.math);
    let global_invalidator_changed = previous.digests_moved(DigestMap::GlobalContributions, &contributions);

    // Third whole-build bypass (the SEE ALSO note above counted two): a
    // content-addressed asset moved, so the hashed filename every page
    // references moved with it. Unlike the other two this is not about any
    // page's content — a page can be byte-identical and still need
    // re-rendering, because the file it points at was replaced by one under a
    // different name. Causes include this build shipping a different set of
    // stylesheet partials, an edit to `site.css` or `tokens.json`, and a newer
    // moss binary.
    let asset_versions_changed = previous.asset_versions_changed(inputs.asset_versions);

    // Fourth: the build-global inputs to card rendering.
    let listing_globals = listing::listing_globals(
        inputs.project,
        inputs.dir_overrides,
        inputs.site_lang,
        inputs.layout.typesetting.as_deref(),
        inputs.math,
        inputs.build_day,
    );
    let listing_globals_changed = previous.digests_moved(DigestMap::ListingGlobals, &listing_globals);
    let image_placeholders = listing::image_placeholders(inputs.project);
    let image_placeholders_changed = previous.digests_moved(DigestMap::ImagePlaceholders, &image_placeholders);

    // Fifth: the build-global inputs to the nav language switcher, the
    // nav/footer link lists, and the subscribe-form language sections — see
    // `lang_switcher_globals`'s doc comment for why these are hashed whole
    // rather than attributed per page.
    let lang_globals = super::super::lang_roots::lang_switcher_globals(
        documents,
        inputs.site_lang,
        inputs.project.has_content_folders,
    );
    let lang_globals_changed = previous.digests_moved(DigestMap::LangGlobals, &lang_globals);

    // Sixth, seventh and eighth: the three per-language digests that let a
    // classified nav/title/breadcrumb-enable move narrow to "every page of
    // the affected language" instead of "every page" — see
    // `dependents`'s module doc for why these three specifically have no
    // existing digest to reuse (series siblings and folder-embed listings
    // both do; translation counterparts stays unmodeled). Unlike
    // `FullCause`'s other build-globals, a move here is NOT a full-render
    // bypass: it feeds the per-language widen inside the incremental branch
    // below instead.
    let mut nav_globals = dependents::nav_globals(documents, inputs.project.has_content_folders);
    dependents::fold_term_nav(&mut nav_globals, inputs.site_lang, &inputs.layout.term_nav, documents);
    let nav_globals_changed = previous.digests_moved(DigestMap::NavGlobals, &nav_globals);
    let home_title_globals = dependents::home_title_globals(documents, inputs.site_lang);
    let home_title_globals_changed = previous.digests_moved(DigestMap::HomeTitleGlobals, &home_title_globals);
    let home_breadcrumb_globals = dependents::home_breadcrumb_globals(documents);
    let home_breadcrumb_globals_changed =
        previous.digests_moved(DigestMap::HomeBreadcrumbGlobals, &home_breadcrumb_globals);
    // The languages nav or homepage title disagreed on — deduplicated once,
    // since both widen the render set the same way (every page of that
    // language). The breadcrumb enable/disable toggle is not per-language
    // (see `dependents::home_breadcrumb_globals`'s doc comment) and is
    // handled separately, below, as a site-wide widen.
    let widen_langs: HashSet<String> = nav_globals_changed
        .iter()
        .chain(home_title_globals_changed.iter())
        .cloned()
        .collect();
    let breadcrumb_enable_moved = !home_breadcrumb_globals_changed.is_empty();

    // Listing groups: computed unconditionally, because this build's digests
    // must be persisted for the NEXT build even when this one renders
    // everything.
    let card_reads = card_reads(documents, inputs.graph);
    let card_answers = card_answers(&card_reads);
    let card_answers_changed = previous.digests_moved(DigestMap::CardAnswers, &card_answers);
    let cards: Vec<_> = card_reads.iter().flat_map(|(reader, targets)| targets.iter().flatten().map(move |target| (*reader, *target))).collect();
    let folder_card_reads: Vec<(String, listing::GroupKey)> = cards
        .iter()
        .filter(|(_, target)| target.kind == moss_core::PageKind::Folder)
        .map(|(reader, target)| (PageKey::for_document(reader).cache_key().into_owned(), listing::folder_card_key(target)))
        .collect();
    let folder_card_keys: Vec<listing::GroupKey> = folder_card_reads.iter().map(|(_, key)| key.clone()).collect();
    let groups = ListingGroups::build(documents, inputs.project, &folder_card_keys);

    let full_cause = if !inputs.policy.skip_unchanged_renders {
        Some((FullCause::SkipDisabled, None))
    } else if previous.is_empty() {
        Some((FullCause::ColdCache, None))
    } else if !folder_pages_moved.is_empty() {
        Some((FullCause::FolderPageMoved, name_a_few(folder_pages_moved.iter().map(|key| PageKey::display_cache_key(key).to_string()).collect(), "page")))
    } else if !unclassified_surface_movers.is_empty() {
        Some((
            FullCause::SurfaceChanged,
            name_surface_movers(&unclassified_surface_movers, &previous, &current),
        ))
    } else if !site_features_changed.is_empty() {
        Some((FullCause::SiteFeaturesMoved, None))
    } else if !global_invalidator_changed.is_empty() {
        Some((FullCause::GlobalInvalidator, name_a_few(global_invalidator_changed, "page")))
    } else if asset_versions_changed {
        Some((FullCause::AssetVersionsMoved, None))
    } else if !listing_globals_changed.is_empty() {
        Some((FullCause::ListingGlobalsMoved, name_a_few(listing_globals_changed, "input")))
    } else if !lang_globals_changed.is_empty() {
        Some((FullCause::LangGlobalsMoved, name_a_few(lang_globals_changed, "input")))
    } else {
        None
    };

    let unsealed = previous.unsealed_pages_since(inputs.sealed_render_id);
    let stage_is_cached_render = previous.staged_its_render(inputs.staged_render_id);
    let (skip, reread, basis) = match full_cause {
        Some((cause, witness)) => (HashSet::new(), HashSet::new(), VerdictBasis::Full(cause, witness)),
        None => {
            let path_and_links: Vec<(String, &[moss_core::resolve::OutgoingLink])> = documents
                .iter()
                .filter_map(|doc| {
                    doc.source_path.as_ref().map(|p| (p.clone(), doc.outgoing_links.as_slice()))
                })
                .collect();
            // Transclusion edges. Until `embed_deps` was
            // threaded onto `ParsedDocument`, `back_embeds` was real machinery
            // over an empty relation for pages — `![[note.md]]` never produces
            // a `LinkType::Embed` outgoing link. Folding
            // them in here widens the render set to the pages a changed page's
            // bytes are spliced into, which is strictly more rendering, never
            // less.
            let embed_pairs: Vec<(&str, &str)> = documents
                .iter()
                .flat_map(|doc| {
                    doc.embed_deps
                        .iter()
                        .map(|(target, embedder)| (target.as_str(), embedder.as_str()))
                })
                .collect();
            let dep_graph = moss_core::dep_graph::DepGraph::build(
                path_and_links.iter().map(|(k, v)| (k.as_str(), *v)),
            )
            .with_embed_pairs(embed_pairs)
            .with_card_pairs(cards.iter().map(|(reader, target)| {
                (PageKey::for_document(target).cache_key(), PageKey::for_document(reader).cache_key())
            }));
            let mut render_set: HashSet<String> = changed.iter().cloned().collect();
            for path in &changed {
                render_set.extend(dep_graph.backlinks(path).iter().cloned());
                render_set.extend(dep_graph.back_embeds(path).iter().cloned());
                render_set.extend(dep_graph.back_cards(path).iter().cloned());
            }
            render_set.extend(card_answers_changed.iter().filter(|reader| current.contains_key(*reader)).cloned());
            // `changed` are distinct map keys and all landed in the set first.
            let by_backlink = render_set.len() - changed.len();

            // Listing hosts read each listed child's RAW BODY at render time,
            // and folder membership is a URL prefix rather than a link, so the
            // dependency graph has no edge for it. Before this model every page
            // that COULD host a listing rendered unconditionally. It now renders iff a group it reads has
            // a moved digest.
            //
            // An inline `![[/dir/]]` folder embed does NOT need to be listed
            // here: `expand_markers_in_documents` splices its listing into the
            // embedding page's own body during the whole-corpus passes above,
            // i.e. BEFORE these fingerprints are taken, so a child's edit
            // already moves the embedding page's facade.
            let mut by_listing_group = 0usize;
            for doc in documents {
                // A series-chain step reads its parent's listing for
                // prev/next ordering exactly the way a listing host reads a
                // listing (`listing::is_series_member`'s doc comment) — same
                // loop, same digest check, so it must not be skipped here.
                if !listing::hosts_listing(doc) && !listing::is_series_member(doc, documents) {
                    continue;
                }
                let page_key = crate::build::facade::PageKey::for_document(doc).cache_key().into_owned();
                if render_set.contains(&page_key) {
                    continue;
                }
                let dirty = match listing::groups_read_by(doc, documents) {
                    // Unknown host shape → render. rustc's `eval_always`:
                    // over-approximate is the only safe default, and it is
                    // what today's code does for all of them.
                    None => true,
                    Some(read) => read
                        .iter()
                        .any(|key| previous.listing_digest(key) != groups.digest(key)),
                };
                if dirty {
                    render_set.insert(page_key);
                    by_listing_group += 1;
                }
            }
            // A folder's card counts the pages beneath it: its readers read that group.
            for (reader, key) in &folder_card_reads {
                if previous.listing_digest(key) != groups.digest(key) && render_set.insert(reader.clone()) {
                    by_listing_group += 1;
                }
            }

            // The two channels with no pre-existing digest to fall through
            // into: a classified nav/title/breadcrumb-enable move widens to
            // every page of the affected language, and a folder-index
            // `label` move widens to that folder's breadcrumb descendants.
            // See `dependents`'s module doc for why these two specifically
            // need code here at all.
            let mut by_dependents = 0usize;
            if !widen_langs.is_empty() || breadcrumb_enable_moved {
                for doc in documents {
                    let path = crate::build::facade::PageKey::for_document(doc).cache_key().into_owned();
                    if render_set.contains(&path) {
                        continue;
                    }
                    let widen = breadcrumb_enable_moved
                        || widen_langs.contains(dependents::effective_lang(doc, inputs.site_lang).code());
                    if widen {
                        render_set.insert(path);
                        by_dependents += 1;
                    }
                }
            }
            for path in &surface_changed {
                let Some(doc) = doc_by_path.get(path.as_str()).filter(|d| d.kind == moss_core::PageKind::Folder) else { continue };
                if !moved_fields_by_path.get(path.as_str()).is_some_and(|moved| moved.iter().any(|f| f == "label")) {
                    continue;
                }
                for extra in dependents::breadcrumb_ancestor_descendants(doc, documents, inputs.project.has_content_folders) {
                    by_dependents += usize::from(render_set.insert(extra));
                }
            }

            let shows_one = pages_showing(&image_placeholders_changed, documents, &render_set, inputs);
            let (by_image_placeholder, deferred_to_settle) = if inputs.policy.defer_image_placeholders { (0, shows_one.len()) } else {
                let n = shows_one.len(); render_set.extend(shows_one); (n, 0)
            };

            render_set.extend(pages_naming(inputs.unsettled_cards, documents, &render_set, inputs));

            // `hashes.json` does not describe a page a newer render left on the
            // stage. When that render's slot pass finished, the stage holds its
            // final bytes and the next pass re-reads them for the entry;
            // otherwise the page is rendered again.
            let unchanged: Vec<&String> = current.keys().filter(|p| !render_set.contains(*p)).collect();
            let (newer, mut skip): (HashSet<String>, HashSet<String>) =
                unchanged.iter().map(|p| (*p).clone()).partition(|p| unsealed.contains(p));
            let reread = if stage_is_cached_render { skip.extend(newer.iter().cloned()); newer } else { HashSet::new() };
            let by_unsealed = unchanged.len() - skip.len();
            let basis = VerdictBasis::Incremental {
                tracked: current.len(),
                changed: changed.len(),
                surface_changed: surface_changed.len(),
                by_backlink,
                by_listing_group,
                groups: groups.len(),
                by_dependents,
                by_image_placeholder,
                deferred_to_settle,
                by_unsealed,
            };
            (skip, reread, basis)
        }
    };

    let kept = if basis.defers_to_settle() { image_placeholders_changed.as_slice() } else { &[] };
    let image_placeholders = previous.restore_previous_digests(DigestMap::ImagePlaceholders, image_placeholders, kept);
    let unsealed: std::collections::BTreeSet<String> =
        current.keys().filter(|p| unsealed.contains(*p) || !skip.contains(*p)).cloned().collect();
    let new_cache = FacadeCache::from_facades(current)
        .with_unsealed_pages(inputs.render_id, unsealed)
        .with_asset_versions(inputs.asset_versions.to_string())
        .with_listing_groups(groups.into_map())
        .with_digests(DigestMap::GlobalContributions, contributions)
        .with_digests(DigestMap::ListingGlobals, listing_globals)
        .with_digests(DigestMap::ImagePlaceholders, image_placeholders)
        .with_digests(DigestMap::LangGlobals, lang_globals)
        .with_digests(DigestMap::NavGlobals, nav_globals)
        .with_digests(DigestMap::HomeTitleGlobals, home_title_globals)
        .with_digests(DigestMap::HomeBreadcrumbGlobals, home_breadcrumb_globals)
        .with_digests(DigestMap::CardAnswers, card_answers)
        .with_digests(DigestMap::SiteFeatures, site_features);
    if let Err(e) = new_cache.save_kept(inputs.cache_path) {
        log::info!(target: "incremental", "failed to save facade cache: {e}");
    }

    let verdict = RenderVerdict { skip, reread, basis };
    verdict.log();
    verdict
}

/// Each page that draws cards through a page field placed at `end` or a grid
/// link cell, with the page each of those links names (`None` for a link that
/// names none), and each page of a thread with every other page of it. All
/// find their target only while rendering, so no outgoing link records them.
fn card_reads<'a>(
    documents: &'a [ParsedDocument],
    graph: Option<&'a moss_core::content_graph::ContentGraph>,
) -> Vec<(&'a ParsedDocument, Vec<Option<&'a ParsedDocument>>)> {
    let by_source: std::collections::HashMap<&str, &ParsedDocument> =
        documents.iter().filter_map(|d| Some((d.source_path.as_deref()?, d))).collect();
    documents
        .iter()
        .map(|reader| {
            let thread = reader.thread.iter().filter(|m| Some(m.source_path.as_str()) != reader.source_path.as_deref());
            let targets = crate::build::components::field_places::end_card_targets(reader, documents, graph)
                .chain(crate::build::render::grid_cells::card_targets(reader, documents, graph))
                .chain(thread.map(|m| by_source.get(m.source_path.as_str()).copied()))
                .collect();
            (reader, targets)
        })
        .filter(|(_, targets): &(_, Vec<_>)| !targets.is_empty())
        .collect()
}

/// One digest over what every page's shell reads from the whole site: the
/// asset set, the distinct feature sets its pages carry (a feature's sheet
/// can be linked after the asset set is fixed), and whether any page asks for
/// the sidebar layout; see `FacadeCache::site_features`.
fn site_features(documents: &[ParsedDocument], assets: &crate::build::types::SiteAssets) -> std::collections::BTreeMap<String, String> {
    let sets: std::collections::BTreeSet<String> = documents.iter().map(|doc| format!("{:?}", doc.features)).collect();
    let sidebar_layout = super::super::page_chrome::has_sidebar_layout(documents);
    std::collections::BTreeMap::from([("features".to_string(), facade::debug_hash(&(assets, sets, sidebar_layout)))])
}

/// Per card-drawing page, a digest of which page each of its card links
/// names. A page added, removed or renamed moves the answer of exactly the
/// readers whose links it satisfies or breaks.
fn card_answers(reads: &[(&ParsedDocument, Vec<Option<&ParsedDocument>>)]) -> std::collections::BTreeMap<String, String> {
    reads
        .iter()
        .map(|(reader, targets)| {
            let named: Vec<Option<std::borrow::Cow<'_, str>>> =
                targets.iter().map(|t| t.map(|t| PageKey::for_document(t).cache_key())).collect();
            (PageKey::for_document(reader).cache_key().into_owned(), facade::debug_hash(&named))
        })
        .collect()
}

/// The tracked pages outside `render_set` whose previous output names one of `outputs`.
fn pages_naming(outputs: &[String], documents: &[ParsedDocument], render_set: &HashSet<String>, inputs: &VerdictInputs<'_>) -> Vec<String> {
    if outputs.is_empty() {
        return Vec::new();
    }
    pages_whose_output(documents, render_set, inputs, |html, _| outputs.iter().any(|path| html.contains(path.as_str())))
}

/// The tracked pages outside `render_set` whose previous output shows one of
/// `images` (source paths, as `image_files` keys them).
///
/// The previous output is the only complete record of which page shows which
/// image: a body image, a listing card's cover and a hero reach HTML
/// through different code, but each decorates an element that carries
/// the image's own URL. Reads nothing when `images` is
/// empty, which is every build but the one after the encoder fills in
/// placeholders.
fn pages_showing(
    images: &[String],
    documents: &[ParsedDocument],
    render_set: &HashSet<String>,
    inputs: &VerdictInputs<'_>,
) -> Vec<String> {
    if images.is_empty() {
        return Vec::new();
    }
    // Each image under every URL it can be served at: its own (slugified)
    // path and its `.webp` variant. Matching the raw source path as well
    // costs nothing and only ever adds a page.
    let keys: HashSet<String> = images
        .iter()
        .flat_map(|path| {
            let served = moss_core::resolve::output_url::resolve_path_with_overrides(path, inputs.dir_overrides);
            let webp = moss_core::asset_paths::to_webp(&served);
            [path.clone(), served, webp]
        })
        .collect();
    pages_whose_output(documents, render_set, inputs, |html, doc| {
        crate::build::media::orphan_prune::references_in(html, &doc.url_path).iter().any(|r| keys.contains(r))
    })
}

/// A page whose output cannot be read counts as one, the fail-safe direction.
fn pages_whose_output(
    documents: &[ParsedDocument],
    render_set: &HashSet<String>,
    inputs: &VerdictInputs<'_>,
    matches: impl Fn(&str, &ParsedDocument) -> bool + Sync,
) -> Vec<String> {
    use rayon::prelude::*;
    documents
        .par_iter()
        .filter_map(|doc| {
            let page_key = crate::build::facade::PageKey::for_document(doc).cache_key().into_owned();
            if render_set.contains(&page_key) {
                return None;
            }
            let html = std::fs::read_to_string(inputs.output_dir.join(&doc.url_path));
            html.map_or(true, |html| matches(&html, doc)).then_some(page_key)
        })
        .collect()
}

/// Every body-derived value that reaches another page's HTML, folded in
/// source-path order so the digest is stable across a rebuild.
///
/// A home page contributes its extracted excerpt (`description_from_content`,
/// rung 6) — the one body-derived value another page reads. A slot page
/// contributes its whole facade, because `build/footer.rs` splices its
/// rendered body into every page verbatim.
///
/// Over-approximating is the safe direction here and this does it twice: the
/// excerpt is recomputed rather than read from a cache, and a page that is
/// BOTH a home and a slot contributes as a slot. Under-approximating would
/// serve a stale `<meta name="description">` site-wide.
fn global_contributions(
    documents: &[ParsedDocument],
    math: bool,
) -> std::collections::BTreeMap<String, String> {
    let mut parts: Vec<(String, String)> = Vec::new();
    for doc in documents {
        let path = crate::build::facade::PageKey::for_document(doc).cache_key().into_owned();
        let is_slot = doc.slot_only || doc.slot.is_some();
        // Every locale's home carries the global-listing content, not only `index.html`.
        let is_home = crate::build::render::lang_roots::is_home(doc);
        if is_slot {
            parts.push((path.clone(), crate::build::facade::compute_page_facade(doc)));
        } else if is_home {
            let excerpt =
                crate::build::page::meta::description_from_content(Some(&doc.content), math)
                    .unwrap_or_default();
            parts.push((path.clone(), excerpt));
        }
    }
    // Keyed by the contributing page. The parts were always computed here;
    // hashing them into one string was what left `FullCause::GlobalInvalidator`
    // unable to name the page it fired on.
    parts
        .into_iter()
        .map(|(path, value)| {
            (path, format!("{:016x}", xxhash_rust::xxh3::xxh3_64(value.as_bytes())))
        })
        .collect()
}

#[cfg(test)]
#[path = "verdict_tests.rs"]
mod tests;
