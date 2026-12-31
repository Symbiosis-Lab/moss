//! A site's look as its own stylesheets state it: fonts, colours, the type
//! scale and the measure. Pure: the stylesheets arrive already fetched, in the
//! home page's document order.
//!
//! A small cascade, not a layout engine. Each named element (the home page's
//! body; a post's title and section headings, an inline link and a date, read
//! from the home page when the crawl found no post; a code sample)
//! takes the declarations of every rule whose selector matches it, by
//! scraper's own matcher. Inherited properties come from the nearest ancestor
//! that states them, `var()` resolves through the custom properties the
//! element inherits, and `rem`, `em` and `%` resolve against the sizes the
//! stylesheets set. `@media (prefers-color-scheme: dark)` is the dark variant;
//! a rule under a px `min-width`/`max-width` query applies only where the
//! cascade is given a width (the title is read at two widths), and a rule under any
//! other condition is kept apart, as opaque, and never applies. Three limits are deliberate:
//! document order decides within each priority (no specificity), and the only
//! shorthands read are `font` and a single-colour `background`.

use std::collections::{HashMap, HashSet};

use scraper::{ElementRef, Html, Selector};
use url::Url;

use super::facts::sel;
use super::super::extractor::post_groups::{self, card_links, GroupRow, POST_CARD};
use crate::build::components::color_extract::{colour, Rgba};
use moss_core::css::{declarations_with_priority, split_top_level, strip_comments, style_rules};
use crate::build::theme_lint::{weight_of, ROOT_PX};

/// The browser's own defaults that change a fact when a site leaves them alone.
const USER_AGENT_SHEET: &str =
    "h1, h2, h3, h4, h5, h6 { font-weight: bold } code, kbd, pre, samp { font-family: monospace } a { color: #0000ee }";

/// How deep a `var()` chain is followed, which also ends a cycle.
const MAX_VAR_DEPTH: usize = 8;

/// One stylesheet of the home page and the address its `url()`s resolve against.
pub(crate) struct Sheet {
    pub css: String,
    pub base: Url,
}

/// The colours of one scheme.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Colours {
    pub text: Option<Rgba>,
    pub background: Option<Rgba>,
    pub link: Option<Rgba>,
    /// A root custom property the site names as its accent (`--ghost-accent-color`).
    pub accent: Option<Rgba>,
    /// The colour of a date, when it differs from the text.
    pub muted: Option<Rgba>,
}

/// The first family of a stack, unquoted, and the stack's generic family
/// (`sans-serif`, `serif`, `monospace`, lowercase) when it names one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Family {
    pub name: String,
    pub generic: Option<String>,
}

/// One `@font-face` of the source, its file chosen (WOFF2 when offered).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FontFace {
    pub family: String,
    /// Every descriptor but `font-family` and `src`, as written.
    pub descriptors: Vec<(String, String)>,
    pub source: String,
    pub format: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct StyleFacts {
    pub body_family: Option<Family>,
    pub heading_family: Option<Family>,
    pub mono_family: Option<Family>,
    /// The reading paragraph's family, only when it is not the body's.
    pub reading_family: Option<Family>,
    pub light: Colours,
    /// `None` when the source has no dark scheme.
    pub dark: Option<Colours>,
    /// The size of a paragraph of running text.
    pub base_size_px: Option<f32>,
    /// That paragraph's line height, as a multiple of its size.
    pub line_height: Option<f32>,
    pub heading_weight: Option<u16>,
    /// The nearest `max-width` around the section heading.
    pub content_width_px: Option<f32>,
    pub unknown_track: bool,
    pub grid_feed: bool,
    /// Post title styles at phone and desktop widths.
    pub title: [Title; 2],
    pub home_heading: [Title; 2],
    pub font_faces: Vec<FontFace>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Title {
    pub size: Option<f32>,
    pub leading: Option<f32>,
    pub tracking: Option<f32>,
    pub align: Option<&'static str>,
}

pub(super) struct Rule {
    pub(super) selectors: Vec<Selector>,
    pub(super) declarations: Vec<(String, String, bool)>,
    pub(super) gate: Gate,
}

/// What a rule's `@media` and `@layer` conditions let it apply to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Gate {
    Always,
    /// Only the dark scheme.
    Dark,
    /// Viewports from `min` to `max` px wide, both ends included.
    Width { min: f32, max: f32 },
    /// A condition the reader does not evaluate.
    Opaque,
}

