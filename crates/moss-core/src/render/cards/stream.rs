//! `style: stream`: each page drawn whole, one after another.
//!
//! A page that cannot be drawn whole is drawn as a row of its title and
//! opening words: a folder (its listing is not part of its body), a page
//! whose body the host cannot give (one that lists folders itself, whose body
//! depends on which pages were expanded first), and the page the listing
//! sits on.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::i18n::dates;
use crate::i18n::Language;
use crate::media::{html_escape, Placement};
use crate::page::card::{CardHost, ChildItemProps};
use crate::page::site_page::SitePage;
use crate::render::html_tags::{rewrite_tags, tags, Edit};

/// How a stream listing is drawn on the page that holds it.
pub struct StreamAsk<'a> {
    /// The address of the page the listing is drawn on.
    pub host_url_path: &'a str,
    /// Each body's relative references resolve from its own page, so they are
    /// rebased to the listing's directory. Off when the host's bodies already
    /// resolve from the document's base.
    pub rebase: bool,
    /// A body `![[folder/|…]]` embed rather than the page's own listing.
    pub is_embed: bool,
    pub placement: &'a Placement,
    /// Every picture loads lazily, the first included.
    pub lazy_cards: bool,
    /// The id prefixes already taken on the page, shared by every listing on it.
    pub id_scopes: Option<&'a RefCell<IdScopes>>,
    /// The listed pages of one thread are drawn as one unit.
    pub fold_threads: bool,
}

/// Whether the listing on `host_url` may draw `page` whole, before asking the
/// host for its body.
pub fn drawn_whole<P: SitePage + ?Sized>(page: &P, host_url: &str) -> bool {
    !page.is_folder_index() && !page.is_pageless_entry() && page.url_path() != host_url
}

