//! Populate [`ParsedDocument::direct_children_sort`] for every folder index.
//!
//! Runs once during the scan pass, after frontmatter is loaded and the
//! cascade has propagated inherited `sort:` values to folder indices.
//! For each folder index (root or nested), the direct-children scope is
//! enumerated and [`moss_core::sort::resolve_folder_sort`] is invoked.
//! The result is stored on the folder's `direct_children_sort` field so that
//! downstream renderers (listing, series-nav, editor inferred-axis hint)
//! can read a single source of truth.
//!
//! Subfolders are excluded from inference signals by `resolve_folder_sort`
//! itself (see `crates/moss-core/src/sort.rs`) — we still pass them in
//! the children scope so `explicit_order` lists referencing subfolder
//! stems remain valid, but they don't affect axis inference.

use crate::build::types::ParsedDocument;

/// Populate `direct_children_sort` on every folder-index `ParsedDocument` in `docs`.
///
/// A folder index is any document whose `url_path` is `"index.html"` (root)
/// or ends with `"/index.html"` (nested). Direct children are documents whose
/// path lies one level below the folder's prefix (subfolder `index.html`s
/// count as one direct child each — their own subtree is excluded).
///
/// Must run after `apply_cascade` so that cascaded `sort:` values are visible
/// to the inference (see `resolve_folder_sort` reading `folder.declared_sort()`).
pub(crate) fn populate_direct_children_sorts(docs: &mut [ParsedDocument]) {
    let sorts: Vec<(usize, moss_core::sort::ResolvedSort, Vec<String>)> = moss_core::sort::direct_children_sorts(docs)
        .into_iter()
        .map(|(fi, resolved, undated)| {
            (fi, resolved, undated.iter().map(|d| d.source_path.clone().unwrap_or_else(|| d.url_path.clone())).collect())
        })
        .collect();
    for (fi, resolved, undated) in sorts {
        let prefix = docs[fi].url_path.trim_end_matches("index.html");
        // The site's home page is not a dated stream, and `children: false` lists nothing.
        if !undated.is_empty() && !prefix.is_empty() && docs[fi].children != Some(false) {
            crate::build::cli_output::log_warn_problem!(
                "folder `{}` lists by title, not date, because only some of its pages have a `date:`; add one to {} or set `sort: title` on the folder's home page to keep this order",
                prefix.trim_end_matches('/'),
                undated.join(", ")
            );
        }
        docs[fi].direct_children_sort = Some(resolved);
    }
}

/// The order a kind's `sort` gives the folder at `folder`, when it is a kind's root.
pub(crate) fn kind_root_order(term_index: &crate::build::terms::TermIndex, folder: &str) -> Option<moss_core::sort::ResolvedSort> {
    term_index.kind_for(folder).and_then(|(kind, edition)| kind.root_order(edition))
}

/// A page that takes a kind root's address (`url: topics`) is that root: it
/// lists in the kind's order unless it names its own.
pub(crate) fn order_pages_on_kind_roots(documents: &mut [ParsedDocument], term_index: &crate::build::terms::TermIndex) {
    // The page's own `sort:`, not one cascaded onto it from a folder above.
    let declares_sort = |d: &ParsedDocument| d.raw_frontmatter.get("sort").is_some_and(|v| serde_json::from_value::<moss_core::sort::SortField>(v.clone()).is_ok());
    for doc in documents.iter_mut().filter(|d| !declares_sort(d) && d.direct_children_sort.as_ref().map_or(true, |s| s.explicit_order.is_none())) {
        if let Some(order) = doc.url_path.strip_suffix("/index.html").and_then(|folder| kind_root_order(term_index, folder)) {
            doc.direct_children_sort = Some(order);
        }
    }
}

