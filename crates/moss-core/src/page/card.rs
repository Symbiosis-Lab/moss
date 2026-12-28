//! One page as a listing draws it: the facts every card and row form reads,
//! filled by [`props_for`] from any [`SitePage`], so the build's documents and
//! a host's page facts give the same card.

use super::site_page::SitePage;
use crate::event::when::{self, EventWhen};
use crate::frontmatter_union::ChildrenCount;
use crate::i18n::{dates, Language};
use crate::media::html_escape;
use std::borrow::Borrow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverType {
    Image,
    Video,
    Iframe,
}

impl CoverType {
    pub fn resolve(cover: Option<&str>, explicit: Option<CoverType>) -> Option<Self> {
        cover.map(|_| explicit.unwrap_or(CoverType::Image))
    }
}

/// A cover's media type: the page's `cover_type:` when set, else the file's
/// extension, else an image.
pub fn detect_cover_type(url: &str, explicit: Option<&str>) -> CoverType {
    if let Some(e) = explicit {
        return match e.to_ascii_lowercase().as_str() {
            "video" => CoverType::Video,
            "iframe" => CoverType::Iframe,
            _ => CoverType::Image,
        };
    }
    let path = url.split(['?', '#']).next().unwrap_or(url);
    match path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "mp4" | "webm" | "mov" | "m4v" => CoverType::Video,
        "html" | "htm" => CoverType::Iframe,
        _ => CoverType::Image,
    }
}

/// The accent a folder's `color:` gives the pages under it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SectionAccent {
    /// The validated colour, as written (`#rgb` or `#rrggbb`).
    pub color: String,
    /// The same hue as a text colour on the default light page, `#rrggbb`.
    pub text_light: String,
    /// The same hue as a text colour on the default dark page, `#rrggbb`.
    pub text_dark: String,
    /// The coloured folder's own url path segment; empty for the site root.
    pub segment: String,
}

impl SectionAccent {
    /// The custom properties a page or card in the section carries.
    pub fn style(&self) -> String {
        format!("--moss-section-color: {}; --moss-section-text-light: {}; --moss-section-text-dark: {}", self.color, self.text_light, self.text_dark)
    }
}

/// The language of a listed page that differs from the listing page's: the page's
/// BCP 47 tag for `lang=` on its title and description, and the mark naming it in
/// the listing page's interface language.
#[derive(Debug, Clone, PartialEq)]
pub struct RowLang {
    pub tag: String,
    /// Language name in the listing page's interface language; empty for an unknown tag.
    pub name: &'static str,
    /// The listing page's tag, which the mark's text is in.
    pub listing_tag: String,
}

impl RowLang {
    /// Set when `page` is written in another language than the page listing it.
    pub fn of(page: &(impl SitePage + ?Sized), listing_tag: &str, ui: Language) -> Option<Self> {
        let tag = page.content_lang();
        (!tag.eq_ignore_ascii_case(listing_tag)).then(|| Self {
            tag: tag.to_string(),
            name: crate::i18n::language_name(ui, tag),
            listing_tag: listing_tag.to_string(),
        })
    }
}

/// A page's own facts a card reads, from its frontmatter.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct CardFacts {
    /// `date:` as posted, which a folder's card shows over an event's start.
    pub posted_date: Option<String>,
    /// [`card_text`]: `description:`, else the first `byline:` row, else the
    /// body's opening.
    pub text: Option<String>,
    /// `cover:` as written.
    pub cover: Option<String>,
    pub cover_type: Option<String>,
    /// Where the card links instead of the page: a valid `external_url:`, or
    /// for a page-less entry also a path on the site.
    pub outlet: Option<String>,
    /// A stranger wrote the page, and so where its card links.
    pub by_stranger: bool,
    /// `publisher:`, shown above the title.
    pub kicker: Option<String>,
    pub location: Vec<String>,
    pub tickets: Option<String>,
    pub online: Option<String>,
    /// `subtitle:`, trimmed.
    pub subtitle: Option<String>,
}

