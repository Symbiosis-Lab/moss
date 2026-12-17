//! HTML → Markdown extraction.
//!
//! Three-stage hand-rolled pipeline (replaces defuddle-rs as of 2026-05-20):
//!
//! 1. [`super::extractor::extract_main_content`] — strip clutter, score
//!    candidates, return the article's inner HTML. Distilled from
//!    [kepano/defuddle](https://github.com/kepano/defuddle).
//! 2. [`htmd::convert`] — convert that HTML to Markdown. Turndown-inspired,
//!    handles headings/lists/blockquotes/code/tables/links/images.
//! 3. [`super::metadata::derive`] — parse JSON-LD, OpenGraph, `<html lang>`
//!    on the *raw* HTML (before extraction) into an [`ArticleMetadata`]
//!    aligned with moss's `BUILTIN_FIELDS`.

use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;
use url::Url;

use super::extractor::extract_main_content;
use crate::vault::import::media::{is_image_url, is_linked_content_file_url};
use super::metadata::{derive, ArticleMetadata};
use super::extractor::post_groups::{self, PostGroup};
use super::scope::{is_same_origin, UrlScope};
use super::design::{read_sized_headings, SizedHeading};
use crate::vault::import::widgets::{carry_widgets, html_to_markdown, WidgetCount};

/// Output of the extraction pipeline.
pub struct Article {
    /// Ghost supplied its lock box rather than the article body.
    pub members_only: bool,
    /// Markdown body produced from the article's main-content subtree.
    pub markdown: String,
    /// Absolute URLs of every image referenced by the markdown.
    pub media_urls: HashSet<String>,
    /// Metadata fields ready for YAML frontmatter, schema-aligned with
    /// moss's `BUILTIN_FIELDS`.
    pub metadata: ArticleMetadata,
    /// Widgets (iframes, forms) the markup carried: links kept, and those
    /// with no static form dropped.
    pub widgets: WidgetCount,
    /// Blocks the page draws as headings by font size alone, and whether each
    /// was written as one.
    pub sized_headings: Vec<SizedHeading>,
    /// The groups of post cards left out of the markdown, which holds a mark
    /// where each stood (see [`extract_article_without_feed`]).
    pub(super) groups: Vec<PostGroup>,
}

/// What a per-site adapter can supply. Body may be pre-converted markdown
/// (adapter built it from structured data, e.g. Strikingly's `$S` JSON) or
/// HTML for htmd conversion (douban's selected content subtree).
pub(crate) enum AdapterBody {
    Html(String),
    Markdown(String),
}

/// Metadata fields a per-site adapter knows better than the generic
/// `derive()` pass. `Some` wins over the derived value; `None` leaves it.
#[derive(Default)]
pub(crate) struct MetadataOverrides {
    pub title: Option<String>,
    pub date: Option<String>,
    pub publisher: Option<String>,
    pub author: Option<String>,
}

/// A per-site adapter's full answer: the body plus metadata overrides.
pub(crate) struct SiteContent {
    pub body: AdapterBody,
    pub overrides: MetadataOverrides,
}

/// Apply adapter metadata overrides onto the derived metadata: an override
/// replaces the derived value only when `Some`.
fn apply_overrides(metadata: &mut ArticleMetadata, overrides: MetadataOverrides) {
    let MetadataOverrides {
        title,
        date,
        publisher,
        author,
    } = overrides;
    if title.is_some() {
        metadata.title = title;
    }
    if date.is_some() {
        metadata.date = date;
    }
    if publisher.is_some() {
        metadata.publisher = publisher;
    }
    if author.is_some() {
        metadata.author = author;
    }
}

/// A Ghost page whose post is locked for this reader: Ghost's own upgrade
/// card, or a theme's replacement for it, which offers members a Portal
/// sign-in inside the post content.
const LOCKED_POST: &str = ".gh-post-upgrade-cta, .gh-content [data-portal=signin]";

/// `html` up to the box that locks its post: the part the site shows everyone.
/// `None` when nothing locks it, and empty when nothing stands before the box.
fn before_the_lock(html: &str) -> Option<String> {
    let mut doc = scraper::Html::parse_document(html);
    let locked = doc.select(&scraper::Selector::parse(LOCKED_POST).unwrap()).next()?;
    let content = |node: &scraper::ElementRef| node.value().classes().any(|class| class == "gh-content");
    let lock = std::iter::once(locked).chain(locked.ancestors().filter_map(scraper::ElementRef::wrap))
        .find(|node| node.parent().and_then(scraper::ElementRef::wrap).is_some_and(|parent| content(&parent)))
        .unwrap_or(locked);
    let shown = lock.prev_siblings().filter_map(scraper::ElementRef::wrap).any(|node| {
        node.text().any(|text| !text.trim().is_empty())
            || std::iter::once(node).chain(node.descendants().filter_map(scraper::ElementRef::wrap))
                .any(|el| matches!(el.value().name(), "img" | "iframe" | "video" | "audio"))
    });
    if !shown { return Some(String::new()); }
    let hidden: Vec<_> = std::iter::once(lock.id()).chain(lock.next_siblings().map(|node| node.id())).collect();
    for id in hidden {
        if let Some(mut node) = doc.tree.get_mut(id) { node.detach(); }
    }
    Some(doc.html())
}

/// Extract article markdown + metadata from raw HTML.
///
/// `base_url` is used to resolve relative image URLs into absolute ones.
pub fn extract_article(html: &str, base_url: &str) -> Article {
    extract_article_with_snapshot(html, None, None, base_url)
}

/// Evidence-aware extraction: `snapshot` is the page's pre-rendered mirror
/// when the crawl loop fetched one (client-rendered builders keep their
/// content there, not in the served DOM). `own` is the author's own
/// markdown for the page; when given, it is the body in place of the HTML's.
pub fn extract_article_with_snapshot(
    html: &str,
    snapshot: Option<&str>,
    own: Option<&str>,
    base_url: &str,
) -> Article {
    extract(html, snapshot, own, base_url, true)
}

/// The same page with its post cards left out, for a home page whose posts
/// moss can show itself; `None` when it has none.
pub(crate) fn extract_article_without_feed(html: &str, base_url: &str) -> Option<Article> {
    Some(extract(html, None, None, base_url, false)).filter(|article| !article.groups.is_empty())
}