/// A folder whose pages moss before 0.15.30 linked to the previous and next
/// page from its order alone, and that sets no `series:` to keep them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct UnlinkedFolder {
    /// The folder as the author named it.
    pub folder: String,
    /// The home page's file, which `moss migrate` gives `series: true`.
    pub home: String,
    /// The folder above whose previous and next links run through this one's
    /// home, which `series: false` there takes it out of.
    pub step_in: Option<String>,
}

/// The folders that lost their previous and next links in 0.15.30, read after
/// the cascade and [`populate_direct_children_sorts`], so a `sort:` or
/// `series:` set from above counts. The site's home, each language tree's home
/// and a folder with no home page never drew them.
pub(crate) fn unlinked_folders(docs: &[ParsedDocument]) -> Vec<UnlinkedFolder> {
    docs.iter()
        .filter_map(|d| {
            let prefix = d.url_path.strip_suffix("index.html")?;
            let folder = prefix.trim_end_matches('/');
            let linked = d.direct_children_sort.as_ref().is_some_and(linked_by_order);
            if folder.is_empty() || folder == d.edition || d.series.is_some() || !linked || moss_core::page::series::chain(docs, d).len() < 2 {
                return None;
            }
            Some(UnlinkedFolder {
                folder: folder_name(d).to_string(),
                home: d.source_path.clone()?,
                step_in: moss_core::page::series::series_parent(d, docs).map(|parent| folder_name(parent).to_string()),
            })
        })
        .collect()
}

/// A folder home's folder as the author named it, or its address when the
/// home's file sits outside any folder.
fn folder_name(home: &ParsedDocument) -> &str {
    home.source_path.as_deref().and_then(|file| file.rsplit_once('/')).map_or_else(|| home.url_path.trim_end_matches("/index.html"), |(dir, _)| dir)
}

/// The note every build gives while a folder in hand order has no `series:`.
/// moss before 0.15.30 linked those pages from the order alone, and no record
/// says which folders were written then, so a new one is named too, until its
/// home page answers. Due to go in the first major release at least 12 months
/// after the release that ships it.
pub(crate) fn unlinked_note(unlinked: &[UnlinkedFolder]) -> Option<String> {
    if unlinked.is_empty() {
        return None;
    }
    let folders = unlinked.iter().map(|f| format!("`{}`", f.folder)).collect::<Vec<_>>().join(", ");
    let home = if unlinked.len() == 1 { "the folder's home page" } else { "each folder's home page" };
    Some(format!("Pages in {folders} don't link to the previous and next page: on {home}, `series: true` shows the links and `series: false` goes without them"))
}

/// The note for pages still written in an older spelling of `order` that
/// moss reads under the new one: `weight:`, `sort: weight`, an `order:` list.
pub(crate) fn older_order_note(documents: &[ParsedDocument]) -> Option<String> {
    let older = |key: &str, value: &serde_json::Value| {
        moss_core::contract::retired::find(moss_core::contract::retired::RetiredKind::FrontMatter, key)
            .is_some_and(|r| matches!(r.migrate, moss_core::contract::retired::Migrate::Rename("order")))
            || serde_yaml::to_value(value).ok().is_some_and(|v| moss_core::contract::retired::value_row(key, &v).is_some())
    };
    let n = documents.iter().filter(|d| d.raw_frontmatter.iter().any(|(k, v)| older(k, v))).count();
    let pages = if n == 1 { "1 page uses".to_string() } else { format!("{n} pages use") };
    (n > 0).then(|| format!("{pages} an older spelling of `order` (`weight:`, `sort: weight` or an `order:` list): `moss migrate --apply` rewrites it"))
}

