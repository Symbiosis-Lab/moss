//! The authored moss agent skill, and the two shapes it is delivered in.
//!
//! Source only — nothing here decides *where* anything is written. That is
//! [`super::sync`]'s job, and keeping the split means one module owns the
//! content and another owns consent and placement.
//!
//! This used to be `install_skill`, the engine behind `moss agents
//! install-skill` and the launcher's "Connect your AI agent" button. Both are
//! gone: they wrote a machine-scoped copy into `$HOME`, which drifted from the
//! binary that wrote it the moment either updated, and reached only the one
//! agent that happened to have a skill mechanism.

use include_dir::{include_dir, Dir};
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};

/// The authored, tool-neutral skill package, embedded at compile time.
/// Precedent: `plugins::bundled` embeds `bundled-plugins/` the same way.
static SKILL_DIR: Dir = include_dir!("$CARGO_MANIFEST_DIR/src/assets/skills/moss");

/// The skill's prose, without its frontmatter and the blank line under it.
fn prose(md: &str) -> &str {
    moss_core::frontmatter::body(md).trim_start_matches('\n')
}

fn skill_file(path: &str) -> &'static str {
    SKILL_DIR
        .get_file(path)
        .and_then(|f| f.contents_utf8())
        .unwrap_or("")
}

/// Every file in the embedded skill package, as `(relative path, contents)`.
///
/// Relative paths use `/` and are joined onto the destination by the caller, so
/// `references/authoring.md` lands under `references/`. Exposed for
/// [`super::sync`], which writes the package into a project rather than into
/// `$HOME`.
pub(crate) fn package_files() -> Vec<(String, String)> {
    package_sources()
        .into_iter()
        .map(|(name, text)| (name, text.to_string()))
        .collect()
}

fn package_sources() -> Vec<(String, &'static str)> {
    fn walk(dir: &Dir<'static>, prefix: &str, out: &mut Vec<(String, &'static str)>) {
        for file in dir.files() {
            let Some(name) = file.path().file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(contents) = file.contents_utf8() else {
                continue;
            };
            let rel = if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}/{name}")
            };
            out.push((rel, contents));
        }
        for sub in dir.dirs() {
            let Some(name) = sub.path().file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let next = if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}/{name}")
            };
            walk(sub, &next, out);
        }
    }
    let mut out = Vec::new();
    walk(&SKILL_DIR, "", &mut out);
    out
}

/// SKILL.md + **every** reference, flattened into one document, no frontmatter.
/// Pure transform of the embedded source — there is no second copy of the
/// content to maintain.
///
/// This is the shape for an agent with no config directory of its own: one file
/// to read, nothing tool-specific in it. [`render_cursor_mdc`] is this plus the
/// frontmatter Cursor requires.
///
/// Two things this must keep doing, both learned the hard way:
///
/// - **Enumerate the references, never list them.** A hardcoded list silently
///   dropped the first-site example (the folder shape to copy) and
///   `debugging.md`, so the one agent that gets *only* this file got the
///   smallest version of the guidance.
/// - **Say that a `moss guide <topic>` cross-reference is already here.** The
///   prose sends the reader to `moss guide authoring` and friends; in this
///   rendering those are sections below, so an agent that follows them literally
///   re-runs moss to reread text it is holding.
pub(crate) fn render_flat() -> String {
    let mut out = String::from(
        "<!-- This is moss's complete agent guidance in one file. Where the text \
         below says to run `moss guide <topic>`, that topic is a section of THIS \
         file, below — you are already holding it. -->\n\n",
    );
    out.push_str(&prose(skill_file("SKILL.md")));
    for (name, body) in package_sources() {
        if name.starts_with("references/") {
            out.push_str("\n\n---\n\n");
            out.push_str(body);
        }
    }
    out.push('\n');
    out
}

