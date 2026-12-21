//! The picture a post shows above its text.
//!
//! Themes draw it in the article's own `<header>`, which the extractor strips
//! with bylines and share buttons, so it is read here from the raw page. A
//! leaf page shows only the pictures its body places, so the import writes it
//! into the body; `cover:` keeps the same file for cards and feeds.

use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use std::sync::LazyLock;
use url::Url;

use super::super::converter::{extract_image_urls_in_markdown, resolve_url};
use crate::vault::import::widgets::html_to_markdown;

/// Size renditions of one picture: Ghost's `/size/w600/` path segment and
/// WordPress's `-1024x768` file suffix.
static SIZE_VARIANT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"/size/w\d+(?:h\d+)?/|-\d+x\d+(\.[A-Za-z0-9]+)$").expect("static regex")
});

/// One identity for every rendition of a picture.
fn same_picture(url: &str, base: &Option<Url>) -> Option<String> {
    let abs = resolve_url(url, base)?;
    let abs = crate::vault::import::media::strip_query_transform(&abs).unwrap_or(abs);
    Some(SIZE_VARIANT.replace_all(&abs, |c: &regex::Captures| match c.get(1) {
        Some(ext) => ext.as_str().to_string(),
        None => "/".to_string(),
    }).into_owned())
}

/// The picture above the text, as markdown that points at `cover` (the
/// resolved `og:image`, so the body and `cover:` share one download). When the
/// page's own feature figure is another file than the share image, the
/// markdown points at that file instead. `None` unless the page shows a
/// picture inside its article before any body text, and the body does not
/// already hold it.
pub(crate) fn above_the_text(html: &str, cover: &str, body: &str, base_url: &str) -> Option<String> {
    let base = Url::parse(base_url).ok();
    let wanted = same_picture(cover, &base)?;
    if extract_image_urls_in_markdown(body).iter().any(|src| same_picture(src, &base).as_deref() == Some(&wanted)) {
        return None;
    }
    let doc = Html::parse_document(html);
    let containers = Selector::parse("article, main").expect("static selector");
    let container = doc.select(&containers).next()?;
    let (img, target) = match first_before_text(container, true, |img| renditions(img).any(|src| same_picture(src, &base).as_deref() == Some(&wanted))) {
        Some(img) => (img, cover.to_string()),
        None => {
            let img = first_before_text(container, false, |img| img.ancestors().filter_map(ElementRef::wrap).any(|a| a.value().name() == "figure"))?;
            let src = img.value().attr("src").or_else(|| renditions(img).last())?;
            let own = same_picture(src, &base)?;
            if extract_image_urls_in_markdown(body).iter().any(|b| same_picture(b, &base).as_deref() == Some(&own)) {
                return None;
            }
            (img, resolve_url(src, &base)?)
        }
    };
    let alt = img.value().attr("alt").unwrap_or("");
    let caption = img
        .ancestors()
        .filter_map(ElementRef::wrap)
        .take(3)
        .find(|e| e.value().name() == "figure")
        .and_then(|figure| figure.children().filter_map(ElementRef::wrap).find(|e| e.value().name() == "figcaption"))
        .and_then(|c| html_to_markdown(&c.inner_html()).ok())
        .map(|md| md.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|md| !md.is_empty());
    // An italic line under a picture is its caption; with none, a closing `|`
    // keeps the alt text from being shown as one.
    Some(match caption {
        Some(caption) => format!("![{}]({target})\n*{caption}*", alt_text(alt)),
        None => format!("![{}|]({target})", alt_text(alt)),
    })
}

fn alt_text(alt: &str) -> String {
    alt.split_whitespace().collect::<Vec<_>>().join(" ").replace('[', "\\[").replace(']', "\\]")
}

