//! Counts read from the pages: a number in a sentence and bars, each changing
//! when a page does.

use crate::site;

use site::{LoggedSite, Site};

const KINDS: &str = "[terms.stage]\nfields = [\"stage\"]\n\n[terms.reach]\nfields = [\"reach\"]\n\n[terms.regions]\nfields = [\"regions\"]\n";

fn project(title: &str, stage: &str, reach: &str, regions: &[&str]) -> String {
    let regions = regions.iter().map(|r| format!("\"{r}\"")).collect::<Vec<_>>().join(", ");
    format!("---\ntitle: {title}\nstage: {stage}\nreach: {reach}\nregions: [{regions}]\n---\n\nAbout {title}.\n")
}

fn projects() -> Vec<(String, String)> {
    vec![
        ("projects/index.md".into(), "---\ntitle: Projects\n---\n".into()),
        ("projects/a.md".into(), project("Alder Works", "Funded", "nationwide", &["Bayern", "Sachsen"])),
        ("projects/b.md".into(), project("Birch Lab", "Waiting", "nationwide", &["Sachsen", "the east"])),
        ("projects/c.md".into(), project("Cedar Group", "Funded", "one region", &["Bayern"])),
    ]
}

fn site_with(home: &str) -> Site {
    let mut files = projects();
    files.push(("index.md".into(), format!("---\ntitle: Home\n---\n\n{home}\n")));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    Site::with_config(KINDS, &files)
}

#[test]
fn a_count_is_a_number_inside_its_sentence_narrowed_by_where() {
    let site = site_with(
        "Of ![[/reach/nationwide/|style:count]] projects that work nationwide, ![[/reach/nationwide/|style:count,where:stage=Funded]] are funded; ![[/projects/|style:count]] in all.",
    );
    let html = site.html("index.html");
    assert!(html.contains(">Of <span class=\"moss-count\">2</span> projects that work nationwide, <span class=\"moss-count\">1</span> are funded; <span class=\"moss-count\">3</span> in all.</p>"), "{}", paragraph(&html, "Of "));
}

#[test]
fn a_count_on_a_line_of_its_own_is_a_paragraph() {
    let site = site_with("![[/projects/|style:count]]");
    assert!(site.html("index.html").contains("><span class=\"moss-count\">3</span></p>"), "{}", paragraph(&site.html("index.html"), ""));
}

#[test]
fn a_where_on_a_field_no_page_has_is_a_problem_not_a_zero() {
    let mut files = projects();
    files.push(("index.md".into(), "---\ntitle: Home\n---\n\n![[/projects/|style:count,where:statsu=Funded]] funded.\n".into()));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let site = LoggedSite::with_config(KINDS, &files);
    assert!(site.problems.iter().any(|p| p.contains("no page has a `statsu` field")), "{:?}", site.problems);
}

#[test]
fn a_page_listing_keeps_only_the_pages_its_where_names() {
    // On a page of its own: the home page also lists every page beneath it.
    let site = sorted_site_with(&[("bayern.md", "---\ntitle: Bayern\n---\n\n![[/projects/|style:list,where:regions=Bayern]]\n")]);
    let html = site.html("bayern/index.html");
    assert!(html.contains("Alder Works") && html.contains("Cedar Group"), "the two Bayern projects are listed");
    assert!(!html.contains("Birch Lab"), "a project outside Bayern is not");
}

const SORTED: &str = "[terms.stage]\nfields = [\"stage\"]\nsort = [\"Waiting\", \"Funded\"]\n\n[terms.reach]\nfields = [\"reach\"]\nsort = [\"one region\", \"nationwide\"]\n\n[terms.regions]\nfields = [\"regions\"]\n";

fn sorted_site_with(extra: &[(&str, &str)]) -> Site {
    let mut files = projects();
    files.extend(extra.iter().map(|(p, t)| (p.to_string(), t.to_string())));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    Site::with_config(SORTED, &files)
}