/// The `description:` line of `SKILL.md`'s frontmatter.
///
/// Both Claude Code and Cursor load this package **on demand, by matching this
/// description** — Cursor's rule is `alwaysApply: false` with no `globs`. So the
/// description is not a label; it is the trigger, and a use it fails to name is
/// a use the agent handles from memory instead. Styling is most of what this
/// skill is (four rungs, tokens, dark mode) and went unnamed for a while, which
/// is exactly the request most likely to arrive.
///
/// Read from SKILL.md rather than repeated here. Cursor's copy used to be a
/// second hardcoded string, which is the same two-hand-maintained-lists shape
/// that let `--help` and `cli_commands` drift apart.
fn skill_description() -> &'static str {
    skill_file("SKILL.md")
        .lines()
        .find_map(|l| l.strip_prefix("description: "))
        .unwrap_or("Author, style, extend, or migrate a moss static site the canonical way.")
}

/// [`render_flat`] with the frontmatter Cursor's rule format requires.
pub(crate) fn render_cursor_mdc() -> String {
    format!(
        "---\ndescription: {}\nglobs:\nalwaysApply: false\n---\n\n{}",
        skill_description(),
        render_pointer()
    )
}

/// The topics `moss guide <topic>` accepts, derived from the reference files.
///
/// Derived, never listed: [`render_flat`] once shipped a hardcoded list that
/// silently dropped two references, and a hand-kept topic table would fail the
/// same way — except worse, because a topic that is missing from the table is
/// unreachable rather than merely unmentioned.
pub fn topics() -> Vec<String> {
    guide_topics().into_iter().map(|(name, _)| name).collect()
}

pub(in crate::cli) fn guide_topics() -> Vec<(String, &'static str)> {
    let mut out: Vec<_> = package_sources()
        .into_iter()
        .filter_map(|(name, text)| {
            name.strip_prefix("references/")
                .and_then(|n| n.strip_suffix(".md"))
                .map(|n| (n.to_string(), text))
        })
        .collect();
    out.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    out
}

/// The line `moss guide --list` prints for each topic: when to read it. Tests
/// here and in `moss-cli` hold it to the reference files, in both directions.
const TOPIC_SUMMARIES: &[(&str, &str)] = &[
    ("authoring", "read to style or write pages: styling rungs, dark mode, hero, gallery, lists"),
    ("build", "read to build, serve and check a site, save a version, and see which paths you may write"),
    ("comments", "read to review, hide or unhide a site's comments before publishing"),
    ("debugging", "read when a build, plugin or shortcode misbehaves: logs, build diffs, preview checks"),
    ("design", "read to redesign a site or decide its look: references, research, 2-3 versions, pictures, review"),
    ("editing", "read to edit in a browser, from another device, or with moss on a server behind a proxy"),
    ("first-site", "read when starting in a folder: which case it is, what to ask, the files to copy"),
    ("import-and-redesign", "read when the site to redesign is not in moss yet: import, measure, prototype, hand over"),
    ("importing", "read to convert an existing website or a folder of files into a moss project"),
    ("plugins", "read to build a plugin: deploy, syndicate, comments, anything needing a network or API"),
    ("publishing", "read to put a site online: mosspub.com, another host, a custom domain, a handover"),
];

pub fn topic_summary(topic: &str) -> Option<&'static str> {
    TOPIC_SUMMARIES.iter().find(|(name, _)| *name == topic).map(|(_, line)| *line)
}

/// The `(name, line)` pairs `moss guide --list` prints: the overview first,
/// then each topic.
pub fn topic_listing() -> Vec<(String, &'static str)> {
    let overview = "start here: names the section to read for each request, then the rules every task shares";
    let mut out = vec![("(no topic)".to_string(), overview)];
    out.extend(topics().into_iter().map(|t| {
        let line = topic_summary(&t).unwrap_or("");
        (t, line)
    }));
    out
}

/// The complete entry, reference topic or flattened package, before any outlining.
pub fn guide_text(topic: Option<&str>) -> Option<String> {
    match topic {
        None => Some(guide_entry().to_string()),
        Some("all") => Some(render_flat()),
        Some(t) => guide_topics()
            .into_iter()
            .find(|(name, _)| name == t)
            .map(|(_, text)| text.to_string()),
    }
}

pub(in crate::cli) fn guide_entry() -> &'static str {
    prose(skill_file("SKILL.md"))
}

pub(in crate::cli) struct GuideSection<'a> {
    pub name: String,
    pub descendant_count: usize,
    pub text: &'a str,
}

