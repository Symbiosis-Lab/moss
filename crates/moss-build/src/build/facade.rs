//! Page facade fingerprints and the cross-build diff cache.
//!
//! A "facade" is a content fingerprint over every field of a `ParsedDocument`
//! another page's render could observe. It is computed from the `Debug`
//! representation rather than `Serialize`: several fields are
//! `#[serde(skip)]`/`#[specta(skip)]` for frontend reasons (they're derived
//! build state, not data the UI needs) while still being render-relevant —
//! `body_plan` is exactly what `generate_html` reads to produce a page's
//! HTML. `Debug` is unconditionally derived on `ParsedDocument` and, unlike
//! a hand-picked field list, cannot silently drop a newly-added field: if a
//! field doesn't implement `Debug`, the struct fails to compile, not the
//! facade silently to include it.
//!
//! `FacadeCache` persists the previous build's facades to
//! `.moss/build.nosync/cache/dep-cache.json` (`MossPaths::cache_dep_graph`) so a
//! save-triggered rebuild can diff against them — mirrors `HashIndex`
//! (`cache.rs`) for load/save shape, simplified because a facade IS the
//! content signature (no separate stat-based skip-hashing needed the way
//! `HashIndex` avoids re-hashing unchanged file bytes).
//!
//! The live consumer is the incremental render skip in
//! `build/render/blocking.rs`, which pairs the two fingerprints here with
//! rules this module deliberately does NOT encode — see `compute_page_surface`.

use crate::build::types::ParsedDocument;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Identity of a rendered document in the facade cache. Editorial provenance
/// remains on `ParsedDocument::source_path`; generated pages use their served
/// URL only for this cache's identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PageKey<'a> {
    Source(&'a str),
    Generated(&'a str),
}

impl<'a> PageKey<'a> {
    const GENERATED_PREFIX: &'static str = "\0generated:";

    pub(crate) fn for_document(doc: &'a ParsedDocument) -> Self {
        match doc.source_path.as_deref() {
            Some(path) => Self::Source(path),
            None => Self::Generated(&doc.url_path),
        }
    }

    /// Cache encoding only. A NUL cannot occur in a filesystem path, so the
    /// generated namespace cannot alias an authored source path.
    pub(crate) fn cache_key(self) -> Cow<'a, str> {
        match self {
            Self::Source(path) => Cow::Borrowed(path),
            Self::Generated(url) => Cow::Owned(format!("{}{url}", Self::GENERATED_PREFIX)),
        }
    }

    pub(crate) fn display_cache_key(key: &str) -> &str {
        key.strip_prefix(Self::GENERATED_PREFIX).unwrap_or(key)
    }
}

/// Compute a page's facade fingerprint (see module docs for what "facade" covers).
///
/// The body text does not go through `Debug`. `Debug for str` escapes every
/// character via `char::escape_debug`, which is a Unicode-table lookup per
/// char; on a large CJK site that was most of the whole incremental verdict.
/// Hashing the same bytes runs about two orders of magnitude faster. So the
/// three fields that carry the body (`content`, `html_content`, and the
/// `body_plan` segments that `html_content` is flattened from) are fed to the
/// digest as bytes, and only the page's remaining SHAPE is `Debug`-rendered.
///
/// What is hashed is unchanged — every byte of every field still reaches the
/// digest, so two documents differ here exactly when they differed before.
/// The blank-out discipline is unchanged too: a field added to
/// `ParsedDocument` still lands in the `Debug` half by default. A new field
/// carrying a large body would merely be slow again, never unhashed.
pub fn compute_page_facade(doc: &ParsedDocument) -> String {
    let mut doc = doc.clone();
    let mut hasher = Sha256::new();
    // Length-prefixed, so no two adjacent fields can trade bytes across the
    // boundary and collide (`content="ab", html=""` vs `content="a", html="b"`).
    for text in [&doc.content, &doc.html_content] {
        hasher.update((text.len() as u64).to_le_bytes());
        hasher.update(text.as_bytes());
    }
    doc.content = String::new();
    doc.html_content = String::new();
    // The page's HTML holds a line for its markdown copy, and none of the text.
    doc.markdown_copy = doc.markdown_copy.map(|_| Default::default());
    // The plan's SHAPE — segment boundaries, the lede split, typed grid cells
    // — still matters and still goes through `Debug`; only the emitted HTML
    // each segment carries is replaced by its own digest first.
    if let Some(plan) = doc.body_plan.as_mut() {
        plan.map_html(&|html| hash_str(html));
    }
    hasher.update(format!("{doc:?}").as_bytes());
    format!("{:x}", hasher.finalize())
}

/// SHA-256 over a value's `Debug` rendering — the one hashing convention this
/// feature uses, so a value that gains a field gains it in the fingerprint too
/// (or fails to compile). Shared with `build::parse_cache`, which fingerprints
/// Loop A's non-content inputs the same way.
///
/// The caller is responsible for feeding a value with a DETERMINISTIC `Debug`:
/// a `HashMap`'s iteration order is per-instance random, so map-shaped inputs
/// must be converted to `BTreeMap`/sorted `Vec` first, or every page "changes"
/// on a zero-edit rebuild.
pub fn debug_hash<T: std::fmt::Debug>(value: &T) -> String {
    hash_str(&format!("{value:?}"))
}

/// SHA-256 over an already-rendered `Debug` string.
///
/// Split out of [`debug_hash`] so the surface can hash one rendering and
/// decompose that same rendering into per-field digests. Rendering twice
/// would let the fingerprint and its own explanation drift.
fn hash_str(rendered: &str) -> String {
    let digest = Sha256::digest(rendered.as_bytes());
    format!("{digest:x}")
}

/// Compute a page's **surface** fingerprint: everything in the facade except
/// the five excluded fields (four body-only, plus `lang` — see
/// `surface_debug`'s comment on `lang` for why it moved out).
///
/// The facade answers "does THIS page need re-rendering"; the surface answers
/// "could this page's change alter some OTHER page's HTML by a route the
/// dependency graph cannot see". Only a handful of fields
/// are excluded, and the exclusion is written as a blank-out on a clone rather
/// than a hand-picked include list, so a field added to `ParsedDocument`
/// lands in the surface by default — the rot direction is "more full
/// renders," never "silently skip a page that should have rendered."
///
/// **The surface alone is not a safety argument.** A 2026-07-31 audit of every
/// cross-page read of another document's body found three
/// routes by which one page's raw markdown reaches another page's HTML with
/// no metadata field moving and no link edge to follow:
///
/// 1. Listing hosts derive a listed child's card excerpt — and the listing's
///    style — from the child's `content` when the child has no frontmatter
///    `description:` (`build/folder_embed.rs`).
/// 2. The root homepage's `content` is the last fallback of the description
///    chain, so it lands in EVERY page's `<meta name="description">`.
/// 3. A slot page's rendered body (`footer.md`) is injected into every page.
///
/// So the surface is only half the gate. Routes 2 and 3 are closed by a
/// full-render fallback when a homepage or slot page changes. **Route 1 is
/// closed by a THIRD fingerprint** — the listing group digest
/// (`build/render/incremental/listing.rs`), which hashes the
/// *resolved* excerpt and the member-derived listing plan per folder group.
/// It used to be closed instead by rendering every listing host
/// unconditionally, which cost 114 of 214 pages on every save.
///
/// The listing projection is deliberately NOT folded in here. A non-empty
/// `surface_changed` forces a full site render, so folding the excerpt into
/// the surface would make every body edit a full render — strictly worse than
/// the predicate it replaces. The blast radius of a moved projection must be
/// *the group*, not the site; that difference is the entire point.
///
/// Note in particular that `ParsedDocument::description` is the FRONTMATTER
/// field only — the auto-extracted excerpt is computed at render time and is
/// invisible here.
pub fn compute_page_surface(doc: &ParsedDocument) -> String {
    hash_str(&surface_debug(doc))
}

