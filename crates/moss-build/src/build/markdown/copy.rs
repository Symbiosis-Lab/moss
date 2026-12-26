//! The markdown copy beside each listed page: `posts/hello/index.md` next to
//! `posts/hello/index.html`.
//!
//! A page's text is printed while it is parsed ([`print`]), when no page knows
//! the others. What needs the whole site stays a numbered mark in the text:
//! [`settle`] fills the listings and takes the text away from every page that
//! gets no copy, so a page has a copy exactly when its `markdown_copy` is set.
//! Addresses are filled last, once the copy's own address is known.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use moss_core::ast::{parse_with_config, Block, ParseConfig, RecentShortcode, ResolvedUrl, Url, UrlKind};
use moss_core::heading::{article_title_outcome, body_supplies_title, HeadingInputs, TitleOutcome};
use moss_core::page::series;
use moss_core::page::site_page::SitePage;
use moss_core::resolve::ext_kind::ExtKind;
use moss_core::resolve::Diagnostic;
use moss_core::render::markdown::{blocks_to_markdown, text_to_markdown, MarkdownHost};
use serde::{Deserialize, Serialize};

mod bar;
pub(crate) use bar::SiteBar;

use crate::build::markdown::html_post;
use crate::build::served_path::ServedPath;
use crate::build::types::ParsedDocument;

/// A page's body as markdown, with marks where the rest of the site decides.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PageMarkdown {
    text: String,
    places: Vec<Place>,
    /// The page's own body holds its title, so none is written above it.
    titled: bool,
    /// The date line of the page, once [`settle`] knows the page shows one.
    when: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Place {
    /// What only the HTML page can show: a link to it.
    Elsewhere,
    /// A page's address, relative to this page's or from the site's root.
    Page(String),
    /// A file's address, as the page's HTML writes it.
    File(String),
    /// A folder listing's marker.
    Listing(String),
    /// The name of a web page embedded without one: its address and file name.
    WebPage(String, String),
}

const OPEN: char = '\u{1}';
const CLOSE: char = '\u{2}';

fn mark(place: usize) -> String {
    format!("{OPEN}{place}{CLOSE}")
}

/// `text` with every mark replaced by what `fill` makes of its number.
fn filled(text: &str, mut fill: impl FnMut(usize) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut parts = text.split(OPEN);
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        match part.split_once(CLOSE).and_then(|(number, rest)| Some((number.parse().ok()?, rest))) {
            Some((place, rest)) => {
                out.push_str(&fill(place));
                out.push_str(rest);
            }
            // A control character of the author's own.
            None => out.push_str(part),
        }
    }
    out
}

struct ParseHost<'a> {
    places: RefCell<Vec<Place>>,
    /// References no page or file answers, as the author wrote them.
    missing: HashSet<&'a str>,
    is_index: bool,
    config: &'a ParseConfig<'a>,
}

impl ParseHost<'_> {
    fn place(&self, place: Place) -> String {
        let mut places = self.places.borrow_mut();
        places.push(place);
        mark(places.len() - 1)
    }
}

impl ParseHost<'_> {
    /// A file's address as the page's HTML writes it.
    fn address_of(&self, href: &str) -> String {
        if self.is_index { href.to_string() } else { as_src(href, html_post::adjust_relative_paths_for_pretty_urls) }
    }
}

impl MarkdownHost for ParseHost<'_> {
    fn link(&self, url: &Url) -> Option<String> {
        let href = url.href();
        if href.starts_with("moss-unresolved:") || self.missing.contains(href) {
            return None;
        }
        match url {
            Url::Resolved(ResolvedUrl { kind: UrlKind::External | UrlKind::Anchor | UrlKind::Mailto | UrlKind::Tel, .. }) => Some(href.to_string()),
            Url::Resolved(ResolvedUrl { kind: UrlKind::Asset | UrlKind::AssetNewtab, .. }) => Some(self.file(href)),
            Url::Resolved(ResolvedUrl { kind: UrlKind::Internal | UrlKind::Wikilink, .. }) | Url::Unresolved(_) => {
                Some(self.place(Place::Page(href.to_string())))
            }
        }
    }

    fn file(&self, href: &str) -> String {
        if href.contains("://") || href.starts_with("data:") {
            return href.to_string();
        }
        self.place(Place::File(self.address_of(href)))
    }

    fn embed_name(&self, embed: &moss_core::ast::Embedded) -> Option<String> {
        // An unnamed embed is labelled by the file as the author wrote it.
        let is_page = |name: &str| kind_of(name) == ExtKind::Iframe;
        (is_page(&embed.label) && is_page(&embed.href) && !embed.href.contains("://"))
            .then(|| self.place(Place::WebPage(self.address_of(&embed.href), embed.label.clone())))
    }

    fn elsewhere(&self) -> String {
        mark(0)
    }

    fn listing(&self, html: &str) -> Option<String> {
        let marker = crate::build::folder_embed::marker_body(html)?;
        Some(self.place(Place::Listing(marker.to_string())))
    }

    /// A web page shows the block's own text, never a list of posts.
    fn recent(&self, recent: &RecentShortcode) -> String {
        blocks_to_markdown(&parse_with_config(&recent.fallback_markdown, self.config).blocks, self).trim_end().to_string()
    }
}

