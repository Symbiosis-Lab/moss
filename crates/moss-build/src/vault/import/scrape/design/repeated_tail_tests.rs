use std::path::Path;

use super::super::super::fetch::{test_server, Client};
use super::super::super::run::scrape_to_folder;
use super::super::super::service::ScrapeConfig;
use super::super::super::run::ScrapeResult;
use super::super::ChromePart;

/// A page closed by a footer block that has no element, class or id of its own.
fn page(title: &str, footer: &str) -> String {
    format!(
        "<html><head><title>{title}</title></head><body><article>\
         <p>Body of the page called {title}, long enough to be extracted as content by the generic scorer.</p>{footer}\
         </article></body></html>"
    )
}

const FOOTER: &str = "<h3>Learn here for free</h3><p>Copyright Example Person, 2025</p>\
    <p><a href=\"/join\">Join</a> the example list</p>";

/// Crawl a site from `/`, which links to every other page given as (path, footer).
async fn crawl(home_footer: &str, pages: &[(String, String)], out: &Path) -> ScrapeResult {
    let mut server = test_server().await;
    let links: String = pages.iter().map(|(path, _)| format!("<a href=\"{path}\">Page {path}</a> ")).collect();
    let mut all = vec![("/".to_string(), page("Home", &format!("<p>{links}</p>{home_footer}")))];
    all.extend(pages.iter().map(|(path, footer)| (path.clone(), page(&format!("Page {path}"), footer))));
    let mut mocks = Vec::new();
    for (path, body) in &all {
        mocks.push(server.mock("GET", path.as_str()).with_status(200).with_header("content-type", "text/html").with_body(body).create_async().await);
    }
    let mut config = ScrapeConfig::new(format!("{}/", server.url()), out);
    config.recursive = true;
    config.client = Client::no_own_site();
    scrape_to_folder(config, |_| {}).await.expect("the crawl succeeds")
}

/// Ten pages in all: nine of them end with `footer`, the last has none.
async fn crawl_ten_pages(footer: &str, out: &Path) -> ScrapeResult {
    let pages: Vec<(String, String)> = (1..10).map(|i| (format!("/p{i}"), if i == 9 { String::new() } else { footer.to_string() })).collect();
    crawl(footer, &pages, out).await
}

fn read(out: &Path, rel: &str) -> String {
    std::fs::read_to_string(out.join(rel)).unwrap()
}

#[tokio::test]
async fn a_footer_that_closes_nearly_every_page_is_written_once_and_cut_from_the_pages() {
    let tmp = tempfile::tempdir().unwrap();
    crawl_ten_pages(FOOTER, tmp.path()).await;

    let footer = read(tmp.path(), "footer.md");
    assert!(footer.contains("Copyright Example Person, 2025"), "{footer}");
    assert!(footer.contains("Learn here for free"), "{footer}");
    for rel in ["index.md", "p1.md", "p8.md"] {
        let page = read(tmp.path(), rel);
        assert!(!page.contains("Copyright Example Person"), "{rel}:\n{page}");
        assert!(!page.contains("Learn here for free"), "{rel}:\n{page}");
        assert!(page.contains("Body of the page"), "{rel}:\n{page}");
    }
}

#[tokio::test]
async fn a_footer_in_the_folder_already_wins_and_pages_it_does_not_match_are_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("footer.md"), "Their own footer.\n").unwrap();
    let result = crawl_ten_pages(FOOTER, tmp.path()).await;

    assert_eq!(read(tmp.path(), "footer.md"), "Their own footer.\n");
    assert!(read(tmp.path(), "p1.md").contains("Copyright Example Person, 2025"));
    assert_eq!(result.chrome.footer, ChromePart::Differs);
    let line = result.chrome.line().unwrap();
    assert!(line.contains("footer left unchanged (this site's differs; 9 page(s) keep their own)"), "{line}");
}

#[tokio::test]
async fn links_in_the_footer_resolve_from_the_root_when_the_pages_sit_in_a_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let footer = "<p>Copyright Example Person, 2025</p><p>See the <a href=\"/work/a\">first work</a></p>";
    let pages: Vec<(String, String)> = "abcde".chars().map(|c| (format!("/work/{c}"), footer.to_string())).collect();
    crawl("", &pages, tmp.path()).await;

    let footer = read(tmp.path(), "footer.md");
    assert!(footer.contains("](work/a.md)"), "{footer}");
    assert!(!read(tmp.path(), "work/c.md").contains("Copyright Example Person"));
}

