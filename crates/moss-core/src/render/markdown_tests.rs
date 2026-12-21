use super::*;
use crate::ast::{parse, Document, ResolvedUrl, UrlKind};

/// Addresses as they are, except that `gone:` names a page that does not exist.
struct Host;

impl MarkdownHost for Host {
    fn link(&self, url: &Url) -> Option<String> {
        (!url.href().starts_with("gone:")).then(|| url.href().to_string())
    }
    fn file(&self, href: &str) -> String {
        href.to_string()
    }
    fn elsewhere(&self) -> String {
        "[The page](./)".to_string()
    }
    fn listing(&self, html: &str) -> Option<String> {
        html.contains("LISTING").then(|| "- [One](one/)".to_string())
    }
    fn recent(&self, _: &RecentShortcode) -> String {
        "- [New](new/)".to_string()
    }
}

fn copy(source: &str) -> String {
    blocks_to_markdown(&parse(source).blocks, &Host)
}

/// What a reader sees of the tree: the fields that only place things on a
/// page, or that the parser takes from the source's position, are dropped.
fn tree(source: &str) -> Vec<Block> {
    let mut doc: Document = parse(source);
    join_text(&mut doc);
    doc.blocks
}

/// The parser splits text at every escape; a reader sees one text.
fn join_text(doc: &mut Document) {
    fn join(inlines: &mut Vec<Inline>) {
        let mut out: Vec<Inline> = Vec::new();
        for mut inline in std::mem::take(inlines) {
            if let Inline::Link { children, .. }
            | Inline::Emphasis(children)
            | Inline::Strong(children)
            | Inline::Strikethrough(children)
            | Inline::Mark(children) = &mut inline
            {
                join(children);
            }
            match (out.last_mut(), inline) {
                (Some(Inline::Text(before)), Inline::Text(text)) => before.push_str(&text),
                (_, inline) => out.push(inline),
            }
        }
        *inlines = out;
    }
    crate::ast::inline::for_each_inline_run_mut(doc, &mut join);
}

#[test]
fn plain_markdown_printed_and_parsed_again_is_the_same_tree() {
    for source in [
        "# A title\n\nSome *words*, **more** and `code`.\n\n## Part #\n\nEnd.",
        "One line\nand the next  \nafter a break.",
        "- one\n- two\n  - inner\n  - inner two\n- three",
        "- one\n\n  second paragraph\n\n- two",
        "3. three\n4. four\n\n   more",
        "- a\n\n* b",
        "- [ ] open\n- [x] done",
        "> quoted\n>\n> - with a list\n>\n> > and a quote",
        "```rust\nfn main() {}\n```\n\n````\n```\ninside\n```\n````",
        "| A | B |\n|:--|--:|\n| one | two \\| three |\n| `a` | **b** |",
        "Term\n: First meaning\n: Second meaning\n\nOther\n: Its meaning",
        "A claim.[^1] Another.[^note]\n\n[^1]: The source.\n\n[^note]: First.\n\n    Second paragraph.",
        "Energy is $e = mc^2$ here.\n\n$$\n\\int_0^1 x\n$$",
        "---\n\nText\n\n---",
        "[words](https://example.com/a \"A title\") and [more](<a b.pdf>)",
        "***both*** and *a **b** c* and ~~gone~~",
        "# 标题\n\n中文**加粗**和*斜体*,[链接](/a/)。",
        "![A cat](cat.jpg)\n\nText ![inline](dog.png) text.",
        "Wait\\![a link](/a/)",
    ] {
        let printed = copy(source);
        assert_eq!(tree(&printed), tree(source), "\n--- source\n{source}\n--- printed\n{printed}");
        assert_eq!(copy(&printed), printed, "a copy of the copy is the copy");
    }
}

/// Every page of the snapshot sites that uses none of moss's own marks.
#[test]
fn the_fixtures_plain_pages_come_back_as_the_same_tree() {
    fn pages(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pages(&path, out);
            } else if path.extension().is_some_and(|e| e == "md") && path.components().any(|c| c.as_os_str() == "input") {
                out.push(path);
            }
        }
    }
    let sites = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../moss-build/tests/fixtures/snapshot-sites");
    let mut paths = Vec::new();
    pages(&sites, &mut paths);
    let mut compared = 0;
    for path in paths {
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        let body = text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")).map_or(text.as_str(), |(_, body)| body);
        if body.trim().is_empty() || [":::", "[[", "<", "%%", "==", "[!", "{"].iter().any(|mark| body.contains(mark)) {
            continue;
        }
        let printed = copy(body);
        assert_eq!(tree(&printed), tree(body), "\n--- {}\n{body}\n--- printed\n{printed}", path.display());
        compared += 1;
    }
    assert!(compared > 100, "only {compared} pages were plain enough to compare");
}

