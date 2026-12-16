//! What a listing reads from a build's documents to draw its cards: a row's
//! language, a card's subtitle and text, and [`BuildCards`], the build's
//! [`CardHost`](moss_core::page::card::CardHost). The rows themselves are
//! drawn in `moss_core::render::cards`.

use crate::build::assets::paths::PathResolver;
use crate::build::types::ParsedDocument;

pub use moss_core::page::card::{root_attrs, source_file_attr, ChildItemProps, RowLang, EVENT_SEP};
pub use moss_core::render::cards::row::ArticleListItemProps;
pub(crate) use moss_core::render::cards::link_or_box;

/// The page's `subtitle:` frontmatter, trimmed; `None` when absent or blank.
pub(crate) fn card_subtitle(doc: &ParsedDocument) -> Option<String> {
    moss_core::page::card::trimmed(doc.raw_frontmatter.get("subtitle").and_then(|v| v.as_str()))
}

/// The text every card of the page shows ([`moss_core::page::card::card_text`]).
pub(crate) fn card_text(doc: &ParsedDocument) -> Option<String> {
    moss_core::page::card::card_text(doc.description.as_deref(), doc.byline.first().map(String::as_str), || doc.opening.as_ref().map(|o| o.text.clone()))
}

/// The text the page's author wrote for it: `description:`, else the first
/// `byline:` row. A hero drawn from the page shows this, never the opening.
pub(crate) fn explicit_card_text(doc: &ParsedDocument) -> Option<String> {
    moss_core::page::card::card_text(doc.description.as_deref(), doc.byline.first().map(String::as_str), || None)
}

/// What a card reads from the build beyond the page's own facts: the path
/// resolver with the site's directory overrides, and the other passes' results
/// on the document (a term's card, places, credits, section, body pictures).
pub(crate) struct BuildCards<'a> {
    resolver: PathResolver,
    typesetting: Option<&'a str>,
    date_style: moss_core::i18n::dates::DateStyle,
    now: String,
}

impl<'a> BuildCards<'a> {
    pub(crate) fn new(dir_overrides: &std::collections::HashMap<String, String>, typesetting: Option<&'a str>, date_style: moss_core::i18n::dates::DateStyle, now: chrono::NaiveDateTime) -> Self {
        Self { resolver: PathResolver::new().with_dir_overrides(dir_overrides.clone()), typesetting, date_style, now: crate::build::folder_embed::upcoming::minute(now) }
    }
}

impl moss_core::page::card::CardHost<ParsedDocument> for BuildCards<'_> {
    fn resolve_url(&self, path: &str) -> String { self.resolver.resolve_url(path) }
    fn typesetting(&self) -> Option<&str> { self.typesetting }
    fn date_style(&self) -> moss_core::i18n::dates::DateStyle { self.date_style }
    fn now(&self) -> &str { &self.now }
    fn event_offset(&self, doc: &ParsedDocument, at: &str) -> Option<String> { doc.event.as_ref()?.offset_at(at) }
    fn term_card(&self, doc: &ParsedDocument) -> Option<moss_core::page::card::TermCardFacts> {
        doc.term_card.clone()
    }
    fn body_cover(&self, doc: &ParsedDocument) -> Option<String> { doc.card_cover.clone() }
    fn place_names(&self, doc: &ParsedDocument) -> Option<String> { doc.place_names.clone() }
    fn credits(&self, doc: &ParsedDocument) -> Option<String> { doc.card_extras.clone() }
    fn field_actions(&self, doc: &ParsedDocument) -> Vec<(moss_core::page::card::CardAction, Option<String>)> { doc.card_actions.clone() }
    fn title_kicker(&self, doc: &ParsedDocument) -> Option<String> { doc.card_kicker.clone() }
    fn section(&self, doc: &ParsedDocument) -> Option<crate::build::types::SectionAccent> { doc.section.clone() }
    fn pictures_after_cover(&self, doc: &ParsedDocument, n: usize) -> Vec<String> {
        moss_core::page::card_pictures::card_pictures_after_cover(doc.listing_cover(), doc.hero_image_url.as_deref(), &doc.body_cover_candidates, n)
    }
    fn listed_body(&self, doc: &ParsedDocument) -> Option<String> { (!doc.lists_folders).then(|| doc.html_content.clone()) }
}

#[cfg(test)]
#[path = "child_list_tests.rs"]
mod tests;
