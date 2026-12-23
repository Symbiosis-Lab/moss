use super::super::{scrape::fetch::test_server, source::{import_source, ImportOptions, ImportResult}};
use serde_json::json;
use std::{fs, path::Path};

async fn run(url: &str, out: &Path, signed_in: bool) -> ImportResult {
    crate::system::seed_app_version("0.15.23");
    let bundle = tempfile::tempdir().unwrap();
    let posts: Vec<_> = [
        ("about", "page", "published", "public"),
        ("draft", "post", "draft", "public"),
        ("sample", "post", "published", "members"),
        ("premium", "post", "published", "paid"),
        ("first", "post", "published", "public"),
        ("second", "post", "published", "public"),
    ].into_iter().map(|(slug, kind, status, visibility)| json!({
        "published_at": if slug == "first" { "2026-05-02T12:00:00Z" } else { "2026-05-01T12:00:00Z" },
        "id":slug, "type":kind, "slug":slug, "title":slug, "status":status, "visibility":visibility, "html":"<p>Saved words.</p>"
    })).collect();
    let data = json!({"posts":posts, "settings":[
        {"key":"title","value":"From export"}, {"key":"description","value":"Archive"},
        {"key":"logo","value":"/content/images/mark.png"}
    ]});
    fs::create_dir_all(bundle.path().join("content/images")).unwrap();
    fs::write(bundle.path().join("content/images/mark.png"), b"export logo").unwrap();
    fs::write(bundle.path().join("site.json"), json!({"url":url}).to_string()).unwrap();
    fs::write(bundle.path().join("export.json"), json!({"db":[{"data":data}]}).to_string()).unwrap();
    let options = ImportOptions { own_site: Some(url.into()), capture_ghost_design: signed_in, ..Default::default() };
    import_source(bundle.path().to_str().unwrap(), out, options, |_| {}).await.unwrap()
}

const HOME: &str = r#"<html><head><meta property="og:site_name" content="From web"><style>body {color:#345678} article h1 {font-size:3rem}</style></head><body><header><a href="/"><img src="/other.svg" alt="From web"></a></header></body></html>"#;

#[tokio::test]
async fn only_signed_in_ghost_reads_a_public_post_and_preserves_export_fields() {
    let mut server = test_server().await;
    let root = server.mock("GET", "/").with_header("content-type", "text/html").with_body(HOME).expect(1).create_async().await;
    let post = server.mock("GET", "/first/").with_header("content-type", "text/html")
        .with_body("<article><h1>First</h1><p>Reading</p></article>").expect(1).create_async().await;
    let other = server.mock("GET", mockito::Matcher::Regex("^/(draft|sample|premium|about|second|other.svg)".into())).expect(0).create_async().await;
    let disk = tempfile::tempdir().unwrap();
    assert!(!run(&server.url(), disk.path(), false).await.scrape.chrome.ran);
    let out = tempfile::tempdir().unwrap();
    let result = run(&server.url(), out.path(), true).await;
    assert!(result.scrape.chrome.ran, "{:?}", result.report);
    let note = out.path().join("index.md");
    let home = fs::read_to_string(&note).unwrap();
    assert!(home.contains("From export") && home.contains("Archive") && home.contains("logo:") && !home.contains("From web"), "{home}");
    let css = fs::read_to_string(out.path().join(".moss/theme/style.css")).unwrap();
    assert!(css.contains("--moss-title-size: 3rem"), "{css}");
    fs::write(&note, home.replace("From export", "Mine")).unwrap();
    run(&server.url(), out.path(), true).await;
    assert!(fs::read_to_string(note).unwrap().contains("Mine"));
    root.assert_async().await;
    post.assert_async().await;
    other.assert_async().await;
}

#[tokio::test]
async fn a_ghost_password_page_or_another_site_cannot_supply_the_design() {
    let mut other = test_server().await;
    let _away = other.mock("GET", "/").with_header("content-type", "text/html").with_body(HOME).create_async().await;
    for location in ["/private/".to_owned(), format!("{}/", other.url())] {
        let mut server = test_server().await;
        let redirect = server.mock("GET", "/").with_status(302).with_header("location", &location).create_async().await;
        let _private = server.mock("GET", "/private/").with_header("content-type", "text/html").with_body(HOME).create_async().await;
        let out = tempfile::tempdir().unwrap();
        let result = run(&server.url(), out.path(), true).await;
        redirect.assert_async().await;
        assert!(!result.scrape.chrome.ran && !out.path().join(".moss/theme/style.css").exists());
        assert!(fs::read_to_string(out.path().join("first.md")).unwrap().contains("Saved words."));
        assert!(result.report.iter().any(|line| line.contains("public site design")));
    }
}

#[tokio::test]
async fn signed_in_home_uses_the_export_chronology_for_its_grid() {
    let mut server = test_server().await;
    for (first, second, grid) in [("first", "second", true), ("second", "first", false), ("draft", "about", false)] {
        let html = format!(r#"<html><head><style>.feed {{ display:grid; grid-template-columns:1fr 1fr }}</style></head>
            <body><main class="feed"><article class="post"><h2><a href="/{first}/">First</a></h2></article>
            <article class="post"><h2><a href="/{second}/">Second</a></h2></article></main></body></html>"#);
        let root = server.mock("GET", "/").with_header("content-type", "text/html").with_body(html).expect(1).create_async().await;
        let post = server.mock("GET", "/first/").with_status(404).expect(1).create_async().await;
        let out = tempfile::tempdir().unwrap();
        run(&server.url(), out.path(), true).await;
        let home = fs::read_to_string(out.path().join("index.md")).unwrap();
        assert_eq!(home.contains("children_style: \"grid\""), grid, "{home}");
        root.assert_async().await;
        post.assert_async().await;
    }
}
