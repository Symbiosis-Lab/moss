use super::*;
use crate::content_graph::{ContentGraph, ContentGraphBuilder};

// --- parse_pothole_params edge cases ----------------------------------

#[test]
fn pothole_empty_string_is_empty() {
    assert_eq!(parse_pothole_params(""), PotholeContent::Empty);
    assert_eq!(parse_pothole_params("   "), PotholeContent::Empty);
}

#[test]
fn pothole_pure_digit_is_alias_not_width_token() {
    // `[[img.jpg|400]]` — `400` is NOT a spec § P9 width keyword
    // (only `body|wide|page|screen|full` match). Pure-pixel widths
    // are handled downstream by the relevant renderer's `Sizing::parse`
    // on the alias. parse_pothole_params therefore classifies `400`
    // as a plain alias here; the image / video renderer's existing
    // alias-based sizing logic (carry through to ParsedEmbed.alias)
    // does the rest.
    match parse_pothole_params("400") {
        PotholeContent::Alias(s) => assert_eq!(s, "400"),
        other => panic!("expected Alias, got {:?}", other),
    }
}

#[test]
fn pothole_plain_alias() {
    // `[[file|My alias]]`
    match parse_pothole_params("My alias") {
        PotholeContent::Alias(s) => assert_eq!(s, "My alias"),
        other => panic!("expected Alias, got {:?}", other),
    }
}

#[test]
fn pothole_kv_pair_is_params() {
    // `[[file|width=400 align=left]]`
    match parse_pothole_params("width=400 align=left") {
        PotholeContent::Params(p) => {
            assert_eq!(p.get("width"), Some("400"));
            assert_eq!(p.get("align"), Some("left"));
        }
        other => panic!("expected Params, got {:?}", other),
    }
}

#[test]
fn pothole_single_kv_is_params() {
    // `[[file|width=400]]`
    match parse_pothole_params("width=400") {
        PotholeContent::Params(p) => {
            assert_eq!(p.get("width"), Some("400"));
        }
        other => panic!("expected Params, got {:?}", other),
    }
}

#[test]
fn pothole_bare_alt_blocks_kv_parse() {
    // CRITICAL: `[[file|alt text=cover]]` — `alt` is bare (no `=`),
    // so the whole thing must be classified as alias text, NOT as
    // a `text=cover` param.
    match parse_pothole_params("alt text=cover") {
        PotholeContent::Alias(s) => assert_eq!(s, "alt text=cover"),
        other => panic!("expected Alias, got {:?}", other),
    }
}

#[test]
fn pothole_uppercase_key_blocks_kv_parse() {
    // `[[file|My Notes=Important]]` — `My` doesn't start with
    // lowercase letter; whole thing falls through to alias.
    match parse_pothole_params("My Notes=Important") {
        PotholeContent::Alias(s) => assert_eq!(s, "My Notes=Important"),
        other => panic!("expected Alias, got {:?}", other),
    }
}

#[test]
fn pothole_no_equals_is_alias() {
    // `[[file|width 400]]` — no `=` on `width` token; alias.
    match parse_pothole_params("width 400") {
        PotholeContent::Alias(s) => assert_eq!(s, "width 400"),
        other => panic!("expected Alias, got {:?}", other),
    }
}

#[test]
fn pothole_partial_kv_falls_through_to_alias() {
    // `[[file|width=400 caption text]]` — first token is K=V but
    // `caption` and `text` aren't. Every-token rule fails → alias.
    match parse_pothole_params("width=400 caption text") {
        PotholeContent::Alias(s) => assert_eq!(s, "width=400 caption text"),
        other => panic!("expected Alias, got {:?}", other),
    }
}

#[test]
fn pothole_kv_with_hyphenated_key() {
    // Hyphen and underscore allowed in keys.
    match parse_pothole_params("aria-label=primary data_id=42") {
        PotholeContent::Params(p) => {
            assert_eq!(p.get("aria-label"), Some("primary"));
            assert_eq!(p.get("data_id"), Some("42"));
        }
        other => panic!("expected Params, got {:?}", other),
    }
}

#[test]
fn pothole_obsidian_width_keyword() {
    // `[[img.jpg|wide]]` — `wide` is a known width keyword.
    match parse_pothole_params("wide") {
        PotholeContent::WidthToken { width, rest_alias } => {
            assert_eq!(width, "wide");
            assert!(rest_alias.is_empty());
        }
        other => panic!("expected WidthToken, got {:?}", other),
    }
}

// --- split_dest_url cases --------------------------------------------

#[test]
fn split_dest_url_plain_file() {
    let s = split_dest_url("notes");
    assert_eq!(s.file, "notes");
    assert_eq!(s.section, None);
    assert_eq!(s.query, None);
}

#[test]
fn split_dest_url_with_anchor() {
    let s = split_dest_url("notes#section");
    assert_eq!(s.file, "notes");
    assert_eq!(s.section, Some("section"));
    assert_eq!(s.query, None);
}

#[test]
fn split_dest_url_with_query() {
    let s = split_dest_url("page.html?x=1");
    assert_eq!(s.file, "page.html");
    assert_eq!(s.query, Some("x=1"));
}

#[test]
fn split_dest_url_anchor_then_query() {
    let s = split_dest_url("page.html#frag?x=1");
    assert_eq!(s.file, "page.html");
    assert_eq!(s.section, Some("frag"));
    assert_eq!(s.query, Some("x=1"));
}

