//! The role a name holds in a term field: the heading a term page gives each
//! field's section, and the role a listing card shows beside a credited name.

use super::TermKind;
use crate::build::media::cover::html_escape;
use crate::build::types::ParsedDocument;

/// The `<h2>` above one field's group on a term page — "Editor" over the
/// pages that named this person through `editor:`. The class is in
/// moss-core's component table; the copy is the field's declared label, else
/// `term_role_<field>` in `i18n::strings`.
pub fn term_role_heading(lang: crate::i18n::Language, role: &moss_core::terms::lines::TermRole) -> String {
    format!("<h2 class=\"moss-term-role\">{}</h2>", html_escape(&role.label(lang)))
}

pub use moss_core::terms::lines::term_role_label;

/// Set [`ParsedDocument::card_extras`] on every page to its card credits, from the
/// kinds that declare `cards = true`; a site with no such kind sets `None` everywhere.
pub fn set_card_credits(documents: &mut [ParsedDocument], kinds: &[TermKind]) {
    for doc in documents.iter_mut() {
        doc.card_extras = moss_core::terms::cards::card_credits(&*doc, kinds);
    }
}
