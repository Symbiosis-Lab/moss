//! A folder listing's cards put in order and drawn as its style asks: the
//! build and a host's preview both draw a listing through [`rows_html`].

use std::collections::HashSet;

use super::row::{render as render_row, render_child, ArticleListItemProps};
use super::{cards_container, CardPictures, ListHolds};
use crate::frontmatter_union::ChildrenCount;
use crate::i18n::dates;
use crate::i18n::Language;
use crate::page::card::{props_for, CardHost, ChildItemProps};
use crate::page::site_page::SitePage;
use crate::sort::{ResolvedSort, SortAxis};

/// How one listing is ordered and drawn.
pub struct RowsAsk<'a> {
    /// `list`, `summary`, `lead` (summary whose first item leads), `grid` or
    /// `poster` (a grid with the words over each cover).
    pub style: &'a str,
    /// `year`, `upcoming` or `none`.
    pub group: &'a str,
    /// The cards arrive in an order a date sort must not undo (upcoming
    /// events soonest first). A sort that is not by date keeps the arrival
    /// order on its own.
    pub pre_ordered: bool,
    /// The folder's resolved sort: its axis fills the card's meta slot, and a
    /// typed list is drawn as typed. `None` lists by date.
    pub sort: Option<&'a ResolvedSort>,
    /// The `url_path`s of the events that have not ended; read only when
    /// `group` is `upcoming`.
    pub upcoming: &'a HashSet<&'a str>,
    /// A body embed's listing, which CSS spaces apart from the page's own.
    pub is_embed: bool,
    /// Width and float the container wears.
    pub placement: &'a crate::media::Placement,
    /// The card grid's covers all load lazily.
    pub lazy_cards: bool,
    /// The cards keep their order but show no date (`dates:none`).
    pub no_dates: bool,
    /// The listed folder's address, for order scope and `data-list-folder`.
    pub folder: Option<&'a str>,
}

impl RowsAsk<'_> {
    pub(super) fn axis(&self) -> SortAxis {
        self.sort.map_or(SortAxis::Date, ResolvedSort::presentation_axis)
    }

    fn keeps_order(&self) -> bool {
        self.pre_ordered || self.sort.is_some_and(|s| !s.axis.shows_date() || s.explicit_order.is_some())
    }

    fn group(&self) -> &str {
        if self.group == "year" && self.is_sequence() { "none" } else { self.group }
    }

    fn is_sequence(&self) -> bool {
        self.sort.is_some_and(ResolvedSort::is_sequence)
    }

    fn is_pin(&self, item: &ChildItemProps) -> bool {
        let in_upcoming_run = self.group() == "upcoming" && self.upcoming.contains(item.url_path.as_str());
        self.sort.is_some_and(|s| s.is_pin(self.folder, &item.url_path, item.order, in_upcoming_run))
    }

    fn date_cmp(&self, a: &ChildItemProps, b: &ChildItemProps, ascending: bool) -> std::cmp::Ordering {
        let order = |k: &crate::sort::DateSortKey<'_>| {
            if let Some(sort) = self.sort {
                sort.order_in(self.folder, k.url_path, k.order)
            } else {
                crate::sort::scoped_order(self.folder, k.url_path, k.order)
            }
        };
        let (mut ak, mut bk) = (a.date_sort_key(), b.date_sort_key());
        (ak.order, bk.order) = (order(&ak), order(&bk));
        self.sort.and_then(|sort| {
            let a_pin = crate::sort::DateSortKey { order: ak.order.filter(|_| self.is_pin(a)), ..ak };
            let b_pin = crate::sort::DateSortKey { order: bk.order.filter(|_| self.is_pin(b)), ..bk };
            sort.pin_cmp(&a_pin, &b_pin)
        }).unwrap_or_else(|| crate::sort::cmp_date_axis(&ak, &bk, ascending))
    }
}

/// Whether a listed page is rich: it has a cover or card text. A listing whose
/// pages are mostly rich defaults to `summary`.
pub fn is_rich(cover: bool, text: Option<&str>) -> bool {
    cover || text.is_some()
}

/// A listing's card for `page`: [`props_for`], with the picture strip a
/// `summary` row draws and the listing's count wording, `count`, on a card
/// that counts without wording of its own. The flag says the card took it.
pub fn row_props<P: SitePage, D: std::borrow::Borrow<P>, H: CardHost<P>>(
    page: &P,
    all: &[D],
    host: &H,
    style: &str,
    pictures: Option<usize>,
    count: Option<&ChildrenCount>,
) -> (ChildItemProps, bool) {
    let mut props = props_for(page, all, host, pictures.filter(|_| matches!(style, "summary" | "lead")));
    let takes_count = props.is_collection() && props.count_setting.is_none();
    if takes_count {
        props.count_setting = count.cloned();
    }
    (props, takes_count)
}

