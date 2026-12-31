//! RSS Feed Generation
//!
//! Generates RSS 2.0 feeds from site articles for subscription.

use crate::build::markdown::AnalyticsConfig;
use moss_core::render::image::{
    synthesize_image_html, ImageContext, ImageRenderOptions,
};
use crate::build::types::ParsedDocument;
use std::collections::HashMap;
use moss_core::asset_snapshot::AssetSnapshot;

/// True when the document has an absolute `external_url:` in its frontmatter —
/// a linkblog page whose canonical home is the outlet, not the local site.
/// Thin wrapper over the shared `scan::page_map::external_url` helper.
fn has_external_url(doc: &ParsedDocument) -> bool {
    crate::build::scan::page_map::external_url(&doc.raw_frontmatter).is_some()
}

/// Percent-encode the path portion of an absolute URL, preserving the scheme
/// and host. Distinct from moss-core's [`percent_encode_url`], which is for
/// relative URLs without a scheme — feeding `https://example.com/...` to
/// that function would encode `https:` (the keep-list excludes `:`). After
/// splitting off scheme+host, the path part is delegated to
/// [`percent_encode_path_segments`] so the byte set matches wikilink-resolved
/// asset paths in HTML output.
///
/// [`percent_encode_url`]: moss_core::resolve::fuzzy_path::percent_encode_url
/// [`percent_encode_path_segments`]: moss_core::resolve::fuzzy_path::percent_encode_path_segments
/// Percent-encode only the PATH of an already-built absolute URL, leaving
/// `scheme://host` verbatim — encoding the host would corrupt it, and feed
/// readers reject a corrupted authority outright. Non-absolute input (no `://`,
/// or no `/` after the host) is returned unchanged rather than guessed at.
fn percent_encode_feed_url(url: &str) -> String {
    // scheme://host passes through verbatim; only the path is encoded.
    let Some((scheme, after_scheme)) = url.split_once("://") else {
        return url.to_string();
    };
    let Some((host, path_rel)) = after_scheme.split_once('/') else {
        return url.to_string();
    };
    let path = format!("/{path_rel}"); // allow:served-path-url-construct (re-assembles an already-built URL for percent-encoding, constructs nothing)
    format!(
        "{scheme}://{host}{}",
        moss_core::resolve::fuzzy_path::percent_encode_path_segments(&path)
    )
}

/// Convert a date string (YYYY-MM-DD, YYYY-MM, or YYYY) to RFC 822 format for
/// RSS. A missing month or day defaults to 1 — RFC 822 has no partial form,
/// and a feed entry with a coarse timestamp orders better than one with none.
/// Returns None if the date cannot be parsed.
pub(crate) fn date_to_rfc822(date_str: &str) -> Option<String> {
    let pd = moss_core::date::parse_partial_date(date_str)?;
    let year = pd.year;
    let month = pd.month.unwrap_or(1);
    let day = pd.day.unwrap_or(1);

    let month_name = match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => return None,
    };

    // RFC 822 format: "DD Mon YYYY 00:00:00 +0000"
    Some(format!("{:02} {} {} 00:00:00 +0000", day, month_name, year))
}

/// Rewrite internal links in HTML content to append UTM parameters.
/// Internal links are relative (starting with `./`, `../`, `/`) or absolute matching `site_url`.
fn add_utm_to_internal_links(html: &str, site_url: &str) -> String {
    let mut result = String::with_capacity(html.len());
    let mut remaining = html;

    while let Some((before, after_href)) = remaining.split_once("href=\"") {
        // Copy everything up to and including href="
        result.push_str(before);
        result.push_str("href=\"");
        remaining = after_href;

        // Find the closing quote
        if let Some((url, after_quote)) = after_href.split_once('"') {
            // Links arrive absolute (`for_readers`), so the site's own start with its address.
            let is_internal = url.starts_with(site_url);

            if is_internal && !url.contains("utm_source=") {
                let separator = if url.contains('?') { "&" } else { "?" };
                result.push_str(&format!(
                    "{}{}utm_source=rss&utm_medium=feed",
                    url, separator
                ));
            } else {
                result.push_str(url);
            }

            result.push('"');
            remaining = after_quote;
        }
    }

    result.push_str(remaining);
    result
}

/// How many articles a feed lists. A reader keeps the items it has already
/// fetched, and a feed of every article is a few megabytes each subscriber
/// downloads on every poll and each publish re-sends whenever any article changes.
const FEED_ARTICLES: usize = 20;

