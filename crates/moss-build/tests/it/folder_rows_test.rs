//! A folder holding its own `index.html` is a row in its parent's listing.

use crate::site::{LoggedSite, Site};

fn page(title: &str, extra_head: &str) -> String {
    format!("<!doctype html><html><head>{extra_head}<title>{title}</title><meta name=\"description\" content=\"About {title}\"></head><body>{title}</body></html>")
}

fn listing(site: &Site, rel: &str) -> String {
    let html = scraper::Html::parse_document(&site.html(rel));
    let main = scraper::Selector::parse("main").unwrap();
    html.select(&main).next().map(|m| m.html()).unwrap_or_default()
}

/// The card titles of a listing, in order. A row's description repeats the
/// page's title, so a title is never looked for in the whole listing.
fn titles(site: &Site, rel: &str) -> Vec<String> {
    let html = scraper::Html::parse_document(&site.html(rel));
    let title = scraper::Selector::parse("main .moss-card-title").unwrap();
    html.select(&title).map(|t| t.text().collect::<String>()).collect()
}

const REPORTS: &str = "---\ntitle: Reports\nsort: date\n---\n";

#[test]
fn each_folder_page_is_a_row_newest_first_with_its_head() {
    let spring = page("Spring survey", "");
    let summer = page("Summer survey", "");
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &spring),
        ("reports/2026-06-14/index.html", &summer),
    ]);
    let list = listing(&site, "reports/index.html");
    assert_eq!(titles(&site, "reports/index.html"), ["Summer survey", "Spring survey"], "newest first, titled from the head");
    assert!(list.contains("About Summer survey"), "description from the head: {list}");
    assert!(list.contains("/reports/2026-06-14/"), "the row links to the folder: {list}");
    assert_eq!(site.html("reports/2026-06-14/index.html"), summer, "the page is still copied as written");
}

#[test]
fn listed_false_in_the_index_md_beside_it_leaves_it_out() {
    let spring = page("Spring survey", "");
    let summer = page("Summer survey", "");
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &spring),
        ("reports/2026-03-02/index.md", "---\nlisted: false\n---\n"),
        ("reports/2026-06-14/index.html", &summer),
        ("reports/2026-06-14/index.md", "---\ntitle: Summer, revised\n---\n"),
    ]);
    let list = listing(&site, "reports/index.html");
    assert!(!list.contains("Spring survey"), "{list}");
    assert!(list.contains("Summer, revised"), "the settings title wins over the head: {list}");
    assert!(!site.output("reports/2026-03-02/index/index.html").exists(), "settings publish no page of their own");
}

#[test]
fn a_noindex_page_is_listed_only_inside_a_hidden_folder() {
    let hidden = page("Draft review", "<meta name=\"robots\" content=\"noindex, nofollow\">");
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &hidden),
        ("review/index.md", "---\ntitle: Review\nsearch_engines: false\nsort: date\n---\n"),
        ("review/2026-03-02/index.html", &hidden),
    ]);
    assert!(!listing(&site, "reports/index.html").contains("Draft review"), "an open folder never lists a noindex page");
    assert!(listing(&site, "review/index.html").contains("Draft review"), "a hidden folder lists its own");
    assert!(!std::fs::read_to_string(site.output("sitemap.xml")).unwrap_or_default().contains("2026-03-02"));
}

#[test]
fn a_folder_shown_in_an_iframe_is_part_of_that_page() {
    let app = page("Heat map app", "");
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("resources/index.md", "---\ntitle: Resources\n---\n"),
        ("resources/heat.md", "---\ntitle: Heat\n---\n\n![[heat-app/]]\n"),
        ("resources/heat-app/index.html", &app),
        ("resources/zz-other.md", "---\ntitle: Other\n---\n\n<iframe src=\"./co2-app/\" width=\"100%\" height=\"400\"></iframe>\n"),
        ("resources/co2-app/index.html", &page("CO2 app", "")),
        ("resources/unlisted.md", "---\ntitle: Unlisted\nlisted: false\n---\n\n![[map-app/]]\n"),
        ("resources/map-app/index.html", &page("Map app", "")),
    ]);
    let list = listing(&site, "resources/index.html");
    assert_eq!(titles(&site, "resources/index.html"), ["Heat", "Other"]);
    assert!(!list.contains("Heat map app"), "an embedded app is no row: {list}");
    assert!(!list.contains("CO2 app"), "an iframed app is no row, even from a page sorted after the listing: {list}");
    assert!(site.html("resources/heat/index.html").contains("<iframe"), "the embed still frames the app");
    assert!(!list.contains("Map app"), "an app embedded in an unlisted page is no row either: {list}");
}

