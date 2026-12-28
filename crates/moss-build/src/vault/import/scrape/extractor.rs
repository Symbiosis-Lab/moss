//! Article main-content extractor.
//!
//! A focused subset of [kepano/defuddle](https://github.com/kepano/defuddle)
//! that handles ~90% of journalism news pages in ~300 lines:
//!
//! 1. **Strip clutter** with [`lol_html`] — remove `<script>` / `<style>` / `<nav>`
//!    / `<aside>` / `<footer>` / `<header>` / `<form>` / `<button>` etc., plus
//!    any element whose `class`/`id`/semantic-hook attribute (`data-testid`,
//!    `data-test-id`, `data-component`, `data-hook`) matches one of the
//!    journalism-site clutter tokens (ad, social, sidebar, comment, …).
//!    Also drops hidden elements (inline `display:none` / `visibility:hidden`
//!    style or a `hidden`/`invisible` class token — not the `hidden`
//!    attribute, which tab and accordion panels use for real content) and small images (width or height
//!    `< 33`), and promotes a lazy-load `data-src`/`data-lazy-src`/
//!    `data-original`/`data-echo` onto `src` when `src` itself is missing
//!    or empty — otherwise a lazy-loaded gallery image is invisible to
//!    every later step, since none of them look past `src`.
//!
//! 2. **Score candidates** with [`scraper`] — for each of the 20 priority
//!    entry-point selectors (`#post`, `.article-content`, …, `article`,
//!    `[role="article"]`, `main`, `[role="main"]`, …, `body`), compute
//!    `(20 - index) * 40 + heuristic`. The heuristic is `words +
//!    10 * paragraphs + commas + 15 if class hints at content + link-density
//!    penalty`.
//!
//! 3. **Resolve empty anchors** directly on the [`scraper`] tree already
//!    built for step 2 — an `<a href>` whose rendered content is empty (icon
//!    fonts, CSS background-image thumbnails, JS-filled slots) survives an
//!    HTML→Markdown pass as a bare `[](url)`. An `aria-label`/`title` on
//!    such an anchor becomes its visible text instead; otherwise the anchor
//!    is dropped. An anchor whose `href` is empty or only a query string
//!    (`?itemId=…`, a lightbox or filter view of the same page) is unwrapped:
//!    its image or text stays, the link does not. A fragment target (`<a id>`/`<a name>`, no `href`) is
//!    never touched. Deciding this on the already-parsed tree, keyed by
//!    each anchor's own node id, needs no second pass over the HTML.
//!
//! 4. **Return the highest-scoring element's inner HTML.** Callers feed it
//!    to [`htmd`] for markdown conversion.
//!
//! See [defuddle.ts:1139-1171](https://github.com/kepano/defuddle/blob/main/src/defuddle.ts#L1139)
//! for the original algorithm; [constants.ts:3-24](https://github.com/kepano/defuddle/blob/main/src/constants.ts#L3)
//! for `ENTRY_POINT_ELEMENTS`; [removals/scoring.ts](https://github.com/kepano/defuddle/blob/main/src/removals/scoring.ts)
//! for the scoring rules.

use ego_tree::{NodeId, NodeRef};
use lol_html::{element, HtmlRewriter, Settings};
use scraper::node::Text;
use scraper::{ElementRef, Html, Node, Selector};
use std::collections::HashSet;
use std::sync::LazyLock;
use url::Url;

pub(super) mod post_groups;

use crate::vault::import::widgets::is_emoji_picture;

/// Extract an article's main content from raw HTML and return its inner HTML.
///
/// The returned HTML is the body of the chosen container with chrome removed.
/// Feed it to an HTML→Markdown converter (we use [`htmd`]).
/// `page` is the page's own address, which tells its title from a card's.
pub fn extract_main_content(html: &str, page: &Url) -> String {
    let mut doc = Html::parse_document(&strip_clutter(html));
    // Read while a post's own title still stands in its `<header>`.
    let elsewhere = cards_of_other_pages(&doc, page);
    let card_around = |el: ElementRef| std::iter::once(el.id()).chain(el.ancestors().map(|n| n.id())).find(|id| elsewhere.contains(id));
    let own = own_post(&doc, page, &elsewhere);
    unwrap_headers(&mut doc, page);
    // However short a post is, the posts shown under it are not the page.
    let of_this_page = |el: &ElementRef| own.is_none_or(|own| {
        el.id() == own || card_around(*el).is_none() && !el.descendants().any(|n| elsewhere.contains(&n.id()))
    });
    // Candidate scoring runs on the untouched tree — an anchor's own text is
    // never enough to swing which container wins, and this keeps scoring
    // identical to before anchor resolution existed.
    let Some(best) = best_candidate(&doc, of_this_page) else {
        return doc.html();
    };
    // One part of a page of post cards is not the page: the element around the parts is.
    let best = card_page_around(&doc, best, card_around(best), &elsewhere).unwrap_or(best);
    let card = card_around(best);
    let cards = sibling_cards(&doc, card.unwrap_or(best.id()));
    // One card that leads to another page is never this page's content.
    let candidate_id = match card {
        Some(_) if cards.is_empty() => best_candidate(&doc, |el| card_around(*el).is_none()).unwrap_or(best),
        _ => best,
    }.id();
    let scopes = if cards.is_empty() { vec![candidate_id] } else { cards.clone() };
    for &id in &scopes {
        drop_screen_size_copies(&mut doc, id);
        resolve_empty_anchors(&mut doc, id);
    }
    if cards.is_empty() {
        return ElementRef::wrap(doc.tree.get(candidate_id).unwrap())
            .expect("candidate_id always names the element best_candidate returned")
            .inner_html();
    }
    cards
        .iter()
        .map(|&id| ElementRef::wrap(doc.tree.get(id).unwrap()).expect("card is an element").html())
        .collect()
}

static CARD: LazyLock<Selector> = LazyLock::new(|| Selector::parse("article, .post").expect("static selector"));

/// The post `page` is the page of: an article under the page's title, with a body
/// besides its `<header>`. A front page has none, whatever introduces it.
fn own_post(doc: &Html, page: &Url, elsewhere: &HashSet<NodeId>) -> Option<NodeId> {
    static TITLE: LazyLock<Selector> = LazyLock::new(|| Selector::parse("h1").expect("static selector"));
    static BODY: LazyLock<Selector> = LazyLock::new(|| Selector::parse("p, figure, img, video, audio, iframe").expect("static selector"));
    let of_card = |el: ElementRef| el.ancestors().any(|n| elsewhere.contains(&n.id()));
    let in_header = |el: ElementRef| el.ancestors().filter_map(ElementRef::wrap).any(|around| around.value().name() == "header");
    if is_root(page) { return None; }
    doc.select(&CARD)
        .filter(|post| !elsewhere.contains(&post.id()) && !of_card(*post))
        .find(|post| post.select(&TITLE).any(|h| !of_card(h)) && post.select(&BODY).any(|el| !of_card(el) && !in_header(el)))
        .map(|post| post.id())
}

/// The post cards of `doc` that lead to another page of the site: those whose
/// first heading links there. A link to the front page is a masthead's, not a post's.
fn cards_of_other_pages(doc: &Html, page: &Url) -> HashSet<NodeId> {
    let leads_elsewhere = |a: ElementRef| page_on_site(a, page).is_some_and(|link| {
        let own = path_key(&link) == path_key(page) && (link.query().is_none() || link.query() == page.query());
        !own && !is_root(&link)
    });
    doc.select(&CARD)
        .filter(|card| card.select(&HEADING).next().and_then(heading_link).is_some_and(leads_elsewhere))
        .map(|card| card.id())
        .collect()
}

/// A page's path however a link spells it: percent escapes read, and without
/// the final slash or the index file a server answers it with.
fn path_key(url: &Url) -> String {
    let path = urlencoding::decode(url.path()).map_or_else(|_| url.path().to_string(), |path| path.into_owned());
    let folder = ["index.html", "index.htm", "index.php"].iter().find_map(|file| path.strip_suffix(file)).filter(|rest| rest.ends_with('/'));
    folder.unwrap_or(&path).trim_end_matches('/').to_string()
}

static HEADING: LazyLock<Selector> = LazyLock::new(|| Selector::parse("h1, h2, h3, h4, h5, h6").expect("static selector"));
static LINK: LazyLock<Selector> = LazyLock::new(|| Selector::parse("a[href]").expect("static selector"));

static CONTENT_WITHOUT_TEXT: LazyLock<Selector> = LazyLock::new(|| Selector::parse("img, picture, svg, video, audio, iframe, hr").expect("static selector"));

