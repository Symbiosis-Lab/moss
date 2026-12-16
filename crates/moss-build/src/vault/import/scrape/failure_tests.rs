//! What a crawl does with a page that did not import: it writes nothing for
//! it, points the links to it at the same address on this site, and says why
//! in the report.
use super::*;
use crate::vault::import::scrape::fetch::test_server;

/// The file an earlier import left for a page it could not fetch, as that
/// import's renderer wrote it for `https://example.test/old-post/`.
const EARLIER_STUB: &str = include_str!("../../../../tests/fixtures/earlier-import-stub.md");
const EARLIER_STUB_URL: &str = "https://example.test/old-post/";

fn earlier_stub_for(url: &str) -> String {
    EARLIER_STUB.replace(EARLIER_STUB_URL, url)
}

fn page(body: &str) -> String {
    format!("<html><head><title>Page</title></head><body><article><p>{body} Long enough for the content scorer to keep it as the page body.</p></article></body></html>")
}

async fn serve_html(server: &mut mockito::ServerGuard, path: &str, body: &str) -> mockito::Mock {
    server.mock("GET", path).with_status(200).with_header("content-type", "text/html").with_body(page(body)).create_async().await
}

/// Every note the import wrote, by path from the folder, never the `.moss` data.
fn notes(folder: &Path) -> Vec<String> {
    let mut found: Vec<String> = walkdir::WalkDir::new(folder).into_iter().filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "md"))
        .filter_map(|e| e.path().strip_prefix(folder).ok().map(|p| p.to_string_lossy().into_owned()))
        .filter(|p| !p.starts_with(".moss"))
        .collect();
    found.sort();
    found
}

fn report(folder: &Path) -> String {
    std::fs::read_to_string(folder.join(".moss/data/import/report.md")).unwrap_or_default()
}

async fn crawl(base: &str, folder: &Path) -> ScrapeResult {
    let mut config = ScrapeConfig::new(format!("{base}/"), folder);
    config.recursive = true;
    scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds")
}

/// A sitemap-listed address that redirects to itself, and a link that is a
/// 404: the source site's own breakage, which no re-run can change.
#[tokio::test]
async fn a_loop_and_a_dead_link_are_reported_and_leave_no_file_and_no_rewritten_link() {
    let mut server = test_server().await;
    let base = server.url();
    let _robots = server.mock("GET", "/robots.txt").with_status(200).with_body(format!("Sitemap: {base}/sitemap.xml\n")).create_async().await;
    let _sitemap = server.mock("GET", "/sitemap.xml").with_status(200).with_header("content-type", "application/xml")
        .with_body(format!("<?xml version=\"1.0\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"><url><loc>{base}/works/</loc></url></urlset>"))
        .create_async().await;
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page(&format!("Home. <a href=\"{base}/works/\">Works</a> and <a href=\"/old-post/\">an old post</a>.")))
        .create_async().await;
    let _loop = server.mock("GET", "/works/").with_status(302).with_header("Location", "/works/").create_async().await;
    let _gone = server.mock("GET", "/old-post/").with_status(404).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let res = crawl(&base, tmp.path()).await;

    assert_eq!(notes(tmp.path()), vec!["index.md".to_string()], "no file for either address");
    let home = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(home.contains("](/works/)") && home.contains("](/old-post/)"), "links stay, same-site and as written: {home}");
    assert!(!home.contains("Page Unavailable"), "{home}");
    assert_eq!(res.failed_pages, 0, "the source's own breakage does not make the import partial");

    let report = report(tmp.path());
    assert!(report.contains("Broken on the source site"), "{report}");
    let works = report.lines().find(|l| l.contains("/works/")).unwrap_or_else(|| panic!("{report}"));
    assert!(works.contains("listed in sitemap") && works.contains(&format!("{base}/")), "{works}");
    let old = report.lines().find(|l| l.contains("/old-post/")).unwrap_or_else(|| panic!("{report}"));
    assert!(!old.contains("listed in sitemap") && old.contains(&format!("{base}/")), "{old}");
    assert!(!report.contains("Not imported, try again"), "{report}");
}

/// A 503 that outlasts the retries may clear on another run: nothing is
/// written, it is listed to try again, and the import is partial.
#[tokio::test]
async fn a_503_after_retries_is_listed_to_try_again_and_makes_the_import_partial() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page(&format!("Home. <a href=\"{base}/busy/\">Busy</a>."))).create_async().await;
    let busy = server.mock("GET", "/busy/").with_status(503).expect(3).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let res = crawl(&base, tmp.path()).await;
    busy.assert_async().await;

    assert_eq!(notes(tmp.path()), vec!["index.md".to_string()]);
    assert_eq!(res.failed_pages, 1, "an unfinished import is partial");
    let report = report(tmp.path());
    let (_, after) = report.split_once("Not imported, try again").unwrap_or_else(|| panic!("{report}"));
    assert!(after.contains("/busy/"), "{report}");
    assert!(!report.contains("Broken on the source site"), "{report}");
}