#[test]
fn a_folder_only_linked_from_another_page_still_gets_its_row() {
    let older = page("First round", "");
    let newer = "<!doctype html><html><head><title>Second round</title></head><body><a href=\"../2026-03-02/\">the first round</a></body></html>";
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/note.md", "---\ntitle: Note\n---\n\nSee [the first round](2026-03-02/).\n"),
        ("reports/2026-03-02/index.html", &older),
        ("reports/2026-06-14/index.html", newer),
    ]);
    let list = listing(&site, "reports/index.html");
    assert_eq!(titles(&site, "reports/index.html"), ["Second round", "First round", "Note"], "{list}");
}

#[test]
fn a_hand_written_row_for_a_folder_that_lists_itself_is_reported() {
    let built = LoggedSite::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &page("Spring survey", "")),
        ("reports/row-spring.md", "---\ntitle: Spring\nexternal_url: \"/reports/2026-03-02/\"\npartial: true\nlisted: true\n---\n"),
        ("reports/row-elsewhere.md", "---\ntitle: Elsewhere\nexternal_url: \"https://example.org/\"\npartial: true\nlisted: true\n---\n"),
    ]);
    let reported: Vec<_> = built.problems.iter().filter(|p| p.contains("row-")).collect();
    assert_eq!(reported.len(), 1, "{:?}", built.problems);
    assert!(reported[0].contains("reports/row-spring.md"), "{reported:?}");
}

#[test]
fn a_folder_inside_another_hand_written_one_is_no_row() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &page("Spring survey", "")),
        ("reports/2026-03-02/screens/book/index.html", &page("Booking screen", "")),
    ]);
    for rel in ["index.html", "reports/index.html"] {
        assert!(!listing(&site, rel).contains("Booking screen"), "{rel}");
    }
    assert!(listing(&site, "reports/index.html").contains("Spring survey"));
}

#[test]
fn settings_publish_nothing_even_when_their_folder_has_no_row() {
    let settings = "---\ntitle: Settings\n---\n\nSome text.\n";
    let built = LoggedSite::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/heat.md", "---\ntitle: Heat\n---\n\n![[heat-app/]]\n"),
        ("reports/heat-app/index.html", &page("Heat app", "")),
        ("reports/heat-app/index.md", settings),
        ("reports/2026-03-02/index.html", &page("Spring survey", "")),
        ("reports/2026-03-02/index.md", settings),
        ("reports/2026-03-02/book/index.html", &page("Booking screen", "")),
        ("reports/2026-03-02/book/index.md", settings),
    ]);
    for dir in ["heat-app", "2026-03-02", "2026-03-02/book"] {
        assert!(!built.site.output(&format!("reports/{dir}/index/index.html")).exists(), "{dir}");
        let source = format!("reports/{dir}/index.md");
        assert_eq!(built.problems.iter().filter(|p| p.contains(&source) && p.contains("never published")).count(), 1, "{:?}", built.problems);
    }
    assert!(built.site.html("reports/heat/index.html").contains("<iframe"), "the embed still frames the app");
    assert_eq!(titles(&built.site, "reports/index.html"), ["Settings", "Heat"]);
}

#[test]
fn a_readme_beside_a_hand_written_page_is_not_its_settings() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &page("Spring survey", "")),
        ("reports/2026-03-02/README.md", "---\ntitle: How to build this\n---\n"),
        ("reports/2026-03-02/index.md", "---\ntitle: Spring, revised\n---\n"),
    ]);
    assert!(titles(&site, "reports/index.html").contains(&"Spring, revised".to_string()));
    assert!(!site.output("reports/2026-03-02/index/index.html").exists());
    assert!(site.output("reports/2026-03-02/readme/index.html").exists(), "{:?}", site.served());
}

#[test]
fn search_engines_true_in_the_settings_wins_over_a_noindex_head() {
    let hidden = page("Draft review", "<meta name=\"robots\" content=\"noindex\">");
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &hidden),
        ("reports/2026-03-02/index.md", "---\nsearch_engines: true\n---\n"),
    ]);
    assert_eq!(titles(&site, "reports/index.html"), ["Draft review"]);
}