/// `href` after a pass the HTML's `src` attributes go through, so a copy and
/// its page name one file.
fn as_src(href: &str, pass: impl Fn(&str) -> String) -> String {
    let (open, close) = ("<img src=\"", "\">");
    let tag = pass(&format!("{open}{}{close}", moss_core::media::html_escape(href)));
    let src = tag.strip_prefix(open).and_then(|rest| rest.strip_suffix(close)).unwrap_or(href);
    moss_core::html_entities::decode(src).to_string()
}

/// The address a film is published at: a `.mov` is served as the `.mp4` made from it.
fn published_film(href: &str) -> String {
    let (path, rest) = href.split_at(href.find(['?', '#']).unwrap_or(href.len()));
    format!("{}{rest}", moss_core::asset_paths::to_mp4(path))
}

/// The text of a parsed page, its links already resolved. `unresolved` names the
/// references that resolved to nothing.
pub(crate) fn print(blocks: &[Block], unresolved: &[Diagnostic], is_index: bool, config: &ParseConfig) -> PageMarkdown {
    let missing = unresolved.iter().map(|d| d.reference.as_str()).collect();
    let host = ParseHost { places: RefCell::new(vec![Place::Elsewhere]), missing, is_index, config };
    let text = blocks_to_markdown(blocks, &host);
    PageMarkdown { text, places: host.places.into_inner(), titled: false, when: None }
}

/// What a listing in a copy is chosen from: what the page's own listing reads.
pub(crate) struct Listings<'a> {
    pub project: &'a crate::types::content::ProjectStructure,
    pub dir_overrides: &'a HashMap<String, String>,
    pub place_maps: Option<&'a crate::build::place_map::PlaceMapRenderContext>,
    pub now: chrono::NaiveDateTime,
    pub site_lang: crate::i18n::Language,
}

/// Whether the page gets a copy: one that search engines and feeds may have,
/// drawn by moss at its own address.
fn gets_copy(doc: &ParsedDocument, owned_by_files: &HashSet<String>) -> bool {
    doc.is_drawn_by_moss(owned_by_files)
        && ServedPath::for_markdown_copy(&doc.url_path).is_some()
}

/// Once every page is known: no text for a page without a copy, and none at
/// all when the site has `on` false; the listings of the others filled in.
pub(crate) fn settle(documents: &mut [ParsedDocument], on: bool, owned_by_files: &HashSet<String>, listings: &Listings) {
    use rayon::prelude::*;
    let texts: Vec<Option<PageMarkdown>> = documents
        .iter_mut()
        .map(|doc| {
            let text = doc.markdown_copy.take();
            (on && gets_copy(doc, owned_by_files)).then(|| text.unwrap_or_default())
        })
        .collect();
    let all: &[ParsedDocument] = documents;
    let settled: Vec<Option<PageMarkdown>> =
        texts.into_par_iter().zip(all).map(|(text, doc)| Some(text?.with_listings(doc, all, listings))).collect();
    for (doc, text) in documents.iter_mut().zip(settled) {
        doc.markdown_copy = text;
    }
}

impl PageMarkdown {
    /// As the page's HTML decides it, from the page's own body: an embedded
    /// page's heading is no title. A folder's home page has no such decision yet.
    pub(crate) fn titled(self, is_index: bool, page: HeadingInputs, is_nav_page: bool) -> Self {
        let titled = match is_index {
            true => body_supplies_title(page.body_markdown),
            false => article_title_outcome(page, is_nav_page) == TitleOutcome::None,
        };
        Self { titled, ..self }
    }