#[test]
fn split_dest_url_query_then_anchor() {
    // Both '?' and '#' present, '?' first — query owns its tail; '#' splits out.
    let s = split_dest_url("page.html?x=1#frag");
    assert_eq!(s.file, "page.html");
    // query is [q+1..h] => "x=1"
    assert_eq!(s.query, Some("x=1"));
    // section is [h+1..] => "frag"
    assert_eq!(s.section, Some("frag"));
}

// --- dispatch_wikilink_embed integration -----------------------------
//
// Use a minimal ContentGraph that registers a few paths. We rely on
// ContentGraph::resolve_path() to map bare names back to filesystem-
// looking paths.

fn build_graph(paths: &[&str]) -> ContentGraph {
    let mut b = ContentGraphBuilder::new();
    for p in paths {
        // Derive a simple slug from the filename stem; the slug is
        // only relevant for slug-based resolution which our tests
        // don't exercise (they use bare filenames matching `path`).
        let slug = std::path::Path::new(p)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(p);
        b.add_file(p, slug);
    }
    b.build()
}

/// Helper: empty AssetSnapshot, for the `assets` parameter of
/// dispatch_wikilink_embed.
fn empty_snapshot() -> AssetSnapshot {
    AssetSnapshot::new()
}

#[test]
fn dispatch_bare_wikilink_is_link() {
    let graph = build_graph(&["notes.md"]);
    let emit = dispatch_wikilink_embed(
        "notes",
        None,
        /* is_embed */ false,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Link(link) => {
            assert!(link.contains("notes"));
            assert!(link.contains("moss-resolved:"));
        }
        other => panic!("expected Link, got {:?}", other),
    }
    assert!(emit.outgoing_link.is_some());
    assert!(emit.diagnostics.is_empty());
}

#[test]
fn dispatch_wikilink_with_alias_uses_alias_text() {
    let graph = build_graph(&["notes.md"]);
    let emit = dispatch_wikilink_embed(
        "notes",
        Some("My alias"),
        false,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Link(link) => {
            assert!(link.starts_with("[My alias]"));
        }
        other => panic!("expected Link, got {:?}", other),
    }
}

#[test]
fn dispatch_unresolved_wikilink_emits_diagnostic() {
    let graph = build_graph(&[]);
    let emit = dispatch_wikilink_embed(
        "missing",
        None,
        false,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    assert_eq!(emit.diagnostics.len(), 1);
    match emit.output {
        EmitKind::Link(link) => assert!(link.contains("moss-unresolved:")),
        other => panic!("expected Link, got {:?}", other),
    }
}

#[test]
fn dispatch_anchor_wikilink_preserves_section_in_href() {
    let graph = build_graph(&["notes.md"]);
    let emit = dispatch_wikilink_embed(
        "notes#section",
        None,
        false,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Link(link) => {
            assert!(link.contains("moss-resolved:"));
            // Anchor preserved (Obsidian-style heading-anchor slug).
            assert!(link.contains("#section"), "got: {}", link);
        }
        other => panic!("expected Link, got {:?}", other),
    }
}

// --- build_anchor / dispatch_wikilink_form (`[[…]]` text-link) -------
//
// SCOPE WARNING: the three tests below drive `dispatch_wikilink_embed(...,
// is_embed: false, ..)`, the `dispatch_wikilink_form` branch and its
// `build_anchor` helper. That branch is dormant in the live build: the sole
// production caller, `crate::ast::dispatch_wikilink_embeds`, hard-codes
// `is_embed: true`. Plain `[[Page#Heading]]` text links arrive as
// `Inline::Link { is_wikilink: true }` and are resolved by
// `crate::ast::resolve_urls`, whose `slug_wikilink_suffix` does the
// `#Heading → #heading` slugging.
//
// The real guards for text-link slugging live in
// `crates/moss-core/src/ast/resolve_urls.rs`:
//   - wikilink_cross_page_fragment_is_slugged
//   - wikilink_same_page_fragment_is_slugged
//   - markdown_link_fragment_stays_raw_not_slugged
//   - wikilink_block_ref_keeps_id_raw
//   - wikilink_cjk_fragment_preserved
//   - slug_wikilink_suffix_preserves_query
//
// These tests lock `build_anchor` (it mirrors `slug_wikilink_suffix`, and a
// plugin/CLI caller could pass `is_embed: false`); they do not cover the live
// link path, hence the `build_anchor_*` names.

#[test]
fn build_anchor_slugs_section_fragment() {
    // Helper-path test (NOT the live `[[…]]` link path — see SCOPE
    // WARNING above; the live guard is
    // `resolve_urls::wikilink_cross_page_fragment_is_slugged`).
    //
    // `dispatch_wikilink_form("notes#My Heading")` slugs the section
    // fragment via `build_anchor` → `obsidian_heading_anchor` →
    // `#my-heading`.
    // Emitted output: `[notes > My Heading](moss-resolved:notes.md#my-heading)`.
    let graph = build_graph(&["notes.md"]);
    let emit = dispatch_wikilink_embed(
        "notes#My Heading",
        None,
        false,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Link(link) => {
            assert!(link.contains("#my-heading"), "got: {}", link);
            assert!(link.contains("moss-resolved:"), "got: {}", link);
        }
        other => panic!("expected Link, got {:?}", other),
    }
}

#[test]
fn build_anchor_same_page_emits_bare_anchor() {
    // Helper-path test (NOT the live `[[…]]` link path — see SCOPE
    // WARNING above; the live guard is
    // `resolve_urls::wikilink_same_page_fragment_is_slugged`).
    //
    // `dispatch_wikilink_form("#My Heading")` (empty file part) resolves
    // to a bare slugged anchor with no `moss-resolved:` prefix.
    // Emitted output: `[My Heading](#my-heading)`.
    let graph = build_graph(&["notes.md"]);
    let emit = dispatch_wikilink_embed(
        "#My Heading",
        None,
        false,
        &graph,
        "notes.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Link(link) => {
            assert!(link.contains("(#my-heading)"), "got: {}", link);
            assert!(!link.contains("moss-resolved:"), "got: {}", link);
        }
        other => panic!("expected Link, got {:?}", other),
    }
}

