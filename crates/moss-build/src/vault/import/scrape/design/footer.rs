//! The page's footer as markdown: its paragraphs and links, its menus and its
//! icon-only and social links each a line of links. A newsletter form whose
//! readers the import takes over becomes moss's own. Links come out absolute;
//! the writer rewrites the ones that point at pages the crawl wrote.

use std::collections::HashSet;

use scraper::{ElementRef, Html, Node};
use url::Url;

use super::facts::{collapse, norm_url, sel};
use crate::vault::import::widgets::html_to_markdown;

/// Elements that carry no footer text: behaviour, media and form controls.
const DROPPED: &[&str] = &[
    "script", "style", "noscript", "template", "form", "button", "input", "select", "textarea",
    "iframe", "svg", "img", "picture", "video", "audio", "canvas",
];

/// Block elements kept as they are for the converter; `address` is a paragraph.
const BLOCKS: &[&str] = &["p", "ul", "ol", "li", "h1", "h2", "h3", "h4", "h5", "h6", "div", "address", "section"];

/// Paragraphs standing for the sign-up block's fences until the markdown is made.
const CENTER_OPEN: &str = "mosscenteropen";
const SIGNUP: &str = "mosssignupform";
const CENTER_CLOSE: &str = "mosscenterclose";

/// Inline emphasis, kept only around some text.
const INLINE: &[&str] = &["strong", "b", "em", "i"];

/// How a site builder's or theme's footer credit opens.
const CREDIT_LEADS: &[&str] = &["powered by", "proudly powered by", "published with", "made with", "built with", "created with"];

/// True when `text` opens the way a builder's credit does.
pub(super) fn is_credit(text: &str) -> bool {
    let text = collapse(text).to_lowercase();
    CREDIT_LEADS.iter().any(|lead| text.starts_with(lead))
}

/// Hosts whose links are a site's social presence. Rows are matched as the
/// whole host or a parent domain of it.
const SOCIAL_HOSTS: &[&str] = &[
    "facebook.com", "instagram.com", "twitter.com", "x.com", "linkedin.com", "youtube.com",
    "vimeo.com", "tiktok.com", "pinterest.com", "github.com", "threads.net", "bsky.app",
    "behance.net", "dribbble.com", "soundcloud.com", "spotify.com", "medium.com", "tumblr.com",
    "flickr.com", "mastodon.social", "weibo.com", "t.me",
];

/// Ghost's members sign-up; the same attribute marks its sign-in form.
fn is_signup(el: ElementRef) -> bool {
    el.value().name() == "form" && el.value().attr("data-members-form").is_some_and(|kind| kind != "signin")
}

/// A markdown line holding links and the dots between them, nothing else.
fn is_link_line(line: &str) -> bool {
    line.split(" · ").all(|part| {
        part.starts_with('[')
            && part.ends_with(')')
            && part.split_once("](").is_some_and(|(_, url)| !url.contains(char::is_whitespace))
    })
}

/// `signup`: the site's readers come to moss, so its sign-up form stays one.
pub(super) fn read(doc: &Html, base: &Url, primary_nav: &HashSet<String>, signup: bool) -> Option<String> {
    let footer = doc.select(&sel("footer, [role=contentinfo]")).last().or_else(|| classed_footer(doc))?;
    let mut walk = Walk { base, primary_nav, signup, socials: Vec::new() };
    let html = walk.children(footer, false);
    let flow = html_to_markdown(&html).ok()?;
    let mut out = drop_invisible_lines(&flow);
    if !walk.socials.is_empty() {
        let links: Vec<String> = walk.socials.iter().map(|(label, url)| format!("[{label}]({url})")).collect();
        let after_links = out.lines().last().is_some_and(is_link_line);
        out.push_str(match out.is_empty() {
            true => "",
            false if after_links => " · ",
            false => "\n\n",
        });
        out.push_str(&links.join(" · "));
    }
    if out.contains(SIGNUP) {
        // The closing line of links sits under a rule, apart from the sign-up.
        if let Some((head, line)) = out.rsplit_once("\n\n").filter(|(_, l)| is_link_line(l)) {
            out = format!("{head}\n\n---\n\n{line}");
        }
        out = out
            .replace(&format!("{CENTER_OPEN}\n\n"), "::: {center}\n")
            .replace(SIGNUP, ":::subscribe\n:::")
            .replace(&format!("\n\n{CENTER_CLOSE}"), "\n:::");
    }
    (!out.is_empty()).then_some(out + "\n")
}

