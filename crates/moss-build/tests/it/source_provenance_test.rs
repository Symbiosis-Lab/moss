//! Click-to-source names the file the content was written in. Every content line
//! of a site holding each embed form carries a marker naming its file and the
//! line the editor shows it on; each rendered marker must sit under the
//! `data-source-*` attributes that name that same place.

use crate::site::Site;
use scraper::{ElementRef, Html};

const FILES: [&str; 11] = [
    "index.md", "part-md.md", "part-short.md", "part-html.md", "part-nested.md", "essay.md", "notes/first.md",
    "footer.md", "part-plain.md", "books.csv", "nb.ipynb",
];

/// Typed embeds name their file on the outer element, not each row's line.
const FILE_ONLY: [&str; 3] = ["part-html.md", "books.csv", "nb.ipynb"];

fn id(file: &str) -> usize {
    FILES.iter().position(|f| *f == file).unwrap()
}

/// `template` with each `@` replaced by the marker of its line. `lines_before` is
/// what the editor does not show above the template.
fn marked(file: &str, template: &str, lines_before: usize) -> String {
    template
        .lines()
        .enumerate()
        .map(|(i, l)| l.replace('@', &format!("QQ{}x{}QQ", id(file), i + 1 + lines_before)))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// A file with a YAML frontmatter block of `fm`: the editor shows the body only.
fn with_yaml(file: &str, fm: &str, template: &str) -> String {
    format!("---\n{fm}\n---\n{}", marked(file, template, 0))
}

const HOST: &str = "\
:::hero
# Hero title @
Hero tagline @
:::

Host intro @

![[part-md]]

## Host heading A @

![[part-html]]

Host para after html @

![[part-nested]]

## Host heading B @

![[essay]]

Host para after essay @

![[essay#Method]]

Host para after section @

![[essay#^blk]]

## Host heading C @

![[part-plain]]

Host para after plain @

![[notes/]]

![[books.csv]]

Host para after csv @

![[nb.ipynb]]

> [!note] Callout title @
> Callout body
>
> ![[part-md]]

- list item @
- ![[part-short]]

Padded before @
![[part-short]]
Padded after @

## Host heading D @

Host last para @
";

fn site() -> Site {
    let csv = format!(
        "name,note\n{}",
        (0..3).map(|i| format!("row{i},QQ{}x{}QQ\n", id("books.csv"), i + 2)).collect::<String>()
    );
    let nb = format!(
        r#"{{"cells":[{{"cell_type":"markdown","metadata":{{}},"source":["Notebook cell QQ{}x1QQ"]}}],"metadata":{{}},"nbformat":4,"nbformat_minor":5}}"#,
        id("nb.ipynb")
    );
    let files: Vec<(&str, String)> = vec![
        ("index.md", with_yaml("index.md", "title: Home", HOST)),
        ("part-md.md", with_yaml("part-md.md", "partial: true", "Partial para one @\ncontinued line @\n\n## Partial heading @\n\n- partial item one @\n- partial item two @\n\nPartial para last @\n")),
        ("part-short.md", with_yaml("part-short.md", "partial: true", "Short partial @\n")),
        ("part-html.md", with_yaml("part-html.md", "partial: true", "<figure class=\"rawfig\"><svg viewBox=\"0 0 10 10\"><a href=\"/\"><text>Raw html @</text></a></svg><figcaption>Raw caption @</figcaption></figure>\n")),
        ("part-nested.md", with_yaml("part-nested.md", "partial: true", "Nested outer para @\n\n![[part-short]]\n\nNested outer after @\n")),
        // The simplified dialect is not stripped from the editor's buffer: its lines count.
        ("part-plain.md", format!("partial: true\n\n{}", marked("part-plain.md", "Plain partial @\n", 2))),
        ("essay.md", with_yaml("essay.md", "title: Essay", "Essay intro @\n\n## Method\n\nMethod para @ ^blk\n\nMore method @\n\n## Results\n\nResults para @\n")),
        ("notes/index.md", "---\ntitle: Notes\n---\nNotes folder note\n".to_string()),
        ("notes/first.md", with_yaml("notes/first.md", "title: First note\ndescription: First desc", "First note body @\n")),
        ("footer.md", marked("footer.md", "Footer text @\n", 0)),
        ("books.csv", csv),
        ("nb.ipynb", nb),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, b)| (*p, b.as_str())).collect();
    Site::new(&refs)
}

/// The file an element was written in: its nearest `data-source-file`, else the page's.
fn file_of(el: ElementRef) -> String {
    std::iter::once(el)
        .chain(el.ancestors().filter_map(ElementRef::wrap))
        .find_map(|e| e.value().attr("data-source-file").map(str::to_string))
        .unwrap_or_else(|| "index.md".to_string())
}

/// The first and last line an element names, in its own file.
fn lines_of(el: ElementRef) -> Option<(u32, u32)> {
    let attr = |n: &str| el.value().attr(n);
    if let Some(r) = attr("data-source-range") {
        let (a, b) = r.split_once('-')?;
        return Some((a.parse().ok()?, b.parse().ok()?));
    }
    let a: u32 = attr("data-source-line")?.parse().ok()?;
    Some((a, attr("data-source-end").and_then(|e| e.parse().ok()).unwrap_or(a)))
}

/// One verdict per marker found in the page: where it was written, and what the page says.
fn audit(html: &str) -> Vec<(String, u32, Result<(), String>)> {
    let doc = Html::parse_document(html);
    let mut rows = Vec::new();
    for node in doc.tree.nodes() {
        let Some(text) = node.value().as_text() else { continue };
        let Some(parent) = node.parent().and_then(ElementRef::wrap) else { continue };
        if !parent.ancestors().filter_map(ElementRef::wrap).any(|e| e.value().name() == "body") {
            continue;
        }
        let mut rest: &str = text;
        while let Some(at) = rest.find("QQ") {
            let tail = &rest[at + 2..];
            let Some((spec, after)) = tail.split_once("QQ") else { break };
            rest = after;
            let Some((f, l)) = spec.split_once('x') else { continue };
            let (Ok(f), Ok(line)) = (f.parse::<usize>(), l.parse::<u32>()) else { continue };
            let want = FILES[f];
            let got = file_of(parent);
            let verdict = if got != want {
                Err(format!("file {got}"))
            } else if FILE_ONLY.contains(&want) {
                Ok(())
            } else {
                let near = std::iter::once(parent).chain(parent.ancestors().filter_map(ElementRef::wrap)).find(|e| lines_of(*e).is_some());
                match near.map(|e| (e, lines_of(e).unwrap())) {
                    Some((e, (a, b))) if file_of(e) == want && (a..=b).contains(&line) => Ok(()),
                    Some((e, (a, b))) => Err(format!("{}:{a}-{b}", file_of(e))),
                    None => Err("no line".to_string()),
                }
            };
            rows.push((want.to_string(), line, verdict));
        }
    }
    rows
}

#[test]
fn every_marker_resolves_to_the_file_and_line_it_was_written_at() {
    let site = site();
    let rows = audit(&site.html("index.html"));
    let bad: Vec<String> = rows
        .iter()
        .filter_map(|(f, l, v)| v.as_ref().err().map(|e| format!("{f}:{l} -> {e}")))
        .collect();
    assert!(bad.is_empty(), "{} of {} markers resolve wrongly:\n{}", bad.len(), rows.len(), bad.join("\n"));
    for want in ["part-md.md", "part-html.md", "part-nested.md", "part-plain.md", "essay.md", "footer.md", "books.csv"] {
        assert!(rows.iter().any(|(f, ..)| f == want), "no marker of {want} reached the page");
    }
}

#[test]
fn a_folder_card_and_a_notebook_name_their_file() {
    let html = site().html("index.html");
    let doc = Html::parse_document(&html);
    let has = |sel: &str, file: &str| {
        doc.select(&scraper::Selector::parse(sel).unwrap()).any(|e| file_of(e) == file)
    };
    assert!(has(".moss-card, .moss-child-card, [class*=card]", "notes/first.md"), "card:\n{html}");
    assert!(has("iframe", "nb.ipynb"), "notebook iframe");
}

/// A site whose home page is `host`, beside the `parts`.
fn site_of(host: &str, parts: &[(&str, &str)]) -> Site {
    let host = format!("---\ntitle: Home\n---\n{host}");
    let mut files: Vec<(&str, &str)> = vec![("index.md", host.as_str())];
    files.extend_from_slice(parts);
    Site::new(&files)
}

#[test]
fn folder_listings_belong_to_the_editor_line_that_included_them() {
    let site = site_of(
        "\nIntro\n\n![[songs/|style:summary,sort:order]]\n\n## Between\n\n![[notes/|style:grid]]\n\n![[part]]\n\n![[empty/]]\n\n![[songs/]]![[notes/]]\n\n![[notes/]]<!-- note -->\n",
        &[
            ("songs/one.md", "---\ntitle: First\norder: 2\n---\nOne"),
            ("songs/two.md", "---\ntitle: Second\norder: 1\n---\nTwo"),
            ("notes/n.md", "# Note\n"),
            ("part.md", "---\npartial: true\n---\nBefore\n\n![[notes/|style:summary]]\n\nAfter\n"),
            ("empty/index.md", "---\ntitle: Empty\n---\n"),
        ],
    );
    let doc = Html::parse_document(&site.html("index.html"));
    let cards = scraper::Selector::parse(".moss-card").unwrap();
    let listings: Vec<_> = doc.select(&scraper::Selector::parse("[data-embed]").unwrap()).map(|listing| {
        let files = listing.select(&cards).map(|card| card.value().attr("data-source-file").unwrap()).collect::<Vec<_>>();
        (listing.value().attr("data-source-host"), files)
    }).collect();
    assert_eq!(listings, [
        (Some("4"), vec!["songs/two.md", "songs/one.md"]),
        (Some("8"), vec!["notes/n.md"]),
        (Some("10"), vec!["notes/n.md"]),
        (Some("14"), vec!["songs/two.md", "songs/one.md"]),
        (Some("14"), vec!["notes/n.md"]),
        (Some("16"), vec!["notes/n.md"]),
    ]);
    let paths = moss_build::moss_paths::MossPaths::new(&site.root);
    let output = paths.generation_dir(&paths.current_generation_id().unwrap());
    let public = std::fs::read_to_string(output.join("index.html")).unwrap();
    assert!(public.contains("<!-- note -->"));
    assert!(!public.contains("|host="));
    assert!(!public.contains("data-source-host"));
}

/// The published article of that home page, without the preview's
/// `data-source-*` attributes.
fn published(host: &str, parts: &[(&str, &str)]) -> String {
    let html = site_of(host, parts).html("index.html");
    let article = html.split("<article").nth(1).and_then(|a| a.split("</article>").next()).unwrap_or_default();
    moss_build::build::ship::strip_source_annotations(article).into_owned()
}

/// Content embedded from another note publishes the same bytes as that content written in place.
fn assert_embed_publishes_like_inline(embedded: &str, inline: &str, parts: &[(&str, &str)]) {
    let with_embed = published(embedded, parts);
    let in_place = published(inline, parts);
    assert_eq!(with_embed, in_place, "embedded:\n{embedded}\ninline:\n{inline}");
}

#[test]
fn two_embedded_picture_notes_in_a_callout_group_like_pictures_written_in_place() {
    assert_embed_publishes_like_inline(
        "> [!note] Gallery\n> Intro\n>\n> ![[pic-one]]\n>\n> ![[pic-two]]\n",
        "> [!note] Gallery\n> Intro\n>\n> ![One](one.png)\n>\n> ![Two](two.png)\n",
        &[
            ("pic-one.md", "---\npartial: true\n---\n![One](one.png)\n"),
            ("pic-two.md", "---\npartial: true\n---\n![Two](two.png)\n"),
            ("one.png", "x"),
            ("two.png", "x"),
        ],
    );
}

#[test]
fn a_list_item_embedding_a_note_that_opens_with_a_heading_publishes_like_the_heading_in_place() {
    assert_embed_publishes_like_inline(
        "- first\n- ![[heading-note]]\n- last\n",
        "- first\n- ## Heading\n\n  Body line\n- last\n",
        &[("heading-note.md", "---\npartial: true\n---\n## Heading\n\nBody line\n")],
    );
}

#[test]
fn a_tight_list_with_an_embedded_item_stays_tight() {
    assert_embed_publishes_like_inline(
        "- first\n- ![[short-note]]\n- last\n",
        "- first\n- Short note\n- last\n",
        &[("short-note.md", "---\npartial: true\n---\nShort note\n")],
    );
}

#[test]
fn a_folder_card_in_an_embedded_grid_publishes_like_the_card_in_place() {
    let grid = ":::grid 2\n- [My Folder](essays)\n+++\n- [Notes](notes)\n:::\n";
    let cards = format!("---\npartial: true\n---\n{grid}");
    let parts = [
        ("cards.md", cards.as_str()),
        ("essays/index.md", "---\ntitle: Essays\n---\nAll essays\n"),
        ("essays/first.md", "---\ntitle: First\n---\nFirst essay\n"),
        ("notes/index.md", "---\ntitle: Notes\n---\nAll notes\n"),
        ("notes/second.md", "---\ntitle: Second\n---\nSecond note\n"),
    ];
    assert!(published(grid, &parts).contains("moss-card"), "the grid written in place draws no card");
    assert_embed_publishes_like_inline("![[cards]]\n", grid, &parts);
}

#[test]
fn a_marked_photo_in_an_embedded_note_reaches_the_photography_page() {
    let parts = [
        ("shot.md", "---\npartial: true\n---\n![Sunset](one.png)\n\n<!-- photography -->\n"),
        ("one.png", "x"),
    ];
    for host in ["> [!note] Shots\n> ![Sunset](one.png)\n>\n> <!-- photography -->\n", "> [!note] Shots\n> ![[shot]]\n"] {
        let photos = site_of(host, &parts).html("photography/index.html");
        assert!(photos.contains(r#"data-title="Sunset""#), "{host}\n{photos}");
    }
}

#[test]
fn a_folder_end_block_names_its_own_file_on_every_page_it_closes() {
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\nHome\n"),
        ("essays/first.md", "---\ntitle: First\n---\nFirst essay\n"),
        ("essays/end.md", "---\npartial: true\nslot: before-article-end\n---\nThanks for reading\n"),
    ]);
    let html = site.html("essays/first/index.html");
    let doc = Html::parse_document(&html);
    let closing = doc
        .select(&scraper::Selector::parse("[data-source-file]").unwrap())
        .find(|e| e.text().any(|t| t.contains("Thanks for reading")))
        .unwrap_or_else(|| panic!("no element names the closing block's file:\n{html}"));
    assert_eq!(closing.value().attr("data-source-file"), Some("essays/end.md"));
}
