//! A name list a `[terms]` kind reads may publish its values with `of`, as a
//! choice does: the order of `of` is the order of the kind's root, its labels
//! name the term pages, and a value outside it warns and keeps its page.

use crate::site::LoggedSite;

const STAGES: &str = "[terms.stages]\nfields = [\"stage\"]\ntitle = \"Stages\"\n\n\
[fields.stage]\nof = { Open = { en = \"Open for entries\", de = \"Offen\" }, Announced = \"Announced\", Judging = \"Judging\" }\n";

fn call(title: &str, stage: &str) -> (String, String) {
    (format!("calls/{}.md", title.to_lowercase()), format!("---\ntitle: {title}\nstage: {stage}\n---\n\nBody.\n"))
}

fn stages_site(lang: &str, calls: &[(&str, &str)]) -> LoggedSite {
    let mut files: Vec<(String, String)> = vec![("index.md".into(), "---\ntitle: Home\n---\n".into())];
    files.extend(calls.iter().map(|(title, stage)| call(title, stage)));
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    LoggedSite::in_language(lang, STAGES, &files)
}

#[test]
fn the_kinds_root_lists_its_terms_in_the_order_of_of() {
    let site = stages_site("en", &[("Gamma", "Judging"), ("Alpha", "Announced"), ("Beta", "Open")]);
    let html = site.html("stages/index.html");
    let at = |label: &str| html.find(&format!(">{label}<")).unwrap_or_else(|| panic!("{label} is on the root: {html}"));
    assert!(at("Open for entries") < at("Announced") && at("Announced") < at("Judging"), "the root follows `of`, not the titles");
}

#[test]
fn a_terms_page_is_named_by_its_label_in_the_sites_language() {
    let site = stages_site("de", &[("Beta", "Open")]);
    let html = site.html("stages/open/index.html");
    assert!(html.contains("<title>Offen"), "the German label names the page: {}", &html[..html.len().min(600)]);
    assert!(stages_site("en", &[("Beta", "Open")]).html("stages/open/index.html").contains("<title>Open for entries"));
}

#[test]
fn a_misspelt_value_warns_naming_the_file_and_the_allowed_values_and_keeps_its_page() {
    let site = stages_site("en", &[("Delta", "Opne")]);
    assert!(
        site.problems.iter().any(|p| p.contains("[calls/delta.md] frontmatter: field 'stage': \"Opne\" is not one of: Open, Announced, Judging")),
        "{:?}",
        site.problems
    );
    assert!(site.html("stages/opne/index.html").contains("Delta"), "the misspelt value still has its page");
    let other_case = stages_site("en", &[("Beta", "open")]);
    assert!(!other_case.problems.iter().any(|p| p.contains("'stage'")), "a value in another case is in the set: {:?}", other_case.problems);
}
