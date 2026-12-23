use super::*;
use crate::page::card::{SectionAccent, TermCardFacts};
use crate::page::site_page::PageFacts;

struct Host;

impl CardHost<PageFacts> for Host {
    fn resolve_url(&self, path: &str) -> String {
        format!("/{}", path.trim_start_matches('/'))
    }
    fn typesetting(&self) -> Option<&str> {
        None
    }
    fn now(&self) -> &str {
        "2026-11-01T15:00"
    }
    fn term_card(&self, _: &PageFacts) -> Option<TermCardFacts> { None }
    fn place_names(&self, _: &PageFacts) -> Option<String> { None }
    fn credits(&self, _: &PageFacts) -> Option<String> { None }
    fn section(&self, _: &PageFacts) -> Option<SectionAccent> { None }
}

fn card(url_path: &str, date: Option<&str>) -> ChildItemProps {
    ChildItemProps {
        title: url_path.into(),
        url: Some(format!("/{url_path}")),
        url_path: url_path.into(),
        date_raw: date.map(str::to_string),
        date_display: date.map(str::to_string),
        ..ChildItemProps::default()
    }
}

fn folder(url_path: &str) -> ChildItemProps {
    ChildItemProps { subfolder: true, child_count: Some(1), ..card(url_path, None) }
}

fn ask<'a>(style: &'a str, group: &'a str, upcoming: &'a HashSet<&'a str>, placement: &'a crate::media::Placement) -> RowsAsk<'a> {
    RowsAsk { style, group, pre_ordered: false, sort: None, upcoming, is_embed: false, placement, lazy_cards: false, no_dates: false, folder: None }
}

fn order(arranged: &Arranged<'_>) -> Vec<String> {
    arranged.flat().iter().map(|c| c.url_path.clone()).collect()
}

#[test]
fn folders_lead_and_pages_list_newest_first() {
    let items = vec![card("a.html", Some("2025-01-01")), folder("f/index.html"), card("b.html", Some("2026-01-01"))];
    let (none, place) = (HashSet::new(), Default::default());
    assert_eq!(order(&arrange(&items, &ask("list", "none", &none, &place))), ["f/index.html", "b.html", "a.html"]);
}

#[test]
fn an_upcoming_listing_keeps_cores_order_and_draws_its_two_sections() {
    // Core sends soonest first; a newest-first re-sort would swap the two events.
    let items = vec![card("soon.html", Some("2026-11-20")), card("later.html", Some("2026-12-20")), card("past.html", Some("2026-01-01"))];
    let upcoming: HashSet<&str> = ["later.html", "soon.html"].into();
    let place = Default::default();
    let ask = RowsAsk { pre_ordered: true, ..ask("list", "upcoming", &upcoming, &place) };
    assert_eq!(order(&arrange(&items, &ask)), ["soon.html", "later.html", "past.html"]);
    let html = rows_html(&items, &ask, &(), Language::En, None);
    let (soon, earlier) = (html.find("data-group=\"upcoming\"").unwrap(), html.find("data-group=\"earlier\"").unwrap());
    assert!(soon < html.find("soon.html").unwrap() && html.find("later.html").unwrap() < earlier && earlier < html.find("past.html").unwrap(), "{html}");
}

#[test]
fn year_sections_keep_an_order_that_is_not_by_date_and_put_undated_last() {
    let items = vec![card("x.html", None), card("old.html", Some("2024-05-01")), card("new.html", Some("2026-05-01")), card("old2.html", Some("2024-01-01"))];
    let (none, place) = (HashSet::new(), Default::default());
    let html = rows_html(&items, &RowsAsk { pre_ordered: true, ..ask("list", "year", &none, &place) }, &(), Language::En, None);
    let at = |s: &str| html.find(s).unwrap_or_else(|| panic!("{s} missing from {html}"));
    assert!(at("2024") < at("old.html") && at("old.html") < at("old2.html") && at("old2.html") < at("2026") && at("2026") < at("new.html") && at("new.html") < at("x.html"), "{html}");
}