    fn with_listings(mut self, doc: &ParsedDocument, all: &[ParsedDocument], site: &Listings) -> Self {
        use crate::build::folder_embed::{own_listing_marker, pages_shown, PagesShown};
        for place in &mut self.places {
            if let Place::File(href) | Place::WebPage(href, _) = place {
                *href = published_film(&as_src(href, |html| html_post::apply_dir_overrides_to_asset_paths(html, site.dir_overrides)));
            }
        }
        for (at, place) in self.places.iter().enumerate() {
            if let Place::WebPage(href, file) = place {
                let title = web_page_title(doc, href, site);
                self.text = self.text.replace(&mark(at), &text_to_markdown(title.as_deref().unwrap_or(file)));
            }
        }
        self.when = date_line(doc, site.project.has_content_folders);
        let mut own = own_listing_marker(doc, all, site.place_maps);
        let markers: Vec<(usize, String)> =
            self.places.iter().enumerate().filter_map(|(i, p)| match p { Place::Listing(m) => Some((i, m.clone())), _ => None }).collect();
        let from = doc.source_path.clone().unwrap_or_else(|| doc.url_path.clone());
        // The page's own listing is drawn by a fresh host, so the pages other
        // listings drew do not thin it.
        let own_shown = |(from, marker): (String, String)| {
            pages_shown(&marker, &from, false, all, site.project, site.dir_overrides, site.place_maps, &mut BTreeSet::new(), site.now, site.site_lang)
        };
        let mut drawn = BTreeSet::new();
        for (at, marker) in markers {
            let shown = match pages_shown(&marker, &from, own.is_some(), all, site.project, site.dir_overrides, site.place_maps, &mut drawn, site.now, site.site_lang) {
                PagesShown::Own => own.take().map(own_shown),
                shown => Some(shown),
            };
            let rows = shown.map(|shown| self.rows(shown)).unwrap_or_default();
            self.put_listing(at, &rows);
        }
        if let Some(own) = own {
            let rows = self.rows(own_shown(own));
            if !rows.is_empty() {
                let gap = if self.text.is_empty() { "" } else { "\n" };
                self.text = format!("{}{gap}{}\n", self.text, rows.join("\n"));
            }
        }
        self
    }

    fn rows(&mut self, shown: crate::build::folder_embed::PagesShown<'_>) -> Vec<String> {
        use crate::build::folder_embed::PagesShown;
        match shown {
            PagesShown::Pages(pages, more) => {
                let mut rows: Vec<String> = pages.into_iter().map(|page| self.row(page)).collect();
                if let Some((href, label)) = more {
                    let link = self.page_link(&text_to_markdown(&label), href);
                    rows.push(format!("- {link}"));
                }
                rows
            }
            PagesShown::Count(count) => vec![count.to_string()],
            PagesShown::Elsewhere => vec![mark(0)],
            PagesShown::Own | PagesShown::Nothing => Vec::new(),
        }
    }

    fn row(&mut self, page: &ParsedDocument) -> String {
        let pageless = page.is_pageless_entry();
        let outlet = moss_core::page::card::outlet_href(page.raw_frontmatter.get("external_url").and_then(|v| v.as_str()), pageless);
        let label = text_to_markdown(&page.label);
        let name = match outlet.or_else(|| (!pageless).then(|| site_address(&page.url_path))) {
            Some(on_site) if on_site.starts_with('/') => self.page_link(&label, on_site),
            Some(elsewhere) => format!("[{label}]({elsewhere})"),
            None => label,
        };
        let date = page.date.as_deref().map(|d| format!(" · {}", moss_core::i18n::dates::format_article_date(d, page.lang)));
        format!("- {name}{}", date.unwrap_or_default())
    }

    /// A link to the page at `href`, filled once the copy's address is known.
    fn page_link(&mut self, label: &str, href: String) -> String {
        self.places.push(Place::Page(href));
        format!("[{label}]({})", mark(self.places.len() - 1))
    }

