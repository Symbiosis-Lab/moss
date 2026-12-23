//! Folder embed marker resolution.
//!
//! Consumes `<!--MOSS_MARKER_FOLDER_LIST:path=…|from=…|limit=N|sort=axis-->`
//! markers that moss-core's `embed_renderer::folder_list` emits for `![[/folder/]]`.
//!
//! Three-branch resolution per marker:
//!
//! 1. **Content folder** (target_doc found in `all_docs` for `{folder}/index.html`).
//!    Render a sorted listing of the folder's markdown children using
//!    `moss_core::render::cards::summary::render_with_sort` — same pipeline as folder index pages.
//!    The marker pass runs over `doc.html_content` AFTER `populate_direct_children_sorts`,
//!    so the target folder's `direct_children_sort` is available for inheritance. The
//!    per-embed `sort=axis` override (when present in the marker) is merged in by
//!    producing a fresh `ResolvedSort` with the requested axis.
//!
//! 2. **Static-index folder** (no content-folder doc, but the folder has a
//!    source `index.html` or `index.htm` in `project.html_files`). Dispatch
//!    into the iframe synthesizer (`synthesize_iframe_html`)
//!    with an empty `TitleParams` — emission shape is identical to
//!    `![[folder/index.html]]`. This is the form for embedding built static
//!    web apps (Vite/Astro/Observable exports).
//!
//! 3. **Missing folder** (neither). Emit a `<div class="moss-embed-missing">…</div>`
//!    diagnostic; the build keeps going.
//!
//! URL-space lookups (target_doc match, folder_prefix filter, "more" href)
//! use the slugified form of `folder_id` because `ParsedDocument.url_path` is
//! slugified. Source-side lookups (e.g. `project.html_files`) use the raw
//! `folder_id` because those carry on-disk paths.

mod bars;
mod maps;
pub(crate) use maps::ListPlacement;
pub(crate) mod folder_rows;
pub(crate) mod hero_from;
pub(crate) mod members;
pub(crate) mod path_menu;
mod calendar_tokens;
pub mod listing_markup;
pub(crate) mod upcoming;
mod empty_section_note;
mod generated;
mod nav_note;
mod repeat_note;
mod shown;
pub(crate) mod stream;
pub(crate) use generated::generated_folder_listing;
pub(crate) use nav_note::note_home_map_of_nav_root;
pub(crate) use stream::is_stream_host;
pub(crate) use shown::{marker_body, own_listing_from, own_listing_marker, pages_shown, PagesShown};
pub(crate) use repeat_note::{note_repeated_child_listing, ListingCounts, ListingHost};
use maps::place_map_with_placement;

use std::path::Path;

use moss_core::asset_snapshot::AssetSnapshot;
use moss_core::frontmatter_union::ChildrenCount;
use moss_core::resolve::embed_renderer::folder_list::{self, marker_decode, KNOWN_KEYS, LAZY_CARDS_TOKEN, MARKER_END, MARKER_FOLDER_LIST};
use moss_core::resolve::embed_renderer::Sizing;
use moss_core::resolve::title_params::TitleParams;
use moss_core::sort::{ResolvedSort, SortAxis};
use moss_core::PageKind;

use crate::build::components;
use crate::build::components::child_list::ChildItemProps;
use crate::build::media::cover::html_escape;
use crate::i18n::Language;
use crate::{build::types::ParsedDocument, types::content::ProjectStructure};

/// Parsed payload from a folder-list marker.
#[derive(Debug, Default, PartialEq)]
struct ParsedMarker<'a> {
    path: &'a str,
    from: &'a str,
    source_host: Option<u32>,
    limit: Option<usize>,
    sort: Option<SortAxis>,
    style: Option<String>,
    depth: Option<String>,
    group: Option<String>,
    /// Raw sizing token (e.g. `"80%"`, `"800x600"`). Parsed to a `Sizing`
    /// and applied ONLY to the static-index iframe branch; the listing
    /// (card-grid) branch ignores it.
    size: Option<String>,
    /// Listing filter: `"only"` keeps pages that have a cover. Applied after
    /// flattening and before `limit`. Mirrors `moss_core`'s
    /// `FolderEmbedParams::covers`, which is where this is actually parsed
    /// for a body embed (`![[/|covers:only]]`) — the key also appears here
    /// because this module re-parses the SAME pipe-encoded marker body that
    /// `emit_marker` produced, same as `limit`/`depth`/`group`.
    covers: Option<&'a str>,
    /// `"past"` or `"upcoming"`: keeps only the pages whose event has ended, or has not.
    when: Option<&'a str>,
    /// Every `where:<field>=<value>` (`FolderEmbedParams::wheres`).
    wheres: Vec<moss_core::page::listing::Where>,
    /// `by:<field>`: the field `style:bars` splits each row by.
    by: Option<String>,
    /// `count:<kind>`: the kind whose term each `style:bars` row counts.
    count: Option<String>,
    /// Pictures per `summary` row (`FolderEmbedParams::pictures`).
    pictures: Option<usize>,
    /// `motion:marquee`: the strip slides sideways (`FolderEmbedParams::marquee`).
    marquee: bool,
    /// `repeat:none` (`FolderEmbedParams::skip_repeats`).
    skip_repeats: bool,
    /// `dates:none` (`FolderEmbedParams::no_dates`).
    no_dates: bool,
    /// Internal filter: root homepage's own listing — scope to the default language
    /// tree (drop language-prefix subtrees) when the site is multilingual (homepage only).
    scope_default_tree: bool,
    /// Internal filter: exclude top-level nav-item folders (homepage only).
    exclude_nav: bool,
    /// `children_more:` / embed `more:<target>` target — a wikilink (or,
    /// once resolved by the frontmatter-wikilink pass, a plain path) to the
    /// page the truncated listing's More link should point at. Set from
    /// frontmatter synthesis (`synthesize_children_marker`, reading
    /// `children_more`) or directly by a body `![[/|more:Archive]]` embed —
    /// both flow through `FolderEmbedParams::more` (moss-core) into this one
    /// marker field, so the render side doesn't need to know which named it.
    more: Option<String>,
    /// The listing's own width / float / size, read off the embed pothole.
    placement: moss_core::media::Placement,
    /// Caption for the listing, rendered on the figure that wraps it.
    caption: Option<String>,
    /// The card grid's covers all load lazily (see `FolderEmbedParams::lazy_cards`).
    lazy_cards: bool,
    /// Keys the embed named that moss does not know, comma-joined.
    unknown_keys: Option<String>,
}

fn warn_map_fallback_once(path: &str, reason: &str) {
    static WARNED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    let key = format!("{path}\0{reason}");
    if crate::infra::warn_once::should_warn_once(
        key,
        WARNED.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new())),
    ) {
        crate::build::cli_output::log_warn_problem!(
            "map embed '{path}' {reason}; rendering its ordinary listing"
        );
    }
}

fn warn_unknown_options(page: &str, parsed: &ParsedMarker<'_>) {
    if let Some(keys) = &parsed.unknown_keys {
        crate::build::cli_output::log_warn_problem!(
            "[{page}] folder embed '{}' ignores unknown or invalid option(s) {keys}; known options: {}",
            parsed.path,
            KNOWN_KEYS.join(", ")
        );
    }
}

