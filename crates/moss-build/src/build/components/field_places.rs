//! A page's declared fields, drawn where their `place` says.
//!
//! The frontmatter holds the fact once; this module turns the typed values
//! into the eyebrow above the title, the subtitle and key figure below it,
//! and the facts list. Text comes from `field_text`, so a value reads in the
//! page's language and typesetting. Pure: page links arrive as a closure.

use crate::build::components::field_text::{datetime_attr, number_text, value_text};
use crate::build::components::child_list;
use crate::build::types::ParsedDocument;
use crate::i18n::Language;
use moss_core::content_graph::ContentGraph;
use moss_core::fields::{in_folders, CardSlot, FieldDecl, FieldKind, LinkTarget, PageFormat, PageLink, Placed, Place, TypedValue};
use moss_core::media::html_escape;
use std::collections::BTreeMap;

/// The markup a page's placed fields draw. `eyebrow` goes above the title;
/// the rest follows it, `subtitle` first and `key_figures` then `facts` after
/// the page's own masthead.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Placements {
    pub eyebrow: String,
    pub subtitle: String,
    pub key_figures: String,
    pub facts: String,
}

impl Placements {
    /// What follows the masthead: key figures, then the facts list.
    pub fn after_masthead(&self) -> String {
        format!("{}{}", self.key_figures, self.facts)
    }
}

/// `placed` holds the page's placed declarations in declaration order, each
/// with a valid value (a group with its parts that have one). `page_href` maps a
/// page-link target to its URL, or `None` when the target is not a page of this
/// site (it is then drawn as plain text).
pub fn draw(placed: &[Placed], lang: Language, typesetting: Option<&str>, page_href: &dyn Fn(&str) -> Option<String>) -> Placements {
    let drawn = |place: Place| {
        placed.iter().filter(move |p| p.decl().place == Some(place)).filter_map(|p| {
            let html = match p {
                Placed::Value(d, v) => inline(d, v, lang, typesetting, page_href),
                Placed::Group(_, parts) => parts_html(parts, lang, typesetting, page_href),
            };
            (!html.is_empty()).then_some((p, html))
        })
    };

    // Spaced, so the fields stay separate words in the page's text (search
    // excerpts, copying, reader views); the space collapses into the
    // separator the stylesheet draws.
    let eyebrow: String = drawn(Place::Eyebrow).map(|(p, html)| element(p, "span", "", &html)).collect::<Vec<_>>().join(" ");
    let subtitle = drawn(Place::Subtitle).next().map(|(p, html)| element(p, "p", "moss-subtitle", &html) + "\n").unwrap_or_default();
    let key_figures: String = drawn(Place::KeyFigure)
        .map(|(p, html)| {
            // Only a number or count is set large; any other value, and a group, draws as is.
            let numeric = matches!(p, Placed::Group(..) | Placed::Value(_, TypedValue::Count { .. } | TypedValue::Number(_)));
            let body = if numeric { html } else { format!("<span>{html}</span>") };
            element(p, "p", "moss-key-figure", &body) + "\n"
        })
        .collect();
    let rows: String = drawn(Place::Facts)
        .map(|(p, html)| {
            let label = html_escape(&p.decl().label_for(lang.as_bcp47_attr()));
            let dd = open("dd", "", matches!(p, Placed::Group(..)), None);
            format!("{}<dt>{label}</dt>{dd}{html}</dd></div>\n", open("div", "", false, Some(p)))
        })
        .collect();
    Placements {
        eyebrow: if eyebrow.is_empty() { eyebrow } else { format!("<p class=\"moss-eyebrow\">{eyebrow}</p>\n") },
        subtitle,
        key_figures,
        facts: if rows.is_empty() { rows } else { format!("<dl class=\"moss-facts\" data-beside>\n{rows}</dl>\n") },
    }
}