    /// `rows` in the place of mark `at`, each under the quote or list item it
    /// stands in; a mark among other words takes them on its own line.
    fn put_listing(&mut self, at: usize, rows: &[String]) {
        let mark = mark(at);
        let Some(start) = self.text.find(&mark) else { return };
        let (before, after) = (self.text.get(..start).unwrap_or_default(), self.text.get(start + mark.len()..).unwrap_or_default());
        let line = before.rsplit('\n').next().unwrap_or_default();
        let alone = line.chars().all(|c| " >-*.):".contains(c) || c.is_ascii_digit()) && (after.is_empty() || after.starts_with('\n'));
        let (before, put, after) = if alone && rows.is_empty() && line.is_empty() {
            (before, String::new(), after.trim_start_matches('\n'))
        } else if alone {
            let under: String = line.chars().map(|c| if c == '>' { '>' } else { ' ' }).collect();
            (before, rows.join(&format!("\n{under}")), after)
        } else {
            let inline: Vec<&str> = rows.iter().map(|row| row.trim_start_matches("- ")).collect();
            (before, inline.join(", "), after)
        };
        self.text = format!("{before}{put}{after}");
    }

    fn with_addresses(&self, title: &str, page: &str, address: impl Fn(&Place) -> String) -> String {
        filled(&self.text, |i| match self.places.get(i) {
            Some(Place::Elsewhere) => format!("[{}]({page})", text_to_markdown(title)),
            Some(place) => destination(&address(place)),
            None => String::new(),
        })
    }
}

/// `address` as a markdown link may hold it.
fn destination(address: &str) -> String {
    address.replace(' ', "%20").replace('(', "%28").replace(')', "%29")
}

/// A page's address from the site's root: `/posts/hello/`.
fn site_address(url_path: &str) -> String {
    format!("/{}", crate::build::scan::article_map::to_pretty_url(url_path)) // allow:served-path-url-construct (a page's permalink)
}

/// The `<title>` of the site's own web page that `doc` embeds from `href`.
fn web_page_title(doc: &ParsedDocument, href: &str, site: &Listings) -> Option<String> {
    let target = inside(&doc.url_path)?.join(href).ok()?;
    let output = key(target.path());
    let file = site.project.html_files.iter()
        .find(|f| key(&crate::build::scan::page_map::resolve_path_with_overrides(&f.path, site.dir_overrides)) == output)?;
    let head = crate::build::feeds::sitemap::read_head_at(&std::path::Path::new(&site.project.root_path).join(&file.path));
    let title = moss_core::html_entities::decode(&head.title?).split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then_some(title)
}

/// What the extension of an address says it is.
fn kind_of(address: &str) -> ExtKind {
    let path = address.split(['?', '#']).next().unwrap_or(address);
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or_default();
    moss_core::resolve::ext_kind::reference_kind_for_ext(&ext.to_ascii_lowercase())
}

/// Whether a cover is a picture, rather than a film, a sound, a document or a
/// web page. An address with no telling extension counts as one.
fn is_picture(cover: &str) -> bool {
    let film_or_document = matches!(kind_of(cover), ExtKind::Iframe | ExtKind::Pdf | ExtKind::Video | ExtKind::Audio | ExtKind::Model);
    !film_or_document && !moss_core::resolve::ext_kind::is_remote_player_embed(cover)
}