/// A page's `cover:` as a path from the site root, with any `|attrs` after it;
/// `None` for `cover: false`. Takes the value quoted or not, as `![[embed|attrs]]`,
/// `[[link|alias]]` (the alias dropped), `![alt|attrs](url)` or a plain path.
pub fn frontmatter_cover(raw: &str, url_path: &str) -> Option<String> {
    use crate::resolve::output_url::resolve_to_root_relative;
    let trimmed = raw.trim();
    if trimmed == "false" {
        return None;
    }
    let unquoted = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')).or_else(|| trimmed.strip_prefix('\'').and_then(|s| s.strip_suffix('\''))).unwrap_or(trimmed);
    let with_attrs = |path: String, attrs: &str| if attrs.is_empty() { path } else { format!("{path}|{attrs}") };
    if let Some(inner) = unquoted.strip_prefix("![[").and_then(|s| s.strip_suffix("]]")).filter(|i| !i.is_empty()) {
        let (path, attrs) = crate::media::split_pipe(inner);
        return Some(with_attrs(path.trim_start_matches('/').to_string(), attrs));
    }
    if let Some(inner) = unquoted.strip_prefix("[[").and_then(|s| s.strip_suffix("]]")).filter(|i| !i.is_empty()) {
        return Some(crate::media::split_pipe(inner).0.trim_start_matches('/').to_string());
    }
    if let Some((alt, url)) = unquoted.strip_prefix("![").and_then(|s| s.strip_suffix(')')).and_then(|s| s.rsplit_once("](")) {
        let attrs = alt.split_once('|').map_or("", |(_, attrs)| attrs);
        return Some(with_attrs(resolve_to_root_relative(url, url_path), attrs));
    }
    let (path, attrs) = crate::media::split_pipe(unquoted);
    Some(with_attrs(resolve_to_root_relative(path, url_path), attrs))
}

/// A frontmatter string as a card shows it: trimmed, `None` when blank.
pub fn trimmed(s: Option<&str>) -> Option<String> {
    s.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// The text every card shows: `description:`, else the first `byline:` row,
/// else the opening of the page's body.
pub fn card_text(description: Option<&str>, first_byline: Option<&str>, opening: impl FnOnce() -> Option<String>) -> Option<String> {
    trimmed(description).or_else(|| trimmed(first_byline)).or_else(opening)
}

/// A card's overline: its `publisher:` and, on a card that leads off the
/// site, the host it leads to.
pub fn kicker(publisher: Option<&str>, outlet: Option<&str>) -> Option<String> {
    let host = outlet.filter(|u| !u.starts_with('/')).map(crate::ast::link_card::extract_domain).filter(|h| !h.is_empty());
    match (trimmed(publisher), host) {
        (Some(p), Some(h)) if !p.eq_ignore_ascii_case(&h) => Some(format!("{p} · {h}")),
        (p, h) => p.or(h),
    }
}

/// Where a card links instead of its page: a valid `external_url:`, or for a
/// page-less entry also a path on the site.
pub fn outlet_href(external_url: Option<&str>, pageless: bool) -> Option<String> {
    let url = if pageless { super::nav::nav_link(external_url)? } else { external_url? };
    let on_site = pageless && url.starts_with('/') && !url.starts_with("//");
    (super::nav::is_valid_external_url(url) || on_site).then(|| url.to_string())
}

/// The count and picture a term's pseudo-folder card shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TermCardFacts {
    pub count: usize,
    pub cover: Option<String>,
    /// The term kind's `count` wording for the card's language; `None` keeps the default.
    pub count_setting: Option<ChildrenCount>,
}

