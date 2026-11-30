//! Comments are opt-in through `[services.comments]`, so a page that sets
//! `comments: true` on a site without that section renders none. The build
//! says so, naming the page, as a problem `--strict` counts.

use crate::site::Site;

const PAGE: &str = "---\ntitle: Talk\ncomments: true\n---\n\nBody.\n";

/// The build's problems that name the page, and how many problems it counted.
fn problems_naming_the_page(services: &str) -> (Vec<String>, usize) {
    let site = Site::unbuilt("en", services, &[("index.md", "---\ntitle: Home\n---\n\nHi.\n"), ("talk.md", PAGE)]);
    let built = site.rebuild_logged();
    (built.problems.into_iter().filter(|p| p.contains("talk.md") && p.contains("[services.comments]")).collect(), built.cli_problems)
}

#[test]
fn a_comments_page_without_the_service_is_a_problem_naming_the_page() {
    let (problems, counted) = problems_naming_the_page("");
    assert_eq!((problems.len(), counted), (1, 1), "{problems:#?}");
}

#[test]
fn a_comments_page_with_the_service_is_no_problem() {
    assert!(problems_naming_the_page("\n[services.comments]\nprovider = \"artalk\"\n").0.is_empty());
}