/// The exact `Debug` rendering [`compute_page_surface`] hashes.
///
/// One function, two readers: the fingerprint hashes the whole string, and
/// [`surface_field_digests`] splits the same string into per-field digests so
/// a `SurfaceChanged` verdict can name the field that moved instead of only
/// the page. See the module docs on the blank-out discipline — a field added
/// to `ParsedDocument` lands in the surface, and in its explanation, with
/// nothing to maintain here.
fn surface_debug(doc: &ParsedDocument) -> String {
    let mut stripped = doc.clone();
    stripped.content = String::new();
    stripped.html_content = String::new();
    stripped.body_plan = None;
    stripped.markdown_copy = None;
    stripped.outgoing_links = Vec::new();
    // Same class as `outgoing_links`: which files this page transcludes is a
    // fact about its own body, invisible to any other page's render. It stays
    // in the FACADE (a retargeted embed does change this page's HTML) and out
    // of the surface.
    stripped.embed_deps = Vec::new();
    // Body-only, read only by the page's own repeat note: left in, a page gaining an embedded page would move every host's surface.
    stripped.embedded_listing_urls = Default::default();
    // Body-derived, read elsewhere only by a card: a card's reader follows it
    // by its card edge, a listing host by its group digest.
    stripped.opening = None;
    // Also body-only, and the one that made this measurable. `hero_html` is
    // the page's own rendered hero, read by exactly one place —
    // `generate_html_inner`'s `hero_section: doc.and_then(|d| d.hero_html…)`
    // — for the page being rendered. No other page observes it. It stays in
    // the FACADE, because it is this page's HTML.
    //
    // Leaving it in the surface coupled the gate to image metadata: the hero
    // markup bakes the image's dimensions, LQIP and dominant colour, and the
    // background media phase fills those in AFTER the build that first sees
    // the image. So every hero-bearing page's surface moved as soon as its
    // cover was enriched, and one enriched cover full-renders the site.
    // That costs several hundred milliseconds per edit on a large site.
    //
    // `hero_image_url` — the genuinely cross-page half, read by the homepage
    // — deliberately stays.
    stripped.hero_html = None;
    // The header's ink is read from the same picture, and is as much the page's own.
    stripped.header_over = None;
    // Whether this page has a contents bar is its own chrome.
    stripped.contents_list = false;
    // What this page loads is this page's own head, and its facade covers it.
    // A slot page's assets go on every page, so those stay.
    if !doc.slot_only {
        stripped.features.block_assets = Default::default();
    }
    // The plan a `from=` hero is drawn from carries the same rendered markup.
    stripped.hero_from = None;
    // The count belongs to this page's article header, not its cross-page surface.
    stripped.article_text_count = 0;
    // The places JSON URL is embedded in the explorer-root map on this page
    // only. Its hash belongs in this page's facade, but it has no downstream
    // reader and must not widen a shared surface invalidation.
    stripped.explorer_places_hash = None;
    // The other pages of a thread read it as card reads (the verdict's
    // `card_reads`), which re-render exactly them. `in_reply_to` is read only
    // to join threads: each page whose thread it changes carries that thread
    // in its own facade, and the stylesheet it ships is in the site features.
    stripped.thread = Vec::new();
    stripped.declared.remove(moss_core::fields::IN_REPLY_TO);
    stripped.raw_frontmatter.remove(moss_core::fields::IN_REPLY_TO);
    // `slug` moves in lockstep with `title` (`markdown/pipeline.rs`'s
    // `generate_slug(&title)`) but, unlike `title`, has NO reader at all:
    // grepping every `.slug` access across `moss-build` and `moss-core`
    // finds only its own assignment sites (the real one and a synthetic-page
    // one) and unrelated `Heading::slug` hits (a different struct, anchor
    // text for in-page headings). Nothing renders it, on this page or any
    // other. Left in the surface it defeated exactly the narrowing added
    // below: `title` is classified
    // (`render::incremental::dependents::field_is_classified`), but `slug`
    // is not, so every title edit anywhere still carried an unclassified
    // field into `moved_surface_fields` and forced `FullCause::SurfaceChanged`
    // regardless. It stays in the FACADE (nothing here claims it can't affect
    // some future per-page use) and comes out of the surface only.
    stripped.slug = String::new();
    // `lang` — audited again after an earlier pass called `lang`
    // "genuinely cross-page-visible" and stopped there. Re-auditing every
    // cross-page read of another document's `lang` (not just this page's own —
    // that stays in the FACADE and re-renders this page as normal) found
    // exactly two channels, and both are already covered by something OTHER
    // than this field:
    //
    // 1. Translation siblings. `i18n::link::build_translation_links` snapshots
    //    each doc's own `lang` into every OTHER doc's `translations: Vec<TranslationLink>`
    //    at the reduce phase — recomputed on every build, before this
    //    fingerprint is taken (`render/blocking.rs` builds links, then calls
    //    `incremental::verdict::compute`). `translations` stays in the
    //    surface (nothing strips it), so a lang change already moves every
    //    sibling's OWN surface and they re-render — narrowly, not site-wide.
    //    `build/page/meta.rs::build_hreflang_link_tags` and
    //    `render/html.rs`'s switcher both read this same field, never a
    //    sibling's raw `.lang`.
    // 2. The nav language switcher (`render/lang_roots.rs::site_lang_roots` +
    //    `site_publishes_multiple_languages`, read by EVERY page's footer via
    //    `render/html.rs`'s `nav_builder.with_translations`) and the
    //    subscribe-form language sections
    //    (`features/email.rs::derive_language_sections`). Both walk the WHOLE
    //    corpus's `lang` — not just homepage roots — so no per-page surface
    //    field can carry this; it is closed instead by
    //    `render::lang_roots::lang_switcher_globals`, a build-global digest
    //    (`FullCause::LangGlobalsMoved`) hashing what those three functions
    //    actually compute, mirroring how the listing group digest closed the
    //    listing-host case above.
    //
    // What would break this: a NEW consumer that reads some OTHER document's
    // raw `.lang` outside `translations` and outside `lang_switcher_globals`'s
    // three functions. Grep `\.lang\b` across `build/` before trusting this
    // comment on a future change — the two channels above were exhaustive as
    // of this audit, not by construction.
    stripped.lang = crate::i18n::Language::default();
    // `raw_frontmatter` is kept in the surface (nothing above blanks it) as
    // the catch-all that lets an unmodeled or plugin-only key (`syndicated:`
    // and friends) still reach here — but that means it duplicates every
    // OTHER surface field the frontmatter also sets. Left whole, editing
    // only `order:` moves the opaque `raw_frontmatter` field right beside
    // the named, classifiable `order` field, and an opaque move can never
    // be classified. Stripping the keys that already have their own
    // dedicated field removes exactly that duplication, not the catch-all
    // itself — see `dependents::strip_typed_frontmatter_keys`.
    crate::build::render::incremental::dependents::strip_typed_frontmatter_keys(&mut stripped.raw_frontmatter);
    // A page's uid reaches only its own HTML (its comment thread's key), which
    // the page facade covers.
    stripped.uid = None;
    format!("{:?}", stripped)
}

/// Width of one per-field digest inside [`PageFingerprints::fields`].
///
/// Four bytes is plenty because this is a DIAGNOSTIC: a collision costs one
/// unnamed field in a log line. It can never change a render verdict — the
/// authority is `surface`, hashed whole and at full width.
const FIELD_DIGEST_HEX: usize = 8;