/// `post` is a page of the same site whose text holds a link, where a theme's
/// reading styles (the measure, link colour, headings in the text) show.
pub(crate) fn read(html: &str, post: Option<&str>, sheets: &[Sheet], listed: Option<(&str, &HashSet<String>)>) -> StyleFacts {
    let Some((rules, font_faces)) = page_rules(sheets) else { return StyleFacts::default() };
    let doc = Html::parse_document(html);
    let post = post.map(Html::parse_document);
    let text = post.as_ref().unwrap_or(&doc);
    let Some(body) = first(&doc, "body") else { return StyleFacts::default() };
    // Without an h1, the title heading is an entry's: the first h2 or h3 that is a link.
    let is_link = |h: &ElementRef| h.select(&sel("a[href]")).next().is_some() || h.ancestors().filter_map(ElementRef::wrap).any(|a| a.value().name() == "a");
    let title = first(text, "h1").or_else(|| text.select(&sel("h2, h3")).find(is_link));
    let section = first(text, "h2").or_else(|| first(text, "h3"));
    let link = text_link(text, TEXT_LINK).or_else(|| text_link(text, "a[href]"));
    let code = first(text, "code").or_else(|| first(&doc, "code"));
    let date = first(text, "time");

    let light = Cascade { rules: &rules, dark: false, width: None };
    let home_heading = first(&doc, "main smp-section[data-layout=fluid] smp-content h1[data-font-size-xl]");
    let heading = title.or(home_heading).map(|t| light.style(t));
    let home_heading = std::array::from_fn(|i| {
        let Some(h) = home_heading else { return Title::default() };
        let style = Cascade { width: Some(super::headings::WIDTHS[i]), ..light }.style(h);
        let suffix = ["xs", "xl"][i];
        let length = |name| length_px(h.value().attr(&format!("data-{name}-{suffix}"))?, None, style.root_px);
        let size = length("font-size").filter(|px| (10.0..=200.0).contains(px));
        let leading = size.and_then(|px| Some(length("line-height")? / px)).filter(|n| (0.8..=2.0).contains(n));
        Title { size, leading, tracking: style.tracking(size), align: None }
    });
    let body_chain = light.chain(body);
    let body_style = body_chain.last().expect("a chain ends at its element");
    let titles = super::headings::WIDTHS.map(|width| {
        let Some(h) = title.filter(|t| t.value().name() == "h1" && post.is_some()) else { return Title::default() };
        let style = Cascade { width: Some(width), ..light }.style(h);
        let size = style.own.get("font-size").and_then(|v| style.font_px.or_else(|| fluid_size(v, style.root_px, width)))
            .filter(|px| (10.0..=200.0).contains(px));
        let relative = |v: &str| Some(length_px(v, size, style.root_px)? / size?);
        let leading = style.own.get("line-height").and_then(|v| v.parse().ok().or_else(|| relative(v)))
            .filter(|n| (0.8..=2.0).contains(n));
        let align = ["center", "left", "right", "start", "end"].into_iter()
            .find(|a| style.inherited.get("text-align").map(String::as_str) == Some(*a));
        Title { size, leading, tracking: style.tracking(size), align }
    });
    // The reading size and leading are those of the paragraph holding the text
    // link, else the body's: a home page's card blurbs and tags are no reading text.
    let paragraph = link.and_then(|a| a.ancestors().filter_map(ElementRef::wrap).find(|e| matches!(e.value().name(), "p" | "li")));
    let reading_path = paragraph.or(section).map(|el| light.chain(el)).unwrap_or_default();
    let reading = paragraph.and_then(|_| reading_path.last()).unwrap_or(body_style);
    let measure = reading_width(&reading_path, paragraph.is_some());
    let line_height = reading.inherited.get("line-height").and_then(|v| match v.strip_suffix("px") {
        Some(px) => px.parse::<f32>().ok().zip(reading.font_px).map(|(px, size)| px / size),
        None => v.parse().ok(),
    });
    let colours = |cascade: &Cascade| {
        let chain = cascade.chain(body);
        let (root, body) = (&chain[0], chain.last().expect("non-empty"));
        let colour_of = |el: Option<ElementRef>| el.and_then(|e| cascade.style(e).inherited.get("color").and_then(|c| colour(c)));
        let text = body.inherited.get("color").and_then(|c| colour(c));
        let background = [body, root].into_iter().find_map(|s| s.own.get("background-color").and_then(|c| colour(c)).filter(|c| c.alpha > 0.0));
        // Of the root properties a site names its accent, the one its rules use most.
        let uses = |name: &str| rules.iter().flat_map(|r| &r.declarations).filter(|(_, v, _)| v.contains(&format!("var({name}"))).count();
        let mut names: Vec<(usize, &String)> = root.inherited.keys().filter(|k| k.starts_with("--") && k.contains("accent")).map(|k| (uses(k), k)).collect();
        names.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        let accent = names.into_iter().find_map(|(_, k)| colour(&root.inherited[k]));
        let muted = colour_of(date).filter(|m| Some(m) != text.as_ref());
        Colours { text, background, link: colour_of(link), accent, muted }
    };
    let light_colours = colours(&light);
    let dark_colours = colours(&Cascade { rules: &rules, dark: true, width: None });
    let body_family = body_style.inherited.get("font-family").and_then(|f| family(f));
    let reading_family = paragraph
        .and_then(|_| reading.inherited.get("font-family"))
        .and_then(|f| family(f))
        .filter(|r| body_family.as_ref().is_none_or(|b| !b.name.eq_ignore_ascii_case(&r.name)));
    StyleFacts {
        body_family,
        reading_family,
        heading_family: heading.as_ref().and_then(|h| h.inherited.get("font-family")).and_then(|f| family(f)),
        mono_family: code.map(|c| light.style(c)).and_then(|c| c.inherited.get("font-family").and_then(|f| family(f))),
        base_size_px: reading.font_px,
        line_height,
        heading_weight: heading.as_ref().and_then(|h| h.inherited.get("font-weight")).and_then(|w| weight_of(w)),
        title: titles,
        home_heading,
        grid_feed: listed.is_some_and(|(url, links)| grid_feed(&doc, &Cascade { width: Some(super::headings::WIDTHS[1]), ..light }, url, links)),
        content_width_px: measure.unwrap_or_default(),
        unknown_track: measure.is_err(),
        dark: (dark_colours != light_colours).then_some(dark_colours),
        light: light_colours,
        font_faces,
    }
}