fn extract(html: &str, snapshot: Option<&str>, own: Option<&str>, base_url: &str, keep_feed: bool) -> Article {
    let base = Url::parse(base_url).ok();

    // Metadata is parsed from the raw HTML so JSON-LD / OG /
    // <html lang> survive the clutter strip.
    let mut metadata = derive(html);
    // A locked post keeps what stands before its box, whatever else is offered for it.
    let preview = before_the_lock(html);
    let members_only = preview.is_some();
    let html = preview.as_deref().unwrap_or(html);
    let (snapshot, own) = if members_only { (None, None) } else { (snapshot, own) };
    let mut widgets = WidgetCount::default();
    let mut sized_headings = Vec::new();
    let mut groups = Vec::new();

    // Main content as markdown. Known sites whose DOM defeats the generic
    // scorer get an explicit adapter first (which may hand back ready
    // markdown or HTML for htmd conversion, plus metadata overrides); every
    // other site falls back to the defuddle-distilled scorer.
    let markdown = match own {
        Some(own) => {
            let page_url = base.clone().unwrap_or_else(|| Url::parse("about:blank").expect("static url"));
            let (body, found) = super::own_markdown::prepare(own, &page_url);
            widgets = found;
            body
        }
        None => match crate::vault::import::engine::extract_with_evidence(
            html, snapshot, base_url,
        ) {
            Some(SiteContent {
                body: AdapterBody::Markdown(md),
                overrides,
            }) => {
                apply_overrides(&mut metadata, overrides);
                md
            }
            Some(SiteContent {
                body: AdapterBody::Html(h),
                overrides,
            }) => {
                apply_overrides(&mut metadata, overrides);
                html_to_markdown(&h).unwrap_or(h)
            }
            None => {
                // Widgets are classified before the strip removes them.
                // A page with no URL (a local file) still resolves absolute links.
                let page_url = base.clone().unwrap_or_else(|| Url::parse("about:blank").expect("static url"));
                let html = crate::vault::import::engine::strip_dialect_chrome(html, &metadata.event);
                let (carried, found) = carry_widgets(&html, &page_url);
                widgets = found;
                let (promoted, read) = read_sized_headings(&carried);
                sized_headings = read;
                let carried = promoted.unwrap_or(carried);
                let mut h = extract_main_content(&carried, &page_url);
                if let Some((rest, found)) = (!keep_feed).then(|| post_groups::without_feed(&h, &page_url)).flatten() {
                    (h, groups) = (rest, found);
                }
                html_to_markdown(&h).unwrap_or_else(|_| h.clone())
            }
        },
    };

    // og:image in the resolved form the download maps are keyed by
    // (`Url::to_string` re-encodes paths and trailing slashes), so the cover
    // `metadata::cover_source` picks is found in `remote_to_local`.
    if let Some(ref og_url) = metadata.og_image {
        let abs = resolve_url(og_url, &base).unwrap_or_else(|| og_url.clone());
        metadata.og_image = Some(crate::vault::import::media::original_media_url(&abs).unwrap_or(abs));
    }
    // Without its feed, a page's own picture is not one of the cards'.
    let cardless = (!groups.is_empty()).then(|| post_groups::without_cards(html));
    let html = cardless.as_deref().unwrap_or(html);
    let markdown = match (&metadata.og_image, own) {
        (Some(cover), None) if !metadata.listing => match super::metadata::feature_picture::above_the_text(html, cover, &markdown, base_url) {
            Some(picture) => format!("{picture}\n\n{markdown}"),
            None => markdown,
        },
        _ => markdown,
    };

    drop_contradicted_html_lang(&mut metadata, &markdown);

    let mut media_urls: HashSet<String> = HashSet::new();
    let mut raw_to_resolved: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    for raw in extract_image_urls_in_markdown(&markdown) {
        if let Some(abs) = resolve_url(&raw, &base) {
            // Route through the original-media table before it becomes the
            // dedupe/download key — a CDN row (e.g. Squarespace) collapses
            // this image's bare, `?format=750w` and `?format=2500w` markdown
            // references onto one canonical URL, so they download once.
            let abs = crate::vault::import::media::original_media_url(&abs).unwrap_or(abs);
            if abs != raw {
                raw_to_resolved.insert(raw.clone(), abs.clone());
            }
            media_urls.insert(abs);
        }
    }
    // Normalize markdown tokens to the resolved form — downstream download
    // and rewrite maps are keyed by it. Protocol-relative (`//host/...`) and
    // root-relative (`/path`) tokens would otherwise never match the
    // resolved-URL keys in `media_urls` / `remote_to_local`.
    let markdown = if raw_to_resolved.is_empty() {
        markdown
    } else {
        rewrite_image_links(&markdown, &raw_to_resolved)
    };
    // File-carrying wikilink embeds (`![[https://…]]` audio/documents, e.g.
    // localized Drive downloads) are queued for the same asset pass;
    // provider embeds (youtube/vimeo) stay remote by the localizable test.
    for url in extract_localizable_embed_urls(&markdown) {
        media_urls.insert(url);
    }
    media_urls.extend(metadata.og_image.clone());

    let markdown = match members_only && !markdown.trim().is_empty() {
        true => format!("{}\n\n{}\n", markdown.trim_end(), moss_core::frontmatter::members::MARKER),
        false => markdown,
    };
    Article {
        members_only,
        markdown,
        media_urls,
        metadata,
        widgets,
        sized_headings,
        groups,
    }
}

/// Drop a `lang` that only the bare `<html lang>` attribute declared when the
/// body is written in the other script family (CJK vs not): CMS installs ship
/// a default `en-US` over any content. `lang:` left out lets the build detect
/// the language from the text.
fn drop_contradicted_html_lang(metadata: &mut ArticleMetadata, body: &str) {
    if !metadata.lang_from_html_attr {
        return;
    }
    let declared_cjk = metadata
        .lang
        .as_deref()
        .is_some_and(|l| ["zh", "ja", "ko"].iter().any(|c| l.split('-').next() == Some(c)));
    if let Some(detected) = crate::i18n::detect::detect_language(body) {
        if detected.is_cjk() != declared_cjk {
            metadata.lang = None;
        }
    }
}

