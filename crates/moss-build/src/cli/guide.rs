//! `moss guide [topic]` — print the agent guidance this binary ships.
//!
//! The guidance used to be copied onto disk, into `.claude/skills/moss/` and
//! friends. It no longer is: those files name this command instead, so the
//! prose has exactly one home and it is the binary the reader is running. See
//! [`crate::cli::agents::skill_package::render_pointer`] for the trade that
//! makes, and [`crate::cli::agents::sync`] for what the files now contain.
//!
//! Needs no project and no network — it reads nothing but itself, which is what
//! lets an agent orient in a folder it has not built yet.

use super::agents::skill_package;

/// Returns an exit code.
pub fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("--list") | Some("-l") => {
            for (name, line) in skill_package::topic_listing() {
                println!("{name:<20} {line}");
            }
            0
        }
        Some(flag) if flag.starts_with('-') => {
            eprintln!("unknown flag: {flag}");
            eprintln!("usage: moss guide [<topic>|all|--list]");
            1
        }
        topic => match skill_package::guide_text(topic) {
            Some(text) => {
                println!("{text}");
                0
            }
            // Naming the topics beats "unknown topic": the caller is one word
            // away from what they wanted, and `--list` is a round trip they do
            // not need to spend.
            None => {
                eprintln!(
                    "unknown guide topic: {}\n\navailable: {}, all",
                    topic.unwrap_or(""),
                    skill_package::topics().join(", ")
                );
                1
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