/// The listing's pins, leading subfolders and remaining pages, in display order.
pub struct Arranged<'a> {
    pub pins: Vec<&'a ChildItemProps>,
    pub folders: Vec<&'a ChildItemProps>,
    pub articles: Vec<&'a ChildItemProps>,
}

impl<'a> Arranged<'a> {
    /// Pins, folders and pages, as one run.
    pub fn flat(&self) -> Vec<&'a ChildItemProps> {
        self.pins.iter().chain(&self.folders).chain(&self.articles).copied().collect()
    }
}

/// Orders `items` and splits the folders from the pages.
///
/// For a chronological remainder, every style re-sorts by card date without
/// moving the pins. A card's date can come from somewhere the chain does not look: a folder's
/// newest article, a date in the filename, the file's creation time.
pub fn arrange<'a>(items: &'a [ChildItemProps], ask: &RowsAsk<'_>) -> Arranged<'a> {
    let axis = ask.axis();
    let keep = ask.keeps_order();
    let mut sorted: Vec<&ChildItemProps> = items.iter().collect();
    if !keep {
        let ascending = ask.sort.is_some_and(|s| s.axis == SortAxis::DateAsc);
        sorted.sort_by(|a, b| ask.date_cmp(a, b, ascending));
    }
    let (mut pins, mut remainder): (Vec<_>, Vec<_>) = sorted.into_iter().partition(|item| ask.is_pin(item));
    if ask.group() == "upcoming" {
        remainder = upcoming_first(remainder, std::mem::take(&mut pins), ask, keep);
    }
    // After the pins, folders normally lead. Typed order keeps its positions
    // unless grouping by year. In a chronology without year sections a dated
    // folder takes its place by date.
    let typed = ask.sort.is_some_and(|s| s.explicit_order.is_some());
    let grouped_pins = ask.group() == "upcoming" && ask.sort.is_some_and(ResolvedSort::has_pins);
    let folders_lead = !grouped_pins && (!typed || ask.group() == "year");
    let interleave_dated = ask.group() != "year" && axis.shows_date();
    let (folders, articles) = remainder
        .into_iter()
        .partition(|i| folders_lead && i.subfolder && !(interleave_dated && i.date_display.is_some()));
    Arranged { pins, folders, articles }
}

/// The listing of `items` as its style draws it. `stream`, which draws each
/// page whole, is the build's own and never reaches here.
pub fn rows_html(items: &[ChildItemProps], ask: &RowsAsk<'_>, pictures: &dyn CardPictures, lang: Language, typesetting: Option<&str>) -> String {
    if items.is_empty() {
        return String::new();
    }
    let arranged = arrange(items, ask);
    if !ask.no_dates && !ask.is_sequence() {
        return arranged_html(&arranged, items, ask, pictures, lang, typesetting);
    }
    // Stripped after `arrange`, which places a dated folder by its date.
    let undated = |run: &[&ChildItemProps]| -> Vec<ChildItemProps> {
        run.iter().map(|i| {
            let mut item = ChildItemProps { date_display: None, ..(*i).clone() };
            if ask.is_sequence() {
                item.when_html = None;
            }
            item
        }).collect()
    };
    let (pins, folders, articles) = (undated(&arranged.pins), undated(&arranged.folders), undated(&arranged.articles));
    let undated = Arranged { pins: pins.iter().collect(), folders: folders.iter().collect(), articles: articles.iter().collect() };
    arranged_html(&undated, items, ask, pictures, lang, typesetting)
}

