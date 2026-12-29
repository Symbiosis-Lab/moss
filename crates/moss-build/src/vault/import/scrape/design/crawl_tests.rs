//! The chrome pass as a user meets it: a crawl against a mock site, then the
//! files the crawl left behind.

use std::path::Path;
use crate::vault::import::scrape::fetch::{test_server, Client};

use super::super::run::scrape_to_folder;
use super::super::service::ScrapeConfig;

const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\"><path d=\"M0 0h8v8z\"/></svg>";
const BODY: &str = "Page body, long enough to be extracted as content by the generic scorer.";

fn article(body: &str) -> String {
    format!("<article><p>{BODY} {body}</p></article>")
}

fn page(title: &str) -> String {
    format!("<html><head><title>{title}</title></head><body>{}</body></html>", article(title))
}

fn home_html(head: &str, header: &str, footer: &str) -> String {
    format!(
        "<html><head><title>Studio Example — Furniture and objects</title>{head}</head><body>\
         {header}{}{footer}</body></html>",
        article("Home. <a href=\"/news\">News</a>")
    )
}

const HEAD_FULL: &str = "<meta property=\"og:site_name\" content=\"Studio Example\">\
                         <link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\">";

const HEADER_FULL: &str = "<header><a href=\"/\"><img src=\"/logo.svg\" alt=\"Studio Example\"></a>\
    <nav><ul><li><a href=\"/about\">About</a></li><li><a href=\"/work\">Work</a></li>\
    <li><a href=\"/contact\">Contact</a></li>\
    <li><a href=\"https://other.example/shop\">Shop</a></li></ul></nav></header>";

const FOOTER_FULL: &str = "<footer><p>12 Example Street, Testville</p>\
    <a href=\"https://instagram.com/studioexample\" aria-label=\"Instagram\"><svg></svg></a>\
    <a href=\"https://www.facebook.com/studioexample\" title=\"Facebook\"><i class=\"icon\"></i></a>\
    </footer>";

struct Site {
    server: mockito::ServerGuard,
    _mocks: Vec<mockito::Mock>,
}

async fn site(pages: &[(&str, String)], files: &[(&str, &str)]) -> Site {
    let mut server = test_server().await;
    let mut mocks = Vec::new();
    for (path, body) in pages {
        mocks.push(
            server
                .mock("GET", *path)
                .with_status(200)
                .with_header("content-type", "text/html")
                .with_body(body)
                .create_async()
                .await,
        );
    }
    for (path, body) in files {
        mocks.push(
            server
                .mock("GET", *path)
                .with_status(200)
                .with_header("content-type", "image/svg+xml")
                .with_body(body)
                .create_async()
                .await,
        );
    }
    Site { server, _mocks: mocks }
}

async fn crawl(site: &Site, out: &Path) -> super::super::run::ScrapeResult {
    crawl_as(site, out, Client::no_own_site()).await
}

async fn crawl_as(site: &Site, out: &Path, client: Client) -> super::super::run::ScrapeResult {
    let mut config = ScrapeConfig::new(format!("{}/", site.server.url()), out);
    config.recursive = true;
    config.client = client;
    scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds")
}

fn read(out: &Path, rel: &str) -> String {
    std::fs::read_to_string(out.join(rel)).unwrap()
}

fn full_pages() -> Vec<(&'static str, String)> {
    vec![
        ("/", home_html(HEAD_FULL, HEADER_FULL, FOOTER_FULL)),
        ("/about", page("About")),
        ("/work", page("Work")),
        ("/contact", page("Contact")),
        ("/news", page("News")),
    ]
}

