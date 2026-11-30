//! Ordering a folder arranges its listing. Previous and next links between
//! its pages come only from `series:` on the folder's home page, and reach
//! into its subfolders only with `children_depth: all`.

use crate::site::Site;

/// Whether the middle page of a three-page folder links to its neighbours.
/// `index` is the folder home page's frontmatter after its title; `weighted`
/// gives each page a `weight:`.
fn has_series_nav(index: &str, weighted: bool) -> bool {
    let page = |title: &str, n: u8| {
        let weight = if weighted { format!("weight: {n}\n") } else { String::new() };
        format!("---\ntitle: {title}\n{weight}---\n\nBody.\n")
    };
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("course/index.md", &format!("---\ntitle: Course\n{index}---\n\nCourse.\n")),
        ("course/one.md", &page("One", 1)),
        ("course/two.md", &page("Two", 2)),
        ("course/three.md", &page("Three", 3)),
    ]);
    site.html("course/two/index.html").contains("moss-series-nav")
}

#[test]
fn a_typed_order_draws_no_previous_and_next() {
    assert!(!has_series_nav("sort: [one, two, three]\n", false));
}

#[test]
fn a_weight_order_draws_no_previous_and_next() {
    assert!(!has_series_nav("", true));
    assert!(!has_series_nav("sort: weight\n", true));
}

#[test]
fn series_true_draws_previous_and_next_on_an_ordered_folder() {
    assert!(has_series_nav("sort: [one, two, three]\nseries: true\n", false));
    assert!(has_series_nav("series: true\n", true));
}

/// The `href` of the link `rel` (`prev` or `next`) in a page's series nav.
fn series_link<'a>(html: &'a str, rel: &str) -> Option<&'a str> {
    let anchor = html.split("<a ").find(|a| a.contains(&format!(r#"rel="{rel}""#)))?;
    anchor.split(r#"href=""#).nth(1)?.split('"').next()
}

#[test]
fn children_depth_all_chains_one_group_into_the_next() {
    let page = |title: &str, n: u8| format!("---\ntitle: {title}\nweight: {n}\n---\n\nBody.\n");
    let group = |title: &str, n: u8| format!("---\ntitle: {title}\nweight: {n}\nsort: weight\n---\n\n{title}.\n");
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("docs/index.md", "---\ntitle: Docs\nseries: true\nchildren_depth: all\nsort: weight\n---\n\nDocs.\n"),
        ("docs/start/index.md", &group("Start", 1)),
        ("docs/start/install.md", &page("Install", 1)),
        ("docs/start/first-page.md", &page("First page", 2)),
        ("docs/style/index.md", &group("Style", 2)),
        ("docs/style/themes.md", &page("Themes", 1)),
        ("docs/style/fonts.md", &page("Fonts", 2)),
    ]);
    let last_of_start = site.html("docs/start/first-page/index.html");
    let next = series_link(&last_of_start, "next").expect("the last page of a group links on");
    assert!(next.contains("style/themes"), "next of the first group's last page: {next}");
    let first_of_style = site.html("docs/style/themes/index.html");
    let prev = series_link(&first_of_style, "prev").expect("the first page of a group links back");
    assert!(prev.contains("start/first-page"), "prev of the second group's first page: {prev}");
}

/// A series page's navigation, with `site_keys` in `[site]`.
fn series_nav_with(site_keys: &str) -> String {
    let site = Site::with_config(site_keys, &[
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("course/index.md", "---\ntitle: Course\nseries: true\n---\n\nCourse.\n"),
        ("course/one.md", "---\ntitle: One\nweight: 1\n---\n\nBody.\n"),
        ("course/two.md", "---\ntitle: Two\nweight: 2\n---\n\nBody.\n"),
    ]);
    let html = site.html("course/two/index.html");
    let start = html.find(r#"class="moss-series-nav""#).expect("a series page draws its navigation");
    html[start..].split("</nav>").next().unwrap_or_default().to_string()
}

#[test]
fn series_position_false_draws_no_position_line() {
    assert!(series_nav_with("").contains("2 of 2"));
    let nav = series_nav_with("series_position = false\n");
    assert!(nav.contains(r#"rel="prev""#), "the arrows stay: {nav}");
    assert!(!nav.contains("moss-series-nav-position") && !nav.contains(" of "), "no position line: {nav}");
}