/// Split a derived-`Debug` rendering — `Name { a: 1, b: "x" }` — into its
/// top-level `(field, value)` pairs.
///
/// Returns `None` for anything that is not exactly that shape, so a
/// hand-written `Debug` impl (or a nested value reached by mistake) degrades
/// to "no attribution" rather than to a confident wrong one. Nesting is
/// tracked through `{}`, `[]` and `()`, and string literals are skipped whole
/// so a `, ` or a brace inside a page's own markdown cannot split a field.
fn split_debug_fields(rendered: &str) -> Option<Vec<(&str, &str)>> {
    let open = rendered.find(" { ")?;
    if !rendered.ends_with(" }") {
        return None;
    }
    let inner = rendered.get(open + 3..rendered.len() - 2)?;

    let bytes = inner.as_bytes();
    let mut chunks: Vec<&str> = Vec::new();
    let (mut depth, mut in_string, mut escaped, mut start) = (0usize, false, false, 0usize);
    for (i, &c) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == b'\\' {
                escaped = true;
            } else if c == b'"' {
                in_string = false;
            }
            continue;
        }
        match c {
            b'"' => in_string = true,
            b'{' | b'[' | b'(' => depth += 1,
            b'}' | b']' | b')' => depth = depth.checked_sub(1)?,
            b',' if depth == 0 => {
                chunks.push(inner.get(start..i)?);
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth != 0 || in_string {
        return None;
    }
    chunks.push(inner.get(start..)?);

    chunks
        .into_iter()
        .map(|chunk| {
            let (name, value) = chunk.split_once(": ")?;
            let name = name.trim();
            let valid = !name.is_empty()
                && !name.starts_with(|c: char| c.is_ascii_digit())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            valid.then_some((name, value))
        })
        .collect()
}

/// The surface's field names, in the order [`PageFingerprints::fields`]
/// digests them.
///
/// Read off `ParsedDocument::default()`'s own `Debug` rather than a written
/// list, for the same reason the surface is a blank-out rather than an
/// include list: a field added to the struct appears here by itself. Empty
/// when the rendering does not parse, which reads downstream as "cannot
/// attribute".
pub fn surface_field_names() -> Vec<String> {
    split_debug_fields(&surface_debug(&ParsedDocument::default()))
        .map(|fields| fields.iter().map(|(name, _)| (*name).to_string()).collect())
        .unwrap_or_default()
}

/// Per-field digests over a surface rendering, concatenated in
/// [`surface_field_names`] order. Empty when the rendering does not parse.
fn surface_field_digests(rendered: &str) -> String {
    let Some(fields) = split_debug_fields(rendered) else {
        return String::new();
    };
    let mut out = String::with_capacity(fields.len() * FIELD_DIGEST_HEX);
    for (_, value) in fields {
        out.extend(hash_str(value).chars().take(FIELD_DIGEST_HEX));
    }
    out
}

/// The names of the surface fields that differ between two `fields` strings.
///
/// Returns nothing at all — rather than a guess — when either side is missing
/// (a cache written before this existed) or when the widths disagree, which
/// is what a `ParsedDocument` that gained a field between the two builds looks
/// like. A wrong field name is worse than none: this whole mechanism exists
/// because three separate diagnoses of one full render each named a different
/// wrong field.
pub fn moved_surface_fields(previous: &str, current: &str, names: &[String]) -> Vec<String> {
    let expected = names.len() * FIELD_DIGEST_HEX;
    if names.is_empty() || previous.len() != expected || current.len() != expected {
        return Vec::new();
    }
    previous
        .as_bytes()
        .chunks_exact(FIELD_DIGEST_HEX)
        .zip(current.as_bytes().chunks_exact(FIELD_DIGEST_HEX))
        .zip(names)
        .filter(|((prev, cur), _)| prev != cur)
        .map(|(_, name)| name.clone())
        .collect()
}

/// Both fingerprints for one page. Stored together so a single cache file
/// answers both questions the incremental gate asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFingerprints {
    pub facade: String,
    pub surface: String,
    /// Per-field digests of this page's surface, concatenated in
    /// [`surface_field_names`] order — the explanation of `surface`, never an
    /// input to any verdict.
    ///
    /// It costs ~500 bytes per page in `dep-cache.json` on a large site and buys a `SurfaceChanged` line that
    /// names the field. That trade was made after a full render whose cause
    /// took three diagnoses to find, two of them wrong, because the only
    /// evidence a whole-struct hash leaves is "something moved".
    ///
    /// `serde(default)` reads a cache written before this field existed as
    /// `""`, which [`moved_surface_fields`] declines to attribute rather than
    /// guessing over.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fields: String,
    /// An authored page that is neither a folder's page nor a home, recorded
    /// here so a page that has left is judged by what it was. A cache written
    /// without it reads every page as not plain, which renders everything.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
}

/// What a page's own render takes from site settings, decided for that page
/// and folded into its facade.
#[derive(Debug, Clone, Default)]
pub struct ShellFacts {
    /// `render::page_chrome::has_path_menu`.
    pub path_menu: bool,
    /// The head elements the page's copy records ask for (`LayoutConfig::page_link`).
    pub verify_link: Option<String>,
}

impl PageFingerprints {
    pub fn of(doc: &ParsedDocument, shell: ShellFacts) -> Self {
        let surface = surface_debug(doc);
        Self {
            facade: hash_str(&format!("{}{shell:?}", compute_page_facade(doc))),
            fields: surface_field_digests(&surface),
            surface: hash_str(&surface),
            plain: doc.source_path.is_some() && doc.kind != moss_core::PageKind::Folder && !crate::build::render::lang_roots::is_home(doc),
        }
    }
}

/// Cross-build cache of per-page fingerprints, keyed by `PageKey::cache_key`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FacadeCache {
    entries: HashMap<String, PageFingerprints>,
    /// A hash of every content-addressed asset version whose filename appears
    /// in emitted HTML — the stylesheet and moss's own JS bundles.
    ///
    /// A build-global, not a per-page fact, and the reason it lives here
    /// rather than in `PageFingerprints`: these assets are referenced by
    /// content-hashed filename (`_moss/style.<hash>.css`). When one changes,
    /// the new file is written and the old one is **deleted**
    /// (`remove_stale_files` unlinks anything absent from this build's
    /// manifest), so every page's `<link href>`/`<script src>` must be
    /// rewritten — including the pages whose own fingerprints did not move
    /// and which the incremental skip would otherwise carry forward verbatim.
    /// The result would be a site that has lost its stylesheet everywhere
    /// except the page that happened to be edited.
    ///
    /// **Keyed on the version, not on what produced it.** An earlier draft
    /// hashed `SiteAssets` — which optional CSS partials this build ships —
    /// but that is one hop upstream of the fact that names the file.
    /// `css_version` also moves for a `tokens.json` edit, a `site.css` edit,
    /// a change to `minify_css`, or simply a newer moss binary, and every one
    /// of those has the same carried-forward-URL exposure. Hash the fact.
    ///
    /// `serde(default)` so a cache written before this field existed loads as
    /// `""`, mismatches any real version, and forces exactly one full render.
    /// Fail-safe in the correct direction.
    #[serde(default)]
    asset_versions: String,
    /// Per-listing-group digests, keyed by
    /// `GroupKey::id()`.
    ///
    /// **Only digests cross builds.** The group graph itself is rebuilt from
    /// scratch every build — ~120 groups × 214 docs of `starts_with` is
    /// sub-millisecond — so there is nothing to maintain incrementally.
    ///
    /// `serde(default)` gives an empty map for a cache written before this
    /// field existed. Every group then reads as "moved", so every listing host
    /// renders exactly once and the next build settles — the same fail-safe
    /// direction as `asset_versions`.
    #[serde(default)]
    listing_groups: std::collections::BTreeMap<String, crate::build::render::incremental::listing::GroupDigest>,
    /// Digest of every body-derived value that reaches OTHER pages' HTML —
    /// the narrow replacement for "any global-invalidator page's facade
    /// moved". See `render::incremental::verdict::global_contributions` for
    /// what goes in and why that list is exhaustive.
    ///
    /// The point of narrowing it: a home page's whole body used to invalidate
    /// the site, so every save while editing the homepage re-rendered every
    /// page of a large site when the only thing other pages read from
    /// it is its extracted excerpt — which most edits do not touch at all.
    ///
    /// **Keyed by the page that contributes.** It was one digest over all of
    /// them, which told a reader that *a* global-invalidator page changed and
    /// left them to work out which — on a vault with a footer, a homepage and
    /// three language homes, that is a bisect. The parts already existed at
    /// the point the digest was taken; only the key was being thrown away.
    ///
    /// `serde(default)` gives an empty map for a cache written before this
    /// existed. Every current key then reads as moved, so exactly one full
    /// render happens and the next build settles — same fail-safe direction
    /// as `asset_versions`.
    #[serde(default)]
    global_contributions: std::collections::BTreeMap<String, String>,
    /// Build-global inputs to card rendering that no per-child projection
    /// covers (FM-4): `math`, typesetting, site language, `dir_overrides`,
    /// media dimensions, and the two `ProjectStructure` flags that feed the
    /// membership selector directly. A mismatch is a full-render bypass.
    ///
    /// **Keyed by input**, for the same reason as `global_contributions` and
    /// with a sharper edge: `image_files` and `video_files` are in here, so
    /// an image arriving full-renders the site through this branch — which
    /// is the exact class of silent whole-site render this vault has produced
    /// twice. One digest could not say that; eight named ones can. An image
    /// being enriched with its placeholder no longer does; see
    /// `image_placeholders` below.
    #[serde(default)]
    listing_globals: std::collections::BTreeMap<String, String>,
    /// Per image, a digest of the placeholder fields `listing_globals` leaves
    /// out of `image_files` (`render::incremental::listing::image_placeholders`).
    /// A move re-renders the pages that show the image, not the site.
    ///
    /// Invariant: per image, the recorded digest is the oldest placeholder a
    /// page of this generation may still show. A build that leaves those
    /// pages to the settled build records the digest they still show
    /// ([`Self::restore_previous_digests`]), so whichever build comes next
    /// renders them.
    ///
    /// `serde(default)` gives an empty map for a cache written before this
    /// existed, so every image reads as moved and every page that shows one
    /// renders once.
    #[serde(default)]
    image_placeholders: std::collections::BTreeMap<String, String>,
    /// Build-global inputs to the nav language switcher and the subscribe-form
    /// language sections (`build::render::lang_roots::lang_switcher_globals`):
    /// `lang_roots`, `lang_multi`, `lang_email_sections`. A mismatch is a
    /// full-render bypass, same shape as `listing_globals` and for the same
    /// reason — both are rendered into every page, so there is no group
    /// narrower than the site to invalidate at.
    ///
    /// `serde(default)` gives an empty map for a cache written before this
    /// field existed. Every current key then reads as moved, so exactly one
    /// full render happens and the next build settles — same fail-safe
    /// direction as `asset_versions`.
    #[serde(default)]
    lang_globals: std::collections::BTreeMap<String, String>,
    /// Per-language digest of that language's nav bar membership/order
    /// (`render::incremental::dependents::nav_globals`) — the first of the
    /// three per-language digests that let a `SurfaceChanged` verdict narrow
    /// to "every page of the affected language" instead of the whole site.
    ///
    /// `serde(default)` gives an empty map for a cache written before this
    /// field existed, so every language reads as moved on the first build
    /// after upgrading — the same one-time, fail-safe-direction cost
    /// `asset_versions`/`listing_globals`/`lang_globals` all pay.
    #[serde(default)]
    nav_globals: std::collections::BTreeMap<String, String>,
    /// Per-language digest of that language's home-page title
    /// (`render::incremental::dependents::home_title_globals`). See
    /// `nav_globals`'s field docs for the shared rationale and fail-safe
    /// direction.
    #[serde(default)]
    home_title_globals: std::collections::BTreeMap<String, String>,
    /// Per-language digest of that language's home page's `breadcrumb:`
    /// site-wide toggle (`render::incremental::dependents::home_breadcrumb_globals`).
    /// See `nav_globals`'s field docs.
    #[serde(default)]
    home_breadcrumb_globals: std::collections::BTreeMap<String, String>,
    /// Per card-drawing page, a digest of which page each of its `end` and
    /// grid card links names (`render::incremental::verdict::card_answers`).
    /// A move renders that reader.
    #[serde(default)]
    card_answers: std::collections::BTreeMap<String, String>,
    /// One digest over the site's asset set and the distinct feature sets its
    /// pages carry. Both decide the sheets and scripts every page's shell
    /// links, so a move renders everything.
    #[serde(default)]
    site_features: std::collections::BTreeMap<String, String>,
    /// The render that wrote this cache; see [`SiteHashes::render_id`].
    ///
    /// [`SiteHashes::render_id`]: crate::types::content::SiteHashes::render_id
    #[serde(default)]
    render_id: Option<String>,
    /// Pages rendered since the render `hashes.json` describes: on the stage,
    /// their bytes may be ones that manifest never hashed.
    #[serde(default)]
    unsealed_pages: std::collections::BTreeSet<String>,
}

