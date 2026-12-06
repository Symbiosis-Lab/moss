//! The listing on a folder page no file claims: the generated half of what
//! `render_one` draws for an authored page.

use super::{generate_children, resolve_children_config, ListingCounts, ListingRowOptions};
use crate::build::media::dimensions::MediaDimensionLookup;
use crate::build::types::ParsedDocument;
use crate::types::content::ProjectStructure;

/// A term's members stand under the field each was named through, as on a page
/// that claims the term. Those headings are in `site_lang`, not the folder's
/// language, so a term's two pages say the same word.
#[allow(clippy::too_many_arguments)]
pub(crate) fn generated_folder_listing(
    folder_doc: &ParsedDocument,
    members: &[&ParsedDocument],
    all_docs: &[&ParsedDocument],
    project: &ProjectStructure,
    dir_overrides: &std::collections::HashMap<String, String>,
    typesetting: Option<&str>,
    media_lookup: &MediaDimensionLookup,
    site_lang: crate::i18n::Language,
    counts: &ListingCounts,
    now: chrono::NaiveDateTime,
) -> String {
    let (style, group) = resolve_children_config(members, None, None);
    let folder = folder_doc.url_path.trim_end_matches("index.html").trim_end_matches('/');
    let inferred = moss_core::sort::resolve_listing_sort(folder, None, members);
    let sort = folder_doc.direct_children_sort.as_ref().filter(|s| s.explicit_order.is_some())
        .or_else(|| inferred.has_pins().then_some(&inferred));
    // An uncurated generated index has always been an archive. Keep its
    // date sort and automatic headings even if only a few pages are dated.
    let group = if let Some(plan) = sort.filter(|s| s.has_pins()) {
        moss_core::page::listing::effective_group(&group, plan)
    } else {
        group.value
    };
    let lang_tag = moss_core::page::site_page::SitePage::content_lang(folder_doc);
    let site_count = moss_core::frontmatter_union::ChildrenCount::in_lang(&counts.site, lang_tag);
    let count_read = std::cell::Cell::new(false);
    let rows = ListingRowOptions {
        count: site_count.as_ref(),
        count_read: Some(&count_read),
        listing_tag: Some(lang_tag),
        host_url_path: &folder_doc.url_path,
        folder: Some(crate::build::served_path::served_address(&folder_doc.url_path)),
        ..Default::default()
    };
    let sorted;
    let members = if let Some(sort) = sort {
        sorted = moss_core::sort::sort_by_resolved(members, sort);
        &sorted
    } else {
        members
    };
    let render_group = |docs: &[&ParsedDocument]| {
        generate_children(
            docs,
            all_docs,
            project,
            &style.value,
            &group,
            folder_doc.lang,
            false,
            dir_overrides,
            typesetting,
            Some(media_lookup),
            sort,
            &rows,
            now,
        )
    };
    let listing = crate::build::terms::render_term_sections(folder_doc.term_sections.as_deref(), members, site_lang, render_group)
        .unwrap_or_else(|| render_group(members));
    counts.note(&folder_doc.url_path, &count_read);
    listing
}