#[test]
fn a_summary_divides_folders_from_pages_and_a_lead_marks_its_container() {
    let items = vec![folder("f/index.html"), card("a.html", Some("2026-01-01"))];
    let (none, place) = (HashSet::new(), Default::default());
    let html = rows_html(&items, &ask("lead", "none", &none, &place), &(), Language::En, None);
    assert!(html.contains("moss-child-section-divider") && html.contains("data-lead") && html.contains("data-layout=\"list\""), "{html}");
    let list = rows_html(&items, &ask("list", "none", &none, &place), &(), Language::En, None);
    assert!(!list.contains("moss-child-section-divider") && list.contains("data-layout=\"minimal\""), "{list}");
}


#[test]
fn scoped_listing_at_half_ordered_hides_dates_in_every_card_style() {
    let docs = [
        PageFacts { url_path: "course/one/index.html".into(), date: Some("2023-01-01".into()), order: Some(1), ..Default::default() },
        PageFacts { url_path: "course/two/index.html".into(), date: Some("2024-01-01".into()), ..Default::default() },
    ];
    let refs: Vec<_> = docs.iter().collect();
    let sort = crate::sort::resolve_listing_sort("course", None, &refs);
    let items = [
        ChildItemProps { order: Some(1), ..card(&docs[0].url_path, Some("2023-01-01")) },
        ChildItemProps { kicker: Some("Notes".into()), ..card(&docs[1].url_path, Some("2024-01-01")) },
    ];
    let (none, place) = (HashSet::new(), Default::default());
    for style in ["list", "summary", "lead", "grid", "poster"] {
        let ask = RowsAsk { sort: Some(&sort), folder: Some("/course/"), ..ask(style, "none", &none, &place) };
        let html = rows_html(&items, &ask, &(), Language::En, None);
        assert!(html.find("/course/one/").unwrap() < html.find("/course/two/").unwrap(), "{style}: {html}");
        assert!(!html.contains("2023") && !html.contains("2024") && !html.contains("<h2>"), "{style}: {html}");
    }
}

#[test]
fn scoped_listing_card_resort_preserves_pins_and_scoped_date_ties_before_years() {
    let docs = [
        PageFacts { url_path: "pinned.html".into(), date: Some("2000-01-01".into()), order: Some(1), ..Default::default() },
        PageFacts { url_path: "alpha.html".into(), date: Some("2024-05-01".into()), ..Default::default() },
        PageFacts { url_path: "nested/zeta.html".into(), date: Some("2025-05-01".into()), order: Some(-1), ..Default::default() },
    ];
    let refs: Vec<_> = docs.iter().collect();
    let sort = crate::sort::resolve_listing_sort("", None, &refs);
    let items = [
        // Card date sources can differ from page facts. The foreign order must
        // not break the tie, even after the card date re-sort.
        ChildItemProps { order: Some(-1), ..card("nested/zeta.html", Some("2025-05-01")) },
        card("alpha.html", Some("2025-05-01")),
        ChildItemProps { order: Some(1), ..card("pinned.html", Some("2000-01-01")) },
    ];
    let (none, place) = (HashSet::new(), Default::default());
    for style in ["list", "summary", "lead", "grid", "poster"] {
        let ask = RowsAsk { sort: Some(&sort), folder: Some("/"), ..ask(style, "year", &none, &place) };
        assert_eq!(order(&arrange(&items, &ask)), ["pinned.html", "alpha.html", "nested/zeta.html"], "{style}");
        let html = rows_html(&items, &ask, &(), Language::En, None);
        let at = |s: &str| html.find(s).unwrap_or_else(|| panic!("{s} missing: {html}"));
        assert!(at("pinned.html") < at("alpha.html") && at("alpha.html") < at("nested/zeta.html"), "{style}: {html}");
        if matches!(style, "list" | "summary" | "lead") {
            assert!(at("pinned.html") < at("<h2>2025</h2>") && at("<h2>2025</h2>") < at("alpha.html"), "{style}: {html}");
            assert!(!html.contains("<h2>2000</h2>"), "{style}: {html}");
        }
    }
}

