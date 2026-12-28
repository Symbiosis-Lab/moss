//! A page's markdown copy, and the feed beside it, hold no word that is not for
//! every visitor. Each case holds a word of its own, and the copy must also hold the
//! page's public words: a site without copies passes nothing here.

use super::public_output_test::{build, holding};
use std::path::{Path, PathBuf};

pub(crate) const CONFIG: &str = "schema_version = 6\n[site]\nlang = 'en'\nurl = 'https://example.com/'\n";
const STATE: &str = "[deployment]\nsite_id = \"harbor-notes\"\ndeploy_method = \"moss\"\n";

pub(crate) struct Built {
    _site: tempfile::TempDir,
    home: tempfile::TempDir,
    pub(crate) root: PathBuf,
    /// The folder a publish sends.
    pub(crate) output: PathBuf,
    /// What the moss host gets: that folder, the members' versions and the drafts it holds back.
    generation: PathBuf,
}

pub(crate) fn site(files: &[(&str, String)]) -> Built {
    site_with(files, |_| ())
}

/// The site of `files` and whatever else `add` puts in its folder.
pub(crate) fn site_with(files: &[(&str, String)], add: impl Fn(&Path)) -> Built {
    let (site, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = std::fs::canonicalize(site.path()).unwrap();
    let own = [(".moss/config.toml", CONFIG.to_string()), (".moss/state.toml", STATE.to_string())];
    for (rel, text) in own.iter().chain(files) {
        std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
        std::fs::write(root.join(rel), text).unwrap();
    }
    add(&root);
    let (output, _) = build(&root, home.path(), true);
    let generation = std::fs::canonicalize(moss_build::moss_paths::MossPaths::new(&root).current_ptr()).unwrap();
    Built { _site: site, home, root, output, generation }
}

pub(crate) fn page(fields: &str, body: &str) -> String {
    format!("---\n{fields}\n---\n\n{body}\n")
}

impl Built {
    pub(crate) fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.output.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    pub(crate) fn home(&self) -> &Path {
        self.home.path()
    }

    /// The feed, which carries no markdown copy, so no word of a copy reaches it.
    pub(crate) fn feed(&self) -> String {
        let xml = self.read("rss.xml");
        assert!(!xml.contains("source:markdown"), "{xml}");
        xml
    }

    /// `word` is in no file of the folder, whatever its kind.
    fn assert_nowhere(&self, word: &str) {
        assert_eq!(holding(&self.output, word), Vec::<PathBuf>::new(), "{word}");
    }
}

/// Every markdown file under `dir`, relative to it. The published source is not a copy.
pub(crate) fn copies(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, found: &mut Vec<String>) {
        for path in std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() {
                walk(base, &path, found);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                found.push(path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, dir, &mut found);
    found.retain(|rel| !rel.starts_with("_moss/source/"));
    found.sort();
    found
}

pub(crate) fn names_a_copy(html: &str) -> bool {
    html.contains(r#"type="text/markdown""#)
}

#[test]
fn a_members_page_gives_its_copy_the_public_part_only() {
    let built = site(&[
        ("index.md", page("title: Harbor", "Welcome.")),
        ("log.md", page("title: Log\ndate: 2026-01-01\nmembers: subscribers", "Open part.\n\n<!--members-only-->\n\nmembers-section-word")),
        ("closed.md", page("title: Closed\ndate: 2026-01-02\ndescription: A public line\nmembers: subscribers", "members-page-word")),
        ("paid.md", page("title: Paid\ndate: 2026-01-03\nmembers: paid", "Paid preview.\n\n<!--members-only-->\n\nmembers-paid-word")),
        ("inner/index.md", page("title: Inner\ncascade:\n  members: subscribers", "About this folder.")),
        ("inner/note.md", page("title: Note\ndate: 2026-01-04", "members-folder-word")),
    ]);

    assert!(built.read("log/index.md").contains("Open part."));
    assert!(built.read("paid/index.md").contains("Paid preview."));
    assert!(built.feed().contains("Open part."));
    for word in ["members-section-word", "members-page-word", "members-paid-word", "members-folder-word"] {
        built.assert_nowhere(word);
    }

    // The whole version goes to the moss host alone: no copy of it, and none named.
    let whole = built.generation.join("_gated/log/index.html");
    let html = std::fs::read_to_string(&whole).unwrap();
    assert!(html.contains("members-section-word"), "the members' version is the whole page");
    assert!(!names_a_copy(&html), "{html}");
    assert_eq!(copies(&built.generation), copies(&built.output));
}

#[test]
fn a_page_no_visitor_should_find_has_no_copy_and_no_head_line() {
    let built = site(&[
        ("index.md", page("title: Harbor", "Welcome.")),
        ("open.md", page("title: Open\ndate: 2026-01-01", "Open part.")),
        ("plan.md", page("title: Plan\ndate: 2026-01-02\ndraft: true", "draft-word")),
        ("aside.md", page("title: Aside\ndate: 2026-01-03\nlisted: false", "unlisted-word")),
        ("quiet.md", page("title: Quiet\ndate: 2026-01-04\nsearch_engines: false", "noindex-word")),
        ("review/index.md", page("title: Review\nsearch_engines: false", "hidden-home-word")),
        ("review/round.md", page("title: Round\ndate: 2026-01-05", "hidden-folder-word")),
    ]);

    // The draft's page is in the generation for the preview; its copy is not.
    assert!(built.generation.join("plan/index.html").is_file());
    for dir in [&built.output, &built.generation] {
        assert_eq!(copies(dir), ["index.md", "open/index.md"]);
    }
    assert!(names_a_copy(&built.read("open/index.html")));
    for rel in ["aside/index.html", "quiet/index.html", "review/index.html", "review/round/index.html"] {
        assert!(!names_a_copy(&built.read(rel)), "{rel}");
    }
    let feed = built.feed();
    for word in ["draft-word", "unlisted-word", "noindex-word", "hidden-home-word", "hidden-folder-word"] {
        assert!(!feed.contains(word), "{word}: {feed}");
    }
}

/// A guest's page goes live before its owner has read it, so search and the
/// feeds never hold it, and neither does a copy.
#[test]
fn a_guest_page_has_no_copy() {
    let config = format!("{CONFIG}[build]\nguest = [\"gifts\"]\n");
    let built = site(&[
        (".moss/config.toml", config),
        ("index.md", page("title: Harbor", "Welcome.")),
        ("gifts/index.md", page("title: Gifts", "Leave one.")),
        ("gifts/lantern.md", page("title: Lantern\ndate: 2026-01-06", "guest-word")),
    ]);

    assert!(built.read("gifts/lantern/index.html").contains("guest-word"));
    assert!(!names_a_copy(&built.read("gifts/lantern/index.html")));
    assert!(!copies(&built.output).iter().any(|rel| rel.starts_with("gifts/lantern")), "{:?}", copies(&built.output));
    assert!(names_a_copy(&built.read("index.html")));
}

/// The owner's `markdown = true` is for the site, never for a page that is out by itself.
#[test]
fn a_site_that_asks_for_copies_still_gives_a_hidden_page_none() {
    let built = site(&[
        (".moss/config.toml", format!("{CONFIG}search_engines = false\nmarkdown = true\n")),
        ("index.md", page("title: Harbor", "Welcome.")),
        ("quiet.md", page("title: Quiet\nsearch_engines: false", "noindex-word")),
    ]);
    assert_eq!(copies(&built.output), ["index.md"]);
}

#[test]
fn an_embedded_page_is_in_the_copy_exactly_when_it_is_in_the_html() {
    let built = site(&[
        ("index.md", page("title: Harbor", "Welcome.")),
        ("host.md", page("title: Host\ndate: 2026-01-01", "Host text.\n\n![[log]]\n\n![[plan]]\n\n![[aside]]")),
        ("log.md", page("title: Log\nmembers: subscribers", "Open part.\n\n<!--members-only-->\n\nmembers-word")),
        ("plan.md", page("title: Plan\ndraft: true", "draft-word")),
        ("aside.md", page("title: Aside\nlisted: false", "unlisted-word")),
    ]);
    let (html, copy, feed) = (built.read("host/index.html"), built.read("host/index.md"), built.feed());
    assert!(copy.contains("Host text.") && copy.contains("Open part.") && copy.contains("unlisted-word"), "{copy}");
    for word in ["Open part.", "members-word", "draft-word", "unlisted-word"] {
        assert_eq!(copy.contains(word), html.contains(word), "{word}: {copy}");
        assert_eq!(feed.contains(word), html.contains(word), "{word}: {feed}");
    }
    built.assert_nowhere("members-word");
}

/// Each way to leave a note that is not for a reader, with the word it holds.
const NOTES: &[(&str, &str, &str)] = &[
    ("percent", "%%", "%%"),
    ("comment", "<!-- ", " -->"),
    ("deleted", "{--", "--}"),
    ("remark", "{>>", "<<}"),
];

#[test]
fn a_private_note_is_in_no_copy_wherever_it_stands() {
    type Around = fn(&str) -> String;
    let places: &[(&str, Around)] = &[
        ("top", |note| format!("Before {note} after.")),
        ("alone", |note| format!("Before.\n\n{note}\n\nAfter.")),
        ("callout", |note| format!("> [!note] A title\n> Inside {note} it.")),
        ("quote", |note| format!("> Quoted {note} words.")),
        ("list", |note| format!("- One {note} item\n  - Deeper {note} item")),
        ("table", |note| format!("| A | B |\n|---|---|\n| one {note} cell | two |")),
        ("grid", |note| format!(":::grid 2\nLeft {note} side.\n+++\nRight side.\n:::")),
        ("footnote", |note| format!("A claim.[^1]\n\n[^1]: Its source {note} here.")),
        ("heading", |note| format!("## A {note} heading")),
    ];
    let mut body = String::new();
    let mut words = Vec::new();
    for (place, at) in places {
        for (kind, open, close) in NOTES {
            let word = format!("private-{kind}-{place}");
            body.push_str(&format!("Public {kind} {place}.\n\n{}\n\n", at(&format!("{open}{word}{close}"))));
            words.push(word);
        }
    }
    body.push_str("```\n<!-- shown-in-code -->\n%%shown-in-code-too%%\n```\n");
    let built = site(&[
        ("index.md", page("title: Harbor", "Welcome.")),
        ("note.md", page("title: Note\ndate: 2026-01-01", &body)),
    ]);

    let copy = built.read("note/index.md");
    for (place, _) in places {
        for (kind, ..) in NOTES {
            assert!(copy.contains(&format!("Public {kind} {place}.")), "{kind} {place}: {copy}");
        }
    }
    assert!(copy.contains("shown-in-code") && copy.contains("shown-in-code-too"), "code is text: {copy}");
    let left: Vec<&String> = words.iter().filter(|word| copy.contains(word.as_str())).collect();
    assert!(left.is_empty(), "{left:?}");
    built.feed();
}

#[test]
fn a_front_matter_field_outside_the_list_is_in_no_copy() {
    let built = site(&[
        ("index.md", page("title: Harbor", "Welcome.")),
        ("note.md", page("title: Note\ndate: 2026-01-01\ndescription: A public line\nwaiting_for: invented-field-word\ntags: [tag-word]", "Open part.")),
    ]);
    let copy = built.read("note/index.md");
    assert!(copy.contains("title: Note") && copy.contains("A public line"), "{copy}");
    let front = copy.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")).expect("front matter").0;
    let known = ["title", "description", "author", "pubDate", "link", "image", "urlPrev", "urlNext"];
    for line in front.lines() {
        let key = line.split(':').next().unwrap();
        assert!(known.contains(&key), "{key}: {front}");
    }
    assert!(!copy.contains("invented-field-word") && !built.feed().contains("invented-field-word"));
}
