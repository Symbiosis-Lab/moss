//! With `[site] publish_source`, a page's markdown copy ends with a link to
//! the file the author wrote, and every such link reaches a file the build wrote.

use crate::markdown_copies_private_test::{copies, page, site, CONFIG};

const LINK: &str = "[Source file](";

fn pages() -> Vec<(&'static str, String)> {
    vec![
        ("index.md", page("title: Harbor", "Welcome.")),
        ("log/first light.md", page("title: First light\ndate: 2026-01-02", "The tide.")),
        ("plan.md", page("title: Plan\ndate: 2026-01-03\nsearch_engines: false", "Only for some.")),
    ]
}

#[test]
fn a_markdown_copy_links_to_its_source_file_when_the_source_is_published() {
    let mut files = pages();
    files.push((".moss/config.toml", format!("{CONFIG}publish_source = true\n")));
    let built = site(&files);

    let mut linked = 0;
    for rel in copies(&built.output) {
        let text = built.read(&rel);
        let Some(href) = text.lines().find_map(|line| line.strip_prefix(LINK).and_then(|rest| rest.strip_suffix(')'))) else { continue };
        let dir = std::path::Path::new(&rel).parent().unwrap();
        let target = built.output.join(dir).join(href.replace("%20", " "));
        assert!(target.is_file(), "{rel} links {href}, which the build did not write");
        assert!(text.trim_end().ends_with(')'), "the link is the last line: {text}");
        linked += 1;
    }
    assert_eq!(linked, 2, "the home page and the log entry: {:?}", copies(&built.output));
}

#[test]
fn a_markdown_copy_has_no_source_link_when_the_source_is_not_published() {
    let built = site(&pages());
    assert!(!built.output.join("_moss/source").exists());
    let all = copies(&built.output);
    assert!(!all.is_empty());
    for rel in all {
        assert!(!built.read(&rel).contains(LINK), "{rel}");
    }
}

#[test]
fn a_page_left_out_of_the_published_source_gets_no_source_link() {
    let mut files = pages();
    files.push(("broken.md", page("title: [unclosed", "Still a page.")));
    files.push((".moss/config.toml", format!("{CONFIG}publish_source = true\n")));
    let built = site(&files);

    assert!(!built.output.join("_moss/source/broken.md").exists());
    let copy = copies(&built.output).into_iter().find(|rel| rel.contains("broken")).expect("broken.md keeps its markdown copy");
    assert!(!built.read(&copy).contains(LINK), "{}", built.read(&copy));
}