#[test]
fn a_row_is_in_no_feed_search_or_llms_txt() {
    let site = Site::with_config("url = \"https://example.com\"\n", &[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/essay.md", "---\ntitle: Essay\ndate: 2026-03-01\n---\n\nText of the essay.\n"),
        ("reports/2026-03-02/index.html", &page("Spring survey", "")),
        ("reports/2026-03-02/index.md", "---\ntitle: Spring, revised\n---\n"),
        ("reports/2026-06-14/index.html", &page("Summer survey", "")),
    ]);
    for rel in ["rss.xml", "llms.txt"] {
        let text = std::fs::read_to_string(site.output(rel)).unwrap();
        assert!(text.contains("Essay"), "{rel}: {text}");
        assert!(!text.contains("Spring, revised") && !text.contains("Summer survey"), "{rel}: {text}");
    }
    // Site search reads the staged pages: a row adds none to the page itself.
    let pages: Vec<_> = site.served().into_iter().filter(|p| p.starts_with("reports/2026") && p.ends_with(".html")).collect();
    assert_eq!(pages, ["reports/2026-03-02/index.html", "reports/2026-06-14/index.html"]);
}

#[test]
fn a_row_never_publishes_a_listing_page_for_a_folder_of_files() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("lab/apps/clock/index.html", &page("Clock", "")),
    ]);
    for rel in ["lab/index.html", "lab/apps/index.html"] {
        assert!(!site.output(rel).exists(), "{rel}");
    }
    site.write("lab/apps/index.md", "---\ntitle: Apps\n---\n");
    site.rebuild();
    assert_eq!(titles(&site, "lab/apps/index.html"), ["Clock"]);
}

#[test]
fn a_row_in_a_language_tree_is_in_that_trees_listing() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("fr/index.md", "---\ntitle: Exemple\n---\n"),
        ("fr/reports/index.md", REPORTS),
        ("fr/reports/2026-03-02/index.html", &page("Printemps", "")),
    ]);
    assert_eq!(titles(&site, "fr/reports/index.html"), ["Printemps"]);
    assert!(!listing(&site, "index.html").contains("Printemps"));
}

#[test]
fn editing_a_pages_title_updates_the_listing() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &page("Spring survey", "")),
    ]);
    site.write("reports/2026-03-02/index.html", &page("Spring, second edition", ""));
    let changed = site.root.join("reports/2026-03-02/index.html");
    crate::site::build_sync(&site.root.to_string_lossy(), moss_build::build::BuildTrigger::ContentOnly(vec![changed])).unwrap();
    assert_eq!(titles(&site, "reports/index.html"), ["Spring, second edition"]);
}

#[test]
fn a_folder_framed_in_a_hero_is_part_of_that_page() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/top.md", "---\ntitle: Top\n---\n\n:::hero\n# Top\n\n<iframe src=\"./clock/\" width=\"100%\" height=\"400\"></iframe>\n:::\n"),
        ("reports/clock/index.html", &page("Clock", "")),
    ]);
    assert!(site.html("reports/top/index.html").contains("<iframe"));
    assert_eq!(titles(&site, "reports/index.html"), ["Top"]);
}

#[test]
fn a_frame_in_the_hero_of_settings_hides_no_folder() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("reports/index.md", REPORTS),
        ("reports/2026-03-02/index.html", &page("Spring survey", "")),
        ("reports/2026-03-02/index.md", "---\ntitle: Spring, revised\n---\n\n:::hero\n# Top\n\n<iframe src=\"/reports/2026-06-14/\"></iframe>\n:::\n"),
        ("reports/2026-06-14/index.html", &page("Summer survey", "")),
    ]);
    assert_eq!(titles(&site, "reports/index.html"), ["Summer survey", "Spring, revised"]);
}

#[test]
fn a_row_reads_in_the_language_of_the_folder_that_lists_it() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("texte/index.md", "---\ntitle: Texte\nlang: de\nsort: date\n---\n"),
        ("texte/2026-03-02/index.html", &page("Frühling", "")),
        ("texte/2026-06-14/index.html", &page("Summer", "")),
        ("texte/2026-06-14/index.md", "---\ntitle: Summer, revised\n---\n"),
        ("texte/2026-09-01/index.html", &page("Autumn", "")),
        ("texte/2026-09-01/index.md", "---\nlang: en\n---\n"),
    ]);
    assert_eq!(titles(&site, "texte/index.html"), ["AutumnEnglisch", "Summer, revised", "Frühling"], "only the row that says its own language is marked");
}

#[test]
fn a_frame_in_an_included_note_is_read_from_that_note() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Example\n---\n"),
        ("notes/story.md", "---\ntitle: Story\n---\n\n![[app/]]\n"),
        ("notes/app/index.html", &page("Framed app", "")),
        ("reports/index.md", REPORTS),
        ("reports/host.md", "---\ntitle: Host\n---\n\n![[story]]\n"),
        ("reports/app/index.html", &page("Own app", "")),
    ]);
    assert!(titles(&site, "reports/index.html").contains(&"Own app".to_string()));
}