/// Every rule a page is drawn by, the browser's first. `None` for a page with
/// no stylesheet of its own: it shows the browser's look, not a design.
fn page_rules(sheets: &[Sheet]) -> Option<(Vec<Rule>, Vec<FontFace>)> {
    let (mut author, font_faces) = collect(sheets.iter());
    author.retain(|r| !matches!(r.gate, Gate::Opaque));
    if author.is_empty() { return None; }
    let user_agent = Sheet { css: USER_AGENT_SHEET.to_string(), base: Url::parse("about:blank").expect("static url") };
    Some((collect(std::iter::once(&user_agent)).0.into_iter().chain(author).collect(), font_faces))
}

/// The groups of posts `html` shows beside each other on a wide screen: each
/// alone in its own child of one grid.
pub(super) fn group_rows(html: &str, url: &str, sheets: &[Sheet]) -> Vec<GroupRow> {
    let (Some((rules, _)), Ok(base)) = (page_rules(sheets), Url::parse(url)) else { return Vec::new() };
    let desktop = Cascade { rules: &rules, dark: false, width: Some(super::headings::WIDTHS[1]) };
    let doc = Html::parse_document(html);
    let groups = post_groups::read(&doc, &base);
    let holds = |cell: ElementRef, id| doc.tree.get(id).is_some_and(|node| node.ancestors().any(|above| above.id() == cell.id()));
    // The one group in `cell`, if all of it is there and nothing of another is.
    let alone_in = |cell: ElementRef| {
        let mut inside = groups.iter().enumerate().filter(|(_, group)| group.nodes().any(|id| holds(cell, id)));
        let (at, group) = inside.next()?;
        (inside.next().is_none() && group.nodes().all(|id| holds(cell, id))).then_some(at)
    };
    let mut rows = Vec::new();
    let mut at = 0;
    while let Some(group) = groups.get(at) {
        let row = doc.tree.get(group.cards[0].node).into_iter().flat_map(|card| card.ancestors()).filter_map(ElementRef::wrap).find_map(|grid| {
            let cells: Vec<ElementRef> = grid.child_elements().collect();
            if cells.len() < 2 { return None; }
            let held: Vec<usize> = cells.iter().map(|cell| alone_in(*cell)).collect::<Option<_>>()?;
            let tracks = grid_tracks(&desktop.style(grid))?;
            let plain = cells.iter().all(|cell| column_span(&desktop.style(*cell)) == Some(1));
            (tracks > 1 && plain && held.iter().copied().eq(at..at + held.len())).then(|| (held.len(), tracks))
        });
        let Some((held, tracks)) = row else { at += 1; continue };
        rows.push(GroupRow { groups: groups[at..at + held].iter().map(|group| group.key()).collect(), columns: held.min(tracks).min(4) });
        at += held;
    }
    rows
}

