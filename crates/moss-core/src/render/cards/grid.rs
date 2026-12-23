//! Folder card component for homepage and grid shortcodes
//!
//! Renders a grid of folder cards with cover images and titles.
//! Cards display cover image on top, with title and article count on the same row below.
//!
//! The input is [`ChildItemProps`], the one reading of a page every card
//! surface shares (`crate::page::card::props_for`).

use super::{card_links, CardPictures};
use crate::i18n::Language;
use crate::media::html_escape;
use crate::page::card::{ChildItemProps, CoverType};
use crate::render::image::Loading;
use crate::page::excerpt::render_description_html_in_link;

/// Renders a single folder card as HTML with typesetting context.
///
/// When `typesetting == Some("vertical")` and `lang.is_cjk()`, the article
/// count is formatted as CJK numerals (e.g. "12" → "十二篇"), as a summary
/// row formats it.
///
/// `pictures`: how the cover is drawn and coloured ([`CardPictures`]).
///
/// `loading`: when this card's cover is fetched; a listing hands it out
/// through [`CoverLoading`].
///
/// `list_has_covers`: whether ANY card in this caller's row/list has a cover
/// of its own. A hand-picked `:::grid` cell computes it across its own
/// siblings the same way [`render_list_with_typesetting`] does
/// (`build::render::grid_cells::apply_collection_cards`); a lone card passes
/// `false`. When true and THIS card has no cover of its own, the
/// cover slot becomes a quote card (`data-cover="quote"`) carrying the
/// page's description instead of the empty `.moss-card-no-cover`
/// placeholder. With no description the slot is an empty `aria-hidden` tile:
/// the title is already printed below, so repeating it would show it twice.
/// A uniformly coverless list (e.g. a term index) keeps the plain
/// placeholder, because there every card is the same shape and the
/// placeholder is invisible CSS (`moss-card-cover { display: none }`);
/// the quote slot exists only to fill the gap a MIXED list would
/// otherwise leave.
pub fn render_item_with_typesetting(
    props: &ChildItemProps,
    pictures: &dyn CardPictures,
    lang: Language,
    typesetting: Option<&str>,
    loading: Loading,
    list_has_covers: bool,
    // The `sizes=` of the `:::grid` cell the card fills; `None` in a listing.
    grid_cell_sizes: Option<&str>,
) -> String {
    // A folder's meta is its count (preceded by its own date and place when
    // its home page declares one); a leaf's is its date and place, or
    // nothing. The slot is emitted either way so the two shapes keep one
    // layout. One owner across every listing form — see
    // `super::meta_text`, which also HTML-escapes the result.
    let count_label = props.count_label(lang, typesetting);
    let count_text = super::meta_text(
        props.date_display.as_deref(),
        props.when_html.as_deref(),
        props.place.as_deref(),
        count_label.as_deref(),
        props.credits.as_deref(),
    );

    let cover_type = CoverType::resolve(props.cover.as_deref(), props.cover_type);

    let cover_html = match (&props.cover, cover_type) {
        (Some(url), Some(ct)) => {
            let (cover_path, attrs_str) = crate::media::split_pipe(url);
            let cover_attrs = crate::media::parse_media_attrs(attrs_str);
            // The link is named by its title (aria-label below).
            super::cover_html(cover_path, ct, super::cover_alt(&props.title, true), "moss-card-cover", &cover_attrs, true, pictures.assets(), loading, grid_cell_sizes)
        }
        _ if list_has_covers => {
            // The description is markdown (`ChildItemProps::description`'s
            // contract), rendered safely inline.
            let quote = props.description.as_deref().map(str::trim).filter(|s| !s.is_empty());
            format!(
                r#"<div class="moss-card-cover" data-cover="quote"{}>{}</div>"#,
                if quote.is_none() { r#" aria-hidden="true""# } else { "" },
                quote.map(|d| format!("<p>{}</p>", render_description_html_in_link(d))).unwrap_or_default(),
            )
        }
        _ => crate::ast::link_card::NO_COVER.to_string(),
    };

    // One shared ladder for every cover type: `|color=` override →
    // cache/extract by type → iframe dark default.
    let cover_color = pictures.card_color(props.cover.as_deref(), cover_type);
    // An image cover's own shape, where its size was read: a theme lays out
    // by it without waiting for the picture or running script.
    let cover_ratio = match (props.cover.as_deref(), cover_type, pictures.assets()) {
        (Some(cover), Some(CoverType::Image), Some(assets)) => {
            crate::render::image::lookup_dims(assets, crate::media::split_pipe(cover).0)
        }
        _ => None,
    };
    // One `style` attribute carries the cover's band colour, its shape and
    // the page's section colour.
    let style_decls: Vec<String> = cover_color
        .iter()
        .map(|c| format!("--item-cover-color: {}", html_escape(c)))
        .chain(cover_ratio.iter().filter(|(w, h)| *w > 0 && *h > 0).map(|(w, h)| format!("--item-cover-ratio: {w} / {h}")))
        .chain(props.section_color.iter().map(|a| html_escape(&a.style())))
        .collect();
    let cover_color_attrs = format!(
        "{}{}",
        if cover_color.is_some() { " data-cover-color" } else { "" },
        if style_decls.is_empty() { String::new() } else { format!(r#" style="{}""#, style_decls.join("; ")) },
    );

    let kicker_html = kicker_html("", props.kicker.as_deref());

    // Slot order: kicker, meta, title (horizontal-mode layout).
    //
    // Meta IS the visual kicker — a small kicker above (horizontal) or to the
    // right of (vertical) the title, since production callers populate meta
    // and leave kicker empty: same uppercase overline treatment, same
    // position above the title. `kicker, meta, title` is a summary row's
    // slot order too.
    //
    // Description slot — a frontmatter-only paragraph below the title, placed
    // as in a summary row, on every card that shows no count: a folder's "N articles"
    // says what is behind it, and with the count hidden the description is all
    // it has left. Left out when the quote slot above already carries it.
    let used_in_quote_slot = list_has_covers && props.cover.is_none();
    let description_html = props.description.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter(|_| count_label.is_none())
        .filter(|_| !used_in_quote_slot)
        .map(|d| format!(r#"<p class="moss-card-description"{}>{}</p>"#, super::lang_attr(props.lang.as_ref()), render_description_html_in_link(d)))
        .unwrap_or_default();

    // A card with its own action links (an event's `tickets:` or `online:`,
    // a url card field with `text`) is a `<div>` whose title is the page
    // link, with those links after the meta (see
    // `card_links`). Otherwise the card is one link, whose accessible
    // name is the title alone: meta, description and the cover's quote are not
    // part of it. An empty title leaves the link unnamed.
    let event = card_links(props, lang);
    let (open, close, title_html, actions_html) = match &event {
        Some(links) => (
            format!(r#"<div class="moss-card" data-shape="grid"{}{}>"#, props.root_attrs(), cover_color_attrs),
            "</div>".to_string(),
            format!(r#"<span class="moss-card-title"{}>{}{}{}</span>"#, super::lang_attr(props.lang.as_ref()), props.title_kicker_html(), links.title, super::lang_mark(props.lang.as_ref())),
            links.actions.as_str(),
        ),
        None => {
            // A page-less card is a plain box, which may not carry a name of its own.
            let label_attr = if props.title.trim().is_empty() || props.url.is_none() {
                String::new()
            } else {
                // An aria-label replaces the content's name, mark included.
                let named = props.lang.as_ref().filter(|l| !l.name.is_empty()).map(|l| format!("{} ({})", props.title, l.name));
                format!(r#" aria-label="{}""#, html_escape(named.as_deref().unwrap_or(&props.title)))
            };
            let (open, close) = super::link_or_box(
                props.url.as_deref(),
                "div",
                &format!(r#" class="moss-card" data-shape="grid"{}{}{}{}"#, props.rel_attr, label_attr, props.root_attrs(), cover_color_attrs),
            );
            (
                open,
                close,
                format!(r#"<span class="moss-card-title"{}>{}{}{}</span>"#, super::lang_attr(props.lang.as_ref()), props.title_kicker_html(), html_escape(&props.title), super::lang_mark(props.lang.as_ref())),
                "",
            )
        }
    };

    // A folder card that hides its count and has nothing else to say gets no
    // meta element; every other card keeps its (possibly empty) slot.
    let meta_html = if props.child_count.is_some() && count_text.is_empty() {
        String::new()
    } else {
        format!(r#"<span class="moss-card-meta">{}</span>"#, count_text)
    };

    let rest = format!("{}{}{}", super::subtitle_html(props.subtitle.as_deref()), description_html, actions_html);
    shell(&open, &cover_html, &kicker_html, &meta_html, &title_html, &rest, &close)
}

/// The one `.moss-card` shell, for a page's card and an outside link's alike.
fn shell(open: &str, cover: &str, kicker: &str, meta: &str, title: &str, rest: &str, close: &str) -> String {
    format!(r#"{open}{cover}<div class="moss-card-body moss-card-content">{kicker}{meta}{title}{rest}</div>{close}"#)
}

/// The overline above a card's title, with the linked site's icon first when
/// there is one; nothing when there is neither.
fn kicker_html(icon_html: &str, text: Option<&str>) -> String {
    let text = text.filter(|s| !s.is_empty()).map(html_escape).unwrap_or_default();
    if icon_html.is_empty() && text.is_empty() {
        return String::new();
    }
    format!(r#"<span class="moss-card-kicker">{icon_html}{text}</span>"#)
}

/// How many cards of a grid count as its first row on a desktop screen: a
/// cover track is 280px or wider in a column of at most about 1200px. Lazy
/// loading their covers would delay the page's largest paint, which is often
/// a card in that row and not the first.
const FIRST_ROW: usize = 4;

/// Hands out the loading of a card grid's covers in reading order: a cover
/// among the first [`FIRST_ROW`] cards loads with the page, the first such
/// cover at high priority. A page whose opening picture already holds the one
/// high-priority fetch passes `lazy` and every cover loads lazily.
pub struct CoverLoading {
    first_row_left: usize,
    priority_left: bool,
}

impl CoverLoading {
    pub fn new(lazy: bool) -> Self {
        Self { first_row_left: if lazy { 0 } else { FIRST_ROW }, priority_left: !lazy }
    }

    /// The loading of the next card's cover; a card without one still takes its place in the row.
    pub fn next(&mut self, has_cover: bool) -> Loading {
        let in_first_row = self.first_row_left > 0;
        self.first_row_left = self.first_row_left.saturating_sub(1);
        match (has_cover && in_first_row, self.priority_left) {
            (false, _) => Loading::Lazy,
            (true, true) => {
                self.priority_left = false;
                Loading::Priority
            }
            (true, false) => Loading::Eager,
        }
    }
}

/// Renders a grid of folder cards as HTML with typesetting context.
///
/// Passes `typesetting` through to `render_item_with_typesetting` so that
/// CJK numeral formatting is applied when `typesetting == Some("vertical")`
/// and `lang.is_cjk()`.
///
/// `style:poster` and `style:masonry` draw the same cards, flagged
/// `data-poster` or `data-masonry`.
pub fn render_list_with_typesetting<C: std::borrow::Borrow<ChildItemProps>>(
    cards: &[C],
    pictures: &dyn CardPictures,
    lang: Language,
    typesetting: Option<&str>,
    ask: &super::listing::RowsAsk<'_>,
) -> String {
    if cards.is_empty() {
        return String::new();
    }

    // Computed up front (not just for `data-list-has-covers` below) so each
    // item render can decide whether ITS OWN missing cover should become a
    // quote slot — see `render_item`'s `list_has_covers` doc.
    let has_covers = cards.iter().any(|c| c.borrow().cover.is_some());

    let mut loading = CoverLoading::new(ask.lazy_cards);
    let items: String = cards
        .iter()
        .map(|c| {
            let c = c.borrow();
            let loading = loading.next(c.cover.is_some());
            render_item_with_typesetting(c, pictures, lang, typesetting, loading, has_covers, None)
        })
        .collect::<Vec<_>>()
        .join("\n");

    // `.moss-cards-container` carries `container-type: inline-size`, which
    // cannot sit on the grid itself. The CSS picks `--moss-card-min` from the
    // axis and `data-list-has-covers`.
    let facts = super::ListFacts { axis: ask.axis(), holds: super::ListHolds::of(cards.iter().map(|c| c.borrow().is_collection())), folder: ask.folder, has_covers };
    let variant = super::ListVariant::of_grid_style(ask.style).unwrap_or_default();
    super::cards_container("grid", variant, ask.is_embed, ask.placement, facts, &items)
}

/// A bare outside link in a grid cell, drawn as a card in the same shell as
/// a page's (see [`shell`]); its overline is the host, as on any card that
/// leads off the site ([`crate::page::card::kicker`]).
///
/// `title` and `favicon` are the caller's business
/// (`build::render::grid_cells::external_card_markup` works out author-text-
/// vs-fetched precedence and reads the link-metadata cache); `cover_html`
/// is fully-formed HTML — either the author's own image, rendered through
/// the ordinary cover pipeline, or the plain no-cover placeholder when
/// there's nothing to show yet.
pub fn render_external_card(
    href: &str,
    title: &str,
    favicon: Option<&str>,
    cover_html: &str,
) -> String {
    // `ImageContext::Favicon` short-circuits to a bare 16×16 `<img>`: no
    // manifest, no `<picture>`, no LQIP.
    let favicon_assets = crate::asset_snapshot::AssetSnapshot::new();
    let favicon_html = favicon
        .filter(|f| !f.is_empty())
        .map(|f| {
            crate::render::image::synthesize_image_html(
                f,
                "",
                &favicon_assets,
                crate::render::image::ImageContext::Favicon,
                &crate::render::image::ImageRenderOptions {
                    class: Some("moss-card-kicker-favicon"),
                    ..Default::default()
                },
            )
        })
        .unwrap_or_default();
    let host = crate::page::card::kicker(None, Some(href));
    shell(
        &format!(r#"<a href="{}" class="moss-card" data-shape="grid" data-external target="_blank" rel="noopener">"#, html_escape(href)),
        cover_html,
        &kicker_html(&favicon_html, host.as_deref()),
        r#"<span class="moss-card-meta"></span>"#,
        &format!(r#"<span class="moss-card-title">{}</span>"#, html_escape(title)),
        "",
        "</a>",
    )
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
