//! Folder-listing sort: types and inference cascade.
//!
//! Pure Rust, zero I/O. Consumed by:
//!   - the build pipeline (scan pass, card renderer, series-nav)
//!   - the editor form (to show "inferred: date" next to undeclared sort:)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "lowercase")]
pub enum SortAxis {
    /// Newest first — the default, and the only direction before `DateAsc`
    /// existed.
    Date,
    /// Oldest first. A second, sibling axis rather than a flag on `Date`: a
    /// reader picks `sort:` from one flat list of tokens, and `date-asc`
    /// reads the same way `date`/`order`/`title` already do. Presents
    /// identically to `Date` everywhere but the comparator's direction — see
    /// [`SortAxis::shows_date`].
    #[serde(rename = "date-asc")]
    DateAsc,
    /// Authored order, by each page's `order:`. `weight` is its older name.
    #[serde(alias = "weight")]
    Order,
    Title,
}

impl SortAxis {
    /// The axis a `sort:` token names, older spellings included.
    pub fn named(token: &str) -> Option<SortAxis> {
        serde_yaml::from_value(serde_yaml::Value::String(token.to_string())).ok()
    }

    /// True for either date axis — `Date` and `DateAsc` present identically
    /// (a compact date in the card meta slot, auto-year-grouping), and only
    /// [`cmp_date_axis`]'s direction tells them apart. Callers deciding
    /// "does this listing show a date" call this instead of comparing to
    /// `Date` alone, so `DateAsc` is never silently treated like `Order`/`Title`.
    pub fn shows_date(&self) -> bool {
        matches!(self, Self::Date | Self::DateAsc)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(untagged)]
pub enum SortField {
    Axis(SortAxis),
    List(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ResolvedSort {
    pub axis: SortAxis,
    pub explicit_order: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scope: Option<SortScope>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
struct SortScope {
    folder: String,
    pins: Option<Pins>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
enum Pins {
    None,
    Prefix,
    Sequence,
}

impl ResolvedSort {
    pub fn by(axis: SortAxis) -> Self {
        Self { axis, explicit_order: None, scope: None }
    }

    pub fn with_list(axis: SortAxis, order: Vec<String>) -> Self {
        Self { explicit_order: Some(order), ..Self::by(axis) }
    }

    fn scoped(mut self, folder: &str, pins: Option<Pins>) -> Self {
        self.scope = Some(SortScope { folder: folder.to_string(), pins });
        self
    }

    /// Reuse a declared plan in the selector's URL scope.
    pub(crate) fn in_listing(mut self, folder: &str) -> Self {
        if let Some(scope) = &mut self.scope {
            scope.folder = folder.to_string();
        } else if self.axis != SortAxis::Order || self.explicit_order.is_some() {
            self = self.scoped(folder, None);
        }
        self
    }

    /// Hand order in which every `order` counts, wherever its page lies.
    pub fn by_order_alone(mut self) -> Self {
        self.axis = SortAxis::Order;
        self.scope = None;
        self
    }

    pub fn is_inferred(&self) -> bool {
        self.scope.as_ref().is_some_and(|scope| scope.pins.is_some())
    }

    pub fn is_sequence(&self) -> bool {
        self.scope.as_ref().is_some_and(|scope| scope.pins == Some(Pins::Sequence))
    }

    pub fn has_pins(&self) -> bool {
        self.scope.as_ref().is_some_and(|scope| matches!(scope.pins, Some(Pins::Prefix | Pins::Sequence)))
    }

    /// Callers keep pins out of an event listing's upcoming run.
    pub fn is_pin(&self, folder: Option<&str>, url: &str, order: Option<i32>) -> bool {
        self.has_pins() && self.order_in(folder, url, order).is_some()
    }

    // Only an explicit Order axis uses raw order across folder boundaries.
    pub fn order_in(&self, folder: Option<&str>, url: &str, order: Option<i32>) -> Option<i32> {
        if self.axis == SortAxis::Order && self.explicit_order.is_none() && self.scope.is_none() {
            return order;
        }
        scoped_order(folder.or(self.scope.as_ref().map(|s| s.folder.as_str())), url, order)
    }

    /// Compare by date without letting a pin outrank a different date.
    pub(crate) fn chronological(&self, axis: SortAxis) -> Self {
        let mut sort = self.clone();
        sort.axis = axis;
        sort.explicit_order = None;
        if let Some(scope) = &mut sort.scope {
            scope.pins = None;
        }
        sort
    }

    /// The earlier run still displays dates, even if all its pages are pinned.
    pub(crate) fn earlier_run(&self, has_pins: bool) -> Self {
        let mut sort = self.chronological(SortAxis::Date);
        if has_pins {
            if let Some(scope) = &mut sort.scope {
                scope.pins = Some(Pins::Prefix);
            }
        }
        sort
    }

    /// The one comparator for a listing's entries, whether read off pages or
    /// off their cards: each key's `order` is scoped (to `folder`, else the
    /// sort's own), pins go first by order, and `by_axis` settles the rest.
    pub fn cmp_keys(&self, folder: Option<&str>, mut a: DateSortKey<'_>, mut b: DateSortKey<'_>, by_axis: impl FnOnce(&DateSortKey<'_>, &DateSortKey<'_>) -> std::cmp::Ordering) -> std::cmp::Ordering {
        a.order = self.order_in(folder, a.url_path, a.order);
        b.order = self.order_in(folder, b.url_path, b.order);
        if self.has_pins() && (a.order.is_some() || b.order.is_some()) {
            return cmp_order_then_newest(&a, &b).then_with(|| a.url_path.cmp(b.url_path));
        }
        by_axis(&a, &b)
    }

    /// Axis driving card *presentation* (the meta slot), as opposed to
    /// ordering. An explicit-order listing is a curated sequence, not a
    /// chronological feed, so its cards present like an order listing —
    /// no per-card date — even when the ordering axis is Date.
    pub fn presentation_axis(&self) -> SortAxis {
        if self.explicit_order.is_some() || self.is_sequence() {
            SortAxis::Order
        } else {
            self.axis
        }
    }

    /// A chronology, not a sequence: a title, a hand order or a typed order is not one.
    pub fn is_date_order(&self) -> bool {
        self.presentation_axis().shows_date()
    }
}

/// Minimal document trait for sort inference. Both moss-build's
/// ParsedDocument and the editor's in-memory document model implement this.
pub trait SortableDoc {
    fn url_path(&self) -> &str;
    fn date(&self) -> Option<&str>;
    fn order(&self) -> Option<i32>;
    fn declared_sort(&self) -> Option<&SortField>;
    fn clean_stem(&self) -> &str;
    /// Whether this doc is a folder-index page. moss uses pretty URLs
    /// (`<stem>/index.html`) for both articles and subfolder indexes, so
    /// the URL pattern alone can't tell them apart. Implementors that
    /// distinguish via metadata (e.g. `kind == Folder`) should override.
    /// Default returns false — safe for callers that only ever pass
    /// articles in.
    fn is_folder_index(&self) -> bool {
        false
    }

    /// The name an explicit `sort: [a, b, c]` list matches this child
    /// against. Defaults to `clean_stem()`, correct for a leaf — its own
    /// filename is exactly what an author types to name it.
    ///
    /// A folder index is the case this default gets wrong: its home file is
    /// very often literally `index.md` (the generic convention, not a
    /// self-named file), so its `clean_stem()` is the fixed string
    /// `"index"` — never what an author would write to name the folder
    /// itself. `render/html.rs`'s own "every folder index's clean_stem is
    /// 'index'" comment already routes around this same fact for sibling
    /// identity; an explicit-order list must do the same, or a folder named
    /// in the list silently falls through to the inferred axis instead of
    /// keeping its declared position — invisible in a flat folder (an
    /// article's `clean_stem` already matches), and only visible once the
    /// matching child is itself a folder.
    ///
    /// An implementor whose `url_path()` can name the folder some other way
    /// should override this; the default keeps today's behavior.
    fn order_match_name(&self) -> &str {
        self.clean_stem()
    }
}

pub fn resolve_folder_sort<D: SortableDoc>(
    folder: &D,
    children: &[&D],
) -> ResolvedSort {
    resolve_folder_sort_with_undated(folder, children).0
}

/// The name an explicit `sort: [a, b]` matches a page by: its clean stem, or
/// for a folder home the folder's own directory name as written on disk
/// (`京都・鎌倉`, not its slug), falling back to the url segment and then the stem.
pub fn order_match_name<'a>(is_folder: bool, source_path: Option<&'a str>, url_path: &'a str, clean_stem: &'a str) -> &'a str {
    if !is_folder {
        return clean_stem;
    }
    source_path
        .and_then(|p| p.rsplit('/').nth(1))
        .or_else(|| url_path.trim_end_matches("index.html").trim_end_matches('/').rsplit('/').next())
        .filter(|s| !s.is_empty())
        .unwrap_or(clean_stem)
}

/// Each folder home in `docs` (by index), the sort its direct children
/// resolve to, and the children [`resolve_folder_sort_with_undated`] reports
/// as undated. A direct child is a page or a subfolder's home one level
/// below the folder; the root's home (`index.html`) holds the top level.
pub fn direct_children_sorts<D: SortableDoc>(docs: &[D]) -> Vec<(usize, ResolvedSort, Vec<&D>)> {
    // A pretty address makes every page a folder home, so comparing each home
    // with each doc would cost the square of the site's size.
    let mut by_folder: std::collections::HashMap<&str, Vec<usize>> = std::collections::HashMap::new();
    for (i, d) in docs.iter().enumerate() {
        let url = d.url_path();
        for (folder, below) in std::iter::once(("", url)).chain(url.match_indices('/').filter_map(|(slash, _)| url.split_at_checked(slash + 1))) {
            let name = below.trim_end_matches("/index.html").trim_end_matches('/');
            if !name.is_empty() && !name.contains('/') {
                by_folder.entry(folder).or_default().push(i);
            }
        }
    }
    docs.iter()
        .enumerate()
        .filter_map(|(fi, folder)| {
            let url = folder.url_path();
            if url != "index.html" && !url.ends_with("/index.html") {
                return None;
            }
            let children: Vec<&D> = by_folder
                .get(url.trim_end_matches("index.html"))
                .into_iter()
                .flatten()
                .filter(|&&i| i != fi)
                .map(|&i| &docs[i])
                .collect();
            let (resolved, undated) = resolve_folder_sort_with_undated(folder, &children);
            Some((fi, resolved, undated))
        })
        .collect()
}

/// A page's own listing scope, in URL space (pretty or flat URLs).
fn in_folder(folder: &str, url: &str) -> bool {
    let leaf = url.strip_suffix("/index.html").unwrap_or(url);
    leaf.rsplit_once('/').map_or("", |(dir, _)| dir) == folder.trim_matches('/')
}

pub fn scoped_order(folder: Option<&str>, url: &str, order: Option<i32>) -> Option<i32> {
    order.filter(|_| folder.is_none_or(|dir| in_folder(dir, url)))
}

/// Resolve the order from the listed members, not the host's other children.
pub fn resolve_listing_sort<D: SortableDoc>(
    folder: &str,
    declared: Option<&SortField>,
    children: &[&D],
) -> ResolvedSort {
    match declared {
        Some(SortField::Axis(axis)) => ResolvedSort::by(*axis).in_listing(folder),
        Some(SortField::List(items)) => {
            let stems = items.iter().map(|s| crate::frontmatter_typed::frontmatter_ref_to_stem(s)).collect();
            let axis = legacy_axis(children, |d| in_folder(folder, d.url_path()) && d.order().is_some());
            ResolvedSort::with_list(axis, stems).scoped(folder, None)
        }
        None => infer_axis(folder, children).0,
    }
}

/// Also report undated pages when too few dated ones left an unpinned folder
/// on title order. The scan uses this to suggest completing the dates.
pub fn resolve_folder_sort_with_undated<'a, D: SortableDoc>(
    folder: &D,
    children: &[&'a D],
) -> (ResolvedSort, Vec<&'a D>) {
    let dir = folder.url_path().strip_suffix("index.html").unwrap_or(folder.url_path()).trim_end_matches('/');
    if let Some(declared) = folder.declared_sort() {
        return (resolve_listing_sort(dir, Some(declared), children), Vec::new());
    }
    let (sort, partly_dated) = infer_axis(dir, children);
    let undated = if partly_dated && !sort.has_pins() {
        children.iter().copied().filter(|c| !c.is_folder_index() && c.date().is_none()).collect()
    } else {
        Vec::new()
    };
    (sort, undated)
}

/// Nav labels without a folder plan keep their existing unscoped fallback.
pub fn inferred_sort<D: SortableDoc>(children: &[&D]) -> ResolvedSort {
    ResolvedSort::by(legacy_axis(children, |d| d.order().is_some()))
}

// Picks `Order` from any ordered entry and never infers pins, which `infer_axis` does not: a typed list and nav labels need that.
fn legacy_axis<D: SortableDoc>(children: &[&D], ordered: impl Fn(&D) -> bool) -> SortAxis {
    let pages = || children.iter().copied().filter(|c| !c.is_folder_index());
    if pages().any(&ordered) {
        SortAxis::Order
    } else if half_dated(pages()) {
        SortAxis::Date
    } else if children.iter().copied().any(ordered) {
        SortAxis::Order
    } else {
        SortAxis::Title
    }
}

fn half_dated<'a, D: SortableDoc + 'a>(pages: impl Iterator<Item = &'a D>) -> bool {
    let (dated, total) = pages.fold((0, 0), |(dated, total), p| (dated + usize::from(p.date().is_some()), total + 1));
    dated > 0 && dated * 2 >= total
}

fn infer_axis<D: SortableDoc>(folder: &str, children: &[&D]) -> (ResolvedSort, bool) {
    let ordered = |d: &D| d.order().is_some() && in_folder(folder, d.url_path());
    let pinned = children.iter().copied().filter(|d| ordered(d)).count();
    // Folder entries count toward the sequence, but not the date signal:
    // the remainder reads as a listing of its own, with folders as context.
    let rest = || children.iter().copied().filter(|d| !d.is_folder_index() && !ordered(d));
    let chronological = half_dated(rest());
    let axis = if chronological { SortAxis::Date } else { SortAxis::Title };
    let pins = if pinned == 0 {
        Pins::None
    } else if pinned * 2 >= children.len() {
        Pins::Sequence
    } else {
        Pins::Prefix
    };
    (ResolvedSort::by(axis).scoped(folder, Some(pins)), !chronological && rest().any(|d| d.date().is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_field_parses_axis_strings() {
        assert!(matches!(serde_yaml::from_str::<SortField>("date").unwrap(), SortField::Axis(SortAxis::Date)));
        assert!(matches!(serde_yaml::from_str::<SortField>("date-asc").unwrap(), SortField::Axis(SortAxis::DateAsc)));
        assert!(matches!(serde_yaml::from_str::<SortField>("order").unwrap(), SortField::Axis(SortAxis::Order)));
        assert!(matches!(serde_yaml::from_str::<SortField>("title").unwrap(), SortField::Axis(SortAxis::Title)));
    }

    #[test]
    fn shows_date_is_true_for_both_date_axes_only() {
        assert!(SortAxis::Date.shows_date());
        assert!(SortAxis::DateAsc.shows_date());
        assert!(!SortAxis::Order.shows_date());
        assert!(!SortAxis::Title.shows_date());
    }

    #[test]
    fn sort_field_parses_list() {
        let f: SortField = serde_yaml::from_str("[intro, setup, advanced]").unwrap();
        match f {
            SortField::List(items) => assert_eq!(items, vec!["intro", "setup", "advanced"]),
            _ => panic!("expected List"),
        }
    }

    #[test]
    fn sort_field_rejects_unknown_axis() {
        assert!(serde_yaml::from_str::<SortField>("random").is_err());
    }
}

#[cfg(test)]
mod inference_tests {
    use super::*;

    #[derive(Debug, Default)]
    pub(super) struct TestDoc {
        url: String,
        stem: String,
        date_v: Option<String>,
        order_v: Option<i32>,
        sort_v: Option<SortField>,
        folder_v: bool,
    }
    impl SortableDoc for TestDoc {
        fn url_path(&self) -> &str { &self.url }
        fn date(&self) -> Option<&str> { self.date_v.as_deref() }
        fn order(&self) -> Option<i32> { self.order_v }
        fn declared_sort(&self) -> Option<&SortField> { self.sort_v.as_ref() }
        fn clean_stem(&self) -> &str { &self.stem }
        fn is_folder_index(&self) -> bool { self.folder_v }
    }
    pub(super) fn art(stem: &str, date: Option<&str>, w: Option<i32>) -> TestDoc {
        TestDoc {
            url: format!("{}.html", stem),
            stem: stem.into(),
            date_v: date.map(|s| s.into()),
            order_v: w,
            sort_v: None,
            folder_v: false,
        }
    }
    pub(super) fn folder(url: &str, sort: Option<SortField>) -> TestDoc {
        TestDoc { url: url.into(), sort_v: sort, folder_v: true, ..Default::default() }
    }

    #[test]
    fn names_the_undated_children_only_when_the_date_axis_was_missed() {
        let f = folder("blog/index.html", None);
        let (a, b, c) = (art("a", Some("2025-01-01"), None), art("b", None, None), art("c", None, None));
        let names = |kids: &[&TestDoc]| resolve_folder_sort_with_undated(&f, kids).1.iter().map(|d| d.stem.clone()).collect::<Vec<_>>();
        assert_eq!(names(&[&a, &b, &c]), ["b", "c"]);
        assert!(names(&[&b, &c]).is_empty(), "nothing dated: title order is natural");
        let kids: Vec<TestDoc> = (0..5).map(|i| art(&format!("k{i}"), (i < 4).then_some("2025-01-01"), None)).collect();
        let refs: Vec<&TestDoc> = kids.iter().collect();
        assert!(names(&refs).is_empty(), "4 of 5 dated reaches the threshold");
    }

    #[test]
    fn explicit_axis_wins() {
        let f = folder("blog/index.html", Some(SortField::Axis(SortAxis::Title)));
        let a = art("a", Some("2025-01-01"), None);
        let r = resolve_folder_sort(&f, &[&a]);
        assert_eq!(r.axis, SortAxis::Title);
        assert!(r.explicit_order.is_none());
    }

    #[test]
    fn explicit_list_keeps_its_stems() {
        let f = folder("blog/index.html", Some(SortField::List(vec!["a".into(), "b".into()])));
        let a = art("a", None, None);
        let b = art("b", None, None);
        let r = resolve_folder_sort(&f, &[&a, &b]);
        assert_eq!(r.explicit_order.as_ref().unwrap().len(), 2);
        assert_eq!(r.axis, SortAxis::Title, "tail axis inferred from undated children");
    }

    #[test]
    fn explicit_list_refs_normalized_to_stems() {
        // Entries written as `[[Wikilinks]]`, quoted paths, or bare names must
        // all collapse to the filename stem in `explicit_order`, so they match
        // `clean_stem()` when `sort_by_resolved` partitions listed children.
        let f = folder(
            "blog/index.html",
            Some(SortField::List(vec![
                "[[gamma]]".into(),
                "posts/alpha.md".into(),
                "beta".into(),
            ])),
        );
        let a = art("alpha", None, None);
        let b = art("beta", None, None);
        let g = art("gamma", None, None);
        let r = resolve_folder_sort(&f, &[&a, &b, &g]);
        assert_eq!(
            r.explicit_order.as_deref(),
            Some(["gamma".to_string(), "alpha".to_string(), "beta".to_string()].as_slice()),
            "wikilink/path/bare refs must all normalize to bare stems"
        );
    }

    #[test]
    fn every_page_ordered_presents_as_a_sequence() {
        let f = folder("docs/index.html", None);
        let a = art("docs/intro", None, Some(10));
        let b = art("docs/advanced", None, Some(20));
        let r = resolve_folder_sort(&f, &[&a, &b]);
        assert_eq!(r.presentation_axis(), SortAxis::Order);
    }

    #[test]
    fn dates_above_threshold_infer_date() {
        let f = folder("blog/index.html", None);
        let a = art("a", Some("2025-01-01"), None);
        let b = art("b", Some("2025-02-01"), None);
        let c = art("c", Some("2025-03-01"), None);
        let d = art("d", Some("2025-04-01"), None);
        let e = art("e", None, None);
        let r = resolve_folder_sort(&f, &[&a, &b, &c, &d, &e]);
        assert_eq!(r.axis, SortAxis::Date);  // 4/5 dated
    }

    #[test]
    fn one_undated_page_in_a_small_dated_folder_keeps_date_order() {
        let f = folder("audits/index.html", None);
        let a = art("a", Some("2007-01-25"), None);
        let b = art("b", Some("2016-06-16"), None);
        let c = art("c", Some("2012-05-24"), None);
        let new = art("new", None, None);
        let r = resolve_folder_sort(&f, &[&a, &b, &c, &new]);
        assert_eq!(r.axis, SortAxis::Date);
    }

    #[test]
    fn dates_below_threshold_fallback_to_title() {
        let f = folder("projects/index.html", None);
        let a = art("a", Some("2025-01-01"), None);
        let b = art("b", None, None);
        let c = art("c", None, None);
        let d = art("d", None, None);
        let e = art("e", None, None);
        let r = resolve_folder_sort(&f, &[&a, &b, &c, &d, &e]);
        assert_eq!(r.axis, SortAxis::Title);  // 1/5 dated, under half
    }

    #[test]
    fn half_ordered_presents_as_a_sequence_with_a_date_remainder() {
        let f = folder("hybrid/index.html", None);
        let a = art("hybrid/a", Some("2025-01-01"), Some(1));
        let b = art("hybrid/b", Some("2025-02-01"), None);
        let r = resolve_folder_sort(&f, &[&a, &b]);
        assert_eq!(r.axis, SortAxis::Date);
        assert_eq!(r.presentation_axis(), SortAxis::Order);
    }

    #[test]
    fn subfolders_excluded_from_inference() {
        let f = folder("root/index.html", None);
        let article = art("welcome", None, None);
        let sub_a = folder("root/news/index.html", None);
        let sub_b = folder("root/projects/index.html", None);
        let r = resolve_folder_sort(&f, &[&article, &sub_a, &sub_b]);
        assert_eq!(r.axis, SortAxis::Title);
    }

    #[test]
    fn ordered_subfolders_count_toward_a_sequence() {
        let f = folder("root/index.html", None);
        let article = art("welcome", None, None);
        let mut ordered = folder("root/news/index.html", None);
        ordered.order_v = Some(1);
        let plain = folder("root/projects/index.html", None);
        let mixed = resolve_folder_sort(&f, &[&article, &plain, &ordered]);
        assert!(mixed.has_pins());
        assert!(!mixed.is_sequence());
        assert!(resolve_folder_sort(&f, &[&plain, &ordered]).is_sequence());
        assert_eq!(inferred_sort(&[&plain, &ordered]).axis, SortAxis::Order);
    }

    #[test]
    fn an_ordered_subfolder_leaves_dated_posts_on_their_dates() {
        let f = folder("root/index.html", None);
        let posts = [art("a", Some("2024-01-01"), None), art("b", Some("2024-02-01"), None)];
        let mut ordered = folder("root/news/index.html", None);
        ordered.order_v = Some(1);
        let (r, undated) = resolve_folder_sort_with_undated(&f, &[&posts[0], &posts[1], &ordered]);
        assert_eq!(r.axis, SortAxis::Date);
        assert!(undated.is_empty());
    }

    #[test]
    fn an_ordered_subfolder_settles_a_partly_dated_folder_without_the_warning() {
        let f = folder("root/index.html", None);
        let pages = [art("a", Some("2024-01-01"), None), art("b", None, None), art("c", None, None)];
        let mut ordered = folder("root/news/index.html", None);
        let mut children = vec![&pages[0], &pages[1], &pages[2]];
        let (r, undated) = resolve_folder_sort_with_undated(&f, &children);
        assert_eq!((r.axis, undated.len()), (SortAxis::Title, 2));
        ordered.order_v = Some(1);
        children.push(&ordered);
        let (r, undated) = resolve_folder_sort_with_undated(&f, &children);
        assert_eq!((r.axis, undated.len()), (SortAxis::Title, 0));
    }

    #[test]
    fn root_with_only_subfolders_falls_to_title() {
        let f = folder("root/index.html", None);
        let sub_a = folder("root/news/index.html", None);
        let sub_b = folder("root/projects/index.html", None);
        let r = resolve_folder_sort(&f, &[&sub_a, &sub_b]);
        assert_eq!(r.axis, SortAxis::Title);
    }

    #[test]
    fn empty_folder_defaults_to_title() {
        let f = folder("empty/index.html", None);
        let r = resolve_folder_sort::<TestDoc>(&f, &[]);
        assert_eq!(r.axis, SortAxis::Title);
    }
}

/// Optional supplementary trait for label-based sorting.
/// Implementations that want Title-axis support implement both
/// SortableDoc and SortableLabel.
pub trait SortableLabel {
    fn label(&self) -> &str;
}

/// The one comparator for ordering two user-visible listing labels by title.
///
/// All three alphabetical orderings of user-visible labels route here: the
/// `SortAxis::Title` arm below, the undated tiebreak in [`cmp_date_axis`]
/// (which folder listings share), and the tiebreak between undated rows in
/// `year_group`. (The `SortAxis::Order` arm below does not — it breaks ties
/// on `clean_stem`, a filename, which is not a label.)
///
/// Case is a tiebreak, not a primary key. Comparing codepoints put `mio`
/// after every capitalised name, which is a
/// machine's order, not a reader's; folding first sorts it between `Karin`
/// and `Sorrel`. The unfolded comparison still runs second, so the order
/// stays total and stable for labels differing only in case.
///
/// Two things a reader of Chinese expects are still missing, and both need
/// something this function does not have. `黃` sorts after `馬` by codepoint,
/// where a Traditional-Chinese site expects 姓氏筆畫 (surname stroke count) —
/// that needs either an `icu_collator` dependency (not in the tree; only
/// `icu_normalizer`/`icu_properties` are, transitively) or an embedded Unihan
/// `kTotalStrokes` table. And bucketing Han ahead of Latin is only right on a
/// site whose resident script is Han, so it needs the site language, which is
/// not a parameter here. Both ship together as their own reviewed change;
/// this function exists so that change lands in one place.
pub fn cmp_labels(a: &str, b: &str) -> std::cmp::Ordering {
    fn folded(s: &str) -> impl Iterator<Item = char> + '_ {
        s.chars().flat_map(char::to_lowercase)
    }
    folded(a).cmp(folded(b)).then_with(|| a.cmp(b))
}

/// What the date axis reads off one listing entry.
pub struct DateSortKey<'a> {
    pub date: Option<&'a str>,
    pub is_folder: bool,
    pub label: &'a str,
    pub url_path: &'a str,
    /// The page's `order:`; it orders entries that share a date.
    pub order: Option<i32>,
}

/// Dated before undated, whatever the direction; two dated go newest first, or
/// oldest first when `ascending`; two undated are equal.
fn cmp_dated_first(a: Option<&str>, b: Option<&str>, ascending: bool) -> std::cmp::Ordering {
    match (a, b) {
        (Some(ad), Some(bd)) => if ascending { ad.cmp(bd) } else { bd.cmp(ad) },
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// `order:` order: lower first, ordered before unordered, two unordered equal.
fn cmp_order(a: Option<i32>, b: Option<i32>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(aw), Some(bw)) => aw.cmp(&bw),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// `order:` order, and among pages of one number dated first, newest first.
fn cmp_order_then_newest(a: &DateSortKey<'_>, b: &DateSortKey<'_>) -> std::cmp::Ordering {
    cmp_order(a.order, b.order).then_with(|| cmp_dated_first(a.date, b.date, false))
}

/// The one date-axis order. A folder's listing and its series chain both
/// sort through here: the chain reads a newest-first folder oldest first, and
/// pages that share a date keep one order either way.
///
/// Entries with one date go by [`cmp_order`]; without an order the url path
/// below settles them.
///
/// Newest first when `ascending` is false (the `Date` axis), oldest first
/// when true (`DateAsc`); dated entries always sort before undated ones,
/// regardless of direction — a chronology oldest-first still doesn't want
/// its undated stragglers leading. Among undated entries folders come first,
/// then titles in [`cmp_labels`] order, the same in both directions. The url
/// path, unique per page, settles anything still tied — otherwise a tie
/// keeps the order pages were read from disk, which changes between builds
/// and platforms.
pub fn cmp_date_axis(a: &DateSortKey<'_>, b: &DateSortKey<'_>, ascending: bool) -> std::cmp::Ordering {
    match (a.date, b.date) {
        (Some(_), Some(_)) => cmp_dated_first(a.date, b.date, ascending).then_with(|| cmp_order(a.order, b.order)),
        (None, None) => b.is_folder.cmp(&a.is_folder).then_with(|| cmp_labels(a.label, b.label)),
        _ => cmp_dated_first(a.date, b.date, ascending),
    }
    .then_with(|| a.url_path.cmp(b.url_path))
}

pub fn sort_by_resolved<'a, D>(
    docs: &[&'a D],
    resolved: &ResolvedSort,
) -> Vec<&'a D>
where
    D: SortableDoc + SortableLabel,
{
    let date_key = |d: &'a D| DateSortKey {
        date: d.date(),
        is_folder: d.is_folder_index(),
        label: d.label(),
        url_path: d.url_path(),
        order: d.order(),
    };
    let axis_cmp = |a: &&'a D, b: &&'a D| -> std::cmp::Ordering {
        resolved.cmp_keys(None, date_key(a), date_key(b), |ak, bk| {
            match resolved.axis {
                SortAxis::Date => cmp_date_axis(ak, bk, false),
                SortAxis::DateAsc => cmp_date_axis(ak, bk, true),
                SortAxis::Order => cmp_order_then_newest(ak, bk)
                    .then_with(|| if ak.order.is_none() { a.clean_stem().cmp(b.clean_stem()) } else { std::cmp::Ordering::Equal }),
                SortAxis::Title => cmp_labels(a.label(), b.label()),
            }
            // Two pages with one order or one title fall back to their url path.
            .then_with(|| a.url_path().cmp(b.url_path()))
        })
    };

    match &resolved.explicit_order {
        Some(order) => {
            let order_lower: Vec<String> = order.iter().map(|s| s.to_lowercase()).collect();
            let order_map: std::collections::HashMap<&str, usize> = order_lower
                .iter()
                .enumerate()
                .map(|(i, s)| (s.as_str(), i))
                .collect();
            let (mut listed, mut unlisted): (Vec<_>, Vec<_>) = docs.iter().copied().partition(|d| {
                order_map.contains_key(d.order_match_name().to_lowercase().as_str())
            });
            listed.sort_by(|a, b| {
                let ai = order_map.get(a.order_match_name().to_lowercase().as_str()).copied().unwrap_or(usize::MAX);
                let bi = order_map.get(b.order_match_name().to_lowercase().as_str()).copied().unwrap_or(usize::MAX);
                ai.cmp(&bi)
            });
            unlisted.sort_by(axis_cmp);
            listed.extend(unlisted);
            listed
        }
        None => {
            let mut sorted: Vec<&'a D> = docs.to_vec();
            sorted.sort_by(axis_cmp);
            sorted
        }
    }
}

#[cfg(test)]
mod sort_dispatch_tests {
    use super::*;
    use super::inference_tests::*;  // reuse TestDoc

    fn doc_with_label(stem: &str, date: Option<&str>, w: Option<i32>, label: &str) -> TestDocWithLabel {
        TestDocWithLabel {
            base: art(stem, date, w),
            label_v: label.into(),
        }
    }

    #[derive(Debug)]
    struct TestDocWithLabel {
        base: TestDoc,
        label_v: String,
    }
    impl SortableDoc for TestDocWithLabel {
        fn url_path(&self) -> &str { self.base.url_path() }
        fn date(&self) -> Option<&str> { self.base.date() }
        fn order(&self) -> Option<i32> { self.base.order() }
        fn declared_sort(&self) -> Option<&SortField> { self.base.declared_sort() }
        fn clean_stem(&self) -> &str { self.base.clean_stem() }
    }
    impl SortableLabel for TestDocWithLabel {
        fn label(&self) -> &str { &self.label_v }
    }

    /// With no `sort:`, numbered pages are pinned; one number lists dated pages
    /// first, newest first, and undated ones by address.
    #[test]
    fn pins_of_one_number_list_the_newer_date_first_in_a_folder_without_a_sort() {
        let old = doc_with_label("2025-post", Some("2025-03-01"), Some(1), "Old");
        let new = doc_with_label("2026-post", Some("2026-03-01"), Some(1), "New");
        let u1 = doc_with_label("0-undated", None, Some(1), "U1");
        let u2 = doc_with_label("1-undated", None, Some(1), "U2");
        let rest = doc_with_label("0-rest", Some("2027-01-01"), None, "Rest");
        let order = |docs: &[&TestDocWithLabel]| -> Vec<String> {
            let r = resolve_listing_sort("", None, docs);
            assert!(r.has_pins());
            sort_by_resolved(docs, &r).iter().map(|d| d.clean_stem().to_string()).collect()
        };
        let expected = vec!["2026-post", "2025-post", "0-undated", "1-undated", "0-rest"];
        assert_eq!(order(&[&old, &new, &u1, &u2, &rest]), expected);
        assert_eq!(order(&[&rest, &u2, &u1, &new, &old]), expected);
    }

    #[test]
    fn date_desc() {
        let a = doc_with_label("a", Some("2025-01-01"), None, "A");
        let b = doc_with_label("b", Some("2025-03-01"), None, "B");
        let c = doc_with_label("c", Some("2025-02-01"), None, "C");
        let r = ResolvedSort::by(SortAxis::Date);
        let sorted = sort_by_resolved(&[&a, &b, &c], &r);
        assert_eq!(sorted[0].clean_stem(), "b");
        assert_eq!(sorted[2].clean_stem(), "a");
    }

    /// `sort: date-asc` — a chronology wanted oldest-first (a site publishing
    /// a sequence of lectures by year, say) rather than the newest-first
    /// default.
    #[test]
    fn date_asc_orders_oldest_first() {
        let a = doc_with_label("a", Some("2025-01-01"), None, "A");
        let b = doc_with_label("b", Some("2025-03-01"), None, "B");
        let c = doc_with_label("c", Some("2025-02-01"), None, "C");
        let r = ResolvedSort::by(SortAxis::DateAsc);
        let sorted = sort_by_resolved(&[&a, &b, &c], &r);
        assert_eq!(sorted[0].clean_stem(), "a");
        assert_eq!(sorted[1].clean_stem(), "c");
        assert_eq!(sorted[2].clean_stem(), "b");
    }

    /// Undated entries still trail every dated one under `date-asc`, same as
    /// `date` — ascending reverses which dated entry leads, not whether an
    /// undated one does.
    #[test]
    fn date_asc_still_keeps_undated_entries_last() {
        let dated = doc_with_label("dated", Some("2025-01-01"), None, "Dated");
        let undated = doc_with_label("undated", None, None, "Undated");
        let r = ResolvedSort::by(SortAxis::DateAsc);
        let sorted = sort_by_resolved(&[&undated, &dated], &r);
        assert_eq!(sorted[0].clean_stem(), "dated");
        assert_eq!(sorted[1].clean_stem(), "undated");
    }

    /// Pages on the same date come out in one order however they arrive:
    /// by url path, the same order the folder's own listing uses. A tie used
    /// to keep the order the pages were read in, so a series whose chapters
    /// share a date read 4, 1, 2, 3 on one build and 4, 3, 2, 1 on another.
    #[test]
    fn date_ties_order_by_url_path_whatever_the_input_order() {
        let c1 = doc_with_label("chapter-1", Some("1804"), None, "Chapter 1");
        let c2 = doc_with_label("chapter-2", Some("1804"), None, "Chapter 2");
        let c3 = doc_with_label("chapter-3", Some("1804"), None, "Chapter 3");
        let c4 = doc_with_label("chapter-4", Some("1804"), None, "Chapter 4");
        let later = doc_with_label("epilogue", Some("1805"), None, "Epilogue");
        let r = ResolvedSort::by(SortAxis::Date);
        let order = |docs: &[&TestDocWithLabel]| -> Vec<String> {
            sort_by_resolved(docs, &r).iter().map(|d| d.clean_stem().to_string()).collect()
        };
        let expected = vec!["epilogue", "chapter-1", "chapter-2", "chapter-3", "chapter-4"];
        assert_eq!(order(&[&c4, &c1, &later, &c2, &c3]), expected);
        assert_eq!(order(&[&c4, &c3, &c2, &later, &c1]), expected);
    }

    /// The same holds for two chapters given the same order, or two pages
    /// with the same title in a title-sorted folder.
    #[test]
    fn equal_weight_lists_dated_pages_newest_first_and_other_ties_by_url_path_whatever_the_input_order() {
        let a = doc_with_label("a", None, Some(1), "Same");
        let b = doc_with_label("b", None, Some(1), "Same");
        for axis in [SortAxis::Order, SortAxis::Title] {
            let r = ResolvedSort::by(axis);
            let order = |docs: &[&TestDocWithLabel]| -> Vec<String> {
                sort_by_resolved(docs, &r).iter().map(|d| d.clean_stem().to_string()).collect()
            };
            assert_eq!(order(&[&b, &a]), vec!["a", "b"], "{axis:?}");
            assert_eq!(order(&[&a, &b]), vec!["a", "b"], "{axis:?}");
        }
    }

    /// Among pages of equal weight a dated page comes before an undated one,
    /// newest first, so a page made from a template can lead; the title axis
    /// keeps title order.
    #[test]
    fn equal_weight_pages_list_the_newer_date_first_whatever_the_input_order() {
        let old = doc_with_label("a-old", Some("2026-01-01"), None, "Same");
        let new = doc_with_label("z-new", Some("2026-12-01"), None, "Same");
        let undated = doc_with_label("m-undated", None, None, "Same");
        let r = ResolvedSort::by(SortAxis::Order);
        let order = |docs: &[&TestDocWithLabel]| -> Vec<String> {
            sort_by_resolved(docs, &r).iter().map(|d| d.clean_stem().to_string()).collect()
        };
        let expected = vec!["z-new", "a-old", "m-undated"];
        assert_eq!(order(&[&old, &new, &undated]), expected);
        assert_eq!(order(&[&undated, &old, &new]), expected);
        assert_eq!(order(&[&new, &undated, &old]), expected);
    }

    /// Guard, not a fix test: equal weight and equal dates fall through to the filename.
    #[test]
    fn equal_weight_and_equal_dates_list_by_filename() {
        let a = doc_with_label("a", Some("2026-05-01"), None, "Same");
        let b = doc_with_label("b", Some("2026-05-01"), None, "Same");
        let r = ResolvedSort::by(SortAxis::Order);
        let order = |docs: &[&TestDocWithLabel]| -> Vec<String> {
            sort_by_resolved(docs, &r).iter().map(|d| d.clean_stem().to_string()).collect()
        };
        assert_eq!(order(&[&b, &a]), vec!["a", "b"]);
        assert_eq!(order(&[&a, &b]), vec!["a", "b"]);
    }

    #[test]
    fn weight_asc_unweighted_last() {
        let a = doc_with_label("a", None, Some(2), "A");
        let b = doc_with_label("b", None, None, "B");
        let c = doc_with_label("c", None, Some(1), "C");
        let r = ResolvedSort::by(SortAxis::Order);
        let sorted = sort_by_resolved(&[&a, &b, &c], &r);
        assert_eq!(sorted[0].clean_stem(), "c");
        assert_eq!(sorted[1].clean_stem(), "a");
        assert_eq!(sorted[2].clean_stem(), "b");
    }

    #[test]
    fn title_alpha() {
        let a = doc_with_label("zebra", None, None, "Zebra");
        let b = doc_with_label("apple", None, None, "Apple");
        let c = doc_with_label("mango", None, None, "Mango");
        let r = ResolvedSort::by(SortAxis::Title);
        let sorted = sort_by_resolved(&[&a, &b, &c], &r);
        assert_eq!(sorted[0].clean_stem(), "apple");
        assert_eq!(sorted[2].clean_stem(), "zebra");
    }

    #[test]
    fn explicit_wikilink_order_normalized_and_beats_date_axis() {
        // Folder declares an explicit order using `[[Wikilinks]]`; every child is
        // dated, so the axis infers Date. The bracketed refs must normalize to
        // stems, match the children, and the explicit order must win over
        // date-descending. Regression guard for the two-part collection-order fix.
        let f = TestDocWithLabel {
            base: folder(
                "blog/index.html",
                Some(SortField::List(vec![
                    "[[gamma]]".into(),
                    "[[alpha]]".into(),
                    "[[beta]]".into(),
                ])),
            ),
            label_v: "Blog".into(),
        };
        let alpha = doc_with_label("alpha", Some("2025-01-01"), None, "Alpha");
        let beta = doc_with_label("beta", Some("2025-03-01"), None, "Beta");
        let gamma = doc_with_label("gamma", Some("2025-02-01"), None, "Gamma");

        let r = resolve_folder_sort(&f, &[&alpha, &beta, &gamma]);
        assert_eq!(r.axis, SortAxis::Date, "all children dated => Date axis inferred");

        let sorted = sort_by_resolved(&[&alpha, &beta, &gamma], &r);
        let order: Vec<&str> = sorted.iter().map(|d| d.clean_stem()).collect();
        assert_eq!(
            order,
            vec!["gamma", "alpha", "beta"],
            "explicit [[wikilink]] order must beat date-desc (beta, gamma, alpha) after stem normalization"
        );
    }

    #[test]
    fn explicit_list_with_tail() {
        let a = doc_with_label("a", Some("2025-03-01"), None, "A");
        let b = doc_with_label("b", Some("2025-02-01"), None, "B");
        let intro = doc_with_label("intro", Some("2025-01-01"), None, "Intro");
        let r = ResolvedSort::with_list(SortAxis::Date, vec!["intro".into()]);
        let sorted = sort_by_resolved(&[&a, &b, &intro], &r);
        assert_eq!(sorted[0].clean_stem(), "intro");  // listed first
        assert_eq!(sorted[1].clean_stem(), "a");      // newest in tail
        assert_eq!(sorted[2].clean_stem(), "b");
    }

    /// A doc that can stand in for either a leaf (`order_match_name` equal to
    /// `clean_stem`, the default) or a folder whose home file is the generic
    /// `index.md` (`clean_stem` is "index", `order_match_name` is the
    /// folder's real name) — the same split `ParsedDocument`'s own override
    /// makes in moss-build, reproduced minimally here so `sort_by_resolved`'s
    /// explicit-order match is proven to read `order_match_name`, not
    /// `clean_stem`, at the trait level.
    struct NamedDoc {
        base: TestDocWithLabel,
        order_name: &'static str,
    }
    impl SortableDoc for NamedDoc {
        fn url_path(&self) -> &str { self.base.url_path() }
        fn date(&self) -> Option<&str> { self.base.date() }
        fn order(&self) -> Option<i32> { self.base.order() }
        fn declared_sort(&self) -> Option<&SortField> { self.base.declared_sort() }
        fn clean_stem(&self) -> &str { self.base.clean_stem() }
        fn order_match_name(&self) -> &str { self.order_name }
    }
    impl SortableLabel for NamedDoc {
        fn label(&self) -> &str { self.base.label() }
    }

    #[test]
    fn explicit_order_matches_by_order_match_name_not_clean_stem() {
        let intro = NamedDoc { base: doc_with_label("intro", None, None, "Intro"), order_name: "intro" };
        // Stands in for a subfolder named "appendix" whose home file is the
        // generic `index.md`: clean_stem is "index", but order_match_name —
        // what `ParsedDocument` derives from the URL, and what the author
        // wrote in `sort:` — is "appendix".
        let appendix = NamedDoc { base: doc_with_label("index", None, None, "Appendix"), order_name: "appendix" };
        let r = ResolvedSort::with_list(SortAxis::Title, vec!["appendix".into(), "intro".into()]);

        let sorted = sort_by_resolved(&[&appendix, &intro], &r);
        assert_eq!(
            sorted.iter().map(|d| d.order_match_name()).collect::<Vec<_>>(),
            vec!["appendix", "intro"],
            "appendix must keep its declared first position, matched by order_match_name"
        );
    }
}

#[cfg(test)]
mod cmp_labels_tests {
    use super::cmp_labels;
    use std::cmp::Ordering;

    /// Codepoint order exiled the one lowercase
    /// name past every capitalised one.
    #[test]
    fn a_lowercase_name_sorts_among_its_peers() {
        let mut names = vec!["Sorrel", "mio", "Karin"];
        names.sort_by(|a, b| cmp_labels(a, b));
        assert_eq!(names, vec!["Karin", "mio", "Sorrel"]);
    }

    /// Case is a tiebreak, not a primary key — so the order stays total and
    /// two labels differing only in case never compare Equal.
    #[test]
    fn case_only_differences_stay_ordered_and_never_equal() {
        assert_eq!(cmp_labels("Ada", "ada"), Ordering::Less);
        assert_eq!(cmp_labels("ada", "Ada"), Ordering::Greater);
        assert_eq!(cmp_labels("Ada", "Ada"), Ordering::Equal);
    }

    /// Han is still codepoint-ordered. Pinned so the pending 姓氏筆畫 change
    /// has to come here and say so, rather than landing beside a test that
    /// never noticed. The two surnames disagree: 于 is 3 strokes and 丘 is 5,
    /// so 姓氏筆畫 puts 于 first, and U+4E18 < U+4E8E puts 丘 first.
    #[test]
    fn han_is_not_yet_collated_by_stroke_count() {
        assert_eq!(cmp_labels("丘", "于"), Ordering::Less);
    }
}

#[cfg(test)]
mod direct_children_tests {
    use super::*;
    use std::cell::Cell;

    /// A doc that counts how often its address is asked for.
    struct Counted<'a> { url: String, date: Option<&'static str>, asked: &'a Cell<usize> }
    impl SortableDoc for Counted<'_> {
        fn url_path(&self) -> &str { self.asked.set(self.asked.get() + 1); &self.url }
        fn date(&self) -> Option<&str> { self.date }
        fn order(&self) -> Option<i32> { None }
        fn declared_sort(&self) -> Option<&SortField> { None }
        fn clean_stem(&self) -> &str { &self.url }
    }

    #[test]
    fn finding_every_folders_children_grows_with_the_site_not_its_square() {
        let asked = Cell::new(0);
        let docs: Vec<_> = (0..500).map(|i| Counted { url: format!("notes/page-{i}/index.html"), date: None, asked: &asked }).collect();
        assert_eq!(direct_children_sorts(&docs).len(), docs.len());
        assert!(asked.get() <= docs.len() * 10, "{} looks at {} pages", asked.get(), docs.len());
    }

    /// Only undated children are reported beside dated ones, so one dated child
    /// per folder makes the rest of its children visible.
    #[test]
    fn a_folders_children_are_the_pages_and_homes_one_level_below() {
        let asked = Cell::new(0);
        let doc = |url: &str, date| Counted { url: url.into(), date, asked: &asked };
        let docs = [
            doc("index.html", None), doc("a/index.html", None), doc("top.html", Some("2025-01-01")),
            doc("a/dated.html", Some("2025-01-01")), doc("a/flat.html", None), doc("a/sub/index.html", None),
            doc("a/sub/deep.html", None), doc("ab/index.html", None), doc("文/index.html", None), doc("文/頁/index.html", None),
        ];
        let undated = |home: &str| -> Vec<&str> {
            let (_, _, undated) = direct_children_sorts(&docs).into_iter().find(|(i, ..)| docs[*i].url_path() == home).unwrap();
            undated.into_iter().map(|d| d.url.as_str()).collect()
        };
        assert_eq!(undated("index.html"), ["a/index.html", "ab/index.html", "文/index.html"]);
        assert_eq!(undated("a/index.html"), ["a/flat.html", "a/sub/index.html"]);
        assert_eq!(undated("a/sub/index.html"), [""; 0]);
    }
}
