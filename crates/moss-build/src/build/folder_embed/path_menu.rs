//! `/_moss/folders.json`: the rows a word in the path opens, for every folder
//! that can be one. One file for the site, so a page added or moved rewrites
//! it and not the pages that read it.

use std::collections::{BTreeMap, HashSet};

use moss_core::page::site_page::SitePage;
use moss_core::sort::SortableDoc;

use super::members::host_listing;
use crate::build::served_path::script_address;
use crate::build::types::ParsedDocument;
use crate::types::content::ProjectStructure;

/// An address and a name.
type Row<'a> = (String, &'a str);

/// A folder's address to its rows: the folder's own page, then the pages its
/// listing shows, in its order. A folder among the rows has a key of its own,
/// so no listing is in the file twice.
fn folder_rows<'a>(
    documents: &'a [ParsedDocument],
    project: &ProjectStructure,
    now: chrono::NaiveDateTime,
) -> BTreeMap<String, Vec<Row<'a>>> {
    // A folder is a word only in the path of a page beneath it.
    let above_a_page: HashSet<&str> = documents.iter()
        .flat_map(|d| {
            let own = d.url_path.strip_suffix("/index.html").unwrap_or(&d.url_path);
            own.match_indices('/').filter_map(|(at, _)| own.get(..at))
        })
        .collect();
    documents.iter()
        .filter(|d| d.is_indexable() && d.is_folder_index() && !d.translates_home())
        .filter(|d| d.url_path.strip_suffix("/index.html").is_some_and(|dir| above_a_page.contains(dir)))
        .filter_map(|folder| {
            let listed = host_listing(folder, documents, project, now)?.limited;
            let rows: Vec<Row<'_>> = listed.into_iter().filter_map(row).collect();
            let own = (script_address(&folder.url_path), folder.label.as_str());
            (!rows.is_empty()).then(|| (own.0.clone(), std::iter::once(own).chain(rows).collect()))
        })
        .collect()
}

/// The page's row, or `None` for one this site-wide file must not name and for
/// a page-less entry that leads nowhere.
fn row(doc: &ParsedDocument) -> Option<Row<'_>> {
    let href = if doc.is_pageless_entry() {
        let external = doc.raw_frontmatter.get("external_url").and_then(|v| v.as_str()).filter(|_| !doc.hidden_from_search_engines());
        moss_core::page::card::outlet_href(external, true)?
    } else {
        doc.is_indexable().then(|| script_address(&doc.url_path))?
    };
    Some((href, doc.label.as_str()))
}

/// The file's text.
pub(crate) fn folder_index(documents: &[ParsedDocument], project: &ProjectStructure, now: chrono::NaiveDateTime) -> String {
    serde_json::to_string(&folder_rows(documents, project, now)).unwrap_or_else(|_| "{}".to_string())
}