/// How many columns a grid has. `None` for an element that is no grid.
fn grid_tracks(style: &Computed) -> Option<usize> {
    if !matches!(style.own.get("display").map(String::as_str), Some("grid" | "inline-grid")) { return None; }
    style.own.get("grid-template-columns").map(|columns| track_count(columns))
}

/// The columns a grid's child takes up. A named track, unlike a span, fixes it
/// in one place.
fn column_span(style: &Computed) -> Option<usize> {
    match style.own.get("grid-column").map(|v| v.trim()) {
        None | Some("auto") => Some(1),
        Some(value) => value.strip_prefix("span ").and_then(|n| n.trim().parse().ok()),
    }
}

/// Follow the cards selected for the list. Another section can have its
/// own layout, and a multi-track canvas can stack every post in one track.
fn grid_feed(doc: &Html, desktop: &Cascade, url: &str, links: &HashSet<String>) -> bool {
    let Ok(base) = Url::parse(url) else { return false };
    let mut feed = None;
    let mut narrowest = usize::MAX;
    let mut found = HashSet::new();
    for card in doc.select(&POST_CARD) {
        let Some(link) = card_links(card, &base).into_iter().find(|link| links.contains(link)) else { continue };
        let Some(parent) = card.parent().and_then(ElementRef::wrap) else { return false };
        if feed.is_some_and(|other| other != parent) { return false; }
        // A full-width lead can precede narrower cards.
        if let Some(n) = column_span(&desktop.style(card)).filter(|n| *n > 0) { narrowest = narrowest.min(n); }
        feed = Some(parent);
        found.insert(link);
    }
    let Some(feed) = feed.filter(|_| found.len() == links.len()) else { return false };
    grid_tracks(&desktop.style(feed)).is_some_and(|tracks| tracks > narrowest)
}

fn track_count(columns: &str) -> usize {
    split_top_level(columns, ' ').into_iter()
        .filter(|word| !word.is_empty() && !word.starts_with('['))
        .map(|word| match word.strip_prefix("repeat(").and_then(|r| r.split_once(',')) {
            Some((n, _)) if matches!(n.trim(), "auto-fill" | "auto-fit") => usize::MAX,
            Some((n, _)) => n.trim().parse().unwrap_or(1),
            None => 1,
        })
        .fold(0, usize::saturating_add)
}

