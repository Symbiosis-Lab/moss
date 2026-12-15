use std::collections::HashMap;

use super::*;
use crate::page::site_page::{site_pages, PageFacts};
use crate::page::SiteBundle;

fn pages(texts: &[(&str, &str)]) -> Vec<PageFacts> {
    let texts: HashMap<String, String> = texts.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
    let mut files: Vec<String> = texts.keys().cloned().collect();
    files.sort();
    site_pages(&texts, &SiteBundle { files, lang: "en".into(), ..Default::default() }, "site").pages
}

fn page<'a>(pages: &'a [PageFacts], url: &str) -> &'a PageFacts {
    pages.iter().find(|p| p.url_path == url).unwrap_or_else(|| panic!("no page at {url}"))
}

fn trail(segments: &[BreadcrumbSegment]) -> Vec<(&str, &str)> {
    segments.iter().map(|s| (s.title.as_str(), s.url.as_str())).collect()
}

#[test]
fn a_site_without_nav_items_shows_the_trail_through_each_folder() {
    let site = pages(&[
        ("index.md", "# Home\n"),
        ("guide/index.md", "---\ntitle: The Guide\n---\n"),
        ("guide/part-two/deep.md", "---\ntitle: Deep\n---\n"),
    ]);
    let deep = page(&site, "guide/part-two/deep/index.html");
    let segments = breadcrumb_segments(deep, &site, "Site", true, false).unwrap();
    assert_eq!(trail(&segments), [("Site", "/"), ("The Guide", "/guide/"), ("part two", "/guide/part-two/"), ("Deep", "")]);
    assert!(breadcrumb_segments(page(&site, "index.html"), &site, "Site", true, false).is_none(), "a home page has none");
}

#[test]
fn a_folders_nav_label_names_it_in_the_trail_and_above_a_title() {
    let files = |setting: &str| pages(&[
        ("index.md", &format!("---\nbreadcrumb: {setting}\n---\n# Home\n")),
        ("docs/index.md", "---\ntitle: Get started\nnav_label: Docs\n---\n"),
        ("docs/one.md", "---\ntitle: One\n---\n"),
    ]);
    let site = files("true");
    let segments = breadcrumb_segments(page(&site, "docs/one/index.html"), &site, "Site", true, false).unwrap();
    assert_eq!(trail(&segments), [("Site", "/"), ("Docs", "/docs/"), ("One", "")]);
    let site = files("label");
    let above = parent_label_segment(page(&site, "docs/one/index.html"), &site, home_breadcrumb_setting(&site)).unwrap();
    assert_eq!((above.title.as_str(), above.url.as_str()), ("Docs", "/docs/"));
}

/// The rule reads an address where the walk builds the trail, so it is held to the walk.
#[test]
fn the_rule_shows_a_trail_exactly_where_one_can_be_built() {
    let site = pages(&[
        ("index.md", "---\ntitle: Home\nbreadcrumb: true\n---\n"),
        ("about.md", "# About\n"),
        ("docs/index.md", "# Docs\n"),
        ("docs/one.md", "# One\n"),
        ("zh/index.md", "---\ntitle: 首頁\n---\n"),
        ("zh/about.md", "# 關於\n"),
        ("zh/docs/one.md", "# 一\n"),
    ]);
    assert!(page(&site, "zh/index.html").translates_home, "the site needs a language home");
    let rule = TrailRule::of(&site, true);
    for page in &site {
        assert_eq!(rule.shows(page, false), trail_tail(page, &site).is_some(), "{}", page.url_path);
    }
}

