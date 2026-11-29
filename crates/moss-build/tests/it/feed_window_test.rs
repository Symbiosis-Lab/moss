//! A feed lists the newest articles only, so editing an older one republishes
//! no feed: each whole feed is otherwise re-sent on every edit.

use crate::site::Site;

const FEEDS: [&str; 3] = ["rss.xml", "feed.xml", "feed.json"];

fn article(day: u32, body: &str) -> String {
    format!("---\ntitle: Day {day}\ndate: 2026-01-{day:02}\n---\n\n{body}\n")
}

fn site_of(articles: u32) -> Site {
    let mut files = vec![("index.md".to_string(), "# Home\n".to_string())];
    files.extend((1..=articles).map(|day| (format!("day-{day:02}.md"), article(day, "The boats came in."))));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, b)| (p.as_str(), b.as_str())).collect();
    Site::with_config("url = \"https://example.org\"\n", &files)
}

#[test]
fn a_feed_lists_the_newest_twenty_articles() {
    let site = site_of(21);
    let rss = site.html("rss.xml");
    assert_eq!(rss.matches("<item>").count(), 20, "{rss}");
    assert!(rss.contains("<title>Day 21</title>") && rss.contains("<title>Day 2</title>"), "{rss}");
    assert!(!rss.contains("<title>Day 1</title>"), "{rss}");
    assert_eq!(site.html("feed.json").matches("\"date_published\"").count(), 20);
}

#[test]
fn a_one_page_edit_to_an_older_article_leaves_the_feeds_unchanged() {
    let site = site_of(21);
    let before: Vec<String> = FEEDS.iter().map(|f| site.html(f)).collect();
    site.write("day-01.md", &article(1, "The boats came in late."));
    site.rebuild();
    assert!(site.html("day-01/index.html").contains("came in late"));
    for (feed, old) in FEEDS.iter().zip(&before) {
        assert_eq!(&site.html(feed), old, "{feed} changed for an article it does not list");
    }
}
