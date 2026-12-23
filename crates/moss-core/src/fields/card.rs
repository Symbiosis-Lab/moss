//! What a listing card draws of a page's declared fields: the spans after the
//! meta, the kicker in the title, and the url fields drawn as action links.
//! The build and the preview both read a card here, so they draw alike.

use std::collections::BTreeMap;

use super::text::{link_name, text_html, value_text};
use super::{CardSlot, FieldDecl, TypedValue};
use crate::i18n::Language;
use crate::media::html_escape;
use crate::page::card::{CardAction, CardActionKind, EVENT_SEP};

/// A page's declared fields as a card draws them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CardSlots {
    /// One `moss-card-field` span per `card = true` field the page has a value for, in declaration order.
    pub meta: Vec<String>,
    /// The span of the first `card = "kicker"` field the page has a value for.
    pub kicker: Option<String>,
    /// The url fields drawn beside the card ([`FieldDecl::card_action`]), each with the last day it shows on.
    pub actions: Vec<(CardAction, Option<String>)>,
}

/// The card slots of the page whose declared values are `declared`. `decls` is in declaration order, which is the drawing order.
/// Never a link (a text value keeps only inline emphasis): a card is already one link.
pub fn card_slots(decls: &[FieldDecl], declared: &BTreeMap<String, TypedValue>, lang: Language, typesetting: Option<&str>) -> CardSlots {
    let cards: Vec<&FieldDecl> = decls.iter().filter(|d| d.card.is_some()).collect();
    let span_of = |d: &&FieldDecl| {
        let v = declared.get(&d.name).filter(|v| d.card_action(v).is_none())?;
        let name = html_escape(&d.name);
        let text = text_html(d, v, lang, typesetting).unwrap_or_else(|| html_escape(&card_text(v, lang, typesetting)));
        // A choice's `data-value` is the slug of its key, as on a placed choice and a term credit; any other value is its own text without markup.
        let value = match v {
            TypedValue::Choice { value, .. } => html_escape(&crate::terms::term_slug(value)),
            _ => strip_tags(&text),
        };
        Some(format!(r#"<span class="moss-card-field" data-field="{name}" data-value="{value}">{text}</span>"#))
    };
    CardSlots {
        meta: cards.iter().filter(|d| d.card == Some(CardSlot::Meta)).filter_map(span_of).collect(),
        kicker: cards.iter().filter(|d| d.card == Some(CardSlot::Kicker)).find_map(span_of),
        actions: cards.iter().filter_map(|d| card_action(d, declared, lang)).collect(),
    }
}

/// A card's meta after `credits`, the term credits span it may already carry: one separator between every part.
pub fn meta_after_credits(credits: Option<String>, meta: Vec<String>) -> Option<String> {
    if meta.is_empty() {
        return credits;
    }
    let parts: Vec<String> = credits.into_iter().chain(meta).collect();
    Some(parts.join(EVENT_SEP))
}

/// A page's `card_action` field as its link, with the day its `until` field names.
fn card_action(d: &FieldDecl, values: &BTreeMap<String, TypedValue>, lang: Language) -> Option<(CardAction, Option<String>)> {
    let href = d.card_action(values.get(&d.name)?)?;
    let text = d.text_for(lang.as_bcp47_attr())?.to_string();
    let until = d.until.as_ref().and_then(|u| match values.get(u)? {
        TypedValue::Date(day) => Some(day.value().to_string()),
        _ => None,
    });
    Some((CardAction { href: href.trim().to_string(), kind: CardActionKind::Field(text) }, until))
}

/// A value as a card reads it: the page's own text, with a page link as its name.
fn card_text(v: &TypedValue, lang: Language, typesetting: Option<&str>) -> String {
    match v {
        TypedValue::Page(p) => link_name(p).to_string(),
        TypedValue::Pages(pages) => pages.iter().map(link_name).collect::<Vec<_>>().join(", "),
        other => value_text(other, lang, typesetting),
    }
}

/// Drops the tags from markup whose text is escaped, so every `<` is a tag's.
fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}