#[tokio::test]
async fn a_crawl_writes_the_sites_chrome_beside_its_pages() {
    let site = site(&full_pages(), &[("/logo.svg", SVG), ("/favicon.svg", SVG)]).await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();

    let res = crawl(&site, out).await;

    assert_eq!(res.total_pages, 5);
    assert_eq!(
        res.chrome.line().unwrap(),
        "site chrome: nav 3 item(s), logo, footer, favicon"
    );

    let home = read(out, "index.md");
    assert!(home.contains("title: \"Studio Example\"\n"), "{home}");
    assert!(home.contains("description: \"Furniture and objects\"\n"), "{home}");
    assert!(!home.contains("nav:"), "{home}");
    let logo = home
        .lines()
        .find_map(|l| l.strip_prefix("logo: \"./"))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap_or_else(|| panic!("no logo line:\n{home}"));
    assert!(logo.starts_with("assets/imported/") && logo.ends_with(".svg"), "{logo}");
    assert_eq!(read(out, logo), SVG);

    for (rel, order) in [("about.md", 1), ("work.md", 2), ("contact.md", 3)] {
        let note = read(out, rel);
        assert!(note.contains(&format!("\nnav: true\norder: {order}\n---\n")), "{rel}:\n{note}");
    }

    let footer = read(out, "footer.md");
    assert!(footer.contains("12 Example Street, Testville"), "{footer}");
    assert!(footer.contains("[Instagram](https://instagram.com/studioexample) · [Facebook](https://www.facebook.com/studioexample)"), "{footer}");
    assert!(!footer.starts_with("---"), "a slot page needs no frontmatter: {footer}");

    assert_eq!(read(out, "assets/favicon.svg"), SVG);
}

#[tokio::test]
async fn a_page_the_nav_does_not_link_keeps_exactly_the_frontmatter_the_crawl_gave_it() {
    let site = site(&full_pages(), &[("/logo.svg", SVG), ("/favicon.svg", SVG)]).await;
    let tmp = tempfile::tempdir().unwrap();
    crawl(&site, tmp.path()).await;

    let news = read(tmp.path(), "news.md");
    let keys: Vec<String> = moss_core::frontmatter::frontmatter_map(&news).into_keys().collect();
    let mut keys = keys;
    keys.sort();
    assert_eq!(keys, ["origin", "title"], "{news}");
}

#[tokio::test]
async fn what_the_folder_already_has_is_left_as_it_is() {
    let site = site(&full_pages(), &[("/logo.svg", SVG), ("/favicon.svg", SVG)]).await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    std::fs::write(out.join("footer.md"), "mine\n").unwrap();
    std::fs::create_dir_all(out.join("assets")).unwrap();
    std::fs::write(out.join("assets/favicon.png"), b"mine").unwrap();

    let res = crawl(&site, out).await;

    assert_eq!(read(out, "footer.md"), "mine\n");
    assert_eq!(std::fs::read(out.join("assets/favicon.png")).unwrap(), b"mine");
    assert!(!out.join("assets/favicon.svg").exists());
    assert_eq!(
        res.chrome.line().unwrap(),
        "site chrome: nav 3 item(s), logo, footer left unchanged (this site's differs), favicon left unchanged"
    );
}

#[tokio::test]
async fn a_platform_default_icon_writes_no_favicon() {
    let head = "<link rel=\"icon\" href=\"/pfavico.ico\">";
    let site = site(&[("/", home_html(head, "", FOOTER_FULL))], &[]).await;
    let tmp = tempfile::tempdir().unwrap();

    crawl(&site, tmp.path()).await;

    assert!(tmp.path().join("footer.md").exists(), "the chrome pass ran");

    // A folder with nothing to hold is not made at all.
    let favicons: Vec<_> = std::fs::read_dir(tmp.path().join("assets"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("favicon"))
        .collect();
    assert!(favicons.is_empty(), "{favicons:?}");
}

#[tokio::test]
async fn a_page_with_no_header_nav_and_no_footer_writes_no_chrome_and_says_so() {
    let site = site(&[("/", home_html("", "", ""))], &[]).await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();

    let res = crawl(&site, out).await;

    assert_eq!(res.chrome.line().unwrap(), "site chrome: none found");
    assert!(!out.join("footer.md").exists());
    assert_eq!(
        read(out, "index.md").lines().filter(|l| l.starts_with("nav") || l.starts_with("logo")).count(),
        0
    );
}

#[tokio::test]
async fn a_single_file_import_reads_no_chrome() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    let page = home_html(HEAD_FULL, HEADER_FULL, FOOTER_FULL);
    let file = out.join("saved.html");
    std::fs::write(&file, page).unwrap();

    let res = super::super::import_local::import_local_file(&file, out, &Client::no_own_site()).await.unwrap();

    assert_eq!(res.chrome.line(), None);
    assert!(!out.join("footer.md").exists());
    assert!(!out.join("assets/favicon.svg").exists());
}

