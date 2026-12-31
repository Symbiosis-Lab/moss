use super::*;
use crate::ast::parser::parse;
use crate::content_graph::ContentGraphBuilder;

fn graph_with(paths: &[&str]) -> crate::content_graph::ContentGraph {
    let mut b = ContentGraphBuilder::new();
    for p in paths {
        b.add_file(p, p);
    }
    b.build()
}

// -----------------------------------------------------------------
// Single-shot resolve_urls behavior
// -----------------------------------------------------------------

#[test]
fn resolves_standard_markdown_link_to_internal() {
    let mut doc = parse("[文字](文字.md)");
    let graph = graph_with(&["index.md", "文字/文字.md"]);
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].target_path, "文字/文字.md");
    assert_eq!(outgoing[0].display_text, "文字");
    assert_eq!(outgoing[0].link_type, LinkType::Standard);

    // The visitor emits a `moss-resolved:` sentinel for internal links
    // (Url::Unresolved) so moss-build's host classifier can decode it via
    // page_map.
    // The renderer doesn't see this state — the host's
    // `classify_url` pass replaces Unresolved before render.
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link { url, .. } => {
                assert!(url.is_unresolved(), "expected sentinel, got: {url:?}");
                match url {
                    Url::Unresolved(s) => assert_eq!(s, "moss-resolved:文字/文字.md"),
                    Url::Resolved(_) => unreachable!(),
                }
            }
            _ => panic!("expected Link"),
        },
        _ => panic!("expected Paragraph"),
    }
}

// Obsidian (wikilinks off) writes a percent-encoded destination for a path
// with a space or non-ASCII character: `[x](my%20note.md)` for a file
// literally named "my note.md". Verifies whether the real render path
// resolves it — an audit claimed it doesn't decode before the graph lookup.
#[test]
fn percent_encoded_link_destination_resolves() {
    let mut doc = parse("[x](my%20note.md)");
    let graph = graph_with(&["index.md", "my note.md"]);
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    assert_eq!(outgoing.len(), 1, "percent-encoded destination should resolve like the real file");
    assert_eq!(outgoing[0].target_path, "my note.md");
}

// A filename that literally contains a `%` must keep resolving by its raw
// name — decoding must be a fallback tried only after the raw form misses,
// never applied unconditionally.
#[test]
fn literal_percent_in_filename_still_resolves() {
    let mut doc = parse("[x](100%.png)");
    let graph = graph_with(&["index.md", "100%.png"]);
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    assert_eq!(outgoing.len(), 1, "a literal % filename should resolve by its raw name");
    assert_eq!(outgoing[0].target_path, "100%.png");
}

#[test]
fn passes_through_external_link() {
    let mut doc = parse("[ex](https://example.com)");
    let graph = graph_with(&["index.md"]);
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    assert!(outgoing.is_empty());
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link { url, .. } => {
                let Url::Resolved(r) = url else {
                    panic!("expected Resolved, got {url:?}")
                };
                assert_eq!(r.kind, UrlKind::External);
                assert_eq!(r.href, "https://example.com");
            }
            _ => panic!("expected Link"),
        },
        _ => panic!("expected Paragraph"),
    }
}

#[test]
fn classifies_anchor_link() {
    let mut doc = parse("[top](#top)");
    let graph = graph_with(&["index.md"]);
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    assert!(outgoing.is_empty());
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link { url, .. } => {
                let Url::Resolved(r) = url else {
                    panic!("expected Resolved, got {url:?}")
                };
                assert_eq!(r.kind, UrlKind::Anchor);
                assert_eq!(r.href, "#top");
            }
            _ => panic!("expected Link"),
        },
        _ => panic!("expected Paragraph"),
    }
}

#[test]
fn classifies_mailto() {
    let mut doc = parse("[Mail](mailto:test@example.com)");
    let graph = graph_with(&["index.md"]);
    let _ = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link { url, .. } => {
                let Url::Resolved(r) = url else {
                    panic!("expected Resolved, got {url:?}")
                };
                assert_eq!(r.kind, UrlKind::Mailto);
                assert_eq!(r.href, "mailto:test@example.com");
            }
            _ => panic!("expected Link"),
        },
        _ => panic!("expected Paragraph"),
    }
}

#[test]
fn an_email_autolink_is_not_an_unresolved_target() {
    let mut doc = parse("<name@example.org>");
    let graph = graph_with(&["index.md"]);
    let diagnostics = resolve_urls(&mut doc, &graph, "index.md").diagnostics;
    assert!(
        !diagnostics
            .iter()
            .any(|d| d.message.contains("Unresolved link target")),
        "unexpected diagnostics: {diagnostics:?}"
    );
}

#[test]
fn resolves_bare_filename_image_against_graph() {
    let mut doc = parse("![My Photo](photo.jpg)");
    let mut b = ContentGraphBuilder::new();
    b.add_file("assets/photo.jpg", "photo");
    let graph = b.build();
    let outgoing = resolve_urls(&mut doc, &graph, "articles/post.md").outgoing;

    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].target_path, "assets/photo.jpg");
    assert_eq!(outgoing[0].display_text, "My Photo");
    assert_eq!(outgoing[0].link_type, LinkType::Standard);

    // Image src rewritten to relative asset path.
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Image { src, .. } => {
                let Url::Resolved(r) = src else {
                    panic!("expected Resolved, got {src:?}")
                };
                assert_eq!(r.href, "/assets/photo.jpg");
                assert_eq!(r.kind, UrlKind::Asset);
            }
            Inline::Link {
                children: link_kids,
                ..
            } => {
                // pulldown-cmark may wrap an image-only paragraph in a
                // figure or other structure depending on detection;
                // accept either the direct image or one-level
                // deeper.
                if let Some(Inline::Image { src, .. }) = link_kids.first() {
                    let Url::Resolved(r) = src else {
                        panic!("expected Resolved, got {src:?}")
                    };
                    assert_eq!(r.href, "/assets/photo.jpg");
                }
            }
            _ => panic!("expected Image, got {children:?}"),
        },
        Block::Figure { image, .. } => {
            // An image-only paragraph may parse as Block::Figure directly.
            if let Inline::Image { src, .. } = image {
                let Url::Resolved(r) = src else {
                    panic!("expected Resolved, got {src:?}")
                };
                assert_eq!(r.href, "/assets/photo.jpg");
            }
        }
        _ => panic!("expected Paragraph or Figure, got {:?}", doc.blocks[0]),
    }
}