/// `color:` as the accent of a section. The home page of a folder may
/// declare `color:`; every page in that folder, its home included, then
/// carries the colour, and the nearest coloured ancestor wins. An ordinary
/// page that declares `color:` carries it itself, over any colour the folder
/// gives, and no other page does.
///
/// Each page's accent, by index, from its folder homes' `color:` and its own
/// (`colors`, one per page); and the indexes of the pages whose `color:` is
/// not a hex colour, which is ignored.
pub fn section_accents<P: SitePage>(pages: &[P], colors: &[Option<&str>]) -> (Vec<Option<SectionAccent>>, Vec<usize>) {
    // (folder prefix such as "work/" or "" for the root, accent), deepest last.
    let mut folders: Vec<(&str, SectionAccent)> = Vec::new();
    let mut own: Vec<(usize, SectionAccent)> = Vec::new();
    let mut invalid = Vec::new();
    for (index, (page, color)) in pages.iter().zip(colors).enumerate() {
        let Some(raw) = color.map(str::trim).filter(|c| !c.is_empty()) else {
            continue;
        };
        let prefix = page.url_path().strip_suffix("index.html").filter(|_| page.is_folder_index());
        if page.is_folder_index() && prefix.is_none() {
            continue;
        }
        let Some(accent) = crate::media::color::accent(raw, String::new()) else {
            invalid.push(index);
            continue;
        };
        let path = prefix.map_or_else(|| crate::resolve::output_url::to_pretty_url(page.url_path()), str::to_string);
        let segment = path.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
        let accent = SectionAccent { segment, ..accent };
        match prefix {
            Some(prefix) => folders.push((prefix, accent)),
            None => own.push((index, accent)),
        }
    }
    folders.sort_by_key(|(prefix, _)| prefix.len());
    let mut accents: Vec<Option<SectionAccent>> = pages
        .iter()
        .map(|page| folders.iter().rev().find(|(prefix, _)| page.url_path().starts_with(prefix)).map(|(_, accent)| accent.clone()))
        .collect();
    // A page's own colour replaces only the colour: `data-section` keeps naming
    // the coloured folder the page sits in, and the page's own name stands in
    // only where no folder is coloured.
    for (index, accent) in own {
        let segment = accents[index].as_ref().map_or(accent.segment.clone(), |folder| folder.segment.clone());
        accents[index] = Some(SectionAccent { segment, ..accent });
    }
    (accents, invalid)
}

/// What a card needs that is not the page's own: what the host resolves, and
/// what other passes found. The term card, places, credits and section accent
/// come from passes moss-core does not have yet, so every host answers them;
/// a host without one says `None`.
pub trait CardHost<P> {
    /// A site path as the card links or shows it.
    fn resolve_url(&self, path: &str) -> String;
    fn typesetting(&self) -> Option<&str>;
    /// `[site] date_style`; a host without a site config writes the site default.
    fn date_style(&self) -> dates::DateStyle {
        dates::DateStyle::default()
    }
    /// The minute events are compared with, `YYYY-MM-DDTHH:MM`.
    fn now(&self) -> &str;
    /// The UTC offset (`-08:00`) of the page's event zone at the wall-clock
    /// minute `at`; moss-core has no zone database to work it out.
    fn event_offset(&self, _page: &P, _at: &str) -> Option<String> {
        None
    }
    /// The card of a term page, from the term's members.
    fn term_card(&self, page: &P) -> Option<TermCardFacts>;
    /// The picture the body gives a page with no `cover:`.
    fn body_cover(&self, _page: &P) -> Option<String> {
        None
    }
    /// The page's resolved places, plain.
    fn place_names(&self, page: &P) -> Option<String>;
    /// The names a term kind with `cards = true` lists, as one span.
    fn credits(&self, page: &P) -> Option<String>;
    /// The declared field a card draws first in its title, as its `moss-card-field` span.
    fn title_kicker(&self, _page: &P) -> Option<String> {
        None
    }
    fn section(&self, page: &P) -> Option<SectionAccent>;
    /// The page's pictures after its cover, at most `n`, unresolved.
    fn pictures_after_cover(&self, _page: &P, _n: usize) -> Vec<String> {
        Vec::new()
    }
    /// The page's declared url fields a card draws as actions
    /// ([`crate::fields::FieldDecl::card_action`]), each with the last day it
    /// shows on (its `until` date), if any.
    fn field_actions(&self, _page: &P) -> Vec<(CardAction, Option<String>)> {
        Vec::new()
    }
    /// The page's rendered body, for a `style: stream` listing to draw whole;
    /// `None` when it cannot be (its body lists folders itself).
    fn listed_body(&self, _page: &P) -> Option<String> {
        None
    }
}