/// The head line of a page that has a copy.
pub(crate) fn head_link(doc: &ParsedDocument) -> Option<String> {
    doc.markdown_copy.as_ref()?;
    let href = ServedPath::for_markdown_copy(&doc.url_path)?.to_relative_url();
    Some(format!(r#"<link rel="alternate" type="text/markdown" href="{}">"#, moss_core::media::html_escape(&href)))
}

/// Writes the copies of a settled site, one at a time.
pub(crate) struct Copies<'a> {
    /// The pages that have one, by the address without its file name.
    pages: HashMap<String, &'a ParsedDocument>,
    /// The pages before and after each step of a series.
    neighbours: HashMap<&'a str, (Option<&'a str>, Option<&'a str>)>,
    /// The site's own address, once it has one.
    site_url: Option<&'a str>,
    dir_overrides: &'a HashMap<String, String>,
    /// Set when the source files are published: each copy ends with a link to its own.
    sources: Option<&'a crate::build::emit::source_copy::PublishedSource>,
    /// The line each copy opens with.
    bar: bar::Lines<'a>,
}

fn key(path: &str) -> String {
    let path = moss_core::resolve::fuzzy_path::percent_decode_path(path);
    let path = path.trim_start_matches('/');
    let path = path.strip_suffix("index.html").or_else(|| path.strip_suffix(".html")).unwrap_or(path);
    path.trim_end_matches('/').to_string()
}

/// `path` inside the site, as a URL two addresses can be compared through.
fn inside(path: &str) -> Option<url::Url> {
    let mut url = url::Url::parse("http://site.invalid/").ok()?;
    url.set_path(path);
    Some(url)
}

impl<'a> Copies<'a> {
    pub(crate) fn of(documents: &'a [ParsedDocument], site: &'a SiteBar, site_url: Option<&'a str>, dir_overrides: &'a HashMap<String, String>, sources: Option<&'a crate::build::emit::source_copy::PublishedSource>) -> Self {
        let pages = documents.iter().filter(|d| d.markdown_copy.is_some()).map(|d| (key(&d.url_path), d)).collect();
        let mut neighbours = HashMap::new();
        for home in documents.iter().filter(|d| d.kind == moss_core::PageKind::Folder && series::chrome_on(*d)) {
            let chain = series::chain(documents, home);
            for (i, page) in chain.iter().enumerate() {
                if series::series_parent(*page, documents).is_some_and(|parent| parent.url_path == home.url_path) {
                    let step = |at: Option<usize>| at.and_then(|at| chain.get(at)).map(|d| d.url_path.as_str());
                    neighbours.insert(page.url_path.as_str(), (step(i.checked_sub(1)), step(Some(i + 1))));
                }
            }
        }
        Self { pages, neighbours, site_url, dir_overrides, sources, bar: bar::Lines::of(documents, site) }
    }

    /// The copy of the page at `url_path`, for the file at `at`: its own
    /// address, or a former one, from where its relative addresses must work.
    pub(crate) fn text(&self, url_path: &str, at: &ServedPath) -> Option<String> {
        let doc = *self.pages.get(&key(url_path))?;
        let copy = doc.markdown_copy.as_ref()?;
        let here = inside(at.as_str())?;
        let page = inside(&doc.url_path)?;
        let from_here = |target: &url::Url| match here.make_relative(target) {
            // The folder `here` stands in, which `make_relative` writes as the site's root.
            Some(rel) if rel.is_empty() || rel.starts_with('/') => format!("./{}", rel.trim_start_matches('/')),
            Some(rel) => rel,
            None => "./".to_string(),
        };
        let to_page = |href: &str| {
            let Ok(mut target) = page.join(href) else { return href.to_string() };
            if target.host_str() != page.host_str() {
                return target.to_string();
            }
            let copy = self.pages.get(&key(target.path())).and_then(|d| ServedPath::for_markdown_copy(&d.url_path));
            if let Some(copy) = copy {
                target.set_path(copy.as_str());
            }
            from_here(&target)
        };
        let html = inside(&crate::build::scan::article_map::to_pretty_url(&doc.url_path)).map(|url| from_here(&url))?;
        let body = copy.with_addresses(&doc.label, &html, |place| match place {
            Place::Page(href) => to_page(href),
            Place::File(href) => page.join(href).map_or_else(|_| href.clone(), |target| from_here(&target)),
            Place::Elsewhere | Place::Listing(_) | Place::WebPage(..) => String::new(),
        });

        let mut out = self.front_matter(doc, &to_page);
        if let Some(line) = self.bar.line(doc, &to_page) {
            out.push_str(&format!("\n{line}\n"));
        }
        if !copy.titled && !doc.untitled && !doc.title.trim().is_empty() {
            out.push_str(&format!("\n# {}\n", text_to_markdown(&doc.title)));
        }
        // Under the title, whether that is moss's line or the body's own.
        let (heading, body) = match body.split_once('\n') {
            Some((first, rest)) if copy.titled && copy.when.is_some() && first.starts_with("# ") => (Some(first), rest.trim_start_matches('\n')),
            _ => (None, body.as_str()),
        };
        for part in [heading, copy.when.as_deref()].into_iter().flatten() {
            out.push_str(&format!("\n{part}\n"));
        }
        if !body.is_empty() {
            out.push('\n');
            out.push_str(body);
        }
        let source = self.sources.and_then(|published| published.link(doc));
        if let Some(file) = source.and_then(|served| inside(served.as_str())) {
            let gap = if out.ends_with('\n') { "\n" } else { "\n\n" };
            out.push_str(&format!("{gap}[{}]({})\n", crate::i18n::t(doc.lang, "source_file"), from_here(&file)));
        }
        Some(out)
    }

    /// The names BonBon reads, and no field of the author's or moss's own.
    fn front_matter(&self, doc: &ParsedDocument, to_page: &dyn Fn(&str) -> String) -> String {
        let description = doc.description.as_deref().map(crate::build::page::meta::strip_markdown_inline);
        let image = self.site_url.zip(doc.listing_cover().filter(|cover| is_picture(cover))).map(|(site, cover)| crate::build::feeds::json_feed::cover_url(cover, site, self.dir_overrides));
        let (previous, next) = self.neighbours.get(doc.url_path.as_str()).copied().unwrap_or_default();
        let neighbour = |url_path: Option<&str>| url_path.map(|path| to_page(&site_address(path)));
        let fields = [
            ("title", Some(doc.label.clone())),
            ("description", description),
            ("author", Some(doc.author.join(", "))),
            ("pubDate", doc.date.as_deref().and_then(crate::build::feeds::rss::date_to_rfc822)),
            ("link", self.site_url.map(|site| crate::build::feeds::rss::article_url(site, &crate::build::scan::article_map::to_pretty_url(&doc.url_path)))),
            ("image", image),
            ("urlPrev", neighbour(previous)),
            ("urlNext", neighbour(next)),
        ];
        let mut out = "---\n".to_string();
        for (name, value) in fields {
            if let Some(value) = value.map(|v| v.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|v| !v.is_empty()) {
                out.push_str(&format!("{name}: {}\n", yaml_text(&value)));
            }
        }
        out.push_str("---\n");
        out
    }
}

/// One line of text as a YAML value, quoted only where it would not read back as itself.
fn yaml_text(value: &str) -> String {
    let plain = serde_yaml::from_str::<serde_yaml::Value>(&format!("k: {value}")).is_ok_and(|read| read["k"].as_str() == Some(value));
    if plain { value.to_string() } else { serde_json::Value::from(value).to_string() }
}

/// What an article's date line says: its date, or an event's time and place.
fn date_line(doc: &ParsedDocument, has_content_folders: bool) -> Option<String> {
    use crate::build::page::shell::{ShellRegistry, ShellType};
    if ShellRegistry::select_shell_type(Some(doc), doc.url_path == "index.html", has_content_folders) != ShellType::Article {
        return None;
    }
    let line = crate::build::components::event_meta::text(doc)
        .or_else(|| Some(moss_core::i18n::dates::format_article_date(doc.date.as_deref()?, doc.lang)))?;
    Some(text_to_markdown(&line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_of_the_authors_own_is_left_in_the_text() {
        assert_eq!(filled("a \u{1}b\u{2} \u{1}0\u{2} c", |i| format!("<{i}>")), "a b\u{2} <0> c");
    }

    #[test]
    fn a_front_matter_value_is_quoted_only_where_yaml_needs_it() {
        for (value, written) in [("Note", "Note"), ("海边", "海边"), ("Tea: a history", "\"Tea: a history\""), ("2026", "\"2026\""), ("- one", "\"- one\""), ("a #b", "\"a #b\"")] {
            assert_eq!(yaml_text(value), written);
            let read: HashMap<String, String> = serde_yaml::from_str(&format!("k: {written}")).unwrap();
            assert_eq!(read["k"], value);
        }
    }

    #[test]
    fn a_listing_keeps_the_quote_or_list_it_stands_in() {
        let rows = ["- one".to_string(), "- two".to_string()];
        let put = |text: &str, rows: &[String]| {
            let mut copy = PageMarkdown { text: text.to_string(), ..Default::default() };
            copy.put_listing(1, rows);
            copy.text
        };
        let m = mark(1);
        assert_eq!(put(&format!("a\n\n{m}\n\nb\n"), &rows), "a\n\n- one\n- two\n\nb\n");
        assert_eq!(put(&format!("> a\n>\n> {m}\n"), &rows), "> a\n>\n> - one\n> - two\n");
        assert_eq!(put(&format!("- {m}\n"), &rows), "- - one\n  - two\n");
        assert_eq!(put(&format!("| a | {m} |\n"), &rows), "| a | one, two |\n");
        assert_eq!(put(&format!("a\n\n{m}\n\nb\n"), &[]), "a\n\nb\n");
    }
}
