//! `moss guide --list` starts with the overview and gives every topic one line
//! that says when to read it, so an agent can choose a topic without opening each.
//! The topics come from the reference files the binary embeds.

use std::process::{Command, Output};

fn guide(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .arg("guide")
        .args(args)
        .output()
        .expect("run moss guide")
}

const AUTHORING: &str =
    include_str!("../../../moss-build/src/assets/skills/moss/references/authoring.md");
const EXAMPLE: &str =
    include_str!("../../../moss-build/src/assets/skills/moss/references/example.md");

fn reference_topics() -> Vec<String> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../moss-build/src/assets/skills/moss/references");
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .expect("reference directory")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".md").map(str::to_string))
        .collect();
    out.sort();
    out
}

#[test]
fn guide_list_names_the_overview_first_then_each_topic_with_its_reason() {
    let out = guide(&["--list"]);
    assert!(out.status.success(), "guide --list failed: {}", String::from_utf8_lossy(&out.stderr));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let lines: Vec<&str> = text.lines().collect();

    let topics = reference_topics();
    assert!(!topics.is_empty(), "no reference files found");
    assert_eq!(lines.len(), topics.len() + 1, "one overview line plus one per topic:\n{text}");
    assert!(lines[0].starts_with("(no topic)") && lines[0].contains("start here"), "overview first:\n{text}");
    for (line, topic) in lines[1..].iter().zip(&topics) {
        assert!(line.starts_with(topic.as_str()), "expected `{topic}` next:\n{text}");
        let reason = line[topic.len()..].trim();
        assert!(reason.starts_with("read "), "`{topic}` says nothing about when to read it:\n{text}");
        assert!(reason.len() < 100, "`{topic}` reason is {} characters:\n{text}", reason.len());
    }
}

#[test]
fn guide_prints_only_events_with_a_topic() {
    let out = guide(&["authoring", "Events"]);
    let (_, events) = AUTHORING.split_once("\n### Events\n").unwrap();
    let (events, _) = events.split_once("\n### Long archives\n").unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("### Events\n{}\n", events.trim_end())
    );
}

#[test]
fn guide_prints_events_as_a_bare_heading() {
    let out = guide(&["Events"]);
    assert!(out.status.success());
    assert_eq!(out.stdout, guide(&["authoring", "Events"]).stdout);
}

#[test]
fn guide_ignores_heading_case_but_requires_an_exact_name() {
    let out = guide(&["authoring", "eVeNtS"]);
    assert!(out.status.success());
    assert_eq!(out.stdout, guide(&["authoring", "Events"]).stdout);
    assert_eq!(guide(&["authoring", "Event"]).status.code(), Some(1));
}