/// A section folder draws its cover itself: the page without the picture
/// paragraph [`above_the_text`] put first. `None` when the body does not open
/// with it.
pub(crate) fn without_it(page: &str) -> Option<String> {
    let span = moss_core::frontmatter::frontmatter_span(page)?;
    let cover = page.get(..span.body)?.lines().find_map(|l| l.strip_prefix("cover: "))?.trim().trim_matches('"');
    let body = page.get(span.body..)?;
    let lead = body.len() - body.trim_start().len();
    let rest = body.get(lead..)?;
    let end = rest.find("\n\n").unwrap_or(rest.len());
    let first = rest.get(..end)?.lines().next()?;
    if !(first.starts_with("![") && first.ends_with(&format!("]({cover})"))) {
        return None;
    }
    Some(format!("{}{}", page.get(..span.body + lead)?, rest.get(end..)?.trim_start_matches('\n')))
}

/// Every address an `<img>` names for itself.
fn renditions<'a>(img: ElementRef<'a>) -> impl Iterator<Item = &'a str> {
    let el = img.value();
    let single = ["src", "data-src"].into_iter().filter_map(move |a| el.attr(a));
    let set = ["srcset", "data-srcset"]
        .into_iter()
        .filter_map(move |a| el.attr(a))
        .flat_map(|s| s.split(','))
        .filter_map(|entry| entry.split_whitespace().next());
    single.chain(set)
}