/// Parse the pipe-encoded body of a marker. Returns None if `path` is missing.
fn parse_marker_body(body: &str) -> Option<ParsedMarker<'_>> {
    let mut out = ParsedMarker::default();
    for tok in body.split('|') {
        let tok = tok.trim();
        if let Some((k, v)) = tok.split_once('=') {
            match k.trim() {
                "path" => out.path = v.trim(),
                "from" => out.from = v.trim(),
                "host" => out.source_host = v.parse().ok(),
                "limit" => out.limit = v.trim().parse().ok(),
                "sort" => out.sort = SortAxis::named(v.trim()),
                "style" => out.style = Some(v.trim().to_string()),
                "depth" => out.depth = Some(v.trim().to_string()),
                "group" => out.group = Some(marker_decode(v.trim())),
                "size" => out.size = Some(v.trim().to_string()),
                "more" => out.more = Some(marker_decode(v.trim())),
                "covers" => out.covers = Some(v.trim()),
                "when" => out.when = Some(v.trim()),
                "where" => out.wheres.extend(moss_core::page::listing::Where::parse(&marker_decode(v))),
                "by" => out.by = Some(marker_decode(v.trim())),
                "count" => out.count = Some(marker_decode(v.trim())),
                "pictures" => out.pictures = folder_list::picture_count(v).ok(),
                "motion" => out.marquee = v.trim() == "marquee",
                "repeat" => out.skip_repeats = v.trim() == "none",
                "dates" => out.no_dates = v.trim() == "none",
                "width" => out.placement.width = moss_core::media::match_width_token(v.trim()),
                "align" => out.placement.align = moss_core::media::AlignSide::from_keyword(v.trim()),
                "pct" => out.placement.size = Some(v.trim().to_string()),
                "caption" => out.caption = Some(marker_decode(v.trim())),
                "unknown" => out.unknown_keys = Some(marker_decode(v.trim())),
                _ => {}
            }
        } else if tok == "scope_default_tree" {
            out.scope_default_tree = true;
        } else if tok == LAZY_CARDS_TOKEN {
            out.lazy_cards = true;
        } else if tok == "exclude_nav" {
            out.exclude_nav = true;
        }
        // unknown bare flags (e.g. legacy "more") silently ignored
    }
    (!out.path.is_empty()).then_some(out)
}

/// Resolve a user-written folder path (possibly with leading `/` or trailing
/// `/`) into the absolute site folder ID — the path of the folder's URL
/// without a trailing slash.
///
/// Examples (from = `index.md`):
///   `/journal/` → `journal`
///   `journal/`  → `journal`
/// Examples (from = `zh-hans/about/index.md`):
///   `/news/`    → `news`      (absolute)
///   `subdir/`   → `zh-hans/about/subdir`  (relative to `from`'s directory)
///   `../news/`  → `zh-hans/news`           (relative, with `..`)
fn resolve_folder_id(path: &str, from: &str) -> String {
    // The bare root `/` must be caught before trailing-slash stripping: once
    // stripped it is "", which no longer `starts_with('/')`, so the absolute
    // check below would miss it and fall through to the relative branch —
    // resolving the site root to `from`'s own directory instead of "".
    if path == "/" {
        return String::new();
    }

    // Strip trailing slash for the folder ID. Trailing slash is purely the
    // embed-trigger syntax — it never reaches the URL path.
    let path = path.trim_end_matches('/');

    if let Some(abs) = path.strip_prefix('/') {
        return abs.trim_start_matches('/').to_string();
    }

    // Relative: anchor at `from`'s parent directory.
    let from_dir = Path::new(from)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("");

    let mut parts: Vec<&str> = if from_dir.is_empty() {
        Vec::new()
    } else {
        from_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        if seg == ".." {
            parts.pop();
        } else if seg != "." {
            parts.push(seg);
        }
    }
    parts.join("/")
}

/// What a folder embed's `path` names, read from the page at `from`, and the
/// folder's source path.
fn resolve_folder_embed(
    path: &str,
    from: &str,
    folders: &crate::build::folder_index::BuildFolderIndex,
) -> (moss_core::resolve::reference::ReferenceVerdict, String) {
    let no_assets = moss_core::content_graph::ContentGraph::from_paths(&[]);
    let no_urls = crate::build::folder_index::NoUrlIndex;
    let ctx = moss_core::resolve::reference::ReferenceContext { assets: &no_assets, folders, urls: &no_urls };
    let verdict = moss_core::resolve::reference::classify_reference_verdict(path, from, true, &ctx);
    // `from` is always the page hosting the embed. Only the target is read
    // from a different anchor when a folder note embeds its own folder by name.
    let folder_id = resolve_folder_id(path, verdict.anchored_from.as_deref().unwrap_or(from));
    (verdict, folder_id)
}

/// The `url_path` of the home page of the folder served at `slug`.
fn folder_home(slug: &str) -> String {
    if slug.is_empty() { "index.html".to_string() } else { format!("{slug}/index.html") }
}

/// The folders (source paths) the unexpanded folder embeds of a page at `from`
/// name, whether the embed lists the folder or frames it.
fn embedded_folders(html: &str, from: &str, folders: &crate::build::folder_index::BuildFolderIndex) -> Vec<String> {
    html.split(MARKER_FOLDER_LIST)
        .skip(1)
        .filter_map(|rest| parse_marker_body(rest.split_once(MARKER_END)?.0))
        .map(|marker| {
            let from = if marker.from.is_empty() { from } else { marker.from };
            resolve_folder_embed(marker.path, from, folders).1
        })
        .collect()
}

pub(crate) fn is_rich_child(d: &ParsedDocument) -> bool {
    moss_core::render::cards::listing::is_rich(d.cover.is_some(), crate::build::components::child_list::card_text(d).as_deref())
}