impl Placements {
    /// Head the facts column with `locator`, the page's place map. The column
    /// then wraps the list; a page without facts has no column to head.
    pub fn head_facts_with(&mut self, locator: &str) {
        if self.facts.is_empty() {
            return;
        }
        let list = self.facts.replacen(" data-beside", "", 1);
        self.facts = format!("<div class=\"moss-facts-column\" data-beside>\n{}\n{list}</div>\n", crate::build::place_map::unfloat_locator(locator));
    }
}

/// One drawn entry: `body` inside `tag`, with `classes` plus `moss-field-group` for a group.
fn element(p: &Placed, tag: &str, classes: &str, body: &str) -> String {
    format!("{}{body}</{tag}>", open(tag, classes, matches!(p, Placed::Group(..)), Some(p)))
}

/// The opening tag of an entry; `field` puts its `data-field` on it, and a
/// choice's `data-value` beside it.
fn open(tag: &str, classes: &str, group: bool, field: Option<&Placed>) -> String {
    let mut class = classes.to_string();
    if group {
        if !class.is_empty() {
            class.push(' ');
        }
        class.push_str("moss-field-group");
    }
    let class = if class.is_empty() { String::new() } else { format!(" class=\"{class}\"") };
    let field = field.map_or(String::new(), |p| match p {
        Placed::Value(d, v) => format!(" data-field=\"{}\"{}", html_escape(&d.name), choice_attr(v)),
        Placed::Group(d, _) => format!(" data-field=\"{}\"", html_escape(&d.name)),
    });
    format!("<{tag}{class}{field}>")
}

/// ` data-value="<slug>"` for a choice, the slug of the key as written in
/// config, so a theme selects by value without knowing the label's language.
fn choice_attr(v: &TypedValue) -> String {
    match v {
        TypedValue::Choice { value, .. } => format!(" data-value=\"{}\"", html_escape(&moss_core::terms::term_slug(value))),
        _ => String::new(),
    }
}

/// [`draw`] for a rendered page: a page link resolves through the content
/// graph to another page of `all_docs`, which supplies its URL.
pub fn draw_for_page(
    doc: &ParsedDocument,
    all_docs: &[ParsedDocument],
    graph: Option<&ContentGraph>,
    typesetting: Option<&str>,
) -> Placements {
    let page_href = |target: &str| {
        let page = linked_page(doc, all_docs, graph, target)?;
        Some(crate::build::markdown::pipeline::absolute_pretty_url(&page.url_path))
    };
    let mut drawn = draw(&doc.placed_fields, doc.lang, typesetting, &page_href);
    if let Some(own) = child_list::card_subtitle(doc) {
        let shown = doc.placed_fields.iter().find_map(|p| match p {
            Placed::Value(d, v) if d.place == Some(Place::Subtitle) => Some(value_text(v, doc.lang, typesetting)),
            Placed::Group(d, parts) if d.place == Some(Place::Subtitle) => {
                Some(parts.iter().map(|(_, v)| value_text(v, doc.lang, typesetting)).collect::<Vec<_>>().join(" "))
            }
            _ => None,
        });
        if shown.as_deref().map(str::trim) != Some(own.as_str()) {
            drawn.subtitle.push_str(&subtitle_line("subtitle", &html_escape(&own)));
        }
    }
    drawn
}

/// The page of `all_docs` that a page link `target` written on `doc` names.
fn linked_page<'a>(doc: &ParsedDocument, all_docs: &'a [ParsedDocument], graph: Option<&ContentGraph>, target: &str) -> Option<&'a ParsedDocument> {
    let source = graph?.resolve_path(target, doc.source_path.as_deref()?)?;
    all_docs.iter().find(|d| d.source_path.as_deref() == Some(source.as_str()))
}

/// Each placed `end` field with the page links it holds.
fn end_links(placed: &[Placed]) -> impl Iterator<Item = (&FieldDecl, &[PageLink])> {
    placed.iter().filter_map(|p| {
        let Placed::Value(decl, value) = p else { return None };
        if decl.place != Some(Place::End) {
            return None;
        }
        match value {
            TypedValue::Page(link) => Some((decl, std::slice::from_ref(link))),
            TypedValue::Pages(links) => Some((decl, links.as_slice())),
            _ => None,
        }
    })
}