/// Which keys differ between two digest maps — sorted, and including keys
/// present on only one side.
///
/// Empty means identical, which is the only thing the old whole-map `!=`
/// could say. Everything else here exists so a full-render verdict can name
/// its witness: the digests were always per-part, and collapsing them into
/// one string discarded the only evidence a reader had.
fn moved_keys(
    previous: &std::collections::BTreeMap<String, String>,
    current: &std::collections::BTreeMap<String, String>,
) -> Vec<String> {
    let mut moved: Vec<String> = current
        .iter()
        .filter(|(k, v)| previous.get(*k) != Some(*v))
        .map(|(k, _)| k.clone())
        .collect();
    moved.extend(previous.keys().filter(|k| !current.contains_key(*k)).cloned());
    moved.sort();
    moved.dedup();
    moved
}

/// The per-part digest maps `FacadeCache` keeps, one per field of the
/// same name. They share one shape and one comparison ([`moved_keys`]); they
/// differ only in what a move obliges the caller to render.
#[derive(Debug, Clone, Copy)]
pub enum DigestMap {
    GlobalContributions,
    ListingGlobals,
    ImagePlaceholders,
    LangGlobals,
    NavGlobals,
    HomeTitleGlobals,
    HomeBreadcrumbGlobals,
    CardAnswers,
    SiteFeatures,
}

/// The cache each file last held when this process saved it, so a watch or
/// app session does not parse it again every render. The stamp is the file's
/// after that save: once another process (a CLI build of the same folder)
/// rewrites the file, the kept cache describes a stage that is gone.
static KEPT: crate::build::cache::ProcessMemo<(FileStamp, FacadeCache)> =
    crate::build::cache::ProcessMemo::new(crate::build::cache::ROOTS);

#[derive(PartialEq)]
struct FileStamp(u64, std::time::SystemTime, u64);

impl FileStamp {
    /// The inode tells two saves apart where the modification time is too
    /// coarse to: each save renames a temp file created while the old one
    /// still existed, so consecutive saves never share one.
    fn of(path: &Path) -> Option<Self> {
        let md = fs::metadata(path).ok()?;
        #[cfg(unix)]
        let inode = std::os::unix::fs::MetadataExt::ino(&md);
        #[cfg(not(unix))]
        let inode = 0;
        Some(Self(md.len(), md.modified().ok()?, inode))
    }
}