/// The listing of `folder_docs` on a folder home or in a folder embed: each
/// document's card, drawn by moss-core's listing renderer, or by the build's
/// own `stream`, which draws each page whole.
///
/// # Arguments
/// * `folder_docs` - Direct children documents to render
/// * `all_folder_docs` - All documents in the folder (for computing child counts)
/// * `project` - Project structure for date extraction
/// * `style` - "list", "summary", "lead" (summary whose first item leads), "grid" (collection cards), or "stream" (each page drawn whole)
/// * `group` - a property name, "year", "upcoming" or "none"
/// * `lang` - Language for UI strings
/// * `pre_ordered` - The docs arrive in an order a date sort must not undo
///   (upcoming events soonest first). A `sort` that is not by date keeps the
///   arrival order on its own.
/// * `typesetting` - Typesetting mode ("vertical" or "horizontal"); used for CJK numeral formatting
/// * `sort` - The folder's resolved sort: its axis fills the card's meta slot, and a typed list is drawn as typed. `None` lists by date.
/// * `rows` - what the listing says about how its rows are drawn ([`ListingRowOptions`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn generate_children(
    folder_docs: &[&ParsedDocument],
    all_folder_docs: &[&ParsedDocument],
    project: &ProjectStructure,
    style: &str,
    group: &str,
    lang: Language,
    pre_ordered: bool,
    dir_overrides: &std::collections::HashMap<String, String>,
    typesetting: Option<&str>,
    media_lookup: Option<&crate::build::media::dimensions::MediaDimensionLookup>,
    sort: Option<&ResolvedSort>,
    rows: &ListingRowOptions<'_>,
    now: chrono::NaiveDateTime,
) -> String {
    use moss_core::render::cards::listing;
    let cards = components::child_list::BuildCards::new(dir_overrides, typesetting, rows.date_style, now);
    let items: Vec<ChildItemProps> = folder_docs
        .iter()
        .map(|doc| {
            let (mut props, takes_count) = listing::row_props(*doc, all_folder_docs, &cards, style, rows.pictures, rows.count);
            if takes_count {
                rows.count_read.inspect(|read| read.set(true));
            }
            if style == "stream" && sort.is_some_and(ResolvedSort::is_sequence) {
                props.date_display = None;
            }
            if let Some(field) = listing::group_property(group).filter(|_| style != "stream") {
                props.groups = listing::group_values(field, doc.declared.get(field), rows.kinds, lang, typesetting, || doc.raw_frontmatter.get(field).cloned());
            }
            props.marquee = rows.marquee;
            props.lang = rows.listing_tag.and_then(|tag| moss_core::page::card::RowLang::of(*doc, tag, lang));
            // A folder with nothing to list loses its heading with its listing.
            if let Some(id) = rows.sections.and_then(|s| s.get(&doc.url_path)).filter(|_| props.subfolder) {
                props.url = Some(format!("#{id}"));
            }
            props
        })
        .collect();

    // The caller's lookup carries the media registry; the fallback is built
    // from the scan with `dir_overrides`, so a cover under an overridden
    // folder is indexed at its output URL and keeps its real size.
    let owned_lookup;
    let media_lookup_ref: &crate::build::media::dimensions::MediaDimensionLookup = match media_lookup {
        Some(l) => l,
        None => {
            owned_lookup = crate::build::media::dimensions::MediaDimensionLookup::new(
                &project.image_files,
                &project.video_files,
                dir_overrides,
                None,
                &Default::default(),
            );
            &owned_lookup
        }
    };
    let pictures = crate::build::media::cover::BuildPictures { root: Some(Path::new(&project.root_path)), lookup: Some(media_lookup_ref) };
    let upcoming = upcoming::urls(group, folder_docs, now);
    let ask = listing::RowsAsk {
        style,
        group,
        pre_ordered,
        sort,
        upcoming: &upcoming,
        is_embed: rows.is_embed,
        placement: &rows.placement,
        lazy_cards: rows.lazy_cards,
        no_dates: rows.no_dates,
        folder: rows.folder.as_deref(),
    };
    if style == "stream" {
        use moss_core::render::cards::stream::{render, StreamAsk};
        let stream_ask = StreamAsk { host_url_path: rows.host_url_path, rebase: true, is_embed: rows.is_embed, placement: &rows.placement, lazy_cards: rows.lazy_cards, id_scopes: rows.id_scopes, fold_threads: true };
        return render(&listing::arrange(&items, &ask).flat(), folder_docs, &cards, &stream_ask);
    }
    listing::rows_html(&items, &ask, &pictures, lang, typesetting)
}

/// How a listing draws its rows, as its embed or its folder's frontmatter set it.
#[derive(Default)]
pub(crate) struct ListingRowOptions<'a> {
    pub kinds: &'a [moss_core::terms::kinds::TermKind],
    /// True only for a body `![[folder/|…]]` embed; stamps `data-embed` on the
    /// `.moss-cards-container` so CSS can give an embedded listing block
    /// rhythm distinct from the trailing automatic listing.
    pub is_embed: bool,
    /// Width and float the container wears (the figure's, when there is a caption).
    pub placement: moss_core::media::Placement,
    /// The card grid's covers all load lazily.
    pub lazy_cards: bool,
    pub count: Option<&'a ChildrenCount>,
    /// Set when a card counts in `count`'s place.
    pub count_read: Option<&'a std::cell::Cell<bool>>,
    /// The listing page's language tag, to mark a row in another language.
    pub listing_tag: Option<&'a str>,
    /// Pictures per `summary` row (`pictures:N`).
    pub pictures: Option<usize>,
    /// The strip slides sideways in a loop (`motion:marquee`).
    pub marquee: bool,
    /// The cards show no date (`dates:none`).
    pub no_dates: bool,
    /// `[site] date_style`.
    pub date_style: moss_core::i18n::dates::DateStyle,
    /// The address of the page the listing is drawn on; `style:stream` rebases
    /// each page's body to its directory.
    pub host_url_path: &'a str,
    /// The listed folder's address, which the cards' wrapper names.
    pub folder: Option<String>,
    /// The id prefixes already taken on that page, shared by every listing on
    /// it so a page drawn whole twice keeps its ids apart.
    pub id_scopes: Option<&'a std::cell::RefCell<moss_core::render::cards::stream::IdScopes>>,
    /// A listed folder whose own listing is on the same page leads there.
    pub sections: Option<&'a std::collections::HashMap<String, String>>,
}

/// Where a page's own listing goes when the body asks for it with `![[./]]`.
pub(crate) const OWN_LISTING_PLACEHOLDER: &str = "<!--MOSS_OWN_LISTING-->";

/// State the embeds of one body share while they expand, in document order.
#[derive(Default)]
struct EmbedRun<'t> {
    /// The build's terms, for the order of a kind's bars.
    terms: Option<&'t moss_core::terms::index::TermIndex>,
    /// `[site] date_style`, for the cards.
    date_style: moss_core::i18n::dates::DateStyle,
    /// Numbers each embed, so SVG identities stay unique across the page.
    ordinal: std::cell::Cell<usize>,
    /// The page's own listing has been given its spot.
    own_listing_placed: std::cell::Cell<bool>,
}

/// Whether a bare embed of the page's own folder stands for the listing the
/// renderer ends the page in: no options, the target is the host itself, and
/// the host draws that listing. With options it stays a plain embed.
fn is_own_listing_spot(
    parsed: &ParsedMarker<'_>,
    target_doc: Option<&ParsedDocument>,
    from: &str,
    all_docs: &[ParsedDocument],
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
) -> bool {
    let bare = ParsedMarker { path: parsed.path, from: parsed.from, source_host: parsed.source_host, lazy_cards: parsed.lazy_cards, ..Default::default() } == *parsed;
    bare && target_doc.is_some_and(|target| {
        all_docs.iter().find(|d| d.source_path.as_deref() == Some(from)).is_some_and(|host| {
            host.url_path == target.url_path
                && crate::build::render::incremental::listing::draws_own_listing(
                    host,
                    place_maps.is_some_and(|maps| maps.is_explorer_root_for_doc(host)),
                )
        })
    })
}