/// The text of each `<li>` of the first bar list, tags stripped.
fn bar_rows(html: &str) -> Vec<String> {
    let list = html.split("<ul class=\"moss-bars\">").nth(1).and_then(|l| l.split("</ul>").next()).unwrap_or_else(|| panic!("no bars in {html}"));
    list.split("<li>").skip(1).map(|li| {
        let mut text = String::new();
        let mut in_tag = false;
        for c in li.chars() {
            match c {
                '<' => in_tag = true,
                '>' => { in_tag = false; text.push(' '); }
                c if !in_tag => text.push(c),
                _ => {}
            }
        }
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }).collect()
}

#[test]
fn bars_count_each_group_largest_first_linked_to_its_page() {
    let site = site_with("![[/regions/|style:bars]]");
    let html = site.html("index.html");
    assert_eq!(bar_rows(&html), ["Bayern 2", "Sachsen 2", "the east 1"]);
    assert!(html.contains("<a href=\"/regions/bayern/\">"), "a row links to its group's page");
    assert!(html.contains("viewBox=\"0 0 2 1\""), "a bar's length is its count against the largest row");
}

#[test]
fn bars_follow_the_kinds_sort_and_split_by_a_field_in_its_kinds_sort() {
    let site = sorted_site_with(&[("index.md", "---\ntitle: Home\n---\n\n![[/reach/|style:bars,by:stage]]\n")]);
    let html = site.html("index.html");
    assert_eq!(bar_rows(&html), ["one region 0 of 1", "nationwide 1 of 2"], "rows in the kind's order; the first value is Waiting");
    let key = html.split("<p class=\"moss-bars-key\">").nth(1).unwrap_or_else(|| panic!("no key in {html}"));
    assert!(key.find("Waiting") < key.find("Funded"), "the key names the values in their kind's order: {key}");
}

#[test]
fn bars_follow_the_kinds_sort_when_a_page_takes_the_roots_address() {
    let reach_page = "---\ntitle: Reach\nurl: reach\nchildren: false\n---\n\n![[/reach/|style:bars]]\n";
    let site = sorted_site_with(&[("Reach.md", reach_page)]);
    assert_eq!(bar_rows(&site.html("reach/index.html")), ["one region 1", "nationwide 2"]);
}

#[test]
fn a_list_follows_the_kinds_sort_when_a_page_takes_the_roots_address() {
    let reach_page = "---\ntitle: Reach\nurl: reach\nchildren: false\n---\n\n![[/reach/|style:list]]\n";
    let site = sorted_site_with(&[("Reach.md", reach_page)]);
    let html = site.html("reach/index.html");
    let at = |name: &str| html.find(name).unwrap_or_else(|| panic!("{name} is not listed in {html}"));
    assert!(at("one region") < at("nationwide"), "the kind's sort puts `one region` first");
}

#[test]
fn a_page_on_the_roots_address_keeps_the_sort_it_declares() {
    let reach_page = "---\ntitle: Reach\nurl: reach\nsort: title\nchildren: false\n---\n\n![[/reach/|style:list]]\n";
    let site = sorted_site_with(&[("Reach.md", reach_page)]);
    let html = site.html("reach/index.html");
    let at = |name: &str| html.find(name).unwrap_or_else(|| panic!("{name} is not listed in {html}"));
    assert!(at("nationwide") < at("one region"), "the page's own `sort: title` beats the kind's sort");
}

#[test]
fn a_folder_under_a_kind_root_keeps_its_own_order() {
    let site = sorted_site_with(&[
        ("reach/notes/index.md", "---\ntitle: Notes\nchildren: false\n---\n\n![[/reach/notes/|style:list]]\n"),
        ("reach/notes/one-region.md", "---\ntitle: One region notes\n---\n"),
        ("reach/notes/nationwide.md", "---\ntitle: Nationwide notes\n---\n"),
    ]);
    let html = site.html("reach/notes/index.html");
    let at = |name: &str| html.find(name).unwrap_or_else(|| panic!("{name} is not listed in {html}"));
    assert!(at("Nationwide notes") < at("One region notes"), "a folder below the root lists by title, not in the kind's order");
}

