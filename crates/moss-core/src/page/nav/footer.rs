//! The site footer: the element with its default links, and the pass that
//! drops it when nothing filled it. The build and every host draw it from here.

use crate::page::site_page::SitePage;
use crate::i18n::Language;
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
    footer_pages.sort_by(|a, b| match (a.weight(), b.weight()) {
        (Some(aw), Some(bw)) => aw.cmp(&bw).then_with(|| a.nav_text().cmp(b.nav_text())),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.nav_text().cmp(b.nav_text()),
    });
    let page_links: Vec<String> = footer_pages.iter().map(|p| {
        let pretty = crate::resolve::output_url::to_pretty_url(p.url_path());
        let class = if current_url == Some(p.url_path()) { "footer-link active" } else { "footer-link" };
        format!(r#"<a href="/{}" class="{class}">{}</a>"#, pretty.trim_start_matches('/'), html_escape(p.nav_text()))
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
pub fn strip_empty_footer(html: String, footer_left_has_content: bool, footer_end_has_content: bool) -> String {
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
    let mut rest = rest.to_string();
    let colophon = rest.split_once(COLOPHON_OPEN).and_then(|(gap, after)| after.split_once(COLOPHON_CLOSE).map(|(mark, after)| (gap, mark, after)));
    if let (Some((gap, mark, after)), Some(at)) = (colophon, kept.rfind("</footer>")) {
        kept.insert_str(at, &format!("    {mark}\n"));
        // The blank gap the colophon sat in goes with it.
        rest = if gap.trim().is_empty() { after.to_string() } else { format!("{gap}{after}") };
    }
    erase_colophon_bounds(format!("{before}{kept}{rest}"))
}