#[tokio::test]
async fn a_tail_that_is_only_a_builder_credit_writes_nothing_and_cuts_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    crawl_ten_pages("<p>Proudly powered by Example Builder</p>", tmp.path()).await;

    assert!(!tmp.path().join("footer.md").exists());
    assert!(read(tmp.path(), "p1.md").contains("Proudly powered by Example Builder"));
}

#[tokio::test]
async fn a_tail_on_fewer_than_three_pages_is_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    crawl(FOOTER, &[("/p1".to_string(), FOOTER.to_string())], tmp.path()).await;

    assert!(!tmp.path().join("footer.md").exists());
    assert!(read(tmp.path(), "p1.md").contains("Copyright Example Person, 2025"));
}

#[tokio::test]
async fn a_tail_on_seven_of_ten_pages_is_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let pages: Vec<(String, String)> = (1..10).map(|i| (format!("/p{i}"), if i <= 6 { FOOTER.to_string() } else { String::new() })).collect();
    crawl(FOOTER, &pages, tmp.path()).await;

    assert!(!tmp.path().join("footer.md").exists());
    assert!(read(tmp.path(), "p1.md").contains("Copyright Example Person, 2025"));
}

#[tokio::test]
async fn a_footer_in_the_folder_that_says_the_same_lets_the_pages_be_cut() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("footer.md"), "### Learn here for free\n\nCopyright Example Person, 2025\n").unwrap();
    crawl_ten_pages("<h3>Learn here for free</h3><p>Copyright Example Person, 2025</p>", tmp.path()).await;

    assert!(!read(tmp.path(), "p1.md").contains("Copyright Example Person"));
    assert!(read(tmp.path(), "p1.md").contains("Body of the page"));
}

#[tokio::test]
async fn a_page_that_is_nothing_but_the_tail_keeps_a_block_of_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    let only = "<html><head><title>Only</title></head><body><article><p>Copyright Example Person, 2025</p></article></body></html>";
    let mut pages: Vec<(String, String)> = (1..9).map(|i| (format!("/p{i}"), FOOTER.to_string())).collect();
    pages.push(("/only".to_string(), only.to_string()));
    crawl(FOOTER, &pages, tmp.path()).await;

    assert!(!read(tmp.path(), "p1.md").contains("Copyright Example Person"));
    assert!(read(tmp.path(), "p1.md").contains("Body of the page"));
    assert!(read(tmp.path(), "only.md").contains("Copyright Example Person"));
}

#[tokio::test]
async fn tails_that_differ_in_a_word_are_not_the_same_tail() {
    let tmp = tempfile::tempdir().unwrap();
    let a = "<p>Copyright Example Person, 2025</p>";
    let b = "<p>Copyright Example Person, 2024</p>";
    let pages: Vec<(String, String)> = (1..10).map(|i| (format!("/p{i}"), if i % 2 == 0 { a } else { b }.to_string())).collect();
    crawl(a, &pages, tmp.path()).await;

    assert!(!tmp.path().join("footer.md").exists());
    assert!(read(tmp.path(), "p1.md").contains("Copyright Example Person, 2024"));
}

#[tokio::test]
async fn a_footer_the_chrome_pass_wrote_is_still_reported_as_written_when_the_tail_matches_it() {
    let tmp = tempfile::tempdir().unwrap();
    let pages: Vec<(String, String)> = (1..10).map(|i| (format!("/p{i}"), "<p>Copyright Example Person, 2025</p>".to_string())).collect();
    let result = crawl("<footer><p>Copyright Example Person, 2025</p></footer>", &pages, tmp.path()).await;

    assert!(!read(tmp.path(), "p1.md").contains("Copyright Example Person"));
    assert_eq!(result.chrome.footer, ChromePart::Written);
}

mod blocks {
    use super::super::{blocks_of, key};

    #[test]
    fn a_fenced_blank_line_does_not_split_a_block() {
        let blocks = blocks_of("one\n\n```\na\n\nb\n```\n\ntwo\n", 0);
        assert_eq!(blocks.len(), 3, "{blocks:?}");
    }

    #[test]
    fn links_are_compared_by_where_they_point_from_the_root() {
        assert_eq!(key("[Join](../join.md)  now", "work"), key("[Join](./join.md) now", ""));
        assert_ne!(key("[A](../a.md)", "x"), key("[A](../a.md)", "x/y"));
    }
}
