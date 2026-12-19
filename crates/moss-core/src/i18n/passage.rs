//! The language of one passage: which paragraphs and list items are written in
//! another script than their page, and the attributes that say so.
//!
//! The attributes go only on elements that hold text and no other block, so a
//! marked element never hands its language down to another passage. The one
//! language that reaches a passage from outside is the page's, unless the
//! author set one on an element around it; inside that, nothing is marked.

use super::Language;
use crate::inert_regions::{tag_end, VOID_ELEMENTS};
use crate::media::{html_escape_attr, html_escape_text};
use std::cell::RefCell;

/// The language a text of one script is written in, or `None` when unsure.
/// moss-build supplies it: its language profiles are too large for moss-core.
pub type Detect = fn(&str) -> Option<Language>;

pub(crate) fn is_han(c: char) -> bool {
    // Unicode 17, Table 18-1. Leave the gaps between blocks out.
    matches!(c as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        | 0x20000..=0x2A6DF // Extension B
        | 0x2A700..=0x2EE5F // Extensions C through F, then I
        | 0x2F800..=0x2FA1F // Compatibility Ideographs Supplement
        | 0x30000..=0x3347F // Extensions G, H and J
    )
}

pub(crate) fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF)
}

/// A tenth of the Han and kana being kana means Japanese; fewer is Chinese
/// that happens to hold a の.
pub(crate) fn reads_as_japanese(han: usize, kana: usize) -> bool {
    kana > 0 && kana * 10 >= han + kana
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Han,
    Other,
}

/// `text` without its web and e-mail addresses, and whether it had one.
fn without_addresses(text: &str) -> (String, bool) {
    let (mut rest, mut kept, mut found) = (text, String::new(), false);
    while !rest.is_empty() {
        let in_run = rest.starts_with(|c: char| c.is_ascii_graphic());
        let end = rest.find(|c: char| c.is_ascii_graphic() != in_run).unwrap_or(rest.len());
        let (run, tail) = rest.split_at(end);
        if in_run && is_address(run) {
            found = true;
            kept.push(' ');
        } else {
            kept.push_str(run);
        }
        rest = tail;
    }
    (kept, found)
}

/// Whether a run of ASCII without spaces holds an address.
pub(crate) fn is_address(run: &str) -> bool {
    let word = run.trim_start_matches(|c: char| c.is_ascii_punctuation());
    let mail = || {
        let (name, host) = run.split_once('@')?;
        let (domain, zone) = host.split_once('.')?;
        Some(name.ends_with(|c: char| c.is_ascii_alphanumeric())
            && domain.ends_with(|c: char| c.is_ascii_alphanumeric())
            && zone.starts_with(|c: char| c.is_ascii_alphanumeric()))
    };
    run.contains("://") || word.starts_with("www.") || mail().unwrap_or(false)
}

#[derive(Debug, Default)]
struct Count {
    han: usize,
    kana: usize,
    words: usize,
}

impl Count {
    /// A Han or kana character counts as one word, and so does a run of any
    /// other letters, which an apostrophe, a hyphen or a digit doesn't end.
    fn of(text: &str) -> Self {
        let (mut count, mut in_word) = (Count::default(), false);
        for c in text.chars() {
            if is_han(c) || is_kana(c) {
                if is_han(c) { count.han += 1 } else { count.kana += 1 }
                in_word = false;
            } else if c.is_alphabetic() {
                count.words += usize::from(!in_word);
                in_word = true;
            } else if !(c.is_numeric() || matches!(c, '\'' | '’' | '-' | '‐' | '\u{ad}')) {
                in_word = false;
            }
        }
        count
    }

    fn script(&self) -> Option<Script> {
        match (self.han + self.kana).cmp(&self.words) {
            std::cmp::Ordering::Greater => Some(Script::Han),
            std::cmp::Ordering::Less => Some(Script::Other),
            std::cmp::Ordering::Equal => None,
        }
    }
}

/// An element the author gave a `lang`, and how many of its name are open in it.
#[derive(Debug, Clone)]
struct ByHand {
    name: String,
    depth: usize,
}

/// Marks the passages of one page render. Made where the page's hooks are made
/// and lent to every hook that renders a part of the page.
#[derive(Debug)]
pub struct PassageMarks {
    /// `None` when the page's own language shares Han with Chinese.
    page: Option<Script>,
    page_tag: String,
    detect: Detect,
    by_hand: RefCell<Option<ByHand>>,
}

#[derive(Default)]
pub(crate) struct Passage<'a> {
    pub(crate) attrs: String,
    pub(crate) preserve_han: Option<&'a PassageMarks>,
}

impl PassageMarks {
    /// `page_tag` is what the page's `<html lang>` says.
    pub fn new(page_tag: &str, detect: Detect) -> Self {
        let page = match page_tag.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase().as_str() {
            "zh" => Some(Script::Han),
            "ja" | "ko" => None,
            _ => Some(Script::Other),
        };
        Self { page, page_tag: page_tag.to_owned(), detect, by_hand: RefCell::new(None) }
    }

