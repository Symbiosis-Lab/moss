//! The frame of a page's top-level blocks, set on the finished body.
//!
//! `block_width`: the width a page's top-level grids and fenced-div bands take
//! when they carry no width word, so the author writes `:::grid 2 5:7` and gets
//! the wide or edge-to-edge band without `{wide}` on every block.
//! `content_width: screen` is shorthand for `content_width: full` with
//! `block_width: screen`, and [`of_page`] is the one place that says so.
//!
//! `sections`: every `h2` written directly in the body opens a
//! `<section class="moss-section" data-width="screen">` that runs to the next one, and what comes
//! before the first is the lead, wrapped when it holds an element. The footer
//! keeps its own wrapper over `footer.md`'s parsed blocks; both follow one rule,
//! that a run of top-level blocks from a heading to the next is one section.
//! What moss appends after the author's blocks (the endnotes, then everything
//! after [`BODY_END`]) stays after the last section.
//!
//! Both are only known after the folder cascade has run, which is after the
//! body is rendered and cached, so this works on the finished body fragment,
//! in one rewrite. The rewriter matches selectors against the body as written
//! and does not parse what a handler inserts, so a grid the section handler
//! wraps is still a direct child of the article to the width handler. It adds
//! `data-width`, the attribute a width word writes, and leaves every other
//! width rule to the stylesheet. A block with a width word of its own (`{body}`
//! included, which renders `data-width="body"`) is left alone.
//!
//! A picture was given a `sizes` for the default content column, so the same
//! pass restates it: for the block the page widened around it, else for the
//! column a `wide` or `full` page draws it in.

use crate::build::page::layout::LayoutConfig;
use crate::build::types::ParsedDocument;

/// The `content_width` value that is shorthand for the `full` column with
/// `block_width: screen`.
const SCREEN: &str = "screen";

/// The parents whose children are a page's top-level blocks: the article, and
/// a section of it, which moss marks `moss-section`. The stylesheet and the
/// site scripts that read the article's children name the same two.
pub(crate) const PARENTS: [&str; 2] = ["article.container", "article.container > section.moss-section"];

/// Where the author's blocks end, written by the render on a page with
/// `sections` and removed by [`apply`].
pub(crate) const BODY_END: &str = "<moss-sections-end></moss-sections-end>";
const BODY_END_TAG: &str = "moss-sections-end";

/// The column, the block width and the sections a page draws.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Widths<'a> {
    /// What `<body data-content-width>` says: `content_width` as written,
    /// with `screen` read as `full`.
    pub column: Option<&'a str>,
    /// `body`, `wide`, `page` or `screen`, never another word.
    pub blocks: Option<&'a str>,
    /// Whether the body is split into `screen` sections at its `h2`s.
    pub sections: bool,
}

/// A page's widths. The page (frontmatter, then cascade) and `[site]` are
/// each expanded on their own, so a `block_width` written beside
/// `content_width: screen` wins over the one the shorthand implies; then the
/// page's value wins over the site's. A page that writes its own
/// `content_width` replaces the site's whole, the blocks `screen` implies
/// included, while a `block_width` the site writes still reaches it.
pub(crate) fn of_page<'a>(doc: Option<&'a ParsedDocument>, site: &'a LayoutConfig) -> Widths<'a> {
    let page_content = doc.and_then(|d| d.content_width.as_deref());
    let (page_column, page_blocks) = layer(page_content, doc.and_then(|d| d.block_width.as_deref()));
    let (site_column, site_blocks) = layer(site.content_width.as_deref().filter(|_| page_content.is_none()), site.block_width.as_deref());
    // A places-explorer root is never sectioned: its map and the title after
    // it are styled as the article's own first children. Nor is a generated
    // page with no document: it holds a listing, which stays outside sections.
    let explorer_root = crate::build::place_map::PlaceMapRenderContext::is_explorer_root_page(site.place_maps.as_ref(), doc);
    Widths {
        column: page_column.or(site_column),
        blocks: page_blocks.or(site_blocks),
        sections: doc.is_some_and(|d| d.sections.or(site.sections).unwrap_or(false)) && !explorer_root,
    }
}