/// A link a listing card draws after its meta, beside the title link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardAction {
    pub href: String,
    pub kind: CardActionKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardActionKind {
    /// An event's `tickets:` address while it is open.
    Tickets,
    /// An event's `online:` address.
    Online,
    /// A declared url field with `text`; the text is its label.
    Field(String),
}

impl CardActionKind {
    /// The link's classes, shared by the event page and its listing card.
    pub fn class(&self) -> &'static str {
        match self {
            Self::Tickets => "moss-event-link moss-event-tickets",
            Self::Online => "moss-event-link moss-event-online",
            Self::Field(_) => "",
        }
    }

    /// The link's label, as markup.
    pub fn label(&self, lang: Language) -> String {
        match self {
            Self::Tickets => crate::i18n::t(lang, "event_tickets").to_string(),
            Self::Online => crate::i18n::t(lang, "event_online").to_string(),
            Self::Field(text) => html_escape(text),
        }
    }
}

/// Properties for rendering a child list item (article or folder)
#[derive(Debug, Clone, Default)]
pub struct ChildItemProps {
    /// Stored value and visible heading for each group this card belongs to.
    pub groups: Vec<(String, String)>,
    pub title: String,
    /// Where the card goes; `None` for a page-less entry, drawn unlinked.
    pub url: Option<String>,
    /// None for folders
    pub date_display: Option<String>,
    /// Raw ISO date for sorting. For folders: latest article date within
    pub date_raw: Option<String>,
    /// Number of articles inside. None for leaf articles
    pub child_count: Option<usize>,
    /// A folder with pages to count or folders inside: it leads the pages
    /// and sorts as a folder. A term's card shows a count and is not one.
    pub subfolder: bool,
    /// Markdown, not plain text: a renderer prints it with
    /// `page::meta::render_description_html`, never a bare escape.
    pub description: Option<String>,
    pub cover: Option<String>,
    /// The page's own pictures, cover first, resolved like `cover`, when the
    /// listing asked for a strip (`pictures:N`) and the page has more than
    /// one. Empty otherwise: a summary row then draws `cover` alone.
    pub pictures: Vec<String>,
    /// The listing asked for `motion:marquee`: the strip is drawn twice in a
    /// track that slides sideways. Meaningful only with `pictures`.
    pub marquee: bool,
    /// Defaults to Image when cover is Some.
    pub cover_type: Option<CoverType>,
    /// The overline above the title (horizontal) or between title and meta
    /// (vertical); the minimal row has no slot for it. Empty and `None` are
    /// the same.
    pub kicker: Option<String>,
    /// Local archival URL, set only when `url` points out (`external_url:`).
    /// The summary row links it from a `★` mark; the minimal row has no slot
    /// for a second anchor.
    pub permalink: Option<String>,
    /// The `rel` attribute of every link to `url`, with a space before it, or nothing.
    pub rel_attr: &'static str,
    /// The page's own `url_path`. Unlike `url`, neither `external_url:` nor a
    /// directory override changes it, so it is what breaks a tie between two
    /// cards on the same date.
    pub url_path: String,
    /// The page's `order:`, which orders cards on one date.
    pub order: Option<i32>,
    /// The page's resolved place, plain and unlinked, shown next to a leaf's
    /// date; never beside a folder's count, which is not a date.
    pub place: Option<String>,
    /// An event's written time as a `<time>` with its parts in spans
    /// ([`when::render_when`]); shown in place of `date_display`.
    pub when_html: Option<String>,
    /// Where an event stands, published on the card as `data-when` (and
    /// `data-ends`); `None` for any other page.
    pub when: Option<EventWhen>,
    /// The names a term kind with `cards = true` lists on this page, as one
    /// pre-rendered `moss-card-credits` span. Shown in a leaf's meta after its
    /// date and place; `None` for a folder.
    pub credits: Option<String>,
    /// The declared `card = "kicker"` field, as its `moss-card-field` span; a
    /// card draws it first in its title ([`Self::title_kicker_html`]).
    pub title_kicker: Option<String>,
    /// The card's own links, in order: tickets, online, then declared url
    /// fields. A card with any gets its title as the page link.
    pub actions: Vec<CardAction>,
    /// The accent colour of the section the page sits in, published on the
    /// card as `--moss-section-color` so a theme can tint cards by section.
    pub section_color: Option<SectionAccent>,
    /// Source path of the page this card stands for, published as
    /// `data-source-file` on the card's root so a click in the preview opens
    /// that page rather than the listing.
    pub source_file: Option<String>,
    /// The listing's `children_count:` setting, applied to a folder's count.
    pub count_setting: Option<ChildrenCount>,
    /// The page's `subtitle:`, drawn under the title.
    pub subtitle: Option<String>,
    /// Set when the page is in another language than the listing.
    pub lang: Option<RowLang>,
}

