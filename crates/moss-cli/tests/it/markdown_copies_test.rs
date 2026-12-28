//! The markdown copies of a built site: which pages have one, what it holds,
//! and that all it names is there. What it must never hold is in
//! `markdown_copies_private_test`.

use super::markdown_copies_private_test::{copies, names_a_copy, page, site, site_with, Built, CONFIG};
use super::public_output_test::build;
use base64::Engine as _;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::path::Path;

const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn picture() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode(DOT).unwrap()
}

fn events(copy: &str) -> Vec<Event<'_>> {
    let body = copy.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")).map_or(copy, |(_, body)| body);
    let options = Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
    Parser::new_ext(body, options).collect()
}

/// Every address the copy links to or shows.
fn addresses(copy: &str) -> Vec<String> {
    events(copy)
        .into_iter()
        .filter_map(|event| match event {
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => Some(dest_url.to_string()),
            _ => None,
        })
        .collect()
}

/// The words a CommonMark reader shows, code and HTML left out.
fn words(copy: &str) -> String {
    let mut code = false;
    let mut out = String::new();
    for event in events(copy) {
        match event {
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            Event::Text(text) if !code => out.push_str(&text),
            Event::SoftBreak | Event::HardBreak | Event::End(_) => out.push('\n'),
            _ => {}
        }
    }
    out
}

/// The file of the built site that `address`, written in `copy`, names.
fn names_a_file(output: &Path, copy: &str, address: &str) -> bool {
    let site = url::Url::parse("https://example.com/").unwrap();
    let target = site.join(copy).unwrap().join(address).unwrap();
    if target.host_str() != site.host_str() {
        return true;
    }
    let path = percent_decode(target.path());
    let file = output.join(path.trim_start_matches('/'));
    file.is_file() || file.join("index.html").is_file()
}

fn percent_decode(path: &str) -> String {
    url::form_urlencoded::parse(path.replace('+', "%2B").as_bytes()).next().map_or_else(String::new, |(text, _)| text.into_owned())
}