/// The articles a site feed lists: the newest [`FEED_ARTICLES`] with a date
/// that may be named outside the site, newest first. A linkblog page
/// (`external_url:`) is left out: its home is the outlet, which has its own feed.
/// A date shared by several articles orders them by address, never by the order
/// the disk listed their files.
pub(crate) fn feed_articles(documents: &[ParsedDocument]) -> Vec<&ParsedDocument> {
    let mut articles: Vec<&ParsedDocument> = documents
        .iter()
        .filter(|doc| doc.date.is_some())
        .filter(|doc| doc.is_named_outside())
        .filter(|doc| !has_external_url(doc))
        .collect();
    articles.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.url_path.cmp(&b.url_path)));
    articles.truncate(FEED_ARTICLES);
    articles
}

/// An article's absolute address, as a feed item names it.
pub(crate) fn article_url(site_url: &str, url_path: &str) -> String {
    percent_encode_feed_url(&format!("{}/{}", site_url.trim_end_matches('/'), url_path.trim_start_matches('/')))
}

/// The articles both feeds list, each with its body as a feed carries it. Its
/// ids are scoped, since one feed holds many articles and three footnoted ones
/// would otherwise each ship an `fn-1`. Math and diagrams become the hosted PNGs
/// email uses, because feed readers strip inline `<svg>` and the figure would
/// vanish; refused-math `<code>` passes through. Computed once for `rss.xml`
/// and `feed.json`: rewriting every body is most of either feed's cost.
pub(crate) fn feed_items<'a>(documents: &'a [ParsedDocument], site_url: &str, never_made: &HashMap<String, String>) -> Vec<(&'a ParsedDocument, String)> {
    let mut scopes = moss_core::render::cards::stream::IdScopes::default();
    feed_articles(documents)
        .into_iter()
        .enumerate()
        .map(|(index, article)| {
            let body = crate::build::feeds::calendar::strip_links_paragraphs(&article.html_content);
            let page = article_url(site_url, &article.url_path);
            let html = for_readers(&scopes.scope(&body, &article.url_path, index), &page, site_url, &article.url_path, never_made);
            let html = crate::build::emit::math_png::swap_math_svgs_for_email_imgs(html.trim_start(), site_url);
            (article, crate::build::emit::diagram_png::swap_diagram_figures_for_feed_imgs(&html, site_url))
        })
        .collect()
}

/// The body as a reader elsewhere sees it. The title goes, since every reader
/// shows the item's own, and so do the editor's `data-source-*` attributes.
/// Links and pictures become absolute; a fragment link stays relative, so it
/// still jumps within the item. `srcset` and `<source>` go, since their
/// candidates are relative and `src` already names the picture.
fn for_readers(html: &str, page: &str, site: &str, doc_url_path: &str, never_made: &HashMap<String, String>) -> String {
    lol_html::rewrite_str(html, lol_html::RewriteStrSettings {
        element_content_handlers: vec![
            lol_html::element!("h1.moss-article-title", |el| {
                el.remove();
                Ok(())
            }),
            lol_html::element!("*", |el| {
                let editor: Vec<String> =
                    el.attributes().iter().map(|a| a.name()).filter(|n| n.starts_with("data-source")).collect();
                for name in editor {
                    el.remove_attribute(&name);
                }
                Ok(())
            }),
            lol_html::element!("a[href]", |el| {
                if let Some(href) = el.get_attribute("href").filter(|h| !h.starts_with('#')) {
                    el.set_attribute("href", &crate::syndication::shape::absolute(&href, page, site))?;
                }
                Ok(())
            }),
            lol_html::element!("img", |el| {
                if crate::syndication::shape::drop_dark_twin(el) { return Ok(()); }
                if let Some(src) = el.get_attribute("src") {
                    let src = crate::build::markdown::html_post::original_src(&src, doc_url_path, never_made).unwrap_or(src);
                    el.set_attribute("src", &crate::syndication::shape::absolute(&src, page, site))?;
                }
                el.remove_attribute("srcset");
                el.remove_attribute("sizes");
                Ok(())
            }),
            lol_html::element!("source", |el| {
                el.remove();
                Ok(())
            }),
        ],
        ..Default::default()
    })
    .unwrap_or_else(|_| html.to_string())
}