impl ChildItemProps {
    /// A folder or a term's card: it stands for the pages it holds.
    pub fn is_collection(&self) -> bool {
        self.child_count.is_some()
    }

    /// A folder card's count text, or `None` for a leaf or a listing that
    /// hides the count. The one place the setting is applied.
    pub fn count_label(&self, lang: Language, typesetting: Option<&str>) -> Option<String> {
        crate::i18n::card_count_label(lang, self.child_count?, typesetting, self.count_setting.as_ref())
    }

    /// The title's first child: the declared kicker field, or nothing.
    pub fn title_kicker_html(&self) -> String {
        self.title_kicker.as_deref().map(|k| format!(r#"<span class="moss-card-kicker">{k}</span>"#)).unwrap_or_default()
    }

    pub fn root_attrs(&self) -> String {
        root_attrs(self.source_file.as_deref(), self.when.as_ref())
    }

    /// The card's ` style="--moss-section-color: …"` attribute, or nothing for
    /// a page outside any coloured section.
    pub fn section_style_attr(&self) -> String {
        self.section_color.as_ref().map(|a| format!(r#" style="{}""#, html_escape(&a.style()))).unwrap_or_default()
    }

    pub fn date_sort_key(&self) -> crate::sort::DateSortKey<'_> {
        crate::sort::DateSortKey { date: self.date_raw.as_deref(), is_folder: self.subfolder, label: &self.title, url_path: &self.url_path, order: self.order }
    }
}

/// The attributes every listing card and row root carries: its source page
/// and an event's upcoming/past state.
pub fn root_attrs(source_file: Option<&str>, when: Option<&EventWhen>) -> String {
    format!("{}{}", source_file_attr(source_file), when.map(EventWhen::attrs).unwrap_or_default())
}

/// ` data-source-file="…"` for an element whose source is another page, or
/// nothing when the path is unknown.
pub fn source_file_attr(path: Option<&str>) -> String {
    path.map(|p| format!(r#" data-source-file="{}""#, html_escape(p))).unwrap_or_default()
}

/// The dot between the parts of a card's meta line.
pub const EVENT_SEP: &str = r#"<span class="moss-event-sep"> · </span>"#;

/// The pages under a folder home that `listing` counts: listable articles at
/// any depth.
pub fn count_listable_articles<P: SitePage, D: Borrow<P>>(all: &[D], prefix: &str, self_url: &str) -> usize {
    all.iter().map(Borrow::borrow).filter(|d| d.url_path() != self_url && d.url_path().starts_with(prefix) && !d.is_folder_index() && d.is_listable_in(prefix)).count()
}

/// A folder card's two facts from the corpus: the listable pages it counts,
/// and whether it leads the pages. It leads with pages to count, or, unless it
/// is a term's card, with a listable folder inside; a folder of pictures does not.
pub fn folder_card_facts<P: SitePage, D: Borrow<P>>(page: &P, all: &[D], is_term_card: bool) -> (Option<usize>, bool) {
    if !page.is_folder_index() {
        return (None, false);
    }
    let prefix = page.url_path().trim_end_matches("index.html");
    let count = Some(count_listable_articles(all, prefix, page.url_path())).filter(|n| *n > 0);
    let leads = count.is_some()
        || (!is_term_card
            && all.iter().map(Borrow::borrow).any(|d| d.url_path() != page.url_path() && d.url_path().starts_with(prefix) && d.is_folder_index() && d.is_listable_in(prefix)));
    (count, leads)
}

/// A page's date as a listing reads it: an event's start, else `date:`, else
/// a date in the file's name. `None` for an undated page; a file's creation
/// time is not a date the author gave it.
pub fn listing_date<P: SitePage + ?Sized>(page: &P) -> Option<String> {
    if let Some(d) = page.date() {
        return Some(d.to_string());
    }
    let name = page.url_path().rsplit('/').next()?.strip_suffix(".html")?;
    crate::date::parse_partial_date(name)?.month?;
    Some(name.to_string())
}

/// The latest date among a folder's direct children, a subfolder by its own
/// latest child: what a folder with no date of its own sorts by.
pub fn folder_latest_date<P: SitePage, D: Borrow<P>>(folder: &P, all: &[D]) -> Option<String> {
    let prefix = folder.url_path().trim_end_matches("index.html");
    all.iter()
        .map(Borrow::borrow)
        .filter(|d| {
            d.url_path() != folder.url_path()
                && d.url_path().strip_prefix(prefix).is_some_and(|rem| !rem.trim_end_matches("/index.html").trim_end_matches('/').contains('/'))
        })
        .filter_map(|d| {
            let inner = d.url_path().trim_end_matches("index.html");
            let is_subfolder = d.is_folder_index() && all.iter().map(Borrow::borrow).any(|o| o.url_path() != d.url_path() && o.url_path().starts_with(inner));
            if is_subfolder { folder_latest_date(d, all) } else { listing_date(d) }
        })
        .max()
}

/// One card's props from the page it describes.
///
/// `description` is the card text ([`card_text`]).
/// `pictures` is the strip a listing asked for (`pictures:N`).
pub fn props_for<P: SitePage, D: Borrow<P>, H: CardHost<P>>(page: &P, all: &[D], host: &H, pictures: Option<usize>) -> ChildItemProps {
    let facts = page.card_facts();
    let lang = page.lang();
    let typesetting = host.typesetting();
    let now = host.now();
    let term = host.term_card(page);
    // A full date with its day reads as the article's date line writes it;
    // a month or a year date is the same either way.
    let drops_day = host.date_style().drops_day();
    let compact = |d: &str| {
        let shown = if drops_day { dates::format_compact_date(d, lang, typesetting) } else { dates::format_display_date(d, lang, typesetting) };
        dates::time_html(&shown, d)
    };

    // The card counts every listable page beneath the folder, at any depth,
    // whatever `children_depth` the folder's own page lists: "this many pages
    // live here". No pages, no claim: the card shows a date instead.
    let (article_count, leads) = folder_card_facts(page, all, term.is_some());
    let (child_count, date_raw, date_display) = match article_count {
        // A folder home's own `date:` is what a reader picks it by; the latest
        // child date only orders a folder that has none, and is never shown.
        Some(count) => {
            let raw = facts.posted_date.clone().or_else(|| folder_latest_date(page, all));
            (Some(count), raw, facts.posted_date.as_deref().map(compact))
        }
        None => {
            let raw = listing_date(page);
            (None, raw.clone(), raw.as_deref().map(compact))
        }
    };

    // The resolver sees only the path; a cover's `|attrs` ride along after it.
    let listing_cover = term.as_ref().and_then(|t| t.cover.clone()).or_else(|| facts.cover.clone()).or_else(|| host.body_cover(page));
    let resolved_cover = listing_cover.as_deref().map(|c| {
        let (path, attrs) = crate::media::split_pipe(c);
        (host.resolve_url(path), attrs)
    });
    let cover = resolved_cover.as_ref().map(|(path, attrs)| if attrs.is_empty() { path.clone() } else { format!("{path}|{attrs}") });

    // A card with an outlet links there; the page is still built at its slug,
    // and its local address is kept as the archive mark's link. A page-less
    // entry has no local address.
    let local_url = (!page.is_pageless_entry()).then(|| host.resolve_url(&crate::resolve::output_url::to_pretty_url(page.url_path())));
    let permalink = facts.outlet.as_ref().and(local_url.clone());

    let event = page.event_span();
    let term_count_shown = child_count.is_none() && term.is_some();
    // A listing's `children_count` applies to a card only where the card has no wording of its own.
    let count_setting = term.as_ref().filter(|_| term_count_shown).and_then(|t| t.count_setting.clone());
    let strip = pictures.zip(cover.as_ref()).map_or_else(Vec::new, |(n, cover)| {
        let rest = host.pictures_after_cover(page, n);
        if rest.is_empty() { rest } else { std::iter::once(cover.clone()).chain(rest.iter().map(|p| host.resolve_url(p))).collect() }
    });

    ChildItemProps {
        groups: Vec::new(),
        title: page.label().to_string(),
        url: facts.outlet.clone().or(local_url),
        date_display,
        date_raw,
        child_count: child_count.or(term.as_ref().map(|t| t.count)),
        subfolder: leads,
        description: facts.text.clone(),
        pictures: strip,
        marquee: false,
        cover_type: resolved_cover.as_ref().map(|(path, _)| detect_cover_type(path, facts.cover_type.as_deref())),
        cover,
        // An event's meta line already says when and where; a host above it would
        // also turn the row into a linkblog card, split into several links.
        kicker: kicker(facts.kicker.as_deref(), facts.outlet.as_deref().filter(|_| event.is_none())),
        permalink,
        rel_attr: if facts.by_stranger { crate::frontmatter::plain_text::LINK_REL_ATTR } else { "" },
        url_path: page.url_path().to_string(),
        order: page.order(),
        count_setting,
        // An event's place is shown even when it names no place page.
        place: host.place_names(page).or_else(|| event.and(Some(facts.location.join(", "))).filter(|p| !p.is_empty())),
        when_html: event.map(|e| {
            let mut html = when::render_when(e.start, e.end, lang);
            let mark = when::upcoming_mark(e, lang, now);
            if !mark.is_empty() {
                html.push_str(EVENT_SEP);
                html.push_str(&mark);
            }
            html
        }),
        when: event.map(|e| EventWhen::of(e, now).zoned(|at| host.event_offset(page, at))),
        credits: host.credits(page),
        title_kicker: host.title_kicker(page),
        actions: event
            .and_then(|e| when::open_tickets(facts.tickets.as_deref(), e, now))
            .map(|href| CardAction { href: href.to_string(), kind: CardActionKind::Tickets })
            .into_iter()
            .chain(event.and(facts.online.clone()).map(|href| CardAction { href, kind: CardActionKind::Online }))
            .chain(host.field_actions(page).into_iter().filter(|(_, until)| !until.as_deref().is_some_and(|d| when::day_has_passed(d, now))).map(|(a, _)| a))
            .collect(),
        section_color: host.section(page),
        source_file: page.source_path().map(str::to_string),
        subtitle: facts.subtitle.clone(),
        lang: None,
    }
}

#[cfg(test)]
#[path = "card_tests.rs"]
mod tests;
