//! Headings a page draws with font size alone: a title that is a styled `div`,
//! a question that is a styled link. A page with no `h1`..`h6` in its content
//! would import them as paragraphs.
//!
//! [`HeadingScale::of_page`] reads only the page's own `<style>` blocks and
//! `style=` attributes, so it answers for a page that carries its stylesheet
//! inline (a static-site generator's global sheet) and gives `None` for one
//! with any screen `<link rel=stylesheet>`: that sheet is not here to read, and
//! the page is left as it is. Sizes are read at a narrow and a wide viewport;
//! only px `min-width`/`max-width` queries are understood. A block is read as
//! a heading only when both widths agree on its level.

use std::collections::HashMap;
use std::fmt;

use scraper::{ElementRef, Html, Node};
use url::Url;

use super::facts::sel;
use super::style::{collect, length_px, Cascade, Computed, Gate, Rule, Sheet};
use crate::vault::import::widgets::is_chrome_el;

/// The viewports a size is read at: a phone and a desktop.
const WIDTHS: [f32; 2] = [390.0, 1280.0];

/// The browser's heading sizes in px, h1 first.
const DEFAULT_PX: [f32; 6] = [32.0, 24.0, 18.72, 16.0, 13.28, 10.72];

/// A block is a heading only when its size is this many times the reading size.
const MIN_RATIO: f32 = 1.25;

/// The longest text, in characters, of a block read as a heading.
const MAX_CHARS: usize = 120;

/// Elements whose content is never a page's own heading, besides page chrome
/// (`nav`, `header` and `footer` among it).
const EXCLUDED_ANCESTORS: [&str; 3] = ["button", "blockquote", "figure"];

/// Elements that sit in a line of text, so a block of only these is one line.
const INLINE: [&str; 24] = [
    "a", "abbr", "b", "bdi", "bdo", "br", "cite", "code", "data", "dfn", "em", "i", "kbd", "mark", "q", "s", "samp", "small", "span", "strong", "sub", "sup", "time", "u",
];

/// Elements whose text is not the page's content.
const NO_CONTENT: [&str; 7] = ["head", "script", "style", "noscript", "template", "svg", "title"];

struct AtWidth {
    width: f32,
    /// The size of h1 to h6.
    levels: [f32; 6],
    /// The font size holding the most characters of the page's content text.
    reading: f32,
}

pub(crate) struct HeadingScale {
    rules: Vec<Rule>,
    at: [AtWidth; 2],
}

/// What a block's size says it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SizeRead {
    /// A heading of this level (1 to 6) at both widths.
    Heading(u8),
    /// A heading at one width or at two levels: not promoted.
    Mixed,
}

/// A block read as a heading by its size, for the import report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizedHeading {
    pub text: String,
    /// `None` when the widths disagreed and the block stayed a paragraph.
    pub level: Option<u8>,
}

/// How a [`SizedHeading`] that stayed a paragraph begins when written out.
const LEFT_AS_TEXT: &str = "left as text, its size differs by width";

/// How many of the written-out blocks of a page were made headings.
pub(crate) fn written_as_headings(shown: &[String]) -> usize {
    shown.iter().filter(|s| !s.starts_with(LEFT_AS_TEXT)).count()
}

impl fmt::Display for SizedHeading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.level {
            Some(level) => write!(f, "h{level}: {}", self.text),
            None => write!(f, "{LEFT_AS_TEXT}: {}", self.text),
        }
    }
}

fn declares_size(rule: &Rule) -> bool {
    rule.declarations.iter().any(|(p, _)| p == "font-size" || p == "font")
}

impl HeadingScale {
    /// The scale of a page that states font sizes in its own styles; `None`
    /// when its content already has a heading (nothing to read, nothing
    /// measured), when it states no size, or when a stylesheet outside the
    /// page may.
    pub(crate) fn of_page(doc: &Html) -> Option<Self> {
        if has_content_heading(doc) {
            return None;
        }
        if doc.select(&sel("link[rel~=stylesheet]")).any(|l| l.value().attr("media").is_none_or(|m| !m.trim().eq_ignore_ascii_case("print"))) {
            return None;
        }
        let base = Url::parse("about:blank").expect("static url");
        let mut sheets = Vec::new();
        for style in doc.select(&sel("style")) {
            match style.value().attr("media").map(|m| m.trim().to_ascii_lowercase()).as_deref() {
                None | Some("" | "all" | "screen") => sheets.push(Sheet { css: style.text().collect(), base: base.clone() }),
                Some("print") => {}
                Some(_) => return None,
            }
        }
        let rules = collect(sheets.iter()).0;
        if !rules.iter().any(declares_size) && doc.select(&sel("[style*=font]")).next().is_none() {
            return None;
        }
        let at = [WIDTHS[0], WIDTHS[1]].map(|width| {
            let cascade = Cascade { rules: &rules, dark: false, width: Some(width) };
            Some(AtWidth { width, levels: levels(&cascade), reading: reading_size(&doc, &cascade)? })
        });
        let [Some(narrow), Some(wide)] = at else { return None };
        Some(Self { rules, at: [narrow, wide] })
    }