/// A paragraph normally ends the search. A title header may put its excerpt
/// first, but only the known cover can follow it, never a byline portrait.
fn first_before_text<'a>(root: ElementRef<'a>, matching_cover: bool, is_it: impl Fn(ElementRef<'a>) -> bool) -> Option<ElementRef<'a>> {
    for node in root.descendants() {
        match node.value() {
            Node::Element(e) if e.name() == "img" => {
                let img = ElementRef::wrap(node)?;
                if is_it(img) {
                    return Some(img);
                }
            }
            Node::Text(t) if !t.trim().is_empty() => {
                let Some(p) = node.ancestors().filter_map(ElementRef::wrap).find(|a| a.value().name() == "p") else { continue };
                if !matching_cover { return None; }
                static HEADER: LazyLock<Selector> = LazyLock::new(|| Selector::parse("article > header").expect("static selector"));
                static PICTURE: LazyLock<Selector> = LazyLock::new(|| Selector::parse("h1 ~ figure img").expect("static selector"));
                let header = p.ancestors().filter_map(ElementRef::wrap).find(|el| HEADER.matches(el))?;
                return header.select(&PICTURE).find(|img| is_it(*img));
            }
            _ => {}
        }
    }
    None
}


#[cfg(test)]
mod tests {
    use super::super::super::converter::extract_article;

    const BASE: &str = "https://journal.example/content/images";

    fn post(og: &str, header: &str, body: &str) -> String {
        format!(r#"<html><head><title>Gallery style</title>
            <meta property="og:image" content="{og}"></head>
            <body class="post-template"><header class="site-header"><img src="{BASE}/logo.png" alt="Journal"></header>
            <main><article class="single post">
              <header class="single-header">
                <h1 class="single-title">Gallery style</h1>
                {header}
              </header>
              <div class="single-content gh-content">{body}</div>
            </article></main></body></html>"#)
    }

    fn figure(src: &str, caption: &str) -> String {
        format!(r#"<figure class="single-media"><img srcset="{BASE}/size/w400/2025/09/ui.jpg 400w, {BASE}/size/w1920/2025/09/ui.jpg 1920w"
            src="{src}" alt="A grey interface">{caption}</figure>"#)
    }

    const TEXT: &str = "<p>If you build a digital product, your brand will have two visual dimensions, and this paragraph is long enough to be the body.</p><p>A second paragraph, so the scorer takes the article.</p>";

    fn images(markdown: &str) -> usize {
        markdown.matches("![").count()
    }

    #[test]
    fn the_picture_above_a_post_is_kept_with_its_caption_before_the_text() {
        let caption = r#"<figcaption><span>To illustrate this post: the </span><a href="https://apps.example/"><span>Grey app</span></a><span> is built on a grey palette.</span></figcaption>"#;
        let html = post(&format!("{BASE}/size/w1200/2025/09/ui.jpg"), &figure(&format!("{BASE}/size/w1920/2025/09/ui.jpg"), caption), TEXT);
        let art = extract_article(&html, "https://journal.example/gallery-style/");
        let md = &art.markdown;
        let picture = md.find("![A grey interface](").unwrap_or_else(|| panic!("picture missing: {md}"));
        let credit = md.find("[Grey app](https://apps.example/)").unwrap_or_else(|| panic!("caption missing: {md}"));
        let text = md.find("If you build").expect("body text");
        assert!(picture < credit && credit < text, "{md}");
        assert_eq!(images(md), 1, "{md}");
        // One file: the body's picture and `cover:` are the same download.
        let og = art.metadata.og_image.clone().expect("og:image");
        assert!(md.contains(&format!("]({og})")), "{md}");
        assert_eq!(art.media_urls.len(), 1, "{:?}", art.media_urls);
    }

    #[test]
    fn a_feature_picture_that_is_another_file_than_the_share_image_is_kept_in_the_body() {
        let og = format!("{BASE}/size/w1200/2025/06/issue-one-1.jpg");
        let html = post(&og, &figure(&format!("{BASE}/size/w1920/2025/07/issue-one.jpg"), ""), TEXT);
        let art = extract_article(&html, "https://journal.example/gallery-style/");
        let md = &art.markdown;
        assert!(md.find("![A grey interface").is_some_and(|i| i < md.find("If you build").unwrap_or(0)), "{md}");
        assert!(md.contains("2025/07/issue-one.jpg"), "{md}");
        assert_eq!(images(md), 1, "{md}");
    }

    #[test]
    fn the_post_header_excerpt_does_not_hide_the_cover_or_promote_a_portrait() {
        let cover = format!("{BASE}/2025/09/ui.jpg");
        let excerpt = r#"<p class="gh-article-excerpt">A short introduction.</p>"#;
        let byline = format!(r#"<figure><img src="{BASE}/author.jpg" alt="Writer"></figure>"#);
        let picture = figure(&format!("{BASE}/size/w600/2025/09/ui.jpg"), "<figcaption>Opening scene</figcaption>");
        for (lead, count) in [(format!("{excerpt}{byline}{picture}"), 1), (format!("{excerpt}{byline}"), 0)] {
            let art = extract_article(&post(&cover, &lead, TEXT), "https://journal.example/gallery-style/");
            assert_eq!(images(&art.markdown), count, "{}", art.markdown);
            assert!(!art.markdown.contains("author.jpg"));
            if count == 1 {
                assert!(art.markdown.starts_with("![A grey interface]") && art.markdown.contains("*Opening scene*"), "{}", art.markdown);
            }
        }
        let body = format!("{TEXT}{picture}");
        assert!(super::above_the_text(&post(&cover, excerpt, &body), &cover, "Words", "https://journal.example/gallery-style/").is_none());
    }

    #[test]
    fn a_share_image_the_page_does_not_show_stays_out_of_the_body() {
        let html = post(&format!("{BASE}/size/w1200/2025/09/ui.jpg"), "", TEXT);
        let art = extract_article(&html, "https://journal.example/gallery-style/");
        assert_eq!(images(&art.markdown), 0, "{}", art.markdown);
    }

    #[test]
    fn a_picture_the_body_already_has_at_another_size_is_not_added_again() {
        let og = format!("{BASE}/size/w1200/2025/09/ui.jpg");
        let body = format!(r#"<p><img src="{BASE}/size/w600/2025/09/ui.jpg" alt="Inline"></p>{TEXT}"#);
        let html = post(&og, &figure(&format!("{BASE}/size/w1920/2025/09/ui.jpg"), ""), &body);
        let art = extract_article(&html, "https://journal.example/gallery-style/");
        assert_eq!(images(&art.markdown), 1, "{}", art.markdown);
    }

    #[test]
    fn a_logo_or_portrait_in_the_header_is_not_the_posts_picture() {
        let portrait = format!(r#"<a class="author"><img src="{BASE}/size/w100/author.jpg" alt="The author"></a>"#);
        let og = format!("{BASE}/logo.png");
        let html = post(&og, &portrait, TEXT);
        let art = extract_article(&html, "https://journal.example/gallery-style/");
        assert_eq!(images(&art.markdown), 0, "{}", art.markdown);
    }

    #[test]
    fn a_listing_keeps_its_cover_out_of_the_body() {
        let og = format!("{BASE}/size/w1200/2025/09/ui.jpg");
        let html = post(&og, &figure(&format!("{BASE}/size/w1920/2025/09/ui.jpg"), ""), TEXT).replace("post-template", "tag-template");
        let art = extract_article(&html, "https://journal.example/tag/notes/");
        assert!(art.metadata.listing);
        assert_eq!(images(&art.markdown), 0, "{}", art.markdown);
    }

    /// A folder's home draws its cover itself; a post in it shows the picture
    /// in its body, the same file as its `cover:`. The server holds only the
    /// uploads, so each page must ask for the original of a resized address.
    #[tokio::test]
    async fn a_folder_home_leaves_its_picture_to_the_cover() {
        use crate::vault::import::scrape::fetch::test_server;
        use crate::vault::import::scrape::{run::scrape_to_folder, service::ScrapeConfig};
        let mut server = test_server().await;
        let base = server.url();
        let page = |picture: &str, link: &str| format!(r#"<html><head><meta property="og:image" content="{base}/content/images/size/w1200/2025/09/{picture}"></head><body>
            <main><article><header><h1>Title</h1><figure><img src="{base}/content/images/size/w1920/2025/09/{picture}" alt="Seen"><figcaption>Credit line</figcaption></figure></header>
            <p>Body text long enough to be extracted as the content of this page.</p>{link}</article></main></body></html>"#);
        let mut mocks = Vec::new();
        let site = r#"<html><body><article><p>The site's own home, long enough to be extracted as content.</p><a href="/notes/">Notes</a></article></body></html>"#.to_string();
        for (path, body) in [("/", site), ("/notes/", page("home.jpg", r#"<a href="/notes/one/">One</a>"#)), ("/notes/one/", page("one.jpg", ""))] {
            mocks.push(server.mock("GET", path).with_status(200).with_header("content-type", "text/html").with_body(body).create_async().await);
        }
        for picture in ["home.jpg", "one.jpg"] {
            mocks.push(server.mock("GET", format!("/content/images/2025/09/{picture}").as_str()).with_status(200).with_header("content-type", "image/jpeg").with_body("jpg").create_async().await);
        }
        let tmp = tempfile::tempdir().unwrap();
        let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
        config.recursive = true;
        scrape_to_folder(config, |_| {}).await.expect("the crawl succeeds");
        let written: Vec<_> = walkdir::WalkDir::new(tmp.path()).into_iter().filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "md")).map(|e| e.path().to_path_buf()).collect();
        let read = |name: &str| written.iter().find(|p| std::fs::read_to_string(p).unwrap().contains(name)).map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or_else(|| panic!("{name} not written: {written:?}"));
        let post = read("one.jpg");
        let cover = post.lines().find_map(|l| l.strip_prefix("cover: ")).expect("cover").trim_matches('"').to_string();
        assert!(post.contains(&format!("![Seen]({cover})")), "{post}");
        assert!(post.contains(&format!("![Seen]({cover})\n*Credit line*")), "{post}");
        let home = read("home.jpg");
        assert!(home.contains("cover: "), "{home}");
        assert!(!home.contains("![Seen]") && !home.contains("Credit line"), "{home}");
    }

    #[test]
    fn the_picture_paragraph_comes_off_a_page_that_opens_with_it() {
        let page = "---\ncover: \"./assets/imported/home.jpg\"\n---\n\n![Seen](./assets/imported/home.jpg)\n*Credit line*\n\nBody text.\n";
        assert_eq!(super::without_it(page).as_deref(), Some("---\ncover: \"./assets/imported/home.jpg\"\n---\n\nBody text.\n"));
        let other = page.replace("](./assets/imported/home.jpg)", "](./assets/imported/other.jpg)");
        assert_eq!(super::without_it(&other), None);
    }
}