/// Pages whose DOM defeats the generic [`extract_main_content`] scorer route
/// through the import engine's dialect table (content-detected builders like
/// Strikingly, host-gated selector hints like douban). `None` → the generic
/// scorer. Kept as a named seam so the converter tests pin the behavior.
#[cfg(test)]
fn site_specific_content(html: &str, url: &str) -> Option<SiteContent> {
    crate::vault::import::engine::extract_with_evidence(html, None, url)
}

/// Absolute wikilink-embed URLs (`![[https://…]]`) that name downloadable
/// FILES the import should localize — Drive direct-downloads and bare
/// file-extension URLs. Provider embeds are excluded.
fn extract_localizable_embed_urls(md: &str) -> Vec<String> {
    embed_urls(md)
        .filter(|u| crate::vault::import::media::is_localizable_file_url(u))
        .collect()
}

pub(crate) fn embed_urls(md: &str) -> impl Iterator<Item = String> + '_ {
    WIKILINK_EMBED_PATTERN.captures_iter(md).map(|c| c[1].to_string())
}

/// Rewrite `![[URL]]` embeds through the same `remote → local` map the
/// image rewrite uses, so downloaded files (audio, documents) point into
/// the vault. A localized file is written in the standard `![](path)` form,
/// which renders the same player for a file in the site; URLs not in the map
/// are left untouched and stay `![[URL]]`, the only form that makes a
/// provider player.
pub fn rewrite_embed_links(
    markdown: &str,
    remote_to_local: &std::collections::HashMap<String, String>,
) -> String {
    WIKILINK_EMBED_PATTERN
        .replace_all(markdown, |caps: &regex::Captures| {
            match remote_to_local.get(&caps[1]) {
                Some(local) => format!(
                    "![]({})",
                    moss_core::resolve::fuzzy_path::escape_md_destination(local, false)
                ),
                None => caps[0].to_string(),
            }
        })
        .to_string()
}

/// Rewrite every `![alt](URL)` in the markdown using a `remote → local`
/// lookup map. References whose URL isn't in the map are left untouched. A
/// local path is escaped as a destination; an address is written as given.
pub fn rewrite_image_links(
    markdown: &str,
    remote_to_local: &std::collections::HashMap<String, String>,
) -> String {
    IMG_PATTERN
        .replace_all(markdown, |caps: &regex::Captures| {
            let alt = &caps[1];
            let url = &caps[2];
            match remote_to_local.get(url) {
                Some(remote) if remote.contains("://") => format!("![{alt}]({remote})"),
                Some(local) => format!("![{}]({})", alt, moss_core::resolve::fuzzy_path::escape_md_destination(local, false)),
                None => caps[0].to_string(),
            }
        })
        .to_string()
}

fn link_dest<'a>(caps: &regex::Captures<'a>) -> &'a str {
    caps.get(1).or_else(|| caps.get(2)).map_or("", |m| m.as_str())
}

/// A same-site link, split into its download key and the fragment to put back.
fn site_target(dest: &str, base: &Option<Url>, scope: &UrlScope) -> Option<(String, String)> {
    let mut url = Url::parse(&resolve_url(dest, base)?).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !is_same_origin(scope, url.as_str())
    {
        return None;
    }
    let fragment = url.fragment().map(|f| format!("#{f}")).unwrap_or_default();
    url.set_fragment(None);
    // `/x.pdf` and `/x.pdf?dl=1` are one file. An image keeps its query: a
    // CDN reads it as a rendition, and the media pass keys the same image
    // by the same URL.
    if !is_image_url(url.as_str()) {
        url.set_query(None);
    }
    Some((url.to_string(), fragment))
}

/// Absolute URLs of the files a page's links point at that the import should
/// carry into the site, in document order, each once. Written absolute
/// (`https://host/s/x.pdf`) or root-relative (`/s/x.pdf`) in the source, they
/// resolve to the same URL.
pub(crate) fn linked_file_urls(markdown: &str, page_url: &str, scope: &UrlScope) -> Vec<String> {
    site_link_urls(markdown, page_url, scope).filter(|url| is_linked_content_file_url(url)).collect()
}

pub(crate) fn site_link_urls<'a>(markdown: &'a str, page_url: &str, scope: &'a UrlScope) -> impl Iterator<Item = String> + 'a {
    let base = Url::parse(page_url).ok();
    let mut seen = HashSet::new();
    LINK_DEST_PATTERN
        .captures_iter(markdown)
        .filter_map(move |c| site_target(link_dest(&c), &base, scope))
        .filter(move |(url, _)| seen.insert(url.clone()))
        .map(|(url, _)| url)
}

/// The pages of the site the content of `html` links to and its `markdown` does not.
pub(crate) fn links_left_out(html: &str, markdown: &str, page_url: &str) -> Vec<String> {
    let Ok(base) = Url::parse(page_url) else { return Vec::new() };
    let kept: HashSet<String> = LINK_DEST_PATTERN
        .captures_iter(markdown)
        .filter_map(|c| {
            let mut url = base.join(link_dest(&c)).ok()?;
            url.set_fragment(None);
            Some(url.to_string())
        })
        .collect();
    super::extractor::content_links(html, &base).into_iter().filter(|url| !kept.contains(url)).collect()
}

/// Point every link to a downloaded file (`remote_to_local`, values already
/// relative to the page that holds the link) at the local copy. Links to
/// files that did not download are left as written.
pub(crate) fn rewrite_file_links(
    markdown: &str,
    page_url: &str,
    scope: &UrlScope,
    remote_to_local: &std::collections::HashMap<String, String>,
) -> String {
    let base = Url::parse(page_url).ok();
    LINK_DEST_PATTERN
        .replace_all(markdown, |caps: &regex::Captures| {
            let local = site_target(link_dest(caps), &base, scope)
                .filter(|(url, _)| is_linked_content_file_url(url))
                .and_then(|(url, fragment)| Some((remote_to_local.get(&url)?, fragment)));
            match local {
                Some((path, fragment)) => format!(
                    "]({}{fragment}{})",
                    moss_core::resolve::fuzzy_path::escape_md_destination(path, false),
                    &caps[3]
                ),
                None => caps[0].to_string(),
            }
        })
        .to_string()
}

pub(crate) fn extract_image_urls_in_markdown(md: &str) -> Vec<String> {
    extract_images_in_markdown(md).into_iter().map(|(url, _)| url).collect()
}