/// The listing: one `h-entry` per page, in the order given. With
/// `fold_threads`, the pages of one thread are one unit, placed where the
/// listing first reaches one of them, its parts in thread order.
pub fn render<P: SitePage>(sorted: &[&ChildItemProps], pages: &[&P], host: &impl CardHost<P>, ask: &StreamAsk<'_>) -> String {
    if sorted.is_empty() {
        return String::new();
    }
    let to_dir = dir_segments(ask.host_url_path);
    let by_url: HashMap<&str, &P> = pages.iter().map(|p| (p.url_path(), *p)).collect();
    let listed: HashMap<&str, usize> = sorted.iter().enumerate().filter_map(|(at, p)| Some((by_url.get(p.url_path.as_str())?.source_path()?, at))).collect();
    let own_scopes = RefCell::new(IdScopes::default());
    let mut scopes = ask.id_scopes.unwrap_or(&own_scopes).borrow_mut();
    let typesetting = host.typesetting();
    let mut drawn = 0usize;
    let mut item = |props: &ChildItemProps, page: &P| {
        let n = drawn;
        drawn += 1;
        let date = date_link(props, page.lang(), typesetting);
        let body = drawn_whole(page, ask.host_url_path).then(|| host.listed_body(page)).flatten();
        let Some(body) = body else {
            let summary = props
                .description
                .as_deref()
                .filter(|_| !page.untitled())
                .map(|d| format!(r#"<p class="p-summary">{}</p>"#, crate::page::excerpt::render_description_html(d)))
                .unwrap_or_default();
            return format!(r#"<article class="moss-stream-item moss-stream-row h-entry">{}{summary}{date}</article>"#, heading(props));
        };
        let body = without_title(&body);
        let body = if ask.rebase { rebase_html(&body, page.url_path(), &to_dir) } else { body };
        let mut body = scopes.scope(&demote_headings(&body), page.url_path(), n);
        // The listing's first picture may take the eager slot the page left open.
        if n > 0 || ask.lazy_cards {
            body = lazy_pictures(&body);
        }
        let title = if page.untitled() { String::new() } else { heading(props) };
        format!(r#"<article class="moss-stream-item h-entry">{title}<div class="moss-stream-body e-content">{body}</div>{date}</article>"#)
    };
    let mut items = String::new();
    let mut threads_drawn = HashSet::new();
    for props in sorted {
        let Some(page) = by_url.get(props.url_path.as_str()) else { continue };
        let thread: Vec<usize> = page.thread().filter_map(|m| listed.get(m).copied()).collect();
        if !ask.fold_threads || thread.len() < 2 {
            items.push_str(&item(props, page));
            continue;
        }
        if !threads_drawn.insert(thread[0]) {
            continue;
        }
        items.push_str(&thread_unit(&thread, sorted, &by_url, page.lang(), &mut item));
    }
    let place = crate::render::placement::placement_attrs(ask.placement);
    format!(
        r#"<div class="moss-stream{}"{}{}{}>{items}</div>"#,
        place.align_suffix(),
        place.data_width_attr,
        place.size_style_attr,
        if ask.is_embed { " data-embed" } else { "" },
    )
}

/// A thread's listed pages as one unit: all of them up to three, else the
/// first, a link to the newest saying how many are left out, and the last two.
fn thread_unit<P>(
    thread: &[usize],
    sorted: &[&ChildItemProps],
    by_url: &HashMap<&str, &P>,
    lang: Language,
    item: &mut dyn FnMut(&ChildItemProps, &P) -> String,
) -> String {
    let mut draw = |at: usize| by_url.get(sorted[at].url_path.as_str()).map(|page| item(sorted[at], page)).unwrap_or_default();
    let inner = if thread.len() <= 3 {
        thread.iter().map(|at| draw(*at)).collect::<String>()
    } else {
        let newest = sorted[thread[thread.len() - 1]];
        let href = newest.permalink.as_ref().or(newest.url.as_ref()).cloned().unwrap_or_default();
        let more = crate::i18n::t(lang, "thread_more").replace("{n}", &(thread.len() - 3).to_string());
        let fold = format!(r#"<a class="moss-stream-thread-more" href="{}">{}</a>"#, html_escape(&href), html_escape(&more));
        format!("{}{fold}{}{}", draw(thread[0]), draw(thread[thread.len() - 2]), draw(thread[thread.len() - 1]))
    };
    format!(r#"<div class="moss-stream-thread">{inner}</div>"#)
}

fn date_link(props: &ChildItemProps, lang: Language, typesetting: Option<&str>) -> String {
    let (Some(href), Some(raw), Some(_)) = (props.permalink.as_ref().or(props.url.as_ref()), props.date_raw.as_deref(), props.date_display.as_ref()) else {
        return String::new();
    };
    let Some(day) = dates::datetime_attr(raw) else { return String::new() };
    let day_shown = dates::format_display_date(raw, lang, typesetting);
    // Two posts of one day read apart by their time, when the date has one.
    let (iso, shown) = match dates::clock_time(raw).filter(|_| day.len() == 10) {
        Some(clock) => (format!("{day}T{clock}"), dates::with_clock(&day_shown, clock, lang)),
        None => (day, day_shown),
    };
    let shown = html_escape(&shown);
    format!(r#"<p class="moss-stream-date"><a class="u-url" href="{}"><time class="dt-published" datetime="{iso}">{shown}</time></a></p>"#, html_escape(href))
}

fn heading(props: &ChildItemProps) -> String {
    let title = html_escape(&props.title);
    match props.url.as_deref() {
        Some(href) => format!(r#"<h2 class="moss-stream-title p-name"><a href="{}">{title}</a></h2>"#, html_escape(href)),
        None => format!(r#"<h2 class="moss-stream-title p-name">{title}</h2>"#),
    }
}

/// Headings one level down: the listing's own page owns the `h1`.
fn demote_headings(html: &str) -> String {
    rewrite_tags(html, |tag| {
        let level = tag.name.strip_prefix('h').and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=5).contains(n))?;
        Some(tag.rewritten(&format!("h{}", level + 1), |_| Edit::Keep, ""))
    })
    .into_owned()
}

/// Pictures that load lazily, never competing with the page's own opening
/// picture for the one eager slot.
fn lazy_pictures(html: &str) -> String {
    rewrite_tags(html, |tag| {
        (tag.name == "img" && !tag.closing).then(|| {
            tag.rewritten(tag.name, |a| if matches!(a.name, "loading" | "fetchpriority") { Edit::Drop } else { Edit::Keep }, r#" loading="lazy""#)
        })
    })
    .into_owned()
}

// ---- a listed page's body, as another page draws it ---------------------------
//
// A page's HTML is written for its own address. A listing that draws it
// elsewhere drops the title heading the listing draws itself and rewrites the
// relative references so they resolve from the listing's directory.

/// Directory of a served page, as segments: `board/sub/index.html` is
/// `["board", "sub"]`.
pub fn dir_segments(url_path: &str) -> Vec<String> {
    let dir = url_path.rsplit_once('/').map_or("", |(dir, _)| dir);
    dir.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect()
}

/// The path from directory `from` to `to_segments`, `../` as needed.
pub fn relative(from: &[String], to: &[String]) -> String {
    let common = from.iter().zip(to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<&str> = vec![".."; from.len() - common];
    parts.extend(to[common..].iter().map(String::as_str));
    parts.join("/")
}

/// Rewrite the relative references in a page body so they resolve from
/// `to_dir` instead of from the page `page_url_path`.
pub fn rebase_html(html: &str, page_url_path: &str, to_dir: &[String]) -> String {
    let page_dir = dir_segments(page_url_path);
    let rebase_one = |url: &str| -> String {
        let skip = url.is_empty()
            || url.starts_with('/')
            || url.starts_with('#')
            || url.contains("://")
            || url.split(':').next().is_some_and(|scheme| url.contains(':') && scheme.chars().all(|c| c.is_ascii_alphabetic()));
        if skip {
            return url.to_string();
        }
        let (path, suffix) = match url.find(['?', '#']) {
            Some(i) => url.split_at(i),
            None => (url, ""),
        };
        let mut segments = page_dir.clone();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    segments.pop();
                }
                other => segments.push(other.to_string()),
            }
        }
        let mut rebased = relative(to_dir, &segments);
        if path.ends_with('/') && !rebased.is_empty() {
            rebased.push('/');
        }
        if rebased.is_empty() {
            rebased.push_str("./");
        }
        format!("{rebased}{suffix}")
    };
    let rebase_attr = |attr: &crate::render::html_tags::Attr<'_>| -> Option<String> {
        let value = match attr.name {
            "srcset" => attr
                .value
                .split(", ")
                .map(|candidate| match candidate.split_once(' ') {
                    Some((url, descriptor)) => format!("{} {descriptor}", rebase_one(url)),
                    None => rebase_one(candidate),
                })
                .collect::<Vec<_>>()
                .join(", "),
            "src" | "poster" | "href" | "xlink:href" => rebase_one(attr.value),
            _ => return None,
        };
        (value != attr.value).then_some(value)
    };
    rewrite_tags(html, |tag| {
        if tag.closing || !tag.attrs().any(|a| rebase_attr(&a).is_some()) {
            return None;
        }
        Some(tag.rewritten(tag.name, |a| rebase_attr(a).map_or(Edit::Keep, Edit::Value), ""))
    })
    .into_owned()
}

/// The body without the heading moss draws from the page's title, nor the
/// editor's source-line markers: the drawing page has its own of both.
// char-aligned: every index is 0, a length, or an ASCII marker found by `find` plus its length.
#[allow(clippy::string_slice)]
pub fn without_title(html: &str) -> String {
    let title = tags(html).find(|(_, t)| t.name == "h1" && !t.closing && t.attr("class") == Some("moss-article-title"));
    let without = title.and_then(|(span, _)| {
        let end = span.end + html[span.end..].find("</h1>")? + "</h1>".len();
        let end = end + usize::from(html[end..].starts_with('\n'));
        Some(format!("{}{}", &html[..span.start], &html[end..]))
    });
    let html = without.as_deref().unwrap_or(html);
    crate::render::html_tags::strip_source_annotations(html).into_owned()
}

/// The ids in one document (a page, or a feed), so each body drawn into it
/// keeps its ids apart from every other body's and from the document's own.
#[derive(Default)]
pub struct IdScopes {
    used: HashSet<String>,
    taken_ids: HashSet<String>,
}

impl IdScopes {
    /// Scopes for a document whose own HTML already defines the ids in `html`.
    pub fn around(html: &str) -> Self {
        Self { used: Default::default(), taken_ids: ids_in(html).into_iter().map(str::to_string).collect() }
    }

    /// `body`, the body of the page at `url_path`, with its ids under a prefix
    /// no other body here has and that makes none of its ids one the document
    /// already holds.
    ///
    /// moss slugs keep CJK as written, and pretty URLs all end in `index.html`,
    /// so the prefix is the slugified directory part; where that is taken or
    /// would collide (`posts/a` holding `b-intro` against `posts/a-b` holding
    /// `intro`, or the root, which slugifies to nothing) the body's position
    /// decides.
    pub fn scope(&mut self, body: &str, url_path: &str, index: usize) -> String {
        let ids = ids_in(body);
        let stem = url_path.strip_suffix("index.html").or_else(|| url_path.strip_suffix(".html")).unwrap_or(url_path);
        let mut scope = crate::slug::slugify_path_segments(stem).replace('/', "-");
        let mut ordinal = index + 1;
        let clashes = |scope: &str| ids.iter().any(|id| self.taken_ids.contains(&format!("{scope}-{id}")));
        while scope.is_empty() || self.used.contains(&scope) || clashes(&scope) {
            scope = format!("item-{ordinal}");
            ordinal += 1;
        }
        self.taken_ids.extend(ids.iter().map(|id| format!("{scope}-{id}")));
        self.used.insert(scope.clone());
        scope_ids(body, &scope)
    }
}

fn ids_in(html: &str) -> HashSet<&str> {
    tags(html).filter(|(_, t)| !t.closing).filter_map(|(_, t)| t.attr("id")).filter(|id| !id.is_empty()).collect()
}

/// Every id `html` defines, and every reference to one of them, under `scope`:
/// fragment links, `xlink:href`, SVG `url(#…)`, a label's `for` and the
/// `aria-*` attributes that name ids (each token of a list). A reference to an
/// id the body does not define is left alone.
fn scope_ids(html: &str, scope: &str) -> String {
    let ids = ids_in(html);
    if ids.is_empty() {
        return html.to_string();
    }
    // A browser percent-decodes a fragment before matching it to an id.
    let names_ours = |name: &str| ids.contains(crate::resolve::fuzzy_path::percent_decode_path(name).as_str());
    let scoped = |attr: &crate::render::html_tags::Attr<'_>| -> Option<String> {
        let value = match attr.name {
            "id" | "for" | "aria-labelledby" | "aria-describedby" | "aria-controls" | "aria-owns" | "aria-details" | "aria-errormessage" | "aria-flowto"
            | "aria-activedescendant" => {
                let is_id = attr.name == "id";
                let tokens: Vec<String> =
                    attr.value.split(' ').map(|t| if !t.is_empty() && (is_id || ids.contains(t)) { format!("{scope}-{t}") } else { t.to_string() }).collect();
                tokens.join(" ")
            }
            "href" | "xlink:href" => match attr.value.strip_prefix('#') {
                Some(name) if names_ours(name) => format!("#{scope}-{name}"),
                _ => return None,
            },
            _ => scope_url_refs(attr.value, scope, &names_ours)?,
        };
        (value != attr.value).then_some(value)
    };
    rewrite_tags(html, |tag| {
        if tag.closing || !tag.attrs().any(|a| scoped(&a).is_some()) {
            return None;
        }
        Some(tag.rewritten(tag.name, |a| scoped(a).map_or(Edit::Keep, Edit::Value), ""))
    })
    .into_owned()
}

/// `value` with each `url(#id)` or `url('#id')` naming one of ours under
/// `scope`, as an SVG paint or a `style` writes it.
// char-aligned: every index is 0, a length, or an ASCII marker found by `find` plus its length.
#[allow(clippy::string_slice)]
fn scope_url_refs(value: &str, scope: &str, names_ours: &dyn Fn(&str) -> bool) -> Option<String> {
    if !value.contains("url(") {
        return None;
    }
    let mut out = String::with_capacity(value.len() + scope.len());
    let mut rest = value;
    while let Some(at) = rest.find("url(") {
        let open = at + "url(".len() + usize::from(rest[at + 4..].starts_with('\''));
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let Some(fragment) = rest.strip_prefix('#') else { continue };
        let name = &fragment[..fragment.find(['"', '\'', ')']).unwrap_or(fragment.len())];
        let name = name.split(char::is_whitespace).next().unwrap_or(name);
        if names_ours(name) {
            out.push_str(&format!("#{scope}-"));
            rest = fragment;
        }
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
