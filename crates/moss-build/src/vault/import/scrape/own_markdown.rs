//! A site's own markdown for its posts, read from its RSS feed.
//!
//! A feed item may carry the author's markdown beside its HTML in
//! `<source:markdown>` (<https://source.scripting.com/>). When it does, that
//! text becomes the post's body instead of a conversion of the page's HTML.
//! A feed usually lists only recent posts; every other page still imports
//! from its HTML.

use std::collections::HashMap;

use moss_core::ast::parser::{parser_options, pulldown};
use pulldown_cmark::Event;
use url::Url;

use super::fetch::Client;
use super::scope::{bare_host, left_site_by_redirect, UrlScope};
use crate::vault::import::widgets::{carry_widgets, html_to_markdown, WidgetCount};

const SOURCE_NS: &str = "http://source.scripting.com/";
/// Feeds tried per crawl: a page may declare its comments or a category feed too.
const MAX_FEEDS: usize = 3;

/// The author's markdown by post, keyed by [`key`].
#[derive(Debug, Default)]
pub(crate) struct OwnMarkdown(HashMap<String, String>);

impl OwnMarkdown {
    /// The first RSS feed `page_html` declares on the crawl's own site that
    /// carries any markdown. No such feed gives an empty map.
    pub(crate) async fn read(page_html: &str, page_url: &str, scope: &UrlScope, client: &Client) -> Self {
        for feed_url in feeds_on_site(page_html, page_url, scope) {
            if let Ok(bytes) = super::fetch::fetch_raw_bytes(&feed_url, client).await {
                let own = Self::parse(&String::from_utf8_lossy(&bytes), &scope.bare_host());
                if !own.0.is_empty() {
                    return own;
                }
            }
        }
        Self::default()
    }

    /// Items whose link is on `site_host` and whose markdown is not blank.
    fn parse(feed: &str, site_host: &str) -> Self {
        let Ok(xml) = roxmltree::Document::parse(feed) else {
            return Self::default();
        };
        let posts = xml
            .descendants()
            .filter(|n| n.has_tag_name("item"))
            .filter_map(|item| {
                let link = item.children().find(|c| c.has_tag_name("link"))?.text()?.trim();
                let markdown = item.children().find(|c| c.has_tag_name((SOURCE_NS, "markdown")))?.text()?;
                let url = Url::parse(link).ok()?;
                (bare_host(url.host_str()?) == site_host && !markdown.trim().is_empty())
                    .then(|| (key(&url), markdown.to_string()))
            })
            .collect();
        Self(posts)
    }

    pub(crate) fn get(&self, page_url: &str) -> Option<&str> {
        let url = Url::parse(page_url).ok()?;
        self.0.get(&key(&url)).map(String::as_str)
    }
}

/// A post's identity across the ways a feed and a crawl spell one address:
/// scheme, a leading `www.`, a trailing `/` and the fragment do not count.
fn key(url: &Url) -> String {
    let path = url.path();
    let path = if path.len() > 1 { path.trim_end_matches('/') } else { path };
    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    format!("{}{}{path}{query}", bare_host(url.host_str().unwrap_or("")), url.port().map(|p| format!(":{p}")).unwrap_or_default())
}

fn feeds_on_site(html: &str, page_url: &str, scope: &UrlScope) -> Vec<String> {
    let selector = scraper::Selector::parse(r#"link[rel~="alternate"][type="application/rss+xml"][href]"#).expect("static selector");
    let Ok(base) = Url::parse(page_url) else {
        return Vec::new();
    };
    scraper::Html::parse_document(html)
        .select(&selector)
        .filter_map(|link| base.join(link.value().attr("href")?).ok().map(String::from))
        .filter(|feed| !left_site_by_redirect(scope, feed))
        .take(MAX_FEEDS)
        .collect()
}

/// The author's markdown, with every top-level block that holds raw HTML
/// converted the way an imported page's HTML is: an iframe becomes an embed,
/// an `<img>` a picture, and scripts and event handlers are dropped. Every
/// other block keeps the author's text byte for byte.
pub(crate) fn prepare(markdown: &str, page_url: &Url) -> (String, WidgetCount) {
    let options = parser_options(false);
    let mut with_html = Vec::new();
    let (mut depth, mut block, mut has_html) = (0usize, 0..0, false);
    let mut events = pulldown(markdown, options).into_offset_iter();
    for (event, range) in events.by_ref() {
        // allow:math-events-ignored Only block bounds are read here; every block's text, math included, is kept byte for byte.
        match event {
            Event::Start(_) => {
                if depth == 0 {
                    (block, has_html) = (range, false);
                }
                depth += 1;
            }
            Event::End(_) => {
                depth -= 1;
                if depth == 0 && has_html {
                    with_html.push(block.clone());
                }
            }
            Event::Html(_) | Event::InlineHtml(_) => has_html = true,
            _ => {}
        }
    }

    // A block is rendered alone, so it carries the document's link
    // definitions for its `[text][label]` links to resolve.
    let definitions: String = events
        .reference_definitions()
        .iter()
        .filter_map(|(_, def)| markdown.get(def.span.clone()))
        .map(|def| format!("\n\n{def}"))
        .collect();

    let mut widgets = WidgetCount::default();
    let mut out = String::with_capacity(markdown.len());
    let mut at = 0;
    for range in with_html {
        let source = markdown.get(range.clone()).unwrap_or_default();
        let mut html = String::new();
        pulldown_cmark::html::push_html(&mut html, pulldown(&format!("{source}{definitions}"), options));
        let (carried, found) = carry_widgets(&html, page_url);
        widgets.carried_kinds.extend(found.carried_kinds);
        widgets.dropped_kinds.extend(found.dropped_kinds);
        let converted = html_to_markdown(&carried).unwrap_or_else(|_| {
            widgets.dropped_kinds.push("a block of HTML that could not be converted".to_string());
            String::new()
        });
        out.push_str(markdown.get(at..range.start).unwrap_or_default());
        out.push_str(converted.trim());
        if source.ends_with('\n') {
            out.push('\n');
        }
        at = range.end;
    }
    out.push_str(markdown.get(at..).unwrap_or_default());
    (out, widgets)
}

#[cfg(test)]
#[path = "own_markdown_tests.rs"]
mod tests;