fn assert_all_there(built: &Built) {
    let mut missing = Vec::new();
    for copy in copies(&built.output) {
        for address in addresses(&built.read(&copy)) {
            if !names_a_file(&built.output, &copy, &address) {
                missing.push(format!("{copy}: {address}"));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

fn built_with_files(files: &[(&str, String)], binary: &[(&str, Vec<u8>)]) -> Built {
    site_with(files, |root| {
        for (rel, bytes) in binary {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), bytes).unwrap();
        }
    })
}

#[test]
fn each_kind_of_content_reads_as_plain_markdown() {
    let body = [
        "To [[Other Page]], [words](notes/Other%20Page.md#A%20part) and [[Nowhere|lost words]].",
        "![[photo.jpg|A quay]]\n\n![A jetty](images/jetty.png)",
        "![[film.mp4]]\n\n![[old.mov]]\n\n![[song.mp3]]\n\n![[paper.pdf]]",
        "![[Other Page#A part]]",
        "![[notes/]]",
        "> [!warning] Mind the step\n> It is high.",
        ":::grid 2\nLeft side.\n+++\nRight side.\n:::",
        ":::gallery\n![One](photo.jpg)\n![Two](images/jetty.png)\n:::",
        ":::buttons\n[Go there](notes/Other%20Page.md)\n:::",
        "A claim.[^1]\n\n[^1]: Its source.",
        "- [x] done\n- [ ] to do",
        "| A | B |\n|---|---|\n| one | two |",
        "Some $x^2$ and\n\n$$\ny = 1\n$$",
        "```mermaid\ngraph TD; A-->B\n```",
        "<div class=\"own\">raw-words</div>",
        "Very ==bright== words. ^anchor",
    ]
    .join("\n\n");
    let built = built_with_files(
        &[
            ("index.md", page("title: Harbor", "Welcome.")),
            ("note.md", page("title: Note\ndate: 2026-01-01", &body)),
            ("notes/index.md", page("title: Notes\nchildren_listed: here", "")),
            ("notes/Other Page.md", page("title: Other Page\ndate: 2026-01-02", "Opening.\n\n## A part\n\nPart words.\n\n## Rest\n\nLast.")),
        ],
        &[
            ("photo.jpg", picture()),
            ("images/jetty.png", picture()),
            ("film.mp4", b"film".to_vec()),
            ("old.mov", b"film".to_vec()),
            ("song.mp3", b"song".to_vec()),
            ("paper.pdf", b"%PDF-1.4".to_vec()),
        ],
    );
    let copy = built.read("note/index.md");
    let shown = words(&copy);
    for word in [
        "lost words", "Part words.", "Mind the step", "It is high.", "Left side.", "Right side.", "Go there", "A claim.", "Its source.", "done", "to do", "one",
        "bright",
    ] {
        assert!(shown.contains(word), "{word}: {copy}");
    }
    for mark in ["[[", ":::", "%%", "==", "+++", "^anchor", "raw-words"] {
        assert!(!shown.contains(mark), "{mark}: {copy}");
    }
    assert!(copy.contains("**bright**") && copy.contains("x^2") && copy.contains("y = 1") && copy.contains("graph TD; A-->B"), "{copy}");
    assert!(copy.contains("](../notes/other-page/index.md)"), "{copy}");
    let files = addresses(&copy).join("\n");
    for file in ["film.mp4", "old.mp4", "song.mp3", "paper.pdf"] {
        assert!(files.contains(file), "{file}: {copy}");
    }
    assert_all_there(&built);
}

#[test]
fn a_copy_stands_beside_every_listed_page_and_the_html_names_it() {
    let built = built_with_files(
        &[
            ("index.md", page("title: Harbor", "Welcome to [[海边]].")),
            ("scales.html", "<!doctype html><title>Scales</title><p>Own file.</p>".to_string()),
            ("elsewhere.md", page("title: Elsewhere\nexternal_url: https://example.org/a", "Gone.")),
            ("posts/one.md", page("title: One\ndate: 2026-01-01", "First.")),
            ("posts/海边.md", page("title: 海边\ndate: 2026-01-02", "潮水退了。")),
        ],
        &[],
    );
    let found = copies(&built.output);
    assert!(found.contains(&"index.md".to_string()) && found.contains(&"posts/index.md".to_string()), "{found:?}");
    assert!(!found.iter().any(|copy| copy.starts_with("scales") || copy.starts_with("elsewhere")), "{found:?}");
    for copy in &found {
        let html = built.read(&copy.replace(".md", ".html"));
        assert!(names_a_copy(&html), "{copy}");
    }
    assert!(!names_a_copy(&built.read("scales.html")));
    let chinese = found.iter().find(|copy| built.read(copy).contains("潮水退了。")).expect("the Chinese page has a copy");
    assert!(built.read(chinese).contains("# 海边"));
    assert!(built.output.join(".nojekyll").is_file());
    assert_all_there(&built);
}

#[test]
fn the_default_follows_what_the_site_allows() {
    let cases = [
        ("", true),
        ("ai_answers = false\n", false),
        ("search_engines = false\n", false),
        ("ai_policy = 'restricted'\n", false),
        ("markdown = false\n", false),
        ("markdown = true\nsearch_engines = false\n", true),
        ("markdown = true\nai_answers = false\n", true),
        ("markdown = true\nai_policy = 'restricted'\n", true),
    ];
    for (setting, on) in cases {
        let built = built_with_files(
            &[
                (".moss/config.toml", format!("{CONFIG}{setting}")),
                ("index.md", page("title: Harbor", "Welcome.")),
                ("note.md", page("title: Note\ndate: 2026-01-01", "Words.")),
            ],
            &[],
        );
        assert_eq!(!copies(&built.output).is_empty(), on, "{setting}");
        assert_eq!(names_a_copy(&built.read("note/index.html")), on, "{setting}");
        assert!(!built.read("rss.xml").contains("source:markdown"), "{setting}");
    }
}

#[test]
fn link_and_image_are_absolute_and_left_out_without_a_site_address() {
    let note = page("title: Note\ndate: 2026-01-01\ncover: dot.png", "Words.");
    let with = built_with_files(&[("note.md", note.clone())], &[("dot.png", picture())]);
    let copy = with.read("note/index.md");
    assert!(copy.contains("\nlink: https://example.com/note/"), "{copy}");
    assert!(copy.contains("\nimage: https://example.com/"), "{copy}");

    // Built by hand: the shared helper gives every site an address, and a
    // site published to the moss host takes one from its state.
    let (root, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    for (rel, bytes) in [(".moss/config.toml", b"schema_version = 6\n[site]\nlang = 'en'\n".to_vec()), ("note.md", note.into_bytes()), ("dot.png", picture())] {
        std::fs::create_dir_all(root.path().join(rel).parent().unwrap()).unwrap();
        std::fs::write(root.path().join(rel), bytes).unwrap();
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_moss-cli"))
        .args(["build", root.path().to_str().unwrap(), "--no-plugins", "--json"])
        .env("MOSS_HOME", home.path())
        .env_remove("MOSS_SITE_URL")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let output = serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()["output"].as_str().unwrap().to_string();
    let copy = std::fs::read_to_string(Path::new(&output).join("note/index.md")).unwrap();
    assert!(copy.starts_with("---\ntitle: Note\n"), "{copy}");
    assert!(!copy.contains("\nlink:") && !copy.contains("\nimage:"), "{copy}");
}

#[test]
fn a_copy_opens_with_the_title_and_the_date_line_of_its_page() {
    let built = site(&[
        ("index.md", page("title: Harbor", "Welcome.\n\n:::hero\n# Big words\n:::")),
        ("posts/one.md", page("title: One\ndate: 2026-01-02", "First.")),
        ("posts/own.md", page("title: Own\ndate: 2026-01-03", "# Own\n\nSecond.")),
        ("posts/talk.md", page("title: Talk\ndate: 2026-01-04\nstart: 2026-05-06 19:00\nlocation: The pier\nstatus: cancelled", "Third.")),
        ("posts/host.md", page("title: Host", "Before.\n\n<iframe src=\"https://example.org/x\"></iframe>")),
        ("posts/parts.md", page("title: Parts\ndate: 2026-01-05", "# Part one\n\nFourth.\n\n![[own]]")),
    ]);
    // Each page but the home opens with the way home, above the title.
    let body = |rel: &str| {
        let after = built.read(rel).split_once("\n---\n").unwrap().1.to_string();
        if rel == "index.md" { after } else { after.strip_prefix("\n[Harbor](../../index.md)\n").expect(rel).to_string() }
    };
    assert_eq!(body("posts/one/index.md"), "\n# One\n\nJan 2, 2026\n\nFirst.\n");
    assert_eq!(body("posts/own/index.md"), "\n# Own\n\nJan 3, 2026\n\nSecond.\n");
    let parts = body("posts/parts/index.md");
    assert!(parts.starts_with("\n# Parts\n\nJan 5, 2026\n\n# Part one\n\nFourth.\n"), "{parts}");
    let talk = body("posts/talk/index.md");
    assert!(talk.contains("Cancelled") && talk.contains("The pier") && talk.contains("May 6") && !talk.contains("Jan 4"), "{talk}");
    assert!(!body("index.md").contains("# Harbor"), "a hero's heading is the page's title");
    assert_eq!(body("posts/host/index.md"), "\n# Host\n\nBefore.\n\n[Host](./)\n");
}

/// Every copy in `output` with its text.
fn texts(output: &Path) -> Vec<(String, String)> {
    copies(output).into_iter().map(|rel| { let text = std::fs::read_to_string(output.join(&rel)).unwrap(); (rel, text) }).collect()
}

#[test]
fn an_edit_changes_its_own_copy_and_the_pages_that_show_it() {
    let built = site(&[
        ("index.md", page("title: Harbor", "Welcome.")),
        ("one.md", page("title: One\ndate: 2026-01-01", "First words.")),
        ("two.md", page("title: Two\ndate: 2026-01-02", "Second.")),
        ("host.md", page("title: Host\ndate: 2026-01-03", "![[one]]")),
    ]);
    let before = texts(&built.output);
    std::fs::write(built.root.join("one.md"), page("title: One\ndate: 2026-01-01", "Edited words.")).unwrap();
    let (output, _) = build(&built.root, built.home(), true);
    let after = texts(&output);
    let changed: Vec<&str> = before.iter().zip(&after).filter(|(old, new)| old != new).map(|(old, _)| old.0.as_str()).collect();
    assert_eq!(before.len(), after.len());
    assert_eq!(changed, ["host/index.md", "one/index.md"]);
}

#[test]
fn a_deleted_page_takes_its_copy_with_it() {
    let built = site(&[("index.md", page("title: Harbor", "Welcome.")), ("two.md", page("title: Two\ndate: 2026-01-02", "Second."))]);
    assert_eq!(copies(&built.output), ["index.md", "two/index.md"]);
    std::fs::remove_file(built.root.join("two.md")).unwrap();
    let (output, _) = build(&built.root, built.home(), true);
    assert_eq!(copies(&output), ["index.md"]);
}

#[test]
fn a_count_reads_as_its_number_and_a_bar_chart_as_a_link_to_the_page() {
    let built = site(&[
        ("index.md", page("title: Harbor", "Welcome.")),
        ("programmes/index.md", page("title: Programmes", "")),
        ("programmes/sail.md", page("title: Sailing\nstatus: open", "Sail.")),
        ("programmes/row.md", page("title: Rowing\nstatus: open", "Row.")),
        ("programmes/swim.md", page("title: Swimming\nstatus: closed", "Swim.")),
        ("areas/index.md", page("title: Areas", "")),
        ("areas/northfield/index.md", page("title: Northfield", "")),
        ("areas/northfield/a.md", page("title: Pier", "A.")),
        ("areas/southmere/index.md", page("title: Southmere", "")),
        ("areas/southmere/b.md", page("title: Dock", "B.")),
        (
            "report.md",
            page(
                "title: Report",
                "Of ![[programmes/|style:count]] programmes, ![[programmes/|style:count,where:status=open]] are open.\n\n![[areas/|style:bars]]",
            ),
        ),
    ]);
    let html = built.read("report/index.html");
    assert!(html.contains("moss-count") && html.contains("moss-bars"), "{html}");
    let copy = built.read("report/index.md");
    assert!(copy.contains("Of 3 programmes, 2 are open."), "{copy}");
    for title in ["Sailing", "Rowing", "Swimming", "Northfield", "Southmere"] {
        assert!(!copy.contains(title), "{title}: {copy}");
    }
    assert!(copy.contains("[Report]("), "{copy}");
}

/// The page names in each stretch of `text` between the fences `fence1` .. `fence5`.
fn names_between_fences(text: &str, names: &[&str]) -> Vec<Vec<String>> {
    let body = text.split("fence0").nth(1).expect("the first fence");
    body.split("fence").map(|stretch| {
        let mut found: Vec<(usize, &str)> = names.iter().flat_map(|name| stretch.match_indices(name).map(move |(at, _)| (at, *name))).collect();
        found.sort();
        found.into_iter().map(|(_, name)| name.to_string()).collect()
    }).collect()
}

/// `markers` written one after another on a page, each followed by a fence word.
fn fenced(markers: &[&str]) -> String {
    let mut body = String::from("fence0");
    for (n, marker) in markers.iter().enumerate() {
        body.push_str(&format!("\n\n![[{marker}]]\n\nfence{}", n + 1));
    }
    body
}

/// What each marker of the page at `html` / `copy` lists, as the pages' names.
fn listed_at_each_marker(built: &Built, page: &str, names: &[&str]) -> (Vec<Vec<String>>, Vec<Vec<String>>) {
    let html = built.read(&format!("{page}/index.html").trim_start_matches('/'));
    let in_html = names_between_fences(html.split("<main").nth(1).expect("the page body"), names);
    (in_html, names_between_fences(&built.read(&format!("{page}/index.md").trim_start_matches('/')), names))
}

#[test]
fn the_copy_and_the_html_listing_pick_the_same_pages_at_each_marker() {
    let names = ["Postfour", "Postthree", "Posttwo", "Postone", "Articleone", "Articletwo", "Notealpha", "Notebeta"];
    let own = ["posts/|limit:1", "notes/|repeat:none", "./", "writing/|repeat:none", "posts/|when:past,limit:2,repeat:none"];
    let map = ["notes/|style:map"];
    let built = site(&[
        ("index.md", page("title: Harbor", &fenced(&own))),
        ("posts/index.md", page("title: Posts\nchildren_listed: here", "")),
        ("posts/one.md", page("title: Postone\ndate: 2026-01-01", "One.")),
        ("posts/two.md", page("title: Posttwo\ndate: 2026-01-02\nmembers: subscribers", "Two.")),
        ("posts/three.md", page("title: Postthree\ndate: 2026-01-03\ndraft: true", "Three.")),
        ("posts/four.md", page("title: Postfour\ndate: 2026-01-04", "Four.")),
        ("writing/one.md", page("title: Articleone\ndate: 2026-03-01", "A.")),
        ("writing/two.md", page("title: Articletwo\ndate: 2026-03-02", "B.")),
        ("notes/index.md", page("title: Notes\nchildren_listed: here", "")),
        ("notes/a.md", page("title: Notealpha\ndate: 2026-02-01", "A.")),
        ("notes/b.md", page("title: Notebeta\ndate: 2026-02-02", "B.")),
        ("atlas.md", page("title: Atlas\ndescription: Places", &fenced(&map))),
        ("areas/index.md", page("title: Areas", "")),
        ("areas/northfield/index.md", page("title: Northfield", "")),
        ("areas/northfield/a.md", page("title: Pier", "A.")),
        ("areas/southmere/index.md", page("title: Southmere", "")),
        ("areas/southmere/b.md", page("title: Dock", "B.")),
        ("tally.md", page("title: Tally", "Articles: ![[writing/|style:count]]\n\n![[areas/|style:bars]]")),
    ]);
    for (host, markers) in [("", &own[..]), ("atlas", &map[..])] {
        let (in_html, in_copy) = listed_at_each_marker(&built, host, &names);
        for (n, marker) in markers.iter().enumerate() {
            assert_eq!(in_copy[n], in_html[n], "{host}: ![[{marker}]]: the copy is on the left, the HTML listing on the right");
        }
    }
    let html = built.read("tally/index.html");
    let copy = built.read("tally/index.md");
    assert!(html.contains("Articles: <span class=\"moss-count\">2</span>"), "{html}");
    assert!(copy.contains("Articles: 2"), "{copy}");
    assert!(html.contains("moss-bars"), "{html}");
    assert!(copy.contains("[Tally]("), "{copy}");
    assert!(["Northfield", "Southmere"].iter().all(|name| !copy.contains(name)), "bars are a link in the copy: {copy}");
}