/// moss puts every root-level page of a site with content folders in the nav
/// bar unless told otherwise, so a 4-item menu over seven root pages must come
/// out as three `nav: true` pages and three `nav: false` ones.
#[tokio::test]
async fn pages_the_menu_does_not_show_are_kept_out_of_the_nav_bar() {
    let header = "<header><nav><a href=\"/\">Home</a><a href=\"/a\">A</a>\
                  <a href=\"/b\">B</a><a href=\"/c\">C</a></nav></header>";
    let links = "<a href=\"/d\">D</a> <a href=\"/e\">E</a> <a href=\"/f\">F</a> \
                 <a href=\"/blog/post\">Post</a>";
    let mut pages = vec![(
        "/",
        format!(
            "<html><head><title>Studio Example</title></head><body>{header}{}</body></html>",
            article(links)
        ),
    )];
    for p in ["/a", "/b", "/c", "/d", "/e", "/f", "/blog/post"] {
        pages.push((p, page(&p[1..].replace('/', " "))));
    }
    let site = site(&pages, &[]).await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();

    crawl(&site, out).await;

    for (rel, order) in [("a.md", 1), ("b.md", 2), ("c.md", 3)] {
        assert!(read(out, rel).contains(&format!("\nnav: true\norder: {order}\n")), "{rel}");
    }
    for rel in ["d.md", "e.md", "f.md"] {
        assert!(read(out, rel).contains("\nnav: false\n---\n"), "{rel}");
    }
    for rel in ["index.md", "blog/post.md"] {
        assert!(!read(out, rel).contains("nav:"), "{rel} is not a root-level candidate");
    }
}

const DESIGN_HEAD: &str = "<link rel=\"stylesheet\" href=\"/fonts.css?family=Field+Sans\">\
    <link rel=\"stylesheet\" href=\"/screen.css\">\
    <style>:root { --site-accent-color: #b0302a }</style>";

const DESIGN_HOME: &str = "<html><head><title>Studio Example</title>{head}</head>\
    <body><main><h1>Studio Example</h1><article><p>Body text, long enough to be extracted as content by the generic scorer.</p>\
    <h2><a href=\"/notes\">Notes</a></h2></article></main></body></html>";

/// A post whose text holds a link, which the theme draws in its own blue.
const DESIGN_POST: &str = "<html><head><title>Notes</title>{head}</head>\
    <body><main><article class=\"prose\"><h1>Notes</h1><p>Body text, long enough to be extracted as content by the generic scorer, \
    with <a href=\"/\">a link home</a>.</p></article></main></body></html>";

/// A Google-Fonts-shaped stylesheet: two families, only one of them used.
const FONTS_CSS: &str = "@font-face { font-family: 'Field Sans'; font-style: normal; font-weight: 400; \
    src: url(/static/field-sans-latin.woff2) format('woff2'); }\n\
    @font-face { font-family: 'Field Sans'; font-style: italic; src: url(/static/field-sans-italic.woff2) format('woff2'); }\n\
    @font-face { font-family: 'Field Sans'; font-weight: 700; src: url(data:font/woff2;base64,d09GMgABAAA=) format('woff2'); }\n\
    @font-face { font-family: 'Unused Serif'; src: url(/static/unused.woff2) format('woff2'); }";

const SCREEN_CSS: &str = "body { font-family: 'Field Sans', sans-serif; color: #202020; background: #fdfcf8 } .prose a { color: #2050c0 }";

async fn design_site() -> Site {
    design_site_with(SCREEN_CSS).await
}