/// Read the opening paragraph and split at every Markdown heading. Parser
/// offsets keep the section text as written and leave fenced examples intact.
pub(in crate::cli) fn guide_sections(text: &str) -> (Option<&str>, Vec<GuideSection<'_>>) {
    let mut opening = None;
    let mut headings = Vec::new();
    let mut events = Parser::new(text).into_offset_iter();
    while let Some((event, range)) = events.next() {
        // allow:math-events-ignored Offsets preserve equations in the section source.
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                let mut name = String::new();
                for (part, _) in events.by_ref() {
                    // allow:math-events-ignored The default parser leaves math as text in headings.
                    match part {
                        Event::Text(text) | Event::Code(text) => name.push_str(&text),
                        Event::SoftBreak | Event::HardBreak => name.push(' '),
                        Event::End(TagEnd::Heading(_)) => break,
                        _ => {}
                    }
                }
                headings.push((range.start, level, name.trim().to_string()));
            }
            Event::Start(Tag::Paragraph)
                if opening.is_none()
                    && (headings.is_empty()
                        || matches!(headings.as_slice(), [(_, HeadingLevel::H1, name)] if !name.is_empty())) =>
            {
                opening = text.get(range).map(str::trim);
            }
            _ => {}
        }
    }
    let mut headings = headings.into_iter();
    let mut sections = Vec::new();
    while let Some((start, level, name)) = headings.next() {
        // Unnamed headings are boundaries, but do not become guide entries.
        if name.is_empty() {
            continue;
        }
        let following = headings.as_slice();
        let end = following.first().map_or(text.len(), |(next, _, _)| *next);
        let body = text.get(start..end).expect("Markdown parser offsets");
        let descendant_count = following
            .iter()
            .take_while(|(_, child_level, _)| *child_level > level)
            .filter(|(_, _, child_name)| !child_name.is_empty())
            .count();
        sections.push(GuideSection {
            name,
            descendant_count,
            text: body.trim_end(),
        });
    }
    (opening, sections)
}