#[test]
fn a_top_level_page_is_a_nav_item_and_turns_the_trail_off() {
    let site = pages(&[
        ("index.md", "# Home\n"),
        ("about.md", "---\nnav_label: Who\n---\n# About us\n"),
        ("guide/index.md", "# Guide\n"),
        ("guide/one.md", "# One\n"),
    ]);
    assert!(has_nav_items(&site, "", true));
    assert!(breadcrumb_segments(page(&site, "guide/one/index.html"), &site, "Site", true, false).is_none());
    let bar = nav_bar_pages(&site, Language::En, "", true);
    let html: Vec<String> = nav_items(&bar, Some("about/index.html"), Language::En).into_iter().map(|i| i.html).collect();
    assert_eq!(html, [r#"<a href="/about/" class="active" aria-current="page" data-source-file="about.md" data-source-fm="nav">Who</a>"#]);
}

/// A home listed in the nav under its own label was marked current on every page.
#[test]
fn a_home_in_the_nav_is_never_the_section_a_page_is_in() {
    let site = pages(&[
        ("index.md", "---\nnav: true\nnav_label: Design work\n---\n# Studio\n"),
        ("about.md", "---\nnav: true\n---\n# About\n"),
        ("talks/index.md", "---\nnav: true\n---\n# Talks\n"),
        ("talks/devcon.md", "# Devcon\n"),
        ("de/index.md", "---\nnav: true\n---\n# Start\n"),
        ("de/about.md", "---\nnav: true\n---\n# Über\n"),
    ]);
    let links = |url: &str| -> Vec<String> {
        let here = page(&site, url);
        let bar = nav_bar_pages(&site, here.lang, &here.edition, true);
        nav_items(&bar, Some(url), here.lang).into_iter().map(|i| i.html).collect()
    };
    let current = |url: &str| -> Vec<String> { links(url).into_iter().filter(|h| h.contains("aria-current")).collect() };
    assert!(links("about/index.html").iter().any(|h| h.starts_with(r#"<a href="/""#) && h.ends_with(">Design work</a>")), "{:?}", links("about/index.html"));
    let about = current("about/index.html");
    assert!(about.len() == 1 && about[0].contains(r#"href="/about/""#), "{about:?}");
    let talk = current("talks/devcon/index.html");
    assert!(talk.len() == 1 && talk[0].contains(r#"href="/talks/" class="active" aria-current="true""#), "{talk:?}");
    assert!(links("de/about/index.html").iter().any(|h| h.contains(r#"href="/de/""#)), "{:?}", links("de/about/index.html"));
    let de = current("de/about/index.html");
    assert!(de.len() == 1 && de[0].contains(r#"href="/de/about/""#), "{de:?}");
}

#[test]
fn a_translated_home_folder_is_where_the_site_name_links() {
    let site = pages(&[
        ("index.md", "---\nbreadcrumb: true\n---\n# Home\n"),
        ("zh-hans/index.md", "# 首页\n"),
        ("zh-hans/guide/index.md", "---\ntitle: 指南\n---\n"),
        ("zh-hans/guide/one.md", "---\ntitle: 一\n---\n"),
    ]);
    assert!(page(&site, "zh-hans/index.html").translates_home);
    let one = page(&site, "zh-hans/guide/one/index.html");
    let segments = breadcrumb_segments(one, &site, "站", true, false).unwrap();
    assert_eq!(trail(&segments), [("站", "/zh-hans/"), ("指南", "/zh-hans/guide/"), ("一", "")]);
}

#[test]
fn a_trail_of_three_crumbs_folds_its_middle() {
    let segment = |title: &str, url: &str| BreadcrumbSegment { title: title.into(), url: url.into(), is_current: url.is_empty() };
    let markup = TrailMarkup { home_path: "/", logo_html: "", current: CurrentCrumb::Skipped, source_fm: false, lang: Language::En };
    let short = trail_html(&[segment("Site", "/"), segment("Guide", "/guide/"), segment("One", "")], &markup);
    assert!(!short.contains("moss-breadcrumb-more"), "{short}");
    let long = trail_html(&[segment("Site", "/"), segment("Guide", "/guide/"), segment("Part", "/guide/part/"), segment("One", "")], &markup);
    assert!(long.contains("moss-breadcrumb-more") && !long.contains("moss-breadcrumb-menu"), "{long}");
}

#[test]
fn the_row_ends_its_trail_with_the_current_page() {
    let segment = |title: &str, url: &str| BreadcrumbSegment { title: title.into(), url: url.into(), is_current: url.is_empty() };
    let segments = [segment("Site", "/"), segment("Guide", "/guide/"), segment("One", "")];
    let draw = |current| trail_html(&segments, &TrailMarkup { home_path: "/", logo_html: "", current, source_fm: false, lang: Language::En });
    assert!(!draw(CurrentCrumb::Skipped).contains("One"));
    assert!(draw(CurrentCrumb::Row).contains(r#"aria-current="page" data-trail-crumb data-row-word><span class="breadcrumb-label">One<"#));
    assert!(!draw(CurrentCrumb::Shown).contains("data-row-word"));
}

fn bar_labels(site: &[PageFacts]) -> Vec<String> {
    let bar = nav_bar_pages(site, Language::En, "", true);
    sort_root_nav_items(nav_items(&bar, None, Language::En), site, "").into_iter().map(|i| i.label.to_string()).collect()
}

#[test]
fn a_root_without_hand_order_puts_the_nav_in_its_inferred_order() {
    let site = pages(&[
        ("index.md", "# Home\n"),
        ("guide/index.md", "# Guide\n"),
        ("alpha.md", "---\ndate: 2024-01-01\n---\n# Alpha\n"),
        ("zeta.md", "---\ndate: 2025-06-01\n---\n# Zeta\n"),
    ]);
    assert_eq!(bar_labels(&site), ["zeta", "alpha"]);
}

#[test]
fn a_root_sort_list_orders_the_nav() {
    let site = pages(&[
        ("index.md", "---\nsort: [zeta, alpha]\n---\n# Home\n"),
        ("guide/index.md", "# Guide\n"),
        ("alpha.md", "---\ndate: 2025-06-01\n---\n# Alpha\n"),
        ("zeta.md", "---\ndate: 2024-01-01\n---\n# Zeta\n"),
    ]);
    assert_eq!(bar_labels(&site), ["zeta", "alpha"]);
}

/// Two weighted root pages make the root a sequence, but the header links
/// kept in a subfolder are menu entries, and their weights still count.
#[test]
fn header_links_in_a_subfolder_keep_their_weight_beside_a_sequenced_root() {
    let link = |title: &str, weight: u8, url: &str| format!("---\ntitle: {title}\npartial: true\nnav: true\nweight: {weight}\nexternal_url: \"{url}\"\n---\n");
    let (lessons, alumni, app, contact) = (link("Lessons", 2, "/services/#lessons"), link("Alumni", 3, "/#alumni"), link("App", 4, "/#app"), link("Contact", 5, "/contact/"));
    let site = pages(&[
        ("index.md", "---\ntitle: Harbor Watch\nchildren: false\n---\n# Home\n"),
        ("Services.md", "---\ntitle: Patrol and training\nnav_label: Services\nnav: true\nweight: 1\n---\nBody\n"),
        ("Contact.md", "---\ntitle: Talk to us\nnav_label: Book a call\nnav: true\nweight: 6\nexternal_url: \"mailto:team@example.com\"\n---\nBody\n"),
        ("footer.md", "---\nslot: footer-left\n---\nFooter\n"),
        ("404.md", "---\nnav: false\n---\nNot here\n"),
        ("Header links/Lessons.md", lessons.as_str()),
        ("Header links/Alumni.md", alumni.as_str()),
        ("Header links/App.md", app.as_str()),
        ("Header links/Contact page.md", contact.as_str()),
    ]);
    assert_eq!(bar_labels(&site), ["Services", "Lessons", "Alumni", "App", "Contact", "Book a call"]);
}

#[test]
fn a_header_folders_entries_follow_that_folders_sort() {
    let site = pages(&[
        ("index.md", "# Home\n"),
        ("guide/index.md", "---\nnav: true\nsort: date-asc\n---\n# Guide\n"),
        ("guide/b.md", "---\nnav: true\ndate: 2024-01-01\n---\n# Bee\n"),
        ("guide/a.md", "---\nnav: true\ndate: 2025-01-01\n---\n# Aye\n"),
    ]);
    let bar = nav_bar_pages(&site, Language::En, "", true);
    let html = nav_items(&bar, None, Language::En).remove(0).html;
    assert!(html.find("/guide/b/").unwrap() < html.find("/guide/a/").unwrap(), "{html}");
}

/// The root's bar with a term kind's entry per `(key, order)`, as the build adds them.
fn bar_labels_with_kinds(site: &[PageFacts], kinds: &[(&'static str, Option<i32>)]) -> Vec<String> {
    let bar = nav_bar_pages(site, Language::En, "", true);
    let mut items = nav_items(&bar, None, Language::En);
    items.extend(kinds.iter().filter(|(_, order)| order.is_some()).map(|&(key, order)| NavItem::term(key, key, order, String::new())));
    sort_root_nav_items(items, site, "").into_iter().map(|i| i.label.to_string()).collect()
}

const KINDS: [(&str, Option<i32>); 2] = [("sponsors", Some(2)), ("partners", Some(1))];

fn root_with(home: &str, more: &[(&'static str, &'static str)]) -> Vec<PageFacts> {
    let mut files = vec![("index.md", home), ("notes/first.md", "# First\n")];
    files.extend_from_slice(more);
    pages(&files)
}

#[test]
fn weighted_kinds_lead_pages_that_carry_no_order() {
    let site = root_with("# Home\n", &[("about.md", "# About\n")]);
    assert_eq!(bar_labels_with_kinds(&site, &KINDS), ["partners", "sponsors", "about"]);
}

#[test]
fn weighted_kinds_sit_among_pages_some_of_which_carry_an_order() {
    let site = root_with("# Home\n", &[("about.md", "---\norder: 3\n---\n# About\n"), ("team.md", "# Team\n")]);
    assert_eq!(bar_labels_with_kinds(&site, &KINDS), ["partners", "sponsors", "about", "team"]);
}

#[test]
fn weighted_kinds_sit_among_pages_that_all_carry_an_order() {
    let site = root_with("# Home\n", &[("about.md", "---\norder: 1\n---\n# About\n"), ("team.md", "---\norder: 4\n---\n# Team\n")]);
    assert_eq!(bar_labels_with_kinds(&site, &KINDS), ["about", "partners", "sponsors", "team"]);
}

#[test]
fn a_root_that_declares_an_axis_orders_the_kinds_by_it_not_by_their_order() {
    let site = root_with("---\nsort: title\n---\n# Home\n", &[("about.md", "# About\n"), ("zebra.md", "# Zebra\n")]);
    assert_eq!(bar_labels_with_kinds(&site, &[("mid", Some(1))]), ["about", "mid", "zebra"]);
}

#[test]
fn a_root_sort_list_comes_first_then_the_kinds_by_order() {
    let site = root_with("---\nsort: [zebra]\n---\n# Home\n", &[("about.md", "# About\n"), ("zebra.md", "# Zebra\n")]);
    assert_eq!(bar_labels_with_kinds(&site, &[("mid", Some(1))]), ["zebra", "mid", "about"]);
}

#[test]
fn a_root_without_a_home_page_orders_pages_and_kinds_by_their_orders() {
    let site = pages(&[("notes/first.md", "# First\n"), ("about.md", "# About\n"), ("zebra.md", "---\norder: 5\n---\n# Zebra\n")]);
    assert_eq!(bar_labels_with_kinds(&site, &[("mid", Some(1))]), ["mid", "zebra", "about"]);
}

#[test]
fn a_folder_entry_with_an_order_leads_pages_that_carry_none() {
    let site = pages(&[
        ("index.md", "# Home\n"),
        ("alpha.md", "# Alpha\n"),
        ("beta.md", "# Beta\n"),
        ("guide/index.md", "---\nnav: true\norder: 1\n---\n# Guide\n"),
    ]);
    assert_eq!(bar_labels(&site), ["guide", "alpha", "beta"]);
}

#[test]
fn each_language_edition_orders_its_bar_by_its_own_home() {
    let site = pages(&[
        ("index.md", "---\nsort: [zulu]\n---\n# Home\n"),
        ("alpha.md", "# Alpha\n"),
        ("zulu.md", "# Zulu\n"),
        ("de/index.md", "---\nsort: [zebra]\n---\n# Start\n"),
        ("de/apfel.md", "# Apfel\n"),
        ("de/zebra.md", "# Zebra\n"),
    ]);
    let labels = |home_url: &str| -> Vec<String> {
        let home = page(&site, home_url);
        let bar = nav_bar_pages(&site, home.lang, &home.edition, true);
        sort_root_nav_items(nav_items(&bar, None, home.lang), &site, &home.edition).into_iter().map(|i| i.label.to_string()).collect()
    };
    assert_eq!(labels("index.html"), ["zulu", "alpha"]);
    assert_eq!(labels("de/index.html"), ["zebra", "apfel"]);
}

/// `nav_cta: true` marks the entry's link, so a theme styles it without its address.
#[test]
fn a_nav_cta_page_marks_only_its_own_link() {
    let site = pages(&[
        ("index.md", "# Home\n"),
        ("About.md", "---\nnav: true\nweight: 1\n---\nBody\n"),
        ("Get involved.md", "---\nnav: true\nnav_cta: true\nweight: 2\n---\nBody\n"),
    ]);
    let bar = nav_bar_pages(&site, Language::En, "", true);
    let html: Vec<String> = nav_items(&bar, None, Language::En).into_iter().map(|i| i.html).collect();
    assert_eq!(html.iter().filter(|h| h.contains("data-nav-cta")).count(), 1, "{html:?}");
    assert!(html.iter().any(|h| h.contains("/get-involved/") && h.contains("data-nav-cta")), "{html:?}");
}