async fn design_site_with(screen_css: &str) -> Site {
    let pages = [("/", DESIGN_HOME.replace("{head}", DESIGN_HEAD)), ("/notes", DESIGN_POST.replace("{head}", DESIGN_HEAD))];
    let mut site = site(&pages, &[]).await;
    for (path, body, kind) in [
        ("/fonts.css?family=Field+Sans", FONTS_CSS.as_bytes(), "text/css"),
        ("/screen.css", screen_css.as_bytes(), "text/css"),
        ("/static/field-sans-latin.woff2", b"wOF2 field sans".as_slice(), "font/woff2"),
        ("/static/unused.woff2", b"wOF2 unused".as_slice(), "font/woff2"),
        ("/static/field-sans-italic.woff2", b"<html>not found</html>".as_slice(), "text/html"),
    ] {
        site._mocks.push(site.server.mock("GET", path).with_status(200).with_header("content-type", kind).with_body(body).create_async().await);
    }
    site
}

#[tokio::test]
async fn a_crawl_writes_the_sites_look_as_moss_tokens_and_copies_its_font() {
    let site = design_site().await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();

    let res = crawl(&site, out).await;

    let css = read(out, ".moss/theme/style.css");
    assert!(css.contains("@font-face {\n  font-family: \"Field Sans\";\n  src: url(fonts/field-sans-latin.woff2) format(\"woff2\");"), "{css}");
    assert!(css.contains("--moss-font-body: 'Field Sans', -apple-system,"), "{css}");
    assert!(css.contains("--moss-color-text: #202020;") && css.contains("--moss-color-accent: #b0302a;"), "{css}");
    assert!(css.contains("--moss-link-color: #2050c0;"), "the link colour is read from the post: {css}");
    assert!(!css.contains("Unused Serif"), "a family no token names is not copied: {css}");
    assert_eq!(std::fs::read(out.join(".moss/theme/fonts/field-sans-latin.woff2")).unwrap(), b"wOF2 field sans");
    assert!(!out.join(".moss/theme/fonts/unused.woff2").exists());
    assert!(!css.contains("field-sans-italic") && !out.join(".moss/theme/fonts/field-sans-italic.woff2").exists(), "an error page is not a font: {css}");
    assert!(read(out, ".moss/config.toml").contains("color_scheme = \"light\""), "no dark scheme in the source");
    assert!(!css.contains("data:"), "{css}");
    assert!(res.chrome.residuals.iter().any(|r| r == "font Field Sans is served as a data: address, which is not copied"), "{:?}", res.chrome.residuals);
    let line = res.chrome.line().unwrap();
    assert!(line.ends_with(", font Field Sans") && line.contains("design "), "{line}");
}

#[tokio::test]
async fn a_near_black_source_with_light_text_is_written_as_the_dark_scheme() {
    let site = design_site_with("body { color: #ffffff; background: #000003 }").await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();

    crawl(&site, out).await;

    let css = read(out, ".moss/theme/style.css");
    assert!(css.contains("--moss-color-bg: #000003;"), "{css}");
    let config = read(out, ".moss/config.toml");
    assert!(config.contains("color_scheme = \"dark\""), "{config}");
}

#[tokio::test]
async fn a_light_page_under_a_translucent_black_wash_stays_light() {
    let site = design_site_with("body { color: #333333; background: rgba(0,0,0,.04) }").await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();

    crawl(&site, out).await;

    let config = read(out, ".moss/config.toml");
    assert!(config.contains("color_scheme = \"light\""), "{config}");
}

#[tokio::test]
async fn a_translucent_dark_wash_over_a_light_page_is_not_a_dark_scheme_even_with_light_text() {
    let site = design_site_with("body { color: #ffffff; background: rgba(0,0,0,.04) }").await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();

    crawl(&site, out).await;

    let config = read(out, ".moss/config.toml");
    assert!(config.contains("color_scheme = \"light\""), "{config}");
}

#[tokio::test]
async fn dark_text_on_a_black_page_is_not_a_dark_scheme() {
    let site = design_site_with("body { color: #333333; background: #000000 }").await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();

    crawl(&site, out).await;

    let config = read(out, ".moss/config.toml");
    assert!(config.contains("color_scheme = \"light\""), "{config}");
}