#[test]
fn does_not_resolve_url_inside_code_block() {
    // visit_urls_mut never descends into Block::CodeBlock, so the
    // visitor never sees URLs in code fences.
    let mut doc = parse("```\n[link](inside.md)\n```\n");
    let graph = graph_with(&["index.md", "inside.md"]);
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    assert!(
        outgoing.is_empty(),
        "code block content must not produce OutgoingLink"
    );
}

#[test]
fn fragment_preserved_on_internal_link() {
    let mut doc = parse("[x](文字/文字.md#sec)");
    let graph = graph_with(&["index.md", "文字/文字.md"]);
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].target_path, "文字/文字.md");

    // Sentinel emit: suffix concatenated verbatim after the resolved path.
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link { url, .. } => match url {
                Url::Unresolved(s) => assert_eq!(s, "moss-resolved:文字/文字.md#sec"),
                Url::Resolved(r) => panic!("expected sentinel, got Resolved({r:?})"),
            },
            _ => panic!("expected Link"),
        },
        _ => panic!("expected Paragraph"),
    }
}

#[test]
fn query_string_preserved_on_internal_link() {
    let mut b = ContentGraphBuilder::new();
    b.add_file("index.md", "x");
    b.add_file("assets/scale-compare.html", "h");
    let graph = b.build();

    let mut doc = parse("[demo](scale-compare.html?a=major_pent&r=major_pent%3AD)");
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    assert_eq!(outgoing.len(), 1);
    assert_eq!(outgoing[0].target_path, "assets/scale-compare.html");

    // Sentinel emit: suffix concatenated verbatim after the resolved path.
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link { url, .. } => match url {
                Url::Unresolved(s) => assert_eq!(
                    s,
                    "moss-resolved:assets/scale-compare.html?a=major_pent&r=major_pent%3AD"
                ),
                Url::Resolved(r) => panic!("expected sentinel, got Resolved({r:?})"),
            },
            _ => panic!("expected Link"),
        },
        _ => panic!("expected Paragraph"),
    }
}

// -----------------------------------------------------------------
// OutgoingLink + sentinel-shape coverage
// -----------------------------------------------------------------
//
// The visitor emits a `moss-resolved:<path>` sentinel for internal links,
// pinned by the per-test sentinel assertions below.

#[test]
fn standard_markdown_link_emits_sentinel() {
    let source = "index.md";
    let content = "[文字](文字.md)";
    let graph = graph_with(&["index.md", "文字/文字.md"]);

    let mut doc = parse(content);
    let visitor = resolve_urls(&mut doc, &graph, source).outgoing;

    assert_eq!(visitor.len(), 1);
    assert_eq!(visitor[0].target_path, "文字/文字.md");
    assert_eq!(visitor[0].display_text, "文字");
    assert_eq!(visitor[0].link_type, LinkType::Standard);
    // The sentinel shape is what `classify_url` in moss-build
    // expects to decode via `page_map` / `external_url_map`.
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link {
                url: Url::Unresolved(s),
                ..
            } => {
                assert_eq!(s, "moss-resolved:文字/文字.md");
            }
            _ => panic!("expected Url::Unresolved sentinel, got {:?}", children[0]),
        },
        _ => panic!("expected Paragraph"),
    }
}