/// The column and the block width one layer (the page, or `[site]`) asks for.
fn layer<'a>(content: Option<&'a str>, block: Option<&'a str>) -> (Option<&'a str>, Option<&'a str>) {
    (
        content.map(|c| if c == SCREEN { "full" } else { c }),
        block.and_then(block_width_word).or(content.filter(|c| *c == SCREEN)),
    )
}

/// `value` when it is a `block_width` word, the field's own list.
pub(crate) fn block_width_word(value: &str) -> Option<&str> {
    let words = moss_core::schema_fields::builtin_field("block_width").and_then(|f| f.enum_values).unwrap_or_default();
    words.contains(&value).then_some(value)
}

/// `body` as a page of these widths draws it.
pub(crate) fn apply(body: String, widths: Widths<'_>) -> String {
    let column = widths.column.filter(|c| matches!(*c, "wide" | "full"));
    let blocks = widths.blocks.filter(|b| *b != "body");
    let body = if column.is_none() && blocks.is_none() && !widths.sections { body } else { framed(&body, column, blocks, widths.sections) };
    // Whatever the rewrite met, the marker never reaches a page.
    if body.contains(BODY_END) { body.replace(BODY_END, "") } else { body }
}

/// Where the section wrap stands as the top-level blocks go by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    /// No section opened yet.
    Before,
    Open,
    /// The author's blocks ended inside the top-level block now open.
    Closing,
    /// Past the author's blocks; nothing more is wrapped.
    Done,
}

const SECTION_OPEN: &str = "<section class=\"moss-section\" data-width=\"screen\">\n";
const SECTION_CLOSE: &str = "</section>\n";

/// `body` with every top-level grid and fenced-div band that has no width of
/// its own given `blocks`, and the pictures inside restated for that width;
/// every other picture's `sizes` restated for `column`; and, with `sections`,
/// each run of top-level blocks from an `h2` to the next wrapped in a section.
fn framed(body: &str, column: Option<&str>, blocks: Option<&str>, sections: bool) -> String {
    const OPEN: &str = r#"<article class="container">"#;
    const CLOSE: &str = "</article>";
    // Selectors match the source's attributes, so the pictures inside are
    // still found once the block carries its width.
    const KINDS: [&str; 2] = [
        ".moss-grid:not([data-width])",
        r#"div[class]:not([data-width]):not([class^="moss-"]):not([class*=" moss-"])"#,
    ];
    // The rewriter does not parse the sections it inserts, so the article is
    // the only parent it meets.
    let block_selectors = KINDS.map(|kind| format!("{} > {kind}", PARENTS[0]));
    use moss_core::contract::sizes::{sizes_in_page_column, sizes_in_widened_block};
    let restate = |el: &mut lol_html::html_content::Element, restated: &dyn Fn(&str) -> Option<String>| {
        match el.get_attribute("sizes").and_then(|sizes| restated(&sizes)) {
            Some(sizes) => el.set_attribute("sizes", &sizes),
            None => Ok(()),
        }
    };
    let run = std::cell::Cell::new(Run::Before);
    let run = &run;
    let mut handlers = Vec::new();
    if let Some(width) = blocks {
        let pictures = block_selectors.iter().map(|block| format!("{block} img[sizes], {block} source[sizes]")).collect::<Vec<_>>().join(", ");
        handlers.push(lol_html::element!(block_selectors.join(", "), move |el| Ok(el.set_attribute("data-width", width)?)));
        handlers.push(lol_html::element!(pictures, move |el| Ok(restate(el, &|sizes| sizes_in_widened_block(sizes, width))?)));
    }
    if sections {
        handlers.push(lol_html::element!(format!("{} > *", PARENTS[0]), move |el| {
            section_cut(el, run);
            Ok(())
        }));
        // The author's blocks ended inside a top-level block (a cover row
        // holding the whole body): the run closes after that block.
        handlers.push(lol_html::element!(format!("{} > * {BODY_END_TAG}", PARENTS[0]), move |el| {
            el.remove();
            if run.get() == Run::Open {
                run.set(Run::Closing);
            }
            Ok(())
        }));
    }
    // Runs after the block's handler, whose value no longer names the column.
    if let Some(column) = column {
        handlers.push(lol_html::element!("img[sizes], source[sizes]", move |el| {
            Ok(restate(el, &|sizes| sizes_in_page_column(sizes, column))?)
        }));
    }
    let mut out = Vec::with_capacity(body.len() + 64);
    let mut rewriter = lol_html::HtmlRewriter::new(
        lol_html::Settings { element_content_handlers: handlers, ..lol_html::Settings::default() },
        |c: &[u8]| out.extend_from_slice(c),
    );
    let wrote = rewriter.write(OPEN.as_bytes()).and_then(|()| rewriter.write(body.as_bytes())).and_then(|()| rewriter.write(CLOSE.as_bytes()));
    if wrote.is_err() || rewriter.end().is_err() {
        return body.to_string();
    }
    let still_open = matches!(run.get(), Run::Open | Run::Closing);
    String::from_utf8(out)
        .ok()
        .and_then(|s| s.strip_prefix(OPEN).and_then(|s| s.strip_suffix(CLOSE)).map(str::to_string))
        .map(|mut s| {
            if still_open {
                s.push_str(SECTION_CLOSE);
            }
            s
        })
        .unwrap_or_else(|| body.to_string())
}