#[tokio::test]
async fn a_theme_the_author_already_shaped_stays() {
    let site = design_site().await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    std::fs::create_dir_all(out.join(".moss/theme")).unwrap();
    std::fs::write(out.join(".moss/theme/style.css"), ":root { --moss-color-accent: #123456; }\n").unwrap();

    let res = crawl(&site, out).await;

    assert_eq!(read(out, ".moss/theme/style.css"), ":root { --moss-color-accent: #123456; }\n");
    assert!(!out.join(".moss/theme/fonts").exists());
    assert!(res.chrome.line().unwrap().ends_with("design left unchanged"), "{:?}", res.chrome.line());
}

#[tokio::test]
async fn a_stylesheet_that_cannot_be_read_or_is_imported_is_reported_and_its_host_slowed() {
    // A `<style>`'s own import is read, as a moss-built site links its theme.
    let home = "<html><head><title>Studio Example</title>\
        <link rel=\"stylesheet\" href=\"/busy.css\">\
        <style>@import url(\"/theme.css\") layer(themes);</style></head>\
        <body><main><article><p>Body text, long enough to be extracted as content by the generic scorer.</p></article></main></body></html>";
    let mut site = site(&[("/", home.to_string())], &[("/theme.css", "@import url(\"/print.css\"); body { color: #202020 }")]).await;
    site._mocks.push(site.server.mock("GET", "/busy.css").with_status(429).create_async().await);
    let tmp = tempfile::tempdir().unwrap();

    let res = crawl(&site, tmp.path()).await;

    let busy = format!("{}/busy.css", site.server.url());
    assert!(res.chrome.residuals.iter().any(|r| r.starts_with(&format!("stylesheet {busy} could not be read (429 "))), "{:?}", res.chrome.residuals);
    let theme = format!("{}/theme.css", site.server.url());
    assert!(res.chrome.residuals.iter().any(|r| *r == format!("stylesheet {theme} imports /print.css, which is not read")), "{:?}", res.chrome.residuals);
    assert!(!res.chrome.residuals.iter().any(|r| r.contains("imports /theme.css")), "{:?}", res.chrome.residuals);
    assert!(!res.rate_limited_hosts.is_empty(), "a 429 on a stylesheet slows its host as on a page");
}

#[tokio::test]
async fn a_colour_scheme_the_folder_already_sets_stays() {
    let site = design_site().await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    std::fs::create_dir_all(out.join(".moss")).unwrap();
    std::fs::write(out.join(".moss/config.toml"), "[site]\ncolor_scheme = \"auto\"\n").unwrap();

    crawl(&site, out).await;

    assert!(read(out, ".moss/theme/style.css").contains("--moss-color-text"), "the design is written");
    assert_eq!(read(out, ".moss/config.toml"), "[site]\ncolor_scheme = \"auto\"\n");
}

#[tokio::test]
async fn a_stylesheet_on_a_local_or_private_address_is_not_requested() {
    let home = "<html><head><title>Studio Example</title>\
        <link rel=\"stylesheet\" href=\"http://127.0.0.1:9/theme.css\">\
        <link rel=\"stylesheet\" href=\"http://169.254.169.254/latest.css\">\
        <link rel=\"stylesheet\" href=\"http://[fe80::1]/x.css\">\
        <style>body { color: #202020 }</style></head>\
        <body><main><article><p>Body text, long enough to be extracted as content by the generic scorer.</p></article></main></body></html>";
    let site = site(&[("/", home.to_string())], &[]).await;
    let tmp = tempfile::tempdir().unwrap();

    let client = Client::no_own_site();

    crawl_as(&site, tmp.path(), client.clone()).await;

    let refused = client.refused_report();
    for sheet in ["http://127.0.0.1:9/theme.css", "http://169.254.169.254/latest.css", "http://[fe80::1]/x.css"] {
        assert!(refused.contains(&format!("Not fetched: {sheet}")), "{sheet}: {refused:?}");
    }
}