    /// Whether `el`, a block of inline text, is drawn as a heading, `None` when
    /// it is not or when a rule the reader does not evaluate sizes it or an
    /// ancestor (its size is then unknown).
    pub(crate) fn level_of(&self, el: ElementRef) -> Option<SizeRead> {
        if self.rules.iter().any(|r| r.gate == Gate::Opaque && declares_size(r) && sizes_chain(r, el)) {
            return None;
        }
        let mut read = [None, None];
        for (slot, at) in read.iter_mut().zip(&self.at) {
            let cascade = Cascade { rules: &self.rules, dark: false, width: Some(at.width) };
            let px = cascade.style(el).font_px?;
            *slot = (px >= MIN_RATIO * at.reading).then(|| nearest(&at.levels, px));
        }
        match read {
            [None, None] => None,
            [Some(a), Some(b)] if a == b => Some(SizeRead::Heading(a)),
            _ => Some(SizeRead::Mixed),
        }
    }
}

/// Whether `rule` selects `el` or an ancestor of it.
fn sizes_chain(rule: &Rule, el: ElementRef) -> bool {
    el.ancestors().filter_map(ElementRef::wrap).chain([el]).any(|e| rule.selectors.iter().any(|s| s.matches(&e)))
}

/// The level, 1 to 6, whose size is nearest `px`.
fn nearest(levels: &[f32; 6], px: f32) -> u8 {
    let at = levels.iter().enumerate().min_by(|a, b| (a.1 - px).abs().total_cmp(&(b.1 - px).abs())).map_or(0, |(i, _)| i);
    u8::try_from(at + 1).expect("six levels")
}

/// Each level's size from a bare `hN` rule, the browser's size where none sets
/// one. A rule is matched against a lone `<hN>`, so a scoped one (`.post h1`,
/// `body h1`) does not count.
fn levels(cascade: &Cascade) -> [f32; 6] {
    let mut out = DEFAULT_PX;
    for (i, size) in out.iter_mut().enumerate() {
        let probe = Html::parse_fragment(&format!("<h{0}></h{0}>", i + 1));
        let Some(h) = probe.select(&sel(&format!("h{}", i + 1))).next() else { continue };
        if let Some(px) = cascade.declared(h).get("font-size").and_then(|v| length_px(v, Some(16.0), Some(16.0))) {
            *size = px;
        }
    }
    out
}

/// The size of the font holding the most characters of the page's content text.
fn reading_size(doc: &Html, cascade: &Cascade) -> Option<f32> {
    let mut sizes: HashMap<ego_tree::NodeId, Option<Computed>> = HashMap::new();
    let mut tally: Vec<(f32, usize)> = Vec::new();
    for node in doc.root_element().descendants() {
        let Node::Text(text) = node.value() else { continue };
        let chars = text.trim().chars().count();
        let Some(parent) = node.parent().and_then(ElementRef::wrap).filter(|_| chars > 0) else { continue };
        let computed = sizes.entry(parent.id()).or_insert_with(|| (!outside_content(parent)).then(|| cascade.style(parent)));
        let Some(px) = computed.as_ref().and_then(|c| c.font_px) else { continue };
        match tally.iter_mut().find(|(size, _)| *size == px) {
            Some((_, n)) => *n += chars,
            None => tally.push((px, chars)),
        }
    }
    tally.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.total_cmp(&a.0))).map(|(px, _)| px)
}

/// Whether `el` is page chrome, hidden, or not text at all.
fn outside_content(el: ElementRef) -> bool {
    el.ancestors().filter_map(ElementRef::wrap).chain([el]).any(|e| NO_CONTENT.contains(&e.value().name()) || is_chrome_el(e.value()))
}

/// Whether the content holds a heading of its own: one outside page chrome.
fn has_content_heading(doc: &Html) -> bool {
    doc.select(&sel("h1, h2, h3, h4, h5, h6")).any(|h| !outside_content(h))
}

