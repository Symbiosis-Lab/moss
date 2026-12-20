//! Interactive widgets on an imported page: what a static site can keep of them.
//!
//! The generic extractor strips every `iframe`, `form`, `button`, `input`,
//! `object` and `embed` before scoring, so a video embed, a donation widget
//! or a contact form used to vanish without a trace. [`carry_widgets`] runs
//! first and classifies each one against [`ROWS`]:
//!
//! - `Embed` — a video host: the iframe becomes moss's remote-embed form
//!   (`![[url]]`), which the build renders as a player.
//! - `Carry` — a hosted page (donation, scheduling, forms, any other `https`
//!   iframe, listed or not): a frame of it where the iframe stood, with a link
//!   under the frame. The original page framed it, so the provider allowed
//!   that site; another site may be refused, and the link under the frame
//!   serves that reader.
//! - `Chrome` — chat bubbles, comment embeds, newsletter vendors: dropped
//!   silently, as the clutter strip always did. The exception is a recognised
//!   hosted signup in the page body (today Ghost's `signup-form` script in a
//!   code block): it is carried as a `:::buttons` link to its signup page.
//!
//! A `<form>` is classified by its inputs: one email input and no textarea
//! is a newsletter signup (chrome); anything else is a contact form, which is
//! replaced by its contact route (a `mailto:` found in the page, the page's
//! JSON-LD `email`, or a hosted form action). A widget with no static form
//! is dropped and counted, never marked in the page. Widgets under a chrome
//! ancestor ([`is_chrome_element`]) are skipped uncounted.

use ego_tree::{NodeId, NodeRef};
use scraper::node::{Element, Text};
use htmd::element_handler::Handlers;
use scraper::{ElementRef, Html, Node, Selector};
use std::borrow::Cow;
use url::Url;

use super::emit::image_line;
use moss_core::resolve::embed_renderer::Sizing;
use super::scrape::extractor::{is_chrome_element, looks_hidden, LAZY_SRC_ATTRS};
use super::scrape::metadata::schema_email;

/// What the pre-pass did with the widgets on one page.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct WidgetCount {
    /// What each widget carried across in a static form was, one entry per
    /// widget: `hosted page as a frame`, `contact form as the contact address`.
    pub carried_kinds: Vec<String>,
    /// What each widget with no static form was, one entry per widget:
    /// `contact form`, `script widget donate-widget`, `embedded script from
    /// cdn.example`. The dropped count is the number of entries.
    pub dropped_kinds: Vec<String>,
}

impl WidgetCount {
    pub fn carried(&self) -> usize {
        self.carried_kinds.len()
    }