#[tokio::test]
async fn a_token_named_only_in_a_comment_is_no_override_of_the_author_s() {
    let site = design_site().await;
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path();
    std::fs::create_dir_all(out.join(".moss/theme")).unwrap();
    let own = "/* --moss-color-accent: #123456; */\nbody { margin: 0; }\n";
    std::fs::write(out.join(".moss/theme/style.css"), own).unwrap();

    crawl(&site, out).await;

    let css = read(out, ".moss/theme/style.css");
    assert!(css.starts_with(own.trim_end()) && css.contains("--moss-color-text: #202020;"), "{css}");
}

#[tokio::test]
async fn a_menu_item_worded_unlike_its_page_title_keeps_its_words_as_the_nav_label() {
    let header = "<header><nav><ul><li><a href=\"/about\">about</a></li>\
        <li><a href=\"/work\">\u{2724} Work \u{2724}</a></li>\
        <li><a href=\"/contact\">Contact</a></li></ul></nav></header>";
    let mut pages = full_pages();
    pages[0].1 = home_html(HEAD_FULL, header, FOOTER_FULL);
    let site = site(&pages, &[("/logo.svg", SVG), ("/favicon.svg", SVG)]).await;
    let tmp = tempfile::tempdir().unwrap();
    crawl(&site, tmp.path()).await;

    let about = read(tmp.path(), "about.md");
    assert!(about.contains("\nnav: true\norder: 1\nnav_label: \"about\"\n---\n"), "{about}");
    let work = read(tmp.path(), "work.md");
    assert!(work.contains("\nnav_label: \"\u{2724} Work \u{2724}\"\n"), "{work}");
    let contact = read(tmp.path(), "contact.md");
    assert!(!contact.contains("nav_label"), "a label equal to the title says nothing new: {contact}");
}