/// `rss.xml`, RSS 2.0, from the bodies [`feed_items`] made.
pub(crate) fn rss_feed(
    items: &[(&ParsedDocument, String)],
    site_title: &str,
    site_url: &str,
    site_description: Option<&str>,
    analytics: Option<&AnalyticsConfig>,
) -> String {
    let description = site_description.unwrap_or(site_title);

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<rss version=\"2.0\" xmlns:atom=\"http://www.w3.org/2005/Atom\">\n");
    xml.push_str("<channel>\n");

    // Channel metadata
    xml.push_str(&format!("<title>{}</title>\n", moss_core::media::xml_escape(site_title)));
    xml.push_str(&format!("<link>{}</link>\n", moss_core::media::xml_escape(site_url)));
    xml.push_str(&format!(
        "<description>{}</description>\n",
        moss_core::media::xml_escape(description)
    ));

    // Atom self-link for feed discovery
    let feed_rel = crate::build::served_path::ServedPath::for_rss("").unwrap().to_relative_url();
    let feed_url = percent_encode_feed_url(&format!(
        "{}{}",
        site_url.trim_end_matches('/'),
        feed_rel
    ));
    xml.push_str(&format!(
        "<atom:link href=\"{}\" rel=\"self\" type=\"application/rss+xml\"/>\n",
        moss_core::media::xml_escape(&feed_url)
    ));

    // Add items for each article
    for (article, body) in items {
        let article_url = article_url(site_url, &article.url_path);
        let article_url_with_utm =
            format!("{}?utm_source=rss&utm_medium=feed", article_url);

        xml.push_str("<item>\n");
        // Feed entry title is chrome; use the plain-text label.
        xml.push_str(&format!("<title>{}</title>\n", moss_core::media::xml_escape(&article.label)));
        xml.push_str(&format!(
            "<link>{}</link>\n",
            moss_core::media::xml_escape(&article_url_with_utm)
        ));
        if let Some(id) = &article.import_feed_id {
            xml.push_str(&format!("<guid isPermaLink=\"false\">{}</guid>\n", moss_core::media::xml_escape(id)));
        } else {
            xml.push_str(&format!(
                "<guid>{}</guid>\n",
                moss_core::media::xml_escape(&article_url_with_utm)
            ));
        }

        // Add pubDate in RFC 822 format
        if let Some(ref date) = article.date {
            if let Some(rfc822_date) = date_to_rfc822(date) {
                xml.push_str(&format!("<pubDate>{}</pubDate>\n", rfc822_date));
            }
        }

        // Internal links carry UTM; an optional tracking pixel follows.
        let mut description_html = add_utm_to_internal_links(body, site_url);

        if let Some(analytics_config) = analytics {
            // Use pretty path (strip index.html/.html) to match browser page views
            let pretty_path = article
                .url_path
                .trim_end_matches("index.html")
                .trim_end_matches(".html");
            let pretty_path = if pretty_path.is_empty() {
                "/".to_string()
            } else {
                format!("/{}", pretty_path.trim_start_matches('/')) // allow:served-path-url-construct (GoatCounter analytics page path injected into RSS item, not a framework asset URL)
            };
            if let Some(pixel_url) = analytics_config.to_pixel_url(&pretty_path) {
                // Phase 2C of unified-image-emission: route the 1×1 read-tracking
                // pixel through the synthesizer instead of an inline format!.
                // The TrackingPixel variant short-circuits to a bare self-closing
                // <img> with no lazy-loading (must fire on read), no LQIP, no
                // <picture>, empty alt — see image_render.rs.
                description_html.push_str(&synthesize_image_html(
                    &pixel_url,
                    "",
                    &AssetSnapshot::new(),
                    ImageContext::TrackingPixel,
                    &ImageRenderOptions::default(),
                ));
            }
        }

        // Full content in description (CDATA wrapped to preserve HTML)
        xml.push_str(&format!(
            "<description><![CDATA[{}]]></description>\n",
            &description_html
        ));

        xml.push_str("</item>\n");
    }

    xml.push_str("</channel>\n");
    xml.push_str("</rss>");

    xml
}

#[cfg(test)]
mod tests {
    use super::*;
    use moss_core::PageKind;

    fn generate_rss_feed(documents: &[ParsedDocument], site_title: &str, site_url: &str, site_description: Option<&str>, analytics: Option<&AnalyticsConfig>) -> String {
        rss_feed(&feed_items(documents, site_url, &Default::default()), site_title, site_url, site_description, analytics)
    }

    fn create_test_document(title: &str, date: Option<&str>, url_path: &str, html_content: &str) -> ParsedDocument {
        ParsedDocument {
            title: title.to_string(),
            label: title.to_string(),
            html_content: html_content.to_string(),
            url_path: url_path.to_string(),
            date: date.map(|d| d.to_string()),
            slug: title.to_lowercase().replace(' ', "-"),
            permalink: format!("/{}", url_path), // allow:served-path-url-construct (test fixture — permalink field, not HTML-emitted URL)
            kind: PageKind::Article,
            ..Default::default()
        }
    }