impl FacadeCache {
    /// Load a facade cache from a JSON file on disk. Returns an empty cache
    /// if the file doesn't exist or can't be parsed — same fail-open
    /// behavior as `HashIndex::load` (a missing/corrupt cache just means
    /// every page facade-diffs as new, i.e. falls back to full rebuild).
    pub fn load(path: &Path) -> Self {
        let Ok(data) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&data).unwrap_or_default()
    }

    /// Save the facade cache to a JSON file on disk (atomic write, same
    /// `.pending`-suffixed temp-then-rename shape as `HashIndex::save` — see
    /// that method's doc comment for the iCloud-exclusion rationale).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            crate::build::io_utils::create_output_dir_all(parent)
                .map_err(|e| format!("Failed to create dir {}: {}", parent.display(), e))?;
        }
        let json = serde_json::to_string(self)
            .map_err(|e| format!("Failed to serialize FacadeCache: {}", e))?;
        let tmp = path.with_extension(format!("json.pending.{}", uuid::Uuid::new_v4()));
        fs::write(&tmp, json.as_bytes())  // allow:raw_write the temp for this cache's own atomic save under .moss/cache
            .map_err(|e| format!("Failed to write {}: {}", tmp.display(), e))?;
        // allow:unlink rename into place outside staging
        fs::rename(&tmp, path)
            .map_err(|e| format!("Failed to rename {} -> {}: {}", tmp.display(), path.display(), e))
    }

    /// [`Self::load`], from this process's last [`Self::save_kept`] while the
    /// file is still the one it wrote.
    pub fn load_kept(path: &Path) -> Self {
        match (KEPT.take(path), FileStamp::of(path)) {
            (Some((saved, cache)), Some(now)) if saved == now => cache,
            _ => Self::load(path),
        }
    }

    /// [`Self::save`], keeping the cache for the next [`Self::load_kept`].
    pub fn save_kept(self, path: &Path) -> Result<(), String> {
        self.save(path)?;
        if let Some(stamp) = FileStamp::of(path) {
            KEPT.keep(path, (stamp, self));
        }
        Ok(())
    }

    /// Build a cache directly from this build's computed fingerprints (the
    /// shape to `save()` after a build completes).
    pub fn from_facades(entries: HashMap<String, PageFingerprints>) -> Self {
        Self {
            entries,
            asset_versions: String::new(),
            listing_groups: std::collections::BTreeMap::new(),
            listing_globals: std::collections::BTreeMap::new(),
            image_placeholders: std::collections::BTreeMap::new(),
            global_contributions: std::collections::BTreeMap::new(),
            lang_globals: std::collections::BTreeMap::new(),
            nav_globals: std::collections::BTreeMap::new(),
            home_title_globals: std::collections::BTreeMap::new(),
            home_breadcrumb_globals: std::collections::BTreeMap::new(),
            card_answers: std::collections::BTreeMap::new(),
            site_features: std::collections::BTreeMap::new(),
            render_id: None,
            unsealed_pages: std::collections::BTreeSet::new(),
        }
    }

    /// Record this build's per-group listing digests. Chained onto
    /// `from_facades` alongside `with_asset_versions`.
    pub fn with_listing_groups(
        mut self,
        groups: std::collections::BTreeMap<
            String,
            crate::build::render::incremental::listing::GroupDigest,
        >,
    ) -> Self {
        self.listing_groups = groups;
        self
    }

    /// This build's digest for one listing group, as the cache-writing build
    /// recorded it. `None` means the group is unknown to the cache, which the
    /// caller must read as "moved".
    pub fn listing_digest(
        &self,
        key: &crate::build::render::incremental::listing::GroupKey,
    ) -> Option<&crate::build::render::incremental::listing::GroupDigest> {
        self.listing_groups.get(&key.id())
    }

    fn digests(&self, which: DigestMap) -> &std::collections::BTreeMap<String, String> {
        match which {
            DigestMap::GlobalContributions => &self.global_contributions,
            DigestMap::ListingGlobals => &self.listing_globals,
            DigestMap::ImagePlaceholders => &self.image_placeholders,
            DigestMap::LangGlobals => &self.lang_globals,
            DigestMap::NavGlobals => &self.nav_globals,
            DigestMap::HomeTitleGlobals => &self.home_title_globals,
            DigestMap::HomeBreadcrumbGlobals => &self.home_breadcrumb_globals,
            DigestMap::CardAnswers => &self.card_answers,
            DigestMap::SiteFeatures => &self.site_features,
        }
    }

    /// Record this build's digests for `which`. Chained onto `from_facades`.
    pub fn with_digests(mut self, which: DigestMap, digests: std::collections::BTreeMap<String, String>) -> Self {
        *match which {
            DigestMap::GlobalContributions => &mut self.global_contributions,
            DigestMap::ListingGlobals => &mut self.listing_globals,
            DigestMap::ImagePlaceholders => &mut self.image_placeholders,
            DigestMap::LangGlobals => &mut self.lang_globals,
            DigestMap::NavGlobals => &mut self.nav_globals,
            DigestMap::HomeTitleGlobals => &mut self.home_title_globals,
            DigestMap::HomeBreadcrumbGlobals => &mut self.home_breadcrumb_globals,
            DigestMap::CardAnswers => &mut self.card_answers,
            DigestMap::SiteFeatures => &mut self.site_features,
        } = digests;
        self
    }

    /// The keys of `which` that moved since the cache-writing build. What a
    /// move obliges the caller to render is on each field's docs.
    pub fn digests_moved(&self, which: DigestMap, current: &std::collections::BTreeMap<String, String>) -> Vec<String> {
        moved_keys(self.digests(which), current)
    }

    /// `current` with the digest this cache recorded for each of `keys` put
    /// back, and a key it did not record dropped, so the next build sees them
    /// moved again.
    pub fn restore_previous_digests(
        &self,
        which: DigestMap,
        mut current: std::collections::BTreeMap<String, String>,
        keys: &[String],
    ) -> std::collections::BTreeMap<String, String> {
        let previous = self.digests(which);
        for key in keys {
            match previous.get(key) {
                Some(old) => current.insert(key.clone(), old.clone()),
                None => current.remove(key),
            };
        }
        current
    }

    /// Record this build's asset versions, so the next build can detect one
    /// moving. Chained onto `from_facades`.
    pub fn with_asset_versions(mut self, versions: String) -> Self {
        self.asset_versions = versions;
        self
    }

    /// True when this build's content-addressed asset filenames differ from
    /// the ones the cache-writing build emitted. Callers must treat it as a
    /// global invalidator — see the `asset_versions` field docs.
    pub fn asset_versions_changed(&self, current: &str) -> bool {
        self.asset_versions != current
    }

    /// Record the render writing this cache and the pages it leaves on the
    /// stage that no sealed manifest has hashed yet.
    pub fn with_unsealed_pages(mut self, render_id: Option<&str>, pages: std::collections::BTreeSet<String>) -> Self {
        self.render_id = render_id.map(str::to_string);
        self.unsealed_pages = pages;
        self
    }

    /// The pages whose stage bytes the manifest of `sealed_render_id` may not
    /// describe: none when that manifest is this cache's own render.
    pub fn unsealed_pages_since(&self, sealed_render_id: Option<&str>) -> std::collections::BTreeSet<String> {
        if self.render_id.as_deref() == sealed_render_id {
            return Default::default();
        }
        self.unsealed_pages.clone()
    }

    /// True when the stage holds this cache's render: its slot pass ended and
    /// none has started since.
    pub fn staged_its_render(&self, staged_render_id: Option<&str>) -> bool {
        self.render_id.is_some() && self.render_id.as_deref() == staged_render_id
    }

    /// True when this cache holds nothing — a cold or unreadable cache, which
    /// every caller must treat as "render everything."
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The page identities that entered since this cache was written, and
    /// those of the pages that entered or left that are not plain articles
    /// (each judged by the fingerprint written when it was present), each sorted.
    pub fn membership(&self, current: &HashMap<String, PageFingerprints>) -> (Vec<String>, Vec<String>) {
        let mut entered: Vec<String> = current.keys().filter(|p| !self.entries.contains_key(*p)).cloned().collect();
        let mut not_plain: Vec<String> = current
            .iter()
            .filter(|(p, f)| !f.plain && !self.entries.contains_key(*p))
            .chain(self.entries.iter().filter(|(p, f)| !f.plain && !current.contains_key(*p)))
            .map(|(p, _)| p.clone())
            .collect();
        entered.sort();
        not_plain.sort();
        (entered, not_plain)
    }

    /// Page identities whose facade in `current` differs from (or is absent
    /// from) this cache. An identity present in `self` but absent from
    /// `current` is a structural change the caller handles separately.
    pub fn changed_paths(&self, current: &HashMap<String, PageFingerprints>) -> Vec<String> {
        current
            .iter()
            .filter(|(path, fp)| self.entries.get(*path).map(|e| &e.facade) != Some(&fp.facade))
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// Page identities whose **surface** differs — the cross-page-visible
    /// fingerprint. Non-empty means some page's change could reach another
    /// page's HTML by a route the dependency graph cannot see (site nav,
    /// breadcrumbs, series siblings, listings, translation counterparts),
    /// so the caller must render everything.
    pub fn surface_changed_paths(&self, current: &HashMap<String, PageFingerprints>) -> Vec<String> {
        current
            .iter()
            .filter(|(path, fp)| self.entries.get(*path).map(|e| &e.surface) != Some(&fp.surface))
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// The per-field surface digests this cache recorded for `path`, for
    /// [`moved_surface_fields`] to diff against the current build's. `""` for
    /// a page the cache has never seen — which attributes to nothing, which is
    /// right: a page that is new has no field that "moved".
    pub fn surface_fields_of(&self, path: &str) -> &str {
        self.entries.get(path).map(|e| e.fields.as_str()).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_gaining_a_block_keeps_its_surface_but_a_slot_page_does_not() {
        use crate::plugins::contributions::blocks::BlockAsset;
        let plain = ParsedDocument { content: "body".to_string(), ..Default::default() };
        let mut placing = plain.clone();
        placing.features.block_assets.insert(BlockAsset::Script("/_moss/plugins/a/v.js".to_string()));
        assert_eq!(surface_debug(&placing), surface_debug(&plain));
        let slot = ParsedDocument { slot_only: true, ..plain };
        let placing_slot = ParsedDocument { slot_only: true, ..placing };
        assert_ne!(surface_debug(&placing_slot), surface_debug(&slot));
    }

    #[test]
    fn a_markdown_copys_text_moves_no_fingerprint_and_having_one_moves_the_page() {
        let copy = |text: &str| Some(serde_json::from_value(serde_json::json!({"text": text, "places": [], "titled": false, "when": null})).unwrap());
        let without = ParsedDocument { content: "body".to_string(), ..Default::default() };
        let one = ParsedDocument { markdown_copy: copy("one"), ..without.clone() };
        let two = ParsedDocument { markdown_copy: copy("two"), ..without.clone() };
        assert_ne!(one.markdown_copy, two.markdown_copy);
        assert_eq!(compute_page_facade(&one), compute_page_facade(&two));
        assert_ne!(compute_page_facade(&one), compute_page_facade(&without));
        assert_eq!(surface_debug(&one), surface_debug(&without));
    }

    #[test]
    fn a_changed_embedded_listing_set_leaves_the_surface_unchanged() {
        let plain = ParsedDocument { content: "body".to_string(), ..Default::default() };
        let mut embedding = plain.clone();
        embedding.embedded_listing_urls.insert("posts/a.html".to_string());
        assert_eq!(surface_debug(&embedding), surface_debug(&plain));
    }

    use super::*;

    #[test]
    fn generated_page_cache_keys_cannot_alias_source_paths() {
        let source = ParsedDocument {
            source_path: Some("folder/index.md".into()),
            url_path: "folder/index.html".into(),
            ..Default::default()
        };
        let generated = ParsedDocument {
            url_path: "folder/index.html".into(),
            ..Default::default()
        };
        assert_eq!(PageKey::for_document(&source).cache_key(), "folder/index.md");
        assert_eq!(PageKey::for_document(&generated).cache_key(), "\0generated:folder/index.html");
        assert_eq!(PageKey::display_cache_key("\0generated:folder/index.html"), "folder/index.html");
        assert_ne!(
            PageKey::for_document(&source).cache_key(),
            PageKey::for_document(&generated).cache_key(),
        );
    }

    fn fp(facade: &str, surface: &str) -> PageFingerprints {
        PageFingerprints {
            facade: facade.to_string(),
            surface: surface.to_string(),
            fields: String::new(),
            plain: false,
        }
    }

    /// Every name the splitter reports has to be a real field of
    /// `ParsedDocument`, and there have to be a lot of them. Asserting the
    /// exact list would go red on every field added to the struct — which is
    /// churn, not a signal — so this checks the SHAPE the attribution needs:
    /// enough fields to be a real decomposition, all of them identifiers, and
    /// the specific ones other code in this module reasons about by name.
    #[test]
    fn the_surface_decomposes_into_named_fields() {
        let names = surface_field_names();
        assert!(names.len() > 50, "only {} fields parsed out of the surface's Debug rendering — the splitter is not seeing the struct", names.len());
        for name in &names {
            assert!(
                name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "{name:?} is not an identifier — the Debug rendering did not split cleanly"
            );
        }
        for expected in ["title", "slug", "date", "hero_image_url", "cover", "raw_frontmatter"] {
            assert!(names.contains(&expected.to_string()), "surface field list is missing {expected}");
        }
    }

    /// The point of the whole mechanism: the verdict can say WHICH field.
    #[test]
    fn a_metadata_edit_names_the_field_that_moved() {
        let a = ParsedDocument { title: "A".to_string(), content: "body".to_string(), ..Default::default() };
        let mut b = a.clone();
        b.title = "A different title".to_string();

        let names = surface_field_names();
        let moved = moved_surface_fields(
            &PageFingerprints::of(&a, ShellFacts::default()).fields,
            &PageFingerprints::of(&b, ShellFacts::default()).fields,
            &names,
        );
        assert_eq!(moved, ["title"]);
    }

    /// A body edit moves the facade, not the surface — so there is no field to
    /// name, and naming one anyway would be the exact failure this replaces.
    #[test]
    fn a_body_edit_names_no_surface_field() {
        let a = ParsedDocument { content: "first body".to_string(), html_content: "<p>first</p>".to_string(), ..Default::default() };
        let b = ParsedDocument { content: "second body".to_string(), html_content: "<p>second</p>".to_string(), ..Default::default() };
        let names = surface_field_names();
        assert!(moved_surface_fields(
            &PageFingerprints::of(&a, ShellFacts::default()).fields,
            &PageFingerprints::of(&b, ShellFacts::default()).fields,
            &names,
        )
        .is_empty());
    }

    /// A page's own text is full of commas and braces. If those split the
    /// rendering, every field after the first comma in a body would misalign
    /// and the attribution would name fields at random.
    #[test]
    fn punctuation_in_a_field_value_does_not_split_it() {
        let a = ParsedDocument { title: "Hello, {world}: [a, b]".to_string(), ..Default::default() };
        let mut b = a.clone();
        b.title = "Hello, {world}: [a, c]".to_string();

        let names = surface_field_names();
        assert_eq!(names.len() * FIELD_DIGEST_HEX, PageFingerprints::of(&a, ShellFacts::default()).fields.len());
        assert_eq!(
            moved_surface_fields(
                &PageFingerprints::of(&a, ShellFacts::default()).fields,
                &PageFingerprints::of(&b, ShellFacts::default()).fields,
                &names,
            ),
            ["title"]
        );
    }

    /// A cache written by a binary whose `ParsedDocument` had a different
    /// field count must attribute NOTHING rather than shift every name by one.
    #[test]
    fn a_width_mismatch_attributes_nothing() {
        let names = surface_field_names();
        let current = PageFingerprints::of(&ParsedDocument::default(), ShellFacts::default()).fields;
        assert!(moved_surface_fields("", &current, &names).is_empty());
        assert!(moved_surface_fields(&current[..current.len() - FIELD_DIGEST_HEX], &current, &names).is_empty());
        assert!(moved_surface_fields(&current, &current, &[]).is_empty());
    }

    /// The splitter refuses anything that is not a derived struct `Debug`,
    /// because a confident wrong parse is worse than no attribution.
    #[test]
    fn the_splitter_refuses_shapes_it_cannot_read() {
        assert!(split_debug_fields("not a struct").is_none());
        assert!(split_debug_fields("Name { unterminated: \"x }").is_none());
        assert!(split_debug_fields("Name { 1nvalid: 2 }").is_none());
        assert!(split_debug_fields("Name { a: 1, b: [2, 3] }").is_some());
    }

    /// The global invalidator's mechanism. The end-to-end test in
    /// `tests/incremental_render_skip.rs` cannot reach the cases that matter
    /// here — a changed `tokens.json` or a different moss binary are not
    /// constructible from inside one test run — so this is where the
    /// invalidator itself is pinned.
    fn map(entries: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        entries.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect()
    }

    /// The point of keying these two digests: a full render can say WHICH
    /// input or page forced it. `image_files` is the one that earned it — a
    /// cover arriving or being enriched full-renders the site through the
    /// listing-globals branch, and a single combined hash reported that as
    /// "listing globals moved" and nothing more.
    #[test]
    fn a_moved_build_global_names_the_part_that_moved() {
        let before = map(&[("math", "a"), ("image_files", "b"), ("site_lang", "c")]);
        let cache = FacadeCache::from_facades(HashMap::new())
            .with_digests(DigestMap::ListingGlobals, before.clone())
            .with_digests(DigestMap::GlobalContributions, map(&[("footer.md", "f"), ("index.md", "i")]));

        assert!(cache.digests_moved(DigestMap::ListingGlobals, &before).is_empty(), "identical inputs must not fire");
        assert_eq!(
            cache.digests_moved(DigestMap::ListingGlobals, &map(&[("math", "a"), ("image_files", "MOVED"), ("site_lang", "c")])),
            ["image_files"]
        );
        assert_eq!(
            cache.digests_moved(DigestMap::GlobalContributions, &map(&[("footer.md", "CHANGED"), ("index.md", "i")])),
            ["footer.md"]
        );
    }

    /// A part that vanishes is a move too — a deleted slot page stops
    /// contributing, and every page that spliced its body must re-render.
    /// Comparing only the current side would silently miss that.
    #[test]
    fn a_vanished_build_global_part_still_counts_as_moved() {
        let cache = FacadeCache::from_facades(HashMap::new())
            .with_digests(DigestMap::GlobalContributions, map(&[("footer.md", "f"), ("index.md", "i")]));
        assert_eq!(cache.digests_moved(DigestMap::GlobalContributions, &map(&[("index.md", "i")])), ["footer.md"]);
    }

    #[test]
    fn asset_versions_round_trip_and_detect_a_move() {
        let cache = FacadeCache::from_facades(HashMap::new()).with_asset_versions("v1".to_string());
        assert!(!cache.asset_versions_changed("v1"), "the same versions must not invalidate");
        assert!(cache.asset_versions_changed("v2"), "a moved asset must invalidate");
    }

    /// A cache written before the field existed must invalidate, not silently
    /// agree. `serde(default)` gives `""`, which mismatches every real hash —
    /// so the first build after an upgrade full-renders once and then settles.
    #[test]
    fn asset_versions_absent_from_a_legacy_cache_forces_one_full_render() {
        let legacy = r#"{"entries":{}}"#;
        let cache: FacadeCache = serde_json::from_str(legacy).expect("legacy cache must load");
        assert!(
            cache.asset_versions_changed("any-real-hash"),
            "a cache with no recorded asset versions must force a full render"
        );
    }

    #[test]
    fn facade_is_deterministic() {
        let doc = ParsedDocument { title: "Hello".to_string(), ..Default::default() };
        assert_eq!(compute_page_facade(&doc), compute_page_facade(&doc));
    }

    #[test]
    fn facade_changes_when_a_field_changes() {
        let a = ParsedDocument { title: "A".to_string(), ..Default::default() };
        let b = ParsedDocument { title: "B".to_string(), ..Default::default() };
        assert_ne!(compute_page_facade(&a), compute_page_facade(&b));
    }

    #[test]
    fn a_cascaded_frame_setting_moves_the_page_so_it_is_not_carried() {
        let plain = ParsedDocument::default();
        let sectioned = ParsedDocument { sections: Some(true), ..Default::default() };
        let widened = ParsedDocument { block_width: Some("wide".to_string()), ..Default::default() };
        assert_ne!(compute_page_facade(&plain), compute_page_facade(&sectioned));
        assert_ne!(compute_page_facade(&plain), compute_page_facade(&widened));
    }

    #[test]
    fn a_uid_moves_the_page_but_not_its_surface() {
        // The uid is in the page's own HTML, and a page with none in its file
        // can be built under a different one without its bytes moving; no
        // other page shows it.
        let a = ParsedDocument { uid: Some("aaaaaaaa".to_string()), ..Default::default() };
        let b = ParsedDocument { uid: Some("bbbbbbbb".to_string()), ..Default::default() };
        assert_ne!(compute_page_facade(&a), compute_page_facade(&b));
        assert_eq!(compute_page_surface(&a), compute_page_surface(&b));
    }

    #[test]
    fn an_authored_uid_edit_still_moves_both_fingerprints() {
        // Detection is not lost: a persisted `uid:` also lives in the parsed
        // frontmatter map, which stays in both fingerprints.
        let with_uid = |uid: &str| {
            let mut raw = std::collections::BTreeMap::new();
            raw.insert("uid".to_string(), serde_json::Value::String(uid.to_string()));
            ParsedDocument { uid: Some(uid.to_string()), raw_frontmatter: raw, ..Default::default() }
        };
        let a = with_uid("aaaaaaaa");
        let b = with_uid("bbbbbbbb");
        assert_ne!(compute_page_facade(&a), compute_page_facade(&b));
        assert_ne!(compute_page_surface(&a), compute_page_surface(&b));
    }

    #[test]
    fn body_edit_changes_the_facade_but_not_the_surface() {
        let a = ParsedDocument { content: "one".to_string(), html_content: "<p>one</p>".to_string(), ..Default::default() };
        let b = ParsedDocument { content: "two".to_string(), html_content: "<p>two</p>".to_string(), ..Default::default() };
        assert_ne!(compute_page_facade(&a), compute_page_facade(&b));
        assert_eq!(compute_page_surface(&a), compute_page_surface(&b));
    }

    #[test]
    fn the_two_text_fields_cannot_trade_bytes_across_their_boundary() {
        // `content` and `html_content` are hashed as raw bytes rather than
        // Debug-rendered, so nothing quotes them apart any more. Each is
        // length-prefixed for that reason; without the prefix these two
        // documents would concatenate to the same byte stream, and one of them
        // could then be carried while stale.
        let a = ParsedDocument { content: "ab".to_string(), html_content: String::new(), ..Default::default() };
        let b = ParsedDocument { content: "a".to_string(), html_content: "b".to_string(), ..Default::default() };
        assert_ne!(compute_page_facade(&a), compute_page_facade(&b));
    }

    #[test]
    fn a_body_plan_html_edit_still_moves_the_facade() {
        // Each segment's HTML is replaced by its own digest before the plan is
        // Debug-rendered. That digest still has to discriminate: the plan is
        // what the folder-cover column is split from, and a stale one ships a
        // page whose lede does not match its body.
        let plan = |html: &str| ParsedDocument {
            body_plan: Some(crate::build::markdown::body_plan::BodyPlan::opaque(html.to_string())),
            ..Default::default()
        };
        assert_ne!(
            compute_page_facade(&plan("<p>one</p>")),
            compute_page_facade(&plan("<p>two</p>"))
        );
    }

    #[test]
    fn an_enriched_hero_moves_the_facade_but_not_the_surface() {
        // The hero markup bakes the cover's LQIP and dominant colour, which
        // the background media phase fills in one build late. In the surface
        // that made a settling image set full-render the site; only the page
        // itself reads its own `hero_html` (`render/html.rs`, `hero_section`).
        let hero = |h: &str| ParsedDocument { hero_html: Some(h.to_string()), ..Default::default() };
        let bare = hero("<section class=\"moss-hero\"><img src=\"c.webp\"></section>");
        let enriched = hero(
            "<section class=\"moss-hero\" style=\"--cover-color:#123456\">\
             <img src=\"c.webp\" style=\"background-image:url(data:image/jpeg;base64,zz)\"></section>",
        );
        assert_ne!(
            compute_page_facade(&bare),
            compute_page_facade(&enriched),
            "the page's own HTML did change — it must re-render"
        );
        assert_eq!(
            compute_page_surface(&bare),
            compute_page_surface(&enriched),
            "no other page reads this page's hero markup — it must not full-render the site"
        );
    }

    #[test]
    fn an_article_count_change_moves_the_facade_but_not_the_surface() {
        let a = ParsedDocument { article_text_count: 3, ..Default::default() };
        let b = ParsedDocument { article_text_count: 4, ..Default::default() };
        assert_ne!(compute_page_facade(&a), compute_page_facade(&b), "the count is part of this page's own HTML");
        assert_eq!(
            compute_page_surface(&a),
            compute_page_surface(&b),
            "no other page reads this count — it must not full-render the site"
        );
    }

    /// `slug` moves whenever `title` does (both derive from the same source)
    /// but has no reader anywhere — see `surface_debug`'s comment. A title
    /// edit still has to re-render the page's own HTML, but the accompanying
    /// slug move must not ALSO show up as a second, unclassifiable surface
    /// field next to the classified `title` field.
    #[test]
    fn a_slug_change_moves_the_facade_but_not_the_surface() {
        let a = ParsedDocument { title: "A".to_string(), slug: "a".to_string(), ..Default::default() };
        let b = ParsedDocument { title: "A".to_string(), slug: "b".to_string(), ..Default::default() };
        assert_ne!(compute_page_facade(&a), compute_page_facade(&b), "slug is part of this page's own HTML");
        assert_eq!(
            compute_page_surface(&a),
            compute_page_surface(&b),
            "no page reads another's slug — it must not full-render the site"
        );
    }

    /// The actual bug this fixes: a REAL title edit moves `title` (and the
    /// no-op-for-rendering `label`/`slug` that ride along with it), and only
    /// `title` may show up as a moved surface field — `slug` riding along
    /// silently must not.
    #[test]
    fn a_title_edit_does_not_also_report_slug_as_a_moved_surface_field() {
        let title = |t: &str| ParsedDocument {
            title: t.to_string(),
            label: t.to_string(),
            slug: t.to_lowercase(),
            ..Default::default()
        };
        let a = title("Original");
        let b = title("Renamed");
        let names = surface_field_names();
        let moved = moved_surface_fields(&PageFingerprints::of(&a, ShellFacts::default()).fields, &PageFingerprints::of(&b, ShellFacts::default()).fields, &names);
        let mut moved_sorted = moved.clone();
        moved_sorted.sort();
        assert_eq!(moved_sorted, ["label", "title"], "got {moved:?}");
    }

    #[test]
    fn a_lang_change_moves_the_facade_but_not_the_surface() {
        // `lang` drives this page's own `<html lang>`, hreflang, and interface
        // strings — that must still cost its own re-render. What must NOT
        // happen any more is a full SITE render: the only two cross-page
        // reads of another doc's `lang` are `translations` (still in the
        // surface, moved on the affected siblings directly — see the next
        // test) and the two whole-corpus functions
        // `render::lang_roots::lang_switcher_globals` now fingerprints
        // separately (`verdict_tests.rs`).
        let a = ParsedDocument { lang: crate::i18n::Language::En, ..Default::default() };
        let b = ParsedDocument { lang: crate::i18n::Language::ZhHans, ..Default::default() };
        assert_ne!(compute_page_facade(&a), compute_page_facade(&b), "lang is part of this page's own HTML");
        assert_eq!(
            compute_page_surface(&a),
            compute_page_surface(&b),
            "an ordinary page's lang must not full-render the site"
        );
    }

    #[test]
    fn a_translations_change_still_moves_the_surface() {
        // The channel that makes the narrowing above safe: when a sibling's
        // lang changes, THIS page's own `translations` entry for that sibling
        // is recomputed to match (`i18n::link::build_translation_links`,
        // called every build before the facade diff). That field is NOT
        // blanked out, so the surface must still move — this is what re-
        // renders translation siblings without re-rendering the whole site.
        use crate::i18n::link::TranslationLink;
        let link = |lang: crate::i18n::Language| TranslationLink { lang_tag: lang.as_bcp47_attr().to_string(), url_path: "en/foo.html".to_string(), display_name: "EN" };
        let a = ParsedDocument { translations: vec![link(crate::i18n::Language::En)], ..Default::default() };
        let b = ParsedDocument { translations: vec![link(crate::i18n::Language::ZhHans)], ..Default::default() };
        assert_ne!(
            compute_page_surface(&a),
            compute_page_surface(&b),
            "a sibling's relabeled translation must still re-render THIS page"
        );
    }

    #[test]
    fn a_moved_hero_image_url_still_moves_the_surface() {
        // The cross-page half stays: the homepage reads other pages'
        // `hero_image_url`.
        let a = ParsedDocument { hero_image_url: Some("/a.webp".to_string()), ..Default::default() };
        let b = ParsedDocument { hero_image_url: Some("/b.webp".to_string()), ..Default::default() };
        assert_ne!(compute_page_surface(&a), compute_page_surface(&b));
    }

    #[test]
    fn metadata_edit_changes_the_surface() {
        // Every field another page's render can observe stays in the surface —
        // the label drives nav, breadcrumbs, listings and OG cards.
        let a = ParsedDocument { label: "A".to_string(), ..Default::default() };
        let b = ParsedDocument { label: "B".to_string(), ..Default::default() };
        assert_ne!(compute_page_surface(&a), compute_page_surface(&b));
    }

    /// `raw_frontmatter` is a whole-map catch-all kept in the surface so an
    /// unmodeled or plugin-only frontmatter key (`syndicated:`, say) still
    /// reaches it — but a real edit always moves the SAME key's copy inside
    /// `raw_frontmatter` too. Left whole, editing only `order:` would move
    /// BOTH the named `order` field AND the opaque `raw_frontmatter` field,
    /// and an opaque move can never be classified
    /// (`render::incremental::dependents::field_is_classified`) — every
    /// order edit on a nav-eligible page would still force
    /// `FullCause::SurfaceChanged` despite the narrowing this fix exists for.
    /// Per-field attribution is what proves it: only `order` may move here,
    /// not `raw_frontmatter` alongside it.
    #[test]
    fn a_typed_frontmatter_keys_raw_copy_does_not_also_move_the_surface() {
        use std::collections::BTreeMap;
        let raw = |order: i64| {
            let mut m = BTreeMap::new();
            m.insert("order".to_string(), serde_json::Value::Number(order.into()));
            m
        };
        let a = ParsedDocument { order: Some(10), raw_frontmatter: raw(10), ..Default::default() };
        let b = ParsedDocument { order: Some(25), raw_frontmatter: raw(25), ..Default::default() };

        let names = surface_field_names();
        let moved = moved_surface_fields(&PageFingerprints::of(&a, ShellFacts::default()).fields, &PageFingerprints::of(&b, ShellFacts::default()).fields, &names);
        assert_eq!(moved, ["order"], "raw_frontmatter must not also show up as moved: {moved:?}");
    }

    /// The other half of the same fix: a key with NO dedicated struct field
    /// (a plugin-only key like `syndicated:`) has nowhere else to be seen,
    /// so `raw_frontmatter`'s own move must still be reported for it.
    #[test]
    fn an_untyped_frontmatter_keys_move_still_shows_up_as_raw_frontmatter() {
        use std::collections::BTreeMap;
        let raw = |value: &str| {
            let mut m = BTreeMap::new();
            m.insert("syndicated".to_string(), serde_json::Value::String(value.to_string()));
            m
        };
        let a = ParsedDocument { raw_frontmatter: raw("no"), ..Default::default() };
        let b = ParsedDocument { raw_frontmatter: raw("yes"), ..Default::default() };

        let names = surface_field_names();
        let moved = moved_surface_fields(&PageFingerprints::of(&a, ShellFacts::default()).fields, &PageFingerprints::of(&b, ShellFacts::default()).fields, &names);
        assert_eq!(moved, ["raw_frontmatter"]);
    }

    #[test]
    fn frontmatter_description_change_moves_the_surface() {
        // The FRONTMATTER description is a materialized field, so it is caught
        // by the surface. The auto-extracted excerpt is not — it is derived at
        // render time from `content`, which is why blocking.rs renders every
        // listing host unconditionally.
        let a = ParsedDocument { content: "one".to_string(), description: Some("one".to_string()), ..Default::default() };
        let b = ParsedDocument { content: "two".to_string(), description: Some("two".to_string()), ..Default::default() };
        assert_ne!(compute_page_surface(&a), compute_page_surface(&b));
    }

    #[test]
    fn empty_cache_reports_every_current_path_as_changed() {
        let cache = FacadeCache::default();
        let mut current = HashMap::new();
        current.insert("a.md".to_string(), fp("hash-a", "s-a"));
        current.insert("b.md".to_string(), fp("hash-b", "s-b"));
        let mut changed = cache.changed_paths(&current);
        changed.sort();
        assert_eq!(changed, ["a.md", "b.md"]);
        assert!(cache.is_empty());
    }

    #[test]
    fn unchanged_facade_is_not_reported() {
        let mut entries = HashMap::new();
        entries.insert("a.md".to_string(), fp("hash-a", "s-a"));
        let cache = FacadeCache::from_facades(entries);
        let mut current = HashMap::new();
        current.insert("a.md".to_string(), fp("hash-a", "s-a"));
        assert!(cache.changed_paths(&current).is_empty());
        assert!(cache.surface_changed_paths(&current).is_empty());
        assert_eq!(cache.membership(&current), (vec![], vec![]));
    }

    #[test]
    fn changed_facade_is_reported() {
        let mut entries = HashMap::new();
        entries.insert("a.md".to_string(), fp("hash-a-old", "s-a"));
        let cache = FacadeCache::from_facades(entries);
        let mut current = HashMap::new();
        current.insert("a.md".to_string(), fp("hash-a-new", "s-a"));
        assert_eq!(cache.changed_paths(&current), ["a.md"]);
        // Body-only edit: the facade moved, the surface did not.
        assert!(cache.surface_changed_paths(&current).is_empty());
    }

    #[test]
    fn changed_surface_is_reported() {
        let mut entries = HashMap::new();
        entries.insert("a.md".to_string(), fp("hash-a-old", "s-a-old"));
        let cache = FacadeCache::from_facades(entries);
        let mut current = HashMap::new();
        current.insert("a.md".to_string(), fp("hash-a-new", "s-a-new"));
        assert_eq!(cache.surface_changed_paths(&current), ["a.md"]);
    }

    #[test]
    fn a_new_page_has_entered() {
        let mut entries = HashMap::new();
        entries.insert("a.md".to_string(), fp("hash-a", "s-a"));
        let cache = FacadeCache::from_facades(entries);
        let mut current = HashMap::new();
        current.insert("a.md".to_string(), fp("hash-a", "s-a"));
        current.insert("b.md".to_string(), fp("hash-b", "s-b"));
        assert_eq!(cache.membership(&current), (vec!["b.md".to_string()], vec!["b.md".to_string()]));
        current.insert("b.md".to_string(), PageFingerprints { plain: true, ..fp("hash-b", "s-b") });
        assert_eq!(cache.membership(&current), (vec!["b.md".to_string()], vec![]));
    }

    #[test]
    fn deleted_path_is_not_reported_as_changed() {
        // a.md existed in the previous build's cache but isn't in `current`
        // (the caller already has deletion info via BuildTrigger — see
        // module docs).
        let mut entries = HashMap::new();
        entries.insert("a.md".to_string(), fp("hash-a", "s-a"));
        let cache = FacadeCache::from_facades(entries);
        let current: HashMap<String, PageFingerprints> = HashMap::new();
        assert!(cache.changed_paths(&current).is_empty());
        // ...but it has left, judged by what it was when it was present.
        assert_eq!(cache.membership(&current), (vec![], vec!["a.md".to_string()]));
        let plain = FacadeCache::from_facades(HashMap::from([("a.md".to_string(), PageFingerprints { plain: true, ..fp("hash-a", "s-a") })]));
        assert_eq!(plain.membership(&current), (vec![], vec![]));
    }

    #[test]
    fn load_missing_file_returns_empty_cache() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nonexistent.json");
        let cache = FacadeCache::load(&path);
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dep-cache.json");
        let mut entries = HashMap::new();
        entries.insert("a.md".to_string(), fp("hash-a", "s-a"));
        let cache = FacadeCache::from_facades(entries);
        cache.save(&path).unwrap();
        let loaded = FacadeCache::load(&path);
        assert_eq!(loaded.entries.get("a.md"), Some(&fp("hash-a", "s-a")));
    }

    fn one_page(hash: &str) -> FacadeCache {
        FacadeCache::from_facades(HashMap::from([("a.md".to_string(), fp(hash, "s-a"))]))
    }

    #[test]
    fn a_kept_cache_is_read_without_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dep-cache.json");
        one_page("hash-a").save_kept(&path).unwrap();
        let md = fs::metadata(&path).unwrap();
        fs::write(&path, vec![b'x'; md.len() as usize]).unwrap();
        filetime::set_file_mtime(&path, filetime::FileTime::from_last_modification_time(&md)).unwrap();
        let loaded = FacadeCache::load_kept(&path);
        assert_eq!(loaded.entries.get("a.md"), Some(&fp("hash-a", "s-a")));
    }

    #[test]
    fn a_file_another_process_rewrote_is_read_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dep-cache.json");
        one_page("hash-a").save_kept(&path).unwrap();
        one_page("hash-from-the-cli").save(&path).unwrap();
        let loaded = FacadeCache::load_kept(&path);
        assert_eq!(loaded.entries.get("a.md"), Some(&fp("hash-from-the-cli", "s-a")));
    }

    #[cfg(unix)]
    #[test]
    fn a_rewrite_in_the_same_clock_tick_is_read_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dep-cache.json");
        one_page("hash-a").save_kept(&path).unwrap();
        let md = fs::metadata(&path).unwrap();
        one_page("hash-b").save(&path).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), md.len());
        filetime::set_file_mtime(&path, filetime::FileTime::from_last_modification_time(&md)).unwrap();
        let loaded = FacadeCache::load_kept(&path);
        assert_eq!(loaded.entries.get("a.md"), Some(&fp("hash-b", "s-a")));
    }
}