/// Whether moss before 0.15.30 drew previous and next links in a folder with
/// this order and no `series:`: a hand order or a typed `sort:` list.
pub(crate) fn linked_by_order(resolved: &moss_core::sort::ResolvedSort) -> bool {
    resolved.axis == moss_core::sort::SortAxis::Order || resolved.explicit_order.is_some() || resolved.has_pins()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moss_core::sort::{SortAxis, SortField};

    #[test]
    fn scan_populates_direct_children_sort_on_folders() {
        let mut docs = vec![
            ParsedDocument {
                url_path: "blog/index.html".into(),
                clean_stem: "index".into(),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "blog/post-1.html".into(),
                clean_stem: "post-1".into(),
                date: Some("2025-01-01".into()),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "blog/post-2.html".into(),
                clean_stem: "post-2".into(),
                date: Some("2025-02-01".into()),
                ..Default::default()
            },
        ];

        populate_direct_children_sorts(&mut docs);

        let folder = docs.iter().find(|d| d.url_path == "blog/index.html").unwrap();
        let r = folder.direct_children_sort.as_ref().expect("direct_children_sort should be set");
        assert_eq!(r.axis, SortAxis::Date);
    }

    #[test]
    fn scan_populates_direct_children_sort_for_root_index() {
        let mut docs = vec![
            ParsedDocument {
                url_path: "index.html".into(),
                clean_stem: "index".into(),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "welcome.html".into(),
                clean_stem: "welcome".into(),
                ..Default::default()
            },
        ];
        populate_direct_children_sorts(&mut docs);
        let root = docs.iter().find(|d| d.url_path == "index.html").unwrap();
        assert!(
            root.direct_children_sort.is_some(),
            "root index should also get direct_children_sort populated"
        );
    }

    #[test]
    fn declared_axis_overrides_inference() {
        let mut docs = vec![
            ParsedDocument {
                url_path: "guide/index.html".into(),
                clean_stem: "index".into(),
                sort: Some(SortField::Axis(SortAxis::Title)),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "guide/page-1.html".into(),
                clean_stem: "page-1".into(),
                date: Some("2025-01-01".into()),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "guide/page-2.html".into(),
                clean_stem: "page-2".into(),
                date: Some("2025-02-01".into()),
                ..Default::default()
            },
        ];
        populate_direct_children_sorts(&mut docs);
        let folder = docs.iter().find(|d| d.url_path == "guide/index.html").unwrap();
        let r = folder.direct_children_sort.as_ref().unwrap();
        // Declared `sort: title` wins over the date signal from children.
        assert_eq!(r.axis, SortAxis::Title);
    }

    #[test]
    fn an_order_on_every_child_presents_as_a_sequence() {
        let mut docs = vec![
            ParsedDocument {
                url_path: "course/index.html".into(),
                clean_stem: "index".into(),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "course/lesson-1.html".into(),
                clean_stem: "lesson-1".into(),
                order: Some(1),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "course/lesson-2.html".into(),
                clean_stem: "lesson-2".into(),
                order: Some(2),
                ..Default::default()
            },
        ];
        populate_direct_children_sorts(&mut docs);
        let folder = docs
            .iter()
            .find(|d| d.url_path == "course/index.html")
            .unwrap();
        let r = folder.direct_children_sort.as_ref().unwrap();
        assert_eq!(r.presentation_axis(), SortAxis::Order);
    }

    #[test]
    fn grandchildren_are_excluded_from_direct_children_scope() {
        // blog/ has one direct child (subfolder index) — its grandchild
        // blog/post/page.html must NOT be counted as a direct child of blog/.
        let mut docs = vec![
            ParsedDocument {
                url_path: "blog/index.html".into(),
                clean_stem: "index".into(),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "blog/post/index.html".into(),
                clean_stem: "post".into(),
                ..Default::default()
            },
            // Grandchild — should not contribute to blog/'s inference.
            ParsedDocument {
                url_path: "blog/post/page.html".into(),
                clean_stem: "page".into(),
                date: Some("2025-01-01".into()),
                ..Default::default()
            },
        ];
        populate_direct_children_sorts(&mut docs);
        let blog = docs.iter().find(|d| d.url_path == "blog/index.html").unwrap();
        let r = blog.direct_children_sort.as_ref().unwrap();
        // Only direct child is a subfolder index (which resolve_folder_sort
        // filters out of inference signals). No dated articles -> Title.
        assert_eq!(r.axis, SortAxis::Title);
    }

    #[test]
    fn nested_folder_also_gets_direct_children_sort() {
        let mut docs = vec![
            ParsedDocument {
                url_path: "blog/index.html".into(),
                clean_stem: "index".into(),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "blog/post/index.html".into(),
                clean_stem: "post".into(),
                ..Default::default()
            },
            ParsedDocument {
                url_path: "blog/post/page.html".into(),
                clean_stem: "page".into(),
                date: Some("2025-01-01".into()),
                ..Default::default()
            },
        ];
        populate_direct_children_sorts(&mut docs);
        let nested = docs
            .iter()
            .find(|d| d.url_path == "blog/post/index.html")
            .unwrap();
        assert!(
            nested.direct_children_sort.is_some(),
            "nested folder index should also be populated"
        );
    }

    fn ordered_folder(prefix: &str, edition: &str, series: Option<moss_core::frontmatter_typed::SeriesField>) -> Vec<ParsedDocument> {
        let page = |stem: &str, order| ParsedDocument {
            url_path: format!("{prefix}{stem}.html"),
            clean_stem: stem.into(),
            order: Some(order),
            edition: edition.into(),
            ..Default::default()
        };
        let home = ParsedDocument {
            url_path: format!("{prefix}index.html"),
            clean_stem: "index".into(),
            kind: moss_core::PageKind::Folder,
            source_path: Some(format!("{prefix}index.md")),
            edition: edition.into(),
            series,
            ..Default::default()
        };
        vec![home, page("a", 1), page("b", 2)]
    }

    fn unlinked(docs: Vec<ParsedDocument>) -> Vec<String> {
        let mut docs = docs;
        populate_direct_children_sorts(&mut docs);
        unlinked_folders(&docs).into_iter().map(|f| f.folder).collect()
    }

    #[test]
    fn a_weighted_folder_without_series_is_unlinked_and_a_site_or_language_home_or_series_folder_is_not() {
        assert_eq!(unlinked(ordered_folder("Journal/", "", None)), ["Journal"]);
        assert!(unlinked(ordered_folder("", "", None)).is_empty());
        assert!(unlinked(ordered_folder("zh-hans/", "zh-hans", None)).is_empty());
        let off = Some(moss_core::frontmatter_typed::SeriesField::Flag(false));
        assert!(unlinked(ordered_folder("Journal/", "", off)).is_empty());
    }

    #[test]
    fn a_weighted_folder_of_article_subfolders_is_unlinked_and_of_plain_subfolders_is_not() {
        let folders = |layout: &str| {
            let sub = |stem: &str, order| ParsedDocument {
                url_path: format!("Annals/{stem}/index.html"),
                clean_stem: "index".into(),
                kind: moss_core::PageKind::Folder,
                layout: Some(layout.into()),
                order: Some(order),
                ..Default::default()
            };
            let mut docs = ordered_folder("Annals/", "", None);
            docs.truncate(1);
            docs[0].sort = Some(SortField::Axis(SortAxis::Order));
            docs.extend([sub("writing", 1), sub("film", 2)]);
            docs
        };
        assert_eq!(unlinked(folders("article")), ["Annals"]);
        assert!(unlinked(folders("page")).is_empty());
    }

    #[test]
    fn the_note_names_each_folder_and_both_answers() {
        let folder = |name: &str| UnlinkedFolder { folder: name.into(), home: format!("{name}/{name}.md"), step_in: None };
        assert_eq!(unlinked_note(&[]), None);
        assert_eq!(
            unlinked_note(&[folder("Walks")]).unwrap(),
            "Pages in `Walks` don't link to the previous and next page: on the folder's home page, `series: true` shows the links and `series: false` goes without them"
        );
        let two = unlinked_note(&[folder("Walks"), folder("Talks")]).unwrap();
        assert!(two.starts_with("Pages in `Walks`, `Talks` don't link") && two.contains("on each folder's home page"), "{two}");
    }
}