/// A grid's outer maximum can include sidebars. Only the track bounded by
/// the reading element's own lines gives its measure.
fn reading_width(path: &[Computed], has_paragraph: bool) -> Result<Option<f32>, ()> {
    for (at, parent) in path.iter().enumerate().rev() {
        let px = |v: &str| length_px(v, parent.font_px, parent.root_px).filter(|n| n.is_finite() && *n > 0.0);
        if let Some(columns) = parent.own.get("grid-template-columns").filter(|columns| has_paragraph && at + 1 < path.len() && track_count(columns) > 1) {
            let column = path[at + 1].own.get("grid-column").ok_or(())?.trim();
            let (start, end) = match column.split_once('/') {
                Some((a, b)) => (format!("[{}]", a.trim()), format!("[{}]", b.trim())),
                None => (format!("[{column}-start]"), format!("[{column}-end]")),
            };
            let (_, rest) = columns.split_once(&start).ok_or(())?;
            let (track, _) = rest.split_once(&end).ok_or(())?;
            let track = track.trim();
            let width = if let Some(inner) = track.strip_prefix("min(").and_then(|v| v.strip_suffix(')')) {
                let parts = split_top_level(inner, ',');
                match parts.as_slice() {
                    [a, b] if b.trim().starts_with("100%") => px(a),
                    [a, b] if a.trim().starts_with("100%") => px(b),
                    _ => None,
                }
            } else { px(track) };
            return width.map(Some).ok_or(());
        }
        if let Some(width) = parent.own.get("max-width").and_then(|w| px(w)) {
            return Ok(Some(width));
        }
    }
    Ok(None)
}

fn fluid_size(size: &str, root: Option<f32>, width: f32) -> Option<f32> {
    let (size, factor) = match size.strip_prefix("calc(").and_then(|v| v.strip_suffix(')')) {
        Some(expr) => match expr.rsplit_once('*') {
            Some((value, scale)) => (value.trim(), scale.trim().parse::<f32>().ok()?),
            None => (expr.trim(), 1.0),
        },
        None => (size, 1.0),
    };
    let px = |v: &str| {
        let v = v.trim();
        length_px(v, None, root).or_else(|| Some(v.strip_suffix("vw")?.parse::<f32>().ok()? * width / 100.0))
    };
    let Some(args) = size.strip_prefix("clamp(").and_then(|v| v.strip_suffix(')')) else { return Some(px(size)? * factor) };
    let parts = split_top_level(args, ',');
    let [low, value, high] = parts.as_slice() else { return None };
    let preferred = match value.split_once('+') {
        Some((a, b)) => px(a)? + px(b)?,
        None => px(value)?,
    };
    Some(preferred.min(px(high)?).max(px(low)?) * factor)
}

/// A link inside a paragraph or list item: one in a page's running text.
const TEXT_LINK: &str = "p a[href], li a[href]";

/// The first `css` link outside the page's header, nav and footer, skipping
/// in-page links (a skip link).
fn text_link<'a>(doc: &'a Html, css: &str) -> Option<ElementRef<'a>> {
    let in_chrome = |a: &ElementRef| a.ancestors().filter_map(ElementRef::wrap).any(|e| matches!(e.value().name(), "nav" | "header" | "footer"));
    doc.select(&sel(css)).find(|a| !in_chrome(a) && !a.value().attr("href").unwrap_or_default().starts_with('#'))
}

/// Whether a page's text holds a link: a page that shows the reading styles.
pub(crate) fn has_text_link(html: &str) -> bool {
    text_link(&Html::parse_document(html), TEXT_LINK).is_some()
}

fn first<'a>(doc: &'a Html, css: &str) -> Option<ElementRef<'a>> {
    doc.select(&sel(css)).next()
}