    pub(crate) fn classify(&self, text: &str) -> Passage<'_> {
        let Some(page) = self.page.filter(|_| self.by_hand.borrow().is_none()) else { return Passage::default() };
        let (words, address) = without_addresses(text);
        let count = Count::of(&words);
        let (attrs, preserve_han) = match (page, count.script()) {
            (Script::Han, Some(Script::Other)) => {
                // A quoted Chinese title would pull the detector towards Chinese.
                let latin: String = words.chars().filter(|&c| !is_han(c) && !is_kana(c)).collect();
                let tag = (self.detect)(&latin).filter(|l| !l.is_cjk()).map_or("", |l| l.as_bcp47_attr());
                (format!(r#" lang="{tag}""#), Some(self))
            }
            (Script::Han, _) if address => (" data-address".to_string(), None),
            (Script::Other, Some(Script::Han)) if reads_as_japanese(count.han, count.kana) => (r#" lang="ja""#.to_string(), None),
            (Script::Other, Some(Script::Han)) => ((self.detect)(&words)
                .filter(Language::is_cjk)
                .map_or_else(String::new, |l| format!(r#" lang="{}""#, l.as_bcp47_attr())), None),
            _ => return Passage::default(),
        };
        Passage { attrs, preserve_han }
    }

    /// Restore the language Han text had before the passage was marked.
    /// Use the declared tag even when it is just `zh`, without guessing a script.
    fn han_tag(&self) -> Option<&str> {
        self.by_hand.borrow().is_none().then_some(&self.page_tag)
    }

    /// Follow raw HTML the author wrote, which can open an element with a
    /// `lang` in one block and close it in a later one.
    pub fn raw_html(&self, html: &str) {
        let mut by_hand = self.by_hand.borrow_mut();
        let mut rest = html;
        while let Some(at) = rest.find('<') {
            rest = rest.split_at(at).1;
            if let Some(comment) = rest.strip_prefix("<!--") {
                let Some((_, after)) = comment.split_once("-->") else { return };
                rest = after;
                continue;
            }
            let Some(end) = tag_end(rest) else { return };
            let (tag, after) = rest.split_at(end);
            rest = after;
            let tag = tag.trim_start_matches('<').trim_end_matches('>');
            let (closes, tag) = tag.strip_prefix('/').map_or((false, tag), |t| (true, t));
            let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect::<String>().to_ascii_lowercase();
            if name.is_empty() || VOID_ELEMENTS.contains(&name.as_str()) {
                continue;
            }
            match by_hand.as_mut() {
                Some(open) if open.name == name && closes => {
                    open.depth -= 1;
                    if open.depth == 0 {
                        *by_hand = None;
                    }
                }
                Some(open) if open.name == name => open.depth += 1,
                None if !closes && has_lang(tag) => *by_hand = Some(ByHand { name, depth: 1 }),
                _ => {}
            }
        }
    }

    /// The blocks of one container: what they open ends with them.
    #[must_use]
    pub fn inside(&self) -> Scope<'_> {
        Scope { marks: self, outer: self.by_hand.borrow().clone() }
    }

    /// Blocks written away from where they stand in the source, such as
    /// footnotes, which start from the page's language.
    #[must_use]
    pub fn apart(&self) -> Scope<'_> {
        Scope { marks: self, outer: self.by_hand.take() }
    }

    /// Blocks inside an element whose `lang` moss itself wrote.
    #[must_use]
    pub fn under_lang(&self) -> Scope<'_> {
        let outer = self.by_hand.replace(Some(ByHand { name: String::new(), depth: 1 }));
        Scope { marks: self, outer }
    }
}

fn han_run_char(c: char) -> bool {
    // Keep book-title marks and variation selectors with their Han text.
    is_han(c) || matches!(c as u32,
        0x3001..=0x303F | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF
        | 0xFF01 | 0xFF0C | 0xFF1A | 0xFF1B | 0xFF1F)
}

pub(crate) fn render_text(out: &mut String, mut text: &str, preserve_han: Option<&PassageMarks>) {
    if let Some(tag) = preserve_han.and_then(PassageMarks::han_tag).filter(|_| text.chars().any(is_han)) {
        let tag = html_escape_attr(tag);
        while let Some(start) = text.find(han_run_char) {
            let (plain, tail) = text.split_at(start);
            let end = tail.find(|c: char| !han_run_char(c)).unwrap_or(tail.len());
            let (run, rest) = tail.split_at(end);
            out.push_str(&html_escape_text(plain));
            if run.chars().any(is_han) {
                out.push_str(r#"<span lang=""#);
                out.push_str(&tag);
                out.push_str(r#"">"#);
                out.push_str(&html_escape_text(run));
                out.push_str("</span>");
            } else {
                out.push_str(&html_escape_text(run));
            }
            text = rest;
        }
    }
    out.push_str(&html_escape_text(text));
}

/// Puts the language in force back when it is dropped.
pub struct Scope<'a> {
    marks: &'a PassageMarks,
    outer: Option<ByHand>,
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        self.marks.by_hand.replace(self.outer.take());
    }
}

/// Whether a tag carries a `lang` attribute of its own.
fn has_lang(tag: &str) -> bool {
    let (mut quote, mut bare) = (None, String::new());
    for c in tag.chars() {
        match quote {
            Some(q) if q == c => {
                quote = None;
                bare.push(' ');
            }
            Some(_) => {}
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None => bare.push(c),
        }
    }
    bare.split_whitespace().skip(1).any(|word| word.split('=').next().is_some_and(|name| name.eq_ignore_ascii_case("lang")))
}

#[cfg(test)]
#[path = "passage_tests.rs"]
mod tests;