/// The page each of `doc`'s `end` links draws as a card, `None` where a link
/// names no page. A frontmatter link leaves nothing in `outgoing_links`, so
/// this is the record that `doc` reads them.
pub fn end_card_targets<'a>(doc: &'a ParsedDocument, all_docs: &'a [ParsedDocument], graph: Option<&'a ContentGraph>) -> impl Iterator<Item = Option<&'a ParsedDocument>> + 'a {
    end_links(&doc.placed_fields)
        .flat_map(|(_, links)| links)
        .filter_map(|link| link.target.page())
        .map(move |name| linked_page(doc, all_docs, graph, name))
}

/// How an `end` card is drawn: everything the shared summary card needs beyond the linked page.
pub struct EndCards<'a> {
    pub graph: Option<&'a ContentGraph>,
    pub dir_overrides: &'a std::collections::HashMap<String, String>,
    pub typesetting: Option<&'a str>,
    pub date_style: moss_core::i18n::dates::DateStyle,
    pub now: chrono::NaiveDateTime,
    pub media_lookup: &'a crate::build::media::dimensions::MediaDimensionLookup,
}

/// The sections for `doc`'s fields placed at `end`: the pages a page field links to, each as the summary card a listing draws for it, under the field's label.
/// A card headlines the linked page's opening heading when it has a different one, else its title. A link that names no page of the site draws nothing.
pub fn end_for_page(doc: &ParsedDocument, all_docs: &[ParsedDocument], cards: &EndCards<'_>) -> String {
    let card = |decl: &FieldDecl, link: &PageLink| {
        let target = linked_page(doc, all_docs, cards.graph, link.target.page()?)?;
        let strip = Some(decl.pictures).filter(|n| *n >= 2);
        let mut props = moss_core::page::card::props_for(target, all_docs, &child_list::BuildCards::new(cards.dir_overrides, cards.typesetting, cards.date_style, cards.now), strip);
        if let Some(headline) = &target.opening_heading {
            props.title = headline.clone();
        }
        // A hand-picked card names no date: the axis that says nothing about one.
        let html = moss_core::render::cards::summary::render_with_sort(&props, doc.lang, cards.typesetting, &crate::build::media::cover::BuildPictures { root: None, lookup: Some(cards.media_lookup) }, moss_core::sort::SortAxis::Order);
        Some((html, props.is_collection()))
    };
    end_html(&doc.placed_fields, doc.lang, &card)
}

/// One `<section data-field>` per placed `end` field that has a card or an outside link to draw, headed by the field's label.
/// `card` draws one linked page, and says whether it stands for a collection; an outside page has no card and draws as a link after them.
fn end_html(placed: &[Placed], lang: Language, card: &dyn Fn(&FieldDecl, &PageLink) -> Option<(String, bool)>) -> String {
    end_links(placed)
        .filter_map(|(decl, links)| {
            let (cards, collections): (Vec<String>, Vec<bool>) = links.iter().filter_map(|link| card(decl, link)).unzip();
            let outside: Vec<String> = links
                .iter()
                .filter(|link| matches!(link.target, LinkTarget::Outside(_)))
                .map(|link| format!("<li>{}</li>", page_link_html(link, &|_| None)))
                .collect();
            (!cards.is_empty() || !outside.is_empty()).then(|| {
                let label = html_escape(&decl.label_for(lang.as_bcp47_attr()));
                // The field's pages, in the order the author wrote them.
                let list = if cards.is_empty() {
                    String::new()
                } else {
                    let holds = crate::build::components::ListHolds::of(collections);
                    crate::build::components::cards_container("list", crate::build::components::ListVariant::Plain, false, &Default::default(), crate::build::components::ListFacts { axis: moss_core::sort::SortAxis::Order, holds, folder: None, has_covers: false }, &cards.join("\n")) + "\n"
                };
                let links = if outside.is_empty() { String::new() } else { format!("<ul class=\"moss-field-end-links\">{}</ul>\n", outside.concat()) };
                format!("<section class=\"moss-field-end\" data-field=\"{}\">\n<h2 class=\"moss-field-end-label\">{label}</h2>\n{list}{links}</section>\n", html_escape(&decl.name))
            })
        })
        .collect()
}

