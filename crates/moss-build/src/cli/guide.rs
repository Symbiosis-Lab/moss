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

use super::agents::skill_package::{self, guide_sections, GuideSection};
use crate::config::site_settings::nearest_known_key;

const TOPIC_WORD_LIMIT: usize = 1_500;
const FIND_SENTENCES: usize = 3;
const FIND_SENTENCE_CHARS: usize = 300;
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
            Ok((found_list(find_sections(&docs, query), query), None))
        }
        [name, "--find", query] if value(name) && value(query) => {
            let (name, _) = topic(name).ok_or_else(|| format!("unknown guide topic: {name}"))?;
            let mut docs = section_topics(topics);
            docs.retain(|(topic, _)| topic == name);
            Ok((found_list(find_sections(&docs, query), query), None))
        }
        [name, "--full"] | ["--full", name] if value(name) => topic(name)
            .map(|(_, text)| (format!("{text}\n"), None))
            .ok_or_else(|| format!("unknown guide topic: {name}")),
        // Agents reach for `<topic> --list` to see a topic's headings, whatever its length.
        [name, "--list" | "-l"] if value(name) => topic(name)
            .map(|(_, text)| (heading_list(guide_sections(text).1.iter().map(|s| ("", s))), None))
            .ok_or_else(|| format!("unknown guide topic: {name}")),
        [query] if value(query) => match topic(query) {
            Some((name, text)) => Ok(topic_output(name, text)),
            None => heading_output(topics, None, query).map(|text| (text, None)),
        },
        [name, query] if value(name) && value(query) => {
            let (name, _) = topic(name).ok_or_else(|| format!("unknown guide topic: {name}"))?;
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

/// Each matched heading, followed by the sentences that hold every query word.
fn found_list(sections: Vec<(&str, &GuideSection<'_>)>, query: &str) -> String {
    let query = query.to_lowercase();
    let terms: Vec<_> = words(&query).collect();
    let mut out = String::new();
    for (topic, section) in sections {
        out.push_str(&heading_list([(topic, section)]));
        let sentences = matching_sentences(section.text, &terms);
        for sentence in sentences.iter().take(FIND_SENTENCES) {
            let _ = writeln!(out, "    {}", clip(sentence));
        }
        if sentences.len() > FIND_SENTENCES {
            let _ = writeln!(out, "    ({} more)", sentences.len() - FIND_SENTENCES);
        }
    }
    out
}

/// Prose sentences containing every term. A paragraph runs from one blank line
/// (or heading, fence or list marker) to the next, so a hard-wrapped line break
/// does not end a sentence.
fn matching_sentences(text: &str, terms: &[&str]) -> Vec<String> {
    let mut paragraphs = vec![String::new()];
    let mut fenced = false;
    for line in text.lines().map(str::trim) {
        let fence = line.starts_with("```") || line.starts_with("~~~");
        if fence {
            fenced = !fenced;
        }
        if fence || fenced || line.is_empty() || line.starts_with('#') {
            paragraphs.push(String::new());
            continue;
        }
        if line.starts_with("- ") || line.starts_with("* ") {
            paragraphs.push(String::new());
        }
        let paragraph = paragraphs.last_mut().expect("never empty");
        if !paragraph.is_empty() {
            paragraph.push(' ');
        }
        paragraph.push_str(line);
    }
    let all_terms = |sentence: &str| {
        let lower = sentence.to_lowercase();
        !terms.is_empty() && terms.iter().all(|t| words(&lower).any(|w| w == *t))
    };
    paragraphs
        .iter()
        .flat_map(|paragraph| paragraph.split_inclusive(". "))
        .map(str::trim)
        .filter(|sentence| all_terms(sentence))
        .map(str::to_string)
        .collect()
}

fn clip(sentence: &str) -> String {
    let mut chars = sentence.chars();
    let head: String = chars.by_ref().take(FIND_SENTENCE_CHARS).collect();
    if chars.next().is_some() { format!("{head}...") } else { head }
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
    // An exact heading wins; otherwise the start of one ending at a word, so
    // "From Ghost" opens "From Ghost — an export folder or All data zip" but
    // "Event" does not open "Events".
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
        matches = select(&|name| {
            name.strip_prefix(key.as_str())
                .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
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
                found_list(suggestions, query),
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

    /// An agent reads the top of `moss guide` and stops: the switch has to be
    /// the first section, and each answer has to send it to exactly one topic.
    #[test]
    fn the_entry_point_opens_on_the_switch_and_each_answer_names_one_topic() {
        let text = skill_package::guide_text(None).expect("entry point");
        let first_section = text.lines().find(|l| l.starts_with("## ")).expect("a section");
        assert_eq!(first_section, "## What are you doing?");
        let switch: Vec<&str> = text
            .split("## What are you doing?")
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .expect("switch body")
            .lines()
            .filter(|l| l.starts_with("- "))
            .collect();
        let named: Vec<String> = switch
            .iter()
            .map(|answer| {
                let topics: Vec<&str> = answer.split("`moss guide ").skip(1).collect();
                assert_eq!(topics.len(), 1, "an answer must name one topic: {answer}");
                let topic = topics[0].split('`').next().unwrap_or_default().to_string();
                assert!(skill_package::guide_text(Some(&topic)).is_some(), "`moss guide {topic}` does not resolve");
                topic
            })
            .collect();
        for topic in skill_package::topics() {
            assert!(named.contains(&topic), "the switch never offers `moss guide {topic}`");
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
