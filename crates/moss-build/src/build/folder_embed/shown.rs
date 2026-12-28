//! What a page's listings show, for its markdown copy: the selection
//! [`super::render_one`] draws, as pages instead of markup.

use super::*;

/// The body of the folder-list marker that `html` is.
pub(crate) fn marker_body(html: &str) -> Option<&str> {
    html.trim().strip_prefix(MARKER_FOLDER_LIST)?.split_once(MARKER_END).map(|(body, _)| body)
}

/// What a page's markdown copy says where the page draws a listing.
pub(crate) enum PagesShown<'a> {
    /// The pages, with the address and words of the More link under them.
    Pages(Vec<&'a ParsedDocument>, Option<(String, String)>),
    /// A count, which the page prints as a number.
    Count(usize),
    /// The spot where the page draws its own listing.
    Own,
    /// A map or an app: only the HTML page shows it.
    Elsewhere,
    Nothing,
}

/// What a listing's `style` draws in place of a list of pages: the one
/// dispatch [`select`] and [`super::render_one`] read.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Drawn {
    Levels,
    Map,
    Count,
    Bars,
    Pages,
}

impl Drawn {
    pub(super) fn of(parsed: &ParsedMarker<'_>) -> Self {
        match parsed.style.as_deref() {
            Some("levels") => Self::Levels,
            Some("map") => Self::Map,
            Some("count") => Self::Count,
            Some("bars") => Self::Bars,
            _ => Self::Pages,
        }
    }
}

/// The pages a listing resolved to.
pub(super) struct Chosen<'a> {
    pub folder_slug: String,
    pub target_doc: Option<&'a ParsedDocument>,
    pub is_flatten: bool,
    pub pages: Vec<&'a ParsedDocument>,
}

/// What a listing marker stands for: the one decision the HTML listing and
/// the markdown copy both read, so they cannot pick different pages.
pub(super) enum Selection<'a> {
    Iframe(String),
    /// A `style:levels` drawing, made from the pages' own data.
    Levels,
    /// A country map of a path that is not a folder, made from the pages' own data.
    CountryMap,
    /// The number of pages the listing keeps, before `limit` and `repeat:none`.
    Count(usize),
    /// Every kept page, before `limit` and `repeat:none`.
    Bars(Chosen<'a>),
    /// The spot where the page draws its own listing.
    Own,
    /// A place term's map, drawn from the pages it holds.
    Map(Chosen<'a>),
    /// What is left once `repeat:none` has dropped what `drawn` says is shown above.
    Pages(Chosen<'a>),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn select<'a>(
    parsed: &ParsedMarker<'_>,
    from: &str,
    own_spot_open: bool,
    all_docs: &'a [ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
    drawn: &dyn Fn(&str) -> bool,
    now: chrono::NaiveDateTime,
) -> Result<Selection<'a>, String> {
    let drawn_as = Drawn::of(parsed);
    if drawn_as == Drawn::Levels {
        return Ok(Selection::Levels);
    }
    if drawn_as == Drawn::Map && !parsed.path.ends_with('/') {
        return Ok(Selection::CountryMap);
    }
    let mut chosen = match list_pages(parsed, from, all_docs, project, dir_overrides, now)? {
        Listed::Iframe(html) => return Ok(Selection::Iframe(html)),
        Listed::Pages(chosen) => chosen,
    };
    match drawn_as {
        Drawn::Count => return Ok(Selection::Count(chosen.pages.len())),
        Drawn::Bars => return Ok(Selection::Bars(chosen)),
        _ => {}
    }
    if parsed.skip_repeats {
        chosen.pages.retain(|d| !drawn(&d.url_path));
    }
    if own_spot_open && is_own_listing_spot(parsed, chosen.target_doc, from, all_docs, place_maps) {
        return Ok(Selection::Own);
    }
    let draws_map = drawn_as == Drawn::Map && place_maps.is_some_and(|maps| maps.is_place_key(&chosen.folder_slug) || parsed.path.trim_matches('/') == maps.namespace());
    Ok(if draws_map { Selection::Map(chosen) } else { Selection::Pages(chosen) })
}

/// The pages the listing of `marker` shows, in order, for the markdown copy.
/// `drawn` holds what the listings above it showed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pages_shown<'a>(
    marker: &str,
    from_md_path: &str,
    own_spot_open: bool,
    all_docs: &'a [ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
    drawn: &mut std::collections::BTreeSet<String>,
    now: chrono::NaiveDateTime,
    site_lang: crate::i18n::Language,
) -> PagesShown<'a> {
    let Some(parsed) = parse_marker_body(marker) else { return PagesShown::Nothing };
    let from = if parsed.from.is_empty() { from_md_path } else { parsed.from };
    let selected = select(&parsed, from, own_spot_open, all_docs, project, dir_overrides, place_maps, &|url| drawn.contains(url), now);
    match selected {
        Err(_) => PagesShown::Nothing,
        Ok(Selection::Iframe(_) | Selection::Levels | Selection::CountryMap | Selection::Bars(_) | Selection::Map(_)) => PagesShown::Elsewhere,
        Ok(Selection::Count(count)) => PagesShown::Count(count),
        Ok(Selection::Own) => PagesShown::Own,
        Ok(Selection::Pages(chosen)) if chosen.pages.is_empty() => PagesShown::Nothing,
        Ok(Selection::Pages(chosen)) => {
            let ordered = order_listed(&parsed, &chosen.pages, chosen.target_doc, &chosen.folder_slug, chosen.is_flatten, now);
            drawn.extend(ordered.limited.iter().map(|d| d.url_path.clone()));
            let more = ordered.truncated.then(|| more_link(&parsed, from, &chosen.folder_slug, chosen.target_doc.is_some(), all_docs, site_lang));
            let resolver = crate::build::assets::paths::PathResolver::new().with_dir_overrides(dir_overrides.clone());
            // A target no page answers is reported where the page is drawn.
            let more = more.and_then(Result::ok).flatten()
                .map(|(address, label)| (moss_core::page::listing::more_href(&address, |url| resolver.resolve_url(url)), label));
            PagesShown::Pages(ordered.limited, more)
        }
    }
}