/// Each `![alt](url)` in document order, as `(url, alt)`.
pub(crate) fn extract_images_in_markdown(md: &str) -> Vec<(String, String)> {
    IMG_PATTERN
        .captures_iter(md)
        .map(|c| (c[2].to_string(), c[1].to_string()))
        .filter(|(u, _)| !u.is_empty() && !u.starts_with("data:"))
        .collect()
}

pub(crate) fn resolve_url(href: &str, base: &Option<Url>) -> Option<String> {
    if let Some(b) = base {
        b.join(href).ok().map(|u| u.to_string())
    } else {
        Url::parse(href).ok().map(|u| u.to_string())
    }
}

// Matches `![alt](url)` markdown image references. Captures alt and URL.
//
// The URL group uses `(?:[^()\s"'<>]|\([^()]*\))+` instead of the naive
// `[^)]+` to handle URLs that contain literal parentheses — e.g.
// `https://cdn.example.com/photo(2024).jpg`.  The pattern accepts either a
// non-paren, non-whitespace character OR a single balanced `(…)` group, which
// covers the full CommonMark spec allowance for one level of nested parens in
// link destinations (CommonMark spec §6.6, link destination grammar).
const MD_DESTINATION: &str = r#"(?:[^()\s"'<>]|\([^()]*\))+"#;

pub(crate) static IMG_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r#"!\[([^\]]*)\]\(({MD_DESTINATION})\)"#)).expect("img regex")
});

// The `](destination "title")` tail of any markdown link or image. The
// destination is either `<…>` (spaces allowed) or the same plain form images
// use; the label is not needed, which also covers an image wrapped in a link.
// Captures: 1 angle destination, 2 plain destination, 3 title.
static LINK_DEST_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r#"\]\((?:<([^>\n]*)>|({MD_DESTINATION}))((?:\s+"[^"]*")?)\)"#
    ))
    .expect("link dest regex")
});