#[test]
fn root_address_of_a_page_source_resolves_to_exactly_that_file() {
    // From a zh-hans page, `/notes/a.md` still means the root file, not the
    // language copy a bare `notes/a.md` would be scoped to.
    let graph = graph_with(&["zh-hans/index.md", "notes/a.md", "zh-hans/notes/a.md", "notes/b.csv", "notes/d.mdown"]);
    let mut doc = parse("[a](/notes/a.md#top) [b](/notes/b.csv) [c](/notes/missing.md) [d](/notes/d.mdown)");
    let found = resolve_urls(&mut doc, &graph, "zh-hans/index.md");
    let targets: Vec<_> = found.outgoing.iter().map(|o| o.target_path.as_str()).collect();
    assert_eq!(targets, ["notes/a.md", "notes/d.mdown"]);
    let Block::Paragraph(children) = &doc.blocks[0] else { panic!("expected Paragraph") };
    let urls: Vec<_> = children
        .iter()
        .filter_map(|i| match i {
            Inline::Link { url: Url::Unresolved(s), .. } => Some(s.clone()),
            Inline::Link { url: Url::Resolved(r), .. } => Some(r.href.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(urls, ["moss-resolved:notes/a.md#top", "/notes/b.csv", "/notes/missing.md", "moss-resolved:notes/d.mdown"]);
}

#[test]
fn multiple_links_one_line_emit_sentinels() {
    let source = "index.md";
    let content = "[a](foo.md) and [b](bar.md)";
    let graph = graph_with(&["index.md", "foo.md", "bar.md"]);

    let mut doc = parse(content);
    let visitor = resolve_urls(&mut doc, &graph, source).outgoing;

    assert_eq!(visitor.len(), 2);
    assert_eq!(visitor[0].target_path, "foo.md");
    assert_eq!(visitor[1].target_path, "bar.md");
}

#[test]
fn external_links_no_outgoing() {
    let source = "index.md";
    let content = "[ext](https://example.com) [anchor](#top) [mail](mailto:a@b)";
    let graph = graph_with(&["index.md"]);

    let mut doc = parse(content);
    let visitor = resolve_urls(&mut doc, &graph, source).outgoing;

    assert!(visitor.is_empty());
}

#[test]
fn unresolved_link_no_outgoing() {
    let source = "index.md";
    let content = "[missing](missing.md)";
    let graph = graph_with(&["index.md"]);

    let mut doc = parse(content);
    let visitor = resolve_urls(&mut doc, &graph, source).outgoing;

    assert!(visitor.is_empty());
    // The unresolved URL stays as-is (no sentinel) but is marked
    // Url::Resolved so the renderer's invariant holds.
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link { url, .. } => {
                let Url::Resolved(r) = url else {
                    panic!("expected Resolved, got {url:?}")
                };
                assert_eq!(r.href, "missing.md");
                assert_eq!(r.kind, UrlKind::Internal);
            }
            _ => panic!("expected Link"),
        },
        _ => panic!("expected Paragraph"),
    }
}

#[test]
fn code_block_urls_not_visited() {
    let source = "index.md";
    let content =
        "Before\n\n```\n[link](inside.md)\n![](photo.jpg)\n```\n\nAfter [link](inside.md).";
    let mut b = ContentGraphBuilder::new();
    b.add_file("index.md", "x");
    b.add_file("inside.md", "i");
    b.add_file("assets/photo.jpg", "p");
    let graph = b.build();

    let mut doc = parse(content);
    let visitor = resolve_urls(&mut doc, &graph, source).outgoing;

    // Only the trailing `[link](inside.md)` (outside the fence) emits
    // an OutgoingLink. URLs inside `Block::CodeBlock` are not visited.
    assert_eq!(visitor.len(), 1);
    assert_eq!(visitor[0].target_path, "inside.md");
}

#[test]
fn query_and_fragment_sentinel_shape() {
    let source = "index.md";
    let content = "[d](app.html?x=1#sec)";
    let mut b = ContentGraphBuilder::new();
    b.add_file("index.md", "x");
    b.add_file("assets/app.html", "h");
    let graph = b.build();

    let mut doc = parse(content);
    let visitor = resolve_urls(&mut doc, &graph, source).outgoing;

    assert_eq!(visitor.len(), 1);
    assert_eq!(visitor[0].target_path, "assets/app.html");
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link {
                url: Url::Unresolved(s),
                ..
            } => {
                assert_eq!(s, "moss-resolved:assets/app.html?x=1#sec");
            }
            _ => panic!("expected sentinel, got {:?}", children[0]),
        },
        _ => panic!("expected Paragraph"),
    }
}

#[test]
fn link_wrapping_image_target_path() {
    // Shape produced by `[![[image.png]]](target.html?q)` after the
    // wikilinks pass rewrites the embed to `![alt](path)`.
    // display_text is the parsed plain text (alt text), which has no
    // production consumer; the load-bearing fields are target_path and
    // link_type.
    //
    // The image resolver also resolves separator-path image references
    // through the graph and emits an OutgoingLink for the dependency edge,
    // so this test expects TWO OutgoingLink entries:
    //   [0] — image: assets/scale-compare.png (image resolver)
    //   [1] — link: assets/scale-compare.html (link resolver)
    // The href for the image is "assets/scale-compare.png" from index.md root.
    let source = "index.md";
    let content = "[![scale-compare](assets/scale-compare.png)](scale-compare.html?a=major_pent&r=major_pent%3AD)";
    let mut b = ContentGraphBuilder::new();
    b.add_file("index.md", "x");
    b.add_file("assets/scale-compare.html", "h");
    b.add_file("assets/scale-compare.png", "p");
    let graph = b.build();

    let mut doc = parse(content);
    let visitor = resolve_urls(&mut doc, &graph, source).outgoing;

    // The image resolver emits the dependency edge; the link resolver emits the link.
    assert_eq!(
        visitor.len(),
        2,
        "expected image + link OutgoingLinks, got: {visitor:?}"
    );
    // Find the link entry by target (order: phase 1 image first, then phase 2 link).
    let link_entry = visitor
        .iter()
        .find(|o| o.target_path == "assets/scale-compare.html")
        .expect("OutgoingLink for scale-compare.html not found");
    assert_eq!(link_entry.link_type, LinkType::Standard);
    assert_eq!(link_entry.display_text, "scale-compare");
    // Image dependency edge also present.
    assert!(
        visitor
            .iter()
            .any(|o| o.target_path == "assets/scale-compare.png"),
        "OutgoingLink for scale-compare.png not found"
    );
}

// -----------------------------------------------------------------
// Edge cases
// -----------------------------------------------------------------

#[test]
fn pipe_bearing_image_url_is_missing() {
    // In `![](...)` the `|` is part of the file name, unlike `![[photo.jpg|contain]]`.
    let mut doc = parse("![alt](photo.jpg|contain)");
    let mut b = ContentGraphBuilder::new();
    b.add_file("assets/photo.jpg", "p");
    let graph = b.build();
    let found = resolve_urls(&mut doc, &graph, "articles/post.md");

    assert!(found.outgoing.is_empty());
    assert!(found.diagnostics.iter().any(|d| d.kind == DiagnosticKind::MissingAsset));
}

#[test]
fn idempotent_on_already_resolved_url() {
    // If the document already carries Resolved URLs (e.g. a previous
    // pass ran), the visitor should not double-process. Single
    // invocation should produce the SAME state.
    let mut doc = parse("[文字](文字.md)");
    let graph = graph_with(&["index.md", "文字/文字.md"]);
    let outgoing1 = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    let outgoing2 = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    // After the first pass everything is Resolved; the second pass
    // produces no new OutgoingLink entries.
    assert!(
        outgoing2.is_empty(),
        "idempotency violated: {:?}",
        outgoing2
    );
    assert_eq!(outgoing1.len(), 1);
}

#[test]
fn absolute_path_passes_through() {
    let mut doc = parse("[abs](/about.html)");
    let graph = graph_with(&["index.md", "about.html"]);
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    // Absolute paths bypass the graph (mirrors markdown_links).
    assert!(outgoing.is_empty());
    match &doc.blocks[0] {
        Block::Paragraph(children) => match &children[0] {
            Inline::Link { url, .. } => {
                let Url::Resolved(r) = url else {
                    panic!("expected Resolved, got {url:?}")
                };
                assert_eq!(r.href, "/about.html");
            }
            _ => panic!("expected Link"),
        },
        _ => panic!("expected Paragraph"),
    }
}

