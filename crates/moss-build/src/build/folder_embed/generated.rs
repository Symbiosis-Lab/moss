//! The listing on a folder page no file claims: the generated half of what
//! `render_one` draws for an authored page.

use super::{generate_children, ListingCounts, ListingRowOptions};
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
    date_style: moss_core::i18n::dates::DateStyle,
    media_lookup: &MediaDimensionLookup,
    site_lang: crate::i18n::Language,
    counts: &ListingCounts,
    kinds: &[moss_core::terms::kinds::TermKind],
    now: chrono::NaiveDateTime,
) -> String {
    let folder = folder_doc.url_path.trim_end_matches("index.html").trim_end_matches('/');
    let ask = moss_core::page::listing::OrderAsk { folder, archive: true, ..Default::default() };
    let ordered = moss_core::page::listing::order(members, Some(folder_doc), &ask, super::is_rich_child);
    let lang_tag = moss_core::page::site_page::SitePage::content_lang(folder_doc);
    let site_count = moss_core::frontmatter_union::ChildrenCount::in_lang(&counts.site, lang_tag);
    let count_read = std::cell::Cell::new(false);
    let rows = ListingRowOptions {
        kinds,
        count: site_count.as_ref(),
        count_read: Some(&count_read),
        listing_tag: Some(lang_tag),
        host_url_path: &folder_doc.url_path,
        folder: Some(crate::build::served_path::served_address(&folder_doc.url_path)),
        date_style,
        ..Default::default()
    };
    let members = &ordered.limited;
    let render_group = |docs: &[&ParsedDocument]| {
        generate_children(
            docs,
            all_docs,
            project,
            &ordered.style.value,
            &ordered.group,
            folder_doc.lang,
            ordered.pre_ordered,
            dir_overrides,
            typesetting,
            Some(media_lookup),
            Some(&ordered.resolved),
            &rows,
            now,
        )
    };
    let listing = crate::build::terms::render_term_sections(folder_doc.term_sections.as_deref(), members, site_lang, render_group)
        .unwrap_or_else(|| render_group(members));
    counts.note(&folder_doc.url_path, &count_read);
    listing
}