/// A page that loads but yields no content is the importer's to retry, with
/// its own wording.
#[tokio::test]
async fn a_page_with_no_content_is_listed_as_loaded_with_nothing_found() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page(&format!("Home. <a href=\"{base}/blank/\">Blank</a>."))).create_async().await;
    let _blank = server.mock("GET", "/blank/").with_status(200).with_header("content-type", "text/html")
        .with_body("<html><head><title>t</title></head><body></body></html>").create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let res = crawl(&base, tmp.path()).await;

    assert_eq!(notes(tmp.path()), vec!["index.md".to_string()]);
    assert_eq!(res.failed_pages, 1);
    let line = report(tmp.path()).lines().find(|l| l.contains("/blank/")).map(str::to_string).unwrap_or_default();
    assert!(line.contains("loaded, no content found"), "{line}");
}

/// A re-import over a folder holding stubs an earlier import wrote: the one
/// whose page loads now is overwritten by the page, the one whose page still
/// fails stays as it was and is listed, so the import never takes a published
/// address off the site.
#[tokio::test]
async fn an_untouched_earlier_stub_is_overwritten_when_its_page_loads_and_kept_while_it_still_fails() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page(&format!("Home. <a href=\"{base}/now/\">Now</a> <a href=\"{base}/gone/\">Gone</a>."))).create_async().await;
    let _now = serve_html(&mut server, "/now/", "Now the page loads.").await;
    let _gone = server.mock("GET", "/gone/").with_status(404).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("now.md"), earlier_stub_for(&format!("{base}/now/"))).unwrap();
    let gone_stub = earlier_stub_for(&format!("{base}/gone/"));
    std::fs::write(tmp.path().join("gone.md"), &gone_stub).unwrap();
    crawl(&base, tmp.path()).await;

    let now = std::fs::read_to_string(tmp.path().join("now.md")).unwrap();
    assert!(now.contains("Now the page loads.") && !now.contains("scrape_error") && !now.contains("Page Unavailable"), "{now}");
    assert_eq!(std::fs::read_to_string(tmp.path().join("gone.md")).unwrap(), gone_stub, "the stub of a page that still fails stays");
    let report = report(tmp.path());
    let (_, kept) = report.split_once("Earlier placeholder pages kept").unwrap_or_else(|| panic!("{report}"));
    assert!(kept.contains("- gone.md") && !kept.contains("now.md"), "{report}");
}

/// Of two untouched stubs for one address, the page that loads is written over
/// the shorter name, and the other, left on disk, is listed as kept.
#[tokio::test]
async fn a_second_untouched_stub_for_one_address_is_listed_as_kept() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page(&format!("Home. <a href=\"{base}/now/\">Now</a>."))).create_async().await;
    let _now = serve_html(&mut server, "/now/", "Now the page loads.").await;

    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("now.md"), earlier_stub_for(&format!("{base}/now/"))).unwrap();
    std::fs::write(tmp.path().join("now-2.md"), earlier_stub_for(&format!("{base}/now/"))).unwrap();
    crawl(&base, tmp.path()).await;

    let now = std::fs::read_to_string(tmp.path().join("now.md")).unwrap();
    assert!(now.contains("Now the page loads."), "{now}");
    let report = report(tmp.path());
    let (_, kept) = report.split_once("Earlier placeholder pages kept").unwrap_or_else(|| panic!("{report}"));
    assert!(kept.contains("- now-2.md") && !kept.contains("- now.md"), "{report}");
}