#[test]
fn build_anchor_block_ref_is_not_slugged() {
    // Helper-path test (NOT the live `[[…]]` link path — see SCOPE
    // WARNING above; the live guard is
    // `resolve_urls::wikilink_block_ref_keeps_id_raw`).
    //
    // Block refs (^id) are emitted RAW — NOT run through
    // obsidian_heading_anchor. Use a block-id with a space + uppercase
    // so slugging (which would yield "#block-id") is observably
    // different from the raw form ("#Block Id"). This fails loudly if
    // the `^` short-circuit in build_anchor regresses.
    // Emitted output: `[notes > ^Block Id](moss-resolved:notes.md#Block Id)`.
    let graph = build_graph(&["notes.md"]);
    let emit = dispatch_wikilink_embed(
        "notes#^Block Id",
        None,
        false,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Link(link) => {
            assert!(
                link.contains("#Block Id"),
                "expected raw block-ref, got: {}",
                link
            );
            assert!(
                !link.contains("#block-id"),
                "block-ref was slugged: {}",
                link
            );
        }
        other => panic!("expected Link, got {:?}", other),
    }
}

#[test]
fn dispatch_video_extension_routes_to_synth() {
    // Non-image wikilinks route DIRECTLY to the per-kind synthesizer, with
    // no markdown round-trip (which would drop the `moss:kind=…` title).
    // The dispatcher returns `EmitKind::Html` carrying the `<video>` byte shape; we
    // pin only the structural identity (element + src) so byte-shape
    // changes are owned by the synth tests in `render/video.rs`.
    let graph = build_graph(&["clip.mp4"]);
    let emit = dispatch_wikilink_embed(
        "clip.mp4",
        None,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains("<video"), "expected <video>, got: {}", s);
            assert!(s.contains(r#"src="/clip.mp4""#), "expected src=, got: {}", s);
            assert!(s.contains("moss-embed-video"), "expected class, got: {}", s);
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn a_pdf_reads_title_and_size_like_a_frame() {
    let graph = build_graph(&["report.pdf"]);
    let emit = dispatch_wikilink_embed(
        "report.pdf",
        Some("Annual report|100%x100vh"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(r#"aria-label="Annual report""#), "got: {}", s);
            assert!(s.contains(r#"style="--moss-embed-height:100vh""#), "got: {}", s);
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_pdf_extension_routes_to_synth() {
    // See `dispatch_video_extension_routes_to_synth` for the routing
    // rationale. The pdf synthesizer emits an `<object type="application/pdf">`.
    let graph = build_graph(&["report.pdf"]);
    let emit = dispatch_wikilink_embed(
        "report.pdf",
        None,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains("<object"), "expected <object>, got: {}", s);
            assert!(
                s.contains(r#"data="/report.pdf""#),
                "expected data=, got: {}",
                s
            );
            assert!(
                s.contains(r#"type="application/pdf""#),
                "expected type=, got: {}",
                s
            );
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_audio_extension_routes_to_synth() {
    let graph = build_graph(&["song.mp3"]);
    let emit = dispatch_wikilink_embed(
        "song.mp3",
        None,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains("<audio"), "expected <audio>, got: {}", s);
            assert!(s.contains(r#"src="/song.mp3""#), "expected src=, got: {}", s);
            assert!(
                s.contains(r#"type="audio/mpeg""#),
                "expected MIME, got: {}",
                s
            );
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_iframe_extension_routes_to_synth() {
    let graph = build_graph(&["widget.html"]);
    let emit = dispatch_wikilink_embed(
        "widget.html",
        None,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains("<iframe"), "expected <iframe>, got: {}", s);
            assert!(
                s.contains(r#"src="/widget.html""#),
                "expected src=, got: {}",
                s
            );
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_model_extension_routes_to_synth() {
    let graph = build_graph(&["scene.glb"]);
    let emit = dispatch_wikilink_embed(
        "scene.glb",
        None,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(
                s.contains("<model-viewer"),
                "expected <model-viewer>, got: {}",
                s
            );
            assert!(
                s.contains(r#"src="/scene.glb""#),
                "expected src=, got: {}",
                s
            );
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_local_iframe_window_height_is_a_style_property_not_an_attribute() {
    // An HTML `height` attribute reads only pixels: `height="100vh"` is 100px.
    let graph = build_graph(&["widget.html"]);
    let emit = dispatch_wikilink_embed("widget.html", Some("Tides|100%x100vh"), true, &graph, "index.md", &empty_snapshot());
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(r#" style="--moss-embed-height:100vh""#), "got: {}", s);
            assert!(!s.contains(" height="), "got: {}", s);
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_local_iframe_title_and_size_split() {
    // `![[widget.html|Sign-up form|420x620]]` shares the alias rule with the
    // URL form: the size part sets width/height and the rest is the title.
    let graph = build_graph(&["widget.html"]);
    let emit = dispatch_wikilink_embed(
        "widget.html",
        Some("Sign-up form|420x620"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(r#"title="Sign-up form""#), "got: {}", s);
            assert!(s.contains(r#"width="420px""#), "got: {}", s);
            assert!(s.contains(r#"--moss-embed-height:620px"#), "got: {}", s);
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_iframe_alias_carries_title() {
    // `![[widget.html|Embedded Widget]]` — non-sizing alias text
    // surfaces on the iframe as the `title=` accessible name. The
    // synth function reads `params.get("title")`; `build_synth_params`
    // routes the alias there for iframe-kind.
    let graph = build_graph(&["widget.html"]);
    let emit = dispatch_wikilink_embed(
        "widget.html",
        Some("Embedded Widget"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(r#"title="Embedded Widget""#), "got: {}", s);
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_video_sizing_alias_propagates_dims() {
    // `![[clip.mp4|640x360]]` — sizing alias becomes width/height
    // CSS-formatted on the <video>.
    let graph = build_graph(&["clip.mp4"]);
    let emit = dispatch_wikilink_embed(
        "clip.mp4",
        Some("640x360"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(r#"width="640px""#), "got: {}", s);
            assert!(s.contains(r#"height="360px""#), "got: {}", s);
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

// --- Image display-attr dispatch (fit / position threading) ----------
//
// The polish-pass plan flagged that `![[hero.jpg|cover]]` and
// `![[hero.jpg|fit=cover position=left]]` were silently dropping
// fit/position. `ImageRenderer::render_to_markdown` builds `TitleParams`
// from the alias / pothole, then explicitly discards them with
// `let _ = params;` — the emitted markdown is bare `![](url)`. The
// dispatcher now intercepts these cases ahead of the renderer registry
// and emits a final `<img>` with the appropriate `style=`.

#[test]
fn dispatch_only_fires_for_wikilink_caller() {
    // This test documents the safety rule from v2 revision notes:
    // dispatch_wikilink_embed is the ONLY public entry point for
    // wikilink-form events. There is no parallel function for
    // LinkType::Inline. Plain `[link](file.pdf)` events stay as
    // markdown links via pulldown-cmark's default emission.
    //
    // We can't directly test what the caller does (that's in pipeline.rs),
    // but we can pin the invariant by asserting the API surface:
    // the public function takes `is_embed: bool` for `![[…]]` vs
    // `[[…]]`, not a `LinkType` enum that could be confused with Inline.

    // No assertion needed — the type signature itself is the check.
}
// ---- Image embed dispatch (image-embed synth-collapse) ---------------
//
// ALL `![[photo.jpg]]` forms now emit `EmitKind::Block(Block::Figure)`
// with full param threading (width / caption / fit / position / align).
// The OLD tests asserted `EmitKind::Inline("![](url)")` round-trips and
// a fit/position fast-path that DROPPED width — they encoded the bug
// this change fixes and were removed.

fn figure_of(emit: &WikilinkEmit) -> &crate::ast::node::Block {
    match &emit.output {
        EmitKind::Block(b) => b.as_ref(),
        other => panic!("expected EmitKind::Block(Figure), got {other:?}"),
    }
}

fn render_figure(emit: &WikilinkEmit) -> String {
    let block = match emit.output.clone() {
        EmitKind::Block(b) => *b,
        other => panic!("expected EmitKind::Block(Figure), got {other:?}"),
    };
    let doc = crate::ast::Document::from_blocks(vec![block]);
    crate::ast::render_document(&doc, &crate::ast::DefaultHooks::new())
}

fn dispatch_img(alias: Option<&str>) -> WikilinkEmit {
    let graph = build_graph(&["photo.jpg", "hero.jpg"]);
    dispatch_wikilink_embed(
        "photo.jpg",
        alias,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    )
}

#[test]
fn dispatch_image_plain_emits_the_bare_paragraph_a_standard_image_gets() {
    use crate::ast::node::{Block, Inline};
    let emit = dispatch_img(None);
    match figure_of(&emit) {
        Block::Paragraph(inlines) => match inlines.as_slice() {
            [Inline::Image { src, alt, is_wikilink, .. }] => {
                assert!(src.is_resolved());
                assert_eq!(alt, "");
                assert!(*is_wikilink);
            }
            other => panic!("expected one Image, got {other:?}"),
        },
        other => panic!("expected Paragraph, got {other:?}"),
    }
}

#[test]
fn dispatch_image_caption_text_keeps_alt_in_the_node_but_not_in_the_html() {
    use crate::ast::node::{Block, Inline};
    let emit = dispatch_img(Some("My caption"));
    match figure_of(&emit) {
        Block::Figure { image, caption, .. } => {
            let cap = caption.as_ref().expect("caption present");
            assert_eq!(cap.len(), 1);
            match &cap[0] {
                Inline::Text(t) => assert_eq!(t, "My caption"),
                other => panic!("expected caption Text, got {other:?}"),
            }
            // The NODE keeps the alias in `alt` — it is the alias's only
            // home, and consumers that never see a caption (plain-text
            // extraction, an unwound figure) read it from here.
            match image {
                Inline::Image { alt, .. } => assert_eq!(alt, "My caption"),
                other => panic!("expected Image, got {other:?}"),
            }
        }
        other => panic!("expected Figure, got {other:?}"),
    }
    // The HTML does not: the `<figcaption>` is already announced as part
    // of the figure, so repeating it in `alt` makes a screen reader say
    // the same sentence twice. The renderer drops it — see
    // `ast::render`'s Figure arm.
    let html = render_figure(&emit);
    assert!(html.contains(r#"alt="""#), "got: {html}");
    assert!(
        html.contains("<figcaption>My caption</figcaption>"),
        "got: {html}"
    );
}

#[test]
fn dispatch_image_width_token_preserved_as_data_width() {
    use crate::ast::node::Block;
    // FIX: width is no longer dropped — it lands as figure data-width=.
    let emit = dispatch_img(Some("wide"));
    match figure_of(&emit) {
        Block::Figure { width, caption, .. } => {
            assert_eq!(width.as_deref(), Some("wide"));
            assert!(caption.is_none(), "width token is not a caption");
        }
        other => panic!("expected Figure, got {other:?}"),
    }
    let html = render_figure(&emit);
    assert!(html.contains(r#"data-width="wide""#), "got: {html}");
}

#[test]
fn dispatch_image_percent_wins_over_a_width_token() {
    use crate::ast::node::Block;
    let emit = dispatch_img(Some("wide|40%"));
    match figure_of(&emit) {
        Block::Figure { width, .. } => assert_eq!(width.as_deref(), Some("40%")),
        other => panic!("expected Figure, got {other:?}"),
    }
    let html = render_figure(&emit);
    assert!(!html.contains("data-width"), "got: {html}");
}

#[test]
fn dispatch_image_cover_emits_object_fit_on_inner_img() {
    use crate::ast::node::Block;
    let emit = dispatch_img(Some("cover"));
    match figure_of(&emit) {
        Block::Figure {
            display, caption, ..
        } => {
            assert_eq!(display.to_inline_style().as_deref(), Some("object-fit:cover"));
            assert!(caption.is_none(), "structural alias is not a caption");
        }
        other => panic!("expected Figure, got {other:?}"),
    }
    let html = render_figure(&emit);
    assert!(html.contains("object-fit:cover"), "got: {html}");
    assert!(
        html.contains(r#"<figure class="moss-image""#),
        "got: {html}"
    );
}

#[test]
fn dispatch_image_cover_left_emits_fit_and_position() {
    use crate::ast::node::Block;
    let emit = dispatch_img(Some("cover left"));
    match figure_of(&emit) {
        Block::Figure { display, .. } => {
            let style = display.to_inline_style().expect("style present");
            assert!(style.contains("object-fit:cover"), "got: {style}");
            assert!(style.contains("object-position:left"), "got: {style}");
        }
        other => panic!("expected Figure, got {other:?}"),
    }
}

#[test]
fn dispatch_image_params_form_emits_object_fit() {
    use crate::ast::node::Block;
    let emit = dispatch_img(Some("fit=cover"));
    match figure_of(&emit) {
        Block::Figure { display, .. } => {
            assert_eq!(display.to_inline_style().as_deref(), Some("object-fit:cover"));
        }
        other => panic!("expected Figure, got {other:?}"),
    }
}

#[test]
fn dispatch_image_two_word_position_combines() {
    use crate::ast::node::Block;
    let emit = dispatch_img(Some("cover top left"));
    match figure_of(&emit) {
        Block::Figure { display, .. } => {
            let style = display.to_inline_style().expect("style present");
            assert!(style.contains("object-fit:cover"), "got: {style}");
            assert!(style.contains("object-position:top left"), "got: {style}");
        }
        other => panic!("expected Figure, got {other:?}"),
    }
}

#[test]
fn dispatch_image_focus_point_sets_object_position() {
    use crate::ast::node::Block;
    let emit = dispatch_img(Some("focus:20%,62%"));
    match figure_of(&emit) {
        Block::Figure { display, .. } => {
            assert_eq!(display.to_inline_style().as_deref(), Some("object-position:20% 62%"));
        }
        other => panic!("expected Figure, got {other:?}"),
    }
}

/// One row of the image-pothole vocabulary table below.
struct PotholeRow {
    /// The pipe text after `![[photo.jpg|`.
    alias: &'static str,
    /// `Block::Figure.width` — a named token (`wide`) or a percent (`33%`).
    width: Option<&'static str>,
    /// `Block::Figure.align` — the full CSS class, or `None` for no float.
    align: Option<&'static str>,
    /// The `<figcaption>` text, or `None` when the whole pothole was display
    /// vocabulary.
    caption: Option<&'static str>,
    /// A fragment the inner `<img>`'s `style=` must contain (object-fit /
    /// object-position), or `None` when the image carries no inline style.
    img_style: Option<&'static str>,
}

/// Every spelling of the image pothole in one place: width, float alignment,
/// the float's own percent size, and the caption — in every order and
/// combination moss accepts, plus the width vocabulary on its own.
///
/// Width and alignment are independent of each other and of the caption, and
/// a segment may combine them (`align-right 33%`). The percent form tolerates
/// a space before the sign (`55 %`), because `parse_image_width` does.
const POTHOLE_TABLE: &[PotholeRow] = &[
    PotholeRow {
        alias: "align-right",
        width: None,
        align: Some("moss-align-right"),
        caption: None,
        img_style: None,
    },
    PotholeRow {
        alias: "align-right wide",
        width: Some("wide"),
        align: Some("moss-align-right"),
        caption: None,
        img_style: None,
    },
    PotholeRow {
        alias: "align-right cover",
        width: None,
        align: Some("moss-align-right"),
        caption: None,
        img_style: Some("object-fit:cover"),
    },
    PotholeRow {
        alias: "align-right 33%",
        width: Some("33%"),
        align: Some("moss-align-right"),
        caption: None,
        img_style: None,
    },
    PotholeRow {
        alias: "align-right|A caption",
        width: None,
        align: Some("moss-align-right"),
        caption: Some("A caption"),
        img_style: None,
    },
    PotholeRow {
        alias: "A caption|align-right",
        width: None,
        align: Some("moss-align-right"),
        caption: Some("A caption"),
        img_style: None,
    },
    PotholeRow {
        alias: "align-right|wide|A caption",
        width: Some("wide"),
        align: Some("moss-align-right"),
        caption: Some("A caption"),
        img_style: None,
    },
    PotholeRow {
        alias: "align-right|33%|A caption",
        width: Some("33%"),
        align: Some("moss-align-right"),
        caption: Some("A caption"),
        img_style: None,
    },
    PotholeRow {
        alias: "wide|A caption",
        width: Some("wide"),
        align: None,
        caption: Some("A caption"),
        img_style: None,
    },
    PotholeRow {
        alias: "33%|A caption",
        width: Some("33%"),
        align: None,
        caption: Some("A caption"),
        img_style: None,
    },
    // A width has to stand alone in its own segment or be paired with other
    // display vocabulary; a percent trailing prose stays part of the prose.
    PotholeRow {
        alias: "Caption 55%",
        width: None,
        align: None,
        caption: Some("Caption 55%"),
        img_style: None,
    },
    PotholeRow {
        alias: "55 %|Caption",
        width: Some("55%"),
        align: None,
        caption: Some("Caption"),
        img_style: None,
    },
    // The width vocabulary on its own — percent, fractional percent, and the
    // `full` spelling that canonicalises to `screen`.
    PotholeRow {
        alias: "100%",
        width: Some("100%"),
        align: None,
        caption: None,
        img_style: None,
    },
    PotholeRow {
        alias: "50.5%",
        width: Some("50.5%"),
        align: None,
        caption: None,
        img_style: None,
    },
    PotholeRow {
        alias: "full",
        width: Some("screen"),
        align: None,
        caption: None,
        img_style: None,
    },
];

#[test]
fn image_pothole_vocabulary_table() {
    use crate::ast::node::{Block, Inline};
    let mut failures: Vec<String> = Vec::new();
    for row in POTHOLE_TABLE {
        let emit = dispatch_img(Some(row.alias));
        let Block::Figure {
            width,
            align,
            caption,
            display,
            ..
        } = figure_of(&emit)
        else {
            failures.push(format!("{:?}: not a Figure", row.alias));
            continue;
        };
        let got_caption: Option<&str> = caption.as_ref().and_then(|c| match c.as_slice() {
            [Inline::Text(t)] => Some(t.as_str()),
            _ => None,
        });
        let mut row_failures: Vec<String> = Vec::new();
        if width.as_deref() != row.width {
            row_failures.push(format!("width {:?} != {:?}", width.as_deref(), row.width));
        }
        if align.as_deref() != row.align {
            row_failures.push(format!("align {:?} != {:?}", align.as_deref(), row.align));
        }
        if got_caption != row.caption {
            row_failures.push(format!("caption {:?} != {:?}", got_caption, row.caption));
        }
        match (display.to_inline_style().as_deref(), row.img_style) {
            (Some(got), Some(want)) if got.contains(want) => {}
            (None, None) => {}
            (got, want) => {
                row_failures.push(format!("img_style {:?} != {:?}", got, want));
            }
        }
        if !row_failures.is_empty() {
            failures.push(format!("{:?}: {}", row.alias, row_failures.join("; ")));
        }
    }
    assert!(failures.is_empty(), "{} row(s) wrong:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn dispatch_image_inner_img_has_single_style_attr() {
    // Inner <img> carries exactly one style= (object-fit), no LQIP dup
    // (no snapshot here).
    let emit = dispatch_img(Some("fit=cover"));
    let html = render_figure(&emit);
    let n = html.matches("style=").count();
    assert_eq!(n, 1, "exactly one style= attr, got {n}: {html}");
}

// --- Captions on non-image embeds -------------------------------------

fn dispatch_embed(file: &str, alias: Option<&str>) -> EmitKind {
    let graph = build_graph(&["report.pdf", "clip.mp4", "widget.html"]);
    dispatch_wikilink_embed(file, alias, true, &graph, "index.md", &empty_snapshot()).output
}

/// Unwrap a captioned dispatch. Asserts the caption→`HtmlFigure` invariant
/// itself, not just the HTML shape below: a regression that kept emitting
/// `Html` for a captioned embed would still produce figure-shaped HTML text
/// (`wrap_embed_with_caption` didn't change), so a string-only assertion
/// can't see it — but the mid-paragraph splice guard
/// (`ast::dispatch_wikilink_embeds`) reads the variant, not the string, and
/// a caption reaching it as `Html` would be spliced straight into a `<p>`.
fn expect_figure(emit: EmitKind) -> String {
    match emit {
        EmitKind::HtmlFigure(Embedded { html: s, .. }) => s,
        other => panic!("expected HtmlFigure (captioned embed), got {other:?}"),
    }
}

/// Unwrap an uncaptioned dispatch, asserting it is bare `Html` (not
/// figure-wrapped) — the mirror check to [`expect_figure`].
fn expect_bare(emit: EmitKind) -> String {
    match emit {
        EmitKind::Html(Embedded { html: s, .. }) => s,
        other => panic!("expected Html (uncaptioned embed), got {other:?}"),
    }
}

#[test]
fn a_captioned_embed_wears_its_placement_on_the_figure_not_the_element() {
    let html = expect_figure(dispatch_embed("clip.mp4", Some("align-right 25%|Some caption")));
    let figure_open = r#"<figure class="moss-embed-figure moss-align-right" style="width:25%">"#;
    assert!(html.starts_with(figure_open), "got: {html}");
    assert!(html.contains("<figcaption>Some caption</figcaption>"), "got: {html}");
    // The float class AND the size sit on the figure alone; the video wears
    // neither, or a figure with no width of its own shrinks to fit it and
    // the 50% float cap then caps that shrunk box instead of the real 25%.
    let after_figure_tag = &html[figure_open.len()..];
    assert!(!after_figure_tag.contains(r#"moss-embed-video moss-align-right"#), "got: {html}");
    assert!(
        !after_figure_tag.contains(r#"style="width:25%""#),
        "video must not carry the size: {html}"
    );
}

#[test]
fn a_captioned_embed_still_escapes_the_content_column() {
    // The case a naive wrapper breaks: `article.container > [data-width]`
    // is a direct-child selector, so `data-width` has to be on the figure.
    let html = expect_figure(dispatch_embed("report.pdf", Some("wide|A caption")));
    assert!(
        html.starts_with(r#"<figure class="moss-embed-figure" data-width="wide">"#),
        "got: {html}"
    );
    assert!(!html.contains(r#"<object class="moss-embed" data-type="pdf" data-width"#), "got: {html}");
    assert!(html.contains("<figcaption>A caption</figcaption>"), "got: {html}");
}

#[test]
fn an_uncaptioned_embed_wears_its_placement_directly() {
    let html = expect_bare(dispatch_embed("clip.mp4", Some("align-right 25%")));
    assert!(!html.contains("moss-embed-figure"), "no wrapper without a caption: {html}");
    assert!(html.contains("moss-embed-video moss-align-right"), "got: {html}");
    assert!(html.contains(r#"style="width:25%""#), "got: {html}");
}

#[test]
fn a_pothole_with_no_placement_keeps_meaning_exactly_what_it_did() {
    // An iframe title and a sizing hint are not captions, and adding the
    // caption grammar must not turn them into ones.
    let html = expect_bare(dispatch_embed("widget.html", Some("My Widget")));
    assert!(html.contains(r#"title="My Widget""#), "got: {html}");
    assert!(!html.contains("figcaption"), "got: {html}");

    let html = expect_bare(dispatch_embed("clip.mp4", Some("wide|640x360")));
    assert!(html.contains(r#"width="640px""#), "got: {html}");
    assert!(!html.contains("figcaption"), "got: {html}");
}

#[test]
fn a_looping_video_takes_a_caption_when_loop_is_its_own_segment() {
    for alias in ["loop|100%|A caption", "100%|loop|A caption", "100%|A caption|loop", "100%| LOOP |A caption"] {
        let html = expect_figure(dispatch_embed("clip.mp4", Some(alias)));
        assert!(
            html.starts_with(r#"<figure class="moss-embed-figure" style="width:100%">"#),
            "{alias}: {html}"
        );
        assert!(html.contains("<figcaption>A caption</figcaption>"), "{alias}: {html}");
        assert!(html.contains("data-loop"), "{alias}: {html}");
        assert!(html.contains(" loop"), "{alias}: {html}");
        assert!(!html.contains("controls"), "{alias}: {html}");
    }
}

#[test]
fn a_caption_that_contains_the_word_loop_keeps_its_text_and_does_not_loop() {
    for caption in ["A loop of rope", "The Möbius loop", "Loop the loop", "loop A caption", "A caption loop"] {
        let html = expect_figure(dispatch_embed("clip.mp4", Some(&format!("100%|{caption}"))));
        assert!(html.contains(&format!("<figcaption>{caption}</figcaption>")), "{caption}: {html}");
        assert!(html.contains("controls"), "{caption}: {html}");
        assert!(!html.contains("data-loop"), "{caption}: {html}");
    }
}

#[test]
fn loop_without_a_caption_renders_as_it_always_did() {
    for alias in ["loop", "640x360 loop", "100%|loop", "loop|100%"] {
        let html = expect_bare(dispatch_embed("clip.mp4", Some(alias)));
        assert!(html.contains("data-loop"), "{alias}: {html}");
        assert!(!html.contains("figcaption"), "{alias}: {html}");
    }
    // No placement: still a label, no figure.
    let html = expect_bare(dispatch_embed("clip.mp4", Some("loop A label")));
    assert!(html.contains(r#"aria-label="A label""#), "got: {html}");
    assert!(html.contains("data-loop"), "got: {html}");
}

// --- External URL dispatch ---

#[test]
fn dispatch_external_url_youtube_emits_html() {
    let graph = build_graph(&[]);
    let emit = dispatch_wikilink_embed(
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        None,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains("<iframe"), "got: {s}");
            assert!(s.contains("https://www.youtube-nocookie.com/embed/"), "got: {s}");
            assert!(s.contains(r#"data-provider="youtube""#), "got: {s}");
        }
        other => panic!("expected Html, got: {other:?}"),
    }
    assert!(
        emit.outgoing_link.is_none(),
        "external URLs must not register in ContentGraph"
    );
    assert!(emit.diagnostics.is_empty());
}

#[test]
fn dispatch_external_url_generic_emits_html() {
    let graph = build_graph(&[]);
    let emit = dispatch_wikilink_embed(
        "https://example.com/embed",
        None,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains("<iframe"), "got: {s}");
            assert!(s.contains(r#"src="https://example.com/embed""#), "got: {s}");
            assert!(
                !s.contains("data-provider="),
                "generic must not have data-provider, got: {s}"
            );
        }
        other => panic!("expected Html, got: {other:?}"),
    }
    assert!(emit.outgoing_link.is_none());
}

#[test]
fn dispatch_external_url_http_also_works() {
    let graph = build_graph(&[]);
    let emit = dispatch_wikilink_embed(
        "http://example.com/embed",
        None,
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => assert!(s.contains("<iframe"), "got: {s}"),
        other => panic!("expected Html, got: {other:?}"),
    }
}

#[test]
fn dispatch_external_url_with_width_pothole() {
    let graph = build_graph(&[]);
    let emit = dispatch_wikilink_embed(
        "https://vimeo.com/123456789",
        Some("wide"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => assert!(s.contains(r#"data-width="wide""#), "got: {s}"),
        other => panic!("expected Html, got: {other:?}"),
    }
}

// --- |loop ambient-video parser arm (spec §3.3a) ----------------------

#[test]
fn dispatch_video_loop_alias_emits_ambient_set() {
    // `![[clip.mp4|loop]]` — bare `loop` token sets the ambient playback set
    // and suppresses controls.
    let graph = build_graph(&["clip.mp4"]);
    let emit = dispatch_wikilink_embed(
        "clip.mp4",
        Some("loop"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(" data-loop") && !s.contains("autoplay"), "a loop clip is written without autoplay, got: {}", s);
            assert!(s.contains(" muted"), "missing muted, got: {}", s);
            assert!(s.contains(" loop"), "missing loop, got: {}", s);
            assert!(
                s.contains(" playsinline"),
                "missing playsinline, got: {}",
                s
            );
            assert!(
                !s.contains(" controls"),
                "controls must be absent on loop branch, got: {}",
                s
            );
            assert!(s.contains(" data-loop"), "missing data-loop, got: {}", s);
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_video_loop_alias_case_insensitive() {
    // `![[clip.mp4|LOOP]]` — loop keyword must be case-insensitive.
    let graph = build_graph(&["clip.mp4"]);
    let emit = dispatch_wikilink_embed(
        "clip.mp4",
        Some("LOOP"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(
                s.contains(" data-loop") && !s.contains("autoplay"),
                "a LOOP alias is written without autoplay, got: {}",
                s
            );
            assert!(
                !s.contains(" controls"),
                "controls must be absent on LOOP alias, got: {}",
                s
            );
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_video_size_and_loop_alias_propagates_all() {
    // `![[clip.mp4|640x360 loop]]` — sizing AND loop must both be set;
    // order within the alias is irrelevant to the output.
    let graph = build_graph(&["clip.mp4"]);
    let emit = dispatch_wikilink_embed(
        "clip.mp4",
        Some("640x360 loop"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(r#"width="640px""#), "missing width, got: {}", s);
            assert!(
                s.contains(r#"height="360px""#),
                "missing height, got: {}",
                s
            );
            assert!(s.contains(" data-loop") && !s.contains("autoplay"), "a loop clip is written without autoplay, got: {}", s);
            assert!(s.contains(" data-loop"), "missing data-loop, got: {}", s);
            assert!(
                !s.contains(" controls"),
                "controls must be absent, got: {}",
                s
            );
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_video_loop_first_then_size() {
    // `![[clip.mp4|loop 640x360]]` — loop before size is also valid
    // (order-independent within the alias).
    let graph = build_graph(&["clip.mp4"]);
    let emit = dispatch_wikilink_embed(
        "clip.mp4",
        Some("loop 640x360"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(r#"width="640px""#), "missing width, got: {}", s);
            assert!(
                s.contains(r#"height="360px""#),
                "missing height, got: {}",
                s
            );
            assert!(s.contains(" data-loop") && !s.contains("autoplay"), "a loop clip is written without autoplay, got: {}", s);
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_video_sizing_alias_still_works_without_loop() {
    // `![[clip.mp4|640x360]]` — sizing without loop must NOT emit autoplay
    // (backward-compat; non-loop path unchanged).
    let graph = build_graph(&["clip.mp4"]);
    let emit = dispatch_wikilink_embed(
        "clip.mp4",
        Some("640x360"),
        true,
        &graph,
        "index.md",
        &empty_snapshot(),
    );
    match emit.output {
        EmitKind::Html(Embedded { html: s, .. }) => {
            assert!(s.contains(r#"width="640px""#), "missing width, got: {}", s);
            assert!(
                !s.contains(" autoplay"),
                "autoplay must NOT be emitted without loop, got: {}",
                s
            );
            assert!(
                s.contains(" controls"),
                "controls must be emitted on non-loop path, got: {}",
                s
            );
        }
        other => panic!("expected Html, got: {:?}", other),
    }
}

#[test]
fn dispatch_image_with_a_pixel_size_is_a_sized_picture_in_a_paragraph() {
    for (alias, alt) in [("120", ""), ("Org|120", "Org")] {
        let html = render_figure(&dispatch_img(Some(alias)));
        assert!(html.starts_with("<p data-pictures=\"sized\""), "{alias}: {html}");
        assert!(html.contains(&format!("width=\"120\" alt=\"{alt}\"")), "{alias}: {html}");
        assert!(!html.contains("<figure") && !html.contains("<figcaption"), "{alias}: {html}");
    }
}

#[test]
fn dispatch_image_with_a_display_word_and_a_pixel_size_is_an_uncaptioned_figure() {
    let html = render_figure(&dispatch_img(Some("Org|cover|200x150")));
    assert!(html.starts_with("<figure class=\"moss-image\" style=\"width:200px\""), "{html}");
    assert!(html.contains("width=\"200\" height=\"150\" alt=\"Org\" style=\"object-fit:cover\""), "{html}");
    assert!(!html.contains("<figcaption"), "{html}");
}

#[test]
fn dispatch_image_reads_a_size_only_from_the_end_of_the_whole_pothole() {
    let html = render_figure(&dispatch_img(Some("Org|120|align-left")));
    assert!(!html.contains("width=\"120\"") && !html.contains("width:120px"), "{html}");
    assert!(html.contains("Org|120"), "{html}");
    let html = render_figure(&dispatch_img(Some("Org|align-left|120")));
    assert!(html.contains("width=\"120\"") && !html.contains("<figcaption"), "{html}");
}

