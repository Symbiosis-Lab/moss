//! `color:` as the accent of a section, set on every document
//! (`ParsedDocument::section`); resolved in `moss_core::page::card::section_accents`.

use crate::build::types::ParsedDocument;

/// Resolve `ParsedDocument::section` for every document. An invalid value is
/// reported once, against the page that wrote it, and ignored.
pub(crate) fn apply_section_colors(docs: &mut [ParsedDocument]) {
    let colors: Vec<Option<&str>> = docs.iter().map(|doc| doc.color.as_deref()).collect();
    let (accents, invalid) = moss_core::page::card::section_accents(docs, &colors);
    for index in invalid {
        let doc = &docs[index];
        let page = doc.source_path.as_deref().unwrap_or(doc.url_path.as_str());
        log::warn!("[{page}] `color: {}` is not a hex colour (#rgb or #rrggbb), so it is ignored", doc.color.as_deref().unwrap_or_default().trim());
    }
    for (doc, accent) in docs.iter_mut().zip(accents) {
        doc.section = accent;
    }
}