// -----------------------------------------------------------------
// Hero / Gallery shortcode image resolution
// -----------------------------------------------------------------
//
// Regression coverage for a real site's home hero regression
// (2026-05-29): `:::hero` with a body-image fallback `![[hero.jpg]]`
// (or `image=hero.jpg` attribute) stores the wikilink target as a
// `Url::Unresolved("hero.jpg")` on `HeroShortcode::image`. Before the
// fix, `walk_images_in_shortcode`'s Hero arm explicitly skipped that
// field, deferring to `classify_remaining_urls` — but the fallback
// classifier only assigns a `UrlKind`, never consulting the
// ContentGraph. Result: the renderer emitted `<img src="hero.jpg">`
// instead of the depth-correct `assets/hero.jpg`. The fix routes
// `args.image` (Hero) and `item.src` (Gallery) through the same
// bare-filename graph lookup that `Inline::Image` already uses.

fn extract_hero_image_href(doc: &Document) -> Option<String> {
    for block in &doc.blocks {
        if let Block::Shortcode(Shortcode::Hero(args)) = block {
            if let Some(Url::Resolved(r)) = &args.image {
                return Some(r.href.clone());
            }
            return None;
        }
    }
    None
}

#[test]
fn hero_body_wikilink_resolves_against_graph_at_depth_0() {
    // The home page shape: `:::hero` with `![[hero.jpg]]`
    // wikilink as the body-image fallback. The asset lives at
    // `assets/hero.jpg` on disk, so the emitted href is that file's pinned
    // URL — not the bare wikilink target.
    let mut doc = parse(":::hero\n![[hero.jpg]]\n# Welcome\n:::\n");
    let mut b = ContentGraphBuilder::new();
    b.add_file("index.md", "home");
    b.add_file("assets/hero.jpg", "hero");
    let graph = b.build();
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    let href = extract_hero_image_href(&doc).expect("hero image must be Resolved");
    assert_eq!(
        href, "/assets/hero.jpg",
        "hero body-wikilink must resolve to the asset's pinned URL, got {href:?}"
    );
    // OutgoingLink registers the discovered dependency edge.
    assert!(
        outgoing.iter().any(|o| o.target_path == "assets/hero.jpg"),
        "expected OutgoingLink to assets/hero.jpg, got {outgoing:?}"
    );
}

#[test]
fn hero_extra_images_resolve_against_graph_like_the_primary() {
    // Multi-image hero: every extra slide resolves through the content
    // graph exactly like the primary and registers a dependency edge —
    // review finding on 06585a7cd (the home-hero regression class,
    // re-introduced per slide).
    let mut doc = parse(":::hero\n![[hero.jpg]]\n![[second.jpg]]\n# Welcome\n:::\n");
    let mut b = ContentGraphBuilder::new();
    b.add_file("index.md", "home");
    b.add_file("assets/hero.jpg", "hero");
    b.add_file("assets/second.jpg", "second");
    let graph = b.build();
    let outgoing = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    let extras: Vec<String> = doc
        .blocks
        .iter()
        .find_map(|blk| match blk {
            Block::Shortcode(Shortcode::Hero(h)) => Some(
                h.extra_images
                    .iter()
                    .map(|u| match u {
                        Url::Resolved(r) => r.href.clone(),
                        Url::Unresolved(s) => format!("UNRESOLVED:{s}"),
                    })
                    .collect(),
            ),
            _ => None,
        })
        .expect("hero present");
    assert_eq!(extras, vec!["/assets/second.jpg".to_string()], "{extras:?}");
    assert!(
        outgoing
            .iter()
            .any(|o| o.target_path == "assets/second.jpg"),
        "expected OutgoingLink to assets/second.jpg, got {outgoing:?}"
    );
}

#[test]
fn hero_body_wikilink_href_does_not_depend_on_referencing_depth() {
    // The same asset, referenced from a note one directory deep, emits the
    // SAME href as from the home page. Before the pinned-URL rule this test
    // asserted `../assets/hero.jpg` — a source-relative path that a later
    // string pass had to patch again (the referencing page is served at
    // `/articles/post/`, one level deeper than `articles/post.md`, so `../`
    // pointed at `/articles/assets/`). Depth is now structurally out of the
    // answer instead of being compensated for.
    let mut doc = parse(":::hero\n![[hero.jpg]]\n:::\n");
    let mut b = ContentGraphBuilder::new();
    b.add_file("articles/post.md", "post");
    b.add_file("index.md", "home");
    b.add_file("assets/hero.jpg", "hero");
    let graph = b.build();
    let _ = resolve_urls(&mut doc, &graph, "articles/post.md").outgoing;
    let deep = extract_hero_image_href(&doc).expect("hero image must be Resolved");

    let mut doc_root = parse(":::hero\n![[hero.jpg]]\n:::\n");
    let _ = resolve_urls(&mut doc_root, &graph, "index.md").outgoing;
    let root = extract_hero_image_href(&doc_root).expect("hero image must be Resolved");

    assert_eq!(deep, "/assets/hero.jpg", "got {deep:?}");
    assert_eq!(deep, root, "depth must not change the emitted href");
}

#[test]
fn hero_unresolved_wikilink_passes_through() {
    // If the wikilink target isn't in the graph, leave the URL as
    // the author wrote it (Resolved Asset kind, so the renderer
    // invariant holds). Mirrors `unresolved_bare_filename_passes_through`.
    let mut doc = parse(":::hero\n![[missing.jpg]]\n:::\n");
    let graph = graph_with(&["index.md"]);
    let _ = resolve_urls(&mut doc, &graph, "index.md").outgoing;

    let href = extract_hero_image_href(&doc).expect("hero image must be Resolved");
    assert_eq!(href, "missing.jpg");
}