#[test]
fn bars_on_an_address_of_pages_only_are_a_problem() {
    let mut files = projects();
    files.push(("index.md".into(), "---\ntitle: Home\n---\n\n![[/projects/|style:bars]]\n".into()));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let site = LoggedSite::with_config(KINDS, &files);
    assert!(site.problems.iter().any(|p| p.contains("lists only pages")), "{:?}", site.problems);
}

#[test]
fn a_kinds_sort_orders_its_root() {
    let site = sorted_site_with(&[("index.md", "---\ntitle: Home\n---\n")]);
    let html = site.html("reach/index.html");
    let (one, nationwide) = (html.find(">one region<"), html.find(">nationwide<"));
    assert!(one.is_some() && one < nationwide, "the kind's root lists its terms in its sort order");
}

#[test]
fn a_page_with_two_values_of_the_split_field_is_a_problem() {
    let mut files = projects();
    files.push(("index.md".into(), "---\ntitle: Home\n---\n\n![[/reach/|style:bars,by:regions]]\n".into()));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let site = LoggedSite::with_config(KINDS, &files);
    assert!(site.problems.iter().any(|p| p.contains("`by:regions`") && p.contains("Alder Works")), "{:?}", site.problems);
}

#[test]
fn a_page_without_the_split_field_still_lengthens_its_bar() {
    let bare = "---\ntitle: Dogwood\nreach: nationwide\n---\n";
    let site = sorted_site_with(&[("index.md", "---\ntitle: Home\n---\n\n![[/reach/|style:bars,by:stage]]\n"), ("projects/d.md", bare)]);
    let html = site.html("index.html");
    assert_eq!(bar_rows(&html), ["one region 0 of 1", "nationwide 1 of 3"]);
    assert!(html.contains("<rect x=\"2\" width=\"1\" height=\"1\"/>"), "the page with no stage is the bar's end");
}

#[test]
fn an_edited_page_moves_the_count_on_an_incremental_build() {
    let site = site_with("![[/projects/|style:count,where:stage=Funded]] funded.\n\n![[/reach/|style:bars,by:stage]]");
    assert!(site.html("index.html").contains("><span class=\"moss-count\">2</span> funded.</p>"));
    assert_eq!(bar_rows(&site.html("index.html")), ["nationwide 1 of 2", "one region 1 of 1"]);
    site.write("projects/b.md", &project("Birch Lab", "Funded", "nationwide", &["Sachsen"]));
    let edited = site.root.join("projects/b.md");
    site::build_sync(&site.root.to_string_lossy(), moss_build::build::BuildTrigger::ContentOnly(vec![edited])).unwrap_or_else(|e| panic!("build failed: {e}"));
    let html = site.html("index.html");
    assert!(html.contains("><span class=\"moss-count\">3</span> funded.</p>"), "{}", paragraph(&html, ""));
    assert_eq!(bar_rows(&html), ["nationwide 2 of 2", "one region 1 of 1"], "the bars on the same page follow");
}

/// The text of the first paragraph that starts with `start`, for a failure message.
fn paragraph<'a>(html: &'a str, start: &str) -> &'a str {
    let from = html.find(&format!("<p>{start}")).and_then(|at| html.get(at..)).unwrap_or(html);
    from.find("</p>").and_then(|end| from.get(..end + 4)).unwrap_or(from)
}


#[test]
fn a_kinds_sort_in_another_case_orders_its_root_and_the_bars_key_alike() {
    let config = SORTED.replace("[\"Waiting\", \"Funded\"]", "[\"waiting\", \"FUNDED\"]");
    let mut files = projects();
    files.push(("index.md".into(), "---\ntitle: Home\n---\n\n![[/reach/|style:bars,by:stage]]\n".into()));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let site = Site::with_config(&config, &files);
    let root = site.html("stage/index.html");
    assert!(root.find(">Waiting<").is_some() && root.find(">Waiting<") < root.find(">Funded<"), "the root follows the sort whatever its case");
    let home = site.html("index.html");
    let key = home.split("<p class=\"moss-bars-key\">").nth(1).unwrap_or_else(|| panic!("no key in {home}"));
    assert!(key.find("Waiting") < key.find("Funded"), "the key follows the sort as the root does: {key}");
}