/// [`rows_html`] over cards already [`arrange`]d; `items` are all of them.
fn arranged_html(arranged: &Arranged<'_>, items: &[ChildItemProps], ask: &RowsAsk<'_>, pictures: &dyn CardPictures, lang: Language, typesetting: Option<&str>) -> String {
    let axis = ask.axis();
    if matches!(ask.style, "grid" | "poster") {
        return super::grid::render_list_with_typesetting(&arranged.flat(), pictures, lang, typesetting, ask);
    }
    // `lead` is `summary` markup plus a hook on the container.
    let lead = ask.style == "lead";
    let summary = lead || ask.style == "summary";
    let row = |item: &ChildItemProps| {
        if summary {
            super::summary::render_with_sort(item, lang, typesetting, pictures, if ask.no_dates { SortAxis::Order } else { axis })
        } else {
            render_child(item, lang, typesetting)
        }
    };
    let (folders, articles) = (&arranged.folders, &arranged.articles);

    let mut html = String::new();
    for item in arranged.pins.iter().chain(folders) {
        html.push_str(&row(item));
        html.push('\n');
    }
    if summary && !folders.is_empty() && !articles.is_empty() {
        html.push_str("<hr class=\"moss-child-section-divider\" />\n");
    }
    if ask.group() == "upcoming" {
        html.push_str(&upcoming_sections(articles, ask.upcoming, row));
    } else if ask.group() == "year" && !articles.is_empty() {
        let sections: Vec<String> = bucket_by_year(articles).into_iter().map(|(year, arts)| {
            if !summary {
                return minimal_year_section(year, &arts, ask.no_dates, lang, typesetting);
            }
            let heading = year.map(|y| format!("<h2>{}</h2>\n", dates::format_year_heading(y, lang, typesetting))).unwrap_or_default();
            let rows = arts.iter().map(|a| row(a)).collect::<Vec<_>>().join("\n");
            format!("<section class=\"moss-cards-minimal-year-group moss-cards-minimal-year-group--summary\">\n{heading}{rows}\n</section>")
        }).collect();
        html.push_str(&sections.join("\n"));
    } else {
        for article in articles {
            html.push_str(&row(article));
            html.push('\n');
        }
    }

    // `list` (and any older non-summary name) is the compact date and title
    // index, styled by the CSS keyed off `data-layout="minimal"`; summary
    // rows are `data-layout="list"`.
    let data_layout = if summary { "list" } else { "minimal" };
    let holds = ListHolds::of(items.iter().map(ChildItemProps::is_collection));
    let variant = if lead { super::ListVariant::Lead } else { super::ListVariant::Plain };
    cards_container(data_layout, variant, ask.is_embed, ask.placement, super::ListFacts { axis, holds, folder: ask.folder, has_covers: false }, html.trim())
}

/// Events that have not ended first, then the pins that lead the earlier run
/// and the rest. With `keep_order` each part keeps its given order.
fn upcoming_first<'a>(items: Vec<&'a ChildItemProps>, pins: Vec<&'a ChildItemProps>, ask: &RowsAsk<'_>, keep_order: bool) -> Vec<&'a ChildItemProps> {
    let (mut soon, mut rest): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| ask.upcoming.contains(i.url_path.as_str()));
    if !keep_order {
        soon.sort_by(|a, b| ask.date_cmp(a, b, true));
        rest.sort_by(|a, b| ask.date_cmp(a, b, false));
    }
    soon.into_iter().chain(pins).chain(rest).collect()
}

/// The two runs as `<section class="moss-cards-group" data-group="…">`; an
/// empty run is left out.
fn upcoming_sections(articles: &[&ChildItemProps], upcoming: &HashSet<&str>, row: impl Fn(&ChildItemProps) -> String) -> String {
    let mut html = String::new();
    for (name, in_group) in [("upcoming", true), ("earlier", false)] {
        let items: Vec<&&ChildItemProps> = articles.iter().filter(|a| upcoming.contains(a.url_path.as_str()) == in_group).collect();
        if items.is_empty() {
            continue;
        }
        html.push_str(&format!("<section class=\"moss-cards-group\" data-group=\"{name}\">\n"));
        for article in items {
            html.push_str(&row(article));
            html.push('\n');
        }
        html.push_str("</section>\n");
    }
    html
}

/// One section per year in first-appearance order, never re-sorted, so an
/// order that is not by date survives; the undated run goes last, as the
/// year-group renderer puts it.
fn bucket_by_year<'a>(articles: &[&'a ChildItemProps]) -> Vec<(Option<i32>, Vec<&'a ChildItemProps>)> {
    let mut buckets: Vec<(Option<i32>, Vec<&ChildItemProps>)> = Vec::new();
    for article in articles {
        let year = article.date_raw.as_deref().and_then(dates::extract_year)
            .or_else(|| article.date_display.as_deref().and_then(dates::extract_year));
        match buckets.iter_mut().find(|(y, _)| *y == year) {
            Some((_, bucket)) => bucket.push(*article),
            None => buckets.push((year, vec![*article])),
        }
    }
    if let Some(idx) = buckets.iter().position(|(y, _)| y.is_none()) {
        let undated = buckets.remove(idx);
        buckets.push(undated);
    }
    buckets
}

/// One `list` year section in the year-group renderer's markup, so the
/// minimal row CSS applies; the undated run has no heading.
fn minimal_year_section(year: Option<i32>, arts: &[&ChildItemProps], no_date: bool, lang: Language, typesetting: Option<&str>) -> String {
    let rows = arts
        .iter()
        .map(|a| render_row(&ArticleListItemProps::from(*a), true, no_date, lang, typesetting))
        .collect::<Vec<_>>()
        .join("\n");
    match year {
        Some(y) => format!(
            "<section class=\"moss-cards-minimal-year-group minimal\">\n<h2>{}</h2>\n{rows}\n</section>",
            dates::format_year_heading(y, lang, typesetting)
        ),
        None => format!("<section class=\"moss-cards-minimal-year-group minimal\">\n{rows}\n</section>"),
    }
}

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