pub(super) fn collect<'s>(sheets: impl Iterator<Item = &'s Sheet>) -> (Vec<Rule>, Vec<FontFace>) {
    let (mut rules, mut faces) = (Vec::new(), Vec::new());
    for sheet in sheets {
        let css = strip_comments(&sheet.css);
        for rule in style_rules(&css) {
            if rule.prelude.eq_ignore_ascii_case("@font-face") {
                faces.extend(font_face(&rule.declarations(), &sheet.base));
                continue;
            }
            let Some(gate) = gate_of(&rule.conditions) else { continue };
            let selectors: Vec<Selector> = split_top_level(&rule.prelude, ',').into_iter().filter_map(|s| Selector::parse(s).ok()).collect();
            if !selectors.is_empty() {
                let declarations = declarations_with_priority(&rule.declaration_block()).collect();
                rules.push(Rule { selectors, declarations, gate });
            }
        }
    }
    (rules, faces)
}

/// The gate of a rule under `conditions`; `None` for one under `@media print`,
/// which no reader of a page on screen wants.
fn gate_of(conditions: &[&str]) -> Option<Gate> {
    let (mut dark, mut opaque, mut min, mut max) = (false, false, 0.0_f32, f32::INFINITY);
    for condition in conditions {
        let c: String = condition.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
        if c.starts_with("@layer") {
            continue;
        }
        let Some(query) = c.strip_prefix("@media") else {
            opaque = true;
            continue;
        };
        for part in query.split("and") {
            match part.strip_prefix("only").unwrap_or(part) {
                "" | "screen" | "all" => {}
                "print" => return None,
                "(prefers-color-scheme:dark)" => dark = true,
                feature => match width_feature(feature) {
                    Some((true, px)) => min = min.max(px),
                    Some((false, px)) => max = max.min(px),
                    None => opaque = true,
                },
            }
        }
    }
    let ranged = min > 0.0 || max.is_finite();
    Some(match (opaque || (dark && ranged), dark, ranged) {
        (true, ..) => Gate::Opaque,
        (_, true, _) => Gate::Dark,
        (_, _, true) => Gate::Width { min, max },
        _ => Gate::Always,
    })
}

/// `(min-width:992px)` as `(true, 992.0)`; `(max-width:…px)` as `(false, …)`.
fn width_feature(feature: &str) -> Option<(bool, f32)> {
    let (name, value) = feature.strip_prefix('(')?.strip_suffix(')')?.split_once(':')?;
    let px = value.strip_suffix("px")?.parse().ok()?;
    match name {
        "min-width" => Some((true, px)),
        "max-width" => Some((false, px)),
        _ => None,
    }
}

pub(super) const FONT_FORMATS: &[(&str, &str)] = &[("woff2", "woff2"), ("woff", "woff"), ("truetype", "ttf"), ("opentype", "otf")];

fn font_face(declarations: &[(String, String)], base: &Url) -> Option<FontFace> {
    let (mut family, mut chosen, mut descriptors) = (None, None, Vec::new());
    for (p, v) in declarations {
        match p.as_str() {
            "font-family" => family = Some(unquote(v)),
            "src" => {
                // Legacy formats can precede the browser fonts. Request just one file.
                chosen = split_top_level(v, ',').into_iter()
                    .filter_map(|part| Some((base.join(&function_arg(part, "url(")?).ok()?, function_arg(part, "format("))))
                    .min_by_key(|(url, format)| {
                        let ext = url.path().rsplit_once('.').map(|(_, ext)| ext);
                        match FONT_FORMATS.iter().find(|(name, suffix)| format.as_deref() == Some(*name) || ext == Some(*suffix)) {
                            Some(("woff2", _)) => 0,
                            Some(_) => 1,
                            None => 2,
                        }
                    });
            }
            _ => descriptors.push((p.clone(), v.clone())),
        }
    }
    let (source, format) = chosen?;
    Some(FontFace { family: family?, descriptors, source: source.into(), format })
}

/// The unquoted argument of the first `name(` call in `s`.
fn function_arg(s: &str, name: &str) -> Option<String> {
    Some(unquote(s.split_once(name)?.1.split_once(')')?.0))
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches(|c| c == '"' || c == '\'').to_string()
}