/// The folder address and words of the More link under a listing of
/// `folder_slug` that was cut short, or `None` when it has none. `Err` holds a
/// `more:` target no page answers.
///
/// An explicit target (`children_more:` or the embed's `more:`) is linked even
/// on the folder's own home, and `more:none` draws nothing. Otherwise the link
/// goes to the folder's page: not from that page itself, nor to a claimed term,
/// which has no page to land on.
pub(super) fn more_link(
    parsed: &ParsedMarker<'_>,
    from: &str,
    folder_slug: &str,
    has_folder_page: bool,
    all_docs: &[ParsedDocument],
    site_lang: crate::i18n::Language,
) -> Result<Option<(String, String)>, String> {
    if let Some(more_ref) = parsed.more.as_deref() {
        if more_ref == "none" {
            return Ok(None);
        }
        let target = moss_core::page::listing::more_target(more_ref, from, all_docs).ok_or_else(|| more_ref.to_string())?;
        return Ok(Some(moss_core::page::listing::more_link_to(target)));
    }
    // A page not among the documents is judged by its source directory.
    let on_own_home = match all_docs.iter().find(|d| d.source_path.as_deref() == Some(from)) {
        Some(host) => host.url_path == folder_home(folder_slug),
        None => {
            let note_dir = std::path::Path::new(from).parent().and_then(|p| p.to_str()).unwrap_or("");
            is_index_source(from, all_docs) && moss_core::slug::slugify_path_segments(note_dir) == folder_slug
        }
    };
    Ok((!on_own_home && has_folder_page).then(|| (folder_slug.to_string(), crate::i18n::t(site_lang, "more_link").to_string())))
}

/// The source path a page's own listing is drawn from. A `children_source`
/// host needs its real one, so the listing's self-exclusion can match it.
pub(crate) fn own_listing_from(doc: &ParsedDocument, folder_path: &str, is_folder_index: bool) -> String {
    let index = || if folder_path.is_empty() { "index.md".to_string() } else { format!("{folder_path}/index.md") };
    if doc.term_listing.is_some() || is_folder_index { index() } else { doc.source_path.clone().unwrap_or_else(index) }
}

/// The marker body of the listing `doc` ends in, with the path it is drawn from.
pub(crate) fn own_listing_marker(
    doc: &ParsedDocument,
    all_docs: &[ParsedDocument],
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
) -> Option<(String, String)> {
    let is_explorer_root = place_maps.is_some_and(|maps| maps.is_explorer_root_for_doc(doc));
    if !crate::build::render::incremental::listing::draws_own_listing(doc, is_explorer_root) {
        return None;
    }
    let (folder_path, names_scoped_home) = moss_core::page::listing::own_listing_target(doc, all_docs)?;
    let from = own_listing_from(doc, &folder_path, doc.kind == PageKind::Folder);
    let marker = synthesize_children_marker_for(doc, &folder_path, &from, names_scoped_home);
    marker_body(&marker).map(|body| (from, body.to_string()))
}