    #[test]
    fn both_feeds_carry_the_body_a_reader_sees() {
        let html = r#"<h1 class="moss-article-title" data-source-fm="title">Spring</h1>
<p data-source-line="2">See <a href="../other/">other</a>.</p><img src="bank.webp" alt="Bank">"#;
        let docs = vec![create_test_document("Spring", Some("2026-03-01"), "notes/spring/index.html", html)];
        let rss = generate_rss_feed(&docs, "A site", "https://example.org", None, None);
        let json = crate::build::feeds::json_feed::json_feed(&feed_items(&docs, "https://example.org", &Default::default()), "A site", "https://example.org", "en", &Default::default());
        for feed in [&rss, &json] {
            assert!(!feed.contains("data-source"), "{feed}");
            assert!(!feed.contains("moss-article-title"), "{feed}");
            assert!(feed.contains("https://example.org/notes/spring/bank.webp"), "{feed}");
        }
        assert!(rss.contains(r#"href="https://example.org/notes/other/?utm_source=rss&utm_medium=feed""#), "{rss}");
    }

    /// A feed reader cannot switch themes: it gets the light picture of a pair.
    #[test]
    fn both_feeds_carry_the_light_picture_of_a_dark_pair() {
        let html = r#"<figure><img src="a.png" alt="Window" data-hero-variant="light"><img src="a-dark.png" alt="" data-hero-variant="dark"></figure>"#;
        let docs = vec![create_test_document("Spring", Some("2026-03-01"), "notes/spring/index.html", html)];
        let rss = generate_rss_feed(&docs, "A site", "https://example.org", None, None);
        let json = crate::build::feeds::json_feed::json_feed(&feed_items(&docs, "https://example.org", &Default::default()), "A site", "https://example.org", "en", &Default::default());
        for feed in [&rss, &json] {
            assert!(feed.contains("notes/spring/a.png"), "{feed}");
            assert!(!feed.contains("a-dark.png"), "{feed}");
        }
    }

    /// A variant the build will never make is not what a feed names: the
    /// reader gets the original.
    #[test]
    fn a_feed_names_the_original_of_a_variant_never_made() {
        let html = r#"<img src="IMG_1.heic.w1200.webp" srcset="IMG_1.heic.w800.webp 800w" alt="">"#;
        let docs = vec![create_test_document("Spring", Some("2026-03-01"), "notes/spring/index.html", html)];
        let never_made = [("notes/spring/IMG_1.heic.w1200.webp".to_string(), "notes/spring/IMG_1.HEIC".to_string())].into();
        let items = feed_items(&docs, "https://example.org", &never_made);
        assert!(items[0].1.contains(r#"src="https://example.org/notes/spring/IMG_1.HEIC""#), "{}", items[0].1);
    }

    #[test]
    fn test_generates_valid_rss_xml_structure() {
        let docs = vec![
            create_test_document(
                "First Post",
                Some("2025-01-15"),
                "posts/first-post.html",
                "<p>First post content</p>",
            ),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Should have XML declaration
        assert!(rss.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        // Should have RSS 2.0 root element
        assert!(rss.contains("<rss version=\"2.0\""));
        // Should have channel element
        assert!(rss.contains("<channel>"));
        assert!(rss.contains("</channel>"));
        // Should have closing rss tag
        assert!(rss.contains("</rss>"));
    }

    /// One article's body + endnote section, the shape `footnotes.rs` emits.
    fn footnoted_html(note: &str) -> String {
        format!(
            concat!(
                r##"<p>Body<sup class="moss-footnote-ref" id="fnref-1" tabindex="-1">"##,
                r##"<a href="#fn-1" role="doc-noteref">1</a></sup>.</p>"##,
                r##"<section class="moss-footnotes" role="doc-endnotes"><ol>"##,
                r##"<li id="fn-1" tabindex="-1"><a class="moss-footnote-number" href="#fnref-1" tabindex="-1" aria-hidden="true"></a><p>{}"##,
                r##" <a class="moss-footnote-backref" href="#fnref-1">&#8617;&#xFE0E;</a></p></li>"##,
                r##"</ol></section>"##
            ),
            note
        )
    }

    /// Collect every `"`-terminated value that follows `prefix`.
    fn attr_values(haystack: &str, prefix: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = haystack;
        while let Some(pos) = rest.find(prefix) {
            rest = &rest[pos + prefix.len()..];
            let Some(end) = rest.find('"') else { break };
            out.push(rest[..end].to_string());
            rest = &rest[end..];
        }
        out
    }

    /// The whole promise of per-item scoping, asserted once: inside a feed
    /// document every `href="#…"` finds its `id` in the SAME item, and no id
    /// is shared between two items. A reader that renders items into one
    /// document therefore cannot send footnote 1 of item 3 to item 1.
    fn assert_anchors_resolve_within_each_item(rss: &str) {
        let items: Vec<&str> = rss
            .split("<item>")
            .skip(1)
            .filter_map(|chunk| chunk.split("</item>").next())
            .collect();
        assert!(items.len() > 1, "need several items to prove scoping: {rss}");

        let mut seen: Vec<(String, usize)> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let ids = attr_values(item, "id=\"");
            assert!(!ids.is_empty(), "item {i} lost its footnote ids: {item}");
            for href in attr_values(item, "href=\"#") {
                assert!(
                    ids.contains(&href),
                    "item {i} links to #{href}, which lives in another item: {rss}"
                );
            }
            for id in ids {
                if let Some((_, other)) = seen.iter().find(|(seen_id, _)| *seen_id == id) {
                    panic!("id=\"{id}\" appears in items {other} and {i}: {rss}");
                }
                seen.push((id, i));
            }
        }
    }

    #[test]
    fn footnote_anchors_are_scoped_per_item_so_ids_never_collide() {
        // Two articles, each with its own footnote 1. Unscoped, the feed
        // would carry two `id="fn-1"` and clicking article two's marker
        // would jump to article one's note.
        let docs = vec![
            create_test_document(
                "One",
                Some("2025-01-15"),
                "posts/one.html",
                &footnoted_html("alpha"),
            ),
            create_test_document(
                "Two",
                Some("2025-01-16"),
                "posts/two.html",
                &footnoted_html("bravo"),
            ),
        ];

        let rss = generate_rss_feed(&docs, "Blog", "https://example.com", None, None);

        assert_eq!(rss.matches(r#"id="fn-1""#).count(), 0, "{rss}");
        assert_eq!(rss.matches(r#"id="posts-one-fn-1""#).count(), 1, "{rss}");
        assert_eq!(rss.matches(r#"id="posts-two-fn-1""#).count(), 1, "{rss}");
        assert_anchors_resolve_within_each_item(&rss);
    }

    #[test]
    fn cjk_paths_are_scoped_as_distinctly_as_ascii_ones() {
        // The shape `compute_url_path` actually emits for a Chinese site:
        // CJK directory, CJK slug, constant `index.html` tail. An ASCII-only
        // sanitizer collapses all of it to the same prefix, which would ship
        // three identical `fn-1`s into one feed document.
        let docs = vec![
            create_test_document(
                "第一篇",
                Some("2025-01-15"),
                "文章/第一篇/index.html",
                &footnoted_html("甲"),
            ),
            create_test_document(
                "第二篇",
                Some("2025-01-16"),
                "文章/第二篇/index.html",
                &footnoted_html("乙"),
            ),
            create_test_document(
                "Third",
                Some("2025-01-17"),
                "posts/third/index.html",
                &footnoted_html("gamma"),
            ),
        ];

        let rss = generate_rss_feed(&docs, "博客", "https://example.com", None, None);

        assert_eq!(rss.matches(r#"id="fn-1""#).count(), 0, "{rss}");
        assert_eq!(rss.matches(r#"id="文章-第一篇-fn-1""#).count(), 1, "{rss}");
        assert_eq!(rss.matches(r#"id="文章-第二篇-fn-1""#).count(), 1, "{rss}");
        assert_eq!(rss.matches(r#"id="posts-third-fn-1""#).count(), 1, "{rss}");
        assert_anchors_resolve_within_each_item(&rss);
    }

    #[test]
    fn paths_that_slugify_alike_still_get_distinct_scopes() {
        // `posts/a-b/` and `posts/a/b/` both flatten to `posts-a-b`, and the
        // site root slugifies to nothing at all. Position in the feed is the
        // tiebreaker no path shape can defeat.
        let docs = vec![
            create_test_document(
                "Root",
                Some("2025-01-17"),
                "index.html",
                &footnoted_html("root"),
            ),
            create_test_document(
                "Flat",
                Some("2025-01-16"),
                "posts/a-b/index.html",
                &footnoted_html("flat"),
            ),
            create_test_document(
                "Nested",
                Some("2025-01-15"),
                "posts/a/b/index.html",
                &footnoted_html("nested"),
            ),
        ];

        let rss = generate_rss_feed(&docs, "Blog", "https://example.com", None, None);

        assert_eq!(rss.matches(r#"id="fn-1""#).count(), 0, "{rss}");
        assert_anchors_resolve_within_each_item(&rss);
    }

    #[test]
    fn test_includes_channel_metadata() {
        let docs = vec![];
        let rss = generate_rss_feed(
            &docs,
            "My Blog",
            "https://example.com",
            Some("A blog about things"),
            None,
        );

        assert!(rss.contains("<title>My Blog</title>"));
        assert!(rss.contains("<link>https://example.com</link>"));
        assert!(rss.contains("<description>A blog about things</description>"));
    }

    #[test]
    fn test_includes_articles_with_dates_as_items() {
        let docs = vec![
            create_test_document(
                "First Post",
                Some("2025-01-15"),
                "posts/first-post.html",
                "<p>First post content</p>",
            ),
            create_test_document(
                "Second Post",
                Some("2025-01-10"),
                "posts/second-post.html",
                "<p>Second post content</p>",
            ),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Should have items
        assert!(rss.contains("<item>"));
        assert!(rss.contains("<title>First Post</title>"));
        assert!(rss.contains("<title>Second Post</title>"));
        // Should have links with UTM parameters
        assert!(rss.contains("<link>https://example.com/posts/first-post.html?utm_source=rss&amp;utm_medium=feed</link>"));
        assert!(rss.contains("<link>https://example.com/posts/second-post.html?utm_source=rss&amp;utm_medium=feed</link>"));
    }

    #[test]
    fn test_excludes_documents_without_dates() {
        let docs = vec![
            create_test_document(
                "About Page",
                None, // No date - not an article
                "about.html",
                "<p>About me</p>",
            ),
            create_test_document(
                "Blog Post",
                Some("2025-01-15"),
                "posts/blog-post.html",
                "<p>Blog content</p>",
            ),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Should include the dated article
        assert!(rss.contains("<title>Blog Post</title>"));
        // Should NOT include the undated page
        assert!(!rss.contains("<title>About Page</title>"));
    }

    #[test]
    fn test_includes_full_article_content_in_description() {
        let docs = vec![
            create_test_document(
                "Test Post",
                Some("2025-01-15"),
                "posts/test.html",
                "<p>This is the <strong>full</strong> article content.</p>",
            ),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Description should contain the HTML content (CDATA wrapped)
        assert!(rss.contains("<description>"));
        assert!(rss.contains("full"));
        assert!(rss.contains("article content"));
    }

    #[test]
    fn test_sorts_articles_by_date_descending() {
        let docs = vec![
            create_test_document("Old Post", Some("2025-01-01"), "old.html", "<p>Old</p>"),
            create_test_document("New Post", Some("2025-01-15"), "new.html", "<p>New</p>"),
            create_test_document("Mid Post", Some("2025-01-10"), "mid.html", "<p>Mid</p>"),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Find positions of each title in the RSS
        let new_pos = rss.find("<title>New Post</title>").unwrap();
        let mid_pos = rss.find("<title>Mid Post</title>").unwrap();
        let old_pos = rss.find("<title>Old Post</title>").unwrap();

        // Newest should come first
        assert!(new_pos < mid_pos, "New post should come before mid post");
        assert!(mid_pos < old_pos, "Mid post should come before old post");
    }

    #[test]
    fn articles_sharing_a_date_are_ordered_by_address_not_by_input_order() {
        let day = Some("2025-01-05");
        let docs = vec![
            create_test_document("Zeta", day, "zeta/index.html", ""),
            create_test_document("Alpha", day, "alpha/index.html", ""),
            create_test_document("Mid", day, "mid/index.html", ""),
        ];
        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);
        let at = |t: &str| rss.find(&format!("<title>{t}</title>")).unwrap();
        assert!(at("Alpha") < at("Mid") && at("Mid") < at("Zeta"), "{rss}");
    }

    #[test]
    fn test_escapes_special_xml_characters_in_title() {
        let docs = vec![
            create_test_document(
                "Post with <special> & \"characters\"",
                Some("2025-01-15"),
                "test.html",
                "<p>Content</p>",
            ),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Special characters should be escaped
        assert!(rss.contains("&lt;special&gt;"));
        assert!(rss.contains("&amp;"));
    }

    #[test]
    fn test_empty_documents_produces_valid_feed() {
        let docs = vec![];
        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Should still have valid structure
        assert!(rss.contains("<channel>"));
        assert!(rss.contains("<title>My Blog</title>"));
        // Should not have any items
        assert!(!rss.contains("<item>"));
    }

    #[test]
    fn test_includes_pub_date_in_rfc822_format() {
        let docs = vec![
            create_test_document(
                "Test Post",
                Some("2025-01-15"),
                "test.html",
                "<p>Content</p>",
            ),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Should have pubDate in RFC 822 format
        assert!(rss.contains("<pubDate>"));
        // RFC 822 format includes day name and month name
        assert!(rss.contains("Jan 2025") || rss.contains("15 Jan 2025"));
    }

    #[test]
    fn test_month_precision_date_defaults_day_to_one_in_rfc822() {
        let docs = vec![
            create_test_document(
                "Test Post",
                Some("1797-06"),
                "test.html",
                "<p>Content</p>",
            ),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        assert!(rss.contains("<pubDate>01 Jun 1797 00:00:00 +0000</pubDate>"));
    }

    #[test]
    fn test_includes_guid_for_each_item() {
        let docs = vec![
            create_test_document(
                "Test Post",
                Some("2025-01-15"),
                "posts/test.html",
                "<p>Content</p>",
            ),
        ];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Should have guid element
        assert!(rss.contains("<guid>"));
        assert!(rss.contains("https://example.com/posts/test.html"));
    }

    #[test]
    fn test_percent_encodes_non_ascii_urls() {
        let docs = vec![create_test_document(
            "中文文章",
            Some("2025-01-15"),
            "文字/测试文章/index.html",
            "<p>内容</p>",
        )];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Chinese path segments should be percent-encoded
        assert!(rss.contains("%E6%96%87%E5%AD%97")); // 文字
        assert!(rss.contains("%E6%B5%8B%E8%AF%95%E6%96%87%E7%AB%A0")); // 测试文章
        // Raw Chinese characters should NOT appear in link/guid elements
        assert!(!rss.contains("<link>https://example.com/文字/"));
        assert!(!rss.contains("<guid>https://example.com/文字/"));
    }

    #[test]
    fn test_percent_encode_feed_url_preserves_ascii_paths() {
        let url = "https://example.com/posts/hello-world/index.html";
        assert_eq!(percent_encode_feed_url(url), url);
    }

    #[test]
    fn test_percent_encode_feed_url_encodes_chinese_path() {
        let url = "https://example.com/文字/测试/index.html";
        let encoded = percent_encode_feed_url(url);
        assert_eq!(
            encoded,
            "https://example.com/%E6%96%87%E5%AD%97/%E6%B5%8B%E8%AF%95/index.html"
        );
    }

    #[test]
    fn test_percent_encode_feed_url_no_path() {
        let url = "https://example.com";
        assert_eq!(percent_encode_feed_url(url), url);
    }

    #[test]
    fn test_utm_parameters_on_article_links() {
        let docs = vec![create_test_document(
            "Test Post",
            Some("2025-01-15"),
            "posts/test-post/index.html",
            "<p>Content</p>",
        )];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Links and guids should have UTM parameters (& escaped as &amp; in XML)
        assert!(
            rss.contains("?utm_source=rss&amp;utm_medium=feed</link>"),
            "Link should contain UTM params. RSS:\n{}",
            rss
        );
        assert!(
            rss.contains("?utm_source=rss&amp;utm_medium=feed</guid>"),
            "GUID should contain UTM params. RSS:\n{}",
            rss
        );
    }

    #[test]
    fn test_goatcounter_tracking_pixel_in_description() {
        let docs = vec![create_test_document(
            "Test Post",
            Some("2025-01-15"),
            "posts/test-post/index.html",
            "<p>Content</p>",
        )];

        let analytics = AnalyticsConfig {
            provider: Some("goatcounter".to_string()),
            url: "https://mysite.goatcounter.com/count".to_string(),
            site_id: None,
        };

        let rss = generate_rss_feed(
            &docs,
            "My Blog",
            "https://example.com",
            None,
            Some(&analytics),
        );

        // Description should contain tracking pixel with article path
        assert!(
            rss.contains(r#"<img src="https://mysite.goatcounter.com/count?p=/posts/test-post/"#),
            "Should contain GoatCounter pixel. RSS:\n{}",
            rss
        );
        assert!(
            rss.contains(r#"width="1" height="1""#),
            "Pixel should be 1x1. RSS:\n{}",
            rss
        );
    }

    #[test]
    fn test_no_tracking_pixel_without_analytics() {
        let docs = vec![create_test_document(
            "Test Post",
            Some("2025-01-15"),
            "posts/test.html",
            "<p>Content</p>",
        )];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // No tracking pixel when analytics is None
        assert!(
            !rss.contains("goatcounter.com/count"),
            "Should not contain pixel without analytics"
        );
    }

    #[test]
    fn rss_carries_a_diagram_as_its_hosted_picture() {
        let figure = crate::build::markdown::diagram::render(
            "flowchart LR\n  A[Write markdown] --> B[Build the site] --> C[Publish it] --> D[Read it]\n",
            "d1",
            None,
            crate::i18n::Language::En,
            None,
        )
        .unwrap();
        let docs = vec![create_test_document("Flow", Some("2026-11-02"), "posts/flow.html", &figure.html)];
        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);
        let hash = crate::build::markdown::diagram::picture::picture(
            "flowchart LR\n  A[Write markdown] --> B[Build the site] --> C[Publish it] --> D[Read it]\n",
            crate::i18n::Language::En,
        )
        .unwrap()
        .hash;
        assert!(rss.contains(&format!("https://example.com/_moss/diagrams/{hash}.png")), "{rss}");
        assert!(!rss.contains("svg") && !rss.contains("moss-diagram"), "no drawing reaches a feed reader: {rss}");
    }

    /// Item content built from the web HTML would carry inline
    /// math `<svg>`, and feed readers sanitize `<svg>` away — the equation
    /// vanishes for every reader subscriber. RSS must ship the hosted-PNG
    /// `<img>` form (absolute, content-addressed URLs) instead.
    #[test]
    fn rss_swaps_math_svg_for_hosted_png_img() {
        use crate::build::emit::math_png;
        use crate::build::markdown::math::render_math;

        let inline = render_math("a_i", false).unwrap();
        let display = render_math(r"\sum_{i=1}^n x_i", true).unwrap();
        // A refused equation ships as the P1 <code> node on the web.
        let refused = r#"<code class="moss-math">$\text{线性}$</code>"#;
        let body = format!("<p>inline {inline} and</p>{display}<p>{refused}</p>");

        let docs = vec![create_test_document(
            "Math Post",
            Some("2026-07-21"),
            "posts/math.html",
            &body,
        )];
        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        assert!(
            !rss.contains("<svg"),
            "no <svg> may reach feed readers (they sanitize it away): {rss}"
        );
        assert!(
            rss.contains(&format!(
                "https://example.com/_moss/math/{}.png",
                math_png::content_hash("a_i", false)
            )),
            "inline math must become the absolute content-addressed PNG: {rss}"
        );
        assert!(
            rss.contains(&format!(
                "https://example.com/_moss/math/{}.png",
                math_png::content_hash(r"\sum_{i=1}^n x_i", true)
            )),
            "display math must become the absolute content-addressed PNG: {rss}"
        );
        assert!(
            rss.contains(refused),
            "refused-math <code> nodes must pass through untouched: {rss}"
        );
    }

    #[test]
    fn rss_excludes_draft_pages() {
        let mut draft = create_test_document("Draft Post", Some("2026-01-01"), "draft/index.html", "<p>x</p>");
        draft.draft = Some(true);
        let live = create_test_document("Live Post", Some("2026-01-02"), "live/index.html", "<p>y</p>");
        let docs = vec![live, draft];
        let xml = generate_rss_feed(&docs, "Test Site", "https://example.com", None, None);
        assert!(xml.contains("Live Post"));
        assert!(!xml.contains("Draft Post"), "draft must not appear in RSS");
    }

    #[test]
    fn test_no_tracking_pixel_for_umami() {
        let docs = vec![create_test_document(
            "Test Post",
            Some("2025-01-15"),
            "posts/test.html",
            "<p>Content</p>",
        )];

        let analytics = AnalyticsConfig {
            provider: None,
            url: "https://analytics.example.com/script.js".to_string(),
            site_id: Some("abc123".to_string()),
        };

        let rss = generate_rss_feed(
            &docs,
            "My Blog",
            "https://example.com",
            None,
            Some(&analytics),
        );

        // Umami doesn't support pixel tracking
        assert!(
            !rss.contains(r#"width="1""#),
            "Should not contain pixel for Umami"
        );
    }

    #[test]
    fn test_utm_on_internal_links_in_description() {
        let docs = vec![create_test_document(
            "Test Post",
            Some("2025-01-15"),
            "posts/test.html",
            r#"<p>Read <a href="../other-post/">more here</a> and <a href="https://external.com">external</a></p>"#,
        )];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // An internal link becomes absolute and gets UTM params
        assert!(
            rss.contains("https://example.com/other-post/?utm_source=rss&utm_medium=feed"),
            "Internal link should have UTM. RSS:\n{}",
            rss
        );
        // External link should NOT get UTM params
        assert!(
            rss.contains(r#"href="https://external.com""#),
            "External link should be unchanged. RSS:\n{}",
            rss
        );
    }

    #[test]
    fn test_utm_on_absolute_internal_links_in_description() {
        let docs = vec![create_test_document(
            "Test Post",
            Some("2025-01-15"),
            "posts/test.html",
            r#"<p><a href="https://example.com/about/">About</a> and <a href="/contact/">Contact</a></p>"#,
        )];

        let rss = generate_rss_feed(&docs, "My Blog", "https://example.com", None, None);

        // Absolute internal link matching site_url should get UTM
        assert!(
            rss.contains("https://example.com/about/?utm_source=rss&utm_medium=feed"),
            "Absolute internal link should have UTM. RSS:\n{}",
            rss
        );
        // Root-relative link should get UTM
        assert!(
            rss.contains("/contact/?utm_source=rss&utm_medium=feed"),
            "Root-relative link should have UTM. RSS:\n{}",
            rss
        );
    }
}
