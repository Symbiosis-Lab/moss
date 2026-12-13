//! What a page's listings show, for its markdown copy: the selection
//! [`super::render_one`] draws, as pages instead of markup.

use super::*;

/// The body of the folder-list marker that `html` is.
pub(crate) fn marker_body(html: &str) -> Option<&str> {
    html.trim().strip_prefix(MARKER_FOLDER_LIST)?.split_once(MARKER_END).map(|(body, _)| body)
}

/// What a page's markdown copy says where the page draws a listing.
pub(crate) enum PagesShown<'a> {
    Pages(Vec<&'a ParsedDocument>),
    /// A count, which the page prints as a number.
    Count(usize),
    /// The spot where the page draws its own listing.
    Own,
    /// A map or an app: only the HTML page shows it.
    Elsewhere,
    Nothing,
}

/// What a listing's `style` draws in place of a list of pages: the one
/// dispatch [`super::render_one`] and [`pages_shown`] both read.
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

/// The pages the listing of `marker` shows, in order: the selection
/// [`super::render_one`] draws. `drawn` holds what the listings above it showed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pages_shown<'a>(
    marker: &str,
    from_md_path: &str,
    own_listing_open: bool,
    all_docs: &'a [ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    place_maps: Option<&crate::build::place_map::PlaceMapRenderContext>,
    drawn: &mut std::collections::BTreeSet<String>,
    now: chrono::NaiveDateTime,
) -> PagesShown<'a> {
    let Some(parsed) = parse_marker_body(marker) else { return PagesShown::Nothing };
    let drawn_as = Drawn::of(&parsed);
    if matches!(drawn_as, Drawn::Levels | Drawn::Map) {
        return PagesShown::Elsewhere;
    }
    let from = if parsed.from.is_empty() { from_md_path } else { parsed.from };
    let (folder_slug, target_doc, is_flatten, mut pages) = match list_pages(&parsed, from, all_docs, project, dir_overrides, now) {
        Ok(Listed::Pages { folder_slug, target_doc, is_flatten, pages }) => (folder_slug, target_doc, is_flatten, pages),
        Ok(Listed::Iframe(_)) => return PagesShown::Elsewhere,
        Err(_) => return PagesShown::Nothing,
    };
    match drawn_as {
        Drawn::Count => return PagesShown::Count(pages.len()),
        Drawn::Bars => return PagesShown::Elsewhere,
        _ => {}
    }
    if parsed.skip_repeats {
        pages.retain(|d| !drawn.contains(&d.url_path));
    }
    if own_listing_open && is_own_listing_spot(&parsed, target_doc, from, all_docs, place_maps) {
        return PagesShown::Own;
    }
    if pages.is_empty() {
        return PagesShown::Nothing;
    }
    let shown = order_listed(&parsed, &pages, target_doc, &folder_slug, is_flatten, now).limited;
    drawn.extend(shown.iter().map(|d| d.url_path.clone()));
    PagesShown::Pages(shown)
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
