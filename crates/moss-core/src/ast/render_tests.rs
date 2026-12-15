use super::super::hooks::DefaultHooks;
use super::super::node::Inline;
use super::super::shortcode::{GridShortcode, Shortcode};
use super::super::url::{Url, UrlKind};
use super::*;

fn setup_heading() -> Vec<Block> {
    vec![Block::Heading {
        level: 2,
        children: vec![Inline::Text("Setup".into())],
        id: Some("setup".into()),
        legacy_id: None,
        numbered_from: None,
        named_id: false,
        contents_end: false,
        contents_label: None,
    }]
}

fn render(blocks: Vec<Block>) -> String {
    let doc = Document::from_blocks(blocks);
    render_document(&doc, &DefaultHooks::new())
}

#[test]
fn renders_empty_document_to_empty_string() {
    assert_eq!(render(vec![]), "");
}

#[test]
fn renders_paragraph() {
    let html = render(vec![Block::Paragraph(vec![Inline::Text("hi".into())])]);
    assert_eq!(html, "<p>hi</p>\n");
}

#[test]
fn renders_the_contents_end_marker_on_the_heading_element() {
    let html = render_document(&crate::ast::parser::parse("## Proposals {contents=end}\n"), &DefaultHooks::new());
    assert!(html.starts_with(r#"<h2 id="proposals" data-contents-end><span class="moss-heading-end">Proposals"#), "{html}");
}

#[test]
fn renders_heading_with_id() {
    let html = render(setup_heading());
    assert!(html.starts_with("<h2 id=\"setup\"><span class=\"moss-heading-end\">Setup<a class=\"moss-heading-anchor\" href=\"#setup\" aria-label=\"Permalink to this section\"></a></span></h2>\n"), "{html}");
}

/// A level-1 heading is a page's own title, not a section of it — it never
/// gets the `.moss-heading-anchor` permalink, even though it keeps its `id`
/// (so an existing `#title`-style inbound link still resolves). Contrast
/// with `renders_heading_with_id` above, whose level-2 heading gets one.
#[test]
fn renders_level_one_heading_without_permalink_anchor() {
    let html = render(vec![Block::Heading {
        level: 1,
        children: vec![Inline::Text("Title".into())],
        id: Some("title".into()),
        legacy_id: None,
        numbered_from: None,
        named_id: false,
        contents_end: false,
        contents_label: None,
    }]);
    assert_eq!(html, "<h1 id=\"title\">Title</h1>\n");
}

#[test]
fn renders_resolved_link_internal() {
    let html = render(vec![Block::Paragraph(vec![Inline::Link {
        url: Url::resolved("docs/", UrlKind::Internal),
        title: None,
        children: vec![Inline::Text("Docs".into())],
        is_wikilink: false,
        has_pothole: false,
    }])]);
    assert_eq!(html, "<p class=\"moss-links\"><a href=\"docs/\">Docs</a></p>\n");
}

#[test]
fn renders_resolved_link_wikilink_carries_class() {
    // Wikilink class can come from either the resolved URL kind
    // OR the is_wikilink AST flag.
    let html = render(vec![Block::Paragraph(vec![Inline::Link {
        url: Url::resolved("../docs/", UrlKind::Wikilink),
        title: None,
        children: vec![Inline::Text("Docs".into())],
        is_wikilink: false,
        has_pothole: false,
    }])]);
    assert!(html.contains(r#"class="wikilink""#), "got: {html}");
}

#[test]
fn renders_link_with_is_wikilink_flag_emits_class() {
    // is_wikilink: true on a non-wikilink-kind URL still produces the wikilink class. Parser sets this for any
    // pulldown-cmark Tag::Link { link_type: LinkType::WikiLink, .. }.
    let html = render(vec![Block::Paragraph(vec![Inline::Link {
        url: Url::resolved("../docs/", UrlKind::Internal),
        title: None,
        children: vec![Inline::Text("Docs".into())],
        is_wikilink: true,
        has_pothole: false,
    }])]);
    assert!(
        html.contains(r#"class="wikilink""#),
        "is_wikilink: true should produce class=\"wikilink\"; got: {html}"
    );
}

#[test]
fn renders_resolved_image() {
    let html = render(vec![Block::Paragraph(vec![Inline::Image {
        src: Url::resolved("cat.jpg", UrlKind::Asset),
        alt: "Cat".into(),
        title: None,
        is_wikilink: false,
        wikilink_pothole: None,
        size: None,
    }])]);
    assert_eq!(html, "<p><img src=\"cat.jpg\" alt=\"Cat\" /></p>\n");
}

#[test]
fn renders_emphasis_and_strong() {
    let html = render(vec![Block::Paragraph(vec![
        Inline::Emphasis(vec![Inline::Text("em".into())]),
        Inline::Text(" ".into()),
        Inline::Strong(vec![Inline::Text("strong".into())]),
    ])]);
    assert_eq!(html, "<p><em>em</em> <strong>strong</strong></p>\n");
}

#[test]
fn renders_inline_code_with_escaping() {
    let html = render(vec![Block::Paragraph(vec![Inline::Code("a<b>c".into())])]);
    assert_eq!(html, "<p class=\"moss-code-line\"><code>a&lt;b&gt;c</code></p>\n");
}

#[test]
fn renders_unordered_list_tight() {
    let html = render(vec![Block::List {
        ordered: false,
        start: None,
        items: vec![
            vec![Block::Paragraph(vec![Inline::Text("one".into())])],
            vec![Block::Paragraph(vec![Inline::Text("two".into())])],
        ],
        item_source_lines: vec![],
    }]);
    assert_eq!(html, "<ul>\n<li>one</li>\n<li>two</li>\n</ul>\n");
}

#[test]
fn renders_ordered_list() {
    let html = render(vec![Block::List {
        ordered: true,
        start: None,
        items: vec![vec![Block::Paragraph(vec![Inline::Text("a".into())])]],
        item_source_lines: vec![],
    }]);
    assert!(html.starts_with("<ol>"));
}

#[test]
fn render_ordered_list_emits_start_attribute_when_non_default() {
    // `3. foo` should produce `<ol start="3">…</ol>`. The attribute
    // appears immediately after `<ol`, before any `data-source-line`.
    let html = render(vec![Block::List {
        ordered: true,
        start: Some(3),
        items: vec![vec![Block::Paragraph(vec![Inline::Text("a".into())])]],
        item_source_lines: vec![],
    }]);
    assert!(
        html.starts_with(r#"<ol start="3">"#),
        "expected start attr immediately after <ol, got: {html}"
    );
}

#[test]
fn render_ordered_list_omits_start_when_default_1() {
    // `start: None` is the canonical shape for "default 1." lists.
    // The renderer must NOT emit `start="1"` (semantically
    // identical to omitting the attr, but noisier).
    let html = render(vec![Block::List {
        ordered: true,
        start: None,
        items: vec![vec![Block::Paragraph(vec![Inline::Text("a".into())])]],
        item_source_lines: vec![],
    }]);
    assert!(html.starts_with("<ol>"), "expected bare <ol>, got: {html}");
    assert!(
        !html.contains("start="),
        "ordered list with default start should not emit start attr, got: {html}"
    );
}

#[test]
fn render_unordered_list_emits_no_start() {
    // Even if `start: Some(N)` were somehow set on an unordered
    // list (shouldn't happen via the parser, but defense in depth),
    // `<ul>` must never carry `start=`.
    let html = render(vec![Block::List {
        ordered: false,
        start: Some(5),
        items: vec![vec![Block::Paragraph(vec![Inline::Text("a".into())])]],
        item_source_lines: vec![],
    }]);
    assert!(html.starts_with("<ul>"), "expected bare <ul>, got: {html}");
    assert!(
        !html.contains("start="),
        "unordered list must never carry start attr, got: {html}"
    );
}

#[test]
fn renders_code_block_with_lang() {
    let html = render(vec![Block::CodeBlock {
        lang: Some("rust".into()),
        value: "fn main() {}".into(),
    }]);
    assert_eq!(
        html,
        "<div class=\"moss-code\"><pre tabindex=\"0\"><code class=\"language-rust\">fn main() {}</code></pre></div>\n"
    );
}

#[test]
fn renders_code_block_without_lang() {
    let html = render(vec![Block::CodeBlock {
        lang: None,
        value: "bare".into(),
    }]);
    assert_eq!(html, "<div class=\"moss-code\"><pre tabindex=\"0\"><code>bare</code></pre></div>\n");
}

#[test]
fn renders_thematic_break() {
    let html = render(vec![Block::ThematicBreak]);
    assert_eq!(html, "<hr />\n");
}

#[test]
fn a_block_over_several_lines_gets_its_end_beside_its_line_and_only_there() {
    let spans = BlockMeta { source_line: Some(4), source_end_line: Some(6), ..Default::default() };
    let para = render_with_meta(vec![Block::Paragraph(vec![Inline::Text("hi".into())])], vec![spans.clone()]);
    assert_eq!(para, "<p data-source-line=\"4\" data-source-end=\"6\">hi</p>\n");
    let mut unlined = String::from("<div class=\"moss-chrome\"></div>");
    super::push_source_end_attr(&mut unlined, 0, &spans);
    assert_eq!(unlined, "<div class=\"moss-chrome\"></div>", "no line of its own, no end");
}

// -----------------------------------------------------------------
// Block::Callout render shape
// -----------------------------------------------------------------

use super::super::node::{CalloutKind, Fold};

#[test]
fn renders_basic_callout_with_title() {
    let html = render(vec![Block::Callout {
        unknown_kind: None,
        group: None,
        heading: None,
        kind: CalloutKind::Note,
        fold: None,
        title: Some("Heads up".into()),
        children: vec![Block::Paragraph(vec![Inline::Text("Body.".into())])],
    }]);
    assert!(
        html.contains(r#"<div class="moss-callout callout" data-type="note">"#),
        "expected callout div with data-type, got: {html}"
    );
    assert!(
        html.contains(r#"<div class="callout-title">Heads up</div>"#),
        "expected inline title slot, got: {html}"
    );
    assert!(
        html.contains(r#"<div class="callout-content">"#),
        "expected content slot, got: {html}"
    );
    assert!(html.contains("<p>Body.</p>"), "body must render: {html}");
}

#[test]
fn renders_callout_falls_back_to_default_title() {
    let html = render(vec![Block::Callout {
        unknown_kind: None,
        group: None,
        heading: None,
        kind: CalloutKind::Warning,
        fold: None,
        title: None,
        children: vec![],
    }]);
    assert!(
        html.contains(r#"<div class="callout-title">Warning</div>"#),
        "expected capitalized fallback title, got: {html}"
    );
}

#[test]
fn a_title_less_abstract_callout_is_a_lede_with_no_label() {
    for kind in ["abstract", "summary", "tldr"] {
        let html = render_md(&format!("> [!{kind}]\n> We build the web we want to live in.\n\nMore.\n"));
        assert!(html.contains(r#"<div class="moss-callout callout" data-type="abstract">"#), "{html}");
        assert!(!html.contains("callout-title"), "no label when the author gave none: {html}");
        assert!(html.contains("We build the web"), "{html}");
    }
}

#[test]
fn a_titled_abstract_or_title_less_note_keeps_its_label() {
    let note = render_md("> [!note]\n> Body.\n");
    assert!(note.contains(r#"<div class="callout-title">Note</div>"#), "{note}");
    let titled = render_md("> [!abstract] In short\n> Body.\n");
    assert!(titled.contains(r#"<div class="callout-title">In short</div>"#), "{titled}");
}

#[test]
fn a_folded_title_less_abstract_callout_keeps_its_summary() {
    let html = render_md("> [!abstract]-\n> Body.\n");
    assert!(html.contains(r#"<summary class="callout-title">Abstract</summary>"#), "{html}");
}

#[test]
fn folded_callout_renders_closed_details_with_summary_title() {
    let html = render(vec![Block::Callout {
        unknown_kind: None,
        group: None,
        heading: None,
        kind: CalloutKind::Tip,
        fold: Some(Fold::Closed),
        title: Some("More".into()),
        children: vec![Block::Paragraph(vec![Inline::Text("Body.".into())])],
    }]);
    assert!(
        html.contains(r#"<details class="moss-callout callout" data-type="tip" data-fold="closed">"#),
        "closed callout must be a details without `open`, got: {html}"
    );
    assert!(
        html.contains(r#"<summary class="callout-title">More</summary>"#),
        "title must be the summary, got: {html}"
    );
    assert!(
        html.contains(r#"<div class="callout-content">"#) && html.contains("</details>"),
        "body stays in callout-content inside the details, got: {html}"
    );
    assert!(!html.contains("<div class=\"moss-callout"), "no div wrapper: {html}");
}

#[test]
fn unfolded_plus_callout_renders_open_details() {
    let html = render(vec![Block::Callout {
        unknown_kind: None,
        group: None,
        heading: None,
        kind: CalloutKind::Tip,
        fold: Some(Fold::Open),
        title: None,
        children: vec![],
    }]);
    assert!(
        html.contains(r#"<details class="moss-callout callout" data-type="tip" data-fold="open" open>"#),
        "`+` callout must start open, got: {html}"
    );
    assert!(
        html.contains(r#"<summary class="callout-title">Tip</summary>"#),
        "default title is still the summary, got: {html}"
    );
}

#[test]
fn callout_alias_renders_canonical_data_type_slug() {
    // tldr → abstract; ensures the canonicalized slug is what
    // appears in HTML.
    let html = render(vec![Block::Callout {
        unknown_kind: None,
        group: None,
        heading: None,
        kind: CalloutKind::Abstract,
        fold: None,
        title: Some("TL;DR".into()),
        children: vec![],
    }]);
    assert!(
        html.contains(r#"data-type="abstract""#),
        "expected canonical slug 'abstract', got: {html}"
    );
}

#[test]
fn callout_title_is_html_escaped() {
    // Title is rendered through escape_text (the same function the
    // existing renderer uses for text content). escape_text escapes
    // `<`, `>`, `&` but NOT `"` — `"` is only dangerous inside HTML
    // attribute values, and title sits between `<div>` tags as text.
    let html = render(vec![Block::Callout {
        unknown_kind: None,
        group: None,
        heading: None,
        kind: CalloutKind::Warning,
        fold: None,
        title: Some(r#"Use <script> & "quotes""#.into()),
        children: vec![],
    }]);
    assert!(
        html.contains("Use &lt;script&gt; &amp;"),
        "title must escape lt/gt/amp, got: {html}"
    );
    // No raw `<script>` may appear inside the title div.
    assert!(
        !html.contains("<div class=\"callout-title\">Use <script>"),
        "unescaped angle brackets leaked, got: {html}"
    );
}

#[test]
fn renders_blockquote_with_paragraph() {
    let html = render(vec![Block::BlockQuote(vec![Block::Paragraph(vec![
        Inline::Text("q".into()),
    ])])]);
    assert_eq!(html, "<blockquote>\n<p>q</p>\n</blockquote>\n");
}

#[test]
fn renders_table() {
    let html = render(vec![Block::Table {
        header: vec![vec![Inline::Text("A".into())]],
        rows: vec![vec![vec![Inline::Text("1".into())]]],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    }]);
    // Accessible scroll wrapper around the (semantically intact) table.
    assert!(html.contains("<div class=\"moss-table-scroll\" tabindex=\"0\">"));
    assert!(html.contains("<thead>"));
    assert!(html.contains("<tbody>"));
    // Column "A"/"1" is all-numeric → auto right-aligned (header matches).
    assert!(html.contains("<th class=\"moss-col-right\">A</th>"));
    assert!(html.contains("<td class=\"moss-col-right\">1</td>"));
}

fn text_row(cells: &[&str]) -> Vec<Vec<Inline>> {
    cells
        .iter()
        .map(|c| vec![Inline::Text((*c).into())])
        .collect()
}

#[test]
fn table_auto_right_aligns_numeric_columns_only() {
    // Real-shape row: text name, thousands-separated count, number+unit.
    let html = render(vec![Block::Table {
        header: text_row(&["播客名称", "订阅数", "更新间隔"]),
        rows: vec![
            text_row(&["海风不海风", "1,234,567", "17.1天"]),
            text_row(&["灯塔电波", "1,211,109", "6.9天"]),
        ],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    }]);
    // Text column: no alignment class on header or body.
    assert!(html.contains("<th>播客名称</th>"), "{html}");
    assert!(html.contains("<td>海风不海风</td>"), "{html}");
    // Numeric columns (plain and number+unit): header + cells right-aligned.
    assert!(
        html.contains("<th class=\"moss-col-right\">订阅数</th>"),
        "{html}"
    );
    assert!(
        html.contains("<td class=\"moss-col-right\">1,234,567</td>"),
        "{html}"
    );
    assert!(
        html.contains("<td class=\"moss-col-right\">17.1天</td>"),
        "{html}"
    );
}

#[test]
fn table_honors_gfm_alignment_over_numeric_detection() {
    // Author explicitly LEFT-aligned a numeric column and CENTERed a text
    // one; both overrides win over auto-detection.
    let html = render(vec![Block::Table {
        header: text_row(&["N", "M"]),
        rows: vec![text_row(&["1", "x"])],
        alignments: vec![ColumnAlignment::Left, ColumnAlignment::Center],
        header_source_line: None,
        row_source_lines: vec![],
    }]);
    assert!(html.contains("<td>1</td>"), "author Left must win: {html}");
    assert!(
        html.contains("<th class=\"moss-col-center\">M</th>"),
        "{html}"
    );
    assert!(
        html.contains("<td class=\"moss-col-center\">x</td>"),
        "{html}"
    );
}

#[test]
fn table_mixed_column_below_threshold_stays_left() {
    // 2 of 5 cells numeric (40% < 80%) → column stays left, no right class.
    let html = render(vec![Block::Table {
        header: text_row(&["Col"]),
        rows: vec![
            text_row(&["第1名"]),
            text_row(&["12"]),
            text_row(&["abc"]),
            text_row(&["34"]),
            text_row(&["N/A"]),
        ],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    }]);
    assert!(
        html.contains("<td>12</td>"),
        "no right-align expected: {html}"
    );
    assert!(
        !html.contains("moss-col-right"),
        "sub-threshold column must stay left: {html}"
    );
}

#[test]
fn table_always_wraps_in_scroll_container() {
    let html = render(vec![Block::Table {
        header: text_row(&["a", "b"]),
        rows: vec![text_row(&["x", "y"])],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    }]);
    assert!(html.contains("<div class=\"moss-table-scroll\" tabindex=\"0\">"));
    assert!(html.trim_end().ends_with("</div>"));
}

#[test]
fn cell_reads_as_number_matrix() {
    for s in [
        "1",
        "28",
        "1,234,567",
        "17.1天",
        "7.1天",
        "99%",
        "¥1,200",
        "-5",
        "3.5k",
        "1,200人",
    ] {
        assert!(cell_reads_as_number(s), "should read as number: {s:?}");
    }
    for s in [
        "",
        "第1名",
        "2020-2021",
        "治愈陪伴",
        "LUMEN露门",
        "N/A",
        "abc",
    ] {
        assert!(!cell_reads_as_number(s), "should NOT read as number: {s:?}");
    }
}

#[test]
fn table_partial_gfm_alignment_auto_detects_unmarked_columns() {
    // alignments = [None, Center, None]: col0 (numeric) auto-right-aligns,
    // col1 honors the GFM center, col2 (text) stays left. Confirms
    // per-column resolution mixes author intent and detection correctly.
    let html = render(vec![Block::Table {
        header: text_row(&["N", "C", "T"]),
        rows: vec![text_row(&["1", "x", "aa"]), text_row(&["2", "y", "bb"])],
        alignments: vec![
            ColumnAlignment::None,
            ColumnAlignment::Center,
            ColumnAlignment::None,
        ],
        header_source_line: None,
        row_source_lines: vec![],
    }]);
    assert!(
        html.contains("<td class=\"moss-col-right\">1</td>"),
        "col0 numeric → right: {html}"
    );
    assert!(
        html.contains("<td class=\"moss-col-center\">x</td>"),
        "col1 GFM center: {html}"
    );
    assert!(html.contains("<td>aa</td>"), "col2 text → left: {html}");
}

#[test]
fn table_header_only_no_body_is_valid() {
    // No body rows: wrapper + thead, no tbody, no numeric detection, no panic.
    let html = render(vec![Block::Table {
        header: text_row(&["A", "B"]),
        rows: vec![],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    }]);
    assert!(html.contains("<div class=\"moss-table-scroll\" tabindex=\"0\">"));
    assert!(html.contains("<thead>"));
    assert!(!html.contains("<tbody>"), "no rows → no tbody: {html}");
    assert!(
        !html.contains("moss-col-right"),
        "no body → no detection: {html}"
    );
    assert!(html.trim_end().ends_with("</div>"));
}

#[test]
fn renders_other_block_passes_html_through() {
    let html = render(vec![Block::Other("<custom></custom>".into())]);
    assert_eq!(html, "<custom></custom>");
}

#[test]
fn text_escapes_lt_gt_amp() {
    let html = render(vec![Block::Paragraph(vec![Inline::Text("a<b>c&d".into())])]);
    assert_eq!(html, "<p>a&lt;b&gt;c&amp;d</p>\n");
}

#[test]
fn round_trips_parse_to_render_for_canonical_doc() {
    // End-to-end: post-resolve markdown → parse → simulate visit
    // (mark every URL Internal) → render → check shape.
    //
    // The parser populates Block::Heading.id with the
    // Obsidian anchor slug, so the rendered <h1> carries id="title" — but,
    // since a level-1 heading is never a permalink target, no `.moss-heading-anchor`.
    let md = "# Title\n\npara with [link](docs/) and *em*.\n";
    let mut doc = super::super::parser::parse(md);
    super::super::visit::visit_urls_mut(&mut doc, |u| match u {
        Url::Unresolved(s) => *u = Url::resolved(s.clone(), UrlKind::Internal),
        _ => {}
    });
    let html = render_document(&doc, &DefaultHooks::new());
    assert!(html.contains(r##"<h1 id="title">Title</h1>"##), "got: {html}");
    assert!(html.contains(r#"<a href="docs/">link</a>"#));
    assert!(html.contains("<em>em</em>"));
}

// -----------------------------------------------------------------
// Block::Figure render
// -----------------------------------------------------------------

#[test]
fn figure_renders_with_caption() {
    // Canonical shape: <figure class="moss-image">{inner img}{figcaption}</figure>.
    // DefaultHooks::new() has no snapshot, so inner is the bare <img>
    // (test path). Production wires DefaultHooks::with_snapshot which
    // routes inner through synth — same shape, richer attrs.
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("logo.png", UrlKind::Asset),
            alt: "A logo".into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: Some(vec![Inline::Text("A logo".into())]),
        width: None,
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(
        html.starts_with(r#"<figure class="moss-image">"#),
        "expected figure wrap, got: {html}"
    );
    assert!(html.contains(r#"src="logo.png""#), "got: {html}");
    // An alt that only repeats the caption would be announced twice (once as
    // the accessible name, once as the caption), so it goes out empty.
    assert!(html.contains(r#"alt="""#), "got: {html}");
    assert!(
        html.contains("<figcaption>A logo</figcaption>"),
        "got: {html}"
    );
    assert_eq!(
        html.matches("A logo").count(),
        1,
        "caption text must appear exactly once (caption only): {html}"
    );
    assert!(html.ends_with("</figure>\n"), "got: {html}");
}

#[test]
fn figure_without_caption_keeps_alt_as_the_accessible_name() {
    // The other half of the rule: no `<figcaption>` means nothing else
    // describes the image, so `alt` is its ONLY accessible name and must
    // survive. (Reachable via a width-only embed, e.g. `![[p.jpg|55%]]`
    // carrying an alt, and via any future caption-less figure.)
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("p.jpg", UrlKind::Asset),
            alt: "A photo of the wall".into(),
            title: None,
            is_wikilink: true,
            wikilink_pothole: None,
            size: None,
        },
        caption: None,
        width: Some("55%".to_string()),
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(
        html.contains(r#"alt="A photo of the wall""#),
        "an uncaptioned figure must keep its alt: {html}"
    );
    assert!(!html.contains("<figcaption"), "got: {html}");
}

#[test]
fn wikilink_alias_lands_in_the_caption_only_not_also_in_alt() {
    // `![[cover.jpg|credit line]]` puts the alias in the caption only;
    // repeating it in `alt=` makes assistive tech read it twice. This is the
    // no-graph (parser) twin of the dispatcher path in
    // `resolve::wikilink_dispatch`.
    let md = "![[cover.jpg|Photo: Kyiv memorial wall]]\n";
    let mut doc = super::super::parser::parse(md);
    super::super::visit::visit_urls_mut(&mut doc, |u| {
        if let Url::Unresolved(s) = u {
            *u = Url::resolved(s.clone(), UrlKind::Asset)
        }
    });
    let html = render_document(&doc, &DefaultHooks::new());
    assert!(
        html.contains("<figcaption>Photo: Kyiv memorial wall</figcaption>"),
        "alias must still be the visible caption: {html}"
    );
    assert!(
        html.contains(r#"alt="""#),
        "alias must NOT repeat in alt: {html}"
    );
}

#[test]
fn figure_with_empty_alt_has_empty_alt_not_a_copy_of_the_caption() {
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("lake.png", UrlKind::Asset),
            alt: String::new(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: Some(vec![Inline::Emphasis(vec![Inline::Text("Lake".into())])]),
        width: None,
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(html.contains(r#"alt="""#), "got: {html}");
}

#[test]
fn figure_alt_equal_to_the_caption_after_trimming_is_empty() {
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("lake.png", UrlKind::Asset),
            alt: " Lake ".into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: Some(vec![Inline::Emphasis(vec![Inline::Text("Lake".into())])]),
        width: None,
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(html.contains(r#"alt="""#), "got: {html}");
}

#[test]
fn figure_with_explicit_alt_keeps_it_apart_from_the_caption() {
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("lake.png", UrlKind::Asset),
            alt: "A lake under a pink sky".into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: Some(vec![Inline::Text("Hiroshige, 1833. CC0.".into())]),
        width: None,
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(html.contains(r#"alt="A lake under a pink sky""#), "got: {html}");
    assert!(html.contains("<figcaption>Hiroshige, 1833. CC0.</figcaption>"), "got: {html}");
}

#[test]
fn uncaptioned_wikilink_alias_stays_in_alt() {
    // The trap case: with `implicit_figure = false` there is no figure and
    // no caption, so the alias is the image's only accessible name. It
    // must stay in `alt=` — stripping it here would silently un-name every
    // image on an opted-out site.
    let md = "![[cover.jpg|Photo: Kyiv memorial wall]]\n";
    let cfg = super::super::parser::ParseConfig {
        implicit_figure: false,
        ..Default::default()
    };
    let mut doc = super::super::parser::parse_with_config(md, &cfg);
    super::super::visit::visit_urls_mut(&mut doc, |u| {
        if let Url::Unresolved(s) = u {
            *u = Url::resolved(s.clone(), UrlKind::Asset)
        }
    });
    let html = render_document(&doc, &DefaultHooks::new());
    assert!(!html.contains("<figure"), "got: {html}");
    assert!(
        html.contains(r#"alt="Photo: Kyiv memorial wall""#),
        "an uncaptioned image keeps the alias as its accessible name: {html}"
    );
}

#[test]
fn inline_wikilink_alias_inside_prose_stays_in_alt() {
    // Same trap, different shape: an image embedded mid-paragraph never
    // becomes a figure, so its alias is the only accessible name.
    let md = "Text before ![[cover.jpg|Photo: Kyiv memorial wall]] text after\n";
    let mut doc = super::super::parser::parse(md);
    super::super::visit::visit_urls_mut(&mut doc, |u| {
        if let Url::Unresolved(s) = u {
            *u = Url::resolved(s.clone(), UrlKind::Asset)
        }
    });
    let html = render_document(&doc, &DefaultHooks::new());
    assert!(!html.contains("<figcaption"), "got: {html}");
    assert!(
        html.contains(r#"alt="Photo: Kyiv memorial wall""#),
        "got: {html}"
    );
}

#[test]
fn figure_renders_without_caption_when_none() {
    // Empty-alt case: caption: None → no <figcaption> element.
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("x.png", UrlKind::Asset),
            alt: String::new(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: None,
        width: None,
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(html.contains("<figure"), "got: {html}");
    assert!(
        !html.contains("<figcaption"),
        "expected no figcaption, got: {html}"
    );
    assert!(html.contains("</figure>"), "got: {html}");
}

#[test]
fn figure_renders_no_figcaption_for_empty_caption_vec() {
    // Defensive: caption: Some(vec![]) is treated identically to None.
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("x.png", UrlKind::Asset),
            alt: "x".into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: Some(vec![]),
        width: None,
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(!html.contains("<figcaption"), "got: {html}");
}

// Editor Image UX (2026-06-04): a `%`-suffixed Figure width renders as
// an inline style="width:NN%"; a named token stays data-width=.
// -----------------------------------------------------------------

#[test]
fn figure_percent_width_emits_inline_style() {
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("pic.jpg", UrlKind::Asset),
            alt: "alt".into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: None,
        width: Some("55%".to_string()),
        align: None,
        class_names: vec![],
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(
        html.contains(r#"<figure class="moss-image" style="width:55%""#),
        "got: {html}"
    );
    assert!(
        !html.contains("data-width="),
        "percent must not emit data-width: {html}"
    );
}

#[test]
fn figure_named_width_still_emits_data_width() {
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("pic.jpg", UrlKind::Asset),
            alt: "alt".into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: None,
        width: Some("wide".to_string()),
        align: None,
        class_names: vec![],
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(html.contains(r#"data-width="wide""#), "got: {html}");
    assert!(
        !html.contains("style=\"width"),
        "named token must not emit style: {html}"
    );
}

#[test]
fn figure_caption_escapes_html_unsafe_chars() {
    // Caption is a Vec<Inline>; Inline::Text passes through
    // escape_text. The figure renderer must NOT double-escape; the
    // existing inline path is the single source of escaping.
    let html = render(vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("p.jpg", UrlKind::Asset),
            alt: "a<b>c".into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: Some(vec![Inline::Text("a<b>c".into())]),
        width: None,
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }]);
    assert!(
        html.contains("<figcaption>a&lt;b&gt;c</figcaption>"),
        "got: {html}"
    );
}

#[test]
fn figure_end_to_end_from_parser_to_render() {
    // Parse → visit (resolve URL) → render: covers the full path.
    let md = "![A photo](photo.jpg)\n";
    let mut doc = super::super::parser::parse(md);
    super::super::visit::visit_urls_mut(&mut doc, |u| match u {
        Url::Unresolved(s) => *u = Url::resolved(s.clone(), UrlKind::Asset),
        _ => {}
    });
    let html = render_document(&doc, &DefaultHooks::new());
    assert!(
        html.contains(r#"<figure class="moss-image">"#),
        "expected figure, got: {html}"
    );
    assert!(html.contains(r#"src="photo.jpg""#), "got: {html}");
    assert!(
        html.contains("<figcaption>A photo</figcaption>"),
        "got: {html}"
    );
}

#[test]
fn paragraph_with_image_and_text_does_not_become_figure() {
    // End-to-end regression guard: ![img](u) caption text MUST stay
    // as a paragraph (not get the figure wrap) so the prose isn't
    // swallowed. Mirrors the parser-side guard `image_with_caption_text_does_not_promote`.
    let md = "![alt](a.jpg) plain text\n";
    let mut doc = super::super::parser::parse(md);
    super::super::visit::visit_urls_mut(&mut doc, |u| match u {
        Url::Unresolved(s) => *u = Url::resolved(s.clone(), UrlKind::Asset),
        _ => {}
    });
    let html = render_document(&doc, &DefaultHooks::new());
    assert!(
        !html.contains("<figure"),
        "image+text must not be wrapped in figure, got: {html}"
    );
    assert!(html.contains("plain text"), "got: {html}");
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "visit_urls_mut missing")]
fn unresolved_url_in_link_panics_in_debug() {
    // Critical contract: the bypass class is a debug-time crash.
    let _ = render(vec![Block::Paragraph(vec![Inline::Link {
        url: Url::unresolved("docs/"),
        title: None,
        children: vec![],
        is_wikilink: false,
        has_pothole: false,
    }])]);
}

// -----------------------------------------------------------------
// BlockMeta → data-source-line
// emission.
// -----------------------------------------------------------------

/// Render with explicit per-block meta. Helper for the source-line tests.
fn render_with_meta(blocks: Vec<Block>, meta: Vec<BlockMeta>) -> String {
    let doc = Document::from_blocks_with_meta(blocks, meta);
    render_document(&doc, &DefaultHooks::new())
}

#[test]
fn paragraph_emits_data_source_line_when_meta_set() {
    let html = render_with_meta(
        vec![Block::Paragraph(vec![Inline::Text("hi".into())])],
        vec![BlockMeta {
            source_line: Some(7),
            ..Default::default()
        }],
    );
    assert_eq!(html, "<p data-source-line=\"7\">hi</p>\n");
}

#[test]
fn heading_emits_data_source_line_through_hook() {
    let html = render_with_meta(
        setup_heading(),
        vec![BlockMeta { source_line: Some(3), ..Default::default() }],
    );
    assert!(
            html.contains(r##"<h2 id="setup" data-source-line="3"><span class="moss-heading-end">Setup<a class="moss-heading-anchor" href="#setup" aria-label="Permalink to this section"></a></span></h2>"##),
            "got: {html}"
        );
}

#[test]
fn list_blockquote_codeblock_table_hr_emit_data_source_line() {
    // Each block type that the legacy transform_events annotated
    // must emit `data-source-line` when meta carries it. Single
    // smoke test covering every top-level block kind.
    let blocks = vec![
        Block::BlockQuote(vec![Block::Paragraph(vec![Inline::Text("q".into())])]),
        Block::List {
            ordered: false,
            start: None,
            items: vec![vec![Block::Paragraph(vec![Inline::Text("a".into())])]],
            item_source_lines: vec![],
        },
        Block::List {
            ordered: true,
            start: None,
            items: vec![vec![Block::Paragraph(vec![Inline::Text("b".into())])]],
            item_source_lines: vec![],
        },
        Block::CodeBlock {
            lang: Some("rust".into()),
            value: "x".into(),
        },
        Block::Table {
            header: vec![vec![Inline::Text("H".into())]],
            rows: vec![vec![vec![Inline::Text("c".into())]]],
            alignments: Vec::new(),
            header_source_line: None,
            row_source_lines: vec![],
        },
        Block::ThematicBreak,
    ];
    let meta = vec![
        BlockMeta {
            source_line: Some(1),
            ..Default::default()
        },
        BlockMeta {
            source_line: Some(2),
            ..Default::default()
        },
        BlockMeta {
            source_line: Some(3),
            ..Default::default()
        },
        BlockMeta {
            source_line: Some(4),
            ..Default::default()
        },
        BlockMeta {
            source_line: Some(5),
            ..Default::default()
        },
        BlockMeta {
            source_line: Some(6),
            ..Default::default()
        },
    ];
    let html = render_with_meta(blocks, meta);
    assert!(
        html.contains(r#"<blockquote data-source-line="1">"#),
        "blockquote missing: {html}"
    );
    assert!(
        html.contains(r#"<ul data-source-line="2">"#),
        "ul missing: {html}"
    );
    assert!(
        html.contains(r#"<ol data-source-line="3">"#),
        "ol missing: {html}"
    );
    assert!(
        html.contains(r#"<pre tabindex="0" data-source-line="4">"#),
        "pre missing: {html}"
    );
    assert!(
        html.contains(r#"<table data-source-line="5">"#),
        "table missing: {html}"
    );
    assert!(
        html.contains(r#"<hr data-source-line="6" />"#),
        "hr missing: {html}"
    );
}

#[test]
fn list_emits_per_li_data_source_line_when_parser_tracks() {
    // `<li>` carries `data-source-line="N"` when the parser populated
    // `item_source_lines`, for proportional scroll-sync interpolation. The
    // outer `<ul>` carries BlockMeta.source_line separately.
    let blocks = vec![Block::List {
        ordered: false,
        start: None,
        items: vec![
            vec![Block::Paragraph(vec![Inline::Text("one".into())])],
            vec![Block::Paragraph(vec![Inline::Text("two".into())])],
            vec![Block::Paragraph(vec![Inline::Text("three".into())])],
        ],
        item_source_lines: vec![Some(10), Some(11), Some(12)],
    }];
    let meta = vec![BlockMeta {
        source_line: Some(10),
        ..Default::default()
    }];
    let html = render_with_meta(blocks, meta);
    assert!(
        html.contains(r#"<ul data-source-line="10">"#),
        "ul opener missing: {html}"
    );
    assert!(
        html.contains(r#"<li data-source-line="10">one</li>"#),
        "li 10 missing: {html}"
    );
    assert!(
        html.contains(r#"<li data-source-line="11">two</li>"#),
        "li 11 missing: {html}"
    );
    assert!(
        html.contains(r#"<li data-source-line="12">three</li>"#),
        "li 12 missing: {html}"
    );
}

#[test]
fn list_omits_li_data_source_line_when_parser_did_not_track() {
    // When `item_source_lines` is empty (default — parser ran with
    // `emit_source_lines: false`), no per-`<li>` attribute is emitted.
    // Locks the publish-build invariant: byte-identical output to the
    // pre-followup renderer.
    let blocks = vec![Block::List {
        ordered: false,
        start: None,
        items: vec![
            vec![Block::Paragraph(vec![Inline::Text("a".into())])],
            vec![Block::Paragraph(vec![Inline::Text("b".into())])],
        ],
        item_source_lines: vec![],
    }];
    let html = render_with_meta(blocks, vec![BlockMeta::default()]);
    assert_eq!(html, "<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n");
}

#[test]
fn table_emits_per_tr_data_source_line_when_parser_tracks() {
    // Header `<tr>` carries `header_source_line`; each body `<tr>`
    // carries the matching `row_source_lines[i]`.
    let blocks = vec![Block::Table {
        header: vec![vec![Inline::Text("H".into())]],
        rows: vec![
            vec![vec![Inline::Text("1".into())]],
            vec![vec![Inline::Text("2".into())]],
            vec![vec![Inline::Text("3".into())]],
        ],
        alignments: Vec::new(),
        header_source_line: Some(5),
        row_source_lines: vec![Some(7), Some(8), Some(9)],
    }];
    let meta = vec![BlockMeta {
        source_line: Some(5),
        ..Default::default()
    }];
    let html = render_with_meta(blocks, meta);
    assert!(
        html.contains(r#"<table data-source-line="5">"#),
        "table opener missing: {html}"
    );
    assert!(html.contains(r#"<thead>"#), "thead missing: {html}");
    // Header row line — note the header tr is on the marker line
    // because pulldown-cmark anchors the head row to the line of the
    // `| h |` header markdown row.
    // Column H/1/2/3 is all-numeric → cells carry moss-col-right; the
    // per-`<tr>` source-line annotation is unaffected.
    assert!(
        html.contains(r#"<tr data-source-line="5"><th class="moss-col-right">H</th>"#),
        "head tr missing: {html}"
    );
    assert!(
        html.contains(r#"<tr data-source-line="7"><td class="moss-col-right">1</td>"#),
        "body tr 7 missing: {html}"
    );
    assert!(
        html.contains(r#"<tr data-source-line="8"><td class="moss-col-right">2</td>"#),
        "body tr 8 missing: {html}"
    );
    assert!(
        html.contains(r#"<tr data-source-line="9"><td class="moss-col-right">3</td>"#),
        "body tr 9 missing: {html}"
    );
}

#[test]
fn table_omits_tr_data_source_line_when_parser_did_not_track() {
    // Publish-build invariant: byte-identical output to pre-followup.
    let blocks = vec![Block::Table {
        header: vec![vec![Inline::Text("A".into())]],
        rows: vec![vec![vec![Inline::Text("1".into())]]],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    }];
    let html = render_with_meta(blocks, vec![BlockMeta::default()]);
    // No `data-source-line` anywhere — the table opener also has
    // BlockMeta::default() (None), so the entire `<table>...</table>`
    // block is annotation-free.
    assert!(
        !html.contains("data-source-line"),
        "no annotation expected: {html}"
    );
    assert!(html.contains("<thead>"));
    // Numeric column → right-aligned cells (annotation-free otherwise).
    assert!(html.contains("<tr><th class=\"moss-col-right\">A</th></tr>"));
    assert!(html.contains("<tr><td class=\"moss-col-right\">1</td></tr>"));
}

#[test]
fn table_with_a_blank_header_row_omits_the_thead() {
    // A GFM table with an empty header row (`| | |`) would otherwise draw its
    // header border under the table's own top border, a double line.
    let blank_header = Block::Table {
        header: vec![vec![], vec![Inline::Text("  ".into())]],
        rows: vec![vec![vec![Inline::Text("1".into())], vec![Inline::Text("2".into())]]],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    };
    let html = render_with_meta(vec![blank_header], vec![BlockMeta::default()]);
    assert!(!html.contains("<thead>"), "blank header must not render a thead: {html}");
    assert!(html.contains("<tbody>"), "body rows must still render: {html}");

    let labelled_header = Block::Table {
        header: vec![vec![Inline::Text("A".into())], vec![]],
        rows: vec![vec![vec![Inline::Text("1".into())], vec![Inline::Text("2".into())]]],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    };
    let html = render_with_meta(vec![labelled_header], vec![BlockMeta::default()]);
    assert!(html.contains("<thead>"), "a header with any text keeps its thead: {html}");

    // A cell that is only a code span or a link has no text node to trim, but
    // it is still a visible heading, so its thead must survive.
    let code_header = Block::Table {
        header: vec![vec![Inline::Code("x".into())]],
        rows: vec![vec![vec![Inline::Text("1".into())]]],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    };
    let html = render_with_meta(vec![code_header], vec![BlockMeta::default()]);
    assert!(html.contains("<thead>"), "a code-only header keeps its thead: {html}");

    let link_header = Block::Table {
        header: vec![vec![Inline::Link {
            url: Url::resolved("docs/", UrlKind::Internal),
            title: None,
            children: vec![Inline::Text("Docs".into())],
            is_wikilink: false,
            has_pothole: false,
        }]],
        rows: vec![vec![vec![Inline::Text("1".into())]]],
        alignments: Vec::new(),
        header_source_line: None,
        row_source_lines: vec![],
    };
    let html = render_with_meta(vec![link_header], vec![BlockMeta::default()]);
    assert!(html.contains("<thead>"), "a link-only header keeps its thead: {html}");
}

#[test]
fn figure_emits_data_source_line_on_outer_tag() {
    let blocks = vec![Block::Figure {
        image: Inline::Image {
            src: Url::resolved("p.jpg", UrlKind::Asset),
            alt: "A".into(),
            title: None,
            is_wikilink: false,
            wikilink_pothole: None,
            size: None,
        },
        caption: Some(vec![Inline::Text("A".into())]),
        width: None,
        align: None,
        class_names: Vec::new(),
        display: Default::default(),
        italic_caption: false,
        link: None,
    }];
    let meta = vec![BlockMeta {
        source_line: Some(9),
        ..Default::default()
    }];
    let html = render_with_meta(blocks, meta);
    assert!(
        html.contains(r#"<figure class="moss-image" data-source-line="9">"#),
        "got: {html}"
    );
}

#[test]
fn no_data_source_line_when_meta_none() {
    // Default `Document::from_blocks` creates meta vec of all
    // `BlockMeta::default()`; nothing should leak.
    let html = render(vec![
        Block::Paragraph(vec![Inline::Text("hi".into())]),
        Block::ThematicBreak,
    ]);
    assert!(
        !html.contains("data-source-line"),
        "default render must NOT emit data-source-line, got: {html}"
    );
}

#[test]
fn end_to_end_parse_with_config_emits_data_source_line() {
    // The full path: parse_with_config → visit_urls_mut → render_document.
    let tail = vec!["word"; 80].join(" ");
    let md = format!("# Title\n\nfirst paragraph\n\n## Sub\n\nsecond paragraph\n\n## A\n\n{tail}\n\n## B\n\n{tail}\n");
    let config = super::super::parser::ParseConfig {
            blocks: None,
        emit_source_lines: true,
        implicit_figure: true,
        source_lines: None,
        warning_line_offset: 0,
        math: false,
        hard_line_breaks: false,
    };
    let mut doc = super::super::parser::parse_with_config(&md, &config);
    super::super::visit::visit_urls_mut(&mut doc, |u| match u {
        Url::Unresolved(s) => *u = Url::resolved(s.clone(), UrlKind::Internal),
        _ => {}
    });
    let html = render_document(&doc, &DefaultHooks::new());
    assert!(
            html.contains(r##"<h1 id="title" data-source-line="1">Title</h1>"##),
            "H1 should carry data-source-line=1 and no permalink anchor: {html}"
        );
    assert!(
        html.contains(r#"<p data-source-line="3">first paragraph</p>"#),
        "first paragraph should carry data-source-line=3: {html}"
    );
    assert!(
            html.contains(r##"<h2 id="sub" data-source-line="5"><span class="moss-heading-end">Sub<a class="moss-heading-anchor" href="#sub" aria-label="Permalink to this section"></a></span></h2>"##),
            "H2 should carry data-source-line=5: {html}"
        );
    assert!(
        html.contains(r#"<p data-source-line="7">second paragraph</p>"#),
        "second paragraph should carry data-source-line=7: {html}"
    );
}

// ── Grid `scroll` emission ───────────────────────────────────────

/// Four cells against three columns, so `scroll: true` actually overflows
/// the row and `GridShortcode::is_scroll_row()` (but not
/// `fits_without_scrolling()`) reads true — the emission tests below need a
/// grid that overflows at every width, not just one that asked to scroll.
fn grid(scroll: bool, label: Option<&str>) -> Block {
    grid_with_cells(scroll, label, 4)
}

fn grid_with_cells(scroll: bool, label: Option<&str>, cell_count: usize) -> Block {
    Block::Shortcode(Shortcode::Grid(GridShortcode {
        columns: 3,
        scroll,
        label: label.map(str::to_string),
        cells: (0..cell_count)
            .map(|_| vec![Block::Paragraph(vec![Inline::Text("A".into())])])
            .collect(),
        ..Default::default()
    }))
}

#[test]
fn grid_scroll_emits_data_scroll_and_tabindex() {
    let html = render(vec![grid(true, None)]);
    assert!(
        html.contains(r#"<div class="moss-grid" data-columns="3" data-scroll tabindex="0">"#),
        "got: {html}"
    );
    assert!(!html.contains("role="), "no label -> no role: {html}");
    assert!(!html.contains("aria-label"), "no label -> no aria-label: {html}");
}

#[test]
fn grid_scroll_with_label_emits_region_and_aria_label() {
    let html = render(vec![grid(true, Some("Related articles"))]);
    assert!(
        html.contains(
            r#"<div class="moss-grid" data-columns="3" data-scroll tabindex="0" role="region" aria-label="Related articles">"#
        ),
        "got: {html}"
    );
}

#[test]
fn grid_scroll_label_is_html_escaped() {
    let html = render(vec![grid(true, Some(r#"A & B <c>"#))]);
    assert!(
        html.contains(r#"aria-label="A &amp; B &lt;c&gt;""#),
        "got: {html}"
    );
}

#[test]
fn grid_without_scroll_emits_no_scroll_attrs() {
    let html = render(vec![grid(false, None)]);
    assert!(!html.contains("data-scroll"), "got: {html}");
    assert!(!html.contains("tabindex"), "got: {html}");
}

#[test]
fn grid_label_without_scroll_emits_nothing_extra() {
    // `label` only means something alongside `scroll`; on its own it must
    // not leak an aria-label/role onto a grid that never becomes a scroll
    // region.
    let html = render(vec![grid(false, Some("Ignored"))]);
    assert!(!html.contains("aria-label"), "got: {html}");
    assert!(!html.contains("role="), "got: {html}");
    assert!(!html.contains("data-scroll"), "got: {html}");
}

/// Owner's rule: a `{scroll}` row whose cards already fit its column count
/// still IS a scroll row — it renders like the plain grid on a wide screen,
/// but becomes a real scroller once the viewport narrows — so it still gets
/// `data-scroll`/`tabindex`, plus `data-fits` marking the wide-screen
/// plain-grid case for the stylesheet. Only a single cell has nothing to
/// scroll at any width and opts all the way back out. Exact attribute
/// strings, 1 through 4 cells against `columns=3`.
#[test]
fn grid_scroll_emission_by_cell_count_at_columns_3() {
    let one = render(vec![grid_with_cells(true, None, 1)]);
    assert!(
        one.starts_with(r#"<div class="moss-grid" data-columns="3">"#),
        "1 cell: nothing to scroll, plain grid: {one}"
    );

    let two = render(vec![grid_with_cells(true, None, 2)]);
    assert!(
        two.starts_with(r#"<div class="moss-grid" data-columns="3" data-scroll data-fits tabindex="0">"#),
        "2 cells <= 3 columns: fits, still a scroll row: {two}"
    );

    let three = render(vec![grid_with_cells(true, None, 3)]);
    assert!(
        three.starts_with(r#"<div class="moss-grid" data-columns="3" data-scroll data-fits tabindex="0">"#),
        "3 cells == 3 columns: fits, still a scroll row: {three}"
    );

    let four = render(vec![grid_with_cells(true, None, 4)]);
    assert!(
        four.starts_with(r#"<div class="moss-grid" data-columns="3" data-scroll tabindex="0">"#),
        "4 cells > 3 columns: overflows, no data-fits: {four}"
    );
    assert!(!four.contains("data-fits"), "got: {four}");
}

#[test]
fn grid_scroll_with_more_cells_than_columns_still_scrolls() {
    let html = render(vec![grid_with_cells(true, None, 4)]);
    assert!(html.contains("data-scroll"), "4 cells over 3 columns should scroll: {html}");
}

fn render_markdown(md: &str) -> String {
    let doc = super::super::parser::parse(md);
    render_document(&doc, &DefaultHooks::new())
}

#[test]
fn renders_definition_list_as_one_dl_with_dt_dd_pairs() {
    let html = render_markdown("Set Design\n: Ines Varga\n\nLighting\n: Ada Ng\n");
    assert_eq!(html.matches("<dl").count(), 1, "{html}");
    assert_eq!(html.matches("<dt>").count(), 2, "{html}");
    assert_eq!(html.matches("<dd>").count(), 2, "{html}");
    assert!(
        html.contains("<dt>Set Design</dt>\n<dd>Ines Varga</dd>"),
        "{html}"
    );
}

#[test]
fn definition_list_keeps_inline_emphasis_in_term_and_definition() {
    let html = render_markdown("*Set* Design\n: **Caleb** Wertenbaker\n");
    assert!(html.contains("<dt><em>Set</em> Design</dt>"), "{html}");
    assert!(html.contains("<dd><strong>Caleb</strong> Wertenbaker</dd>"), "{html}");
}


#[test]
fn footnote_marker_inside_definition_is_numbered_in_document_order() {
    let html = render_markdown(
        "Term\n: text[^1]\n\nBody[^2]\n\n[^1]: note one\n\n[^2]: note two\n",
    );
    let dd = html
        .split("<dd>")
        .nth(1)
        .and_then(|s| s.split("</dd>").next())
        .unwrap_or("");
    assert!(dd.starts_with("text") && dd.len() > "text".len(), "{html}");
    let endnotes = html.split("</dl>").nth(1).unwrap_or("");
    let one = endnotes.find("note one");
    let two = endnotes.find("note two");
    assert!(one.is_some() && two.is_some() && one < two, "{html}");
}

fn collage_grid(cell_count: usize) -> Block {
    Block::Shortcode(Shortcode::Grid(GridShortcode {
        columns: 1,
        collage: true,
        cells: (0..cell_count)
            .map(|_| vec![Block::Paragraph(vec![Inline::Text("A".into())])])
            .collect(),
        ..Default::default()
    }))
}

#[test]
fn grid_collage_emits_flag_and_tile_count() {
    for n in [3, 7, 9] {
        let html = render(vec![collage_grid(n)]);
        assert!(
            html.contains(&format!(r#"<div class="moss-grid" data-columns="1" data-collage data-count="{n}">"#)),
            "got: {html}"
        );
    }
}

#[test]
fn grid_collage_outside_three_to_nine_is_a_plain_grid() {
    for n in [1, 2, 10] {
        let html = render(vec![collage_grid(n)]);
        assert!(!html.contains("data-collage") && !html.contains("data-count"), "got: {html}");
    }
}

/// What an editor writes when it sets a picture's position must be what the build reads.
#[test]
fn a_position_an_editor_writes_crops_the_picture_and_keeps_its_address() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/position.vectors.json")).unwrap();
    let mut checked = 0;
    for r in vectors["embed_writes"].as_array().unwrap() {
        let Some(src) = r["src"].as_str() else { continue };
        let written = r["written"].as_str().unwrap();
        checked += 1;
        let mut doc = super::super::parser::parse(written);
        crate::ast::visit_urls_mut(&mut doc, |url| {
            if let Url::Unresolved(s) = url {
                *url = Url::resolved(s.clone(), UrlKind::Internal);
            }
        });
        let html = render_document(&doc, &DefaultHooks::new());
        let note = &r["note"];
        assert!(html.contains(&format!(r#"src="{src}""#)), "{note}: `{written}` must keep its address: {html}");
        let crop = format!("object-position:{}", r["object_position"].as_str().unwrap());
        assert!(html.contains(&crop), "{note}: `{written}` must crop to {crop}: {html}");
        if let Some(alt) = r["alt"].as_str() {
            assert!(html.contains(&format!(r#"alt="{alt}""#)), "{note}: `{written}` must keep its alt: {html}");
        }
    }
    assert!(checked >= 3, "an empty or truncated fixture would pass vacuously");
}

#[test]
fn an_image_inside_a_link_reads_its_alt_words_like_a_bare_image() {
    for md in [
        "[![A lake|focus:10%,20%|](a.png)](/x)",
        "[![A lake|focus:10%,20%|](a.png)\n**label**](/x)",
    ] {
        let mut doc = super::super::parser::parse(md);
        crate::ast::visit_urls_mut(&mut doc, |url| {
            if let Url::Unresolved(s) = url {
                *url = Url::resolved(s.clone(), UrlKind::Internal);
            }
        });
        let html = render_document(&doc, &DefaultHooks::new());
        assert!(html.contains(r#"alt="A lake""#), "alt must be the words only: {html}");
        assert!(html.contains("object-position:10% 20%"), "focus must apply: {html}");
        assert!(!html.contains("focus:"), "no raw alt words may leak: {html}");
    }
}

#[test]
fn a_raw_style_block_is_found_only_at_a_tag_boundary() {
    let has = |md: &str| crate::ast::has_raw_style_block(&super::super::parser::parse(md));
    assert!(has("<style>p { color: red; }</style>\n"));
    assert!(has("<STYLE media=\"print\">p { color: red; }</STYLE>\n"));
    assert!(!has("<styled-box>text</styled-box>\n"));
    assert!(!has("Plain text.\n"));
}

fn render_md(md: &str) -> String {
    render_document(&crate::ast::parser::parse(md), &DefaultHooks::new())
}

fn ids_in(html: &str) -> Vec<String> {
    html.split("id=\"").skip(1).map(|r| r.split('"').next().unwrap().to_string()).collect()
}

#[test]
fn a_heading_answers_the_id_it_had_before_punctuation_was_dropped() {
    let html = render_md("## Breit, warm, hinter Möwenfelsen.\n");
    assert!(html.starts_with("<h2 id=\"breit-warm-hinter-möwenfelsen\">"), "{html}");
    assert!(html.contains("><span id=\"breit,-warm,-hinter-möwenfelsen.\"></span><span class=\"moss-heading-end\">Breit, warm,"), "{html}");
}

#[test]
fn no_alias_when_the_old_and_new_ids_are_equal_or_the_author_named_the_id() {
    assert!(!render_md("## Opening hours\n").contains("<span id"));
    assert!(!render_md("## Breit, warm. {#raum}\n").contains("<span id"));
    assert!(!render_md("## Release {#v1}\n").contains("<span id"));
    assert!(render_md("## Breit, warm. {#raum}\n").contains("<h2 id=\"raum\""));
}

#[test]
fn aliases_keep_the_old_duplicate_numbering_and_never_repeat_an_id() {
    // Before: `a,`, `a`, `a-1`. Now: `a`, `a-1`, `a-2`; the old `a` and `a-1`
    // are other headings' ids now, so only `a,` is kept as an alias.
    let html = render_md("## A,\n\n## A\n\n## A\n");
    let ids = ids_in(&html);
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(ids.len(), sorted.len(), "duplicate ids in {ids:?}");
    assert!(ids.contains(&"a,".to_string()), "{ids:?}");
}

#[test]
fn the_alias_is_empty_and_leaves_the_heading_the_first_child_of_its_parent() {
    let html = render_md("## Wait, what?\n");
    assert!(html.starts_with("<h2 id=\"wait-what\"><span id=\"wait,-what?\"></span><span class=\"moss-heading-end\">Wait, what?"), "{html}");
}

#[test]
fn a_named_id_also_answers_the_spelling_a_wikilink_gives_it() {
    let html = render_md("## Release {#v1.2}\n");
    assert!(html.contains("<h2 id=\"v1.2\"><span id=\"v12\"></span><span class=\"moss-heading-end\">Release"), "{html}");
    assert_eq!(crate::ast::resolve_urls::slug_wikilink_suffix("#v1.2"), "#v12");
}

fn render_resolved(md: &str) -> String {
    let mut doc = super::super::parser::parse(md);
    super::super::visit::visit_urls_mut(&mut doc, |u| {
        if let Url::Unresolved(s) = u {
            *u = Url::resolved(s.clone(), UrlKind::Internal);
        }
    });
    render_document(&doc, &DefaultHooks::new())
}

#[test]
fn a_paragraph_of_only_links_is_marked_moss_links() {
    for md in [
        "[Book now](https://e.com/x)\n",
        "[Book now](https://e.com/x)\\\n[Contact](https://e.com/y)\n",
        "[**Book now**](https://e.com/x)\n",
        "[*Book* **now**](https://e.com/x)\n",
    ] {
        let html = render_resolved(md);
        assert!(html.starts_with("<p class=\"moss-links\""), "{md:?} gave {html}");
    }
}

#[test]
fn a_sentence_or_a_picture_link_is_not_marked_moss_links() {
    for md in [
        "Please [book now](https://e.com/x) today.\n",
        "[![A harbour](https://e.com/a.jpg)](https://e.com/p)\n",
        "[Book now](https://e.com/x) [![A harbour](https://e.com/a.jpg)](https://e.com/p)\n",
        "[**![A harbour](https://e.com/a.jpg)**](https://e.com/p)\n",
        "[*__![A harbour](https://e.com/a.jpg)__*](https://e.com/p)\n",
        "[Harbour **![A harbour](https://e.com/a.jpg)**](https://e.com/p)\n",
        "[~~![A harbour](https://e.com/a.jpg)~~](https://e.com/p)\n",
    ] {
        let html = render_resolved(md);
        assert!(!html.contains("moss-links"), "{md:?} gave {html}");
    }
}

#[test]
fn a_paragraph_of_one_bold_run_is_marked_moss_bold_line() {
    for md in ["**Opening hours**\n", "  **Opening hours**  \n", "**[Opening hours](https://e.com/x)**\n", "__Opening *hours*__\n"] {
        let html = render_resolved(md);
        assert!(html.starts_with("<p class=\"moss-bold-line\""), "{md:?} gave {html}");
    }
}

#[test]
fn a_sentence_with_bold_in_it_is_not_marked_moss_bold_line() {
    for md in [
        "The **stage** is six metres wide.\n",
        "**Opening hours**:\n",
        "**Opening hours**\nNine to five.\n",
        "**Opening** **hours**\n",
        "*__Opening hours__*\n",
        "[**Opening hours**](https://e.com/x)\n",
        "Opening hours\n",
    ] {
        let html = render_resolved(md);
        assert!(!html.contains("moss-bold-line"), "{md:?} gave {html}");
    }
}

fn long_section(word_count: usize) -> String {
    vec!["word"; word_count].join(" ")
}

fn parsed(sections: usize, word_count: usize) -> Document {
    let md: String = (1..=sections).map(|i| format!("## Part {i}\n\n{}\n\n", long_section(word_count))).collect();
    crate::ast::parser::parse(&md)
}

/// The same walk moss-build drives: one `FootnoteCtx` for the document, one block at a time.
fn render_by_block(doc: &Document) -> String {
    let hooks = DefaultHooks::new();
    let mut ctx = footnotes::FootnoteCtx::for_document(&doc.blocks);
    let mut out = String::new();
    for (block, meta) in doc.blocks.iter().zip(&doc.block_meta) {
        render_block_with_meta(&hooks, &mut out, block, meta, &[], &mut ctx);
    }
    out
}

#[test]
fn every_heading_shows_its_permalink_whatever_the_page_length() {
    let doc = parsed(2, 3);
    for html in [render_document(&doc, &DefaultHooks::new()), render_by_block(&doc)] {
        assert_eq!(html.matches("moss-heading-anchor").count(), 2, "{html}");
        assert!(html.contains(r##"<h2 id="part-1"><span class="moss-heading-end">Part 1<a class="moss-heading-anchor" href="#part-1" aria-label="Permalink to this section"></a></span></h2>"##), "{html}");
    }
}

#[test]
fn a_paragraph_that_is_one_code_span_is_a_code_line() {
    let html = |md: &str| {
        let mut doc = crate::ast::parser::parse(md);
        super::super::visit::visit_urls_mut(&mut doc, |u| {
            if let Url::Unresolved(s) = u { *u = Url::resolved(s.clone(), UrlKind::External); }
        });
        render_document(&doc, &DefaultHooks::new())
    };
    assert_eq!(html("`npm i`\n"), "<p class=\"moss-code-line\"><code>npm i</code></p>\n");
    for sentence in ["Run `npm i`\n", "`a` `b`\n", "**`a`**\n", "[`a`](https://example.com)\n"] {
        assert!(!html(sentence).contains("moss-code-line"), "{sentence}");
    }
}

#[test]
fn a_callout_heading_title_renders_as_a_heading_in_the_summary() {
    let doc = super::super::parser::parse("> [!faq]- ### What is it?\n> Body.\n");
    let html = render_document(&doc, &DefaultHooks::new());
    assert!(html.contains(r#"<summary class="callout-title"><h3 id="what-is-it">"#), "{html}");
    assert!(html.contains("What is it?<a") && html.contains("</h3></summary>"), "{html}");
}

fn page_html(markdown: &str) -> String {
    render_document(&super::super::parser::parse(markdown), &DefaultHooks::new())
}

#[test]
fn a_trailing_block_id_names_the_paragraph() {
    let html = page_html("Intro.\n\nPara text ^nodes\n");
    assert!(html.contains(r#"<p id="nodes">Para text</p>"#), "{html}");
    assert!(!html.contains("<span") && !html.contains("^nodes"), "{html}");
}

#[test]
fn an_own_line_block_id_after_a_list_names_the_whole_list() {
    let html = page_html("- one\n- two\n\n^nodes\n");
    assert!(html.contains(r#"<ul id="nodes">"#), "{html}");
    assert!(!html.contains("^nodes") && !html.contains("<p"), "{html}");
}

#[test]
fn a_block_id_ending_a_list_item_names_the_item() {
    let html = page_html("- item ^a\n- other\n");
    assert!(html.contains(r#"<li id="a">item</li>"#), "{html}");
    assert!(html.contains("<ul>"), "the list itself stays unnamed: {html}");
}

#[test]
fn a_block_id_in_a_quoted_paragraph_names_that_paragraph() {
    let html = page_html("> First.\n>\n> Quoted ^q\n");
    assert!(html.contains(r#"<p id="q">Quoted</p>"#), "{html}");
    assert_eq!(html.matches(r#"id="q""#).count(), 1, "{html}");
}

#[test]
fn a_block_id_inside_a_code_fence_stays_code() {
    let html = page_html("```\ncode ^nodes\n```\n");
    assert!(html.contains("code ^nodes"), "{html}");
    assert!(!html.contains(r#"id="nodes""#), "{html}");
}

#[test]
fn a_block_id_ending_a_callout_line_names_that_paragraph() {
    let html = page_html("> [!note]\n> text ^id\n");
    assert!(html.contains(r#"<p id="id">text</p>"#), "{html}");
    assert!(!html.contains("^id"), "{html}");
}