// Matches `![[https://…]]` wikilink embeds with an absolute URL target (no
// alias pipe). Captures the URL. Local-path embeds never match.
static WIKILINK_EMBED_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"!\[\[(https?://[^\]\|]+)\]\]"#).expect("wikilink embed regex")
});

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const ZH_BODY: &str = "<article><h1>今天的聚会</h1><p>我们在周六下午聚集在公园里,一起讨论这个社区花园的新计划,并且分享了很多有用的经验。</p><p>大家决定每个月组织一次活动,邀请邻居们一同参与种植和维护。</p></article>";
    const EN_BODY: &str = "<article><h1>Saturday meetup</h1><p>We gathered in the park on Saturday afternoon to talk about the new plans for the community garden and share what we have learned.</p><p>Everyone agreed to organise an event each month and invite the neighbours.</p></article>";

    fn lang_of(head: &str, lang_attr: &str, body: &str) -> Option<String> {
        let html = format!(r#"<!doctype html><html{lang_attr}><head><title>T</title>{head}</head><body>{body}</body></html>"#);
        extract_article(&html, "https://example.com/p").metadata.lang
    }

    #[test]
    fn html_lang_default_over_chinese_body_is_dropped() {
        assert_eq!(lang_of("", r#" lang="en-US""#, ZH_BODY), None);
    }

    #[test]
    fn schema_in_language_is_kept_over_contradicting_body() {
        let head = r#"<script type="application/ld+json">{"@type":"Article","headline":"T","inLanguage":"en-US"}</script>"#;
        assert_eq!(lang_of(head, r#" lang="en-US""#, ZH_BODY).as_deref(), Some("en"));
    }

    #[test]
    fn html_lang_is_kept_for_japanese_kana_and_traditional_chinese_bodies_and_empty_bodies() {
        let ja = "<article><h1>きょうのあつまり</h1><p>わたしたちはどようびのごごにこうえんであつまって、ちいきのはなばたけのあたらしいけいかくについてはなしあいました。</p></article>";
        assert_eq!(lang_of("", r#" lang="ja""#, ja).as_deref(), Some("ja"));
        assert_eq!(lang_of("", r#" lang="en-US""#, "<h1>Hello</h1>").as_deref(), Some("en"));
        assert_eq!(lang_of("", r#" lang="en-US""#, "").as_deref(), Some("en"));
        assert_eq!(lang_of("", r#" lang="zh-Hant""#, ZH_BODY).as_deref(), Some("zh-hant"));
    }

    #[test]
    fn html_lang_matching_body_is_kept() {
        assert_eq!(lang_of("", r#" lang="en""#, EN_BODY).as_deref(), Some("en"));
        assert_eq!(lang_of("", r#" lang="zh-CN""#, ZH_BODY).as_deref(), Some("zh-cn"));
    }

    #[test]
    fn extracts_realistic_article() {
        let html = r##"<!doctype html><html lang="en"><head>
            <title>Title — The Site</title>
            <script type="application/ld+json">
            {"@type":"NewsArticle","headline":"Title",
             "datePublished":"2024-12-22T00:00:00Z",
             "author":{"@type":"Person","name":"Jane Doe"},
             "publisher":{"@id":"#org"}}
            </script>
            <script type="application/ld+json">
            {"@type":"Organization","@id":"#org","name":"The Site"}
            </script>
            </head><body>
            <header>site logo</header>
            <article>
              <h1>Title</h1>
              <p>Lede paragraph with enough words for the scorer to like it.</p>
              <p>Second paragraph keeps the article body weight up.</p>
            </article>
            <footer>site footer</footer>
            </body></html>"##;
        let art = extract_article(html, "https://example.com/p");
        assert_eq!(art.metadata.title.as_deref(), Some("Title"));
        assert_eq!(art.metadata.date.as_deref(), Some("2024-12-22"));
        assert_eq!(art.metadata.author.as_deref(), Some("Jane Doe"));
        assert_eq!(art.metadata.publisher.as_deref(), Some("The Site"));
        assert_eq!(art.metadata.lang.as_deref(), Some("en"));
        assert!(art.markdown.contains("Lede paragraph"));
        assert!(!art.markdown.contains("site logo"));
        assert!(!art.markdown.contains("site footer"));
    }

    #[test]
    fn linked_files_with_parentheses_or_angle_destinations_are_found_and_rewritten() {
        let scope = UrlScope::new("https://example.test/").unwrap();
        let md = "[a](/f/Score%20(final).pdf) [b](</f/My Score.pdf> \"t\")";
        let urls = linked_file_urls(md, "https://example.test/p", &scope);
        assert_eq!(
            urls,
            vec![
                "https://example.test/f/Score%20(final).pdf".to_string(),
                "https://example.test/f/My%20Score.pdf".to_string()
            ]
        );
        let map: HashMap<String, String> = urls
            .iter()
            .zip(["./assets/imported/a.pdf", "./assets/imported/b.pdf"])
            .map(|(u, l)| (u.clone(), l.to_string()))
            .collect();
        let out = rewrite_file_links(md, "https://example.test/p", &scope, &map);
        assert_eq!(out, "[a](./assets/imported/a.pdf) [b](./assets/imported/b.pdf \"t\")");
    }

    #[test]
    fn extract_image_urls_finds_absolute_and_relative() {
        let md = "![A](https://cdn.example.com/a.png)\n\nBody\n\n![B](/img/b.jpg)";
        let base = Some(Url::parse("https://example.com/post/").unwrap());
        let mut urls = HashSet::new();
        for raw in extract_image_urls_in_markdown(md) {
            if let Some(abs) = resolve_url(&raw, &base) {
                urls.insert(abs);
            }
        }
        assert!(urls.contains("https://cdn.example.com/a.png"));
        assert!(urls.contains("https://example.com/img/b.jpg"));
    }

    /// A page that links one Squarespace-CDN photo twice — once bare, once
    /// with a size query — must queue it for download exactly once: both
    /// markdown references route through `original_media_url` onto the same
    /// canonical URL before landing in `media_urls`.
    #[test]
    fn squarespace_bare_and_sized_references_to_one_photo_dedupe() {
        let html = r#"<article>
            <p>intro paragraph with enough words for the scorer to like it here</p>
            <img src="https://images.squarespace-cdn.com/content/v1/a/b/photo.jpg">
            <img src="https://images.squarespace-cdn.com/content/v1/a/b/photo.jpg?format=2500w">
        </article>"#;
        let art = extract_article(html, "https://example.com/gallery");
        let canonical =
            "https://images.squarespace-cdn.com/content/v1/a/b/photo.jpg?format=original";
        assert_eq!(
            art.media_urls.len(),
            1,
            "expected one dedup'd entry, got {:?}",
            art.media_urls
        );
        assert!(art.media_urls.contains(canonical));
        assert_eq!(
            art.markdown.matches(canonical).count(),
            2,
            "both markdown references should point at the canonical URL: {}",
            art.markdown
        );
    }

    fn event_page(extra_ld: &str) -> String {
        format!(r#"<html><head><title>Spring Recital</title>
            <script type="application/ld+json">
            {{"@type":"Event","name":"Spring Recital","startDate":"2026-11-01T14:00:00-05:00",
              "endDate":"2026-11-01T16:00:00-05:00"{extra_ld}}}
            </script></head><body><article>
            <a href="/events" class="eventitem-backlink">Back to All Events</a>
            <ul class="eventitem-meta event-meta event-meta-date-time-container">
              <li class="eventitem-meta-item eventitem-meta-date"><time>Sunday, November 1, 2026</time></li>
              <li class="eventitem-meta-item eventitem-meta-time"><time>2:00 PM</time> <time>4:00 PM</time></li>
            </ul>
            <ul class="eventitem-meta event-meta event-meta-address-container">
              <li class="eventitem-meta-item eventitem-meta-address">
                <span class="eventitem-meta-address-line eventitem-meta-address-line--title">Example Hall</span>
                <span class="eventitem-meta-address-line">12 Sample Street</span>
                <span class="eventitem-meta-address-line">Exampleton, EX 00000</span>
                <a href="http://maps.example.test/?q=hall" class="eventitem-meta-address-maplink">(map)</a>
              </li>
            </ul>
            <ul class="eventitem-meta event-meta event-meta-addtocalendar-container">
              <li class="eventitem-meta-item eventitem-meta-export">
                <a href="http://calendar.example.test/add?text=Spring">Google Calendar</a>
                <a href="/events/2026/11/01?format=ical" class="eventitem-meta-export-ical">ICS</a>
              </li>
            </ul>
            <div class="sqs-block-content"><p>An afternoon of piano pieces played by the studio's students.</p>
            <p>Doors open at half past one and seating is general admission.</p></div>
            <ul class="eventitem-meta event-meta event-meta-cats-tags-container">
              <li class="eventitem-meta-item eventitem-meta-cats">Posted In: <a href="/events?category=recitals">Recitals</a></li>
            </ul>
            </article></body></html>"#)
    }

    /// An event page's template repeats the facts its frontmatter already
    /// holds, and links dynamic endpoints a static site lacks. They are
    /// builder markup, removed by dialect rows; the prose stays.
    #[test]
    fn an_event_pages_template_chrome_is_dropped_when_the_frontmatter_holds_the_facts() {
        let ld = r#","location":{"@type":"Place","name":"Example Hall"}"#;
        let art = extract_article(&event_page(ld), "https://example.test/events/2026/11/01");
        assert_eq!(art.metadata.event.start.as_deref(), Some("2026-11-01 14:00"));
        for gone in ["Back to All Events", "Sunday, November 1", "2:00 PM", "Example Hall", "(map)", "maps.example.test", "Google Calendar", "ICS", "format=ical", "Posted In", "Recitals"] {
            assert!(!art.markdown.contains(gone), "{gone} should be dropped: {}", art.markdown);
        }
        assert!(art.markdown.contains("afternoon of piano pieces"), "{}", art.markdown);
        // The frontmatter holds the venue name only; street and city are not repeated there.
        assert!(art.markdown.contains("12 Sample Street"), "{}", art.markdown);
        assert!(art.markdown.contains("Exampleton, EX 00000"), "{}", art.markdown);
    }

    /// The address is the only place the venue appears when no `location` was
    /// written, so it stays; the date and time still go, `start` being written.
    #[test]
    fn the_address_stays_when_no_location_was_written() {
        let art = extract_article(&event_page(""), "https://example.test/events/2026/11/01");
        assert!(art.metadata.event.location.is_none());
        assert!(art.markdown.contains("Example Hall"), "{}", art.markdown);
        assert!(!art.markdown.contains("2:00 PM"), "{}", art.markdown);
    }

    /// Without event data nothing in the template is a repeat of the
    /// frontmatter, so the same markup is left alone.
    #[test]
    fn a_page_without_event_data_keeps_its_event_markup() {
        let html = event_page("").replace(r#""@type":"Event""#, r#""@type":"Thing""#);
        let art = extract_article(&html, "https://example.test/events/2026/11/01");
        assert!(art.metadata.event.start.is_none());
        assert!(art.markdown.contains("2:00 PM"), "{}", art.markdown);
        assert!(art.markdown.contains("Back to All Events"), "{}", art.markdown);
    }

    fn summary_card(title: &str, day: &str) -> String {
        let meta = format!(
            r#"<div class="summary-metadata summary-metadata--primary"><time class="summary-metadata-item summary-metadata-item--date">{day}</time></div>
            <div class="summary-metadata summary-metadata--secondary"><span class="summary-metadata-item summary-metadata-item--location"><a href="http://maps.example.test/?q=hall">Example Hall</a></span></div>"#
        );
        format!(
            r#"<div class="summary-item">
            <div class="summary-thumbnail-outer-container"><a href="/events/{title}" class="summary-thumbnail-container">
              <div class="summary-thumbnail img-wrapper"><img src="https://example.test/{title}.png" alt="{title}">
              <div class="summary-thumbnail-event-date"><div class="summary-thumbnail-event-date-inner"><span>Nov</span><span>1</span></div></div></div></a></div>
            <div class="summary-content">
              <div class="summary-metadata-container summary-metadata-container--above-title">{meta}</div>
              <div class="summary-title"><a href="/events/{title}" class="summary-title-link">{title}</a></div>
              <div class="summary-metadata-container summary-metadata-container--below-title">{meta}</div>
              <div class="summary-excerpt"><p>Excerpt for {title} with a few more words in it.</p></div>
              <a href="/events/{title}" class="summary-read-more-link">Read more</a>
              <div class="summary-metadata-container summary-metadata-container--below-content">{meta}</div>
            </div></div>"#
        )
    }

    /// A summary block prints each card's date and venue in three places. A
    /// card keeps them once, between its title and its excerpt.
    #[test]
    fn a_summary_card_keeps_its_date_and_venue_once_in_reading_order() {
        let html = format!(
            r#"<article><p>Intro paragraph with enough words to anchor the page content here.</p>
            <div class="summary-item-list">{}{}</div></article>"#,
            summary_card("Alpha", "November 1, 2026"),
            summary_card("Beta", "December 20, 2026"),
        );
        let md = extract_article(&html, "https://example.test/").markdown;
        for fact in ["November 1, 2026", "December 20, 2026", "Example Hall"] {
            let n = md.matches(fact).count();
            assert_eq!(n, if fact == "Example Hall" { 2 } else { 1 }, "{fact} x{n}: {md}");
        }
        let at = |s: &str| md.find(s).unwrap_or_else(|| panic!("{s} missing: {md}"));
        assert!(at("[Alpha](/events/Alpha)") < at("November 1, 2026"));
        assert!(at("November 1, 2026") < at("Example Hall"));
        assert!(at("Example Hall") < at("Excerpt for Alpha"));
        assert!(at("Excerpt for Alpha") < at("[Read more](/events/Alpha)"));
        assert!(!md.contains("Nov\n") && !md.contains("Nov 1"), "date box text is gone: {md}");
    }

    /// A block set up with fewer date and venue groups than three keeps what it
    /// has: the thumbnail's date box is the only date of the first card, and
    /// the second card's only group sits above its title.
    #[test]
    fn a_summary_card_never_loses_its_only_date_or_venue() {
        let date_box_only = r#"<div class="summary-item"><a href="/events/a" class="summary-thumbnail-container">
            <div class="summary-thumbnail-event-date"><span>Nov</span> <span>1</span></div></a>
            <div class="summary-title"><a href="/events/a" class="summary-title-link">Alpha</a></div></div>"#;
        let above_only = r#"<div class="summary-item"><div class="summary-content">
            <div class="summary-metadata-container summary-metadata-container--above-title">
              <time class="summary-metadata-item summary-metadata-item--date">December 20, 2026</time></div>
            <div class="summary-title"><a href="/events/b" class="summary-title-link">Beta</a></div></div></div>"#;
        let html = format!(
            r#"<article><p>Intro paragraph with enough words to anchor the page content here.</p>
            <div class="summary-item-list">{date_box_only}{above_only}</div></article>"#
        );
        let md = extract_article(&html, "https://example.test/").markdown;
        assert!(md.contains("Nov") && md.contains('1'), "date box kept: {md}");
        assert!(md.contains("December 20, 2026"), "lone above-title group kept: {md}");
    }

    #[test]
    fn rewrite_image_links_substitutes_known_urls() {
        let md = "![alt](https://cdn.example.com/a.png) and ![other](https://elsewhere.example/b.jpg).";
        let mut map = HashMap::new();
        map.insert(
            "https://cdn.example.com/a.png".to_string(),
            "./assets/imported/abcd.png".to_string(),
        );
        let out = rewrite_image_links(md, &map);
        assert!(out.contains("![alt](./assets/imported/abcd.png)"));
        assert!(out.contains("https://elsewhere.example/b.jpg"));
    }

    #[test]
    fn wikilink_embeds_localize_files_but_not_providers() {
        let md = "![[https://drive.google.com/uc?export=download&id=A]]\n\n                  ![[https://www.youtube.com/watch?v=x1]]\n\n![[local/song.mp3]]";
        assert_eq!(
            extract_localizable_embed_urls(md),
            vec!["https://drive.google.com/uc?export=download&id=A"]
        );
        let mut map = HashMap::new();
        map.insert(
            "https://drive.google.com/uc?export=download&id=A".to_string(),
            "./assets/imported/h.mp3".to_string(),
        );
        let out = rewrite_embed_links(md, &map);
        assert!(out.contains("![](./assets/imported/h.mp3)"), "got: {out}");
        assert!(
            out.contains("![[https://www.youtube.com/watch?v=x1]]"),
            "provider embed must stay remote: {out}"
        );
        assert!(out.contains("![[local/song.mp3]]"), "local untouched: {out}");
    }


    #[test]
    fn a_localized_embed_destination_is_escaped() {
        let mut map = HashMap::new();
        map.insert(
            "https://example.com/a.mp3".to_string(),
            "./assets/imported/my song (1).mp3".to_string(),
        );
        let out = rewrite_embed_links("![[https://example.com/a.mp3]]", &map);
        assert_eq!(out, "![](./assets/imported/my%20song%20(1).mp3)");
    }

    #[test]
    fn data_uri_images_ignored() {
        let md = "![inline](data:image/png;base64,iVBOR)";
        let urls = extract_image_urls_in_markdown(md);
        assert!(urls.is_empty());
    }

    #[test]
    fn image_url_with_parentheses_preserved() {
        // URLs like https://cdn.example.com/photo(2024).jpg contain literal
        // parentheses. The regex must capture the full URL, not truncate at the
        // first ')'. Both extraction and rewrite must round-trip correctly.
        let md = "![img](https://cdn.example.com/photo(2024).jpg)";

        // extract: full URL including the parens must be returned
        let urls = extract_image_urls_in_markdown(md);
        assert_eq!(
            urls,
            vec!["https://cdn.example.com/photo(2024).jpg"],
            "extract_image_urls_in_markdown truncated URL at first ')'"
        );

        // rewrite: the substitution map keyed on the full URL must match
        let mut map = std::collections::HashMap::new();
        map.insert(
            "https://cdn.example.com/photo(2024).jpg".to_string(),
            "./assets/imported/photo2024.jpg".to_string(),
        );
        let out = rewrite_image_links(md, &map);
        assert!(
            out.contains("./assets/imported/photo2024.jpg"),
            "rewrite_image_links did not substitute URL with parens; got: {out}"
        );
    }

    /// og:image beats the first body image for cover selection.
    ///
    /// When both `og:image` and a body image are present, `og_image` should be
    /// populated from the meta tag and included in `media_urls`, so that
    /// `scrape::run` can prefer it over the first body image.
    #[test]
    fn og_image_normalized_to_resolved_form_for_cover_lookup() {
        // The cover selection in `scrape::run` looks up `og_image` in a
        // map keyed by the RESOLVED URL form (what `media_urls` holds). A raw
        // og:image whose resolved form differs — CJK path chars get
        // percent-encoded by Url::to_string — must be normalized in the
        // metadata too, or the cover silently vanishes.
        let html = r#"<html><head><title>t</title>
            <meta property="og:image" content="https://cdn.example.com/封面.jpg">
            </head><body><article>
            <p>body text long enough to be the main content candidate.</p>
            </article></body></html>"#;
        let art = extract_article(html, "https://site.example.com/post");
        let og = art.metadata.og_image.as_deref().expect("og_image set");
        assert!(
            art.media_urls.contains(og),
            "og_image ({og}) must equal its media_urls key exactly"
        );
        assert_eq!(og, "https://cdn.example.com/%E5%B0%81%E9%9D%A2.jpg");
    }

    #[test]
    fn og_image_preferred_over_first_body_image() {
        let html = r##"<!doctype html><html lang="en"><head>
            <title>Test Article</title>
            <meta property="og:image" content="https://cdn.example.com/og-cover.jpg">
            </head><body>
            <article>
              <p>Article body with enough text to pass content scoring.</p>
              <img src="https://cdn.example.com/body-image.png" alt="body image">
              <p>More text to keep the article scorer happy with the candidate.</p>
            </article>
            </body></html>"##;

        let art = extract_article(html, "https://example.com/article");

        // og_image must be captured from the meta tag.
        assert_eq!(
            art.metadata.og_image.as_deref(),
            Some("https://cdn.example.com/og-cover.jpg"),
            "og_image should be set from <meta property=\"og:image\">"
        );

        // og:image URL must be in media_urls so the download loop fetches it.
        assert!(
            art.media_urls
                .contains("https://cdn.example.com/og-cover.jpg"),
            "og:image URL must be queued in media_urls for download"
        );
    }

    // ---- douban site-adapter --------------------------------------------

    const DOUBAN_REVIEW: &str = r##"<html><head>
        <title>笔记（Man's Search for Meaning）书评</title></head><body>
        <div id="db-global-nav"><ul class="nav">
          <li><a href="https://www.douban.com">豆瓣</a></li>
          <li><a href="https://movie.douban.com">电影</a></li>
          <li><a href="https://music.douban.com">音乐</a></li>
        </ul></div>
        <div id="content"><div class="article">
          <div id="link-report-1234567"><div class="review-content clearfix">
            <p>维克多·弗兰克认为驱动人前进的根源动力是意义意志。</p>
            <p>书中这句最令我印象深刻。</p>
          </div></div>
        </div></div>
        </body></html>"##;

    const DOUBAN_NOTE: &str = r##"<html><head><title>长歌的石莲花</title></head><body>
        <div id="db-global-nav"><ul class="nav"><li><a href="/">豆瓣</a></li>
          <li><a href="https://movie.douban.com">电影</a></li></ul></div>
        <div id="link-report"><div class="note">
          <h2>会笑的仙人球</h2><p>石莲花是一种原产美洲的仙人球。</p>
        </div></div>
        </body></html>"##;

    /// Unwrap an adapter result expected to carry an HTML body.
    fn expect_html_body(content: SiteContent) -> String {
        match content.body {
            AdapterBody::Html(h) => h,
            AdapterBody::Markdown(_) => panic!("douban adapter returns HTML, not markdown"),
        }
    }

    #[test]
    fn douban_review_adapter_selects_review_body_not_nav() {
        let content =
            site_specific_content(DOUBAN_REVIEW, "https://book.douban.com/review/1234567/")
                .expect("douban host should match the site adapter");
        let out = expect_html_body(content);
        assert!(out.contains("驱动人前进的根源动力"), "got: {out}");
        assert!(!out.contains("电影"), "nav chrome leaked in: {out}");
    }

    #[test]
    fn douban_note_adapter_selects_note_body() {
        let content = site_specific_content(DOUBAN_NOTE, "https://www.douban.com/note/123456789/")
            .expect("douban host should match the site adapter");
        let out = expect_html_body(content);
        assert!(out.contains("会笑的仙人球"), "got: {out}");
        assert!(out.contains("原产美洲的仙人球"), "got: {out}");
        assert!(!out.contains("电影"), "nav chrome leaked in: {out}");
    }

    // ---- wechat article selector row ------------------------------------

    #[test]
    fn a_crawl_skips_empty_images_without_losing_lazy_images() {
        let html = r#"<main><article><h1>Morning</h1><p>Listen to the bells.</p>
            <img src="  " alt="absent"><img src="" data-src="lazy.jpg" alt="lazy">
            <img src="" srcset="wide.jpg 2x" alt="wide"></article></main>"#;
        let md = extract_article(html, "https://publication.example/reading/").markdown;
        assert!(!md.contains("absent") && md.contains("lazy.jpg") && md.contains("wide.jpg"), "{md}");
    }

    const WECHAT_ARTICLE: &str = r##"<html><head><title>Invented Post</title></head><body>
        <div id="page-content"><div id="js_content" style="visibility: hidden; opacity: 0;">
          <mp-common-profile data-pluginname="mpprofile"><div>Invented Account Card</div><div>Follow</div></mp-common-profile>
          <p>Lantern harvest begins at dusk.</p>
          <p><img data-src="https://mmbiz.qpic.cn/invented/640?wx_fmt=jpeg" data-type="jpeg"></p>
        </div></div>
        </body></html>"##;

    #[test]
    fn wechat_article_body_survives_hidden_container_without_profile_card() {
        let art = extract_article(WECHAT_ARTICLE, "https://mp.weixin.qq.com/s/invented");
        assert!(art.markdown.contains("Lantern harvest begins at dusk."), "got: {}", art.markdown);
        assert!(!art.markdown.contains("Invented Account Card"), "card leaked: {}", art.markdown);
        assert!(!art.markdown.contains("Follow"), "card leaked: {}", art.markdown);
        assert!(
            art.markdown.contains("![](https://mmbiz.qpic.cn/invented/640?wx_fmt=jpeg)"),
            "data-src image missing: {}",
            art.markdown
        );
        assert!(art.media_urls.contains("https://mmbiz.qpic.cn/invented/640?wx_fmt=jpeg"));
    }

    #[test]
    fn site_adapter_returns_none_for_non_douban() {
        let html = "<html><body><article><p>hello</p></article></body></html>";
        assert!(site_specific_content(html, "https://example.com/post").is_none());
    }

    #[test]
    fn protocol_relative_images_resolved_in_markdown_and_media_urls() {
        let html = r#"<html><head><title>t</title></head><body><article>
            <p>body text long enough to be the main content candidate.</p>
            <img src="//cdn.example.com/pic.jpg" alt="a">
            <img src="/local/pic2.jpg" alt="b">
            </article></body></html>"#;
        let art = extract_article(html, "https://site.example.com/post");
        assert!(art.media_urls.contains("https://cdn.example.com/pic.jpg"));
        assert!(art
            .media_urls
            .contains("https://site.example.com/local/pic2.jpg"));
        // The markdown tokens must be the SAME resolved URLs, so that
        // rewrite_image_links (keyed by resolved URL) finds them.
        assert!(
            art.markdown.contains("(https://cdn.example.com/pic.jpg)"),
            "got: {}",
            art.markdown
        );
        assert!(art
            .markdown
            .contains("(https://site.example.com/local/pic2.jpg)"));
    }

    #[test]
    fn metadata_overrides_win_when_some() {
        // An adapter override replaces the derived value only when Some —
        // None leaves the derived metadata untouched.
        let mut meta = ArticleMetadata {
            title: Some("Derived Title — Site".into()),
            date: None,
            author: Some("Derived Author".into()),
            ..Default::default()
        };
        apply_overrides(
            &mut meta,
            MetadataOverrides {
                title: Some("Clean Title".into()),
                date: Some("2024-10-13".into()),
                publisher: None,
                author: None,
            },
        );
        assert_eq!(meta.title.as_deref(), Some("Clean Title"));
        assert_eq!(meta.date.as_deref(), Some("2024-10-13"));
        assert_eq!(meta.author.as_deref(), Some("Derived Author"));
        assert_eq!(meta.publisher, None);
    }

    #[test]
    fn extract_article_routes_douban_review_through_adapter() {
        // End to end: the generic scorer would let `#content` swallow the nav,
        // so this asserts the adapter path produces a clean review body.
        let art = extract_article(DOUBAN_REVIEW, "https://book.douban.com/review/1234567/");
        assert!(art.markdown.contains("书中这句最令我印象深刻"), "got: {}", art.markdown);
        assert!(!art.markdown.contains("电影"), "nav leaked into markdown: {}", art.markdown);
    }

    #[test]
    fn a_themes_own_lock_box_marks_the_post_members_only() {
        let page = |content: &str| format!(r#"<html><head><title>Field Notes</title><meta name="generator" content="Ghost 6"></head><body>
            <header><button data-portal="signin">Sign in</button></header>
            <article><h1>Field Notes</h1><div class="gh-content">{content}</div></article></body></html>"#);
        let locked = extract_article(&page(r#"<section class="paywall"><h2>For members</h2><button data-portal="signup">Join</button><button data-portal="signin">Sign in</button></section>"#), "https://journal.example/notes/");
        assert!(locked.members_only);
        assert!(locked.markdown.is_empty(), "{}", locked.markdown);
        let preview = "<p>The harbour clock ran four minutes slow, and the town had arranged itself around the difference.</p>";
        for lock in [
            r#"<section class="paywall"><h2>For members</h2><div><button data-portal="signin">Sign in</button></div></section>"#,
            r#"<aside class="gh-post-upgrade-cta"><div class="gh-post-upgrade-cta-content"><h2>For members</h2><a data-portal="signup">Join</a></div></aside>"#,
        ] {
            let opened = extract_article_with_snapshot(&page(&format!("{preview}{lock}<p>Read next</p>")), None, Some("Read next, the whole text."), "https://journal.example/notes/");
            assert!(opened.members_only);
            assert!(opened.markdown.contains("The harbour clock ran"), "the public opening is lost: {}", opened.markdown);
            assert!(opened.markdown.trim_end().ends_with(moss_core::frontmatter::members::MARKER), "{}", opened.markdown);
            for after in ["For members", "Join", "Sign in", "Read next"] {
                assert!(!opened.markdown.contains(after), "{after} is in the text: {}", opened.markdown);
            }
        }
        let open = extract_article(&page(r#"<p>Open text long enough to keep as the body of this public post.</p><form data-members-form><input data-members-email><button>Subscribe</button></form>"#), "https://journal.example/notes/");
        assert!(!open.members_only, "a signup form and a header sign-in do not lock a post");
    }
}
