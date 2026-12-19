//! `dates:none` on a folder listing: the cards keep their date order but show
//! no date, in every style.

use crate::site::Site;

fn reading_site(options: &str) -> Site {
    Site::new(&[
        ("index.md", "---\ntitle: Home\nchildren: false\n---\n"),
        ("reading/index.md", &format!("---\ntitle: Reading\nchildren: false\n---\n\n![[./|{options}]]\n")),
        ("reading/older.md", "---\ntitle: Older Essay\ndate: 2021-03-04\ndescription: The first one.\n---\n\nText.\n"),
        ("reading/newer.md", "---\ntitle: Newer Essay\ndate: 2024-05-06\ndescription: The second one.\n---\n\nText.\n"),
        ("reading/kicked.md", "---\ntitle: Kicked Essay\ndate: 2023-01-02\npublisher: Quarterly\n---\n\nText.\n"),
    ])
}

fn texts(html: &str, css: &str) -> Vec<String> {
    let doc = scraper::Html::parse_document(html);
    doc.select(&scraper::Selector::parse(css).unwrap()).map(|e| e.text().collect::<String>().trim().to_string()).collect()
}

fn assert_no_dates(html: &str) {
    for year in ["2021", "2023", "2024"] {
        let cards = texts(html, ".moss-cards").join(" ");
        assert!(!cards.contains(year), "no card shows {year}: {cards}");
    }
}

#[test]
fn a_summary_list_keeps_date_order_and_shows_no_date() {
    let shown = reading_site("style:summary,sort:date,more:none");
    let html = shown.html("reading/index.html");
    assert!(texts(&html, ".moss-cards").join(" ").contains("2024"), "without the option the date shows");

    let site = reading_site("style:summary,sort:date,more:none,dates:none");
    let html = site.html("reading/index.html");
    assert_eq!(texts(&html, ".moss-card-title"), ["Newer Essay", "Kicked Essay", "Older Essay"], "newest first");
    assert_no_dates(&html);
    assert_eq!(texts(&html, ".moss-card-kicker"), ["Quarterly"], "the kicker stays, without its year");
    assert!(!html.contains("ignores unknown"), "dates is a known option");
}

#[test]
fn lead_grid_and_list_styles_show_no_date_either() {
    for style in ["lead", "grid", "list"] {
        let site = reading_site(&format!("style:{style},sort:date,dates:none"));
        let html = site.html("reading/index.html");
        let titles = texts(&html, ".moss-card-title, .moss-prefix-link-title");
        assert_eq!(titles, ["Newer Essay", "Kicked Essay", "Older Essay"], "{style}: newest first");
        assert_no_dates(&html);
    }
}

#[test]
fn year_headings_stay_when_group_asks_for_them() {
    let site = reading_site("style:list,sort:date,group:year,dates:none");
    let html = site.html("reading/index.html");
    assert_eq!(texts(&html, ".moss-cards h2"), ["2024", "2023", "2021"]);
    assert_rows_show_no_month(&html);
}

#[test]
fn year_sections_in_title_order_show_no_month() {
    let site = reading_site("style:list,sort:title,group:year,dates:none");
    assert_rows_show_no_month(&site.html("reading/index.html"));
}

fn assert_rows_show_no_month(html: &str) {
    let rows = texts(html, ".moss-card").join(" ");
    for month in ["May", "Jan", "Mar"] {
        assert!(!rows.contains(month), "no row shows {month}: {rows}");
    }
    let doc = scraper::Html::parse_document(html);
    assert_eq!(doc.select(&scraper::Selector::parse(".moss-card time").unwrap()).count(), 0, "no row carries a <time>");
}

#[test]
fn oldest_first_still_orders_by_date() {
    let site = reading_site("style:summary,sort:date-asc,dates:none");
    let html = site.html("reading/index.html");
    assert_eq!(texts(&html, ".moss-card-title"), ["Older Essay", "Kicked Essay", "Newer Essay"]);
    assert_no_dates(&html);
}
