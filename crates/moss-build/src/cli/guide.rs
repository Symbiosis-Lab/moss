//! `moss guide` — read or search the agent guidance this binary ships.
//!
//! The guidance used to be copied onto disk, into `.claude/skills/moss/` and
//! friends. It no longer is: those files name this command instead, so the
//! prose has exactly one home and it is the binary the reader is running. See
//! [`crate::cli::agents::skill_package::render_pointer`] for the trade that
//! makes, and [`crate::cli::agents::sync`] for what the files now contain.
//!
//! Needs no project and no network — it reads nothing but itself, which is what
//! lets an agent orient in a folder it has not built yet.

use std::fmt::Write;

use super::agents::skill_package::{self, guide_sections, unnumbered, GuideSection};
use crate::config::site_settings::nearest_known_key;

const TOPIC_WORD_LIMIT: usize = 1_500;
type Answer = Result<(String, Option<String>), String>;

/// Returns an exit code.
pub fn run(args: &[String]) -> i32 {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let topics = skill_package::guide_topics();
    let topics: Vec<_> = topics
        .iter()
        .map(|(name, body)| (name.as_str(), *body))
        .collect();
    match answer(&args, &topics) {
        Ok((text, note)) => {
            print!("{text}");
            if let Some(note) = note {
                eprintln!("{note}");
            }
            0
        }
        Err(message) => {
            eprintln!("{message}");
            1
        }
    }
}

fn answer(args: &[&str], topics: &[(&str, &str)]) -> Answer {
    if args.len() > 2 && !matches!(args, [_, "--find", _]) {
        return Err("moss guide takes at most two arguments".into());
    }
    if let Some(flag) = args
        .iter()
        .find(|arg| arg.starts_with('-') && !matches!(**arg, "--list" | "-l" | "--find" | "--full"))
    {
        return Err(format!("unknown flag: {flag}"));
    }
    let topic = |name: &str| {
        topics
            .iter()
            .find(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("unknown guide topic: {name}"))
    };
    let value = |arg: &str| !arg.starts_with('-') && !arg.trim().is_empty();
    match args {
        [] | ["all"] => Ok((
            format!(
                "{}\n",
                skill_package::guide_text(args.first().copied()).unwrap_or_default()
            ),
            None,
        )),
        ["--list" | "-l"] => {
            let mut text = String::new();
            for (name, line) in skill_package::topic_listing() {
                let _ = writeln!(text, "{name:<20} {line}");
            }
            Ok((text, None))
        }
        ["--find", query] if value(query) => {
            let docs = section_topics(topics);
            Ok((heading_list(find_sections(&docs, query)), None))
        }
        [name, "--find", query] if value(name) && value(query) => {
            let (name, _) = topic(name)?;
            let mut docs = section_topics(topics);
            docs.retain(|(topic, _)| topic == name);
            Ok((heading_list(find_sections(&docs, query)), None))
        }
        [name, "--full"] | ["--full", name] if value(name) => {
            topic(name).map(|(_, text)| (format!("{text}\n"), None))
        }
        // Agents reach for `<topic> --list` to see a topic's headings, whatever its length.
        [name, "--list" | "-l"] if value(name) => topic(name)
            .map(|(_, text)| (heading_list(guide_sections(text).1.iter().map(|s| ("", s))), None)),
        [query] if value(query) => match topic(query) {
            Ok((name, text)) => Ok(topic_output(name, text)),
            Err(_) => heading_output(topics, None, query).map(|text| (text, None)),
        },
        [name, query] if value(name) && value(query) => {
            let (name, _) = topic(name)?;
            heading_output(topics, Some(name), query).map(|text| (text, None))
        }
        _ => Err("invalid guide arguments. See `moss guide --help`.".into()),
    }
}

fn topic_output(name: &str, text: &str) -> (String, Option<String>) {
    let words = text.split_whitespace().count();
    if words <= TOPIC_WORD_LIMIT {
        return (format!("{text}\n"), None);
    }
    let (opening, sections) = guide_sections(text);
    let mut outline = opening.map_or_else(String::new, |p| format!("{p}\n\n"));
    outline.push_str(&heading_list(sections.iter().map(|section| ("", section))));
    let note =
        format!("{words} words in {name}. Read with \"<heading>\", --find <word>, or --full.");
    (outline, Some(note))
}