/// One top-level element of a sectioned body: an `h2` opens a section, the
/// first element before any `h2` opens the lead, and the endnotes or the end
/// marker close the last section for good.
fn section_cut(el: &mut lol_html::html_content::Element, run: &std::cell::Cell<Run>) {
    use lol_html::html_content::ContentType;
    let tag = el.tag_name();
    let marker = tag == BODY_END_TAG;
    let state = run.get();
    if state == Run::Done {
        if marker {
            el.remove();
        }
        return;
    }
    let endnotes = tag == "section" && el.get_attribute("class").is_some_and(|c| c.split_whitespace().any(|c| c == "moss-footnotes"));
    let ends = marker || endnotes || state == Run::Closing;
    let opens = !ends && (tag == "h2" || state == Run::Before);
    let mut html = String::new();
    if state != Run::Before && (ends || opens) {
        html.push_str(SECTION_CLOSE);
    }
    if opens {
        html.push_str(SECTION_OPEN);
    }
    if marker {
        el.replace(&html, ContentType::Html);
    } else if !html.is_empty() {
        el.before(&html, ContentType::Html);
    }
    run.set(if ends { Run::Done } else { Run::Open });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The widths of a page with `page` = (content_width, block_width) on a
    /// site with `site` = the same pair.
    fn widths(page: (Option<&str>, Option<&str>), site: (Option<&str>, Option<&str>)) -> (Option<String>, Option<String>) {
        let doc = ParsedDocument {
            content_width: page.0.map(String::from),
            block_width: page.1.map(String::from),
            ..Default::default()
        };
        let layout = LayoutConfig::new("site", None)
            .with_content_width(site.0.map(String::from))
            .with_block_width(site.1.map(String::from));
        let w = of_page(Some(&doc), &layout);
        (w.column.map(String::from), w.blocks.map(String::from))
    }

    fn pair(column: Option<&str>, blocks: Option<&str>) -> (Option<String>, Option<String>) {
        (column.map(String::from), blocks.map(String::from))
    }

    #[test]
    fn screen_content_width_is_the_full_column_with_screen_blocks() {
        assert_eq!(widths((Some("screen"), None), (None, None)), pair(Some("full"), Some("screen")));
        assert_eq!(widths((None, None), (Some("screen"), None)), pair(Some("full"), Some("screen")));
    }

    #[test]
    fn block_width_alone_leaves_the_column_at_the_default() {
        assert_eq!(widths((None, Some("wide")), (None, None)), pair(None, Some("wide")));
        assert_eq!(widths((None, None), (None, Some("page"))), pair(None, Some("page")));
    }

    #[test]
    fn the_page_wins_over_the_site_for_each_width_separately() {
        assert_eq!(widths((None, Some("wide")), (None, Some("screen"))), pair(None, Some("wide")));
        assert_eq!(widths((Some("wide"), None), (None, Some("page"))), pair(Some("wide"), Some("page")));
        assert_eq!(widths((None, Some("body")), (Some("screen"), None)), pair(Some("full"), Some("body")));
    }

    #[test]
    fn a_page_column_replaces_a_screen_site_without_its_blocks() {
        assert_eq!(widths((Some("wide"), None), (Some("screen"), None)), pair(Some("wide"), None));
        assert_eq!(widths((Some("full"), None), (Some("screen"), None)), pair(Some("full"), None));
        assert_eq!(widths((Some("wide"), None), (Some("screen"), Some("page"))), pair(Some("wide"), Some("page")));
        assert_eq!(widths((None, Some("wide")), (Some("screen"), None)), pair(Some("full"), Some("wide")));
    }

    #[test]
    fn a_block_width_beside_the_shorthand_wins_over_the_one_it_implies() {
        assert_eq!(widths((Some("screen"), Some("wide")), (None, None)), pair(Some("full"), Some("wide")));
        assert_eq!(widths((None, None), (Some("screen"), Some("page"))), pair(Some("full"), Some("page")));
    }

    #[test]
    fn a_block_width_that_is_not_a_width_word_is_dropped() {
        assert_eq!(widths((None, Some("huge")), (None, None)), pair(None, None));
        assert_eq!(widths((None, Some(r#"wide" onload="x"#)), (None, Some("page"))), pair(None, Some("page")));
        assert_eq!(block_width_word("full"), None);
        for word in ["body", "wide", "page", "screen"] {
            assert_eq!(block_width_word(word), Some(word));
        }
    }

    fn blocks(width: &str) -> Widths<'_> {
        Widths { blocks: Some(width), ..Widths::default() }
    }

    #[test]
    fn grid_and_band_without_a_width_get_the_block_width() {
        let body = r#"<h2>Top</h2><div class="moss-grid" data-columns="2">x</div><div class="band"><p>y</p></div>"#;
        for width in ["wide", "page", "screen"] {
            let out = apply(body.to_string(), blocks(width));
            assert!(out.contains(&format!(r#"<div class="moss-grid" data-columns="2" data-width="{width}">"#)), "{out}");
            assert!(out.contains(&format!(r#"<div class="band" data-width="{width}">"#)), "{out}");
            assert!(out.starts_with("<h2>Top</h2>"), "{out}");
        }
    }

    #[test]
    fn a_block_with_its_own_width_is_left_alone() {
        let body = r#"<div class="moss-grid" data-width="body">x</div><div class="band" data-width="wide">y</div>"#;
        assert_eq!(apply(body.to_string(), blocks("screen")), body);
        assert_eq!(apply(body.to_string(), blocks("page")), body);
    }

    #[test]
    fn body_blocks_on_the_default_column_leave_the_page_untouched() {
        assert_eq!(apply(page(), blocks("body")), page());
    }

    #[test]
    fn nested_and_component_blocks_are_left_alone() {
        let body = r#"<div class="band"><div class="moss-grid">in</div></div><div class="moss-gallery">g</div><div>plain</div>"#;
        let out = apply(body.to_string(), blocks("screen"));
        assert!(out.contains(r#"<div class="moss-grid">in</div>"#), "{out}");
        assert!(out.contains(r#"<div class="moss-gallery">g</div>"#), "{out}");
        assert!(out.contains("<div>plain</div>"), "{out}");
    }

    /// One `sizes` per picture, in document order.
    fn sizes_of(html: &str) -> Vec<&str> {
        html.split(r#"sizes=""#).skip(1).filter_map(|rest| rest.split('"').next()).collect()
    }

    /// A paragraph's picture, a two-column grid holding a picture and a card's
    /// cover, a band's picture, and a grid the author kept at the column.
    fn page() -> String {
        use moss_core::contract::sizes::{sizes_for_grid_cell, SIZES_BODY};
        let cell = sizes_for_grid_cell(2, None, None, None);
        format!(
            r#"<p><img sizes="{SIZES_BODY}"></p><div class="moss-grid" data-columns="2"><div><img sizes="{cell}"></div><a class="moss-card"><picture><source sizes="{cell}"><img></picture></a></div><div class="band"><picture><source sizes="{SIZES_BODY}"><img></picture></div><div class="moss-grid" data-width="body"><img sizes="{cell}"></div>"#
        )
    }

    /// A `content_width: screen` page, as the shorthand resolves.
    fn screen_page() -> Widths<'static> {
        Widths { column: Some("full"), blocks: Some("screen"), sections: false }
    }

    #[test]
    fn a_screen_page_restates_a_widened_block_for_the_window_and_the_rest_for_the_column() {
        let out = apply(page(), screen_page());
        let half_window = "auto, (min-width: 48rem) calc(100vw / 2), 100vw";
        assert_eq!(
            sizes_of(&out),
            [
                "auto, (min-width: 48rem) min(1200px, 100vw), 100vw",
                half_window,
                half_window,
                "auto, 100vw",
                "auto, (min-width: 48rem) calc(min(1200px, 100vw) / 2), 100vw",
            ],
            "{out}"
        );
    }

    #[test]
    fn a_wide_block_page_restates_its_blocks_and_keeps_the_column() {
        let out = apply(page(), blocks("wide"));
        let half_wide = "auto, (min-width: 48rem) calc(min(63rem, 100vw) / 2), 100vw";
        let column = moss_core::contract::sizes::SIZES_BODY;
        let column_half = moss_core::contract::sizes::sizes_for_grid_cell(2, None, None, None);
        assert_eq!(
            sizes_of(&out),
            [column, half_wide, half_wide, "auto, (min-width: 48rem) min(63rem, 100vw), 100vw", column_half.as_str()],
            "{out}"
        );
    }

    #[test]
    fn a_wide_page_restates_every_picture_for_its_column() {
        let out = apply(page(), Widths { column: Some("wide"), ..Widths::default() });
        let half = "auto, (min-width: 48rem) calc(min(56.25rem, 100vw) / 2), 100vw";
        let column = "auto, (min-width: 48rem) min(56.25rem, 100vw), 100vw";
        assert_eq!(sizes_of(&out), [column, half, half, column, half], "{out}");
        assert!(!out.contains("data-width=\"screen\""), "{out}");
    }

    #[test]
    fn a_page_at_the_default_column_is_untouched() {
        assert_eq!(apply(page(), Widths::default()), page());
        assert_eq!(apply(page(), Widths { column: Some("unknown"), ..Widths::default() }), page());
    }

    fn sectioned(body: &str) -> String {
        apply(body.to_string(), Widths { sections: true, ..Widths::default() })
    }

    const S: &str = SECTION_OPEN;
    const E: &str = SECTION_CLOSE;

    #[test]
    fn a_run_of_top_level_blocks_from_a_heading_to_the_next_is_one_section() {
        let body = "<h2 id=\"a\">A</h2>\n<p>a</p>\n<h2 id=\"b\">B</h2>\n<p>b</p>\n";
        assert_eq!(sectioned(body), format!("{S}<h2 id=\"a\">A</h2>\n<p>a</p>\n{E}{S}<h2 id=\"b\">B</h2>\n<p>b</p>\n{E}"));
    }

    #[test]
    fn the_lead_and_each_h2_run_are_sections_and_deeper_headings_do_not_cut() {
        let body = "<h1>Title</h1>\n<p>lead</p>\n<h2 id=\"a\">A</h2>\n<p>t</p>\n<h3 id=\"deeper\">deeper</h3>\n<p>u</p>\n<h2 id=\"b\">B</h2>\n<p>v</p>\n";
        let want = format!(
            "{S}<h1>Title</h1>\n<p>lead</p>\n{E}{S}<h2 id=\"a\">A</h2>\n<p>t</p>\n<h3 id=\"deeper\">deeper</h3>\n<p>u</p>\n{E}{S}<h2 id=\"b\">B</h2>\n<p>v</p>\n{E}"
        );
        assert_eq!(sectioned(body), want);
    }

    #[test]
    fn a_body_without_an_h2_is_one_lead_section() {
        assert_eq!(sectioned("<p>one</p>\n<p>two</p>\n"), format!("{S}<p>one</p>\n<p>two</p>\n{E}"));
    }

    #[test]
    fn a_body_that_opens_with_an_h2_has_no_empty_lead() {
        let out = sectioned("<h2>A</h2>\n<p>a</p>\n");
        assert!(out.starts_with(S), "{out}");
        assert_eq!(out.matches(S).count(), 1, "{out}");
    }

    #[test]
    fn an_h2_inside_a_list_quote_callout_band_or_grid_cell_does_not_cut() {
        let body = concat!(
            "<p>lead</p>\n",
            "<ul><li><h2>in a list</h2></li></ul>\n",
            "<blockquote><h2>in a quote</h2></blockquote>\n",
            "<div class=\"moss-callout callout\" data-type=\"note\"><h2>in a callout</h2></div>\n",
            "<div class=\"band\"><h2>in a band</h2></div>\n",
            "<div class=\"moss-grid\" data-columns=\"2\"><div><h2>in a cell</h2></div></div>\n",
        );
        assert_eq!(sectioned(body), format!("{S}{body}{E}"));
    }

    #[test]
    fn heading_ids_are_unchanged_and_sections_carry_no_id_or_class() {
        let out = sectioned("<p>x</p>\n<h2 id=\"hours\">Hours</h2>\n<p>y</p>\n");
        assert!(out.contains("<h2 id=\"hours\">Hours</h2>"), "{out}");
        assert_eq!(out.matches("<section").count(), out.matches(S).count(), "{out}");
    }

    #[test]
    fn a_page_without_sections_is_byte_identical() {
        let body = "<h1>T</h1>\n<p>a</p>\n<h2>A</h2>\n<p>b</p>\n";
        assert_eq!(apply(body.to_string(), Widths::default()), body);
    }

    #[test]
    fn the_title_block_before_the_first_h2_is_inside_the_lead() {
        let body = "<p class=\"moss-parent-label\"><a href=\"/\">Up</a></p>\n<h1 class=\"moss-article-title\">T</h1>\n<div class=\"moss-date-line date-line\">d</div>\n<!-- slot:after-title -->\n<h2>A</h2>\n";
        let out = sectioned(body);
        assert!(out.starts_with(&format!("{S}<p class=\"moss-parent-label\">")), "{out}");
        assert!(out.contains(&format!("<!-- slot:after-title -->\n{E}{S}<h2>A</h2>")), "{out}");
    }

    #[test]
    fn the_endnotes_stay_after_the_last_section() {
        let notes = "<section class=\"moss-footnotes\" role=\"doc-endnotes\">\n<ol>\n<li id=\"fn-1\">n</li>\n</ol>\n</section>\n";
        let out = sectioned(&format!("<h2>A</h2>\n<p>a</p>\n{notes}{BODY_END}"));
        assert_eq!(out, format!("{S}<h2>A</h2>\n<p>a</p>\n{E}{notes}"));
    }

    #[test]
    fn what_moss_appends_after_the_end_marker_stays_after_the_last_section() {
        let appended = concat!(
            "<p class=\"moss-external-link\"><a href=\"https://example.org\">example.org</a></p>",
            "<div class=\"moss-cards-container\"><h2>Listed</h2></div>\n",
            "<h2>A heading moss wrote</h2>\n",
            "<div class=\"moss-article-colophon\">c</div>\n",
        );
        let out = sectioned(&format!("<p>lead</p>\n<h2>A</h2>\n<p>a</p>\n{BODY_END}{appended}"));
        assert_eq!(out, format!("{S}<p>lead</p>\n{E}{S}<h2>A</h2>\n<p>a</p>\n{E}{appended}"));
        assert!(!out.contains(BODY_END_TAG), "{out}");
    }

    #[test]
    fn a_cover_row_is_the_lead_and_its_lede_h2_does_not_cut() {
        let row = "<div class=\"moss-folder-cover\"><div><h1>F</h1><p>lede</p><h2>In the lede</h2></div></div>\n";
        let out = sectioned(&format!("{row}<h2>Rest</h2>\n<p>r</p>\n{BODY_END}<div class=\"moss-cards-container\">l</div>\n"));
        assert_eq!(out, format!("{S}{row}{E}{S}<h2>Rest</h2>\n<p>r</p>\n{E}<div class=\"moss-cards-container\">l</div>\n"));
    }

    #[test]
    fn a_cover_row_holding_the_whole_body_closes_the_lead_after_it() {
        let row = format!("<div class=\"moss-folder-cover\"><div><p>lede</p><h2>In the lede</h2>{BODY_END}</div></div>\n");
        let out = sectioned(&format!("{row}<div class=\"moss-cards-container\">l</div>\n"));
        let row_out = row.replace(BODY_END, "");
        assert_eq!(out, format!("{S}{row_out}{E}<div class=\"moss-cards-container\">l</div>\n"));
    }

    #[test]
    fn a_grid_wrapped_in_a_section_still_takes_the_block_width() {
        let out = apply(
            "<h2>A</h2>\n<div class=\"moss-grid\" data-columns=\"2\">x</div>\n".to_string(),
            Widths { blocks: Some("wide"), sections: true, ..Widths::default() },
        );
        assert_eq!(out, format!("{S}<h2>A</h2>\n<div class=\"moss-grid\" data-columns=\"2\" data-width=\"wide\">x</div>\n{E}"));
    }

    #[test]
    fn a_block_under_a_section_the_author_wrote_is_not_top_level() {
        for body in [
            "<section data-width=\"screen\"><div class=\"moss-grid\" data-columns=\"2\">x</div></section>",
            "<section class=\"moss-hero\" data-width=\"screen\"><div class=\"moss-grid\" data-columns=\"2\">x</div></section>",
        ] {
            assert_eq!(apply(body.to_string(), blocks("page")), body);
        }
    }

    #[test]
    fn the_scripts_that_read_the_articles_children_look_under_a_section_too() {
        let immersive = include_str!("../../js-src/site/immersive-mode.ts");
        for parent in PARENTS {
            let scoped = format!("{} > iframe", parent.replacen("article.container", ":scope", 1));
            assert!(immersive.contains(&scoped), "immersive-mode.ts must look for `{scoped}`");
        }
        let section = PARENTS[1].replacen("article.container", ":scope", 1);
        let nav = include_str!("../../js-src/site/nav/page-title.ts");
        assert!(nav.contains(&section), "page-title.ts finds the title through `{section}`");
    }

    #[test]
    fn the_sections_setting_resolves_page_over_site() {
        let resolve = |page: Option<bool>, site: Option<bool>| {
            let doc = ParsedDocument { sections: page, ..Default::default() };
            of_page(Some(&doc), &LayoutConfig::new("site", None).with_sections(site)).sections
        };
        assert!(!resolve(None, None));
        assert!(resolve(None, Some(true)));
        assert!(resolve(Some(true), None));
        assert!(!resolve(Some(false), Some(true)));
    }

    #[test]
    fn an_explorer_root_is_not_sectioned() {
        use crate::build::place_map::{LocatorPlacement, PlaceMapContext, PlaceMapRenderContext};
        let table: toml::value::Table = toml::from_str("[\"Harbor\"]\nlat = 35.0\nlng = 135.0\nprecision = \"city\"\n").unwrap();
        let maps = PlaceMapContext::embedded().expect("embedded place-map pack");
        let context = PlaceMapRenderContext::new(maps, crate::vault::places::parse_gazetteer(&table), "places".to_string(), LocatorPlacement::AlignRight, std::collections::BTreeMap::new());
        let site = |explorer: bool| LayoutConfig::new("site", None).with_sections(Some(true)).with_place_maps(Some(context.clone().with_explorer(explorer)));
        let root = ParsedDocument {
            kind: moss_core::PageKind::Folder,
            url_path: "places/index.html".to_string(),
            is_place_namespace_root: true,
            ..Default::default()
        };
        assert!(of_page(Some(&root), &site(false)).sections, "the same folder page without the explorer is sectioned");
        let explorer = site(true);
        let widths = of_page(Some(&root), &explorer);
        assert!(!widths.sections);
        let body = "<figure data-moss-places-explorer></figure>\n<h1>Places</h1>\n<h2>A</h2>\n";
        assert_eq!(apply(body.to_string(), widths), body);
    }

    #[test]
    fn the_end_marker_never_reaches_a_page() {
        // On a page the rewrite leaves alone, and where an unclosed raw-text
        // element swallowed it as text.
        let plain = apply(format!("<p>x</p>\n{BODY_END}"), Widths::default());
        assert_eq!(plain, "<p>x</p>\n");
        let swallowed = sectioned(&format!("<h2>A</h2>\n<textarea>t\n{BODY_END}"));
        assert!(!swallowed.contains(BODY_END_TAG), "{swallowed}");
    }
}