/// Expand every folder-list marker in the whole build, in place.
///
/// The between-phases home of [`resolve_markers`]: it runs after
/// `populate_direct_children_sorts` (so a target folder's resolved sort axis is
/// available to inherit) and before the render phase (which would otherwise
/// emit the marker comment into the page verbatim).
///
/// Iterating by index is what makes the borrows work: expanding one document's
/// markers reads `&documents` to find the target folder and its children, so
/// the body being rewritten is taken OUT of the vec for the duration and put
/// back after. Both shapes of that body move together — `html_content` is
/// `body_plan` flattened, and the render phase reads the plan, so
/// leaving either one behind would silently drop the expansion.
///
/// `media_lookup` is the caller's already-built `MediaDimensionLookup` — the
/// same one `generate_blocking_content` builds once from
/// `project.image_files`/`project.video_files`/`dir_overrides` for the
/// markdown pass. Building a second copy here used to cost a full pass over
/// every image and video's dimensions/color/LQIP on EVERY build this
/// function ran at all, regardless of whether any listing actually changed —
/// corpus-scaled work identical in shape to `page_map`/`external_url_map`'s.
#[cfg(test)]
pub(crate) fn expand_markers_in_documents(
    documents: &mut [ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    media_lookup: &crate::build::media::dimensions::MediaDimensionLookup,
    site_typesetting: Option<&str>,
) {
    expand_markers_in_documents_with_place_maps(documents, project, dir_overrides, media_lookup, site_typesetting, Default::default(), &Default::default(), None, None, None, crate::build::inputs::now())
}

/// Whether a folder-embed marker on the page asks for `motion:marquee`.
fn has_marquee_marker(doc: &ParsedDocument) -> bool {
    [Some(doc.html_content.as_str()), doc.hero_html.as_deref()].into_iter().flatten().any(|html| {
        html.split(MARKER_FOLDER_LIST).skip(1).any(|marker| marker.split(MARKER_END).next().is_some_and(|body| body.split('|').any(|tok| tok.trim() == "motion=marquee")))
    })
}

#[allow(clippy::too_many_arguments)]
pub fn expand_markers_in_documents_with_place_maps(
    documents: &mut [ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    media_lookup: &crate::build::media::dimensions::MediaDimensionLookup,
    site_typesetting: Option<&str>,
    date_style: moss_core::i18n::dates::DateStyle,
    counts: &ListingCounts,
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
    terms: Option<&moss_core::terms::index::TermIndex>,
    calendar: Option<(&crate::build::feeds::calendar::CalendarPlan, &crate::build::site_url::SiteUrl)>,
    now: chrono::NaiveDateTime,
) {
    hero_from::resolve_all(documents, project, dir_overrides, media_lookup, now);
    stream::absorb_listed_features(documents, project, now);
    let has_marker = |d: &ParsedDocument| [Some(d.html_content.as_str()), d.hero_html.as_deref()].into_iter().flatten().any(|h| h.contains(MARKER_FOLDER_LIST));
    if !documents.iter().any(|d| has_marker(d) || d.members_full.as_deref().is_some_and(has_marker)) {
        return;
    }
    for i in 0..documents.len() {
        if has_marker(&documents[i]) {
            expand_document(documents, i, project, dir_overrides, media_lookup, site_typesetting, date_style, counts, place_maps, terms, calendar, now);
        }
        // The whole body of a members page takes the page's place for its
        // own expansion, so it lists what the page itself would.
        if let Some(full) = documents[i].members_full.take() {
            if has_marker(&full) {
                let public = std::mem::take(&mut documents[i]);
                documents[i] = public.with_body_of(&full);
                expand_document(documents, i, project, dir_overrides, media_lookup, site_typesetting, date_style, counts, place_maps, terms, calendar, now);
                let expanded = std::mem::replace(&mut documents[i], public);
                documents[i].members_full = Some(Box::new(expanded));
            } else {
                documents[i].members_full = Some(full);
            }
        }
    }
}

/// Replace the folder-embed markers of `documents[i]` with their listings.
#[allow(clippy::too_many_arguments)]
fn expand_document(
    documents: &mut [ParsedDocument],
    i: usize,
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    media_lookup: &crate::build::media::dimensions::MediaDimensionLookup,
    site_typesetting: Option<&str>,
    date_style: moss_core::i18n::dates::DateStyle,
    counts: &ListingCounts,
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
    terms: Option<&moss_core::terms::index::TermIndex>,
    calendar: Option<(&crate::build::feeds::calendar::CalendarPlan, &crate::build::site_url::SiteUrl)>,
    now: chrono::NaiveDateTime,
) {
    let from = documents[i]
        .source_path
        .clone()
        .unwrap_or_else(|| documents[i].url_path.clone());
    maps::record_placements(&mut documents[i], &from);
    let lang = documents[i].lang; // hosting page's language, not site default
    let typesetting = crate::build::render::config::effective_typesetting(
        documents[i].typesetting.as_deref(),
        site_typesetting,
    )
    .map(str::to_owned);
    let mut plan = documents[i].body_plan.take();
    // Every marker here came from an authored `![[folder/|…]]`, never from
    // `synthesize_children_marker`. One SVG identity sequence per page.
    let run = EmbedRun { terms, date_style, ..Default::default() };
    let folders = crate::build::folder_index::BuildFolderIndex { docs: documents, html_files: &project.html_files, dir_overrides };
    let shown = ListingHost::of(&documents[i], counts).with_sections(plan.as_ref(), &from, &folders);
    // The markers still carry the authored options, so the page's script
    // gate is read from them before they are replaced by the listing.
    documents[i].features.marquee |= has_marquee_marker(&documents[i]);
    let expand = |html: &str| {
        resolve_markers_impl(
            html,
            &from,
            documents,
            project,
            dir_overrides,
            lang,
            typesetting.as_deref(),
            Some(media_lookup),
            true,
            place_maps,
            &run,
            &shown,
            now,
        )
    };
    let links_for = calendar_tokens::links_for(calendar, &documents[i], now);
    // The hero sits before the body, so its listings come first in the page's order.
    let hero = documents[i].hero_html.as_deref().map(expand);
    let mut dropped = Vec::new();
    let resolved = match plan.as_mut() {
        Some(p) => {
            dropped = p.expand_html(&expand);
            calendar_tokens::settle(p, &links_for);
            p.to_html()
        }
        None => {
            let mut p = crate::build::markdown::body_plan::BodyPlan::opaque(expand(&documents[i].html_content));
            calendar_tokens::settle(&mut p, &links_for);
            p.to_html()
        }
    };
    documents[i].body_plan = plan;
    documents[i].html_content = resolved;
    documents[i].hero_html = hero;
    counts.note(&shown.url_path, &shown.count_read);
    if shown.stream.get() {
        stream::absorb_into(documents, i, &shown.streamed.into_inner());
    }
    documents[i].embedded_listing_urls = shown.urls.into_inner();
    empty_section_note::note_dropped_sections(&documents[i], &dropped);
}

/// Scan `html` for folder-list markers and replace each with rendered HTML.
///
/// Inputs:
/// - `html`: rendered page HTML containing zero or more markers
/// - `from_md_path`: source markdown path of the page (used as the default
///   `from` for relative resolution — the marker carries its own `from=` too,
///   from the original markdown source)
/// - `all_docs` / `project` / `dir_overrides` / `site_lang`: pipeline state
///   forwarded to `generate_children`
#[cfg(test)]
pub(crate) fn resolve_markers(
    html: &str,
    from_md_path: &str,
    all_docs: &[ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    site_lang: crate::i18n::Language,
    typesetting: Option<&str>,
    media_lookup: Option<&crate::build::media::dimensions::MediaDimensionLookup>,
) -> String {
    // The page the markers sit on, or a stand-in at the source's address.
    let stand_in = || ParsedDocument { url_path: from_md_path.replace(".md", ".html"), lang: site_lang, ..Default::default() };
    let host = all_docs.iter().find(|d| d.source_path.as_deref() == Some(from_md_path)).map_or_else(|| ListingHost::of(&stand_in(), &Default::default()), |d| ListingHost::of(d, &Default::default()));
    resolve_markers_with_place_maps(
        html, from_md_path, all_docs, project, dir_overrides, site_lang,
        typesetting, media_lookup, None, &host, Default::default(), crate::build::inputs::now(),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_markers_with_place_maps(
    html: &str,
    from_md_path: &str,
    all_docs: &[ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    site_lang: crate::i18n::Language,
    typesetting: Option<&str>,
    media_lookup: Option<&crate::build::media::dimensions::MediaDimensionLookup>,
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
    host: &ListingHost,
    date_style: moss_core::i18n::dates::DateStyle,
    now: chrono::NaiveDateTime,
) -> String {
    resolve_markers_impl(
        html,
        from_md_path,
        all_docs,
        project,
        dir_overrides,
        site_lang,
        typesetting,
        media_lookup,
        false,
        place_maps,
        &EmbedRun { date_style, ..Default::default() },
        host,
        now,
    )
}

/// Shared implementation behind [`resolve_markers`]. `is_embed` threads to
/// [`render_one`]/[`generate_children`], which stamp `data-embed` at the
/// point the container is first built (never by re-scanning emitted HTML —
/// ratchet row `(p)`), distinguishing a body `![[folder/|…]]` embed
/// from the frontmatter listing `synthesize_children_marker` produces, since
/// both share this same marker format and `render_one`. Only
/// [`expand_markers_in_documents`] passes `true`; `resolve_markers` always
/// passes `false`, so its own callers are unaffected.
#[allow(clippy::too_many_arguments)]
fn resolve_markers_impl(
    html: &str,
    from_md_path: &str,
    all_docs: &[ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    site_lang: crate::i18n::Language,
    typesetting: Option<&str>,
    media_lookup: Option<&crate::build::media::dimensions::MediaDimensionLookup>,
    is_embed: bool,
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
    run: &EmbedRun<'_>,
    host: &ListingHost,
    now: chrono::NaiveDateTime,
) -> String {
    if !html.contains(MARKER_FOLDER_LIST) {
        return html.to_string();
    }

    let mut out = String::with_capacity(html.len());
    let mut remaining = html;

    loop {
        let Some((before, after_prefix)) = remaining.split_once(MARKER_FOLDER_LIST) else {
            out.push_str(remaining);
            break;
        };
        out.push_str(before);
        let Some((body, rest)) = after_prefix.split_once(MARKER_END) else {
            // Unterminated marker — copy the rest verbatim and bail.
            out.push_str(MARKER_FOLDER_LIST);
            out.push_str(after_prefix);
            break;
        };

        let rendered = match parse_marker_body(body) {
            Some(parsed) => {
                warn_unknown_options(from_md_path, &parsed);
                render_one(
                    &parsed,
                    run,
                    from_md_path,
                    all_docs,
                    project,
                    dir_overrides,
                    site_lang,
                    typesetting,
                    media_lookup,
                    is_embed,
                    place_maps,
                    host,
                    now,
                )
            }
            None => Err(format!("Invalid folder-embed marker: {body}")),
        };
        // The placeholder stays visible; the problem is also reported where
        // `--strict` counts it, naming the page and the target.
        let rendered = match rendered {
            Ok(html) => html,
            Err(problem) => {
                crate::build::cli_output::log_warn_problem!("[{from_md_path}] unresolved folder embed: {problem}");
                format!(r#"<div class="moss-embed-missing">{}</div>"#, html_escape(&problem))
            }
        };
        out.push_str(&rendered);
        remaining = rest;
    }

    out
}

/// If the resolved folder has a source `index.html` (or `.htm`) in
/// `project.html_files`, render it as an iframe (the same emission used by
/// `![[file.html]]` wikilinks). Returns `None` when neither is present
/// — the caller falls back to the missing-folder diagnostic.
///
/// `folder_id` is the URL-space, forward-slash-separated, no-trailing-slash
/// project-relative path (as produced by `resolve_folder_id`). It matches
/// `FileInfo.path`, which is also forward-slash + project-relative.
///
/// Dispatching into `synthesize_iframe_html` (the iframe
/// synthesizer) rather than inlining the emission means any future change
/// to the iframe shape (sandbox attribute, default sizing) flows here
/// automatically.
///
/// **Pretty-URL adjustment.** `synthesize_iframe_html` consumes a URL string
/// computed by `relative_asset_path(from_path, target_path)` — which returns
/// a path relative to `from_path`'s filesystem parent. The marker pass runs
/// AFTER `adjust_relative_paths_for_pretty_urls` (the pass that adds `../`
/// for pretty-URL-wrapped non-index pages), so newly spliced iframes need
/// the same adjustment applied locally. The file form (`![[file.html]]`)
/// gets the adjustment automatically because wikilink resolution happens
/// BEFORE the pretty-URL pass; folder embeds, resolved via this marker,
/// need it here. Translation-home pages are not handled — they're a niche
/// enough case that we accept the false positive (extra `../`) for v1.
fn try_render_folder_index_iframe(
    folder_id: &str,
    from_path: &str,
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    size: Option<&str>,
    all_docs: &[ParsedDocument],
) -> Option<String> {
    // Locate which index file exists. The lookup uses the case-preserving
    // `folder_id` because `project.html_files` carries raw on-disk paths.
    let index_name = ["index.html", "index.htm"].iter().find(|name| {
        let path = if folder_id.is_empty() {
            (**name).to_string()
        } else {
            format!("{}/{}", folder_id, name)
        };
        project.html_files.iter().any(|f| f.path == path)
    })?;

    // Compute the iframe src in OUTPUT space. moss writes copied files —
    // including passthrough subtrees (copy_deferred_assets) — to the path
    // produced by `resolve_path_with_overrides`, which slugifies intermediate
    // directory segments (e.g. "Resources/" → "resources/", "my app/" →
    // "my-app/") while preserving the leaf filename. The src must be the
    // relative path between the OUTPUT paths of the embedding page and the
    // target index — emitting the raw case-preserving `folder_id` leaks
    // source-case directories into the URL and 404s on case-sensitive servers
    // (it only resolves on case-insensitive macOS APFS, which is why preview
    // passes but deploy breaks). Mapping `from_path` through the same function
    // keeps the relative computation in output space, so a shared mixed-case
    // prefix still cancels (e.g. embedding /Resources/app/ from Resources/).
    let target_src = if folder_id.is_empty() {
        (*index_name).to_string()
    } else {
        format!("{}/{}", folder_id, index_name)
    };
    // Folder-as-iframe runs in the desktop app's build pipeline outside the
    // markdown emission path (no pulldown-cmark), so call the iframe
    // synthesizer directly. Folder embeds carry
    // a `|size` token (e.g. `![[/app/|80%]]`) which we translate into the
    // iframe's `width` and `height` params — mirroring the wikilink
    // dispatcher's `build_synth_params` Iframe arm. Any other per-link
    // grammar (?query/#fragment/title) is still unsupported here.
    // `AssetSnapshot` is unused by the iframe synthesizer (iframes target
    // HTML, which moss does not transform), so an empty snapshot suffices.
    let url = moss_core::resolve::output_url::reference_output_url(from_path, &target_src, dir_overrides);
    let mut params = TitleParams::default();
    // `Sizing::Width(d)` → width only; `Sizing::Box(w, h)` → both. An
    // unparseable token falls through to a default (unsized) iframe.
    if let Some(sizing) = size.and_then(Sizing::parse) {
        match sizing {
            Sizing::Width(w) => {
                params.insert("width", w.to_css());
            }
            Sizing::Box(w, h) => {
                params.insert("width", w.to_css());
                params.insert("height", h.to_css());
            }
        }
    }
    let assets = AssetSnapshot::new();
    let html = moss_core::render::iframe::synthesize_iframe_html(
        &params,
        &moss_core::media::Placement::default(),
        &url,
        &assets,
    );

    // Apply the pretty-URL `../` adjustment if the embedding page is
    // pretty-URL-wrapped (non-index). See doc-comment above.
    let adjusted = if is_index_source(from_path, all_docs) {
        html
    } else {
        crate::build::markdown::html_post::adjust_relative_paths_for_pretty_urls(&html)
    };
    Some(adjusted)
}

/// Whether the markdown at `from_path` becomes its own folder's index page
/// (no pretty-URL wrap). True for `index.md`, `README.md`, same-name
/// children (`recipes/recipes.md`), language-suffixed home stems, the root
/// self-named home, and `home: true` / translation-inherited homes.
///
/// Ground truth is the home election: a resolved home's `kind` is
/// `PageKind::Folder`, so a matching `source_path` settles it — covering the
/// `is_home_override`/inherited cases and the root (`parent_name == ""`) case the
/// filename heuristic alone misses. The filename check remains as a fallback for
/// synthesized `from` paths that have no backing doc (e.g. `"<folder>/index.md"`,
/// which the `children:` render path passes as `from` for a folder index).
fn is_index_source(from_path: &str, all_docs: &[ParsedDocument]) -> bool {
    if all_docs
        .iter()
        .any(|d| d.source_path.as_deref() == Some(from_path) && d.kind == PageKind::Folder)
    {
        return true;
    }
    let path = std::path::Path::new(from_path);
    let stem_lower = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let parent_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    moss_core::home::is_home_file(&stem_lower, &parent_name)
}

/// The documents a listing of the slugged folder (`""` for the root) shows:
/// core's selector, which the renderer, the folder-index loop and the
/// listing-group digest all ask, so they cannot disagree.
pub(crate) fn select_children_by_slug<'a>(
    folder_id_slug: &str,
    is_flatten: bool,
    scope_default_tree: bool,
    exclude_nav: bool,
    edition: &str,
    all_docs: &'a [ParsedDocument],
    project: &ProjectStructure,
) -> Vec<&'a ParsedDocument> {
    let scope = moss_core::page::listing::ListingScope {
        folder: folder_id_slug,
        flatten: is_flatten,
        default_tree_only: scope_default_tree,
        exclude_nav,
        edition,
    };
    let site = moss_core::page::listing::ListingSite {
        has_language_trees: project.has_language_trees,
        has_content_folders: project.has_content_folders,
    };
    moss_core::page::listing::select(&scope, all_docs, site)
}

enum Listed<'a> {
    Iframe(String),
    Pages(shown::Chosen<'a>),
}

/// An embed's target resolved: an app to frame, or the pages it selects
/// (before sort and limit). Shared by the embed and by a `from=` hero.
#[allow(clippy::too_many_arguments)]
fn list_pages<'a>(
    parsed: &ParsedMarker<'_>,
    from: &str,
    all_docs: &'a [ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    now: chrono::NaiveDateTime,
) -> Result<Listed<'a>, String> {
    // Route the three-branch decision through moss-core's `classify_reference_verdict`:
    // `dir_has_markdown_index` → FolderListing (Branch 1), else
    // `dir_has_static_index` → FolderIndexIframe (Branch 2), else NotFound.
    // The asset/url stubs are never consulted.
    let folder_idx = crate::build::folder_index::BuildFolderIndex {
        docs: all_docs,
        html_files: &project.html_files,
        dir_overrides,
    };
    let (verdict, folder_id) = resolve_folder_embed(parsed.path, from, &folder_idx);
    // `folder_id` is case-preserving (e.g. "Resources/harbor-tide-map-app"),
    // while `ParsedDocument.url_path` is slugified — lowercased and
    // punctuation-rewritten via `moss_core::slug::slugify_path_segments`
    // (`&` becomes `and`, other punctuation becomes `-`; the folder's own
    // URL is made by the same function, so the lookup must use it too).
    // Compute the slugified form for URL-space lookups (target_doc match,
    // folder_prefix filter, "more" href). Keep `folder_id` for source-side
    // lookups (e.g. `project.html_files` carries raw on-disk paths).
    let url_slug = |id: &str| folder_idx.url_slug(id);
    let folder_id_slug = url_slug(&folder_id);
    let classified = verdict.resolved;
    use moss_core::resolve::reference::ReferenceKind;

    let target_doc: Option<&ParsedDocument> = match classified.kind {
        ReferenceKind::FolderListing => {
            // Branch 1: re-find the doc `dir_has_markdown_index` found, the
            // same way it found it (root by identity, else by `url_path` —
            // see that method's comment).
            let target_slug = classified.target_path.as_deref().map_or_else(|| folder_id_slug.clone(), url_slug);
            let found = if target_slug.is_empty() {
                all_docs.iter().find(|d| d.kind == PageKind::Folder && crate::build::folder_index::is_root_source(d))
            } else {
                let target_url = format!("{}/index.html", target_slug);
                all_docs.iter().find(|d| d.url_path == target_url)
            };
            match found {
                Some(d) => Some(d),
                // Unreachable: dir_has_markdown_index ⇒ this find succeeds. Keep
                // the missing-div fallback so a future predicate drift is safe.
                None => return Err(not_found(&folder_id)),
            }
        }
        ReferenceKind::FolderIndexIframe => {
            // Branch 2: no content-folder doc, but a source index.html exists.
            // Pass the raw `folder_id` (for the on-disk html_files lookup) plus
            // `dir_overrides`, so the iframe src is computed in output space and
            // matches the slugified destination directory.
            if let Some(iframe) = try_render_folder_index_iframe(
                &folder_id,
                from,
                project,
                dir_overrides,
                parsed.size.as_deref(),
                all_docs,
            ) {
                return Ok(Listed::Iframe(iframe));
            }
            // Defensive: predicate said iframe but the synthesizer declined.
            return Err(not_found(&folder_id));
        }
        _ => {
            // Branch 3: no folder doc and no static index. One more shape is
            // still listable: a pseudo-folder that exists only through
            // `also_in` memberships — a CLAIMED term (`build::terms`), whose
            // page is a real doc elsewhere so no `<key>/index.html` doc
            // exists. The memberships are real; list them with default sort.
            //
            // The same rule covers a real folder with pages but no home file:
            // its index page is synthesized after markers expand, so no
            // `<key>/index.html` doc exists yet, but pages sit under it.
            let under = format!("{folder_id_slug}/");
            let has_members = all_docs.iter().any(|d| {
                d.also_in
                    .as_ref()
                    .is_some_and(|f| f.iter().any(|k| *k == folder_id_slug))
                    || (!folder_id_slug.is_empty() && d.url_path.starts_with(&under))
            });
            if !has_members {
                // Show the resolved folder, keeping a site-absolute target's leading slash.
                let shown = if parsed.path.starts_with('/') {
                    format!("/{folder_id}")
                } else {
                    folder_id.clone()
                };
                return Err(format!("No pages under {shown}/"));
            }
            None
        }
    };

    // Collect children respecting the depth param via the shared selector.
    // "all" flattens all descendants; "direct" (default) is one level only.
    let is_flatten = parsed.depth.as_deref() == Some("all");
    let host = all_docs.iter().find(|d| d.source_path.as_deref() == Some(from));
    // Bars keep `where:` for the pages inside each group, not the groups.
    let wheres: &[_] = if parsed.style.as_deref() == Some("bars") { &[] } else { &parsed.wheres };
    let pages = members::select(
        &folder_id_slug,
        is_flatten,
        parsed.scope_default_tree,
        parsed.exclude_nav,
        moss_core::page::listing::KeepFilter { covers_only: parsed.covers == Some("only"), when: parsed.when, wheres },
        now,
        host,
        all_docs,
        project,
    );
    Ok(Listed::Pages(shown::Chosen { folder_slug: folder_id_slug, target_doc, is_flatten, pages }))
}

/// The marker's own style and group win over the ones detected from its pages.
fn order_listed<'a>(
    parsed: &ParsedMarker<'_>,
    pages: &[&'a ParsedDocument],
    target_doc: Option<&ParsedDocument>,
    folder: &str,
    is_flatten: bool,
    now: chrono::NaiveDateTime,
) -> members::Ordered<'a> {
    let style = parsed.style.as_ref().filter(|style| style.as_str() != "map").map(|s| moss_core::Resolved::frontmatter(s.clone()));
    // Year headings are dates too: `dates:none` drops them unless `group:` asks.
    let group = parsed.group.clone().or_else(|| parsed.no_dates.then(|| "none".to_string())).map(moss_core::Resolved::frontmatter);
    let now = upcoming::minute(now);
    let ask = moss_core::page::listing::OrderAsk { folder, flatten: is_flatten, sort: parsed.sort, style: style.as_ref(), group: group.as_ref(), limit: parsed.limit, when: parsed.when, now: &now, archive: false };
    members::order(pages, target_doc, &ask)
}

/// Render a single resolved marker. `Err` carries the plain-text problem when
/// the target does not resolve; the caller renders the placeholder and reports it. `is_embed` — see [`resolve_markers_impl`] — passes
/// straight through to [`generate_children`], which is where it actually
/// shapes output.
#[allow(clippy::too_many_arguments)]
fn render_one(
    parsed: &ParsedMarker<'_>,
    run: &EmbedRun<'_>,
    from_md_path: &str,
    all_docs: &[ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    site_lang: crate::i18n::Language,
    typesetting: Option<&str>,
    media_lookup: Option<&crate::build::media::dimensions::MediaDimensionLookup>,
    is_embed: bool,
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
    host: &ListingHost,
    now: chrono::NaiveDateTime,
) -> Result<String, String> {
    let ordinal = run.ordinal.replace(run.ordinal.get() + 1);
    // Prefer the marker's `from=` (the original markdown source); the
    // page-level `from_md_path` is a safe fallback when older markers omit it.
    let from = if parsed.from.is_empty() { from_md_path } else { parsed.from };
    let drawn_as = shown::Drawn::of(parsed);
    if let (shown::Drawn::Map, Some(html)) = (drawn_as, place_maps.and_then(|maps| maps::render_place_root(parsed, ordinal, from, all_docs, maps))) {
        return Ok(html);
    }
    let own_spot_open = is_embed && !run.own_listing_placed.get();
    let selected = shown::select(parsed, from, own_spot_open, all_docs, project, dir_overrides, place_maps, &|url| host.urls.borrow().contains(url), now)?;
    if !matches!(selected, shown::Selection::Iframe(_) | shown::Selection::Levels | shown::Selection::CountryMap) {
        members::warn_unknown_where_fields(from, &parsed.path, &parsed.wheres, all_docs);
    }
    let (chosen, is_map) = match selected {
        shown::Selection::Iframe(html) => return Ok(html),
        shown::Selection::Levels => return Ok(maps::render_levels(parsed, all_docs)),
        shown::Selection::CountryMap => return Ok(maps::render(parsed, ordinal, all_docs, place_maps, now)),
        shown::Selection::Count(count) => return Ok(count.to_string()),
        shown::Selection::Bars(chosen) => {
            return bars::draw(parsed, from, chosen.target_doc, &chosen.pages, all_docs, project, run.terms, site_lang, now)
        }
        shown::Selection::Own => {
            run.own_listing_placed.set(true);
            return Ok(OWN_LISTING_PLACEHOLDER.to_string());
        }
        shown::Selection::Map(chosen) => (chosen, true),
        shown::Selection::Pages(chosen) => (chosen, false),
    };
    let shown::Chosen { folder_slug: folder_id_slug, target_doc, is_flatten, pages: folder_docs } = chosen;
    if folder_docs.is_empty() {
        return Ok(String::new());
    }

    if is_map {
        // A `style:map` embed is a listing card — always `route: false`,
        // same as any other aggregate/listing surface (rule: listing
        // cards never draw a route).
        if let Some(svg) = place_maps.and_then(|map| map.render_term_map(&folder_id_slug, folder_docs.iter().copied(), from, ordinal, false, true)) {
            return Ok(place_map_with_placement(svg, &parsed.placement, parsed.caption.as_deref()));
        }
        warn_map_fallback_once(parsed.path, "has no coordinate-bearing places");
    } else if drawn_as == shown::Drawn::Map {
        warn_map_fallback_once(parsed.path, "is not a place term");
    }

    let members::Ordered { resolved, style: style_resolved, group: effective_group, pre_ordered, limited, truncated, .. } =
        order_listed(parsed, &folder_docs, target_doc, &folder_id_slug, is_flatten, now);
    host.urls.borrow_mut().extend(limited.iter().map(|d| d.url_path.clone()));
    if style_resolved.value == "stream" {
        host.stream.set(true);
        host.streamed.borrow_mut().extend(limited.iter().filter(|d| stream::drawn_whole(d, &host.url_path)).map(|d| d.url_path.clone()));
    }
    let children_style = style_resolved.value.clone();
    repeat_note::note_cut_card_texts(from, &children_style, &limited);

    let all_docs_refs: Vec<&ParsedDocument> = all_docs.iter().collect();

    // With a caption, the whole placement — width, float AND size — moves
    // out to the figure wrapping the listing (the width escape is a
    // direct-child selector, and the figure has no width of its own to size
    // itself by otherwise); without one the container wears it itself.
    let container_placement = if parsed.caption.is_some() { Default::default() } else { parsed.placement.clone() };

    let folder_home = folder_home(&folder_id_slug);
    let rows = ListingRowOptions {
        kinds: run.terms.map(|index| index.kinds()).unwrap_or_default(),
        is_embed,
        placement: container_placement,
        lazy_cards: parsed.lazy_cards,
        count: host.count.as_ref(),
        count_read: Some(&host.count_read),
        listing_tag: Some(&host.lang_tag),
        pictures: parsed.pictures,
        marquee: parsed.marquee,
        no_dates: parsed.no_dates,
        date_style: run.date_style,
        host_url_path: &host.url_path,
        folder: Some(crate::build::served_path::served_address(&folder_home)),
        id_scopes: Some(&host.id_scopes),
        sections: Some(&host.sections),
    };

    // Dispatch rendering based on style.
    let render_group = |docs: &[&ParsedDocument]| {
        let mut html = generate_children(
            docs,
            &all_docs_refs,
            project,
            &children_style,
            &effective_group,
            site_lang,
            pre_ordered,
            dir_overrides,
            typesetting,
            media_lookup,
            Some(&resolved),
            &rows,
            now,
        );
        let root = moss_core::render::html_tags::tags(&html).next().filter(|(_, tag)| tag.attr("data-embed").is_some());
        if let (Some(line), Some((span, _))) = (parsed.source_host, root) {
            html.insert_str(span.end - 1, &format!(r#" data-source-host="{line}""#));
        }
        html
    };
    // A page that won a term claim splits its listing by the field each
    // member was named through — one group under "Author", another under
    // "Editor". The split is read off the claiming page, where
    // `build::terms::derive_terms` resolved it; this file has no `TermIndex`
    // and re-deriving it here is exactly the drift that would let the
    // claimed and generated pages of one term disagree. `folder_id_slug` is
    // the term key on this path, so the claimant is the one document whose
    // `term_listing` names it. Every other listing — and a term whose
    // members all came through one field — gets `None` and renders as one
    // unlabelled listing, byte for byte as before.
    let claiming_doc =
        all_docs.iter().find(|d| d.term_listing.as_deref() == Some(folder_id_slug.as_str()));
    let term_sections = claiming_doc.and_then(|d| d.term_sections.as_deref());
    let listing = crate::build::terms::render_term_sections(term_sections, &limited, site_lang, render_group)
        .unwrap_or_else(|| render_group(&limited));
    // The claimed half of the same children chrome the generated
    // page gets in `render/blocking.rs`, read off the claiming document
    // beside `term_sections` above — `None` (rendered empty) for every
    // non-place term, since `derive_terms` only ever sets this field
    // from a place-typed kind's resolved data.
    let place_children_html = claiming_doc
        .and_then(|d| d.place_children.as_deref())
        .and_then(crate::build::components::place_hierarchy::render_children)
        .unwrap_or_default();
    let listing = format!("{}{}", listing, place_children_html);

    // Suppress the More link when the embed is on the folder's own home page
    // (self-referential listing): a "More →" link to the page the reader is
    // on is meaningless. The host page is the folder's home when its address
    // is the folder's, which holds for a self-named embed like `![[Opera/]]`
    // from `Opera/Opera.md` and for a folder whose home renames it with `url:`.
    // A page not among the documents is judged by its source directory.
    let is_self_listing = match all_docs.iter().find(|d| d.source_path.as_deref() == Some(from)) {
        Some(host) => host.url_path == folder_home,
        None => {
            let note_dir = std::path::Path::new(from).parent().and_then(|p| p.to_str()).unwrap_or("");
            is_index_source(from, all_docs) && moss_core::slug::slugify_path_segments(note_dir) == folder_id_slug
        }
    };

    // An explicit target — `children_more:` frontmatter or the embed's own
    // `more:<target>` param, unified into `parsed.more` — always wins, and
    // fires even on a self-listing: its whole point is to send the reader
    // somewhere OTHER than the page they're on, which is exactly the case
    // the default More link suppresses. Its link text is the target page's
    // own title ("Archive →") rather than the localised "More →" below,
    // since the target is a named page, not "the rest of this folder".
    // An unresolvable target is a broken reference: `children_more`'s
    // bracket form is also caught by the frontmatter-wikilink pass (same
    // path `cover`/`sidebar`/`children_source` go through), but the embed's
    // `more:` has no such pass, so the warning below is this field's only
    // one — omitted either way rather than falling back to the folder's own URL.
    //
    // Absent that, fall back to the folder's own page — suppressed on a
    // self-listing (meaningless: a "More →" back to the page you're already
    // on) and on a pseudo-folder (`target_doc.is_some()`; a claimed term has
    // no page at `/<key>/` for More to land on — a dead link would 404).
    let path_resolver = crate::build::assets::paths::PathResolver::new()
        .with_dir_overrides(dir_overrides.clone());
    let more_link: Option<String> = if !truncated
        || parsed.more.as_deref() == Some("none")
    {
        // `more:none` (or `children_more: none`) draws no link at all, for a
        // page that writes its own under the listing.
        None
    } else if let Some(more_ref) = parsed.more.as_deref() {
        match moss_core::page::listing::more_target(more_ref, from, all_docs) {
            Some(doc) => Some(moss_core::page::listing::more_link_html(doc, |url| path_resolver.resolve_url(url))),
            None => {
                crate::build::cli_output::log_warn_problem!(
                    "[{from_md_path}] the More link target \"{more_ref}\" does not resolve to a page. Omitting the More link."
                );
                None
            }
        }
    } else if !is_self_listing && target_doc.is_some() {
        Some(moss_core::page::listing::more_paragraph(&folder_id_slug, crate::i18n::t(site_lang, "more_link"), |url| path_resolver.resolve_url(url)))
    } else {
        None
    };

    let listing = match more_link {
        Some(more) => format!("{listing}\n{more}"),
        None => listing,
    };
    let embed = match parsed.caption.as_deref() {
        Some(caption) => moss_core::render::placement::wrap_embed_with_caption(
            &listing,
            &parsed.placement,
            caption,
        ),
        None => listing,
    };
    Ok(match target_doc {
        // The links describe the listing as shown, so a listing with no event
        // still to come (`when:past`) leaves none.
        Some(t) if is_embed && limited.iter().any(|d| upcoming::is_upcoming(d, now)) => {
            format!("{embed}{}", calendar_tokens::token(ordinal, &t.url_path))
        }
        _ => embed,
    })
}

fn not_found(folder_id: &str) -> String {
    format!("Folder not found: /{folder_id}/")
}

/// Synthesize a folder-list marker from a page's `children_*` frontmatter fields.
///
/// Called from `html.rs` for homepage and folder-index pages, replacing the
/// direct `generate_children()` call so both frontmatter and embed paths
/// flow through the same `resolve_markers()` + `render_one()` pipeline.
///
/// `folder_path` — the target folder's site path without leading/trailing slash
/// (e.g. `"news"` for `children: '[[News]]'`, `"articles"` for a folder index
/// listing its own children, `""` for the root). An absolute leading `/` is
/// added by this function so `resolve_folder_id` never misinterprets the path
/// as relative.
///
/// `from_md_path` — source markdown path for relative path resolution in render_one.
///
/// A home lists its whole edition (depth "all"), dropping other editions'
/// pages and top-level nav pages (the nav bar already shows those), unless
/// `children_source` names another folder on purpose; see [`moss_core::page::listing::home_defaults`].
/// `names_scoped_home` is set when `children_source` names an edition home whose
/// own listing is scoped: the listing then takes that home's filters too.
/// Any other host lists its own `folder_path` at depth "direct", unfiltered.
pub fn synthesize_children_marker(
    doc: &crate::build::types::ParsedDocument,
    folder_path: &str,
    from_md_path: &str,
) -> String {
    synthesize_children_marker_for(doc, folder_path, from_md_path, false)
}

/// [`synthesize_children_marker`] for a host whose `children_source` may name an
/// edition home (`names_scoped_home`).
pub(crate) fn synthesize_children_marker_for(
    doc: &crate::build::types::ParsedDocument,
    folder_path: &str,
    from_md_path: &str,
    names_scoped_home: bool,
) -> String {
    use moss_core::resolve::embed_renderer::folder_list::{FolderEmbedParams, emit_marker};

    let home = moss_core::page::listing::home_defaults(doc);
    let scoped = home.scoped || names_scoped_home;
    let depth = doc.children_depth.clone().or_else(|| home.depth_all.then(|| "all".to_string()));
    let params = FolderEmbedParams {
        limit: doc.children_limit.map(|n| n as usize),
        style: doc.children_style.as_ref().map(|r| r.value.clone()),
        depth,
        group: doc.children_group.as_ref().map(|r| r.value.clone()),
        covers: doc.children_covers.clone(),
        when: doc.children_when.clone(),
        pictures: doc.children_pictures.map(|n| n as usize),
        marquee: doc.children_motion.is_some(),
        // An empty `children_more` is absent, so the default link is drawn.
        more: doc.children_more.clone().filter(|s| !s.is_empty()),
        scope_default_tree: scoped,
        exclude_nav: scoped,
        // The page's own listing shares the page's one eager slot with its
        // hero or leading image.
        lazy_cards: doc.body_claims_eager,
        // Sort comes from the target's own cache; size, filters, placement,
        // caption, `repeat:none` and `dates:none` are body-embed vocabulary.
        ..Default::default()
    };
    // Always emit an absolute path (leading /) so resolve_folder_id doesn't
    // interpret the path as relative to from_md_path's parent directory.
    // A relative "blog/" emitted from "blog/index.md" would resolve to "blog/blog".
    let path_with_slash = if folder_path.is_empty() { "/".to_string() } else { format!("/{folder_path}/") }; // allow:served-path-url-construct
    emit_marker(&path_with_slash, from_md_path, &params)
}

#[cfg(test)]
#[path = "folder_embed_tests.rs"]
pub(crate) mod tests;