#[test]
fn text_that_looks_like_markup_stays_text() {
    for source in [
        "\\# not a heading",
        "1\\. not a list",
        "\\- not a list",
        "\\+ nor this",
        "\\> not a quote",
        "\\*stars\\* and \\_lines\\_ and snake_case_name",
        "2 * 3 * 4",
        "\\[brackets\\] and \\`ticks\\`",
        "\\<b> and a < b",
        "\\&amp; and AT&T",
        "from $5 to \\$10",
        "~100 and \\~\\~not gone\\~\\~",
        "back\\\\slash and C:\\dir",
        "line\n\\--- \nline",
        "\\:::grid",
    ] {
        let printed = copy(source);
        assert_eq!(tree(&printed), tree(source), "\n--- source\n{source}\n--- printed\n{printed}");
    }
}

#[test]
fn each_moss_block_has_its_plain_form() {
    for (source, expected) in [
        ("> [!warning] Mind *it*\n> The gap.", "> **Mind it**\n>\n> The gap.\n"),
        ("> [!tip]\n> Yes.", "> **Tip**\n>\n> Yes.\n"),
        ("a ==bright== word", "a **bright** word\n"),
        (":::buttons\n[Go](/go/)\n[Stay](gone:stay)\n:::", "- [Go](/go/)\n- Stay\n"),
        (":::grid 2\nLeft.\n+++\nRight.\n:::", "Left.\n\nRight.\n"),
        (":::gallery\n![One](a.jpg)\n![Two](b.jpg)\n:::", "![One](a.jpg)\n\n![Two](b.jpg)\n"),
        (":::recent\n:::", "- [New](new/)\n"),
        (":::subscribe\n:::", "[The page](./)\n"),
        ("Words with [a page](gone:page) in them.", "Words with a page in them.\n"),
        ("```mermaid\ngraph TD\n```", "```mermaid\ngraph TD\n```\n"),
    ] {
        assert_eq!(copy(source), expected, "{source}");
    }
}

#[test]
fn a_block_id_ending_a_callout_line_is_not_text_in_the_copy() {
    assert_eq!(copy("> [!note]\n> text ^id\n"), "> **Note**\n>\n> text\n");
}

#[test]
fn raw_html_and_comments_never_pass() {
    assert_eq!(copy("Before <!-- secret --> after."), "Before  after.\n");
    assert_eq!(copy("Before.\n\n<!-- secret -->\n\nAfter."), "Before.\n\nAfter.\n");
    assert_eq!(copy("One<br>two"), "One  \ntwo\n");
    assert_eq!(copy("<div class=\"x\">\n\nWords.\n\n</div>"), "Words.\n");
    assert_eq!(copy("<style>.a { color: red }</style>\n\nWords."), "Words.\n");
    let shown = copy("<p>secret</p>\n\n<iframe src=\"x\"></iframe>\n\nWords.");
    assert_eq!(shown, "[The page](./)\n\nWords.\n", "two in a row are one line");
}

#[test]
fn an_embedded_file_is_a_link_to_it() {
    let embed = Embedded { href: "/films/talk (1).mp4".into(), label: "The talk".into(), html: "<video secret>".into() };
    assert_eq!(blocks_to_markdown(&[Block::Embed(embed.clone())], &Host), "[The talk](</films/talk (1).mp4>)\n");
    assert_eq!(
        blocks_to_markdown(&[Block::Paragraph(vec![Inline::Text("See ".into()), Inline::Embed(embed)])], &Host),
        "See [The talk](</films/talk (1).mp4>)\n"
    );
}

#[test]
fn a_card_is_linked_by_its_heading() {
    let url = Url::Resolved(ResolvedUrl::new("/film/", UrlKind::Internal));
    let children = parse("![Poster](p.jpg)\n\n### The film\n\nA night at sea.").blocks;
    assert_eq!(
        blocks_to_markdown(&[Block::LinkCard { url, children }], &Host),
        "![Poster](p.jpg)\n\n### [The film](/film/)\n\nA night at sea.\n"
    );
}

#[test]
fn a_caption_is_printed_once() {
    assert_eq!(copy("![A cat](cat.jpg)"), "![A cat](cat.jpg)\n");
    assert_eq!(copy("![A cat](cat.jpg)\n*Asleep*"), "![A cat](cat.jpg)\n*Asleep*\n");
}
