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
    /// A property name, `year`, `upcoming` or `none`.
    pub group: &'a str,
    /// The cards arrive in core's final order (an event listing, or upcoming
    /// events soonest first), which nothing here re-sorts or regroups. A sort
    /// that is not by date keeps the arrival order on its own.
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

    fn is_pin(&self, item: &ChildItemProps) -> bool {
        self.sort.is_some_and(|s| s.is_pin(self.folder, &item.url_path, item.order))
    }

    /// Cards by their own date, through the comparator core sorts pages with.
    fn sort_by_date(&self, cards: &mut [&ChildItemProps], ascending: bool) {
        let by_date = ResolvedSort::by(SortAxis::Date);
        let sort = self.sort.unwrap_or(&by_date);
        cards.sort_by(|a, b| sort.cmp_keys(self.folder, a.date_sort_key(), b.date_sort_key(), |ak, bk| crate::sort::cmp_date_axis(ak, bk, ascending)));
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
/// A chronological remainder is re-sorted by card date, whose date can come
/// from where core's chain does not look: a folder's newest article.
pub fn arrange<'a>(items: &'a [ChildItemProps], ask: &RowsAsk<'_>) -> Arranged<'a> {
    let axis = ask.axis();
    let mut sorted: Vec<&ChildItemProps> = items.iter().collect();
    let keeps_order = ask.pre_ordered || ask.sort.is_some_and(|s| !s.axis.shows_date() || s.explicit_order.is_some());
    if !keeps_order {
        ask.sort_by_date(&mut sorted, ask.sort.is_some_and(|s| s.axis == SortAxis::DateAsc));
    }
    // Core already placed a pre-ordered listing's pins (between an event
    // listing's two runs).
    let (pins, remainder): (Vec<_>, Vec<_>) = if ask.pre_ordered { (Vec::new(), sorted) } else { sorted.into_iter().partition(|item| ask.is_pin(item)) };
    // After the pins, folders normally lead. Typed order keeps its positions
    // unless grouping by year. In a chronology without year sections a dated
    // folder takes its place by date.
    let typed = ask.sort.is_some_and(|s| s.explicit_order.is_some());
    let folders_lead = !ask.pre_ordered && (!typed || ask.group == "year");
    let interleave_dated = ask.group != "year" && axis.shows_date();
    let (folders, articles) = remainder
        .into_iter()
        .partition(|i| folders_lead && i.subfolder && !(interleave_dated && i.date_display.is_some()));
    Arranged { pins, folders, articles }
}

/// The prefix disambiguates a property named after a built-in grouping.
pub fn group_property(group: &str) -> Option<&str> {
    match group {
        "" | "year" | "upcoming" | "none" => None,
        _ => Some(group.strip_prefix("property:").unwrap_or(group).trim()).filter(|s| !s.is_empty()),
    }
}

/// Group on identity, display the label. Never promote arbitrary private
/// frontmatter to a public heading just because a listing names it.
pub fn group_values(
    field: &str,
    declared: Option<&crate::fields::TypedValue>,
    kinds: &[crate::terms::kinds::TermKind],
    lang: Language,
    typesetting: Option<&str>,
    raw: impl FnOnce() -> Option<serde_json::Value>,
) -> Vec<(String, String)> {
    use crate::fields::{text, TypedValue};
    if let Some(value) = declared {
        let link = |p: &crate::fields::PageLink| (p.target.as_str().to_owned(), text::link_name(p).to_owned());
        return match value {
            TypedValue::Choice { value, label } => vec![(value.clone(), label.clone())],
            TypedValue::Page(p) => vec![link(p)],
            TypedValue::Pages(ps) => ps.iter().map(link).collect(),
            _ => {
                let label = text::value_text(value, lang, typesetting);
                let key = serde_json::to_string(value).unwrap_or_else(|_| label.clone());
                vec![(key, label)]
            }
        };
    }
    let kind = kinds.iter().find(|k| k.fields.iter().any(|name| name == field));
    if kind.is_none() && !crate::schema_fields::shown_in_source(field) {
        return Vec::new();
    }
    let Some(value) = raw() else { return Vec::new() };
    let values = value.as_array().map(Vec::as_slice).unwrap_or_else(|| std::slice::from_ref(&value));
    values.iter().filter_map(|v| {
        let name = match v {
            serde_json::Value::String(s) => s.trim().to_owned(),
            serde_json::Value::Number(_) | serde_json::Value::Bool(_) => v.to_string(),
            _ => return None,
        };
        let label = kind.and_then(|k| k.published(field, lang.as_bcp47_attr(), &name)?.ok()).unwrap_or(&name);
        Some((crate::terms::term_fold(&name), label.to_owned()))
    }).collect()
}

/// The listing of `items` as its style draws it. `stream`, which draws each
/// page whole, is the build's own and never reaches here.
pub fn rows_html(items: &[ChildItemProps], ask: &RowsAsk<'_>, pictures: &dyn CardPictures, lang: Language, typesetting: Option<&str>) -> String {
    if items.is_empty() {
        return String::new();
    }
    let arranged = arrange(items, ask);
    let sequence = ask.sort.is_some_and(ResolvedSort::is_sequence);
    if !ask.no_dates && !sequence {
        return grouped_html(&arranged, ask, pictures, lang, typesetting);
    }
    // Stripped after `arrange`, which places a dated folder by its date.
    let undated = |run: &[&ChildItemProps]| -> Vec<ChildItemProps> {
        run.iter().map(|i| {
            let mut item = ChildItemProps { date_display: None, ..(*i).clone() };
            if sequence {
                item.when_html = None;
            }
            item
        }).collect()
    };
    let (pins, folders, articles) = (undated(&arranged.pins), undated(&arranged.folders), undated(&arranged.articles));
    let undated = Arranged { pins: pins.iter().collect(), folders: folders.iter().collect(), articles: articles.iter().collect() };
    grouped_html(&undated, ask, pictures, lang, typesetting)
}

fn grouped_html(arranged: &Arranged<'_>, ask: &RowsAsk<'_>, pictures: &dyn CardPictures, lang: Language, typesetting: Option<&str>) -> String {
    let draw = |rows: &Arranged<'_>| arranged_html(rows, ask, pictures, lang, typesetting);
    if group_property(ask.group).is_none() {
        return draw(arranged);
    }
    let mut positions = std::collections::HashMap::new();
    let mut buckets: Vec<(&str, Vec<&ChildItemProps>)> = Vec::new();
    let mut missing = Vec::new();
    for item in arranged.flat() {
        let mut seen = HashSet::new();
        for (value, label) in &item.groups {
            let key = value.trim();
            if !key.is_empty() && seen.insert(key) {
                let index = positions.entry(key).or_insert_with(|| {
                    buckets.push((label, Vec::new()));
                    buckets.len() - 1
                });
                buckets[*index].1.push(item);
            }
        }
        if seen.is_empty() {
            missing.push(item);
        }
    }
    if buckets.is_empty() {
        return draw(arranged);
    }
    if !missing.is_empty() {
        buckets.push(("", missing));
    }
    buckets.into_iter().map(|(label, articles)| {
        let heading = if label.is_empty() { String::new() } else { format!("<h2>{}</h2>", crate::media::html_escape(label)) };
        let cards = draw(&Arranged { pins: vec![], folders: vec![], articles });
        format!("<section class=\"moss-cards-group\">{heading}{cards}</section>")
    }).collect()
}

fn arranged_html(arranged: &Arranged<'_>, ask: &RowsAsk<'_>, pictures: &dyn CardPictures, lang: Language, typesetting: Option<&str>) -> String {
    let axis = ask.axis();
    if super::ListVariant::of_grid_style(ask.style).is_some() {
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
    if ask.group == "upcoming" {
        html.push_str(&upcoming_sections(articles, ask.upcoming, row));
    } else if ask.group == "year" && !articles.is_empty() {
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
    let holds = ListHolds::of(arranged.pins.iter().chain(&arranged.folders).chain(&arranged.articles).map(|item| item.is_collection()));
    let variant = if lead { super::ListVariant::Lead } else { super::ListVariant::Plain };
    cards_container(data_layout, variant, ask.is_embed, ask.placement, super::ListFacts { axis, holds, folder: ask.folder, has_covers: false }, html.trim())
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