/// The text of a block of inline elements, or `None` when it is not one.
fn inline_text(el: ElementRef) -> Option<String> {
    if !el.children().filter_map(ElementRef::wrap).all(|c| INLINE.contains(&c.value().name()) && inline_text(c).is_some()) {
        return None;
    }
    Some(el.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Whether a block of `text` reads as a heading rather than a lead, a stat or a paragraph.
fn heading_shaped(text: &str) -> bool {
    let closers = [')', ']', '*', '_', '"', '\'', '”', '’'];
    !text.is_empty()
        && text.chars().count() <= MAX_CHARS
        && !text.trim_end_matches(closers).ends_with(['.', '!', '。', '！', '…'])
        && !text.chars().all(|c| c.is_ascii_digit() || " ,.%+-$".contains(c))
}

/// Whether `el` is a block of its own: a line tag alone among its siblings, not
/// a word or phrase inside a line of text.
fn stands_alone(el: ElementRef) -> bool {
    if !INLINE.contains(&el.value().name()) {
        return true;
    }
    let Some(parent) = el.parent().and_then(ElementRef::wrap) else { return false };
    parent.value().name() != "p"
        && parent.children().all(|c| match c.value() {
            Node::Text(t) => t.trim().is_empty(),
            Node::Element(e) => c.id() == el.id() || !INLINE.contains(&e.name()),
            _ => true,
        })
}

/// `html` with each block of its content drawn as a heading by font size
/// rewritten to that heading, and each such block listed; `None` for the page
/// when nothing changed. The page is parsed once, and measured only when its
/// content has no heading of its own.
pub(crate) fn read_sized_headings(html: &str) -> (Option<String>, Vec<SizedHeading>) {
    if !html.contains("font") {
        return (None, Vec::new());
    }
    let doc = Html::parse_document(html);
    match HeadingScale::of_page(&doc) {
        Some(scale) => promote_sized_blocks(doc, &scale),
        None => (None, Vec::new()),
    }
}

/// `doc` with each block `scale` reads as a heading by its size rewritten to
/// that heading, and each such block listed. Only the first block promoted on
/// the page stays a first-level heading, as a page has one: a later one is
/// written as a second-level heading.
fn promote_sized_blocks(mut doc: Html, scale: &HeadingScale) -> (Option<String>, Vec<SizedHeading>) {
    let mut found = Vec::new();
    let mut chosen: Vec<ego_tree::NodeId> = Vec::new();
    let Some(body) = doc.select(&sel("body")).next() else { return (None, Vec::new()) };
    for el in body.descendants().filter_map(ElementRef::wrap) {
        if el.ancestors().any(|a| chosen.contains(&a.id())) || outside_content(el) || el.ancestors().filter_map(ElementRef::wrap).any(|a| EXCLUDED_ANCESTORS.contains(&a.value().name())) {
            continue;
        }
        if EXCLUDED_ANCESTORS.contains(&el.value().name()) || !stands_alone(el) {
            continue;
        }
        let Some(text) = inline_text(el).filter(|t| heading_shaped(t)) else { continue };
        // A link inside the block must be all of it.
        let linked: String = el.select(&sel("a[href]")).flat_map(|a| a.text()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
        if !linked.is_empty() && el.value().name() != "a" && linked != text {
            continue;
        }
        match scale.level_of(el) {
            Some(SizeRead::Heading(level)) => {
                chosen.push(el.id());
                found.push((el.id(), level, text));
            }
            Some(SizeRead::Mixed) => {
                chosen.push(el.id());
                found.push((el.id(), 0, text));
            }
            None => {}
        }
    }
    let mut written = 0;
    for (_, level, _) in found.iter_mut().filter(|(_, l, _)| *l > 0) {
        if *level == 1 && written > 0 {
            *level = 2;
        }
        written += 1;
    }
    let reports: Vec<SizedHeading> = found.iter().map(|(_, l, t)| SizedHeading { text: t.clone(), level: (*l > 0).then_some(*l) }).collect();
    let promoted: Vec<(ego_tree::NodeId, u8)> = found.iter().filter(|(_, l, _)| *l > 0).map(|(id, l, _)| (*id, *l)).collect();
    if promoted.is_empty() {
        return (None, reports);
    }
    // A text token stands in for each block while the tree is serialized, then
    // is swapped for its heading: element nodes cannot be built here, for
    // html5ever's name types are private to scraper.
    let markup: Vec<String> = promoted
        .iter()
        .map(|(id, level)| {
            let el = doc.tree.get(*id).and_then(ElementRef::wrap).expect("a found element");
            let inner = if el.value().name() == "a" { el.html() } else { el.inner_html() };
            format!("<h{level}>{inner}</h{level}>")
        })
        .collect();
    let token = |n: usize| format!("MOSSHEADINGTOKEN{n}END");
    for (n, (id, _)) in promoted.iter().enumerate() {
        let mut node = doc.tree.get_mut(*id).expect("a found node");
        node.insert_after(Node::Text(scraper::node::Text { text: token(n).into() }));
        node.detach();
    }
    let mut out = doc.html();
    for (n, m) in markup.iter().enumerate() {
        out = out.replace(&token(n), m);
    }
    (Some(out), reports)
}

#[cfg(test)]
#[path = "headings_tests.rs"]
mod tests;