#[test]
fn mixed_folder_and_article_pins_share_one_prefix_and_threshold() {
    let docs = [
        PageFacts { url_path: "course/section/index.html".into(), is_folder_index: true, order: Some(2), ..Default::default() },
        PageFacts { url_path: "course/reading/index.html".into(), is_folder_index: true, ..Default::default() },
        PageFacts { url_path: "course/lesson/index.html".into(), date: Some("2023-01-01".into()), order: Some(1), ..Default::default() },
        PageFacts { url_path: "course/appendix/index.html".into(), date: Some("2024-01-01".into()), ..Default::default() },
        PageFacts { url_path: "course/resources/index.html".into(), is_folder_index: true, ..Default::default() },
    ];
    let items = [
        ChildItemProps { order: Some(2), ..folder(&docs[0].url_path) },
        folder(&docs[1].url_path),
        ChildItemProps { order: Some(1), ..card(&docs[2].url_path, Some("2023-01-01")) },
        card(&docs[3].url_path, Some("2024-01-01")),
        folder(&docs[4].url_path),
    ];
    let (none, place) = (HashSet::new(), Default::default());
    for (n, sequence) in [(5, false), (4, true)] {
        let refs: Vec<_> = docs[..n].iter().collect();
        let sort = crate::sort::resolve_listing_sort("course", None, &refs);
        assert_eq!(sort.is_sequence(), sequence, "two of {n} listed entries are pinned");
        for style in ["list", "summary", "lead", "grid", "poster"] {
            let ask = RowsAsk { sort: Some(&sort), folder: Some("/course/"), ..ask(style, if sequence { "none" } else { "year" }, &none, &place) };
            let html = rows_html(&items[..n], &ask, &(), Language::En, None);
            let position = |name: &str| html.find(name).unwrap_or_else(|| panic!("{name} missing: {html}"));
            assert!(position("/course/lesson/") < position("/course/section/")
                && position("/course/section/") < position("/course/reading/"), "{style}: mixed pins must lead in numeric order");
            if sequence {
                assert!(!html.contains("2023") && !html.contains("2024") && !html.contains("<h2>"), "{style}: sequence dates leaked");
            } else if matches!(style, "list" | "summary" | "lead") {
                assert!(position("/course/section/") < position("<h2>2024</h2>"), "{style}: pins belong outside the years");
            }
        }
    }
}

#[test]
fn property_group_names_and_values_respect_identity_and_privacy() {
    assert_eq!(group_property("year"), None);
    assert_eq!(group_property("property:year"), Some("year"));
    assert_eq!(group_property("階段"), Some("階段"));
    for field in ["draft", "members", "uid", "private-notes"] {
        assert!(group_values(field, None, &[], Language::En, None, || panic!("read {field}")).is_empty());
    }
    let stage = crate::fields::TypedValue::Choice { value: "done".into(), label: "Complete".into() };
    assert_eq!(group_values("stage", Some(&stage), &[], Language::En, None, || None), vec![("done".into(), "Complete".into())]);
}

#[test]
fn grouping_keeps_distinct_choice_keys_even_when_they_differ_only_in_case() {
    let mut items = [card("one.html", None), card("two.html", None)];
    items[0].groups.push(("US".into(), "United States".into()));
    items[1].groups.push(("us".into(), "Ourselves".into()));
    let html = rows_html(&items, &ask("summary", "stage", &HashSet::new(), &Default::default()), &(), Language::En, None);
    assert!(html.contains("<h2>United States</h2>") && html.contains("<h2>Ourselves</h2>"), "{html}");
}

#[test]
fn preview_groups_by_the_folders_own_name_list() {
    use crate::page::{site_page::site_pages, SiteBundle};
    let texts = std::collections::HashMap::<String, String>::from([
        ("notes/index.md".into(), "---\ntitle: Notes\nchildren_group: topics\n---\n\nNotes.".into()),
        ("notes/a.md".into(), "---\ntitle: Test entry\ntopics: [Paint, Glass]\n---\n\nAn entry.".into()),
    ]);
    let bundle = SiteBundle {
        files: texts.keys().cloned().collect(), lang: "en".into(),
        terms: vec![crate::terms::kinds::TermKind::builtin("topics", "topics", "en")],
        ..Default::default()
    };
    let pages = site_pages(&texts, &bundle, "notes");
    let html = pages.own_listing("notes/index.md", &texts, &bundle.inputs(), None).unwrap();
    assert!(html.contains("<h2>Paint</h2>") && html.contains("<h2>Glass</h2>"), "{html}");
}