/// The declarations a page draws, in declaration order. A group draws the
/// parts of its `of` that have a value on this page, and nothing when the page
/// writes a value for the group itself (`errors` holds that page's warning).
pub fn placed(
    decls: &[FieldDecl],
    file_path: &str,
    values: &BTreeMap<String, TypedValue>,
    errors: &BTreeMap<String, String>,
    builtin: &dyn Fn(&str) -> Option<(FieldDecl, TypedValue)>,
) -> Vec<Placed> {
    decls
        .iter()
        .filter(|d| d.place.is_some() && in_folders(&d.scope, file_path))
        .filter_map(|d| {
            if d.kind != FieldKind::Group {
                return Some(Placed::Value(d.clone(), values.get(&d.name)?.clone()));
            }
            if errors.contains_key(&d.name) {
                return None;
            }
            let parts: Vec<(FieldDecl, TypedValue)> = d
                .of
                .iter()
                .filter_map(|name| match decls.iter().find(|p| p.name == *name) {
                    Some(part) => Some((part.clone(), values.get(name)?.clone())),
                    None => builtin(name),
                })
                .collect();
            (!parts.is_empty()).then(|| Placed::Group(d.clone(), parts))
        })
        .collect()
}

/// [`placed`] for one page of the site, with its built-in parts read from the
/// page itself. A folder index and a slot draw none. The first render and the
/// cascade pass both place through here, so they agree on the fields.
#[allow(clippy::too_many_arguments)]
pub fn placed_for_page(
    decls: &[FieldDecl],
    file_path: &str,
    title: &str,
    frontmatter: Option<&std::collections::HashMap<String, serde_yaml::Value>>,
    page: PageFormat,
    values: &BTreeMap<String, TypedValue>,
    errors: &BTreeMap<String, String>,
    folder_index_or_slot: bool,
) -> Vec<Placed> {
    if folder_index_or_slot {
        return Vec::new();
    }
    let builtin = |name: &str| builtin_part(name, title, frontmatter, page);
    placed(decls, file_path, values, errors, &builtin)
}

/// A built-in part a group names without declaring it: the page's `title`, or
/// its `date` read the way the date field reads it. `None` when the page has no
/// value for it, or the name is not a built-in part.
pub fn builtin_part(
    name: &str,
    title: &str,
    frontmatter: Option<&std::collections::HashMap<String, serde_yaml::Value>>,
    page: PageFormat,
) -> Option<(FieldDecl, TypedValue)> {
    let decl = |kind| FieldDecl { name: name.to_string(), kind, ..Default::default() };
    match name {
        "title" => {
            let title = title.trim();
            (!title.is_empty()).then(|| (decl(FieldKind::Text), TypedValue::Text(title.to_string())))
        }
        "date" => {
            let decl = decl(FieldKind::Date);
            let raw = moss_core::frontmatter::get_present(frontmatter?, name)?;
            let value = moss_core::fields::parse_value(&decl, &serde_json::to_value(raw).ok()?, page).ok()?;
            Some((decl, value))
        }
        _ => None,
    }
}