#[test]
fn guide_lists_descendants_without_printing_their_bodies() {
    let out = guide(&["example", "File contents"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let contents = EXAMPLE.split_once("## File contents\n").unwrap().1;
    let mut children = contents
        .split_once("## Rules this example demonstrates")
        .unwrap()
        .0
        .split("\n### ")
        .skip(1);
    let first = children.next().unwrap();
    let count = 1 + first.split_whitespace().count(); // The Markdown heading marker.
    assert!(text.starts_with("## File contents\n"));
    assert!(text.contains(&format!("- My Site/index.md ({count} words)")));
    assert_eq!(
        text.lines().filter(|line| line.starts_with("- ")).count(),
        5
    );
    assert!(!text.contains("Welcome. This is the home"));
    assert!(!text.contains("Rules this example demonstrates"));
}

#[test]
fn guide_prints_short_topics_in_full() {
    let out = guide(&["example"]);
    assert!(out.status.success());
    assert_eq!(out.stdout, format!("{EXAMPLE}\n").as_bytes());
    assert!(out.stderr.is_empty());
}

#[test]
fn guide_outlines_a_long_topic_after_its_opening_paragraph() {
    let out = guide(&["authoring"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("Read `moss guide` first: it holds the rules every task shares.\n\n"));
    assert!(text
        .lines()
        .skip(2)
        .all(|line| line.starts_with("- ") && line.ends_with(" words)")));
    assert!(text.contains("- Events ("));
    assert!(!text.contains("A page becomes an event"));
}

#[test]
fn guide_list_after_a_topic_prints_its_headings_whatever_its_length() {
    // authoring is outlined when read bare; example is short enough to print whole.
    for topic in ["authoring", "example"] {
        for flag in ["--list", "-l"] {
            let out = guide(&[topic, flag]);
            assert!(out.status.success(), "{topic} {flag}: {}", String::from_utf8_lossy(&out.stderr));
            let text = String::from_utf8(out.stdout).unwrap();
            assert!(text.lines().count() > 1, "{topic} {flag}: {text}");
            assert!(
                text.lines().all(|line| line.starts_with("- ") && line.ends_with(" words)")),
                "{topic} {flag}: {text}"
            );
        }
    }
    assert!(!guide(&["no-such-topic", "--list"]).status.success());
}

#[test]
fn guide_reports_withheld_words_and_continuations_once_on_stderr() {
    let out = guide(&["authoring"]);
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(stderr.lines().count(), 1);
    assert!(stderr.contains(&format!("{} words", AUTHORING.split_whitespace().count())));
    for option in ["\"<heading>\"", "--find", "--full"] {
        assert!(stderr.contains(option), "missing {option}: {stderr}");
    }
}

#[test]
fn guide_full_prints_the_whole_long_topic() {
    let out = guide(&["authoring", "--full"]);
    assert!(out.status.success());
    assert_eq!(out.stdout, format!("{AUTHORING}\n").as_bytes());
    assert!(out.stderr.is_empty());
}

#[test]
fn guide_find_prints_each_matching_heading_with_the_sentence_that_matched() {
    let out = guide(&["--find", "VTIMEZONE"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("- authoring: Events ("));
    let sentences: Vec<_> = text.lines().filter(|l| l.starts_with("    ")).collect();
    assert!(!sentences.is_empty(), "no sentence printed:\n{text}");
    assert!(sentences.iter().all(|l| l.contains("VTIMEZONE")));
    assert!(out.stderr.is_empty());
}

#[test]
fn guide_find_shows_the_sentence_for_a_listing_row_with_no_page() {
    let out = guide(&["authoring", "--find", "listing that has no page"]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let (heading, rest) = text
        .split_once("    A partial can also be a row in a folder listing that has no page.")
        .unwrap_or_else(|| panic!("sentence missing:\n{text}"));
    assert!(heading.lines().last().unwrap().starts_with("- authoring: "), "{text}");
    assert!(rest.starts_with('\n'));
}

#[test]
fn guide_find_lists_a_heading_that_matches_only_by_its_name() {
    let out = guide(&["--find", "Partials"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("- authoring: Partials ("), "{text}");
}

#[test]
fn guide_a_topic_scopes_find_to_that_topic() {
    let all = String::from_utf8(guide(&["--find", "VTIMEZONE"]).stdout).unwrap();
    let scoped = guide(&["authoring", "--find", "VTIMEZONE"]);
    assert!(scoped.status.success());
    assert_eq!(String::from_utf8(scoped.stdout).unwrap(), all);
    let other = guide(&["design", "--find", "VTIMEZONE"]);
    assert!(other.status.success() && other.stdout.is_empty());
    let unknown = guide(&["nonesuch", "--find", "VTIMEZONE"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(String::from_utf8(unknown.stderr).unwrap().contains("unknown guide topic"));
}

#[test]
fn guide_find_reads_a_paragraph_that_opens_with_inline_code() {
    let out = guide(&["--find", "classed div"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("    `moss doctor --surface` names"), "{text}");
}

#[test]
fn guide_find_joins_a_hard_wrapped_paragraph_into_one_sentence() {
    let out = guide(&["--find", "minified one line"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("minified to one line"), "{text}");
}

#[test]
fn guide_find_bounds_the_sentences_per_heading() {
    let out = guide(&["--find", "the"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains(" more)"), "no cap line");
    let mut run = 0;
    for line in text.lines() {
        run = if line.starts_with("    ") && !line.contains(" more)") { run + 1 } else { 0 };
        assert!(run <= 3, "more than three sentences under one heading");
    }
}

#[test]
fn guide_a_heading_miss_reuses_find_results() {
    let find = guide(&["--find", "venue-local wall-clock"]);
    assert!(find.status.success());
    assert!(!find.stdout.is_empty());
    for miss in [
        guide(&["venue-local wall-clock"]),
        guide(&["design", "venue-local wall-clock"]),
    ] {
        assert_eq!(miss.status.code(), Some(1));
        assert!(miss.stdout.is_empty());
        assert!(miss.stderr.ends_with(&find.stdout));
    }
}

#[test]
fn guide_a_heading_typo_suggests_the_nearest_known_name() {
    let out = guide(&["authoring", "Evnts"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("- authoring: Events ("));
}

#[test]
fn guide_ambiguous_heading_labels_both_topics_and_fails() {
    let out = guide(&["5. Build it in moss"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    for topic in ["design", "import-and-redesign"] {
        assert!(stderr.contains(&format!("- {topic}: 5. Build it in moss (")));
    }
}

#[test]
fn guide_rejects_too_many_arguments() {
    let out = guide(&["authoring", "Events", "extra"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("at most two arguments"));
}

#[test]
fn guide_global_help_matches_normal_guide_help() {
    let normal = guide(&["--help"]);
    assert_eq!(normal.status.code(), Some(0));
    assert!(normal.stdout.starts_with(b"Usage: moss guide "));
    assert!(normal.stderr.is_empty());

    let out = guide(&["a", "b", "--help"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, normal.stdout);
    assert_eq!(out.stderr, normal.stderr);
}

#[test]
fn guide_global_version_matches_top_level_version() {
    let normal = Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .arg("--version")
        .output()
        .expect("run moss --version");
    assert_eq!(normal.status.code(), Some(0));
    assert_eq!(
        normal.stdout,
        format!("moss {}\n", env!("CARGO_PKG_VERSION")).as_bytes()
    );
    assert!(normal.stderr.is_empty());

    let out = guide(&["a", "b", "--version"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout, normal.stdout);
    assert_eq!(out.stderr, normal.stderr);
}

#[test]
fn guide_rejects_an_unknown_flag_in_the_second_position() {
    let out = guide(&["authoring", "--unknown"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr)
        .unwrap()
        .contains("unknown flag: --unknown"));
}
