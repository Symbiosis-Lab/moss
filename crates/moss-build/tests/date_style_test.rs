//! `[site] date_style = "written-day"` keeps a full date's day on cards and
//! listing rows; a month or year date, `datetime` attributes and the feed
//! stay exactly as under `written`.

#[path = "it/site.rs"]
mod site;

use site::{LoggedSite, Site};

const PAGES: [(&str, &str); 5] = [
    ("index.md", "---\ntitle: Harbour\n---\n\n![[posts/|group:none]]\n\n![[posts/|group:year]]\n\n![[posts/|style:grid]]\n"),
    ("posts/full.md", "---\ntitle: Full\ndate: 2026-12-03\n---\n\nText.\n"),
    ("posts/month.md", "---\ntitle: Month\ndate: 2026-11\n---\n\nText.\n"),
    ("posts/year.md", "---\ntitle: Year\ndate: 2025\n---\n\nText.\n"),
    // A folder with no page of its own: moss writes its listing.
    ("voices/one.md", "---\ntitle: Voice\ndate: 2026-12-03\n---\n\nText.\n"),
];

const WRITTEN_DAY: &str = "date_style = \"written-day\"\n";
const URL: &str = "url = \"https://example.test\"\n";

fn times(html: &str) -> Vec<&str> {
    html.match_indices("<time ").map(|(at, _)| &html[at..at + html[at..].find("</time>").unwrap() + 7]).collect()
}

fn datetimes(html: &str) -> Vec<&str> {
    times(html).into_iter().map(|t| &t[..t.find('>').unwrap()]).collect()
}

#[test]
fn a_full_date_keeps_its_day_on_every_listing() {
    let site = Site::with_config(WRITTEN_DAY, &PAGES);
    let home = site.html("index.html");
    let full = r#"<time datetime="2026-12-03">Dec 3, 2026</time>"#;
    // The plain list, the year-grouped list and the grid each show it, and
    // no card shows the day's month alone.
    assert!(times(&home).iter().filter(|t| **t == full).count() >= 3, "{:?}", times(&home));
    assert!(!home.contains(r#"<time datetime="2026-12-03">Dec 2026</time>"#), "{:?}", times(&home));
    assert!(times(&site.html("voices/index.html")).contains(&full), "the listing moss writes for a folder");
}

#[test]
fn a_month_or_year_date_keeps_its_own_precision() {
    let site = Site::with_config(WRITTEN_DAY, &PAGES);
    let home = site.html("index.html");
    assert!(times(&home).contains(&r#"<time datetime="2026-11">Nov 2026</time>"#), "{:?}", times(&home));
    assert!(times(&home).contains(&r#"<time datetime="2025">2025</time>"#), "{:?}", times(&home));
}

#[test]
fn written_is_the_default_and_drops_the_day() {
    let site = Site::new(&PAGES);
    let home = site.html("index.html");
    assert!(times(&home).contains(&r#"<time datetime="2026-12-03">Dec 2026</time>"#), "{:?}", times(&home));
    assert!(!home.contains("Dec 3, 2026"));
}

#[test]
fn datetime_attributes_and_the_feed_do_not_change() {
    // A feed needs the site's address.
    let written = Site::with_config(URL, &PAGES);
    let day = Site::with_config(&format!("{URL}{WRITTEN_DAY}"), &PAGES);
    for page in ["index.html", "voices/index.html", "posts/full/index.html"] {
        assert_eq!(datetimes(&written.html(page)), datetimes(&day.html(page)), "{page}");
    }
    let feed = |s: &Site| s.html("rss.xml");
    assert_eq!(feed(&written), feed(&day));
}

#[test]
fn an_unknown_value_warns_and_builds_as_written() {
    let site = LoggedSite::with_config("date_style = \"iso\"\n", &PAGES);
    assert!(site.problems.iter().any(|p| p.contains("date_style") && p.contains("'iso'")), "{:?}", site.problems);
    assert!(times(&site.html("index.html")).contains(&r#"<time datetime="2026-12-03">Dec 2026</time>"#));
}