fn section_topics<'a>(topics: &[(&'a str, &'a str)]) -> Vec<(&'a str, Vec<GuideSection<'a>>)> {
    std::iter::once(("(no topic)", skill_package::guide_entry()))
        .chain(topics.iter().copied())
        .map(|(name, text)| (name, guide_sections(text).1))
        .collect()
}

fn heading_list<'a>(sections: impl IntoIterator<Item = (&'a str, &'a GuideSection<'a>)>) -> String {
    let mut out = String::new();
    for (topic, section) in sections {
        let _ = write!(out, "- ");
        if !topic.is_empty() {
            let _ = write!(out, "{topic}: ");
        }
        let words = section.text.split_whitespace().count();
        let _ = writeln!(out, "{} ({words} words)", section.name);
    }
    out
}

fn find_sections<'a>(
    docs: &'a [(&str, Vec<GuideSection<'_>>)],
    query: &str,
) -> Vec<(&'a str, &'a GuideSection<'a>)> {
    let query = query.to_lowercase();
    let terms: Vec<_> = words(&query).collect();
    docs.iter()
        .flat_map(|(topic, sections)| {
            sections.iter().filter_map(|section| {
                let text = section.text.to_lowercase();
                (!terms.is_empty()
                    && terms
                        .iter()
                        .all(|term| words(&text).any(|word| word == *term)))
                .then_some((*topic, section))
            })
        })
        .collect()
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn heading_output(
    topics: &[(&str, &str)],
    scope: Option<&str>,
    query: &str,
) -> Result<String, String> {
    let docs = section_topics(topics);
    let key = query.to_lowercase();
    // An exact heading wins, then one that is exact without its list number;
    // otherwise the start of one ending at a word, so "From Ghost" opens "From
    // Ghost — an export folder or All data zip" but "Event" does not open "Events".
    let select = |hit: &dyn Fn(&str) -> bool| {
        let mut matches = Vec::new();
        for (topic, sections) in &docs {
            if scope.is_some_and(|name| name != *topic) {
                continue;
            }
            for (i, section) in sections.iter().enumerate() {
                if hit(&section.name.to_lowercase()) {
                    matches.push((*topic, section, sections.iter().skip(i + 1)));
                }
            }
        }
        matches
    };
    let mut matches = select(&|name| name == key);
    if matches.is_empty() {
        matches = select(&|name| unnumbered(name) == key);
    }
    if matches.is_empty() {
        matches = select(&|name| {
            [name, unnumbered(name)].iter().any(|name| {
                name.strip_prefix(key.as_str())
                    .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
            })
        });
    }
    match matches.as_slice() {
        [(_, section, following)] => {
            let children = following.clone().take(section.descendant_count);
            let list = heading_list(children.map(|child| ("", child)));
            if list.is_empty() {
                Ok(format!("{}\n", section.text))
            } else {
                Ok(format!("{}\n\n{list}", section.text))
            }
        }
        [] => {
            let mut suggestions = find_sections(&docs, query);
            if suggestions.is_empty() {
                let names: Vec<_> = docs
                    .iter()
                    .filter(|(topic, _)| scope.is_none_or(|name| name == *topic))
                    .flat_map(|(topic, sections)| {
                        sections
                            .iter()
                            .map(|section| (section.name.to_lowercase(), *topic, section))
                    })
                    .collect();
                let keys: Vec<_> = names.iter().map(|(name, _, _)| name.as_str()).collect();
                if let Some(nearest) = nearest_known_key(&key, &keys) {
                    suggestions.extend(
                        names
                            .iter()
                            .filter(|(name, _, _)| name == nearest)
                            .map(|(_, topic, section)| (*topic, *section)),
                    );
                }
            }
            Err(with_headings(
                format!("no guide heading matches {query:?}"),
                heading_list(suggestions),
            ))
        }
        _ => Err(with_headings(
            format!("ambiguous guide heading: {query:?}"),
            heading_list(matches.iter().map(|(topic, section, _)| (*topic, *section))),
        )),
    }
}

fn with_headings(message: String, list: String) -> String {
    if list.is_empty() {
        message
    } else {
        format!("{message}\n{}", list.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_topic_name_takes_precedence_over_a_heading() {
        let topics = [
            ("notes", "# Introduction\n\nTopic body."),
            ("other", "## Notes\n\nDifferent body."),
        ];
        let (text, note) = answer(&["notes"], &topics).expect("topic");
        assert_eq!(text, "# Introduction\n\nTopic body.\n");
        assert!(note.is_none());
    }

    #[test]
    fn a_heading_opens_from_its_start_when_no_heading_matches_exactly() {
        let topics = [("moving", "## From Example — a folder or zip\n\nFolder body.\n\n## From Example Two\n\nTwo body.")];
        let (text, _) = answer(&["moving", "From Example —"], &topics).expect("one heading starts so");
        assert!(text.contains("Folder body."), "{text}");
        let (text, _) = answer(&["moving", "From Example Two"], &topics).expect("exact wins");
        assert!(text.contains("Two body."), "{text}");
        assert!(answer(&["moving", "From Example"], &topics).is_err(), "two headings start so: ambiguous");
        assert!(answer(&["moving", "From Exam"], &topics).is_err(), "a start must end at a word");
    }

    #[test]
    fn a_heading_opens_without_its_list_number() {
        let topics = skill_package::guide_topics();
        let topics: Vec<_> = topics.iter().map(|(name, body)| (name.as_str(), *body)).collect();
        let (text, _) = answer(&["design", "Fallback taste"], &topics).expect("numbered heading");
        assert!(text.starts_with("## 4. Fallback taste\n"), "{text}");

        let both = [("notes", "## 1. Import\n\nNumbered.\n\n## Import\n\nPlain.")];
        let (text, _) = answer(&["notes", "Import"], &both).expect("exact wins");
        assert!(text.contains("Plain."), "{text}");
    }

    #[test]
    fn a_topic_at_the_word_limit_is_not_outlined() {
        let text = "word ".repeat(1_500);
        let (out, note) = topic_output("notes", &text);
        assert_eq!(out, format!("{text}\n"));
        assert!(note.is_none());
    }

    #[test]
    fn fenced_examples_do_not_start_sections() {
        let topics = [("notes", "## Real\n\n````md\n# Fake\n```\n## Also fake\n````\n\n~~~\n### Still fake\n~~~\n\n## Next\n\nNext body.")];
        let (out, _) = answer(&["notes", "Real"], &topics).expect("real heading");
        assert!(out.contains("### Still fake\n~~~"));
        assert!(!out.contains("Next body."));
        for heading in ["Fake", "Also fake", "Still fake"] {
            assert!(answer(&["notes", heading], &topics).is_err());
        }
    }

    #[test]
    fn find_prints_headings_and_no_body() {
        let topics = skill_package::guide_topics();
        let topics: Vec<_> = topics.iter().map(|(n, b)| (n.as_str(), *b)).collect();
        let (found, note) = answer(&["--find", "site"], &topics).unwrap();
        assert!(note.is_none());
        assert!(found.lines().count() > 1);
        assert!(found.lines().all(|line| line.starts_with("- ")), "{found}");
    }

    #[test]
    fn empty_atx_headings_cut_sections_without_display_names() {
        let samples = ["# \t", "## \t"].map(|marker| {
            format!(
                "## Selected\n\nSelected body.\n\n### Child\n\nChild body.\n\n{marker}\n\nmossfixtureanonymousword\n\n### Later\n\nLater body."
            )
        });
        let children = samples.each_ref().map(|text| {
            answer(&["notes", "Child"], &[("notes", text.as_str())])
                .expect("named child")
                .0
        });
        assert_eq!(children, ["### Child\n\nChild body.\n"; 2]);

        for text in &samples {
            let topics = [("notes", text.as_str())];
            let (parent, _) = answer(&["notes", "Selected"], &topics).expect("named parent");
            assert!(parent.contains("- Child (4 words)"));
            assert!(!parent.contains("Later"));
            let (_, sections) = guide_sections(text);
            let names: Vec<_> = sections.iter().map(|section| section.name.as_str()).collect();
            assert_eq!(names, ["Selected", "Child", "Later"]);
            let (search, _) = answer(&["--find", "mossfixtureanonymousword"], &topics).unwrap();
            assert!(search.is_empty());
        }
    }

    #[test]
    fn the_entry_point_is_the_skill_body_without_its_frontmatter() {
        let text = skill_package::guide_text(None).expect("entry point");
        assert!(!text.starts_with("---"), "frontmatter leaked into `moss guide`");
        assert!(text.contains("moss describe"), "entry point lost its content");
    }

    /// Every topic the pointer advertises has to resolve, or the file moss
    /// writes tells an agent to run a command that fails. Both sides derive
    /// from the same directory listing, so this pins that they keep doing so.
    #[test]
    fn every_advertised_topic_resolves() {
        let topics = skill_package::topics();
        assert!(topics.len() >= 4, "topic discovery looks broken: {topics:?}");
        for topic in &topics {
            let text = skill_package::guide_text(Some(topic))
                .unwrap_or_else(|| panic!("`moss guide {topic}` resolves to nothing"));
            assert!(!text.trim().is_empty(), "`moss guide {topic}` is empty");
        }
        let pointer = skill_package::render_pointer();
        for topic in &topics {
            assert!(
                pointer.contains(&format!("`{topic}`")),
                "the written pointer never names the `{topic}` topic"
            );
        }
    }

    /// A tool may cut the end of what it reads, so the entry opens on which
    /// folder this is, then on what was asked. Each answer is one command that
    /// prints one section, and every topic is behind at least one of them.
    #[test]
    fn the_entry_point_opens_on_the_folder_and_each_request_names_one_section() {
        let text = skill_package::guide_text(None).expect("entry point");
        let headings: Vec<_> = text.lines().filter(|l| l.starts_with("## ")).collect();
        assert_eq!(headings[..2], ["## Which folder is this?", "## What did the person ask for?"]);
        let topics = skill_package::guide_topics();
        let topics: Vec<_> = topics.iter().map(|(name, body)| (name.as_str(), *body)).collect();
        let requests = text
            .split("## What did the person ask for?")
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .expect("requests");
        for request in requests.lines().filter(|l| l.starts_with("- ")) {
            assert_eq!(request.matches("`moss guide ").count(), 1, "a request names one section: {request}");
        }
        let mut reached = std::collections::BTreeSet::new();
        for (topic, heading) in skill_package::tests::named_sections(&text) {
            let Some(heading) = heading else { continue };
            let args: Vec<_> = topic.into_iter().chain([heading]).collect();
            let (printed, _) = answer(&args, &topics).unwrap_or_else(|e| panic!("{args:?}: {e}"));
            let printed = printed.lines().next().unwrap_or_default();
            reached.extend(topics.iter().filter(|(_, body)| body.lines().any(|l| l == printed)).map(|(name, _)| *name));
        }
        for (name, _) in &topics {
            assert!(reached.contains(name), "the entry never leads to `{name}`");
        }
    }

    #[test]
    fn an_unknown_topic_is_an_error_not_an_empty_page() {
        assert!(skill_package::guide_text(Some("nonexistent")).is_none());
        assert_eq!(run(&["nonexistent".to_string()]), 1);
    }

    #[test]
    fn all_is_the_whole_package() {
        let all = skill_package::guide_text(Some("all")).expect("all");
        for topic in skill_package::topics() {
            let body = skill_package::guide_text(Some(&topic)).expect("topic");
            let first_line = body.lines().find(|l| !l.trim().is_empty()).expect("heading");
            assert!(all.contains(first_line), "`all` is missing {topic}");
        }
    }
}
