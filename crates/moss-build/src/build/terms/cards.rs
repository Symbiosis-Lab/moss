//! The card a term draws in a listing, set on the document that draws it; the
//! card itself is worked out in `moss_core::terms::cards`.

use super::TermIndex;
use crate::build::types::ParsedDocument;

/// Sets `term_card` on the document that draws each term's card: the
/// pseudo-folder for an unclaimed term, the claiming page for a claimed one.
pub fn set_term_cards(documents: &mut [ParsedDocument], index: &TermIndex) {
    let assigned = moss_core::terms::cards::term_cards(
        documents,
        index,
        |doc| doc.listing_cover().map(str::to_string),
        |doc| doc.cover_opted_out,
    );
    for (i, card) in assigned {
        documents[i].term_card = Some(card);
    }
}

/// Runs `expand` with a page stood in for every unclaimed term, cards set, so a
/// listing expanded before the generated pages exist (a kind's root,
/// `![[/districts/|style:grid]]`) finds them. The stand-ins leave afterwards.
pub fn with_term_pages(
    documents: &mut Vec<ParsedDocument>,
    index: &TermIndex,
    term_page: impl Fn(&str) -> ParsedDocument,
    expand: impl FnOnce(&mut [ParsedDocument]),
) {
    let page_count = documents.len();
    documents.extend(index.unclaimed_keys().map(term_page));
    set_term_cards(documents, index);
    expand(documents);
    documents.truncate(page_count);
}