/// The link a heading stands in or holds.
fn heading_link(heading: ElementRef<'_>) -> Option<ElementRef<'_>> {
    link_around(*heading).or_else(|| heading.select(&LINK).next())
}

/// The site's front page, which a masthead links to and a post never does.
fn is_root(url: &Url) -> bool {
    path_key(url).is_empty() && url.query().is_none()
}

/// The link `node` stands in.
fn link_around(node: NodeRef<'_, Node>) -> Option<ElementRef<'_>> {
    node.ancestors().filter_map(ElementRef::wrap).find(|el| el.value().name() == "a" && el.value().attr("href").is_some())
}

/// When the chosen element is an `<article>` or `<figure>` in a row of others
/// alike, it is one card of a post feed: every such card, in order. The cards
/// stand side by side, or each alone in a wrapper beside wrappers alike. Empty
/// when there is no other, so a post beside one unrelated card, or a post whose
/// body nests articles, is read as the single article it is.
fn sibling_cards(doc: &Html, candidate_id: NodeId) -> Vec<NodeId> {
    let Some(card) = doc.tree.get(candidate_id).and_then(ElementRef::wrap)
        .filter(|el| matches!(el.value().name(), "article" | "figure")) else { return Vec::new() };
    let side_by_side: Vec<NodeId> = alike_beside(card).map(|el| el.id()).collect();
    if side_by_side.len() > 1 { return side_by_side; }
    let Some(wrapper) = card.parent().and_then(ElementRef::wrap)
        .filter(|w| !is_structural(w.value().name()) && sole_child(*w).is_some()) else { return Vec::new() };
    let wrapped: Vec<NodeId> = alike_beside(wrapper).filter_map(sole_child).filter(|el| alike(card, *el)).map(|el| el.id()).collect();
    if wrapped.len() > 1 { wrapped } else { Vec::new() }
}

/// The element that holds every card of a page of post cards, when `best` is one
/// part of that page: a card with others outside its row in the same `<main>`, or
/// a `<section>` beside others alike with post cards in any of them.
fn card_page_around<'a>(doc: &'a Html, best: ElementRef<'a>, card: Option<NodeId>, elsewhere: &HashSet<NodeId>) -> Option<ElementRef<'a>> {
    let holds = |el: NodeId, id: NodeId| doc.tree.get(id).is_some_and(|node| node.ancestors().any(|around| around.id() == el));
    let main = best.ancestors().filter_map(ElementRef::wrap).find(|el| el.value().name() == "main" || el.value().attr("role") == Some("main"));
    let cards: Vec<NodeId> = elsewhere.iter().copied().filter(|id| main.is_none_or(|main| holds(main.id(), *id))).collect();
    let is_part = match card {
        Some(card) => {
            let row = sibling_cards(doc, card);
            main.is_some() && cards.iter().any(|&id| id != card && !row.contains(&id))
        }
        None => best.value().name() == "section" && alike_beside(best).count() > 1
            && alike_beside(best).any(|part| part.select(&post_groups::POST_CARD).next().is_some()),
    };
    if !is_part { return None; }
    best_candidate(doc, |el| holds(el.id(), best.id()) && cards.iter().all(|id| holds(el.id(), *id)))
}

/// `el` and its siblings of the same kind, in order.
fn alike_beside(el: ElementRef<'_>) -> impl Iterator<Item = ElementRef<'_>> {
    el.parent().into_iter().flat_map(|parent| parent.children()).filter_map(ElementRef::wrap).filter(move |other| alike(el, *other))
}

/// The same tag, and a class in common or none on either.
fn alike(a: ElementRef, b: ElementRef) -> bool {
    let mut theirs = b.value().classes().peekable();
    a.value().name() == b.value().name()
        && if a.value().classes().next().is_none() { theirs.peek().is_none() } else { theirs.any(|t| a.value().classes().any(|mine| mine == t)) }
}

/// The one element in `el`, when `el` holds nothing else.
fn sole_child(el: ElementRef<'_>) -> Option<ElementRef<'_>> {
    let mut held = el.children().filter(|n| n.value().is_element() || n.value().as_text().is_some_and(|t| !t.trim().is_empty()));
    let only = held.next().and_then(ElementRef::wrap)?;
    held.next().is_none().then_some(only)
}

/// Every page of the site the content of `html` links to, its chrome left out.
pub(super) fn content_links(html: &str, base: &Url) -> Vec<String> {
    let mut doc = Html::parse_document(&strip_clutter(html));
    unwrap_headers(&mut doc, base);
    let mut seen = HashSet::new();
    doc.select(&LINK).filter_map(|a| page_on_site(a, base)).map(|url| url.to_string()).filter(|url| seen.insert(url.clone())).collect()
}

/// The page a link leads to, without its fragment, when that is on the site at
/// `base`. A link to a file, such as a card's full-size picture, names no page.
fn page_on_site(a: ElementRef, base: &Url) -> Option<Url> {
    let mut url = base.join(a.value().attr("href")?).ok()?;
    url.set_fragment(None);
    (url.origin() == base.origin() && !super::crawler::is_non_page_file_url(url.as_str())).then_some(url)
}

// ---------------------------------------------------------------------------
// Step 1: strip clutter via lol_html.
// ---------------------------------------------------------------------------

/// Tags whose contents we never want regardless of class/id.
/// Roughly the union of defuddle's `EXACT_SELECTORS` tag entries with
/// the obvious non-article tags.
const STRIP_TAGS: &[&str] = &[
    "script", "style", "noscript", "iframe", "form", "button", "input",
    "select", "textarea", "meta", "link", "object", "embed", "dialog",
];

/// Site-level landmark tags, which make an element chrome in [`is_chrome_element`].
const LANDMARK_TAGS: &[&str] = &["header", "footer", "nav", "aside"];

/// Tokens we look for in `class` / `id` / a semantic-hook attribute
/// (`data-testid`, `data-test-id`, `data-component`, `data-hook`).
/// Word-boundary match (see [`contains_token_boundary`]).
///
/// Distilled from defuddle's 580-pattern `PARTIAL_SELECTORS` to the ~30 that
/// actually fire on news/blog pages.
const CLUTTER_TOKENS: &[&str] = &[
    "advert",
    "share",
    "social",
    "sidebar",
    "side-bar",
    "navigation",
    "menu",
    "footer",
    "masthead",
    "comment",
    "disqus",
    "newsletter",
    "subscribe",
    // A blogging platform's in-post signup card (`kg-signup-card`), heading and small print included.
    "signup-card",
    "related",
    "more-stories",
    "more-articles",
    "recommended",
    "popular",
    "trending",
    "cookie",
    "consent",
    "paywall",
    "promo",
    "promotion",
    "sponsor",
    "breadcrumb",
    "author-bio",
    "post-meta",
    "article-meta",
    "entry-meta",
    "pagination",
    "pager",
    "skip-link",
    "skip-to",
    "sr-only",
    "visually-hidden",
    "aria-label",
    "popup",
    "modal",
    "toolbar",
    "back-to-top",
    "print-only",
    "addtoany",
];

/// Word-boundary-aware token match for CSS class / id / data-testid strings.
///
/// A token matches a *word* in `blob` (split on whitespace) if, within that
/// word, the token appears bounded by `-`, `_`, start, or end. An optional
/// trailing `s` is allowed (covers comment/comments, share/shares, …).
///
/// Examples:
/// - `cookie` matches `cookie`, `cookie-banner`, `accept-cookie`.
/// - `cookie` does NOT match `cookies-not-set` (no boundary after `cookies`).
///   Wait: `cookies` is `cookie+s`, then bytes[7]='-' which IS a boundary,
///   so this WOULD match. We accept that false positive at the leaf-element
///   level (a `class="cookies-not-set"` div is probably a cookie-related
///   widget); the caller never invokes this on `<body>`/`<html>`.
/// - `share` matches `social-share`, `share-buttons`, `share`, but NOT
///   `shareholder` (no boundary after `share`).
fn token_matches(blob: &str, tokens: &[&str]) -> bool {
    let lower = blob.to_ascii_lowercase();
    for word in lower.split_whitespace() {
        for &t in tokens {
            if contains_token_boundary(word, t) {
                return true;
            }
        }
    }
    false
}

fn contains_token_boundary(word: &str, token: &str) -> bool {
    if word == token {
        return true;
    }
    // ASCII-only fast path is fine: CSS-class tokens are ASCII in practice
    // and the blocklist is ASCII. Use byte indices to avoid UTF-8 boundary
    // pitfalls (a class string with a multibyte char would otherwise risk
    // panicking on `word[i..]` slicing).
    let bytes = word.as_bytes();
    let tbytes = token.as_bytes();
    let tlen = tbytes.len();
    if tlen == 0 || tlen > bytes.len() {
        return false;
    }
    let mut i = 0;
    while i + tlen <= bytes.len() {
        if &bytes[i..i + tlen] == tbytes {
            let before_ok = i == 0 || matches!(bytes[i - 1], b'-' | b'_');
            let mut end_pos = i + tlen;
            if end_pos < bytes.len() && bytes[end_pos] == b's' {
                end_pos += 1;
            }
            let after_ok = end_pos >= bytes.len() || matches!(bytes[end_pos], b'-' | b'_');
            if before_ok && after_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Hidden by class token (`hidden`, `invisible`) or by inline style. The
/// `hidden` attribute is deliberately not tested: tab, accordion and FAQ
/// panels carry it and hold real content. Neither is `opacity: 0`, the first
/// frame of a fade-in, as in Readability's visibility test.
pub(crate) fn looks_hidden(class: &str, style: &str) -> bool {
    // Word-boundary check: only treat the class as hidden if a *whole*
    // class token is "hidden" or "invisible". `class="hidden-foo"` should
    // NOT match (it's the start of a different word).
    let lower_class = class.to_ascii_lowercase();
    if lower_class
        .split_whitespace()
        .any(|w| w == "hidden" || w == "invisible")
    {
        return true;
    }
    let s = style.replace(' ', "").to_ascii_lowercase();
    s.contains("display:none") || s.contains("visibility:hidden")
}

fn small_image_px(attr: Option<&str>) -> Option<u32> {
    let raw = attr?;
    raw.trim_end_matches("px").trim().parse::<u32>().ok()
}

/// `data-*` attributes that stand in for `src` on a lazy-loaded `<img>`.
/// Squarespace's gallery blocks (and lazysizes-style loaders generally)
/// never populate `src` server-side — an IntersectionObserver swaps it in
/// client-side on scroll — so a static fetch sees an `<img>` with no `src`
/// at all and htmd silently drops it. Checked in this order; first match
/// wins.
pub(crate) const LAZY_SRC_ATTRS: &[&str] = &["data-src", "data-lazy-src", "data-original", "data-echo"];

/// Promote a lazy-load `data-*` attribute onto `src` when `src` is missing
/// or empty, so the image survives into the markdown like any other.
pub(crate) fn promote_lazy_src(
    el: &mut lol_html::html_content::Element,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let has_real_src = el
        .get_attribute("src")
        .is_some_and(|s| !s.trim().is_empty());
    if has_real_src {
        return Ok(());
    }
    for attr in LAZY_SRC_ATTRS {
        if let Some(v) = el.get_attribute(attr) {
            let v = v.trim();
            if !v.is_empty() {
                el.set_attribute("src", v)?;
                break;
            }
        }
    }
    Ok(())
}

/// Containers whose class/id never marks them as clutter — site-wide state
/// classes ("logged-in", "cookies-not-set") on `<body>` would otherwise nuke
/// the entire page.
fn is_structural(tag: &str) -> bool {
    matches!(tag, "html" | "body" | "head" | "main" | "article")
}

/// Whether an element is page chrome rather than content: a site-level
/// landmark tag, or a class / id / semantic-hook / role matching
/// [`CLUTTER_TOKENS`]. Shared by [`strip_clutter`] and the widget pre-pass,
/// so a widget is only carried when the stripper would have kept its parent.
pub(crate) fn is_chrome_element(tag: &str, class: &str, id: &str, hook: &str, role: &str) -> bool {
    if is_structural(tag) {
        return false;
    }
    // A heading's id is its own words turned into an anchor, never a label.
    let id = if matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") { "" } else { id };
    LANDMARK_TAGS.contains(&tag)
        || token_matches(&format!("{class} {id} {hook} {role}"), CLUTTER_TOKENS)
}

/// Decoding of CDN email obfuscation. A CDN that hides addresses from
/// scrapers serves `<a href="/cdn-cgi/l/email-protection#<hex>">` and
/// `<span data-cfemail="<hex>">[email protected]</span>` and relies on a script
/// to restore them. The encoding is public: the first byte is an XOR key and
/// each following byte XOR the key is one character of the address.
pub(crate) mod email_protection {
    use lol_html::html_content::{ContentType, Element};

    use lol_html::HandlerResult;

    /// Selector of an obfuscated link: its address is in the URL fragment.
    pub(crate) const LINK_SELECTOR: &str = "a[href*='/cdn-cgi/l/email-protection#']";
    /// Selector of an obfuscated address: its address is in the attribute.
    pub(crate) const SPAN_SELECTOR: &str = "[data-cfemail]";

    /// The address `hex` encodes, or `None` unless it decodes to one plausible address.
    pub(crate) fn decode(hex: &str) -> Option<String> {
        let bytes = hex::decode(hex.trim()).ok()?;
        let (&key, rest) = bytes.split_first()?;
        let address = String::from_utf8(rest.iter().map(|b| b ^ key).collect()).ok()?;
        plausible(&address).then_some(address)
    }

    /// One `@`, and no whitespace, control character or bracket, so the
    /// address is safe in a `mailto:` link and in the text.
    fn plausible(address: &str) -> bool {
        address.matches('@').count() == 1 && !address.chars().any(|c| c.is_whitespace() || c.is_control() || "<>()[]\"".contains(c))
    }

    /// An obfuscated link becomes a `mailto:` link.
    pub(crate) fn restore_link(el: &mut Element) -> HandlerResult {
        let encoded = el.get_attribute("href").and_then(|h| h.split_once("/cdn-cgi/l/email-protection#").map(|(_, hex)| hex.to_string()));
        if let Some(address) = encoded.as_deref().and_then(decode) {
            el.set_attribute("href", &format!("mailto:{address}"))?;
        }
        Ok(())
    }

    /// An obfuscated address shows the address, and a link carrying it points at it.
    pub(crate) fn restore_text(el: &mut Element) -> HandlerResult {
        if let Some(address) = el.get_attribute("data-cfemail").as_deref().and_then(decode) {
            if el.tag_name() == "a" {
                el.set_attribute("href", &format!("mailto:{address}"))?;
            }
            el.set_inner_content(&address, ContentType::Text);
        }
        Ok(())
    }
}

/// A footer that may close one part of a page rather than the site. [`strip_clutter`]
/// marks it and leaves it for [`unwrap_headers`], which sees what stands before it.
const PART_FOOTER: &str = "main section > footer, main div > footer";
const KEPT_FOOTER: &str = "data-part-footer";

/// Drop every `<header>` and `<footer>`, but for the headings of a header that titles
/// a section or a card. The links beside those headings, or in the footer under a row
/// of post cards ("View all"), go after the cards.
fn unwrap_headers(doc: &mut Html, page: &Url) {
    let header = Selector::parse("header, footer").expect("static selector");
    let headers: Vec<_> = doc.select(&header).map(|el| {
        let is_footer = el.value().name() == "footer";
        let headings = if is_footer { Vec::new() } else { section_headings(el, page) };
        let holds_card = |el: &ElementRef| post_groups::POST_CARD.matches(el) || el.select(&post_groups::POST_CARD).next().is_some();
        let cards = if is_footer {
            el.prev_siblings().filter_map(ElementRef::wrap).next().filter(holds_card)
        } else if headings.is_empty() {
            None
        } else {
            el.next_siblings().filter_map(ElementRef::wrap).filter(holds_card).last()
        };
        let links = cards.map(|cards| (cards.id(), links_to_other_pages(el, page)));
        (el.id(), headings, links)
    }).collect();
    for (header, headings, links) in headers {
        if let Some((cards, links)) = links {
            let Some(mut cards) = doc.tree.get_mut(cards) else { continue };
            for link in links.into_iter().rev() {
                cards.insert_id_after(link);
                cards.insert_after(Node::Text(Text { text: " ".into() }));
            }
        }
        let Some(mut node) = doc.tree.get_mut(header) else { continue };
        for heading in headings { node.insert_id_before(heading); }
        node.detach();
    }
}

/// The links of `part` to the site's other pages, its headings' own left out.
fn links_to_other_pages(part: ElementRef, page: &Url) -> Vec<NodeId> {
    let in_heading = |a: &ElementRef| a.ancestors().filter_map(ElementRef::wrap).any(|el| HEADING.matches(&el)) || a.select(&HEADING).next().is_some();
    part.select(&LINK).filter(|a| !in_heading(a))
        .filter(|a| page_on_site(*a, page).is_some_and(|url| !is_root(&url) && path_key(&url) != path_key(page)))
        .map(|a| a.id()).collect()
}

/// The headings of a `<header>` inside the page's content. None when it holds
/// the page's own title (`h1`) or is a masthead linking to the front page.
fn section_headings(header: ElementRef, page: &Url) -> Vec<NodeId> {
    let within = |tags: &[&str]| header.ancestors().filter_map(ElementRef::wrap).any(|el| tags.contains(&el.value().name()));
    if within(&["header"]) || !within(&["main", "section", "article"]) { return Vec::new(); }
    let headings: Vec<ElementRef> = header.select(&HEADING).collect();
    let names_the_page = |h: &ElementRef| h.value().name() == "h1"
        || heading_link(*h).and_then(|a| page_on_site(a, page)).is_some_and(|url| is_root(&url));
    if headings.iter().any(names_the_page) { return Vec::new(); }
    headings.iter().map(|h| h.id()).collect()
}

/// Run lol_html over the input HTML, removing clutter. Returns clean HTML, its
/// `<header>`s left to [`unwrap_headers`], which can see what they hold.
fn strip_clutter(html: &str) -> String {
    let mut output: Vec<u8> = Vec::with_capacity(html.len());

    let strip_selector = STRIP_TAGS.join(",");

    let mut rewriter = HtmlRewriter::new(
        Settings {
            element_content_handlers: vec![
                // Drop entire branches by tag name.
                element!(strip_selector, |el| {
                    el.remove();
                    Ok(())
                }),
                element!(email_protection::LINK_SELECTOR, email_protection::restore_link),
                element!(email_protection::SPAN_SELECTOR, email_protection::restore_text),
                // Fill in `src` from a lazy-load attribute before anything
                // else inspects the image, then drop small images, but not an emoji:
                // it becomes its character.
                element!("img", |el| {
                    promote_lazy_src(el)?;
                    let attr = |name: &str| el.get_attribute(name).unwrap_or_default();
                    if is_emoji_picture(&attr("class"), &attr("alt")) {
                        return Ok(());
                    }
                    let w = small_image_px(el.get_attribute("width").as_deref());
                    let h = small_image_px(el.get_attribute("height").as_deref());
                    if matches!(w, Some(v) if v < 33) || matches!(h, Some(v) if v < 33) {
                        el.remove();
                    }
                    Ok(())
                }),
                // Class / id / data-testid blocklist + hidden filter, on
                // every element except structural containers. Body/html/main/
                // article are exempt — site-wide state classes ("logged-in",
                // "cookies-not-set") on `<body>` would otherwise nuke the
                // entire page.
                element!(PART_FOOTER, |el| Ok(el.set_attribute(KEPT_FOOTER, "")?)),
                element!("*", |el| {
                    if el.has_attribute(KEPT_FOOTER) { return Ok(()); }
                    let tag = el.tag_name();
                    let class = el.get_attribute("class").unwrap_or_default();
                    let id = el.get_attribute("id").unwrap_or_default();
                    let testid = el
                        .get_attribute("data-testid")
                        .or_else(|| el.get_attribute("data-test-id"))
                        .or_else(|| el.get_attribute("data-component"))
                        .or_else(|| el.get_attribute("data-hook"))
                        .unwrap_or_default();
                    let role = el.get_attribute("role").unwrap_or_default();

                    let label_only = if tag == "header" { "" } else { &tag };
                    if is_chrome_element(label_only, &class, &id, &testid, &role) {
                        el.remove();
                        return Ok(());
                    }

                    // Structural containers are exempt from the hidden filter too.
                    let style = el.get_attribute("style").unwrap_or_default();
                    if !is_structural(&tag) && looks_hidden(&class, &style) {
                        el.remove();
                    }
                    Ok(())
                }),
                // Tighten obvious-ad attributes: `[rel="sponsored"]`, `role="banner"`.
                element!("[rel='sponsored'], [role='banner']", |el| {
                    el.remove();
                    Ok(())
                }),
            ],
            ..Settings::default()
        },
        |c: &[u8]| output.extend_from_slice(c),
    );

    // If lol_html bails for any reason, fall back to the raw HTML — the
    // extractor stays best-effort and the caller still gets *something* to
    // score against.
    if rewriter.write(html.as_bytes()).is_err() {
        return html.to_string();
    }
    if rewriter.end().is_err() {
        return html.to_string();
    }

    String::from_utf8(output).unwrap_or_else(|_| html.to_string())
}

// ---------------------------------------------------------------------------
// Step 2: score candidates and pick the highest.
// ---------------------------------------------------------------------------

/// Entry-point selectors in priority order. Index 0 is highest priority;
/// base score = `(ENTRY_POINTS.len() - index) * 40`.
const ENTRY_POINTS: &[&str] = &[
    "#post",
    ".post-content",
    ".post-body",
    ".article-content",
    "#article-content",
    ".js-article-content",
    ".article_post",
    ".article-wrapper",
    ".entry-content",
    ".content-article",
    ".instapaper_body",
    ".post",
    ".markdown-body",
    "article",
    "[role='article']",
    "main",
    "[role='main']",
    ".article-body",
    "#content",
    "body",
];

fn best_candidate<'a>(doc: &'a Html, may: impl Fn(&ElementRef<'a>) -> bool) -> Option<ElementRef<'a>> {
    let mut best: Option<(i64, ElementRef<'_>)> = None;
    for (i, sel) in ENTRY_POINTS.iter().enumerate() {
        let selector = match Selector::parse(sel) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let base = ((ENTRY_POINTS.len() - i) * 40) as i64;
        for el in doc.select(&selector) {
            let s = base + score_element(&el);
            if best.as_ref().is_none_or(|(prev, _)| s > *prev) && may(&el) {
                best = Some((s, el));
            }
        }
    }
    best.map(|(_, el)| el)
}

fn score_element(el: &ElementRef<'_>) -> i64 {
    let text: String = el.text().collect();
    let words = text.split_whitespace().count() as i64;
    let commas = text.chars().filter(|c| *c == ',' || *c == '，').count() as i64;

    let p_selector = Selector::parse("p").unwrap();
    let paragraphs = el.select(&p_selector).count() as i64;

    let class_blob = el
        .value()
        .attr("class")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let class_bonus = if class_blob.contains("article")
        || class_blob.contains("content")
        || class_blob.contains("post")
        || class_blob.contains("entry")
    {
        15
    } else {
        0
    };

    let link_chars = link_text_chars(el);
    let total_chars = text.chars().count().max(1) as i64;
    let link_density_pct = ((link_chars * 100) / total_chars).min(100);
    let link_penalty = if total_chars > 0 {
        link_density_pct.min(50) / 10 * 5
    } else {
        0
    };

    words + 10 * paragraphs + commas + class_bonus - link_penalty
}

fn link_text_chars(el: &ElementRef<'_>) -> i64 {
    let sel = Selector::parse("a").unwrap();
    el.select(&sel)
        .map(|a| a.text().collect::<String>().chars().count() as i64)
        .sum()
}

// ---------------------------------------------------------------------------
// Step 3: resolve anchors whose rendered content is empty.
// ---------------------------------------------------------------------------

/// Descendant tags that count as visible content inside an anchor even when
/// it has no text (an image-only link). Selected relative to the anchor
/// itself (see [`resolve_empty_anchors`]), so this names only the tags, not
/// `a[href] img` — there is no second document for a compound selector to
/// re-anchor against.
const ANCHOR_MEDIA_DESCENDANTS: &str = "img, picture, svg, video";

/// What to do with one `<a href>` once its content is known.
enum AnchorAction {
    /// The `href` is empty or only a query string (`?itemId=…`): a
    /// client-side view of the same page, with nothing behind it in a
    /// static copy. The anchor goes, its content (image or text) stays.
    Unwrap,
    /// Has text and/or a media descendant — leave it exactly as written.
    Keep,
    /// Empty, and named by an `aria-label`/`title` — becomes the anchor's
    /// visible text so the link survives HTML→Markdown with a label instead
    /// of vanishing into `[](url)`.
    Label(String),
    /// Empty, and named with the words of a heading in its own card (a link
    /// laid over a post card): the heading's content moves into the anchor and
    /// the anchor into the heading, so the title shows once, as the link.
    LinkHeading(NodeId),
    /// Empty and unnamed — decorative, drop the whole element.
    Drop,
}

/// Decide one anchor's fate. `media_selector` is passed in rather than
/// reparsed per anchor — it never varies.
fn decide_anchor_action(a: &ElementRef<'_>, media_selector: &Selector) -> AnchorAction {
    let href = a.attr("href").unwrap_or("").trim();
    if href.is_empty() || href.starts_with('?') {
        return AnchorAction::Unwrap;
    }
    let text: String = a.text().collect();
    let has_media = a.select(media_selector).next().is_some();
    if !text.trim().is_empty() || has_media {
        return AnchorAction::Keep;
    }
    // An empty link to a place on its own page (a heading's permalink mark) points nowhere once
    // moss gives the heading its own; its label would become heading text.
    if href.starts_with('#') {
        return AnchorAction::Drop;
    }
    let label = a
        .attr("aria-label")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| a.attr("title").map(str::trim).filter(|s| !s.is_empty()));
    let Some(label) = label else { return AnchorAction::Drop };
    match a.parent().and_then(ElementRef::wrap).and_then(|card| heading_named(&card, label)) {
        Some(heading) => AnchorAction::LinkHeading(heading),
        None => AnchorAction::Label(label.to_string()),
    }
}

/// The unlinked heading inside `card` whose words are `label`'s.
fn heading_named(card: &ElementRef<'_>, label: &str) -> Option<NodeId> {
    let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let label = words(label);
    let headings = Selector::parse("h1, h2, h3, h4, h5, h6").expect("static selector");
    let link = Selector::parse("a[href]").expect("static selector");
    card.select(&headings)
        .find(|h| h.select(&link).next().is_none() && words(&h.text().collect::<String>()) == label)
        .map(|h| h.id())
}

/// Some builders write a block once per screen size (`data-content-for="xl"`,
/// `"xs"`, ...) as siblings. Keep the wide-screen copy and drop the others,
/// but only where an `xl` sibling exists: a lone small-screen block is the
/// only copy of its text.
fn drop_screen_size_copies(doc: &mut Html, scope_id: NodeId) {
    let sized = Selector::parse("[data-content-for]").expect("static selector");
    let size = |el: &ElementRef| el.value().attr("data-content-for").map(str::to_owned);
    let copies: Vec<NodeId> = {
        let scope = ElementRef::wrap(doc.tree.get(scope_id).unwrap()).expect("scope is an element");
        scope
            .select(&sized)
            .filter(|el| size(el).as_deref() != Some("xl"))
            .filter(|el| {
                el.parent().is_some_and(|parent| {
                    parent.children().filter_map(ElementRef::wrap).any(|sib| size(&sib).as_deref() == Some("xl"))
                })
            })
            .map(|el| el.id())
            .collect()
    };
    for id in copies {
        doc.tree.get_mut(id).unwrap().detach();
    }
}

/// Resolve every `<a href>` inside `scope_id`'s subtree, mutating `doc` in
/// place. Anchors with no `href` (fragment targets like `<a id="…">`) never
/// match the selector, so they are never touched. Each decision is read from,
/// and applied to, the same [`NodeId`].
fn resolve_empty_anchors(doc: &mut Html, scope_id: NodeId) {
    let anchor_selector = Selector::parse("a[href]").unwrap();
    let media_selector = Selector::parse(ANCHOR_MEDIA_DESCENDANTS).unwrap();

    let actions: Vec<(NodeId, AnchorAction)> = {
        let scope = ElementRef::wrap(doc.tree.get(scope_id).unwrap())
            .expect("scope_id always names the element best_candidate returned");
        scope
            .select(&anchor_selector)
            .map(|a| (a.id(), decide_anchor_action(&a, &media_selector)))
            .collect()
    };

    let mut linked = HashSet::new();
    for (id, action) in actions {
        match action {
            AnchorAction::Keep => {}
            AnchorAction::Unwrap => {
                let mut node = doc.tree.get_mut(id).unwrap();
                while let Some(child) = node.first_child().map(|c| c.id()) {
                    node.insert_id_before(child);
                }
                node.detach();
            }
            AnchorAction::Drop => {
                doc.tree.get_mut(id).unwrap().detach();
            }
            AnchorAction::Label(text) => {
                let mut node = doc.tree.get_mut(id).unwrap();
                while let Some(mut child) = node.first_child() {
                    child.detach();
                }
                // A `Node::Text` is HTML-escaped like any other text node
                // when the tree is serialized below, so a label containing
                // `&`/`<` reaches the markdown converter as the literal
                // character rather than as markup.
                node.append(Node::Text(Text { text: text.into() }));
            }
            AnchorAction::LinkHeading(heading) if !linked.insert(heading) => {
                doc.tree.get_mut(id).unwrap().detach();
            }
            AnchorAction::LinkHeading(heading) => {
                while let Some(child) = doc.tree.get(heading).unwrap().first_child().map(|c| c.id()) {
                    doc.tree.get_mut(id).unwrap().append_id(child);
                }
                doc.tree.get_mut(heading).unwrap().append_id(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extract_main_content(html: &str) -> String {
        super::extract_main_content(html, &Url::parse("https://notes.example.test/here/").unwrap())
    }

    #[test]
    fn a_heading_whose_words_name_clutter_stays_and_a_classed_one_goes() {
        let html = r#"<html><body><article>
            <h3 id="social-and-cultural-setting">Social and cultural setting</h3><p>Body</p>
            <h3 class="related-title" id="x">Read next</h3></article></body></html>"#;
        let out = strip_clutter(html);
        assert!(out.contains("Social and cultural setting"), "{out}");
        assert!(!out.contains("Read next"), "{out}");
    }

    #[test]
    fn strip_removes_script_and_style() {
        let html = r#"<html><head><style>body{color:red}</style></head>
            <body><script>alert(1)</script><p>Hello</p></body></html>"#;
        let out = strip_clutter(html);
        assert!(!out.contains("alert"));
        assert!(!out.contains("color:red"));
        assert!(out.contains("Hello"));
    }

    #[test]
    fn strip_removes_nav_aside_footer() {
        let html = r#"<html><body>
            <nav>nav stuff</nav>
            <aside>sidebar stuff</aside>
            <article><p>Real body</p></article>
            <footer>footer stuff</footer>
        </body></html>"#;
        let out = strip_clutter(html);
        assert!(!out.contains("nav stuff"));
        assert!(!out.contains("sidebar stuff"));
        assert!(!out.contains("footer stuff"));
        assert!(out.contains("Real body"));
    }

    #[test]
    fn strip_keeps_content_marked_with_the_hidden_attribute() {
        let html = r#"<html><body><article>
            <div class="panel" hidden><p>Collapsed answer</p></div>
            <div class="invisible">gone</div><p>Real body</p></article></body></html>"#;
        let out = strip_clutter(html);
        assert!(out.contains("Collapsed answer") && out.contains("Real body"));
        assert!(!out.contains("gone"));
    }

    #[test]
    fn strip_removes_class_blocklisted() {
        let html = r#"<html><body>
            <div class="article-share-buttons">share</div>
            <div class="newsletter-signup">subscribe</div>
            <div class="related-articles">related</div>
            <article><p>Real body</p></article>
        </body></html>"#;
        let out = strip_clutter(html);
        assert!(!out.contains("share"));
        assert!(!out.contains("subscribe"));
        assert!(!out.contains("related"));
        assert!(out.contains("Real body"));
    }

    #[test]
    fn strip_removes_data_hook_sr_only_and_aria_label_duplicates() {
        // A component library that marks visible text `aria-hidden="true"`
        // (removed from the accessibility tree) and puts the reader-facing
        // duplicate/description in a sibling element addressed only by
        // `data-hook` (not `data-testid`/`data-test-id`/`data-component`,
        // the attributes this file already read). The visible span must
        // survive; the two accessibility-only siblings must not, or their
        // text runs into the visible span with no separator.
        let html = r#"<html><body>
            <article>
              <p>Real content.</p>
              <span aria-hidden="true">Ended</span>
              <span data-hook="details-duration-aria-label">Ended</span>
              <div data-hook="sr-only-details-price">650 Canadian dollars</div>
              <div data-hook="aria-hidden-details-price">CA$650</div>
            </article>
        </body></html>"#;
        let out = strip_clutter(html);
        assert!(out.contains("Real content"), "got:\n{out}");
        assert!(out.contains("CA$650"), "the visible price must survive: {out}");
        assert!(
            !out.contains("650 Canadian dollars"),
            "the sr-only duplicate price must be stripped: {out}"
        );
        assert_eq!(
            out.matches("Ended").count(),
            1,
            "the aria-label duplicate must be stripped, leaving one 'Ended': {out}"
        );
    }

    #[test]
    fn strip_removes_hidden_inline_style() {
        let html = r#"<html><body>
            <p style="display: none">hidden</p>
            <p>visible</p>
        </body></html>"#;
        let out = strip_clutter(html);
        assert!(!out.contains("hidden"));
        assert!(out.contains("visible"));
    }

    #[test]
    fn strip_drops_small_images() {
        let html = r#"<html><body>
            <img src="big.jpg" width="800" height="600">
            <img src="pixel.gif" width="1" height="1">
            <img src="tiny.png" width="20" height="20">
            <p>hello</p>
        </body></html>"#;
        let out = strip_clutter(html);
        assert!(out.contains("big.jpg"));
        assert!(!out.contains("pixel.gif"));
        assert!(!out.contains("tiny.png"));
    }

    /// The `src` attribute's value on the first `<img>` in a fragment, via
    /// a real HTML parser — a plain `contains("src=\"…\"")` string check
    /// is a false positive here, since that same byte sequence also
    /// occurs inside `data-src="…"`.
    fn first_img_src(html: &str) -> Option<String> {
        let doc = Html::parse_fragment(html);
        let sel = Selector::parse("img").unwrap();
        doc.select(&sel)
            .next()?
            .value()
            .attr("src")
            .map(|s| s.to_string())
    }

    #[test]
    fn strip_promotes_lazy_src_when_src_missing() {
        // Squarespace-style gallery markup: no `src` at all, only the
        // lazy-load attribute the client swaps in on scroll.
        let html = r#"<html><body>
            <img data-src="https://cdn.example.com/photo1.jpg" alt="one">
            <img data-src="https://cdn.example.com/photo2.jpg" data-image="https://cdn.example.com/photo2.jpg" alt="two">
            <p>hello</p>
        </body></html>"#;
        let out = strip_clutter(html);
        let doc = Html::parse_document(&out);
        let sel = Selector::parse("img").unwrap();
        let srcs: Vec<Option<&str>> = doc.select(&sel).map(|el| el.value().attr("src")).collect();
        assert_eq!(
            srcs,
            vec![
                Some("https://cdn.example.com/photo1.jpg"),
                Some("https://cdn.example.com/photo2.jpg"),
            ],
            "got: {out}"
        );
    }

    #[test]
    fn strip_leaves_real_src_alone_even_with_data_src_present() {
        // A real `src` (even a different URL, e.g. a low-res placeholder
        // swapped for the lazy-load target) must never be overwritten.
        let html = r#"<html><body>
            <img src="https://cdn.example.com/real.jpg" data-src="https://cdn.example.com/other.jpg" alt="one">
            <p>hello</p>
        </body></html>"#;
        let out = strip_clutter(html);
        assert_eq!(
            first_img_src(&out).as_deref(),
            Some("https://cdn.example.com/real.jpg"),
            "got: {out}"
        );
    }

    #[test]
    fn strip_promotes_lazy_src_end_to_end_through_markdown() {
        // The promotion must survive into the actual markdown the
        // conversion pipeline produces, not just the intermediate HTML.
        let html = r#"<!doctype html><html><body>
            <article>
              <p>A gallery page with almost no prose.</p>
              <img data-src="https://cdn.example.com/gallery1.jpg" alt="Gallery one">
              <img data-src="https://cdn.example.com/gallery2.jpg" alt="Gallery two">
            </article>
        </body></html>"#;
        let inner = extract_main_content(html);
        let md = crate::vault::import::widgets::html_to_markdown(&inner).unwrap();
        assert!(
            md.contains("https://cdn.example.com/gallery1.jpg"),
            "got: {md}"
        );
        assert!(
            md.contains("https://cdn.example.com/gallery2.jpg"),
            "got: {md}"
        );
    }

    #[test]
    fn extracts_article_element_over_body() {
        let html = r#"<html><body>
            <header>page header</header>
            <article>
              <p>First paragraph.</p>
              <p>Second paragraph with content.</p>
            </article>
            <footer>page footer</footer>
        </body></html>"#;
        let inner = extract_main_content(html);
        assert!(inner.contains("First paragraph"));
        assert!(inner.contains("Second paragraph"));
        assert!(!inner.contains("page header"));
        assert!(!inner.contains("page footer"));
    }

    #[test]
    fn a_masthead_or_page_title_is_no_heading_of_the_content() {
        let page = Url::parse("https://notes.example.test/ferry/").unwrap();
        for title in [r#"<h2><a href="/">Tin Letters</a></h2>"#, "<h1>Tin Letters</h1>"] {
            let html = format!("<html><body><main><header>{title}</header><p>The long body, with words enough to be the page.</p></main></body></html>");
            let out = super::extract_main_content(&html, &page);
            assert!(out.contains("long body") && !out.contains("Tin Letters"), "{out}");
        }
    }

    #[test]
    fn a_post_is_never_taken_for_a_card_of_another_page() {
        let related = r#"<section><h2>Read next</h2><article class="post"><h3><a href="/tides/">Tides</a></h3><p>A related post.</p></article></section>"#;
        let body = "<p>The long body of this post, with words enough to be the page.</p>";
        for (page, post) in [
            ("https://notes.example.test/ferry/index.html", format!(r#"<h2><a href="/ferry/">The ferry</a></h2>{body}"#)),
            ("https://notes.example.test/caf%C3%A9/", format!(r#"<h2><a href="/caf%c3%a9/">The café</a></h2>{body}"#)),
            ("https://notes.example.test/ferry/", format!(r#"<header><h1>The ferry</h1></header><h2><a href="/harbour/">After the harbour</a></h2>{body}"#)),
            ("https://notes.example.test/ferry/", r#"<a href="/harbour/"><img src="/ferry.png"></a>"#.to_string()),
        ] {
            let html = format!("<html><body><main><article class=\"post\">{post}</article>{related}</main></body></html>");
            let out = super::extract_main_content(&html, &Url::parse(page).unwrap());
            assert!(!out.contains("related post") && (out.contains("long body") || out.contains("ferry.png")), "{page}: {out}");
        }
    }

    #[test]
    fn extracts_role_article_when_no_article_tag() {
        let html = r#"<html><body>
            <div role="article">
              <p>The body.</p>
            </div>
        </body></html>"#;
        let inner = extract_main_content(html);
        assert!(inner.contains("The body"));
    }

    #[test]
    fn extracts_main_when_no_article() {
        let html = r#"<html><body>
            <main>
              <p>Main body of the page.</p>
            </main>
        </body></html>"#;
        let inner = extract_main_content(html);
        assert!(inner.contains("Main body"));
    }

    #[test]
    fn class_post_content_wins_over_body() {
        let html = r#"<html><body>
            <div class="post-content">
              <p>The real article.</p>
            </div>
            <p>Stray body text.</p>
        </body></html>"#;
        let inner = extract_main_content(html);
        assert!(inner.contains("The real article"));
        // body fallback would include the stray; the higher-priority selector wins.
        // We can't strictly assert exclusion (post-content is inside body) but
        // at minimum the article should be present.
    }

    #[test]
    fn handles_empty_input_gracefully() {
        let inner = extract_main_content("");
        // Should not panic; result is empty or close to it.
        assert!(inner.len() < 100);
    }

    #[test]
    fn score_rewards_paragraphs_and_words() {
        let html = r#"<html><body>
            <article>
              <p>Some sentence with commas, and more, words galore.</p>
              <p>Another paragraph here, with more words to count.</p>
            </article>
        </body></html>"#;
        let doc = Html::parse_document(html);
        let sel = Selector::parse("article").unwrap();
        let el = doc.select(&sel).next().unwrap();
        let s = score_element(&el);
        assert!(s > 20, "expected score > 20, got {}", s);
    }

    #[test]
    fn sibling_articles_keep_every_card() {
        let html = r#"<html><body><h1>Example collection</h1>
            <div class="feed">
              <article><h2><a href="https://notes.example.test/first-light/">First light</a></h2></article>
              <article><h2><a href="https://notes.example.test/second-draft/">Second draft</a></h2></article>
              <article><h2><a href="https://notes.example.test/third-room/">Third room</a></h2></article>
            </div></body></html>"#;
        let inner = extract_main_content(html);
        let pos: Vec<_> = ["First light", "Second draft", "Third room"]
            .iter()
            .map(|t| inner.find(t).unwrap_or_else(|| panic!("{t} missing: {inner}")))
            .collect();
        assert!(pos[0] < pos[1] && pos[1] < pos[2]);
        assert!(inner.contains("notes.example.test/third-room/"));
    }

    #[test]
    fn sibling_articles_sharing_a_class_keep_every_card() {
        let html = r#"<html><body><div class="feed">
              <article class="card card-first"><h2>First light</h2></article>
              <article class="card"><h2>Second draft</h2></article>
              <article class="note card"><h2>Third room</h2></article>
            </div></body></html>"#;
        let inner = extract_main_content(html);
        for title in ["First light", "Second draft", "Third room"] {
            assert!(inner.contains(title), "{title} missing: {inner}");
        }
    }

    #[test]
    fn cards_each_alone_in_a_wrapper_keep_every_card() {
        for (wrapper, tag) in [("div class=\"grid-item\"", "figure"), ("li", "article")] {
            let close = wrapper.split(' ').next().unwrap();
            let card = |title: &str| format!("<{wrapper}><{tag} class=\"post\"><a href=\"/p/\"><img src=\"/p.png\" width=\"400\"></a><h2>{title}</h2></{tag}></{close}>");
            let html = format!("<html><body><main><div class=\"grid\"><{wrapper}></{close}>{}{}{}</div></main></body></html>", card("First light"), card("Second draft, a longer one"), card("Third room"));
            let inner = extract_main_content(&html);
            for title in ["First light", "Second draft", "Third room"] {
                assert!(inner.contains(title), "{title} missing: {inner}");
            }
        }
    }

    #[test]
    fn one_featured_card_is_not_the_page_it_stands_on() {
        let html = r#"<html><body><main>
            <article class="post"><h2><a href="/slow/">The slow accumulation of small decisions, that becomes the whole character of a town</a></h2></article>
            <section><h2><a href="/tag/notes/">Notes</a></h2><ul><li><h3><a href="/market/">Market days</a></h3></li></ul></section>
            </main></body></html>"#;
        let inner = extract_main_content(html);
        assert!(inner.contains("The slow accumulation") && inner.contains("Market days"), "got: {inner}");
    }

    const RELATED: &str = r#"<article class="post"><h3><a href="/market/">Market days</a></h3></article><article class="post"><h3><a href="/ferry/">The last ferry</a></h3></article>"#;

    #[test]
    fn a_footer_under_a_row_of_cards_leaves_only_its_links() {
        let html = format!(r#"<html><body><main><section><h2>Notes</h2><div>{RELATED}</div><footer class="row-footer">Nine in all <a href="/tag/notes/">Show more</a></footer></section>
            <section><h2>Essays</h2><div>{RELATED}</div></section>
            <section><p>About the harbour.</p><footer><a href="/terms/">Terms</a></footer></section></main></body></html>"#);
        let inner = extract_main_content(&html);
        assert!(inner.contains("Show more") && inner.contains("About the harbour"), "got: {inner}");
        assert!(!inner.contains("Nine in all") && !inner.contains("Terms"), "got: {inner}");
    }

    #[test]
    fn an_element_around_some_of_the_cards_is_not_the_page() {
        let html = format!(r#"<html><body><main><article><h2>Notes</h2>{RELATED}</article>
            <section><h2>Essays</h2><article class="post"><h3><a href="/lamp/">The lamp</a></h3></article></section></main></body></html>"#);
        let inner = extract_main_content(&html);
        assert!(inner.contains("Notes") && inner.contains("Essays") && inner.contains("The lamp"), "got: {inner}");
    }

    #[test]
    fn one_row_of_cards_comes_over_without_the_list_controls_around_it() {
        let html = format!(r#"<html><body><main><p>2 posts, newest first</p><div>{RELATED}</div></main></body></html>"#);
        let inner = extract_main_content(&html);
        assert!(inner.contains("Market days") && inner.contains("The last ferry") && !inner.contains("newest first"), "got: {inner}");
    }

    #[test]
    fn rows_of_related_posts_leave_a_post_alone() {
        let html = format!(r#"<html><body><main>
            <article class="post"><h1>This post</h1><p>The prose of this post, which is the page.</p></article>
            <section><h2>More</h2>{RELATED}</section><aside><h2>Popular</h2>{RELATED}</aside></main></body></html>"#);
        let inner = extract_main_content(&html);
        assert!(inner.contains("The prose of this post") && !inner.contains("Market days"), "got: {inner}");
    }

    #[test]
    fn a_one_sentence_post_is_not_outweighed_by_the_related_posts_under_it() {
        let card = |slug: &str, words: &str| format!(r#"<article class="card post"><a href="/{slug}/"><figure><img src="/{slug}.png"></figure><header><h3>{slug}</h3></header><div>{words}</div></a></article>"#);
        let long = "The harbour clock ran slow, the baker opened at the second bell, the ferry waited for the third, ".repeat(6);
        let related = format!("<div><section><h4>Read next</h4></section><div>{}{}{}</div></div>", card("bridges", "Related words."), card("lamps", "Related words."), card("streets", &long));
        for class in ["story post", "story"] {
            for (inside, beside) in [("", related.as_str()), (related.as_str(), "")] {
                let html = format!(r#"<html><body><main><article class="{class}"><header><h1>Tea</h1><p>An excerpt.</p></header><section><p>The clock ran four minutes slow.</p></section>{inside}</article>{beside}</main></body></html>"#);
                let out = super::extract_main_content(&html, &Url::parse("https://notes.example.test/tea/").unwrap());
                assert!(out.contains("four minutes slow"), "{class}: {out}");
                assert!(beside.is_empty() || !out.contains("Related words"), "{class}: {out}");
            }
        }
    }

    #[test]
    fn an_introduction_in_an_article_does_not_hide_the_posts_of_a_list_page() {
        let card = |slug: &str| format!(r#"<article class="post"><h2><a href="/{slug}/">{slug}</a></h2><p>Words about {slug}, with some more of them, so that it weighs enough.</p></article>"#);
        for (page, intro) in [("", "<h1>Welcome</h1><p>Hello.</p>"), ("tag/notes/", "<header><h1>Notes</h1><p>Short pieces.</p></header>")] {
            let html = format!("<html><body><main><article>{intro}</article><div>{}{}{}</div></main></body></html>", card("bridges"), card("lamps"), card("streets"));
            let out = super::extract_main_content(&html, &Url::parse(&format!("https://notes.example.test/{page}")).unwrap());
            assert!(["bridges", "lamps", "streets"].iter().all(|slug| out.contains(&format!("about {slug}"))), "{page}: {out}");
        }
    }

    #[test]
    fn text_beside_one_row_of_cards_stays_the_page() {
        let prose = "A page about the harbour and the people who keep it, long enough to be read as the page. ".repeat(12);
        let html = format!(r#"<html><body><main><div><h1>About</h1><p>{prose}</p></div><section>{RELATED}</section></main></body></html>"#);
        assert!(extract_main_content(&html).contains("people who keep it"));
    }

    #[test]
    fn a_post_whose_title_links_to_itself_stays_the_page() {
        let html = r#"<html><body><main>
            <article class="post"><h1><a href="/here">This post</a></h1><p>The prose of this post, which is the page.</p></article>
            <section><h2><a href="/market/">Market days</a></h2></section></main></body></html>"#;
        let inner = extract_main_content(html);
        assert!(inner.contains("The prose of this post") && !inner.contains("Market days"), "got: {inner}");
    }

    #[test]
    fn post_beside_one_unrelated_article_card_stays_the_post() {
        let html = r#"<html><body><div class="wrap">
            <article class="post"><p>The prose of this post, which is the page.</p></article>
            <article><p>Unrelated card text.</p></article></div></body></html>"#;
        let inner = extract_main_content(html);
        assert!(inner.contains("The prose of this post"));
        assert!(!inner.contains("Unrelated card"), "got: {inner}");
    }

    #[test]
    fn single_article_with_nested_article_is_unchanged() {
        let html = r#"<html><body><div class="wrap">
            <article><p>Only the prose of this post.</p>
              <div><article><p>Quoted card.</p></article><article><p>Another.</p></article></div>
            </article><p>Outside text.</p></div></body></html>"#;
        let inner = extract_main_content(html);
        assert!(inner.contains("Only the prose"));
        assert!(!inner.contains("Outside text"), "got: {inner}");
    }

    // ---- empty anchors -----------------------------------------------

    #[test]
    fn empty_decorative_anchor_is_dropped() {
        // A JS-filled thumbnail slot: the image never lands in the static
        // HTML, so the anchor renders no text and has no img/picture/svg/
        // video descendant either.
        let html = r#"<html><body>
            <article>
              <a class="event-thumbnail" href="https://example.test/events/1"></a>
              <p>Event title survives.</p>
            </article>
        </body></html>"#;
        let inner = extract_main_content(html);
        assert!(
            !inner.contains("event-thumbnail"),
            "empty decorative anchor should be dropped: {inner}"
        );
        assert!(inner.contains("Event title survives"));

        let md = crate::vault::import::widgets::html_to_markdown(&inner).unwrap();
        assert!(
            !md.contains("[](https://example.test/events/1)"),
            "no bare empty link should reach the markdown: {md}"
        );
    }

    #[test]
    fn empty_heading_permalink_is_dropped_not_labelled() {
        let html = r##"<html><body>
            <article>
              <h2 id="setup">Setup<a class="anchor" href="#setup" aria-label="Permalink to this section"></a></h2>
              <p>Some text to satisfy the content scorer here.</p>
            </article>
        </body></html>"##;
        let inner = extract_main_content(html);
        let md = crate::vault::import::widgets::html_to_markdown(&inner).unwrap();
        assert!(md.contains("## Setup"), "got: {md}");
        assert!(!md.contains("Permalink"), "got: {md}");
    }

    #[test]
    fn aria_label_icon_anchor_becomes_labelled_link() {
        // An icon-font control: no visible text node, but `aria-label`
        // names what it does. htmd itself never reads `aria-label`, so
        // without this pass the link becomes bare `[](url)`.
        let html = r#"<html><body>
            <article>
              <p>Some text to satisfy the content scorer here.</p>
              <a class="icon-search" href="https://example.test/search" aria-label="Search"></a>
            </article>
        </body></html>"#;
        let inner = extract_main_content(html);
        let md = crate::vault::import::widgets::html_to_markdown(&inner).unwrap();
        assert!(
            md.contains("[Search](https://example.test/search)"),
            "got: {md}"
        );
    }

    /// A post card laid over by an empty link named with the card's own title:
    /// the title is shown once, as the link.
    #[test]
    fn an_empty_link_over_a_card_links_the_cards_heading() {
        let card = |n: &str| {
            format!(
                r#"<article class="feed"><div class="feed-image"><img src="/{n}.jpg" alt="Notes on {n}"></div><div class="feed-wrapper"><h2 class="feed-title">Notes on <em>{n}</em></h2><div class="feed-excerpt">Issue {n}, five minutes of reading.</div></div><a class="u-permalink" href="/notes-{n}/" aria-label="Notes on  {n}"></a></article>"#
            )
        };
        let md = extract_md(&format!("{}{}{}", card("one"), card("two"), card("three")));
        for n in ["one", "two", "three"] {
            assert!(md.contains(&format!("## [Notes on *{n}*](/notes-{n}/)")), "{md}");
            assert_eq!(md.matches(&format!("(/notes-{n}/)")).count(), 1, "{md}");
        }
    }

    /// A button holding its label twice, once per screen size, is one link
    /// with one label.
    #[test]
    fn a_button_labelled_once_per_screen_size_is_one_link() {
        let md = extract_md(
            r#"<div class="smp-button"><div class="is-content has-xs"><a href="https://forms.example.test/inquiry" target="_blank"><div data-content-for="xl"><div class="inner">project inquiry</div></div><div data-content-for="xs"><div class="inner">project inquiry</div></div></a></div></div>"#,
        );
        assert!(md.contains("[project inquiry](https://forms.example.test/inquiry)"), "{md}");
        assert_eq!(md.matches("project inquiry").count(), 1, "{md}");
    }

    /// A block written only for small screens is the only copy of its text.
    #[test]
    fn a_lone_small_screen_block_keeps_its_text() {
        let md = extract_md(r#"<div><div data-content-for="xs"><p>Only on phones</p></div></div>"#);
        assert!(md.contains("Only on phones"), "{md}");
    }

    fn extract_md(body: &str) -> String {
        let html = format!(
            "<html><body><article><p>Some text to satisfy the content scorer here.</p>{body}</article></body></html>"
        );
        crate::vault::import::widgets::html_to_markdown(&extract_main_content(&html)).unwrap()
    }

    #[test]
    fn query_only_image_anchors_unwrap_to_bare_images() {
        let md = extract_md(
            r#"<a href="?itemId=abc123"><img src="https://gallery.example/a.jpg" alt="A"></a>
               <a href=" ?itemId=def456 "><img src="https://gallery.example/b.jpg" alt="B"></a>"#,
        );
        assert!(md.contains("![A|](https://gallery.example/a.jpg)"), "got: {md}");
        assert!(md.contains("![B|](https://gallery.example/b.jpg)"), "got: {md}");
        assert!(!md.contains("[!["), "images must not be wrapped: {md}");
        assert!(!md.contains("itemId"), "got: {md}");
    }

    #[test]
    fn query_only_text_anchor_becomes_plain_text() {
        let md = extract_md(r#"<p><a href="?category=dance">Dance</a></p>"#);
        assert!(md.contains("Dance"), "got: {md}");
        assert!(!md.contains("[Dance]"), "got: {md}");
        assert!(!md.contains("category"), "got: {md}");
    }

    #[test]
    fn empty_href_anchor_becomes_plain_text() {
        let md = extract_md(r#"<p><a href="">bare</a></p>"#);
        assert!(md.contains("bare"), "got: {md}");
        assert!(!md.contains("[bare]"), "got: {md}");
    }

    #[test]
    fn fragment_and_path_anchors_keep_their_links() {
        let md = extract_md(
            r##"<p><a href="#top">Top</a> <a href="/work/dance">Dance</a></p>"##,
        );
        assert!(md.contains("[Top](#top)"), "got: {md}");
        assert!(md.contains("[Dance](/work/dance)"), "got: {md}");
    }

    #[test]
    fn named_fragment_anchor_is_not_turned_into_junk() {
        // No `href` — a jump target, not a link. Must never be touched by
        // the empty-anchor pass (it has no href, so it never matches
        // `a[href]`), and must never turn into stray `[]` markdown.
        let html = r#"<html><body>
            <article>
              <a id="section-2"></a>
              <p>Section two body text.</p>
            </article>
        </body></html>"#;
        let inner = extract_main_content(html);
        assert!(
            inner.contains(r#"id="section-2""#),
            "fragment target must survive untouched: {inner}"
        );
        let md = crate::vault::import::widgets::html_to_markdown(&inner).unwrap();
        assert!(!md.contains("[]"), "got: {md}");
        assert!(md.contains("Section two body text"));
    }

    #[test]
    fn anchor_around_lazy_image_survives_with_its_image() {
        // The lazy-src promotion in `strip_clutter` runs before the
        // empty-anchor pass (both are part of `extract_main_content`), so
        // by the time we check for a media descendant, the `<img>` is
        // already there regardless of promotion order — but this pins the
        // end-to-end behavior: the anchor must not be dropped, and the
        // image must survive with it.
        let html = r#"<html><body>
            <article>
              <p>Gallery page with enough prose for the scorer.</p>
              <a href="https://example.test/gallery/1">
                <img data-src="https://example.test/img/1.jpg" alt="Gallery photo">
              </a>
            </article>
        </body></html>"#;
        let inner = extract_main_content(html);
        let md = crate::vault::import::widgets::html_to_markdown(&inner).unwrap();
        assert!(
            md.contains("[![Gallery photo|](https://example.test/img/1.jpg)](https://example.test/gallery/1)"),
            "got: {md}"
        );
    }

    #[test]
    fn aria_label_special_chars_reach_markdown_unescaped() {
        // The label becomes a `Node::Text`, which html5ever escapes on
        // serialization like any other text node (`&` -> `&amp;`, etc.).
        // htmd must decode that back to the literal character rather than
        // leaving markup or a double-escaped entity in the markdown.
        let html = r#"<html><body>
            <article>
              <p>Some text to satisfy the content scorer here.</p>
              <a class="icon-tips" href="https://example.test/tips" aria-label="Tips &amp; Tricks &lt;3"></a>
            </article>
        </body></html>"#;
        let inner = extract_main_content(html);
        let md = crate::vault::import::widgets::html_to_markdown(&inner).unwrap();
        assert!(
            md.contains("[Tips & Tricks <3](https://example.test/tips)"),
            "got: {md}"
        );
        assert!(!md.contains("&amp;"), "got: {md}");
    }

    #[test]
    fn each_anchors_fate_is_independent_of_its_neighbors() {
        // Five anchors in a row, interleaved Drop/Keep/Label/Keep/Drop, two
        // of them sharing a class name across a Drop/Label boundary. The
        // old two-pass design replayed decisions positionally, by the order
        // a second, independent lol_html parse happened to walk them; a
        // single off-by-one there would shift every later decision onto the
        // wrong anchor. Deciding on the parsed tree instead keys each
        // decision to its own node id, so there is no sequence to shift —
        // this pins that every anchor still gets exactly its own fate.
        let html = r#"<html><body>
            <article>
              <p>Enough prose for the scorer to pick this container.</p>
              <a class="icon" href="https://example.test/1"></a>
              <a href="https://example.test/2">Second link text</a>
              <a class="icon" href="https://example.test/3" aria-label="Third"></a>
              <a href="https://example.test/4"><img src="https://example.test/i4.jpg" alt="Fourth"></a>
              <a class="icon" href="https://example.test/5"></a>
            </article>
        </body></html>"#;
        let inner = extract_main_content(html);
        let md = crate::vault::import::widgets::html_to_markdown(&inner).unwrap();
        assert!(!md.contains("example.test/1"), "1 should be dropped: {md}");
        assert!(
            md.contains("[Second link text](https://example.test/2)"),
            "2 should keep its own text: {md}"
        );
        assert!(
            md.contains("[Third](https://example.test/3)"),
            "3 should get its own label: {md}"
        );
        assert!(
            md.contains("[![Fourth|](https://example.test/i4.jpg)](https://example.test/4)"),
            "4 should keep its own image: {md}"
        );
        assert!(!md.contains("example.test/5"), "5 should be dropped: {md}");
    }

    use crate::vault::import::scrape::converter::extract_article_with_snapshot;

    /// `address` encoded with key 0x4f, as the CDN writes it.
    fn encode(address: &str) -> String {
        let key = 0x4fu8;
        std::iter::once(key).chain(address.bytes().map(|b| b ^ key)).map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn decodes_the_xor_encoding() {
        assert_eq!(email_protection::decode(&encode("hello@example.test")).as_deref(), Some("hello@example.test"));
    }

    #[test]
    fn a_non_hex_character_is_not_an_encoding() {
        let mut hex = encode("hello@example.test");
        hex.replace_range(6..7, "z");
        assert_eq!(email_protection::decode(&hex), None);
    }

    #[test]
    fn an_odd_length_is_not_an_encoding() {
        let hex = encode("hello@example.test");
        assert_eq!(email_protection::decode(&hex[..hex.len() - 1]), None);
    }

    #[test]
    fn decode_refuses_a_value_that_is_not_one_plausible_address() {
        for address in ["a@b@example.test", "hello world@example.test", "<hello@example.test>", "no-at-sign"] {
            assert_eq!(email_protection::decode(&encode(address)), None, "{address}");
        }
    }

    #[test]
    fn an_obfuscated_address_on_the_link_itself_imports_as_a_mailto_link() {
        let hex = encode("hello@example.test");
        let html = format!(
            "<html><body><article><p>Write to <a href=\"https://example.test/contact\" data-cfemail=\"{hex}\">\
             [email&#160;protected]</a> for the Example Node, long enough to be extracted as content by the scorer.</p>\
             </article></body></html>"
        );

        let md = extract_article_with_snapshot(&html, None, None, "https://example.test/").markdown;

        assert!(md.contains("[hello@example.test](mailto:hello@example.test)"), "{md}");
    }

    #[test]
    fn a_protected_link_and_address_import_as_a_mailto_link_and_the_visible_address() {
        let hex = encode("hello@example.test");
        let html = format!(
            "<html><body><article><p>Write to <a href=\"/cdn-cgi/l/email-protection#{hex}\">\
             <span class=\"__cf_email__\" data-cfemail=\"{hex}\">[email&#160;protected]</span></a> \
             for the Example Node, long enough to be extracted as content by the scorer.</p>\
             <p>Or <span class=\"__cf_email__\" data-cfemail=\"{hex}\">[email&#160;protected]</span>.</p></article></body></html>"
        );

        let md = extract_article_with_snapshot(&html, None, None, "https://example.test/").markdown;

        assert!(md.contains("[hello@example.test](mailto:hello@example.test)"), "{md}");
        assert!(md.contains("Or hello@example.test."), "{md}");
        assert!(!md.contains("cdn-cgi") && !md.contains("protected"), "{md}");
    }
}