// -----------------------------------------------------------------
// Wikilink #fragment slugging (keystone bug fix)
//
// Authored `[[Page#Heading]]` wikilinks must resolve to a SLUGGED
// fragment so the emitted href matches the rendered heading id
// (`<h2 id="getting-started">`). Regular markdown links `[x](page#frag)`
// stay RAW (a markdown link is a literal URL). The discriminator is
// `Inline::Link::is_wikilink`, which `parse()` sets for `[[…]]` syntax
// (ENABLE_WIKILINKS). Block refs (`#^id`) keep the id raw minus the
// caret, mirroring `wikilink_dispatch::build_anchor`.
// -----------------------------------------------------------------

/// Pull the resolved Url string out of the first Link inline in the
/// first paragraph. Works for both `Url::Unresolved` (sentinel) and
/// `Url::Resolved` (anchor / external) variants.
fn first_link_href(doc: &Document) -> String {
    match &doc.blocks[0] {
        Block::Paragraph(children) => {
            let link = children
                .iter()
                .find(|i| matches!(i, Inline::Link { .. }))
                .expect("expected an Inline::Link");
            match link {
                Inline::Link { url, .. } => match url {
                    Url::Unresolved(s) => s.clone(),
                    Url::Resolved(r) => r.href.clone(),
                },
                _ => unreachable!(),
            }
        }
        other => panic!("expected Paragraph, got {other:?}"),
    }
}

#[test]
fn wikilink_cross_page_fragment_is_slugged() {
    // `[[other#Getting Started]]` → sentinel `moss-resolved:other.md#getting-started`.
    let mut doc = parse("[[other#Getting Started]]");
    let graph = graph_with(&["index.md", "other.md"]);
    let _ = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    assert_eq!(
        first_link_href(&doc),
        "moss-resolved:other.md#getting-started"
    );
}

#[test]
fn wikilink_same_page_fragment_is_slugged() {
    // Same-page `[[#Local Section]]` → bare anchor `#local-section`,
    // no `moss-resolved:` prefix (the path part is empty).
    let mut doc = parse("[[#Local Section]]");
    let graph = graph_with(&["index.md"]);
    let _ = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    assert_eq!(first_link_href(&doc), "#local-section");
}

#[test]
fn markdown_link_fragment_stays_raw_not_slugged() {
    // Regression guard for the design decision: a NON-wikilink markdown
    // link keeps its fragment RAW (case intact, no slugging). This MUST
    // still hold after the wikilink fix. (CommonMark forbids spaces in a
    // bare link destination, so we use a case-bearing fragment to make
    // the raw-vs-slug distinction observable: raw `#GettingStarted`
    // would slug to `#gettingstarted`.)
    let mut doc = parse("[x](other#GettingStarted)");
    let graph = graph_with(&["index.md", "other.md"]);
    let _ = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    assert_eq!(
        first_link_href(&doc),
        "moss-resolved:other.md#GettingStarted"
    );
}

#[test]
fn wikilink_block_ref_keeps_id_raw() {
    // Block refs (`#^id`) strip the caret but keep the id RAW (no slug),
    // mirroring `wikilink_dispatch::build_anchor`. Use space + uppercase
    // so slugging would be observably different.
    let mut doc = parse("[[other#^Block Id]]");
    let graph = graph_with(&["index.md", "other.md"]);
    let _ = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    let href = first_link_href(&doc);
    assert!(
        href.contains("#Block Id"),
        "expected raw block-ref, got: {href}"
    );
    assert!(!href.contains("#block-id"), "block-ref was slugged: {href}");
}

#[test]
fn wikilink_cjk_fragment_preserved() {
    // CJK characters are preserved by obsidian_heading_anchor.
    let mut doc = parse("[[other#中文标题]]");
    let graph = graph_with(&["index.md", "other.md"]);
    let _ = resolve_urls(&mut doc, &graph, "index.md").outgoing;
    assert_eq!(first_link_href(&doc), "moss-resolved:other.md#中文标题");
}

#[test]
fn slug_wikilink_suffix_preserves_query() {
    // A `?query#frag` suffix: only the `#frag` is slugged; the query
    // passes through untouched.
    assert_eq!(slug_wikilink_suffix("?a=1#My Heading"), "?a=1#my-heading");
    // Query-only suffix is untouched.
    assert_eq!(slug_wikilink_suffix("?a=1"), "?a=1");
    // Fragment-only suffix is slugged.
    assert_eq!(slug_wikilink_suffix("#My Heading"), "#my-heading");
    // Block ref keeps id raw (caret stripped).
    assert_eq!(slug_wikilink_suffix("#^Block Id"), "#Block Id");
}

// -----------------------------------------------------------------
// Routing tests for resolve_asset_url
//
// resolve_asset_url asks the one resolver (resolve_file_target over
// ContentGraph::resolve_path) which file an image names and emits that file's
// pinned, root-absolute URL, whatever the spelling. These tests cover:
//   - a path with no file where it is written, found by partial-path search;
//   - a `/`-rooted path, which names the file at that path from the site
//     root, and is otherwise searched for like any other path;
//   - a path in other letter case, emitted in the file's real case;
//   - a bare file name, found by name search.
// -----------------------------------------------------------------

/// Test seam: build a `Url::Unresolved(raw)`, run it through `resolve_asset_url`,
/// and return the resolved `href` string. The `graph` is built with
/// `ContentGraph::from_paths`.
fn resolve_image_src(
    raw: &str,
    source_path: &str,
    graph: &crate::content_graph::ContentGraph,
) -> String {
    let mut url = Url::Unresolved(raw.to_string());
    let mut found = UrlResolution::default();
    resolve_asset_url(&mut url, "", graph, source_path, &mut found);
    match url {
        Url::Resolved(r) => r.href,
        Url::Unresolved(s) => s,
    }
}