/// For a page with no footer element: the last outermost element whose class
/// or id has the exact token `footer`, outside article, main, header and nav.
fn classed_footer(doc: &Html) -> Option<ElementRef<'_>> {
    let is_footer = |e: &ElementRef| {
        ["class", "id"].iter().filter_map(|a| e.value().attr(a)).any(|v| v.split_whitespace().any(|t| t == "footer"))
    };
    doc.select(&sel("[class], [id]"))
        .filter(|e| is_footer(e))
        .filter(|e| {
            !e.ancestors().filter_map(ElementRef::wrap).any(|a| {
                is_footer(&a) || ["article", "main", "header", "nav"].contains(&a.value().name())
            })
        })
        .last()
}

struct Walk<'a> {
    base: &'a Url,
    primary_nav: &'a HashSet<String>,
    signup: bool,
    /// `(label, url)` in page order, one per URL.
    socials: Vec<(String, String)>,
}

impl Walk<'_> {
    fn children(&mut self, el: ElementRef, in_nav: bool) -> String {
        let mut out = String::new();
        for child in el.children() {
            match child.value() {
                Node::Text(t) => out.push_str(&moss_core::media::html_escape_attr(t)),
                Node::Element(_) => {
                    if let Some(c) = ElementRef::wrap(child) {
                        out.push_str(&self.element(c, in_nav));
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn element(&mut self, el: ElementRef, in_nav: bool) -> String {
        let name = el.value().name();
        if self.signup && is_signup(el) {
            return format!("<p>{SIGNUP}</p>");
        }
        if DROPPED.contains(&name) || (name != "a" && self.is_platform_credit(el)) {
            return String::new();
        }
        if in_nav && matches!(name, "ul" | "ol") {
            if let Some(line) = self.link_line(el) {
                return line;
            }
        }
        match name {
            "a" => self.anchor(el, in_nav),
            "br" => "<br>".to_string(),
            "nav" => self.children(el, true),
            n if BLOCKS.contains(&n) || INLINE.contains(&n) => {
                let inner = self.children(el, in_nav);
                if inner.trim().is_empty() {
                    return String::new();
                }
                let tag = if n == "address" { "p" } else { n };
                let block = format!("<{tag}>{inner}</{tag}>");
                // The block around the sign-up is its invitation: centred together.
                match self.signup && el.children().filter_map(ElementRef::wrap).any(is_signup) {
                    true => format!("<p>{CENTER_OPEN}</p>{block}<p>{CENTER_CLOSE}</p>"),
                    false => block,
                }
            }
            _ => self.children(el, in_nav),
        }
    }

    /// A menu whose every item is one link, as one paragraph of links.
    fn link_line(&mut self, list: ElementRef) -> Option<String> {
        let mut links = Vec::new();
        for item in list.children().filter_map(ElementRef::wrap) {
            let item = self.children(item, true);
            let link = item.trim();
            if link.is_empty() {
                continue;
            }
            if !link.starts_with("<a ") || !link.ends_with("</a>") || link.matches("<a ").count() != 1 {
                return None;
            }
            links.push(link.to_string());
        }
        (!links.is_empty()).then(|| format!("<p>{}</p>", links.join(" · ")))
    }

    /// "Powered by <a>Builder</a> & <a>Theme</a>": the old platform's credit,
    /// the lead and off-site links with only joiners between. It no longer
    /// describes the site once moss builds it. Any other words ("Made with
    /// support from <a>a funder</a>") make it a person's line, which stays.
    fn is_platform_credit(&self, el: ElementRef) -> bool {
        let outside_links: String = el
            .descendants()
            .filter(|n| !n.ancestors().take_while(|a| a.id() != el.id()).any(|a| a.value().as_element().is_some_and(|e| e.name() == "a")))
            .filter_map(|n| n.value().as_text().map(|t| t.to_string()))
            .collect();
        let text = collapse(&el.text().collect::<String>()).to_lowercase();
        let Some(lead) = CREDIT_LEADS.iter().find(|lead| text.starts_with(**lead)) else {
            return false;
        };
        let rest = collapse(&outside_links).to_lowercase();
        let rest = rest.strip_prefix(lead).unwrap_or(&rest);
        if rest.split_whitespace().any(|word| word != "and" && word.chars().any(char::is_alphanumeric)) {
            return false;
        }
        let site = |u: &Url| u.host_str().map(|h| h.trim_start_matches("www.").to_lowercase());
        let hosts: Vec<_> = el.select(&sel("a[href]")).filter_map(|a| self.base.join(a.value().attr("href")?).ok()).map(|u| site(&u)).collect();
        !hosts.is_empty() && hosts.iter().all(|h| h.is_some() && *h != site(self.base))
    }

    fn anchor(&mut self, el: ElementRef, in_nav: bool) -> String {
        let Some(url) = el
            .value()
            .attr("href")
            .map(str::trim)
            .filter(|h| !h.starts_with('#'))
            .and_then(|h| self.base.join(h).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https" | "mailto" | "tel"))
        else {
            return String::new();
        };
        if in_nav && norm_url(url.as_str()).is_some_and(|k| self.primary_nav.contains(&k)) {
            return String::new();
        }
        let text = collapse(&shown_text(el));
        let host = url.host_str().map(|h| h.trim_start_matches("www.").to_lowercase());
        let is_social = host.as_deref().is_some_and(|h| {
            SOCIAL_HOSTS.iter().any(|s| h == *s || h.ends_with(&format!(".{s}")))
        });
        if text.is_empty() || is_social {
            let svg_title = el.select(&sel("svg title")).next().map(|t| collapse(&t.text().collect::<String>()));
            let label = [text, attr(el, "aria-label"), attr(el, "title"), svg_title.unwrap_or_default()]
                .into_iter()
                .find(|l| !l.is_empty())
                .or(host)
                .unwrap_or_else(|| url.path().to_string());
            let label = label.replace(['[', ']'], " ");
            if !self.socials.iter().any(|(_, u)| u == url.as_str()) {
                self.socials.push((collapse(&label), url.to_string()));
            }
            return String::new();
        }
        format!("<a href=\"{}\">{}</a>", moss_core::media::html_escape_attr(url.as_str()), moss_core::media::html_escape_attr(&text))
    }
}

/// An element's text outside `DROPPED` elements: an inline SVG's styles and
/// title are not words on the page.
fn shown_text(el: ElementRef) -> String {
    el.descendants()
        .filter_map(|n| n.value().as_text().map(|t| (n, t)))
        .filter(|(n, _)| {
            !n.ancestors()
                .take_while(|a| a.id() != el.id())
                .filter_map(ElementRef::wrap)
                .any(|a| DROPPED.contains(&a.value().name()))
        })
        .map(|(_, t)| &**t)
        .collect()
}

/// `text` without lines that show nothing (whitespace and zero-width characters
/// only), runs of blank lines folded to one, trimmed.
fn drop_invisible_lines(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        let blank = line.chars().all(|c| c.is_whitespace() || matches!(c, '\u{200B}' | '\u{FEFF}'));
        if blank && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        out.push(if blank { "" } else { line });
    }
    out.join("\n").trim().to_string()
}

fn attr(el: ElementRef, name: &str) -> String {
    el.value().attr(name).map(collapse).unwrap_or_default()
}

#[cfg(test)]
#[path = "footer_tests.rs"]
mod tests;