#[tokio::test]
async fn only_the_dated_feed_sets_the_folders_grid() {
    let cards = |names: &[&str]| names.iter().map(|name| format!(r#"<article class="post"><h2><a href="/{name}/">{name}</a></h2></article>"#)).collect::<String>();
    let pages = ["one", "two", "three", "four", "five"].map(|name| format!("/{name}/"));
    for (grid, placement, expected) in [("picks", "", false), ("feed", "", true), ("feed", ".feed > * {grid-column:2}", false)] {
        let html = format!(r#"<html><head><title>Journal</title><style>.{grid} {{display:grid;grid-template-columns:repeat(3, 1fr)}}
            {placement} @media (max-width:600px) {{.{grid} {{grid-template-columns:1fr}}}}</style></head>
            <body class="home-template"><main><h2>Selected</h2><section class="picks">{}</section>
            <h2>Latest</h2><section class="feed">{}</section></main></body></html>"#,
            cards(&["three", "five", "four"]), cards(&["one", "two"]));
        let mut routes = vec![("/", html)];
        for (day, path) in (1..=5).rev().zip(&pages) {
            routes.push((path.as_str(), format!(r#"<html><head><title>{path}</title><meta property="article:published_time" content="2026-01-0{day}T08:00:00Z"></head><body class="post-template">{}</body></html>"#, article(path))));
        }
        let site = site(&routes, &[]).await;
        let out = tempfile::tempdir().unwrap();
        crawl(&site, out.path()).await;
        let saved = read(out.path(), "index.md");
        assert!(saved.contains(":::grid 3"), "{saved}");
        assert_eq!(saved.contains("children_style: \"grid\""), expected, "{grid} {placement}: {saved}");
        if expected {
            std::fs::write(out.path().join("index.md"), saved.replace("children_style: \"grid\"", "children_style: \"summary\"")).unwrap();
            crawl(&site, out.path()).await;
            assert!(read(out.path(), "index.md").contains("children_style: \"summary\""));
        }
    }
}

#[tokio::test]
async fn a_hero_needs_a_visible_tagline_and_the_matching_saved_cover() {
    for (image, words, expected) in [("cover.svg", "Studio stories", true), ("other.svg", "Studio stories", false), ("cover.svg", "", false)] {
        let html = format!(r#"<html><head><title>Studio</title><meta property="og:image" content="/cover.svg"></head>
            <body class="home-template"><header class="site-cover"><img class="cover-image" src="/{image}">
            <div class="cover-description">{words}</div></header><main>{}</main></body></html>"#, article("From the studio."));
        let site = site(&[("/", html)], &[("/cover.svg", SVG), ("/other.svg", SVG)]).await;
        let out = tempfile::tempdir().unwrap();
        crawl(&site, out.path()).await;
        let saved = read(out.path(), "index.md");
        assert_eq!(saved.contains(":::hero"), expected, "{saved}");
        if expected {
            assert!(saved.contains("# Studio stories\n:::") && saved.contains("From the studio."), "{saved}");
            std::fs::write(out.path().join("index.md"), saved.replace("Studio stories", "Edited")).unwrap();
            crawl(&site, out.path()).await;
            let kept = read(out.path(), "index.md");
            assert!(kept.contains("# Edited") && kept.matches(":::hero").count() == 1, "{kept}");
        }
    }
}

#[tokio::test]
async fn fluid_columns_share_the_home_page_width_and_heading_scale() {
    let html = r#"<html><head><title>Portfolio</title><style>html {font-size:16px} main h1 {letter-spacing:-.125rem}</style></head>
      <body><main><smp-section data-layout="fluid"><smp-content><h1 data-font-size-xl="5rem" data-font-size-xs="2rem" data-line-height-xl="4rem" data-line-height-xs="2.5rem">Design practice</h1></smp-content>
      <smp-row id="intro"><smp-column data-xl-width="7"><p>Introduction to our small design practice.</p></smp-column>
      <smp-column data-xl-width="5"><p>Plans for our next studio show.</p></smp-column></smp-row></smp-section>
      <smp-section data-force-fullscreen="true"><smp-row id="partial"><smp-column data-xl-width="4">More</smp-column>
      <smp-column data-xl-width="8">About our work.</smp-column></smp-row></smp-section></main></body></html>"#;
    let site = site(&[("/", html.into())], &[]).await;
    let out = tempfile::tempdir().unwrap();
    crawl(&site, out.path()).await;
    let saved = read(out.path(), "index.md");
    assert!(saved.contains("content_width: \"full\"") && saved.contains(":::grid 2 7:5"), "{saved}");
    let css = read(out.path(), ".moss/theme/style.css");
    assert!(css.contains("body[data-page=\"home\"]") && css.contains("--moss-read-h1: 5rem") && css.contains("--moss-read-h1: 2rem"), "{css}");
    assert!(css.contains("article h1:not(.moss-article-title, .moss-card-title)") && css.contains("line-height: 0.8;") && css.contains("line-height: 1.25;"), "{css}");
    assert!(css.contains("letter-spacing: -0.025em;") && css.contains("letter-spacing: -0.0625em;"), "{css}");
}

#[tokio::test]
async fn a_split_intro_keeps_the_picture_on_the_side_the_page_specifies() {
    for side in ["right", "left", "unknown"] {
        let html = format!(r#"<html><head><title>Journal</title></head><body><main>
            <div class="hero-grid is-hero-image-{side}"><figure class="hero-image"><img src="/intro.svg"></figure>
            <div class="hero-content"><h1>Dispatches</h1><p>Our latest work from the harbour, with a monthly letter.</p></div></div>
            <h2>Recent news</h2><p>More reports and interviews.</p></main></body></html>"#);
        let site = site(&[("/", html)], &[("/intro.svg", SVG)]).await;
        let out = tempfile::tempdir().unwrap();
        crawl(&site, out.path()).await;
        let saved = read(out.path(), "index.md");
        assert_eq!(saved.contains(":::grid 2 {page}"), side != "unknown", "{saved}");
        if side != "unknown" {
            assert_eq!(saved.find("# Dispatches").unwrap() < saved.find("![").unwrap(), side == "right", "{saved}");
            assert!(saved.contains(":::\n\n## Recent news"), "{saved}");
        }
    }
}

#[tokio::test]
async fn a_fluid_footer_cannot_widen_a_fixed_homepage() {
    let html = r#"<html><head><title>Studio</title></head><body><main>
      <smp-section data-layout="grid"><smp-row id="intro"><smp-column data-xl-width="7"><p>News of our first workshop.</p></smp-column>
      <smp-column data-xl-width="5"><p>More about our new studio.</p></smp-column></smp-row></smp-section></main>
      <footer><smp-section data-layout="fluid"><smp-row id="contact"><smp-column>Mail</smp-column><smp-column>Phone</smp-column></smp-row></smp-section></footer></body></html>"#;
    let site = site(&[("/", html.into())], &[]).await;
    let out = tempfile::tempdir().unwrap();
    crawl(&site, out.path()).await;
    let saved = read(out.path(), "index.md");
    assert!(saved.contains(":::grid 2 7:5") && !saved.contains("content_width:"), "{saved}");
}

/// A theme built the way Ghost's own are: `gh-` classes, a 62.5% root size, an
/// accent set in the page's head and columns drawn by a `gh-canvas` grid.
#[tokio::test]
async fn a_ghost_style_theme_gives_the_site_its_colours_type_and_width() {
    let head = r#"<link rel="stylesheet" href="/assets/built/screen.css"><style>:root { --ghost-accent-color: #9a3412 }</style>"#;
    let bar = r#"<header class="gh-head"><a class="gh-head-logo" href="/">Tin Letters</a><nav class="gh-head-menu"><a href="/kites/">Kites</a></nav></header>"#;
    let home = format!(r#"<html><head><title>Tin Letters</title>{head}</head><body class="home-template"><div class="gh-viewport">{bar}
        <main class="gh-main"><div class="gh-feed"><article class="gh-card post"><a class="gh-card-link" href="/kites/"><h2 class="gh-card-title">On kites</h2></a>
        <p class="gh-card-excerpt">What a kite asks of the wind and of the hand that holds it.</p></article></div></main></div></body></html>"#);
    let post = format!(r#"<html><head><title>On kites</title>{head}</head><body class="post-template"><div class="gh-viewport">{bar}
        <main class="gh-main"><article class="gh-article post"><header class="gh-article-header gh-canvas"><h1 class="gh-article-title">On kites</h1></header>
        <section class="gh-content gh-canvas"><p>A kite asks for wind, for string, and for a hand that <a href="/">knows when to let go</a> of it.</p><h2>The string</h2>
        <p>Wax it, wind it, and keep it dry until the morning you need it.</p></section></article></main></div></body></html>"#);
    let screen = ":root { --content-width: 680px; --font-serif: Lora, serif } html { font-size: 62.5% } \
        body { font-family: Karla, sans-serif; font-size: 1.8rem; color: #1c1917; background: #fbf7ef } h1, h2, h3 { font-family: var(--font-serif); font-weight: 800 } \
        .gh-canvas { --gap: 3.6rem; --main: min(var(--content-width, 720px), 100% - var(--gap) * 2); display: grid; \
        grid-template-columns: [full-start] minmax(var(--gap), 1fr) [main-start] var(--main) [main-end] minmax(var(--gap), 1fr) [full-end] } \
        .gh-canvas > * { grid-column: main-start / main-end } .gh-content a { color: var(--ghost-accent-color) } .gh-content > p { font-size: 2rem; line-height: 1.6 }";
    let site = site(&[("/", home), ("/kites/", post)], &[("/assets/built/screen.css", screen)]).await;
    let out = tempfile::tempdir().unwrap();
    crawl(&site, out.path()).await;
    let css = read(out.path(), ".moss/theme/style.css");
    for value in ["--moss-color-text: #1c1917;", "--moss-color-bg: #fbf7ef;", "--moss-color-accent: #9a3412;", "--moss-font-body: 'Karla'", "--moss-font-heading: 'Lora'",
        "--moss-font-heading-weight: 800;", "--moss-link-color: var(--moss-color-accent);", "--moss-reading-size-base: 1.25rem;", "--moss-read-leading: 1.6;", "--moss-content-width: calc(34 * var(--moss-reading-size));"] {
        assert!(css.contains(value), "{value} is missing: {css}");
    }
}