/// A group's parts as markup, each in its own `span` with its own `data-field`.
/// A part whose value draws nothing is left out.
fn parts_html(parts: &[(FieldDecl, TypedValue)], lang: Language, typesetting: Option<&str>, page_href: &dyn Fn(&str) -> Option<String>) -> String {
    parts
        .iter()
        .filter_map(|(d, v)| {
            let html = inline(d, v, lang, typesetting, page_href);
            (!html.is_empty()).then(|| format!("<span data-field=\"{}\"{}>{html}</span>", html_escape(&d.name), choice_attr(v)))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The page's own `subtitle:` frontmatter is drawn like a declared subtitle
/// field, so a theme styles both alike.
fn subtitle_line(field: &str, html: &str) -> String {
    format!("<p class=\"moss-subtitle\" data-field=\"{field}\">{html}</p>\n")
}

/// Appends, to each page's card extras, the declared fields with `card = true` that the page has a value for,
/// and sets its card kicker from the first `card = "kicker"` field it has a value for.
/// Never a link (a text value keeps only inline emphasis): a card is already one link. A url field with `text`
/// is the exception, drawn beside the card as its own action ([`FieldDecl::card_action`]) and kept in `card_actions`.
/// `decls` is in declaration order, which is the drawing order.
pub fn set_card_fields(documents: &mut [ParsedDocument], decls: &[FieldDecl], typesetting: Option<&str>) {
    let cards: Vec<&FieldDecl> = decls.iter().filter(|d| d.card.is_some()).collect();
    if cards.is_empty() {
        return;
    }
    for doc in documents.iter_mut() {
        doc.card_actions = cards.iter().filter_map(|d| card_action(d, &doc.declared, doc.lang)).collect();
        let span_of = |d: &&FieldDecl| {
            let v = doc.declared.get(&d.name).filter(|v| d.card_action(v).is_none())?;
            let name = html_escape(&d.name);
            let text = text_html(d, v, doc.lang, typesetting).unwrap_or_else(|| html_escape(&card_text(v, doc.lang, typesetting)));
            // A choice's `data-value` is the slug of its key, as on a placed choice and a term credit; any other value is its own text without markup.
            let value = match v {
                TypedValue::Choice { value, .. } => html_escape(&moss_core::terms::term_slug(value)),
                _ => strip_tags(&text),
            };
            Some(format!(r#"<span class="moss-card-field" data-field="{name}" data-value="{value}">{text}</span>"#))
        };
        doc.card_kicker = cards.iter().filter(|d| d.card == Some(CardSlot::Kicker)).find_map(span_of);
        let fields: Vec<String> = cards.iter().filter(|d| d.card == Some(CardSlot::Meta)).filter_map(span_of).collect();
        if fields.is_empty() {
            continue;
        }
        // After the credits span the page may already carry, one separator between every part.
        let parts: Vec<String> = doc.card_extras.take().into_iter().chain(fields).collect();
        doc.card_extras = Some(parts.join(child_list::EVENT_SEP));
    }
}

/// A page's `card_action` field as its link, with the day its `until` field names.
fn card_action(d: &FieldDecl, values: &BTreeMap<String, TypedValue>, lang: Language) -> Option<(moss_core::page::card::CardAction, Option<String>)> {
    let href = d.card_action(values.get(&d.name)?)?;
    let text = d.text_for(lang.as_bcp47_attr())?.to_string();
    let until = d.until.as_ref().and_then(|u| match values.get(u)? {
        TypedValue::Date(day) => Some(day.value().to_string()),
        _ => None,
    });
    Some((moss_core::page::card::CardAction { href: href.trim().to_string(), kind: moss_core::page::card::CardActionKind::Field(text) }, until))
}

/// A value as a card reads it: the page's own text, with a page link as its name.
fn card_text(v: &TypedValue, lang: Language, typesetting: Option<&str>) -> String {
    match v {
        TypedValue::Page(p) => link_name(p).to_string(),
        TypedValue::Pages(pages) => pages.iter().map(link_name).collect::<Vec<_>>().join(", "),
        other => value_text(other, lang, typesetting),
    }
}

/// A text value as inline markup: `*x*`, `_x_`, `**x**` and `` `x` `` become emphasis and code, a link keeps its words and drops its target, the rest is escaped.
/// The one place a text field's markdown is read, for a card and a placed field alike.
/// The built-in `title` part of a group stays plain: it is the page's label, not an author's markup.
fn text_html(decl: &FieldDecl, v: &TypedValue, lang: Language, typesetting: Option<&str>) -> Option<String> {
    (matches!(v, TypedValue::Text(_)) && decl.name != "title").then(|| crate::build::page::meta::render_description_html_in_link(&value_text(v, lang, typesetting)))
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

/// One value as inline markup.
fn inline(decl: &FieldDecl, v: &TypedValue, lang: Language, typesetting: Option<&str>, page_href: &dyn Fn(&str) -> Option<String>) -> String {
    if let Some(datetime) = datetime_attr(v) {
        return format!("<time datetime=\"{}\">{}</time>", html_escape(&datetime), html_escape(&value_text(v, lang, typesetting)));
    }
    if let Some(html) = text_html(decl, v, lang, typesetting) {
        return html;
    }
    match v {
        TypedValue::Number(n) => format!("<data value=\"{n}\">{}</data>", html_escape(&number_text(n, lang))),
        TypedValue::Count { number: Some(n), noun, .. } => {
            let data = format!("<data value=\"{n}\">{}</data>", html_escape(&number_text(n, lang)));
            match noun {
                Some(noun) => format!("{data} <span>{}</span>", html_escape(noun)),
                None => data,
            }
        }
        TypedValue::Count { number: None, text, .. } if !text.is_empty() => format!("<span>{}</span>", html_escape(text)),
        TypedValue::Url(u) => {
            let text = decl.text_for(lang.as_bcp47_attr()).filter(|t| !t.is_empty()).unwrap_or(u);
            format!("<a href=\"{}\">{}</a>", html_escape(u), html_escape(text))
        }
        TypedValue::Page(p) => page_link_html(p, page_href),
        TypedValue::Pages(pages) => pages.iter().map(|p| page_link_html(p, page_href)).collect::<Vec<_>>().join(", "),
        other => html_escape(&value_text(other, lang, typesetting)),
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

/// A page link reads as written, like a body wikilink. It links to the page
/// when the target resolves, and to an outside page always.
fn page_link_html(link: &PageLink, page_href: &dyn Fn(&str) -> Option<String>) -> String {
    let name = html_escape(link_name(link));
    let href = match &link.target {
        LinkTarget::Page(target) => page_href(target),
        LinkTarget::Outside(url) => Some(url.clone()),
    };
    match href {
        Some(href) => format!("<a href=\"{}\">{name}</a>", html_escape(&href)),
        None => name,
    }
}

/// Marks where a page's own body starts, under its title block, on a page
/// whose title block goes after its picture.
pub const BODY_START: &str = "<!-- moss:body-start -->";

/// Whether `doc` puts its title block after its leading picture
/// (`title_block: after-picture`, its own or cascaded). A folder index and a
/// slot such as the footer keep their title first.
pub fn title_block_after_picture(doc: &ParsedDocument) -> bool {
    title_block_is(doc, "after-picture")
}

/// Whether `doc` sets its title block beside its leading picture
/// (`title_block: beside-picture`), under the same rules as
/// [`title_block_after_picture`].
pub fn title_block_beside_picture(doc: &ParsedDocument) -> bool {
    title_block_is(doc, "beside-picture")
}

/// Whether `doc` moves its title block next to its leading picture, either way.
pub fn title_block_follows_picture(doc: &ParsedDocument) -> bool {
    title_block_after_picture(doc) || title_block_beside_picture(doc)
}

fn title_block_is(doc: &ParsedDocument, value: &str) -> bool {
    doc.title_block.as_deref() == Some(value) && doc.kind != moss_core::page_kind::PageKind::Folder && !doc.slot_only
}

/// Put [`BODY_START`] right after the title of a body that opens with moss's
/// own title, where the rest of the title block is spliced in later. A body
/// whose layout hides the title, or that has none, is left unmarked.
pub fn mark_body_start(html: &mut String) {
    let (eyebrow, rest) = crate::build::markdown::html_post::split_leading_eyebrow(html);
    if !rest.starts_with("<h1 class=\"moss-article-title\"") {
        return;
    }
    let Some(close) = rest.find("</h1>") else { return };
    let at = eyebrow.len() + close + "</h1>".len();
    html.insert_str(at, BODY_START);
}

/// `html` with its title block, everything above [`BODY_START`], moved to
/// just after the body's leading picture: its first top-level
/// `figure.moss-image`, or a picture alone in its paragraph, when only divs
/// come before it. Without one, the title
/// block stays first.
pub fn after_leading_picture(html: &str) -> String {
    place_title_block(html, false)
}

/// Like [`after_leading_picture`], but the picture and the title block go in
/// one `div.moss-title-beside`, the picture first, so a stylesheet can set
/// them side by side.
pub fn beside_leading_picture(html: &str) -> String {
    place_title_block(html, true)
}

fn place_title_block(html: &str, beside: bool) -> String {
    let Some((masthead, body)) = html.split_once(BODY_START) else {
        return html.to_string();
    };
    let Some((start, end)) = leading_picture_span(body) else {
        return format!("{masthead}{body}");
    };
    let (before, picture, after) = (&body[..start], &body[start..end], &body[end..]);
    if beside {
        format!("{before}<div class=\"moss-title-beside\">{picture}\n<div>{masthead}</div></div>{after}")
    } else {
        format!("{before}{picture}\n{masthead}{after}")
    }
}

/// Whether `html`, a body marked by [`mark_body_start`], has no leading picture
/// for its title block to follow.
pub fn title_block_lacks_picture(html: &str) -> bool {
    html.split_once(BODY_START).is_some_and(|(_, body)| leading_picture_span(body).is_none())
}

/// Print a build problem when `doc` asks for its title block to follow a
/// picture and `html` has none to follow.
pub fn warn_title_block_unplaced(doc: &ParsedDocument, html: &str) {
    if title_block_follows_picture(doc) && title_block_lacks_picture(html) {
        crate::build::cli_output::log_warn_problem!(
            "`{}` sets `title_block: {}` but its body does not open with a picture on a line of its own, so the title block stays first",
            doc.source_path.as_deref().unwrap_or(doc.url_path.as_str()),
            doc.title_block.as_deref().unwrap_or_default()
        );
    }
}

/// Where the leading picture of `body` starts and ends, per [`after_leading_picture`].
fn leading_picture_span(body: &str) -> Option<(usize, usize)> {
    let mut at = 0;
    loop {
        at += body[at..].len() - body[at..].trim_start().len();
        let rest = &body[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            at += 4 + comment.find("-->")? + 3;
            continue;
        }
        if rest.starts_with("<figure class=\"moss-image") {
            return Some((at, at + rest.find("</figure>")? + "</figure>".len()));
        }
        if rest.starts_with("<p>") || rest.starts_with("<p ") {
            let open = rest.find('>')? + 1;
            let close = rest.find("</p>")?;
            return is_lone_picture(&rest[open..close]).then_some((at, at + close + "</p>".len()));
        }
        if !rest.starts_with("<div") {
            return None;
        }
        at += element_len(rest, "div")?;
    }
}

/// Whether a paragraph's content is one picture and nothing else: how a
/// picture without a caption is written.
fn is_lone_picture(inner: &str) -> bool {
    let t = inner.trim();
    (t.starts_with("<picture") && t.ends_with("</picture>") && t.matches("<picture").count() == 1)
        || (t.starts_with("<img") && t.ends_with('>') && t.matches('<').count() == 1)
}

/// The length of the element `<tag …>…</tag>` that `html` starts with,
/// counting nested elements of the same name.
fn element_len(html: &str, tag: &str) -> Option<usize> {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut depth = 0usize;
    let mut at = 0;
    loop {
        let next_open = html[at..].match_indices(&open).map(|(i, _)| i).find(|&i| {
            html[at + i + open.len()..].starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace())
        });
        let next_close = html[at..].find(&close)?;
        match next_open {
            Some(o) if o < next_close => {
                depth += 1;
                at += o + open.len();
            }
            _ => {
                depth = depth.checked_sub(1)?;
                at += next_close + close.len();
                if depth == 0 {
                    return Some(at);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "field_places_tests.rs"]
mod tests;