/// A stub that an earlier import had to give a numbered name keeps its
/// address: the page that loads now is written over it, not beside it.
#[tokio::test]
async fn a_page_that_loads_is_written_over_its_stub_at_the_stubs_own_path() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page(&format!("Home. <a href=\"{base}/now/\">Now</a>."))).create_async().await;
    let _now = serve_html(&mut server, "/now/", "Now the page loads.").await;

    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("now-2.md"), earlier_stub_for(&format!("{base}/now/"))).unwrap();
    crawl(&base, tmp.path()).await;

    let now = std::fs::read_to_string(tmp.path().join("now-2.md")).unwrap();
    assert!(now.contains("Now the page loads.") && !now.contains("scrape_error") && !now.contains("Page Unavailable"), "{now}");
    assert!(!tmp.path().join("now.md").exists(), "{:?}", notes(tmp.path()));
}

/// A page that fails for now, here a 503 past its retries, leaves its stub
/// as it was.
#[tokio::test]
async fn a_stub_whose_page_fails_for_now_is_kept_unchanged() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page(&format!("Home. <a href=\"{base}/busy/\">Busy</a>."))).create_async().await;
    let _busy = server.mock("GET", "/busy/").with_status(503).expect(3).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let stub = earlier_stub_for(&format!("{base}/busy/"));
    std::fs::write(tmp.path().join("busy.md"), &stub).unwrap();
    crawl(&base, tmp.path()).await;

    assert_eq!(std::fs::read_to_string(tmp.path().join("busy.md")).unwrap(), stub);
    assert!(report(tmp.path()).contains("- busy.md"), "{}", report(tmp.path()));
}

/// A stub the person edited is theirs: a re-import keeps it and the report
/// says it is there.
#[tokio::test]
async fn an_edited_earlier_stub_survives_a_reimport_and_is_listed() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page(&format!("Home. <a href=\"{base}/gone/\">Gone</a>."))).create_async().await;
    let _gone = server.mock("GET", "/gone/").with_status(404).create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let edited = format!("{}\n\nMoved to the new shop, see the contact page.\n", earlier_stub_for(&format!("{base}/gone/")).trim_end());
    std::fs::write(tmp.path().join("gone.md"), &edited).unwrap();
    crawl(&base, tmp.path()).await;

    assert_eq!(std::fs::read_to_string(tmp.path().join("gone.md")).unwrap(), edited);
    assert!(report(tmp.path()).contains("gone.md"), "{}", report(tmp.path()));
}

#[tokio::test]
async fn a_link_to_an_address_that_redirects_to_a_page_already_written_points_at_that_page() {
    let mut server = test_server().await;
    let base = server.url();
    let canonical = format!("<link rel=\"canonical\" href=\"{base}/\">");
    let home = format!("<html><head><title>Home</title>{canonical}</head><body><article><p>Home. <a href=\"/about/\">About</a>. Long enough for the content scorer to keep it as the page body.</p></article></body></html>");
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html").with_body(home).create_async().await;
    let _about = serve_html(&mut server, "/about/", "See <a href=\"../work\">my work</a>.").await;
    let _work = server.mock("GET", "/work").with_status(301).with_header("Location", "/").create_async().await;
    let tmp = tempfile::tempdir().unwrap();
    crawl(&base, tmp.path()).await;
    assert_eq!(notes(tmp.path()), vec!["about.md".to_string(), "index.md".to_string()]);
    let about = std::fs::read_to_string(tmp.path().join("about.md")).unwrap();
    assert!(about.contains("[my work](/)"), "{about}");
}

/// A page the crawl never reached, here past its page limit, is linked by the
/// address a browser would open on this site, so the build names the link
/// instead of failing to resolve it; a link off the site stays as it was.
#[tokio::test]
async fn a_relative_link_to_a_page_the_import_never_fetched_points_at_its_address_on_this_site() {
    let mut server = test_server().await;
    let base = server.url();
    let _home = server.mock("GET", "/").with_status(200).with_header("content-type", "text/html")
        .with_body(page("Home. <a href=\"later/\">Later</a> and <a href=\"https://elsewhere.test/x/\">elsewhere</a>."))
        .create_async().await;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = ScrapeConfig::new(format!("{base}/"), tmp.path());
    config.recursive = true;
    config.max_pages = Some(1);
    scrape_to_folder(config, |_| {}).await.expect("the crawl itself succeeds");

    let home = std::fs::read_to_string(tmp.path().join("index.md")).unwrap();
    assert!(home.contains("](/later/)"), "{home}");
    assert!(home.contains("](https://elsewhere.test/x/)"), "{home}");
}