#[test]
fn image_separator_fallback_rebases_to_root() {
    // The 404 bug: `./assets/Summit2099.jpg` authored in `News/post.md` is
    // not adjacent (no `News/assets/` dir). Old code passed it verbatim →
    // 404. The engine rebases to the real file (SeparatorFallback → root
    // `assets/Summit2099.jpg`) and that file's pinned URL is emitted. The two
    // downstream `../` compensations this used to need — one from the source
    // directory, one more for pretty-URL nesting, added by a later string pass
    // — have nothing left to compensate for.
    let graph = graph_with(&["assets/Summit2099.jpg", "News/post.md"]);
    assert_eq!(
        resolve_image_src("./assets/Summit2099.jpg", "News/post.md", &graph),
        "/assets/Summit2099.jpg"
    );
}

#[test]
fn image_under_a_stale_non_latin_folder_is_found_by_name_and_a_missing_one_is_left_alone() {
    // The editor drops its mark from a picture the build finds; this is the build's side of that.
    let graph = graph_with(&["圖片/頭像.png", "關於/index.md"]);
    assert_eq!(
        resolve_image_src("舊資料夾/頭像.png", "關於/index.md", &graph),
        "/%E5%9C%96%E7%89%87/%E9%A0%AD%E5%83%8F.png"
    );
    assert_eq!(resolve_image_src("舊資料夾/不存在.png", "關於/index.md", &graph), "舊資料夾/不存在.png");
}

#[test]
fn image_with_a_query_or_fragment_resolves_the_file_and_keeps_the_suffix() {
    let graph = graph_with(&["photos/photo.jpg", "News/post.md"]);
    for suffix in ["?v=2", "#top", "?v=2#top"] {
        let mut url = Url::Unresolved(format!("photo.jpg{suffix}"));
        let mut found = UrlResolution::default();
        resolve_asset_url(&mut url, "", &graph, "News/post.md", &mut found);
        assert!(found.diagnostics.is_empty(), "{suffix}: {:?}", found.diagnostics);
        assert_eq!(found.outgoing.len(), 1, "{suffix}");
        assert!(matches!(url, Url::Resolved(ref r) if r.href == format!("/photos/photo.jpg{suffix}")), "{suffix}: {url:?}");
    }
}

#[test]
fn image_absolute_stays_absolute() {
    // Every resolved asset reference is emitted root-absolute, a `/`-rooted
    // one included. A rooted path with no file there is searched for like any
    // other, and the file found is emitted at its own address.
    let graph = graph_with(&["assets/x.jpg"]);
    assert_eq!(
        resolve_image_src("/assets/x.jpg", "News/post.md", &graph),
        "/assets/x.jpg"
    );
    assert_eq!(
        resolve_image_src("/img/x.jpg", "News/post.md", &graph),
        "/assets/x.jpg"
    );
}

#[test]
fn image_case_mismatch_emits_canonical() {
    // `./assets/Fern.jpg` authored in `Team.md`; disk is `Fern.JPG`. The
    // engine finds the real file (CaseMismatch → `assets/Fern.JPG`) and the
    // emitted URL is that file's pinned URL: the LEAF keeps the disk's case
    // (the bytes are served under it) while directory segments take the slug
    // the output tree uses.
    let graph = graph_with(&["assets/Fern.JPG"]);
    assert_eq!(
        resolve_image_src("./assets/Fern.jpg", "Team.md", &graph),
        "/assets/Fern.JPG"
    );
}

#[test]
fn image_href_is_identical_from_root_and_from_a_nested_note() {
    // The same regression, at the unit level: one asset under a MIXED-CASE folder,
    // referenced from the vault root and from a note two folders deep. Both
    // emit the same pinned URL, and its directory segment is the slug the
    // asset copier writes (`MIRROR/` → `/mirror/`) — not the source spelling,
    // and not a case-folded guess.
    let graph = graph_with(&[
        "MIRROR/河灣/cover-IMG.png",
        "index.md",
        "MIRROR/河灣/note.md",
    ]);
    let from_root = resolve_image_src("cover-IMG.png", "index.md", &graph);
    let from_deep = resolve_image_src("cover-IMG.png", "MIRROR/河灣/note.md", &graph);
    assert_eq!(from_root, "/mirror/%E6%B2%B3%E7%81%A3/cover-IMG.png");
    assert_eq!(
        from_root, from_deep,
        "the referencing note's depth must not change the emitted URL"
    );
}

#[test]
fn unresolvable_image_ref_reports_instead_of_guessing() {
    // A reference the graph cannot resolve keeps the author's bytes and
    // produces a Diagnostic. The failure mode this replaces is a synthesized
    // path that looks like a working link and 404s at deploy.
    let graph = graph_with(&["assets/photo.jpg", "post.md"]);
    let mut doc = parse("![](nope.jpg)");
    let found = resolve_urls(&mut doc, &graph, "post.md");
    assert!(found.outgoing.is_empty(), "{:?}", found.outgoing);
    assert_eq!(found.diagnostics.len(), 1, "{:?}", found.diagnostics);
    assert_eq!(found.diagnostics[0].reference, "nope.jpg");
    assert_eq!(found.diagnostics[0].source_path, "post.md");
}

#[test]
fn nested_embed_target_gets_a_specific_message_but_still_blocks() {
    // A paste landing inside an already-open `![[ ]]` (image paste with the
    // caret between the brackets) produces a target that is itself embed
    // syntax: `![[![[pasted-20260920-193056.png]]\n]]`. The inner `![[...]]`
    // parses as an `Inline::Image` whose `src` is the nested target
    // (wrapper and trailing newline intact) — the node stays an image, so
    // this still reaches `resolve_asset_url`'s `NotFound` arm and is still
    // `DiagnosticKind::MissingAsset`, "the one blocking kind": a page
    // carrying this corruption must not publish silently. Only the
    // message changes, to name the cause instead of the generic wording.
    let graph = graph_with(&["post.md"]);
    let mut doc = parse("Text.\n\n![[![[pasted-20260920-193056.png]]\n]]\n");
    let found = resolve_urls(&mut doc, &graph, "post.md");
    assert_eq!(found.diagnostics.len(), 1, "{:?}", found.diagnostics);
    let d = &found.diagnostics[0];
    assert_eq!(
        d.kind,
        DiagnosticKind::MissingAsset,
        "blocking behavior must be preserved regardless of message wording"
    );
    assert!(
        d.message.contains("Nested embed target"),
        "message should name the cause: {:?}",
        d.message
    );
    assert!(
        !d.message.starts_with("Unresolved asset reference: ![["),
        "the old, confusing generic wording must be gone for this shape: {:?}",
        d.message
    );
}

