//! The site footer: the element with its default links, and the pass that
//! drops it when nothing filled it. The build and every host draw it from here.

use crate::page::site_page::SitePage;
use crate::i18n::Language;
use crate::ast::{Block, BlockMeta, Document, Shortcode};
use crate::media::html_escape;

/// The footer element before its slots are filled: the links to pages that
/// say `footer: true` in `lang`'s `edition`, the feed link when `rss_href` is
/// given (labelled in `site_lang`), and the `footer-left` / `footer-end`
/// markers. The `<!-- moss:footer -->` bounds and the content and page-link
/// markers are for [`strip_empty_footer`], which runs once the slots are
/// filled and removes every one of them.
pub fn footer_html<P: SitePage>(pages: &[P], current_url: Option<&str>, lang: Language, edition: &str, site_lang: Language, rss_href: Option<&str>) -> String {
    let mut footer_pages: Vec<&P> = pages.iter()
        .filter(|p| p.footer() == Some(true) && p.lang() == lang && p.edition() == edition)
        .collect();
    // Tied weights fall back to the label so the order is the same on every platform.
    footer_pages.sort_by(|a, b| match (a.order(), b.order()) {
        (Some(aw), Some(bw)) => aw.cmp(&bw).then_with(|| a.nav_text().cmp(b.nav_text())),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.nav_text().cmp(b.nav_text()),
    });
    let page_links: Vec<String> = footer_pages.iter().map(|p| {
        let pretty = crate::resolve::output_url::to_pretty_url(p.url_path());
        let class = if current_url == Some(p.url_path()) { "footer-link active" } else { "footer-link" };
        let source = crate::page::card::source_file_attr(p.source_path());
        format!(r#"<a href="/{}" class="{class}"{source}>{}</a>"#, pretty.trim_start_matches('/'), html_escape(p.nav_text()))
    }).collect();
    // The page links and their separator are one bounded part, which
    // `strip_empty_footer` drops whole when `footer.md` replaces them.
    const SEP: &str = " · ";
    let mut default_links = Vec::new();
    if !page_links.is_empty() {
        let sep = if rss_href.is_some() { SEP } else { "" };
        default_links.push(format!("<!-- footer:pages -->{}{sep}<!-- /footer:pages -->", page_links.join(SEP)));
    }
    if let Some(rss_href) = rss_href {
        default_links.push(format!(r#"<a href="{rss_href}" class="footer-link" data-external>{}</a>"#, crate::i18n::t(site_lang, "rss")));
    }
    // A theme hides `.footer-default` when it authors a richer footer.
    let default_inner = if default_links.is_empty() {
        String::new()
    } else {
        format!("\n        <p class=\"footer-default\">{}</p>", default_links.join(""))
    };
    // The default links are baked in here, unlike the slots, so whether there
    // are any has to travel to `strip_empty_footer` in the markup.
    let has_default_marker = if default_links.is_empty() { "" } else { "<!-- footer:has-content -->" };
    format!(
        r#"<!-- moss:footer -->{has_default_marker}<footer class="container">
        <!-- slot:footer-left -->{default_inner}
        <!-- slot:footer-end -->
</footer><!-- /moss:footer -->"#
    )
}

/// Remove the whole chrome `<footer>` element when it has nothing left to
/// show; otherwise strip the bookkeeping markers back out so shipped HTML
/// carries no trace of them. The element is found by its own
/// `<!-- moss:footer -->` / `<!-- /moss:footer -->` bounds — fixed,
/// code-controlled tokens, the same trust model `<!-- slot:NAME -->` already
/// uses — never by searching for a literal `<footer` tag, which an author's
/// own raw-HTML `<footer>` elsewhere on the page (moss passes body HTML
/// through verbatim) could also match.
///
/// `source` is the file filling `footer-left`; a kept footer the preview marked
/// as chrome (`data-source-none`) is named by it instead.
///
/// The keep/drop decision itself is three known facts, never a scan of
/// `html` for visible content: `footer_left_has_content` /
/// `footer_end_has_content` (from `inject_slots`'s own `slots.get_html`
/// calls above — did `footer.md`/a `slot: footer-left` page, or the
/// auto-injected subscribe form/a plugin widget, resolve to anything this
/// pass), and the `<!-- footer:has-content -->` marker, the render-time
/// third fact: whether `generate_footer` emitted any default links or a feed
/// link, which is baked into `html` already and never re-resolved here — the
/// marker is only how it survives the render → slot-injection boundary.
///
/// moss's colophon is bounded in the template by its own
/// `<!-- moss:colophon -->` / `<!-- /moss:colophon -->` tokens. A kept footer
/// takes it in as its last child, so a theme's footer layout (a band
/// background, a closing picture) can place the mark; a stripped footer, or
/// no footer at all, leaves it where the template put it. Its bounds are
/// erased either way.
pub fn strip_empty_footer(html: String, footer_left_has_content: bool, footer_end_has_content: bool, source: Option<&str>) -> String {
    const OPEN: &str = "<!-- moss:footer -->";
    const HAS_CONTENT: &str = "<!-- footer:has-content -->";
    const CLOSE: &str = "<!-- /moss:footer -->";
    const PAGES_OPEN: &str = "<!-- footer:pages -->";
    const PAGES_CLOSE: &str = "<!-- /footer:pages -->";
    const COLOPHON_OPEN: &str = "<!-- moss:colophon -->";
    const COLOPHON_CLOSE: &str = "<!-- /moss:colophon -->";

    let erase_colophon_bounds = |s: String| s.replacen(COLOPHON_OPEN, "", 1).replacen(COLOPHON_CLOSE, "", 1);

    let Some((before, inside, rest)) = html.split_once(OPEN).and_then(|(before, after)| after.split_once(CLOSE).map(|(inside, rest)| (before, inside, rest))) else {
        return erase_colophon_bounds(html);
    };
    let mut has_default_content = inside.contains(HAS_CONTENT);
    let mut inside = inside.to_string();
    if let Some((pre, links, post)) = inside.split_once(PAGES_OPEN).and_then(|(pre, tail)| tail.split_once(PAGES_CLOSE).map(|(links, post)| (pre, links, post))) {
        if footer_left_has_content {
            let mut dropped = format!("{pre}{post}");
            if dropped.contains("<p class=\"footer-default\"></p>") {
                dropped = dropped.replacen("<p class=\"footer-default\"></p>", "", 1).replacen(HAS_CONTENT, "", 1);
                has_default_content = false;
            }
            inside = dropped;
        } else {
            inside = format!("{pre}{links}{post}");
        }
    }

    if !(footer_left_has_content || footer_end_has_content || has_default_content) {
        return erase_colophon_bounds(format!("{before}{rest}"));
    }

    // Keep the element, without its bookkeeping markers.
    let mut kept = inside.replacen(HAS_CONTENT, "", 1);
    // The bounds open right at the element, so its tag is at the start.
    if let (Some(path), Some(tail)) = (source, kept.strip_prefix("<footer data-source-none")) {
        kept = format!("<footer{}{tail}", crate::page::card::source_file_attr(Some(path)));
    }
    // `#subscribe` is the documented anchor of the footer's sign-up form; an author's own id wins.
    const FORM: &str = r#"<div class="moss-subscribe""#;
    if !html.contains(r#"id="subscribe""#) {
        kept = kept.replacen(FORM, &format!(r#"{FORM} id="subscribe""#), 1);
    }
    let mut rest = rest.to_string();
    let colophon = rest.split_once(COLOPHON_OPEN).and_then(|(gap, after)| after.split_once(COLOPHON_CLOSE).map(|(mark, after)| (gap, mark, after)));
    if let (Some((gap, mark, after)), Some(at)) = (colophon, kept.rfind("</footer>")) {
        kept.insert_str(at, &format!("    {mark}\n"));
        // The blank gap the colophon sat in goes with it.
        rest = if gap.trim().is_empty() { after.to_string() } else { format!("{gap}{after}") };
    }
    erase_colophon_bounds(format!("{before}{kept}{rest}"))
}

// Footer columns: a heading written directly in the footer, with what
// follows it up to the next heading of the same or a higher level, becomes a
// `<section>`, and content before the first heading is one too; the default
// stylesheet lays sibling sections out as columns. A footer with no heading
// keeps its shape. The split is made on top-level blocks before rendering, so
// a heading inside a list, a quote or a `::: {.x}` block stays with its
// parent, and raw HTML cannot confuse it. The footer's headings carry no id
// and no permalink: it sits beside each page's own headings, so `## Contact`
// in both would give two elements one id.

/// Wrap `doc`'s top-level blocks in `<section>`s at its headings, and the
/// blocks after its first thematic break in a `<div class="footer-bottom">`,
/// by inserting raw-HTML blocks around each run. The break itself is dropped.
/// A footer with neither headings nor a break is left as it is; one with a
/// break but no headings gets its top part as a single section.
/// `closes_page`: its last block is the closing picture, which stays outside.
pub fn section_footer_blocks(doc: &mut Document, closes_page: bool) {
    // A closing hero stays a direct child of the footer, after its columns.
    let closing = closes_page.then(|| (doc.blocks.pop(), doc.block_meta.pop()));
    wrap_footer_sections(doc);
    if let Some((Some(mut block), Some(meta))) = closing {
        mark_closing_hero(&mut block);
        doc.blocks.push(block);
        doc.block_meta.push(meta);
    }
}

/// Whether the document's last block is a `:::hero`.
pub fn ends_in_hero(doc: &Document) -> bool {
    matches!(doc.blocks.last(), Some(Block::Shortcode(Shortcode::Hero(_))))
}

/// Make a footer's closing hero the page's closing picture: the class
/// `moss-hero-closing` is what the stylesheet lays out edge to edge, and
/// `mobile=overlay` keeps the words on the picture on a phone, where a hero
/// otherwise stacks them below it.
fn mark_closing_hero(block: &mut Block) {
    if let Block::Shortcode(Shortcode::Hero(hero)) = block {
        if !hero.classes.is_empty() {
            hero.classes.push(' ');
        }
        hero.classes.push_str("moss-hero-closing");
        hero.mobile = Some("overlay".to_string());
    }
}

fn wrap_footer_sections(doc: &mut Document) {
    // A fenced div is an opening and a closing raw block around its content; a
    // section or the bottom row must never cut between the two.
    let mut depth = 0usize;
    let mut at_top: Vec<bool> = doc
        .blocks
        .iter()
        .map(|b| {
            let outside = depth == 0;
            match b {
                // A comment opens nothing.
                Block::Other(html) if !(html.trim_start().starts_with("<!--") && html.trim_end().ends_with("-->")) => {
                    depth = (depth + html.matches("<div").count()).saturating_sub(html.matches("</div>").count());
                }
                _ => {}
            }
            outside
        })
        .collect();
    // A div left open holds no pair to keep together.
    if depth != 0 {
        at_top.fill(true);
    }
    let brk = doc.blocks.iter().enumerate().position(|(i, b)| at_top[i] && matches!(b, Block::ThematicBreak));
    let top_end = brk.unwrap_or(doc.blocks.len());
    // A heading opens a section unless it is deeper than the one already open.
    // A div holding a heading is where that section starts.
    let mut open_level = 0u8;
    let mut starts: Vec<usize> = Vec::new();
    let mut top = 0;
    for (i, block) in doc.blocks[..top_end].iter().enumerate() {
        if at_top[i] {
            top = i;
        }
        if let Block::Heading { level, .. } = block {
            if starts.is_empty() || (*level <= open_level && starts.last() != Some(&top)) {
                starts.push(top);
                open_level = *level;
            }
        }
    }
    if starts.is_empty() && brk.is_none() {
        return;
    }
    let total = doc.blocks.len();
    let mut cuts = vec![0];
    cuts.extend(starts);
    cuts.push(top_end);
    let mut pending = std::mem::take(&mut doc.blocks).into_iter().zip(std::mem::take(&mut doc.block_meta));
    let mut wrapped = Vec::with_capacity(total + 2 * cuts.len() + 2);
    for pair in cuts.windows(2) {
        push_run(&mut wrapped, &mut pending, "<section>\n", "</section>\n", pair[1] - pair[0]);
    }
    if brk.is_some() {
        pending.next(); // the break
        push_run(&mut wrapped, &mut pending, "<div class=\"footer-bottom\">\n", "</div>\n", total - top_end - 1);
    }
    (doc.blocks, doc.block_meta) = wrapped.into_iter().unzip();
}

/// Move the next `len` blocks from `pending` into `out`, between two raw-HTML
/// blocks; nothing when `len` is 0.
fn push_run(
    out: &mut Vec<(Block, BlockMeta)>,
    pending: &mut impl Iterator<Item = (Block, BlockMeta)>,
    open: &str,
    close: &str,
    len: usize,
) {
    if len == 0 {
        return;
    }
    out.push((Block::Other(open.to_string()), BlockMeta::default()));
    out.extend(pending.take(len));
    out.push((Block::Other(close.to_string()), BlockMeta::default()));
}

#[cfg(test)]
#[path = "footer_tests.rs"]
mod tests;
