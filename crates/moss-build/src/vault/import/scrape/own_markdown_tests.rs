use super::*;
use crate::vault::import::scrape::fetch::test_server;
use crate::vault::import::scrape::run::scrape_to_folder;
use crate::vault::import::scrape::service::ScrapeConfig;

fn url(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn one_post_spelled_the_ways_a_feed_and_a_crawl_differ_has_one_key() {
    let page = key(&url("http://example.org/posts/one"));
    for spelling in ["https://example.org/posts/one/", "https://www.example.org/posts/one", "http://EXAMPLE.org/posts/one/#top"] {
        assert_eq!(key(&url(spelling)), page, "{spelling}");
    }
    assert_ne!(key(&url("http://example.org/posts/one?p=2")), page);
    assert_ne!(key(&url("http://example.org/posts/on")), page);
}

#[test]
fn a_feed_keeps_only_the_sites_own_items_that_carry_markdown() {
    let feed = r#"<?xml version="1.0"?>
<rss version="2.0" xmlns:source="http://source.scripting.com/"><channel>
<item><link>https://example.org/a/</link><source:markdown>Own *a*</source:markdown></item>
<item><link>https://example.org/b/</link><description>html only</description></item>
<item><link>https://elsewhere.net/c/</link><source:markdown>Not ours</source:markdown></item>
<item><link>https://example.org/d/</link><source:markdown>   </source:markdown></item>
</channel></rss>"#;
    let own = OwnMarkdown::parse(feed, "example.org");
    assert_eq!(own.get("http://www.example.org/a"), Some("Own *a*"));
    assert_eq!(own.0.len(), 1);
}

#[test]
fn blocks_without_html_keep_the_authors_text_byte_for_byte() {
    let md = "# Title\n\nSome *emphasis*  and a [link](/x/)\n\n- one\n- two\n";
    assert_eq!(prepare(md, &url("https://example.org/p/")).0, md);
}

#[test]
fn raw_html_in_the_authors_markdown_is_converted_as_an_imported_page_is() {
    let md = "Before.\n\n<iframe src=\"https://www.youtube.com/embed/abc123\"></iframe>\n\n\
              <script>alert(1)</script>\n\n\
              A picture <img src=\"/up/x.jpg\" alt=\"Heron\" onerror=\"alert(2)\"> inline.\n\nAfter.\n";
    let (out, _) = prepare(md, &url("https://example.org/p/"));
    assert!(out.starts_with("Before.\n\n"), "{out}");
    assert!(out.ends_with("\n\nAfter.\n"), "{out}");
    assert!(out.contains("![[https://www.youtube.com/watch?v=abc123"), "{out}");
    assert!(out.contains("![Heron|](/up/x.jpg)"), "{out}");
    assert!(!out.contains("<script") && !out.contains("alert(") && !out.contains("onerror"), "{out}");
}

#[test]
fn a_block_with_html_keeps_its_links_to_definitions_elsewhere() {
    let md = "See [the notes][r] and <b>this</b>.\n\n[r]: https://example.org/notes \"Notes\"\n";
    let (out, _) = prepare(md, &url("https://example.org/p/"));
    assert!(out.contains("[the notes](https://example.org/notes"), "{out}");
}

#[test]
fn the_feeds_tried_are_the_sites_own_in_page_order() {
    let scope = UrlScope::new("https://example.org/").unwrap();
    let html = r#"<head>
        <link rel="alternate" type="application/rss+xml" href="https://www.example.org/feed.xml">
        <link rel="alternate" type="application/rss+xml" href="https://elsewhere.net/feed.xml">
        <link rel="alternate" type="application/rss+xml" href="http://example.org/comments/feed/">
        <link rel="alternate" type="application/atom+xml" href="/atom.xml"></head>"#;
    assert_eq!(
        feeds_on_site(html, "https://example.org/", &scope),
        ["https://www.example.org/feed.xml", "http://example.org/comments/feed/"]
    );
}

/// The case the feature is for: a micro.blog-style blog whose RSS feed
/// carries each recent post's markdown in `source:markdown`.
#[tokio::test]
async fn a_feed_with_source_markdown_writes_those_posts_from_the_authors_text() {
    let mut server = test_server().await;
    let base = server.url();
    let https_twin = base.replace("http://", "https://");
    let page = |title: &str, body: &str| {
        format!(
            "<html><head><title>{title}</title>\
             <link rel=\"alternate\" type=\"application/rss+xml\" href=\"/feed.xml\"></head>\
             <body><article><h1>{title}</h1><p>{body}</p></article></body></html>"
        )
    };
    let mut mocks = Vec::new();
    for (path, body) in [
        ("/", page("Home", &format!(
            "A blog. <a href=\"{base}/posts/one/\">One</a> <a href=\"{base}/posts/two/\">Two</a> \
             <a href=\"{base}/posts/three/\">Three</a>"
        ))),
        ("/posts/one/", page("One", "Converted from HTML, post one, which the feed has in markdown.")),
        ("/posts/two/", page("Two", "Converted from HTML, post two, which the feed has in markdown.")),
        ("/posts/three/", page("Three", "Converted from HTML, post three, which the feed lacks.")),
    ] {
        mocks.push(server.mock("GET", path).with_status(200).with_header("content-type", "text/html").with_body(body).create_async().await);
    }
    mocks.push(server.mock("GET", "/uploads/heron.jpg").with_status(200).with_header("content-type", "image/jpeg").with_body(b"\xFF\xD8\xFF\xE0heron").create_async().await);
    let feed = format!(
        r#"<?xml version="1.0"?>
<rss version="2.0" xmlns:source="http://source.scripting.com/"><channel>
<item><link>{base}/posts/one/</link><description>&lt;p&gt;html&lt;/p&gt;</description>
<source:markdown>Written *by hand*, with [the next post](/posts/two/).

![A heron](/uploads/heron.jpg)

&lt;iframe src="https://www.youtube.com/embed/abc123"&gt;&lt;/iframe&gt;

The end.</source:markdown></item>
<item><link>{https_twin}/posts/two</link>
<source:markdown>Second, by hand.

&lt;script&gt;alert(1)&lt;/script&gt;

&lt;img src="/uploads/heron.jpg" alt="" onerror="alert(2)"&gt;</source:markdown></item>
<item><link>{base}/posts/three/</link><description>html only</description></item>
</channel></rss>"#
    );
    mocks.push(server.mock("GET", "/feed.xml").with_status(200).with_header("content-type", "application/rss+xml").with_body(feed).create_async().await);

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    scrape_to_folder(config, |_| {}).await.unwrap();
    let notes: Vec<std::path::PathBuf> = walkdir::WalkDir::new(tmp.path())
        .into_iter()
        .filter_map(Result::ok)
        .map(|e| e.into_path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    let note = |slug: &str| -> String {
        let found = notes.iter().find(|p| p.to_string_lossy().contains(slug));
        std::fs::read_to_string(found.unwrap_or_else(|| panic!("no note for {slug} in {notes:?}"))).unwrap()
    };

    let one = note("one");
    assert!(one.contains("Written *by hand*, with [the next post]("), "{one}");
    assert!(one.contains("\n\nThe end."), "{one}");
    assert!(!one.contains("Converted from HTML"), "{one}");
    assert!(one.contains("![A heron](") && !one.contains("/uploads/heron.jpg)"), "picture not localized: {one}");
    assert!(one.contains("![[https://www.youtube.com/watch?v=abc123"), "{one}");

    let two = note("two");
    assert!(two.contains("Second, by hand."), "{two}");
    assert!(!two.contains("<script") && !two.contains("alert(") && !two.contains("onerror"), "{two}");

    let three = note("three");
    assert!(three.contains("Converted from HTML, post three"), "{three}");
}