fn family(stack: &str) -> Option<Family> {
    let names: Vec<String> = split_top_level(stack, ',').into_iter().map(unquote).collect();
    let name = names.first().filter(|f| !f.is_empty())?.clone();
    let generic = names.iter().rev().map(|n| n.to_ascii_lowercase()).find(|n| matches!(n.as_str(), "sans-serif" | "serif" | "monospace"));
    Some(Family { name, generic })
}

/// A length in px: `px`, `rem` against the root size, `em` and `%` against
/// `em_px`. `None` for anything else (`calc()`, `clamp()`, viewport units) and
/// for a relative length against a size that is itself unknown.
pub(super) fn length_px(value: &str, em_px: Option<f32>, root_px: Option<f32>) -> Option<f32> {
    let v = value.trim();
    let num = |suffix: &str| v.strip_suffix(suffix).and_then(|n| n.trim().parse::<f32>().ok());
    num("px")
        .or_else(|| Some(num("rem")? * root_px?))
        .or_else(|| Some(num("em")? * em_px?))
        .or_else(|| Some(num("%")? * em_px? / 100.0))
}

/// One element's values: the inherited ones (custom properties included) and its own.
#[derive(Clone)]
pub(super) struct Computed {
    inherited: HashMap<String, String>,
    own: HashMap<String, String>,
    /// `None` once a size on the way down is one the reader cannot resolve.
    pub(super) font_px: Option<f32>,
    root_px: Option<f32>,
}

pub(super) struct Cascade<'r> {
    pub(super) rules: &'r [Rule],
    pub(super) dark: bool,
    /// The viewport width the rules under a width query are read at; `None`
    /// applies none of them.
    pub(super) width: Option<f32>,
}

impl Computed {
    fn tracking(&self, size: Option<f32>) -> Option<f32> {
        match self.own.get("letter-spacing")?.as_str() {
            "normal" | "0" => Some(0.0),
            v if !v.ends_with('%') => Some(length_px(v, size, self.root_px)? / size?),
            _ => None,
        }.filter(|n| (-0.1..=0.3).contains(n))
    }
}

impl Cascade<'_> {
    fn applies(&self, gate: Gate) -> bool {
        match gate {
            Gate::Always => true,
            Gate::Dark => self.dark,
            Gate::Width { min, max } => self.width.is_some_and(|w| (min..=max).contains(&w)),
            Gate::Opaque => false,
        }
    }

    pub(super) fn style(&self, el: ElementRef) -> Computed {
        self.chain(el).pop().expect("a chain ends at its element")
    }

    /// The computed values from the root down to `el`.
    fn chain(&self, el: ElementRef) -> Vec<Computed> {
        let mut path: Vec<ElementRef> = el.ancestors().filter_map(ElementRef::wrap).collect();
        path.reverse();
        path.push(el);
        let mut out: Vec<Computed> = Vec::with_capacity(path.len());
        for e in path {
            let parent = out.last().cloned().unwrap_or(Computed { inherited: HashMap::new(), own: HashMap::new(), font_px: Some(ROOT_PX), root_px: Some(ROOT_PX) });
            let mut next = self.step(&parent, e);
            if out.is_empty() {
                next.root_px = next.font_px;
            }
            out.push(next);
        }
        out
    }

    /// Expand shorthands before merging priorities so a later normal shorthand
    /// cannot erase an important longhand.
    pub(super) fn declared(&self, el: ElementRef) -> HashMap<String, String> {
        let (mut normal, mut important) = (HashMap::new(), HashMap::new());
        let style: Vec<_> = el.value().attr("style").into_iter().flat_map(declarations_with_priority).collect();
        let matching = self.rules.iter().filter(|r| self.applies(r.gate) && r.selectors.iter().any(|s| s.matches(&el)));
        for (p, v, priority) in matching.flat_map(|r| r.declarations.iter()).chain(&style) {
            let out = if *priority { &mut important } else { &mut normal };
            match p.as_str() {
                "font" => out.extend(font_shorthand(v)),
                "background" => {
                    out.insert("background-color".to_string(), v.clone());
                }
                _ => {
                    out.insert(p.clone(), v.clone());
                }
            }
        }
        normal.extend(important);
        normal
    }

    fn step(&self, parent: &Computed, el: ElementRef) -> Computed {
        let declared = self.declared(el);
        let mut inherited = parent.inherited.clone();
        for (p, v) in declared.iter().filter(|(p, _)| p.starts_with("--")) {
            inherited.insert(p.clone(), v.clone());
        }
        let customs: Vec<String> = declared.keys().filter(|p| p.starts_with("--")).cloned().collect();
        for p in customs {
            match substitute(&inherited[&p], &inherited, 0) {
                Some(v) => inherited.insert(p, v),
                None => inherited.remove(&p),
            };
        }
        let values: Vec<(String, String)> = declared
            .iter()
            .filter(|(p, _)| !p.starts_with("--"))
            .filter_map(|(p, v)| Some((p.clone(), substitute(v, &inherited, 0)?)))
            .filter(|(_, v)| v != "inherit" && v != "unset")
            .collect();
        let font_size = values.iter().find(|(p, _)| p == "font-size");
        // A size the reader cannot resolve is no fact, not the parent's size.
        let font_px = match font_size {
            Some((_, v)) => length_px(v, parent.font_px, parent.root_px),
            None => parent.font_px,
        };
        let mut own = HashMap::new();
        for (p, v) in values {
            match p.as_str() {
                "line-height" => {
                    own.insert(p.clone(), v.clone());
                    match length_px(&v, font_px, parent.root_px) {
                        Some(px) => inherited.insert(p, format!("{px}px")),
                        None => inherited.insert(p, v),
                    }
                }
                "text-align" | "color" | "font-family" | "font-weight" => inherited.insert(p, v),
                _ => own.insert(p, v),
            };
        }
        Computed { inherited, own, font_px, root_px: parent.root_px }
    }
}