#[test]
fn every_kind_of_missing_media_is_reported_as_blocking() {
    // "Media" is not just images. A video, an audio file, a PDF and a bare
    // wikilink embed all reach the reader as a hole in the page, so all four
    // produce the one diagnostic kind the publish gate refuses on
    // (`deploy::refuse_publish`). Marking only images would ship a site
    // with a dead <video> and call it clean.
    let graph = graph_with(&["assets/photo.jpg", "post.md"]);
    for markdown in [
        "![](clip.mp4)",
        "![](take.mov)",
        "![](song.m4a)",
        "![](paper.pdf)",
        "![[clip.mp4]]",
    ] {
        let mut doc = parse(markdown);
        let found = resolve_urls(&mut doc, &graph, "post.md");
        let blocking: Vec<_> = found
            .diagnostics
            .iter()
            .filter(|d| d.kind == DiagnosticKind::MissingAsset)
            .collect();
        assert_eq!(
            blocking.len(),
            1,
            "{markdown} must report exactly one missing reference, got {:?}",
            found.diagnostics
        );
    }
}

#[test]
fn a_resolvable_reference_reports_nothing_to_block_on() {
    // The other half of the gate: a site whose media all exist must publish.
    // A false positive here has no override — it would trap the author.
    let graph = graph_with(&["assets/photo.jpg", "assets/clip.mp4", "post.md"]);
    for markdown in ["![](photo.jpg)", "![[clip.mp4]]"] {
        let mut doc = parse(markdown);
        let found = resolve_urls(&mut doc, &graph, "post.md");
        assert!(
            !found
                .diagnostics
                .iter()
                .any(|d| d.kind == DiagnosticKind::MissingAsset),
            "{markdown} resolves, so nothing may block the publish: {:?}",
            found.diagnostics
        );
    }
}

#[test]
fn image_bare_unchanged_from_today() {
    // Gate: bare-filename resolution must find the SAME file via the engine as
    // the old resolve_reference path did. `photo.jpg` from `post.md` →
    // BareFuzzy → `assets/photo.jpg` → that file's pinned URL.
    let graph = graph_with(&["assets/photo.jpg", "post.md"]);
    assert_eq!(
        resolve_image_src("photo.jpg", "post.md", &graph),
        "/assets/photo.jpg"
    );
}

#[test]
fn dotted_folder_link_emits_no_unresolved_diagnostic() {
    let graph = graph_with(&["reports/index.md", "audits/dept-b/index.md"]);
    let mut doc = parse("[one](../../reports/)");
    let res = resolve_urls(&mut doc, &graph, "audits/dept-b/index.md");
    assert!(res.diagnostics.is_empty(), "{:?}", res.diagnostics);
    assert_eq!(first_link_href(&doc), "moss-resolved:reports/index.md");
}

// -----------------------------------------------------------------
// A picture whose file is not in the folder
// -----------------------------------------------------------------

/// The page's blocks after the whole resolve, as a renderer receives them.
fn resolved(source: &str, files: &[&str]) -> Document {
    let mut doc = parse(source);
    let graph = graph_with(files);
    resolve_document(&mut doc, &crate::asset_snapshot::AssetSnapshot::default(), Some(&graph), "index.md", true, &|raw| raw.to_string());
    doc
}

fn missing_box(tag: &str, text: &str) -> String {
    format!("<{tag} class=\"moss-embed-missing\">{text}</{tag}>")
}

#[test]
fn a_missing_picture_is_a_box_naming_it_however_it_was_written() {
    let doc = resolved(
        "![[slide-06.jpg|800x450]]\n\n![](pics/gone.png)\n\n![[plain.jpg]]\n\n![A caption](far.webp)\n",
        &["index.md"],
    );
    let boxes: Vec<&Block> = doc.blocks.iter().collect();
    assert_eq!(
        boxes,
        [
            &Block::Other(missing_box("div", "Picture not found: slide-06.jpg")),
            &Block::Other(missing_box("div", "Picture not found: pics/gone.png")),
            &Block::Other(missing_box("div", "Picture not found: plain.jpg")),
            &Block::Other(missing_box("div", "Picture not found: far.webp")),
        ]
    );
}

#[test]
fn a_missing_picture_within_a_line_or_a_list_is_boxed_where_it_stands() {
    let doc = resolved("See ![](gone.png) here.\n\n- ![[deep.jpg|50%]]\n", &["index.md"]);
    let Block::Paragraph(line) = &doc.blocks[0] else { panic!("{:?}", doc.blocks[0]) };
    assert_eq!(line[1], Inline::Other(missing_box("span", "Picture not found: gone.png")));
    let Block::List { items, .. } = &doc.blocks[1] else { panic!("{:?}", doc.blocks[1]) };
    assert_eq!(items[0], [Block::Other(missing_box("div", "Picture not found: deep.jpg"))]);
}

#[test]
fn a_missing_video_says_file_and_a_picture_that_is_there_is_left_alone() {
    let doc = resolved("![[clip.mp4]]\n\n![[here.jpg|A caption]]\n", &["index.md", "here.jpg"]);
    assert_eq!(doc.blocks[0], Block::Other(missing_box("div", "File not found: clip.mp4")));
    assert!(matches!(doc.blocks[1], Block::Figure { .. }), "{:?}", doc.blocks[1]);
}