/// A heading name without its leading list number: "4. Fallback taste" is also
/// asked for as "Fallback taste".
pub(in crate::cli) fn unnumbered(name: &str) -> &str {
    name.split_once(". ")
        .filter(|(number, _)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .map_or(name, |(_, rest)| rest)
}

/// What moss writes to disk: a pointer at the binary, not a copy of the prose.
///
/// The prose ships inside the binary and is printed by `moss guide`. A file on
/// disk cannot say the same thing without becoming a second source of truth —
/// and this one is refreshed only when a build runs, so a folder that has not
/// been built since the last moss upgrade holds guidance from the older one.
/// That was survivable while the copy was merely *old*; it stopped being
/// survivable once `write_managed` learned to leave edited files alone, because
/// a file moss declines to refresh is frozen for good and says so to nobody.
///
/// So the copy is gone and what remains names its source. The cost is real and
/// deliberate: on a machine where the interpolated path no longer resolves,
/// this file teaches nothing, where a stale copy would still have taught
/// something mostly-right. [`super::sync::cli_binding`] is what keeps that
/// narrow — it prints the absolute path of the binary that wrote the file, and
/// tells the reader what to try when the path has moved.
pub fn render_pointer() -> String {
    let mut out = String::from(
        "# Working in moss\n\n\
         This file is a pointer, deliberately. moss's guidance lives in the binary\n\
         named above and is printed on demand, so there is no copy here to fall\n\
         behind the moss you are actually running.\n\n\
         ```\n\
         moss guide              # start here: which topic for your task, rules for all\n\
         moss guide --list       # the topics below, as this binary defines them\n\
         moss guide all          # everything, one document\n\
         ```\n\n\
         Topics (`moss guide <topic>`):\n\n",
    );
    for topic in topics() {
        out.push_str(&format!("- `{topic}`\n"));
    }
    out.push_str(
        "\nFor names rather than prose — every `--moss-*` token, `moss-*` class,\n\
         frontmatter field, language code, plugin hook and CLI command this binary\n\
         knows — run `moss describe --json`. Neither command needs a network.\n\n",
    );
    out.push_str(NO_BINARY);
    out
}

/// What to do when the interpolated path does not resolve.
///
/// The cost of pointing rather than copying: this folder can be opened on a
/// machine where moss is not installed — synced from another Mac, cloned from a
/// repo, handed to a collaborator — and then every command above fails. A copy
/// would still have taught something. So the file has to close its own loop and
/// say where moss comes from, or the reader is stuck with a path and no way to
/// act on it.
///
/// The link below deliberately names the repository this crate lives in
/// today, set ahead of the rename that made it official so it needed no
/// follow-up update once the rename landed.
const NO_BINARY: &str = "\
## If that path does not resolve

moss is not installed on this machine, or has moved. Both commands above live in
the moss binary, so install it and re-run them:

- **Download:** <https://github.com/Symbiosis-Lab/moss/releases/latest>
  — the macOS `.dmg`. Open it and drag moss to Applications.
- **The CLI is the same binary**, inside the app bundle. After installing:

  ```
  /Applications/moss.app/Contents/MacOS/moss guide
  ```

  There is no separate CLI package and no `npm`/`brew` install. moss is usually
  not on `PATH` — use the absolute path above, or the one at the top of this
  file if it still exists.
- **Nothing else is needed to read a site.** `guide` and `describe` answer from
  the binary alone — no account, no network, no config. `build` needs no account
  or config either, but it is not strictly offline: a page with a link-preview
  card fetches that link's metadata (cached, so it is a once-per-link cost), and
  converting a video can pull down an encoder. Offline, the build still finishes
  — you pay a timeout and get a card without its title, or a video left
  unconverted.

Until then, this folder is still plain markdown: the `.md` files are the
content and `.moss/` is moss's own state. Nothing here requires moss to *read*.
";

/// [`render_pointer`] carrying SKILL.md's own frontmatter, for Claude Code.
///
/// The frontmatter is the discovery trigger (see [`skill_description`]), so it
/// has to survive verbatim even though nothing else does.
pub(crate) fn render_pointer_with_frontmatter() -> String {
    let src = skill_file("SKILL.md");
    // Delimiters included: the block has to survive verbatim. Where it ends is
    // `frontmatter_span`'s call, like every other split in the tree.
    let front = moss_core::frontmatter::frontmatter_span(src)
        // Char-aligned: `body` is a line-boundary offset from the splitter.
        .and_then(|span| src.get(..span.body))
        .unwrap_or_default();
    format!("{front}{}", render_pointer())
}

/// The stub left where a reference file used to be written.
///
/// Nothing here deletes (see [`super::sync`]'s header), so the references moss
/// wrote before it became a pointer are still on disk — stamped, and therefore
/// still moss's to refresh. Rewriting them as stubs is how their stale content
/// goes away without a `remove_file`: an agent that still holds the old path
/// lands on the command instead of on last release's prose.
pub(crate) fn render_reference_stub(topic: &str) -> String {
    format!(
        "# {topic}\n\n\
         This material is no longer copied to disk — it lives in the moss binary\n\
         named above, so it always matches the moss you are running:\n\n\
         ```\n\
         moss guide {topic}\n\
         ```\n\n\
         `moss guide --list` names every topic; `moss guide` is the entry point.\n\
         If no moss binary resolves, `../SKILL.md` says where to get one.\n"
    )
}

#[cfg(test)]
pub(in crate::cli) mod tests {
    use super::*;

    fn all_skill_text() -> String {
        let mut out = String::new();
        fn walk(dir: &Dir, out: &mut String) {
            for f in dir.files() {
                out.push_str(f.contents_utf8().unwrap_or(""));
            }
            for d in dir.dirs() {
                walk(d, out);
            }
        }
        walk(&SKILL_DIR, &mut out);
        out
    }

    const SECTION_WORD_LIMIT: usize = 1_500;

    /// Sections over the limit today, with their word counts. A count only goes
    /// down: cutting text means writing the new number here, and a section that
    /// reaches the limit leaves the list.
    const OVERSIZE: &[(&str, &str, usize)] = &[
        ("authoring", "Style by what the content is, before adding a class", 2011),
        ("authoring", "Rung 4 in detail", 1790),
        ("authoring", "Declared fields", 3252),
        ("authoring", "Country maps", 1532),
        ("importing", "From a URL — moss import", 3086),
    ];

    /// The entry (as "") and every reference topic.
    fn guide_docs() -> Vec<(String, &'static str)> {
        let mut docs = vec![(String::new(), guide_entry())];
        docs.extend(guide_topics());
        docs
    }

    /// `(topic, heading)` for each `moss guide` command the text writes. Either
    /// side may be absent: `moss guide <topic>` names no heading.
    pub(in crate::cli) fn named_sections(text: &str) -> Vec<(Option<&str>, Option<&str>)> {
        let quoted = |s: &'_ str| -> Option<usize> { s.strip_prefix('"')?.find('"') };
        text.split("moss guide")
            .skip(1)
            .filter_map(|rest| {
                let line = rest.lines().next().unwrap_or("");
                let (args, after) = match line.split_once('`') {
                    Some((args, after)) => (args.trim(), Some(after)),
                    None => (line.trim(), None),
                };
                let (topic, tail) = if args.starts_with('"') {
                    (None, args)
                } else {
                    let (word, tail) = args.split_once(' ').unwrap_or((args, ""));
                    (Some(word).filter(|word| !word.is_empty()), tail.trim())
                };
                // Flags and `<placeholders>` name nothing, nor does prose
                // that carries on after an unquoted `moss guide`.
                if topic.is_some_and(|t| !t.starts_with(|c: char| c.is_ascii_lowercase())) {
                    return None;
                }
                let after = after.map(|a| a.trim_start_matches([',', ' ']));
                let heading = if let Some(end) = quoted(tail) {
                    tail.get(1..=end)
                } else if after.is_some() && !tail.is_empty() && !tail.starts_with(['-', '<']) {
                    Some(tail)
                } else {
                    after.and_then(|a| a.get(1..=quoted(a)?))
                };
                Some((topic, heading.filter(|heading| !heading.starts_with('<'))))
            })
            .collect()
    }

    #[test]
    fn no_section_outgrows_its_limit() {
        let mut found = Vec::new();
        for (topic, text) in guide_docs() {
            for section in guide_sections(text).1 {
                let words = section.text.split_whitespace().count();
                if words > SECTION_WORD_LIMIT {
                    found.push((topic.clone(), section.name, words));
                }
            }
        }
        let found: Vec<_> = found.iter().map(|(t, n, w)| (t.as_str(), n.as_str(), *w)).collect();
        assert_eq!(found, OVERSIZE, "sections over {SECTION_WORD_LIMIT} words (left) and the listed set (right) differ");
    }

    #[test]
    fn no_heading_stands_in_two_places() {
        let mut seen = std::collections::BTreeMap::new();
        for (topic, text) in guide_docs() {
            for section in guide_sections(text).1 {
                let key = unnumbered(&section.name).to_lowercase();
                if let Some(other) = seen.insert(key, topic.clone()) {
                    panic!("heading {:?} is in both {other:?} and {topic:?}", section.name);
                }
            }
        }
    }

    /// The sections a [`named_sections`] pair opens, in one topic or in all.
    fn opened<'a>(docs: &[(String, &'a str)], topic: Option<&str>, heading: &str) -> Vec<GuideSection<'a>> {
        let key = unnumbered(heading).to_lowercase();
        docs.iter()
            .filter(|(name, _)| topic.is_none_or(|topic| name == topic))
            .flat_map(|(_, text)| guide_sections(text).1)
            .filter(|section| unnumbered(&section.name).to_lowercase() == key)
            .collect()
    }

    #[test]
    fn every_named_section_exists() {
        let docs = guide_docs();
        let mut missing = Vec::new();
        for (file, text) in &docs {
            for (topic, heading) in named_sections(text) {
                let found = match heading {
                    Some(heading) => !opened(&docs, topic, heading).is_empty(),
                    None => topic.is_none_or(|topic| docs.iter().any(|(name, _)| name == topic)),
                };
                if !found {
                    missing.push(format!("{file:?} names topic {topic:?}, heading {heading:?}"));
                }
            }
        }
        assert!(missing.is_empty(), "no such guide section:\n{}", missing.join("\n"));
    }

    /// An agent's tool cuts a long answer short at about 4 KB, and an agent
    /// that meets a cut answer runs the same command again.
    const ONE_READ_BYTES: usize = 3_900;

    #[test]
    fn the_entry_and_every_section_it_names_fit_one_read() {
        let docs = guide_docs();
        let entry = guide_entry();
        let mut long = Vec::new();
        if entry.len() > ONE_READ_BYTES {
            long.push(format!("the entry: {} bytes", entry.len()));
        }
        for (topic, heading) in named_sections(entry) {
            let Some(heading) = heading else { continue };
            for section in opened(&docs, topic, heading) {
                if section.text.len() > ONE_READ_BYTES {
                    long.push(format!("{heading:?}: {} bytes", section.text.len()));
                }
            }
        }
        long.dedup();
        assert!(long.is_empty(), "over {ONE_READ_BYTES} bytes, split at a heading:\n{}", long.join("\n"));
    }

    #[test]
    fn a_guide_command_is_read_in_each_form_the_text_uses() {
        let text = "`moss guide authoring \"Events\"` `moss guide \"Events\"`\n`moss guide authoring`, \"Events\"\n`moss guide authoring Events` `moss guide authoring` `moss guide --find <word>`";
        assert_eq!(
            named_sections(text),
            [
                (Some("authoring"), Some("Events")),
                (None, Some("Events")),
                (Some("authoring"), Some("Events")),
                (Some("authoring"), Some("Events")),
                (Some("authoring"), None),
            ]
        );
    }

    #[test]
    fn every_topic_has_a_reason_and_every_reason_names_a_topic() {
        let found = topics();
        for topic in &found {
            assert!(topic_summary(topic).is_some(), "no --list line for `{topic}`");
        }
        for (name, line) in TOPIC_SUMMARIES {
            assert!(found.iter().any(|t| t.as_str() == *name), "--list line for `{name}`, which has no reference file");
            assert!(line.len() < 100, "`{name}` line is {} characters", line.len());
        }
    }

    /// The description is the trigger, not a label: Claude Code and Cursor both
    /// load this package on demand by matching it. Styling is most of what the
    /// skill contains and was once absent from the description entirely, so a
    /// request like "make the headings warmer" matched nothing and the agent
    /// styled from memory instead — hardcoded token names, `!important`, a
    /// nested `@layer`. These are the words that request actually uses.
    #[test]
    fn description_names_styling_so_a_restyle_request_matches_it() {
        let d = skill_description().to_lowercase();
        for word in ["style", "theme", "css", "color", "typography", "layout"] {
            assert!(d.contains(word), "SKILL.md description never says `{word}`: {d}");
        }
    }

    /// Cursor's frontmatter is derived from SKILL.md rather than repeated, so
    /// the two cannot drift the way `--help` and `cli_commands` did.
    #[test]
    fn cursor_frontmatter_reuses_the_skill_description() {
        assert!(render_cursor_mdc().contains(skill_description()));
    }

    /// The pointer has to close its own loop: a reader on a machine with no
    /// moss cannot act on a path alone. This is the whole cost of pointing
    /// rather than copying, so it is the one paragraph that must never be
    /// dropped as "boilerplate".
    #[test]
    fn the_pointer_says_where_to_get_moss() {
        let p = render_pointer();
        assert!(
            p.contains("moss/releases/latest"),
            "the pointer never says where to download moss"
        );
        assert!(
            p.contains("/Applications/moss.app/Contents/MacOS/moss"),
            "the pointer never says where the CLI lives once installed"
        );
    }

    /// The pointer is prose that ships to users, but it lives in Rust rather
    /// than in a markdown file — so `skill_package_paths_test`, which scans
    /// `assets/skills/moss/` for repo-relative paths, cannot see it. That test
    /// exists because the shipped guidance once opened with three moss-repo
    /// paths that do not exist in a user's site; moving text into a `const`
    /// must not move it out from under the guard.
    #[test]
    fn the_pointer_cites_no_moss_repo_paths() {
        const REPO_DIRS: [&str; 8] = [
            "crates/", "src-tauri/", "frontend/", "scripts/",
            "packages/", "plugins/", "tests/", ".githooks/",
        ];
        for (name, text) in [
            ("pointer", render_pointer()),
            ("cursor rule", render_cursor_mdc()),
            ("reference stub", render_reference_stub("authoring")),
        ] {
            for dir in REPO_DIRS {
                assert!(
                    !text.contains(dir),
                    "{name} cites the moss repo path `{dir}`, which does not exist \
                     in a user's site"
                );
            }
        }
    }

    /// A download link naming a private repo ships a 404 to every user, so
    /// every organisation link in shipped text must name this public repo.
    #[test]
    fn no_shipped_text_links_the_private_repo() {
        const ORG: &str = "github.com/Symbiosis-Lab/";
        for (name, text) in [
            ("pointer", render_pointer()),
            ("cursor", render_cursor_mdc()),
            ("flat", render_flat()),
            ("skill source", all_skill_text()),
        ] {
            for line in text.lines() {
                for (at, _) in line.match_indices(ORG) {
                    let repo: String = line[at + ORG.len()..]
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                        .collect();
                    assert_eq!(
                        repo, "moss",
                        "{name} links a repo other than the public one: {line}"
                    );
                }
            }
        }
    }

    #[test]
    fn skill_package_has_required_files() {
        assert!(SKILL_DIR.get_file("SKILL.md").is_some(), "SKILL.md missing");
        assert!(SKILL_DIR.get_file("references/authoring.md").is_some());
        assert!(SKILL_DIR.get_file("references/plugins.md").is_some());
        assert!(SKILL_DIR.get_file("references/importing.md").is_some());
    }

    /// The `moss new` example must name the file `moss new` writes (the title
    /// is the file name), and the guide must say what a pictureless card in a
    /// grid of pictured cards shows.
    #[test]
    fn authoring_guide_matches_new_file_naming_and_quote_cards() {
        let text = SKILL_DIR.get_file("references/authoring.md").unwrap().contents_utf8().unwrap();
        assert!(text.contains("moss new --translation \"work/Example Show.md\" --lang zh-hans"), "translation example must use the file moss new writes");
        assert!(!text.contains("work/example-show.md"), "example names a file moss new would not write");
        assert!(text.contains("named after the title"), "guide must say the file is named after the title");
        assert!(text.contains("italic quote"), "guide must say a pictureless card shows its description as an italic quote");
    }

    /// Strip code spans from text to leave only scannable prose:
    /// - Triple-backtick fenced code blocks (``` ... ```) are replaced line-by-line
    ///   with blank lines so line counts are preserved.
    /// - Inline code spans (`` `...` `` and ` ``...`` `) are replaced with a single
    ///   space so the surrounding sentence still tokenises correctly.
    /// Only the remaining prose is returned.
    fn strip_code_spans(text: &str) -> String {
        // Strip fenced blocks line-by-line.
        let mut after_fences = String::with_capacity(text.len());
        let mut in_fence = false;
        for line in text.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_fence = !in_fence;
                after_fences.push('\n'); // keep fence line as blank (no token names in it)
            } else if in_fence {
                after_fences.push('\n'); // blank out fenced content
            } else {
                after_fences.push_str(line);
                after_fences.push('\n');
            }
        }

        // Strip inline code spans (`...` and ``...``) from each prose line.
        // Replace the whole span (including backtick delimiters) with a space so
        // the preceding/following prose context doesn't merge across the gap.
        let re = regex::Regex::new(r"``[^`]+``|`[^`]+`").unwrap();
        re.replace_all(&after_fences, " ").into_owned()
    }

    /// Scan for hardcoded live contract names — bare classes (`moss-foo`) OR
    /// tokens (`--moss-foo`). Enforces the prose/reference split: the skill
    /// points at `moss describe --json`, never bakes in versioned names.
    /// NOT flagged: namespace placeholders guarded by a preceding backtick or
    /// slash, or whose `moss-` is not followed by a lowercase letter (`` `moss-*` ``,
    /// `--moss-...`, `.moss/`), plus the package names `moss-api` / `moss-plugin`.
    /// Content inside triple-backtick fenced code blocks and inline code spans is
    /// also exempt — CSS examples legitimately show live token names for pedagogy.
    fn contract_name_leaks(text: &str) -> Vec<String> {
        let prose = strip_code_spans(text);
        // `-{0,2}` so BARE classes (zero dashes) are caught as well as tokens;
        // `.` is intentionally NOT in the exclusion set so a `.moss-foo` CSS
        // selector is caught too.
        let re = regex::Regex::new(r"(?:^|[^*`/])(-{0,2}moss-[a-z][a-z-]+)").unwrap();
        re.captures_iter(&prose)
            .map(|c| c.get(1).unwrap().as_str().to_string())
            .filter(|s| !s.starts_with("moss-api") && !s.starts_with("moss-plugin"))
            .collect()
    }

    #[test]
    fn skill_text_has_no_live_contract_names() {
        let leaks = contract_name_leaks(&all_skill_text());
        assert!(leaks.is_empty(), "live contract names leaked into skill: {leaks:?}");
    }

    #[test]
    fn guard_catches_bare_class_and_token_names() {
        // Regression guard for the earlier dash-only regex, which silently
        // missed bare class names. Both halves must be flagged.
        let leaks = contract_name_leaks("use moss-hero, .moss-grid {}, and --moss-color-accent");
        assert!(leaks.iter().any(|s| s == "moss-hero"), "must flag bare class: {leaks:?}");
        assert!(leaks.iter().any(|s| s == "moss-grid"), "must flag selector class: {leaks:?}");
        assert!(leaks.iter().any(|s| s == "--moss-color-accent"), "must flag token: {leaks:?}");
        // Package names are allowlisted, not leaks.
        assert!(contract_name_leaks("see moss-api and moss-plugin packages").is_empty());
    }

    #[test]
    fn guard_exempts_code_spans_but_catches_bare_prose() {
        // (a) Token names inside a ```css fenced block must NOT trip the guard.
        let fenced = "Some prose with no tokens here.\n\
```css\n\
:root {\n\
  --moss-color-bg: #fff;\n\
  --moss-color-text: #000;\n\
}\n\
```\n\
More prose, still no tokens.\n";
        assert!(
            contract_name_leaks(fenced).is_empty(),
            "token names inside a fenced block must not be flagged"
        );

        // (a2) Token names inside inline backtick code spans must also NOT trip it.
        // This covers patterns like `--moss-color-ui-accent: var(--moss-color-text)`.
        let inline = "Use `--moss-color-ui-accent: var(--moss-color-text)` in your override.";
        assert!(
            contract_name_leaks(inline).is_empty(),
            "token names inside inline code spans must not be flagged"
        );

        // (b) The same token name in bare prose (outside any code span) MUST trip the guard.
        let prose = "You should set --moss-color-bg directly in your CSS.";
        let leaks = contract_name_leaks(prose);
        assert!(
            leaks.iter().any(|s| s == "--moss-color-bg"),
            "token name in bare prose must be flagged: {leaks:?}"
        );
    }

    /// Cursor gets the pointer, wrapped in the frontmatter its rule format
    /// requires — not the prose. Cursor loads a rule by matching its
    /// `description:` (`alwaysApply: false`, no `globs`), so the frontmatter is
    /// the whole discovery mechanism and has to survive even though the body
    /// no longer carries the guidance itself.
    #[test]
    fn cursor_mdc_wraps_the_pointer_in_its_own_frontmatter() {
        let mdc = render_cursor_mdc();
        assert!(mdc.starts_with("---\n"), "must start with mdc frontmatter");
        assert!(mdc.contains("alwaysApply: false"));
        assert!(mdc.contains(skill_description()), "the discovery trigger is missing");
        assert!(mdc.contains("moss guide"), "Cursor is told nothing it can run");
        assert!(
            mdc.contains("moss/releases/latest"),
            "Cursor's copy must close its own loop too"
        );
        // SKILL.md's own YAML must not appear a second time inside the body —
        // two frontmatter blocks in one `.mdc` is a parse error, not a nuisance.
        assert_eq!(
            mdc.matches("name: moss").count(),
            0,
            "the skill's own frontmatter leaked into the body"
        );
    }

}