    pub fn dropped(&self) -> usize {
        self.dropped_kinds.len()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Marker {
    /// Host of an iframe `src` that is a video player.
    EmbedHost,
    /// Host of any other iframe `src`.
    IframeSrcHost,
    /// Host of a `<form action>`.
    FormActionHost,
    /// Path of a code block's `<script src>`: a CDN host names nothing.
    ScriptSrc,
    /// A whole class token.
    AttrToken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Embed,
    Carry,
    Chrome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Href {
    Src,
    Action,
    Attr(&'static str),
    /// The attribute's URL with a fixed suffix.
    AttrThen(&'static str, &'static str),
}

pub(crate) struct Row {
    pub marker: Marker,
    pub pattern: &'static str,
    pub role: Role,
    pub href: Href,
    /// English link text when the element names none.
    pub label: &'static str,
}

const fn row(marker: Marker, pattern: &'static str, role: Role, href: Href, label: &'static str) -> Row {
    Row { marker, pattern, role, href, label }
}

use Href::{Action, Attr, AttrThen, Src};
use Marker::{AttrToken, EmbedHost, FormActionHost, IframeSrcHost, ScriptSrc};
use Role::{Carry, Chrome, Embed};

/// Class tokens a hosted site builder puts on the element that wraps one
/// gallery in the served page, one per layout (strips, grid, masonry,
/// slideshow, and the older block-grid markup). Only the wrapper is named:
/// the images are read from inside it, so the lightbox copies the builder
/// keeps beside the gallery are never picked up.
pub(crate) const GALLERY_CONTAINER_CLASSES: &[&str] = &[
    "kg-gallery-container",
    "gallery-strips",
    "gallery-grid",
    "gallery-masonry",
    "gallery-slideshow",
    "sqs-gallery-block-grid",
    // Not `sqs-gallery`: a summary-block listing carries it too, and its cards are text.
];

/// A platform's link-preview card: a container holding one link around a
/// title, a description, a metadata row (icon, publisher, author) and a
/// thumbnail. Each field is the class token of the part that carries it; the
/// metadata row has no field because it only repeats the site's own name.
pub(crate) struct LinkCardClasses {
    pub card: &'static str,
    pub link: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub thumbnail: &'static str,
}

pub(crate) const LINK_CARD_CLASSES: &[LinkCardClasses] = &[LinkCardClasses {
    card: "kg-bookmark-card",
    link: "kg-bookmark-container",
    title: "kg-bookmark-title",
    description: "kg-bookmark-description",
    thumbnail: "kg-bookmark-thumbnail",
}];

/// Class tokens a hosted site builder puts on a map block. The map is drawn
/// by a script, so the served HTML holds no frame; the place is read from the
/// element's `data-block-json`.
pub(crate) const MAP_BLOCK_CLASSES: &[&str] = &["sqs-block-map", "map-block"];

/// Builder classes of a code block: the author's own markup and scripts. Only
/// an external script in it is a widget the importer cannot run.
pub(crate) const CODE_BLOCK_CLASSES: &[&str] = &["sqs-block-code", "smp-code"];

/// Tag-name words that mark a custom element as a chat, analytics or tracking
/// widget (its chrome, dropped on purpose), beyond the clutter tokens.
const CHROME_TAG_WORDS: &[&str] = &[
    "chat", "messenger", "intercom", "crisp", "tawk", "drift", "zendesk", "hubspot", "analytics", "tracker", "pixel",
];

/// SVG elements whose names contain a hyphen; they are not web components.
const SVG_HYPHEN_TAGS: &[&str] = &[
    "font-face", "font-face-src", "font-face-uri", "font-face-format", "font-face-name", "color-profile", "missing-glyph",
];

/// Host markers match by suffix (`player.vimeo.com` matches `vimeo.com`); the
/// first matching row wins, so a narrower host sits above its parent domain.
/// The `Embed` hosts are Readability's video allow-list.
pub(crate) const ROWS: &[Row] = &[
    row(ScriptSrc, "ghost/signup-form", Carry, AttrThen("data-site", "#/portal/signup"), "Subscribe"),
    row(EmbedHost, "dailymotion.com", Embed, Src, "Dailymotion video"),
    row(EmbedHost, "youtube.com", Embed, Src, "YouTube video"),
    row(EmbedHost, "youtube-nocookie.com", Embed, Src, "YouTube video"),
    row(EmbedHost, "player.vimeo.com", Embed, Src, "Vimeo video"),
    row(EmbedHost, "v.qq.com", Embed, Src, "Tencent video"),
    row(EmbedHost, "bilibili.com", Embed, Src, "Bilibili video"),
    row(EmbedHost, "live.bilibili.com", Embed, Src, "Bilibili video"),
    row(EmbedHost, "archive.org", Embed, Src, "Internet Archive video"),
    row(EmbedHost, "upload.wikimedia.org", Embed, Src, "Wikimedia video"),
    row(EmbedHost, "player.twitch.tv", Embed, Src, "Twitch video"),
    row(IframeSrcHost, "js.stripe.com", Chrome, Src, ""),
    row(IframeSrcHost, "googletagmanager.com", Chrome, Src, ""),
    row(IframeSrcHost, "doubleclick.net", Chrome, Src, ""),
    row(IframeSrcHost, "intercom.io", Chrome, Src, ""),
    row(IframeSrcHost, "crisp.chat", Chrome, Src, ""),
    row(IframeSrcHost, "tawk.to", Chrome, Src, ""),
    row(IframeSrcHost, "drift.com", Chrome, Src, ""),
    row(IframeSrcHost, "driftt.com", Chrome, Src, ""),
    row(IframeSrcHost, "disqus.com", Chrome, Src, ""),
    row(IframeSrcHost, "list-manage.com", Chrome, Src, ""),
    row(IframeSrcHost, "mailchimp.com", Chrome, Src, ""),
    row(IframeSrcHost, "substack.com", Chrome, Src, ""),
    row(IframeSrcHost, "donorbox.org", Carry, Src, "Donate"),
    row(IframeSrcHost, "givebutter.com", Carry, Src, "Donate"),
    row(IframeSrcHost, "paypal.com", Carry, Src, "Donate"),
    row(IframeSrcHost, "calendly.com", Carry, Src, "Book a time"),
    row(IframeSrcHost, "eventbrite.com", Carry, Src, "Tickets"),
    row(IframeSrcHost, "typeform.com", Carry, Src, "Form"),
    row(IframeSrcHost, "jotform.com", Carry, Src, "Form"),
    row(IframeSrcHost, "tally.so", Carry, Src, "Form"),
    row(IframeSrcHost, "airtable.com", Carry, Src, "Form"),
    row(FormActionHost, "list-manage.com", Chrome, Action, ""),
    row(FormActionHost, "mailchimp.com", Chrome, Action, ""),
    row(FormActionHost, "substack.com", Chrome, Action, ""),
    row(FormActionHost, "convertkit.com", Chrome, Action, ""),
    row(FormActionHost, "buttondown.email", Chrome, Action, ""),
    row(FormActionHost, "paypal.com", Carry, Action, "Donate"),
    row(FormActionHost, "donorbox.org", Carry, Action, "Donate"),
    row(FormActionHost, "givebutter.com", Carry, Action, "Donate"),
    row(FormActionHost, "typeform.com", Carry, Action, "Form"),
    row(FormActionHost, "jotform.com", Carry, Action, "Form"),
    row(FormActionHost, "tally.so", Carry, Action, "Form"),
    row(AttrToken, "calendly-inline-widget", Carry, Attr("data-url"), "Book a time"),
];

fn host_matches(host: &str, pattern: &str) -> bool {
    host == pattern || host.strip_suffix(pattern).is_some_and(|rest| rest.ends_with('.'))
}

fn host_row(markers: &[Marker], host: &str) -> Option<&'static Row> {
    ROWS.iter().find(|r| markers.contains(&r.marker) && host_matches(host, r.pattern))
}

fn contains_ci(html: &str, needle: &str) -> bool {
    html.as_bytes().windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

/// Cheap pre-check: a page with none of these substrings has no widget, and
/// skips the parse entirely so its output is untouched.
fn may_hold_widget(html: &str) -> bool {
    contains_ci(html, "<iframe")
        || contains_ci(html, "<video")
        || contains_ci(html, "<audio")
        || contains_ci(html, "semplice-marquee-inner")
        || GALLERY_CONTAINER_CLASSES.iter().any(|t| contains_ci(html, t))
        || LINK_CARD_CLASSES.iter().any(|r| contains_ci(html, r.card))
        || MAP_BLOCK_CLASSES.iter().any(|t| contains_ci(html, t))
        || CODE_BLOCK_CLASSES.iter().any(|t| contains_ci(html, t))
        || contains_ci(html, "<form")
        || ROWS.iter().any(|r| r.marker == AttrToken && contains_ci(html, r.pattern))
        || has_hyphenated_tag(html)
}

/// Whether the markup opens an element whose name holds a hyphen. Only a
/// candidate: the parse decides which of them are custom elements.
fn has_hyphenated_tag(html: &str) -> bool {
    html.split('<').skip(1).any(|rest| {
        let name = rest.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).next().unwrap_or("");
        name.contains('-') && name.starts_with(|c: char| c.is_ascii_alphabetic())
    })
}

enum Kind {
    Gallery(&'static str),
    LinkCard(&'static LinkCardClasses),
    Map,
    Code,
    Custom,
    Iframe,
    Media,
    PlayerControls,
    Form,
    Token(&'static Row),
}

#[derive(Default)]
struct Scan {
    widgets: Vec<(NodeId, Kind)>,
    body_mailto: Option<String>,
    chrome_mailto: Option<String>,
}

fn attr<'a>(el: &'a Element, name: &str) -> &'a str {
    el.attr(name).map(str::trim).unwrap_or("")
}

pub(crate) fn is_chrome_el(el: &Element) -> bool {
    let hook = ["data-testid", "data-test-id", "data-component", "data-hook"]
        .iter()
        .find_map(|a| el.attr(a))
        .unwrap_or("");
    is_chrome_element(el.name(), attr(el, "class"), attr(el, "id"), hook, attr(el, "role"))
        || looks_hidden(attr(el, "class"), attr(el, "style"))
        // Unlike the stripper, the pre-pass also skips an element marked
        // `hidden` and zero-sized iframes (tracking frames): neither is a widget.
        || el.attr("hidden").is_some()
        || (el.name() == "iframe" && (attr(el, "width") == "0" || attr(el, "height") == "0"))
}

fn mailto_address(href: &str) -> Option<String> {
    let href = href.trim();
    let rest = href.get(7..).filter(|_| href[..7].eq_ignore_ascii_case("mailto:"))?;
    let addr = rest.split('?').next()?.trim();
    (!addr.is_empty()).then(|| addr.to_string())
}

fn kind_of(el: &Element) -> Option<Kind> {
    if el.classes().any(|c| GALLERY_CONTAINER_CLASSES.contains(&c)) {
        return Some(Kind::Gallery(GALLERY_TAG));
    }
    if el.classes().any(|c| matches!(c, "kg-audio-player" | "kg-video-player")) {
        return Some(Kind::PlayerControls);
    }
    if el.classes().any(|c| c == "semplice-marquee-inner") {
        return Some(Kind::Gallery(MARQUEE_TAG));
    }
    if let Some(row) = LINK_CARD_CLASSES.iter().find(|r| el.classes().any(|c| c == r.card)) {
        return Some(Kind::LinkCard(row));
    }
    if el.classes().any(|c| MAP_BLOCK_CLASSES.contains(&c)) {
        return Some(Kind::Map);
    }
    if el.classes().any(|c| CODE_BLOCK_CLASSES.contains(&c)) {
        return Some(Kind::Code);
    }
    match el.name() {
        "iframe" => return Some(Kind::Iframe),
        "video" | "audio" => return Some(Kind::Media),
        "form" => return Some(Kind::Form),
        _ => {}
    }
    // A token row names an element by its tag or by a class; it must be read
    // before the custom-element arm, which would otherwise take a hyphenated tag.
    let token = ROWS
        .iter()
        .filter(|r| r.marker == AttrToken)
        .find(|r| el.name() == r.pattern || el.classes().any(|c| c == r.pattern));
    if let Some(row) = token {
        return Some(Kind::Token(row));
    }
    (el.name().contains('-') && !SVG_HYPHEN_TAGS.contains(&el.name())).then_some(Kind::Custom)
}

fn scan(node: NodeRef<Node>, in_chrome: bool, in_widget: bool, out: &mut Scan) {
    for child in node.children() {
        let Node::Element(el) = child.value() else { continue };
        let chrome = in_chrome || is_chrome_el(el);
        if el.name() == "a" {
            if let Some(addr) = mailto_address(attr(el, "href")) {
                let slot = if chrome { &mut out.chrome_mailto } else { &mut out.body_mailto };
                slot.get_or_insert(addr);
            }
        }
        let mut nested = in_widget;
        if !chrome && !in_widget {
            if let Some(kind) = kind_of(el) {
                // A custom element is judged by its text alone; the widgets
                // inside it are still found and classified on their own.
                nested = !matches!(kind, Kind::Custom);
                out.widgets.push((child.id(), kind));
            }
        }
        scan(child, chrome, nested, out);
    }
}

fn http_url(base: &Url, raw: &str) -> Option<Url> {
    let url = base.join(raw.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}

/// First non-empty of the element's own names for itself, then the row's
/// label, then the link host.
fn link_label(el: &Element, row: Option<&Row>, url: &Url) -> String {
    [attr(el, "title"), attr(el, "aria-label"), row.map_or("", |r| r.label)]
        .into_iter()
        .find(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| url.host_str().unwrap_or("link").to_string())
}

/// The address as a wikilink or markdown-link target: the characters that
/// would end or split `![[…]]` or `[…](…)` are percent-encoded.
fn wikilink_target(s: &str) -> String {
    s.replace('(', "%28").replace(')', "%29").replace('|', "%7C").replace('[', "%5B").replace(']', "%5D")
}

fn link_html(href: &str, label: &str) -> String {
    format!("<p><a href=\"{}\">{}</a></p>", moss_core::media::html_escape_attr(&wikilink_target(href)), moss_core::media::html_escape_attr(label))
}

/// Tag the pre-pass leaves for an embed, or for a carried hosted page's frame
/// (with `data-label` and `data-size`). [`html_to_markdown`] turns it into
/// `![[url]]`, or `![[url|label|WxH]]` when it has either part.
/// (Plain text `![[url]]` would be escaped by the converter.)
const EMBED_TAG: &str = "moss-embed";

mod columns;

/// htmd with these changes: a heading (h2 to h6) that is plainly a paragraph
/// is written as one (see `is_paragraph_text`), a heading with a line break
/// stays one line with `<br>` for the break, `<moss-embed data-url="…">` becomes the
/// remote-embed wikilink on its own paragraph, with the label and size its
/// attributes carry, an `<img>` is written by `image_line` (its alt kept as
/// alt text, never a caption; an emoji's picture as its character), and builder residue (spacer
/// paragraphs, a marquee's repeated pictures) is tidied (see `emit::tidy`).
/// A link around several blocks becomes links inside them (see `link_blocks`).
pub(crate) fn html_to_markdown(html: &str) -> std::io::Result<String> {
    columns::builder(html)
        .skip_tags(vec!["script", "style"])
        .add_handler(vec!["img"], |handlers: &dyn Handlers, el: htmd::Element| {
            let value = |name: &str| el.attrs.iter().find(|a| &*a.name.local == name).map(|a| a.value.trim()).filter(|s| !s.is_empty());
            let alt = value("alt").unwrap_or("");
            if is_emoji_picture(value("class").unwrap_or(""), alt) {
                return Some(alt.to_string().into());
            }
            // An empty address resolves to the page itself.
            let src = value("src")
                .or_else(|| LAZY_SRC_ATTRS.iter().find_map(|attr| value(attr)))
                .or_else(|| {
                    let set = value("srcset").or_else(|| value("data-srcset"))?;
                    set.split(',').next()?.split_whitespace().next()
                })?;
            Some(image_line(src, alt).into())
        })
        .add_handler(vec!["a"], |handlers: &dyn Handlers, el: htmd::Element| {
            let href = el.attrs.iter().find(|a| &*a.name.local == "href").map_or("", |a| a.value.trim());
            match link_blocks(&handlers.walk_children(el.node).content, href) {
                Some(blocks) => Some(format!("\n\n{blocks}\n\n").into()),
                None => handlers.fallback(el),
            }
        })
        .add_handler(vec!["h1", "h2", "h3", "h4", "h5", "h6"], |handlers: &dyn Handlers, el: htmd::Element| {
            let inner = handlers.walk_children(el.node).content;
            let text = &unescape_number(inner.trim());
            if el.tag != "h1" && is_paragraph_text(text) {
                return Some(format!("\n\n{}\n\n", inner.trim()).into());
            }
            let level = el.tag.trim_start_matches('h').parse().unwrap_or(2);
            // A markdown hard break ends an ATX heading line; `<br>` keeps both parts in one heading.
            if text.contains("  \n") {
                let line: Vec<&str> = text.split("  \n").map(str::trim).filter(|p| !p.is_empty()).collect();
                return Some(format!("\n\n{} {}\n\n", "#".repeat(level), line.join("<br>")).into());
            }
            if text != inner.trim() {
                return Some(format!("\n\n{} {text}\n\n", "#".repeat(level)).into());
            }
            handlers.fallback(el)
        })
        .add_handler(vec![GALLERY_TAG, MARQUEE_TAG, BUTTONS_TAG], |handlers: &dyn Handlers, el: htmd::Element| {
            let name = if el.tag == MARQUEE_TAG { "gallery marquee" } else { el.tag.trim_start_matches("moss-") };
            let inner = handlers.walk_children(el.node).content;
            let lines: Vec<&str> = inner.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            (!lines.is_empty()).then(|| format!("\n\n:::{name}\n{}\n:::\n\n", lines.join("\n")).into())
        })
        .add_handler(vec![EMBED_TAG], |_: &dyn Handlers, el: htmd::Element| {
            let attr = |name: &str| {
                el.attrs.iter().find(|a| &*a.name.local == name).map(|a| String::from(&*a.value)).unwrap_or_default()
            };
            let url = attr("data-url");
            if url.is_empty() {
                return None;
            }
            let parts: Vec<String> = [url, attr("data-label"), attr("data-size")]
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect();
            Some(format!("\n\n![[{}]]\n\n", parts.join("|")).into())
        })
        .build()
        .convert(&without_comments(html))
        .map(|markdown| super::emit::tidy(&markdown))
}

/// Markdown has no link around blocks, only around one line of text: the
/// heading and the pictures in `inner` carry the link to `href`, or the first
/// text when there are none, and the rest is plain. With nothing to carry it,
/// the address is a line of its own, last. `None` when `inner` is one line of
/// text, which an ordinary link holds.
fn link_blocks(inner: &str, href: &str) -> Option<String> {
    let blocks: Vec<&str> = inner.split("\n\n").map(|b| b.trim_matches('\n')).filter(|b| !b.trim().is_empty()).collect();
    let heading = |block: &str| {
        let text = block.trim_start_matches('#');
        let level = block.len() - text.len();
        (1..=6).contains(&level).then(|| text.strip_prefix(' ')).flatten().map(|text| ("#".repeat(level), text.trim().to_string()))
    };
    if href.is_empty() || !(blocks.len() > 1 || blocks.iter().any(|b| heading(b).is_some())) {
        return None;
    }
    let picture = |block: &str| block.starts_with("![") && !block.starts_with("![[") && !block.contains('\n') && block.ends_with(')');
    // A list, quote, fence, table or a link already there cannot sit inside a link.
    let text = |block: &str| {
        !block.contains("](") && !block.starts_with(['>', '|', ':', '`', '~', '!']) && !["- ", "* ", "+ "].iter().any(|mark| block.starts_with(mark))
    };
    let target = wikilink_target(href).replace(' ', "%20");
    let link = |label: &str| format!("[{label}]({target})");
    let carried = blocks.iter().any(|b| picture(b) || heading(b).is_some_and(|(_, label)| text(&label)));
    let first_text = blocks.iter().position(|b| !carried && text(b));
    let mut linked: Vec<String> = blocks.iter().enumerate().map(|(i, block)| match heading(block) {
        Some((marks, label)) if text(&label) => format!("{marks} {}", link(&label)),
        _ if picture(block) || first_text == Some(i) => link(block),
        _ => block.to_string(),
    }).collect();
    if !carried && first_text.is_none() {
        linked.push(link(&target));
    }
    Some(linked.join("\n\n"))
}

/// Whether an `<img>` is a character drawn as a picture (WordPress and Twemoji
/// swap each emoji for one, with the character as its alt). A custom emoji,
/// whose alt is a word, stays a picture.
pub(crate) fn is_emoji_picture(class: &str, alt: &str) -> bool {
    // Some emoji (ℹ, 🅰) count as letters, so one character always passes.
    let character = alt.trim_end_matches('\u{fe0f}');
    !alt.is_ascii()
        && (character.chars().count() == 1 || !character.contains(char::is_alphabetic))
        && class.split_ascii_whitespace().any(|c| matches!(c, "emoji" | "wp-smiley"))
}

/// `html` without its comments. A server renderer splits one run of text with
/// empty ones (`01<!-- -->.`), and htmd escapes each text node alone, so the
/// run must be whole again for a leading number to keep its escape.
fn without_comments(html: &str) -> Cow<'_, str> {
    if !html.contains("<!--") {
        return Cow::Borrowed(html);
    }
    let mut doc = Html::parse_document(html);
    let comments: Vec<_> = doc.tree.nodes().filter(|n| n.value().is_comment()).map(|n| n.id()).collect();
    for id in comments {
        if let Some(mut node) = doc.tree.get_mut(id) {
            node.detach();
        }
    }
    Cow::Owned(doc.html())
}

/// `text` without the backslash htmd puts after a leading number (`01\. Title`
/// to `01. Title`): in a heading line that number cannot start a list.
fn unescape_number(text: &str) -> String {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    match text.get(digits..).and_then(|rest| rest.strip_prefix("\\.")) {
        Some(rest) if digits > 0 => format!("{}.{rest}", text.get(..digits).unwrap_or_default()),
        _ => text.to_string(),
    }
}

/// Whether the text of a heading (h2 to h6; h1 is the page title) is plainly a
/// paragraph: at least 40 whitespace-separated words and a final full stop,
/// closing quotes, brackets and emphasis marks allowed after it. Some builders
/// offer a heading style that owners use for large body text, and a headline
/// does not end in a full stop. Text with no spaces between words (Chinese,
/// Japanese) never counts as long, so it stays a heading.
fn is_paragraph_text(text: &str) -> bool {
    const MIN_WORDS: usize = 40;
    let closers = [')', ']', '*', '_', '"', '\'', '”', '’'];
    text.trim_end_matches(closers).ends_with('.') && text.split_whitespace().count() >= MIN_WORDS
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The URL form moss renders as a player: YouTube watch URLs and `vimeo.com/ID`;
/// every other video host keeps its own iframe URL, which moss embeds as-is.
fn embed_target(url: &Url) -> String {
    let host = url.host_str().unwrap_or("");
    let mut segs = url.path_segments().into_iter().flatten();
    let target = match (host.trim_start_matches("www."), segs.next(), segs.next()) {
        ("youtube.com" | "youtube-nocookie.com", Some("embed"), Some(id)) if valid_id(id) => {
            format!("https://www.youtube.com/watch?v={id}")
        }
        ("player.vimeo.com", Some("video"), Some(id)) if url.query().is_none() && valid_id(id) => {
            format!("https://vimeo.com/{id}")
        }
        _ => url.as_str().to_string(),
    };
    wikilink_target(&target)
}

enum Outcome {
    Replace(String),
    Leave,
    /// The markup, then what was carried as what, for the report.
    Carried(String, String),
    /// Not carried, and its markup removed. One entry per lost widget.
    Dropped(Vec<String>),
    /// Not carried, but its markup stays for the extractor to read as text.
    DroppedInPlace(Vec<String>),
}

/// A `width` or `height` attribute as whole pixels: `"800"` or `"800px"`.
/// A percentage, a unit other than px, or an empty value names no size.
fn pixel_size(value: &str) -> Option<u32> {
    let digits = value.strip_suffix("px").unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|&n| n > 0)
}

/// A label as the embed and link syntax can hold it: whitespace runs
/// collapsed, and the `|` and `]` that would end the wikilink replaced.
fn label_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").replace(['|', ']'], " ")
}

/// The frame's and the link's text: whitespace runs collapsed, then `|` and
/// `]` replaced by a space. A text the size parser would read as a size (a
/// bare number, `800x600`) is no title, so the row's label or the host stands.
fn frame_label(el: &Element, row: Option<&Row>, url: &Url) -> String {
    let text = label_text(&link_label(el, row, url));
    if !text.trim().is_empty() && Sizing::parse(&text).is_none() {
        return text;
    }
    row.map(|r| r.label)
        .filter(|l| !l.is_empty())
        .map_or_else(|| url.host_str().unwrap_or("link").to_string(), str::to_string)
}

fn frame_html(el: &Element, row: Option<&Row>, url: &Url) -> String {
    let label = frame_label(el, row, url);
    let size = match (pixel_size(attr(el, "width")), pixel_size(attr(el, "height"))) {
        (Some(w), Some(h)) => format!("{w}x{h}"),
        _ => String::new(),
    };
    format!(
        "<{EMBED_TAG} data-url=\"{}\" data-label=\"{}\" data-size=\"{size}\"></{EMBED_TAG}>{}",
        moss_core::media::html_escape_attr(&wikilink_target(url.as_str())),
        moss_core::media::html_escape_attr(&label),
        link_html(url.as_str(), &label)
    )
}

/// A coordinate from a JSON number or numeric string, within `limit` in
/// either direction. Parsed as a number, so no other text reaches the URL.
fn coordinate(value: Option<&serde_json::Value>, limit: f64) -> Option<f64> {
    let n = match value? {
        serde_json::Value::Number(n) => n.as_f64()?,
        serde_json::Value::String(s) => s.trim().parse().ok()?,
        _ => return None,
    };
    (n.is_finite() && n.abs() <= limit).then_some(n)
}

/// The place a map block names: its marker when the marker has both
/// coordinates, else the map's centre; the zoom defaults to 15. The title is
/// the address title, else the first address line, else empty.
fn map_place(json: &str) -> Option<(f64, f64, u32, String)> {
    let block: serde_json::Value = serde_json::from_str(json).ok()?;
    let loc = block.get("location")?;
    let marker = coordinate(loc.get("markerLat"), 90.0).zip(coordinate(loc.get("markerLng"), 180.0));
    let centre = coordinate(loc.get("mapLat"), 90.0).zip(coordinate(loc.get("mapLng"), 180.0));
    let (lat, lng) = marker.or(centre)?;
    let zoom = coordinate(loc.get("mapZoom"), 21.0)
        .map(f64::round)
        .filter(|z| (0.0..=21.0).contains(z))
        .map_or(15, |z| z as u32);
    let text = |key: &str| loc.get(key).and_then(|v| v.as_str()).map(str::trim).unwrap_or("").to_string();
    let title = [text("addressTitle"), text("addressLine1")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    Some((lat, lng, zoom, title))
}

/// The frame of a map block's place, then a directions link under it.
fn map_html(json: &str) -> Option<String> {
    let (lat, lng, zoom, title) = map_place(json)?;
    let frame = format!("https://www.google.com/maps?q={lat},{lng}&z={zoom}&output=embed");
    let directions = format!("https://www.google.com/maps/dir/?api=1&destination={lat},{lng}");
    let label = match title.is_empty() {
        true => "Map".to_string(),
        false => format!("Map of {}", label_text(&title)),
    };
    Some(format!(
        "<{EMBED_TAG} data-url=\"{}\" data-label=\"{}\"></{EMBED_TAG}>{}",
        moss_core::media::html_escape_attr(&wikilink_target(&frame)),
        moss_core::media::html_escape_attr(&label),
        link_html(&directions, "Directions")
    ))
}

/// The block's place JSON: `data-block-json` on the block itself (older
/// markup), else the first `data-context` among its descendants whose JSON
/// has a `location` (current markup, where the block wraps component divs).
fn map_json(node: NodeRef<Node>) -> Option<String> {
    let block = ElementRef::wrap(node)?;
    if let Some(json) = block.value().attr("data-block-json") {
        return Some(json.to_string());
    }
    block
        .select(&Selector::parse("[data-context]").expect("static selector"))
        .filter_map(|e| e.value().attr("data-context"))
        .find(|json| serde_json::from_str::<serde_json::Value>(json).is_ok_and(|v| v.get("location").is_some()))
        .map(str::to_string)
}

fn map_outcome(node: NodeRef<Node>) -> Outcome {
    match map_json(node).as_deref().and_then(map_html) {
        Some(html) => Outcome::Carried(html, "map block as a map frame".into()),
        None => Outcome::Dropped(vec!["map block without coordinates".into()]),
    }
}

fn embed_html(url: &str) -> String {
    format!("<{EMBED_TAG} data-url=\"{}\"></{EMBED_TAG}>", moss_core::media::html_escape_attr(url))
}

/// Audio and video files become playable embeds.
/// Its address may be on the element, lazy, or on its first `<source>`.
fn media_outcome(node: NodeRef<Node>, el: &Element, base: &Url) -> Outcome {
    let sources = node.children().filter_map(|c| match c.value() {
        Node::Element(s) if s.name() == "source" => Some(attr(s, "src")),
        _ => None,
    });
    let raw = std::iter::once("src")
        .chain(LAZY_SRC_ATTRS.iter().copied())
        .map(|a| attr(el, a))
        .chain(sources)
        .find(|v| !v.is_empty() && !v.starts_with("data:"));
    match raw.and_then(|raw| http_url(base, raw)) {
        Some(url) => Outcome::Replace(embed_html(url.as_str())),
        None => Outcome::Dropped(vec![el.name().into()]),
    }
}

fn iframe_outcome(el: &Element, base: &Url) -> Outcome {
    let raw = std::iter::once("src")
        .chain(LAZY_SRC_ATTRS.iter().copied())
        .map(|a| attr(el, a))
        .find(|v| !v.is_empty());
    let Some(raw) = raw else { return Outcome::Leave };
    // `about:blank`, `javascript:` and `data:` sources, and relative ones on
    // a page with no URL of its own, name nothing to carry.
    let Some(url) = http_url(base, raw) else { return Outcome::Leave };
    if url.scheme() != "https" {
        return Outcome::Dropped(vec!["iframe".into()]);
    }
    let row = host_row(&[EmbedHost, IframeSrcHost], url.host_str().unwrap_or(""));
    match row.map(|r| r.role) {
        Some(Embed) => Outcome::Replace(embed_html(&embed_target(&url))),
        Some(Chrome) => Outcome::Leave,
        Some(Carry) | None => Outcome::Carried(frame_html(el, row, &url), "hosted page as a frame".into()),
    }
}

/// Tags the pre-pass leaves for one gallery (a paragraph per image) or one
/// row of buttons (a paragraph per link); [`html_to_markdown`] folds each
/// into the fence its name after `moss-` gives.
const GALLERY_TAG: &str = "moss-gallery";
const MARQUEE_TAG: &str = "moss-marquee";
const BUTTONS_TAG: &str = "moss-buttons";

/// Longest run of text a caption or a stray text node may hold inside a
/// gallery; anything longer is prose, so the container is not a gallery.
const CAPTION_MAX: usize = 120;

const PICTURE_EXTS: &[&str] = &[".jpg", ".jpeg", ".png", ".gif", ".webp", ".avif"];

fn is_picture_href(href: &str) -> bool {
    let path = href.split(|c| c == '?' || c == '#').next().unwrap_or("").to_ascii_lowercase();
    PICTURE_EXTS.iter().any(|ext| path.ends_with(ext))
}

/// A link with no page behind it: its `href` is only a query (`?itemId=…`,
/// a client-side view of the same page) or only a fragment. The extractor
/// unwraps the same shape elsewhere, but it does not treat `#` as one.
fn is_page_less_href(href: &str) -> bool {
    let href = href.trim();
    href.starts_with('?') || href.starts_with('#')
}

/// True when the container holds only pictures and their captions: no
/// heading, no paragraph or text run longer than [`CAPTION_MAX`], and no link
/// with text of its own unless it opens a picture file or has no page behind
/// it (a lightbox link).
fn holds_only_pictures(container: ElementRef) -> bool {
    container.descendants().all(|node| {
        if let Some(text) = node.value().as_text() {
            return text.trim().chars().count() <= CAPTION_MAX;
        }
        let Some(el) = ElementRef::wrap(node) else { return true };
        let len = el.text().collect::<String>().trim().chars().count();
        match el.value().name() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => false,
            "p" | "figcaption" => len <= CAPTION_MAX,
            "a" => {
                let href = attr(el.value(), "href");
                len == 0 || is_picture_href(href) || is_page_less_href(href)
            }
            _ => true,
        }
    })
}

/// The gallery's pictures, each once, in source order. A gallery container
/// holds only its own items (a link that opens a lightbox just wraps the
/// image), so the picture is the `<img>`; a lazy-load attribute names the
/// real file when `src` is absent or a placeholder. A container with prose
/// or links of its own is a listing, and is left for the converter.
fn gallery_outcome(node: NodeRef<Node>, tag: &str) -> Outcome {
    let container = ElementRef::wrap(node).expect("an element node");
    if !holds_only_pictures(container) || (tag == MARQUEE_TAG && container.text().any(|t| !t.trim().is_empty())) {
        return Outcome::Leave;
    }
    let mut seen = std::collections::HashSet::new();
    let mut items = String::new();
    for img in container.select(&Selector::parse("img").expect("static selector")) {
        let el = img.value();
        if let Some(src) = img_src(el).filter(|s| seen.insert(s.to_string())) {
            items.push_str(&format!("<p><img src=\"{}\" alt=\"{}\"></p>", moss_core::media::html_escape_attr(src), moss_core::media::html_escape_attr(attr(el, "alt"))));
        }
    }
    if items.is_empty() {
        Outcome::Leave
    } else {
        Outcome::Replace(format!("<{tag}>{items}</{tag}>"))
    }
}

/// A picture's address, its lazy-load attributes first; a `data:` placeholder is no address.
fn img_src(el: &Element) -> Option<&str> {
    LAZY_SRC_ATTRS.iter().copied().chain(["src"]).map(|a| attr(el, a)).find(|v| !v.is_empty() && !v.starts_with("data:"))
}

/// A link-preview card as one paragraph holding one link around the
/// thumbnail and the title, then the description and the figure's caption as
/// paragraphs of their own. A card with no link or no title is left for the
/// converter.
fn link_card_outcome(node: NodeRef<Node>, row: &LinkCardClasses) -> Outcome {
    let card = ElementRef::wrap(node).expect("an element node");
    let part_by = |selector: &str| card.select(&Selector::parse(selector).expect("static selector")).next();
    let part = |class: &str| part_by(&format!(".{class}"));
    let text = |class: &str| part(class).map(|e| label_text(&e.text().collect::<String>())).unwrap_or_default();
    let href = part(row.link).map_or("", |e| attr(e.value(), "href"));
    let title = text(row.title);
    if href.is_empty() || title.is_empty() {
        return Outcome::Leave;
    }
    let thumbnail = part(row.thumbnail)
        .and_then(|t| t.select(&Selector::parse("img").expect("static selector")).next())
        .and_then(|img| img_src(img.value()))
        .map(|src| format!("<img src=\"{}\" alt=\"\"> ", moss_core::media::html_escape_attr(src)))
        .unwrap_or_default();
    let description = text(row.description);
    let description = if description.is_empty() { String::new() } else { format!("<p>{}</p>", moss_core::media::html_escape_text(&description)) };
    let caption = part_by("figcaption").map(|c| format!("<p>{}</p>", c.inner_html())).unwrap_or_default();
    Outcome::Replace(format!(
        "<p><a href=\"{}\">{thumbnail}{}</a></p>{description}{caption}",
        moss_core::media::html_escape_attr(href),
        moss_core::media::html_escape_text(&title)
    ))
}

/// Whether an empty custom element belongs to a page builder's layout: an
/// ancestor, descendant or sibling with another name shares its prefix
/// (`demo-` in `demo-row` beside `demo-column`, or `demo-section` around
/// `demo-row`). A lone empty element has no such family.
fn in_layout_family(node: NodeRef<Node>, name: &str) -> bool {
    let Some((prefix, _)) = name.split_once('-') else { return false };
    let related = |n: NodeRef<Node>| {
        n.value().as_element().is_some_and(|e| e.name() != name && e.name().split_once('-').is_some_and(|(p, _)| p == prefix))
    };
    node.ancestors().any(related) || node.descendants().any(related) || node.prev_siblings().chain(node.next_siblings()).any(related)
}

/// A custom element with nothing in it is a widget a third-party script
/// fills in, which the importer cannot run. Chat and tracking elements are
/// chrome, an element with text or pictures is content, and an empty one
/// inside a layout family is a spacer, left uncounted.
fn custom_outcome(node: NodeRef<Node>, el: &Element) -> Outcome {
    let name = el.name();
    // A chat or tracking element is chrome, not a lost widget. Its tag name is
    // matched against the vendor words and, as if it were a class token,
    // against the extractor's clutter tokens (`cookie-banner`, `ad-slot`).
    if name.split('-').any(|w| CHROME_TAG_WORDS.contains(&w)) || is_chrome_element("", name, "", "", "") {
        return Outcome::Leave;
    }
    let element = ElementRef::wrap(node).expect("an element node");
    let filled = element.text().any(|t| !t.trim().is_empty())
        || element
            .select(&Selector::parse("img, picture, video, iframe, form").expect("static selector"))
            .next()
            .is_some();
    if filled || in_layout_family(node, name) {
        Outcome::Leave
    } else {
        Outcome::Dropped(vec![format!("script widget {name}")])
    }
}

/// What the report calls a carried signup: the folder owner's cue to switch it.
const SIGNUP_CARRY: &str = "newsletter signup as a link (switch it to :::subscribe once the list is in moss)";

/// A code block's external scripts, one entry per host. A script from a host
/// the table marks as chrome (a chat or tracking vendor) is not counted, and
/// the block's markup stays in the page: the extractor strips the script.
/// A hosted signup script with an `http(s)` site replaces the whole block
/// with a buttons link instead; a builder's signup block holds only that
/// script, and another script beside it would go unnamed.
fn code_outcome(node: NodeRef<Node>, base: &Url) -> Outcome {
    let block = ElementRef::wrap(node).expect("an element node");
    let scripts: Vec<ElementRef> = block.select(&Selector::parse("script[src]").expect("static selector")).collect();
    let signups: String = scripts.iter().filter_map(|s| script_link(s.value(), base)).collect();
    if !signups.is_empty() {
        return Outcome::Carried(format!("<{BUTTONS_TAG}>{signups}</{BUTTONS_TAG}>"), SIGNUP_CARRY.into());
    }
    let own_host = base.host_str().unwrap_or("");
    let mut hosts: Vec<String> = scripts
        .iter()
        .filter_map(|s| http_url(base, attr(s.value(), "src")))
        .filter_map(|u| u.host_str().map(str::to_string))
        .filter(|h| h != own_host && host_row(&[IframeSrcHost], h).is_none_or(|r| r.role != Chrome))
        .collect();
    hosts.sort();
    hosts.dedup();
    if hosts.is_empty() {
        Outcome::Leave
    } else {
        Outcome::DroppedInPlace(hosts.into_iter().map(|h| format!("embedded script from {h}")).collect())
    }
}

fn form_outcome(node: NodeRef<Node>, el: &Element, base: &Url, doc: &Html, scan: &Scan) -> Outcome {
    let action = http_url(base, attr(el, "action"));
    let action_row = action
        .as_ref()
        .and_then(|u| host_row(&[FormActionHost], u.host_str().unwrap_or("")));
    if action_row.is_some_and(|r| r.role == Chrome) || attr(el, "role") == "search" {
        return Outcome::Leave;
    }
    let form = ElementRef::wrap(node).expect("an element node");
    let count = |css: &str| form.select(&Selector::parse(css).expect("static selector")).count();
    let emails = count("input[type=email], input[name*=mail i]");
    if count("input[type=search]") > 0 || (emails == 1 && count("textarea") == 0) {
        return Outcome::Leave;
    }
    if scan.body_mailto.is_some() {
        return Outcome::Leave;
    }
    if let Some(addr) = scan.chrome_mailto.clone().or_else(|| schema_email(doc)) {
        return Outcome::Carried(link_html(&format!("mailto:{addr}"), &addr), "contact form as the contact address".into());
    }
    match (action_row, &action) {
        (Some(row), Some(url)) if row.role == Carry => {
            Outcome::Carried(link_html(url.as_str(), &link_label(el, Some(row), url)), "form as a link to its hosted page".into())
        }
        _ => Outcome::Dropped(vec!["contact form".into()]),
    }
}

/// Ghost's own attribute on every signup form, whatever the theme.
const SIGNUP_FORM_ATTR: &str = "data-members-form";

/// Longest single run of text in a signup block: a title or small print is short, a post's paragraph is not.
const SIGNUP_BLOCK_TEXT_MAX: usize = 120;

/// The outermost ancestor of a signup form holding only it and short text (no
/// picture, link or other form outside the form itself; a button's spinner icon
/// is the form's own), so its title and small print go with it.
fn signup_block(form: NodeRef<Node>) -> Option<NodeId> {
    let busy = Selector::parse("img, picture, video, audio, svg, iframe, a, textarea").expect("static selector");
    let forms = Selector::parse("form").expect("static selector");
    let fits = |el: ElementRef| {
        !matches!(el.value().name(), "body" | "html" | "main" | "article")
            && !el.text().any(|t| t.trim().chars().count() > SIGNUP_BLOCK_TEXT_MAX)
            && el.select(&busy).all(|b| b.ancestors().any(|a| a.id() == form.id()))
            && el.select(&forms).count() == 1
    };
    form.ancestors().map_while(ElementRef::wrap).take_while(|e| fits(*e)).last().map(|e| e.id())
}

/// The link a `ScriptSrc` row builds from a script: its attribute's
/// `http(s)` URL plus the row's suffix.
fn script_link(script: &Element, base: &Url) -> Option<String> {
    let src = http_url(base, attr(script, "src"))?;
    let row = ROWS.iter().find(|r| r.marker == ScriptSrc && src.path().contains(r.pattern))?;
    let AttrThen(name, suffix) = row.href else { return None };
    let site = http_url(base, attr(script, name))?;
    Some(link_html(&format!("{site}{suffix}"), row.label))
}

fn token_outcome(el: &Element, row: &Row, base: &Url) -> Outcome {
    let Href::Attr(name) = row.href else { return Outcome::Leave };
    match http_url(base, attr(el, name)) {
        Some(url) => Outcome::Carried(link_html(url.as_str(), &link_label(el, Some(row), &url)), format!("{} as a link", row.pattern)),
        None => Outcome::Dropped(vec![row.pattern.to_string()]),
    }
}

/// Repeated kinds folded into one label each, in first-seen order:
/// `script widget demo-row (×3)`. A kind seen once keeps its plain label.
pub(crate) fn grouped_kinds(kinds: &[String]) -> Vec<String> {
    let mut groups: Vec<(&str, usize)> = Vec::new();
    for kind in kinds {
        match groups.iter_mut().find(|(k, _)| k == kind) {
            Some((_, n)) => *n += 1,
            None => groups.push((kind, 1)),
        }
    }
    groups.into_iter().map(|(k, n)| if n == 1 { k.to_string() } else { format!("{k} (×{n})") }).collect()
}

fn record_dropped(count: &mut WidgetCount, base_url: &Url, kinds: Vec<String>) {
    for kind in grouped_kinds(&kinds) {
        log::warn!("import: {base_url}: widget with no static form dropped: {kind}");
    }
    count.dropped_kinds.extend(kinds);
}

/// Classify every widget on a generic page before the extractor's strip
/// removes it. Returns the page HTML (byte-identical when no widget needed
/// rewriting) and what was carried or dropped.
pub fn carry_widgets(html: &str, base_url: &Url) -> (String, WidgetCount) {
    if !may_hold_widget(html) {
        return (html.to_string(), WidgetCount::default());
    }
    let mut doc = Html::parse_document(html);
    let mut found = Scan::default();
    scan(doc.tree.root(), false, false, &mut found);

    let mut count = WidgetCount::default();
    let mut replacements: Vec<(NodeId, String)> = Vec::new();
    for (id, kind) in &found.widgets {
        let node = doc.tree.get(*id).expect("scanned node");
        let Node::Element(el) = node.value() else { continue };
        let outcome = match kind {
            Kind::Gallery(tag) => gallery_outcome(node, tag),
            Kind::LinkCard(row) => link_card_outcome(node, row),
            Kind::Map => map_outcome(node),
            Kind::Code => code_outcome(node, base_url),
            Kind::Custom => custom_outcome(node, el),
            Kind::Iframe => iframe_outcome(el, base_url),
            Kind::PlayerControls => Outcome::Replace(String::new()),
            Kind::Media => media_outcome(node, el, base_url),
            Kind::Form => form_outcome(node, el, base_url, &doc, &found),
            Kind::Token(row) => token_outcome(el, row, base_url),
        };
        match outcome {
            Outcome::Replace(h) => replacements.push((*id, h)),
            Outcome::Carried(h, kind) => {
                count.carried_kinds.push(kind);
                replacements.push((*id, h));
            }
            Outcome::Dropped(kinds) => {
                record_dropped(&mut count, base_url, kinds);
                // Removed rather than left: a block that drew nothing in
                // the served HTML would otherwise stay as an empty element.
                replacements.push((*id, String::new()));
            }
            Outcome::DroppedInPlace(kinds) => record_dropped(&mut count, base_url, kinds),
            Outcome::Leave => {}
        }
    }
    for (id, kind) in &found.widgets {
        let node = doc.tree.get(*id).expect("scanned node");
        let signup = matches!(kind, Kind::Form) && node.value().as_element().is_some_and(|e| e.attr(SIGNUP_FORM_ATTR).is_some());
        if let Some(block) = signup.then(|| signup_block(node)).flatten() {
            if !replacements.iter().any(|(r, _)| *r == block) {
                replacements.push((block, String::new()));
            }
        }
    }
    if replacements.is_empty() {
        return (html.to_string(), count);
    }
    // A text token stands in for each replacement while the tree is
    // serialized, then is swapped for its markup: building element nodes
    // here would need html5ever's name types, a dependency scraper keeps private.
    let token = |n: usize| format!("MOSSWIDGETTOKEN{n}END");
    for (n, (id, _)) in replacements.iter().enumerate() {
        let mut node = doc.tree.get_mut(*id).expect("scanned node");
        node.insert_after(Node::Text(Text { text: token(n).into() }));
        node.detach();
    }
    let mut out = doc.html();
    for (n, (_, markup)) in replacements.iter().enumerate() {
        out = out.replace(&token(n), markup);
    }
    (out, count)
}

#[cfg(test)]
#[path = "widgets/widgets_tests.rs"]
mod tests;