#[test]
fn a_missing_picture_is_not_an_outgoing_link() {
    let mut doc = parse("![](nonexistent.jpg)\n\nSee ![](gone.png) here.");
    let outgoing = resolve_urls(&mut doc, &graph_with(&["index.md"]), "articles/post.md").outgoing;
    assert!(outgoing.is_empty());
}

#[test]
fn a_link_in_any_uri_scheme_is_external_not_an_unresolved_page() {
    let graph = graph_with(&["index.md"]);
    for link in ["ipns://k51example.example/", "hyper://abc123example/", "<ipns://k51example.example/>", "gemini://example.org/", "web+ap://example.org/"] {
        let mut doc = parse(&format!("[mirror]({link})"));
        let found = resolve_urls(&mut doc, &graph, "index.md");
        assert!(found.diagnostics.is_empty(), "{link}: {:?}", found.diagnostics);
        assert!(found.outgoing.is_empty(), "{link}");
    }
}

#[test]
fn a_scheme_is_letters_then_a_colon_and_a_windows_drive_is_not_one() {
    use crate::resolve::link_class::has_scheme;
    for yes in ["ipns://x", "hyper://x", "mailto:a@b", "tel:+1", "data:image/png;base64,x", "web+ap://x", "coap+tcp://x"] {
        assert!(has_scheme(yes), "{yes}");
    }
    for no in ["C:\\notes\\a.md", "c:/a.md", "page.md", "/a:b", "1abc://x", "#top", "//cdn.example/x", "notes/a:b.md", ""] {
        assert!(!has_scheme(no), "{no}");
    }
}

#[test]
fn a_script_link_is_never_external_and_still_fails_as_unresolved() {
    use crate::resolve::link_class::is_external;
    for no in ["javascript:alert(1)", "JavaScript:alert(1)", "vbscript:x", "data:text/html,<script>x</script>", "moss-resolved:/a/", "wikilink:/a/"] {
        assert!(!is_external(no), "{no}");
    }
    assert!(is_external("data:image/png;base64,AAAA"));
    let graph = graph_with(&["index.md"]);
    let mut doc = parse("[x](javascript:alert(1))");
    let found = resolve_urls(&mut doc, &graph, "index.md");
    assert_eq!(found.diagnostics.len(), 1, "a script link is reported, as before: {:?}", found.diagnostics);
}

// -----------------------------------------------------------------
// A picture with a dark twin
// -----------------------------------------------------------------

/// `source` at `path`, resolved as a page renderer does and rendered.
fn resolved_at(path: &str, source: &str, files: &[&str], snapshot: &crate::asset_snapshot::AssetSnapshot) -> (Document, String, UrlResolution) {
    let mut doc = parse(source);
    let res = resolve_document(&mut doc, snapshot, Some(&graph_with(files)), path, true, &|raw| raw.to_string());
    let html = crate::ast::render_document(&doc, &crate::ast::DefaultHooks::with_snapshot(snapshot));
    (doc, html, res)
}

const PAIR: &[&str] = &["v/a.md", "window.png", "window-dark.png"];

#[test]
fn a_dark_twin_on_a_nested_page_is_named_from_the_site_root_on_every_route() {
    let empty = crate::asset_snapshot::AssetSnapshot::default();
    // A figure, a picture in a line of text, and a lone picture in a quote,
    // which the embed dispatcher writes.
    for source in [
        "![[window.png|dark:window-dark.png|The settings window]]\n",
        "See ![[window.png|dark:window-dark.png]] here.\n",
        "> ![[window.png|dark:window-dark.png|The settings window]]\n",
    ] {
        let (_, html, res) = resolved_at("v/a.md", source, PAIR, &empty);
        assert!(res.diagnostics.is_empty(), "{source}: {:?}", res.diagnostics);
        assert_eq!(html.matches("<img").count(), 2, "{source}: {html}");
        assert!(html.contains(r#"src="/window-dark.png""#), "{source}: the twin is addressed like the picture: {html}");
    }
}

#[test]
fn a_dark_twin_figure_is_one_figure_with_one_caption() {
    let (_, html, _) = resolved_at("v/a.md", "![[window.png|dark:window-dark.png|The window]]\n", PAIR, &Default::default());
    assert_eq!(html.matches("<figure").count(), 1, "got: {html}");
    assert_eq!(html.matches("<figcaption>The window</figcaption>").count(), 1, "got: {html}");
}

#[test]
fn a_dark_twin_that_is_missing_is_reported_and_the_light_one_stands() {
    let (_, html, res) = resolved_at("index.md", "![[window.png|dark:gone.png]]\n", &["index.md", "window.png"], &Default::default());
    assert_eq!(res.diagnostics.len(), 1, "{:?}", res.diagnostics);
    assert_eq!(html.matches("<img").count(), 1, "got: {html}");
}

#[test]
fn a_dark_twin_of_another_shape_warns_and_of_the_same_shape_does_not() {
    let warned = |dark: (u32, u32)| {
        let mut snapshot = crate::asset_snapshot::AssetSnapshot::new();
        snapshot.dimensions.insert("window.png".into(), (1600, 900));
        snapshot.dimensions.insert("window-dark.png".into(), dark);
        resolved_at("v/a.md", "![[window.png|dark:window-dark.png]]\n", PAIR, &snapshot).2.diagnostics
    };
    let other = warned((1000, 1000));
    assert_eq!(other.len(), 1, "{other:?}");
    assert!(other[0].message.contains("1600x900") && other[0].message.contains("1000x1000"), "{}", other[0].message);
    assert!(warned((800, 450)).is_empty(), "the same ratio at another size is the same shape");
}

#[test]
fn a_dark_twin_leaves_the_light_picture_as_the_page_picture() {
    let (doc, _, _) = resolved_at("v/a.md", "![[window.png|dark:window-dark.png]]\n", PAIR, &Default::default());
    let pictures = crate::page::card_pictures::PagePictures::of(&doc, None);
    assert_eq!(pictures.first.as_deref(), Some("/window.png"));
    assert_eq!(pictures.body.len(), 1, "the share picture and the card cover never see the twin");
}