/// `value` with every `var(--x, fallback)` replaced; `None` when one names
/// nothing and has no fallback, which makes the declaration invalid.
fn substitute(value: &str, vars: &HashMap<String, String>, depth: usize) -> Option<String> {
    let Some((head, tail)) = value.split_once("var(") else { return Some(value.to_string()) };
    if depth > MAX_VAR_DEPTH {
        return None;
    }
    let mut open = 1;
    let close = tail.char_indices().find_map(|(i, c)| {
        open += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        (open == 0).then_some(i)
    })?;
    let (inner, rest) = tail.split_at(close);
    let (name, fallback) = inner.split_once(',').map_or((inner, None), |(n, f)| (n, Some(f)));
    let replacement = match vars.get(name.trim()) {
        Some(v) => substitute(v, vars, depth + 1),
        None => fallback.and_then(|f| substitute(f.trim(), vars, depth + 1)),
    }?;
    let rest = substitute(rest.strip_prefix(')').unwrap_or(rest), vars, depth)?;
    Some(format!("{head}{replacement}{rest}"))
}

/// `font: [style] [weight] size[/line-height] family` as its longhands; a
/// keyword (`inherit`) sets all four.
pub(super) fn font_shorthand(value: &str) -> Vec<(String, String)> {
    let longhands = ["font-family", "font-size", "font-weight", "line-height"];
    if !value.contains(' ') {
        return longhands.iter().map(|p| (p.to_string(), value.to_string())).collect();
    }
    let words: Vec<&str> = value.split_whitespace().collect();
    let Some(at) = words.iter().position(|w| w.starts_with(|c: char| c.is_ascii_digit() || c == '.') && !w.chars().all(|c| c.is_ascii_digit())) else {
        return Vec::new();
    };
    let mut out = vec![("font-family".to_string(), words[at + 1..].join(" "))];
    let (size, line) = words[at].split_once('/').map_or((words[at], None), |(s, l)| (s, Some(l)));
    out.push(("font-size".to_string(), size.to_string()));
    out.extend(line.map(|l| ("line-height".to_string(), l.to_string())));
    out.extend(words[..at].iter().find(|w| weight_of(w).is_some()).map(|w| ("font-weight".to_string(), w.to_string())));
    out
}

#[cfg(test)]
#[path = "style_tests.rs"]
mod tests;
