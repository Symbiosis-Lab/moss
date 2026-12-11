//! Display text for a declared field's typed value, in a page's language.
//!
//! The frontmatter holds the fact; this module decides how it reads for a
//! language and precision, so an author never writes a format. Pure: no I/O.

use crate::i18n::dates::{format_display_date, month_name};
use crate::i18n::{t, Language};
use crate::date::{EdtfDate, Precision, Qualifier};
use super::{DecimalMark, FieldDecl, LinkTarget, PageLink, TypedValue};

/// The decimal mark a language writes numbers with. Parsing a count and
/// displaying one both read it from here, so a page's numbers round-trip.
pub fn decimal_mark(lang: Language) -> DecimalMark {
    match lang {
        Language::De => DecimalMark::Comma,
        Language::En | Language::ZhHans | Language::ZhHant => DecimalMark::Point,
    }
}

/// Adds the qualifier's prefix (approximate) and suffix (uncertain).
fn qualified(body: String, q: Option<Qualifier>, lang: Language) -> String {
    let approximate = matches!(q, Some(Qualifier::Approximate | Qualifier::Both));
    let uncertain = matches!(q, Some(Qualifier::Uncertain | Qualifier::Both));
    let mut out = if approximate { format!("{}{body}", t(lang, "field_approximate")) } else { body };
    if uncertain {
        out.push('?');
    }
    out
}

pub fn date_text(d: &EdtfDate, lang: Language, typesetting: Option<&str>) -> String {
    qualified(format_display_date(&d.value(), lang, typesetting), d.qualifier, lang)
}

pub fn period_text(
    start: &EdtfDate,
    end: Option<&EdtfDate>,
    open: bool,
    lang: Language,
    typesetting: Option<&str>,
) -> String {
    if open {
        let from = date_text(start, lang, typesetting);
        return t(lang, "field_open_from").replace("{start}", &from);
    }
    // A one-point period is the date itself, not a range with no end.
    let Some(end) = end else {
        return date_text(start, lang, typesetting);
    };
    let plain = start.qualifier.is_none() && end.qualifier.is_none();
    let (s, e) = (start.date, end.date);
    let same_month = s.year == e.year && s.month == e.month;

    if start.precision() == Precision::Year && end.precision() == Precision::Year {
        if plain && s.year == e.year {
            return date_text(start, lang, typesetting);
        }
        return format!("{}–{}", date_text(start, lang, typesetting), date_text(end, lang, typesetting));
    }
    if start.precision() == Precision::Day && end.precision() == Precision::Day && same_month {
        let (Some(month), Some(sd), Some(ed)) = (s.month, s.day, e.day) else {
            return join_spaced(start, end, lang, typesetting);
        };
        if lang == Language::ZhHans || lang == Language::ZhHant {
            return format!("{}–{}", date_text(start, lang, typesetting), date_text(end, lang, typesetting));
        }
        if plain && sd == ed {
            return date_text(start, lang, typesetting);
        }
        if plain {
            let name = month_name(month, lang);
            return match lang {
                Language::De => format!("{sd}.–{ed}. {name} {}", s.year),
                _ => format!("{name} {sd}–{ed}, {}", s.year),
            };
        }
    }
    join_spaced(start, end, lang, typesetting)
}

fn join_spaced(start: &EdtfDate, end: &EdtfDate, lang: Language, typesetting: Option<&str>) -> String {
    format!("{} – {}", date_text(start, lang, typesetting), date_text(end, lang, typesetting))
}

/// The number as displayed, and the noun unchanged. Digits are grouped by
/// the language's convention and decimals use its separator.
pub fn count_text(number: f64, noun: Option<&str>, lang: Language) -> (String, Option<String>) {
    let (group, decimal) = match decimal_mark(lang) {
        DecimalMark::Comma => ('.', ','),
        DecimalMark::Point => (',', '.'),
    };
    let plain = format!("{number}");
    let (int_part, frac) = match plain.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (plain.as_str(), None),
    };
    let (sign, digits) = match int_part.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", int_part),
    };
    let mut text = format!("{sign}{}", group_digits(digits, group));
    if let Some(frac) = frac {
        text.push(decimal);
        text.push_str(frac);
    }
    (text, noun.map(str::to_string))
}

fn group_digits(digits: &str, sep: char) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

pub fn number_text(n: &serde_json::Number, lang: Language) -> String {
    match n.as_f64() {
        Some(x) => count_text(x, None, lang).0,
        None => n.to_string(),
    }
}

/// The EDTF value a `<time datetime>` carries: a date at its own precision, a
/// period as `start/end`, an open one as `start/..`. `None` for every other kind.
pub fn datetime_attr(v: &TypedValue) -> Option<String> {
    match v {
        TypedValue::Date(d) => Some(d.value()),
        TypedValue::Period { start, end, open, .. } => Some(match (end, open) {
            (_, true) => format!("{}/..", start.value()),
            (Some(end), false) => format!("{}/{}", start.value(), end.value()),
            (None, false) => start.value(),
        }),
        _ => None,
    }
}

pub fn value_text(v: &TypedValue, lang: Language, typesetting: Option<&str>) -> String {
    match v {
        TypedValue::Text(s) | TypedValue::Url(s) => s.clone(),
        TypedValue::Choice { label, .. } => label.clone(),
        TypedValue::Number(n) => number_text(n, lang),
        TypedValue::Date(d) => date_text(d, lang, typesetting),
        TypedValue::Period { start, end, open, .. } => period_text(start, end.as_ref(), *open, lang, typesetting),
        TypedValue::Count { number: Some(n), noun, .. } => {
            let number = number_text(n, lang);
            match noun {
                Some(noun) => format!("{number} {noun}"),
                None => number,
            }
        }
        TypedValue::Count { number: None, text, .. } => text.clone(),
        TypedValue::Page(p) => p.target.as_str().to_string(),
        TypedValue::Pages(pages) => {
            pages.iter().map(|p| p.target.as_str()).collect::<Vec<_>>().join(", ")
        }
    }
}

/// A page link's text: its alias, else the last segment of a page's name, or an
/// outside address's host and path.
pub fn link_name(link: &PageLink) -> &str {
    if let Some(alias) = link.alias.as_deref() {
        return alias;
    }
    match &link.target {
        LinkTarget::Page(name) => name.rsplit('/').next().unwrap_or(name),
        LinkTarget::Outside(url) => {
            let rest = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
            let rest = rest.strip_prefix("www.").unwrap_or(rest);
            rest.split(['?', '#']).next().unwrap_or(rest).trim_end_matches('/')
        }
    }
}

/// A text value as inline markup: `*x*`, `_x_`, `**x**` and `` `x` `` become emphasis and code, a link keeps its words and drops its target, the rest is escaped.
/// The one place a text field's markdown is read, for a card and a placed field alike.
/// The built-in `title` part of a group stays plain: it is the page's label, not an author's markup.
pub fn text_html(decl: &FieldDecl, v: &TypedValue, lang: Language, typesetting: Option<&str>) -> Option<String> {
    (matches!(v, TypedValue::Text(_)) && decl.name != "title").then(|| crate::page::excerpt::render_description_html_in_link(&value_text(v, lang, typesetting)))
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
