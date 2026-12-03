//! A folder that holds its own `index.html` is a row in its parent folder's
//! listing: a page-less entry linking to the folder, drawn from that page's
//! head and from the `index.md` beside it, which is the row's settings
//! (`moss_core::source_edit::policy::page_settings_dirs`). A folder another
//! page shows in an iframe is part of that page and gets no row, and neither
//! does a folder inside another such folder: it is part of that document.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::build::feeds::sitemap::{read_head_at, HeadFacts};
use crate::build::types::ParsedDocument;
use crate::types::content::FileInfo;

/// Rows whose page asks search engines not to index it. They stay out of
/// every listing unless a hidden folder holds them; [`hide_noindex`] decides
/// that once hidden folders are known.
pub(crate) struct NoindexRows(Vec<String>);

/// Add a row for each folder holding its own `index.html`, turning an
/// `index.md` beside it into that row. Runs before slug dedup and hidden
/// folders, so the rows go through every later pass like authored ones.
pub(crate) fn add(
    documents: &mut Vec<ParsedDocument>,
    source: &Path,
    html_files: &[FileInfo],
    passthrough_config: &[String],
    dir_overrides: &HashMap<String, String>,
    input_evidence: &crate::build::cloud_ledger::InputEvidence,
    language_of: impl Fn(&str) -> crate::i18n::Language,
) -> NoindexRows {
    let paths: Vec<&str> = html_files.iter().map(|f| f.path.as_str()).collect();
    let mut dirs: Vec<String> = moss_core::source_edit::policy::page_settings_dirs(passthrough_config, &paths)
        .into_iter()
        .filter(|d| !d.is_empty() && !moss_core::home::is_known_language_code(d))
        .collect();
    dirs.sort();
    let mut settings: HashMap<String, usize> = HashMap::new();
    for (i, doc) in documents.iter_mut().enumerate() {
        let Some(dir) = settings_dir(doc).filter(|d| dirs.contains(d)) else { continue };
        crate::build::render::build_shared::withhold_body(doc, &served_index(&dir, dir_overrides));
        doc.slot_only = true;
        doc.outgoing_links.clear();
        doc.raw_frontmatter.insert("partial".into(), serde_json::Value::Bool(true));
        settings.insert(dir, i);
    }
    let shown_in_iframes = shown_in_iframes(documents, html_files, dir_overrides);
    let all: HashSet<String> = dirs.iter().cloned().collect();
    let is_nested = |d: &str| d.match_indices('/').any(|(i, _)| d.get(..i).is_some_and(|above| all.contains(above)));
    let hand_rows = hand_written_rows(documents);
    let mut noindex = Vec::new();
    for dir in &dirs {
        let url_path = served_index(dir, dir_overrides);
        let folder_url = folder_of_index(&url_path).to_string();
        let page = source.join(dir).join("index.html");
        let is_row = !is_nested(dir) && !shown_in_iframes.contains(&folder_url);
        // A row with no head yet would show the folder's name, so it waits for
        // the page, and a publish waits with it.
        let in_cloud = is_row && crate::build::icloud::is_evicted_and_requested(&page);
        if in_cloud {
            input_evidence.require(&page, crate::build::cloud_ledger::InputRole::PageMetadata);
        }
        if !is_row || in_cloud {
            if let Some(&i) = settings.get(dir) {
                documents[i].listed = Some(false);
            }
            continue;
        }
        for (source, _) in hand_rows.iter().filter(|(_, target)| *target == folder_url) {
            crate::build::cli_output::log_warn_problem!("{source} lists /{folder_url}, which its folder's own page now lists: delete {source}");
        }
        let head = read_head_at(&page);
        let row = match settings.get(dir) {
            Some(&i) => &mut documents[i],
            None => {
                documents.push(ParsedDocument { slot_only: true, ..Default::default() });
                documents.last_mut().expect("just pushed")
            }
        };
        // Its own folder holds no page to take a language from, so a row reads
        // in the language of the folder that lists it.
        if !row.raw_frontmatter.contains_key("lang") {
            row.lang = language_of(&crate::build::scan::page_map::folder_of(dir));
            row.lang_tag = Some(crate::i18n::lang_tag_in_tree(&format!("{dir}/index.md"), row.lang));
        }
        fill_row(row, dir, &url_path, &folder_url, &head);
        if head.noindex {
            noindex.push(url_path);
        }
    }
    NoindexRows(noindex)
}

/// The folder whose own `index.html` this document is the settings of, if the
/// folder has one.
fn settings_dir(doc: &ParsedDocument) -> Option<String> {
    let path = doc.source_path_slashed()?;
    moss_core::source_edit::policy::is_folder_settings(&path).then(|| path.rsplit_once('/').map(|(dir, _)| dir.to_string()))?
}

/// Where a source folder's `index.html` is served.
fn served_index(dir: &str, dir_overrides: &HashMap<String, String>) -> String {
    crate::build::scan::page_map::resolve_path_with_overrides(&format!("{dir}/index.html"), dir_overrides)
}

/// The folder part, with its `/`, of a path that may name its index file.
fn folder_of_index(path: &str) -> &str {
    path.strip_suffix("index.html").filter(|dir| dir.is_empty() || dir.ends_with('/')).unwrap_or(path)
}

/// A noindex page counts as `search_engines: false` unless a hidden folder
/// holds it: there the tag is what the folder implies, since a hand-written
/// page cannot take the one moss injects, and its folder's own listings show it.
/// The settings beside the page win over its head.
pub(crate) fn hide_noindex(documents: &mut [ParsedDocument], rows: &NoindexRows) {
    for doc in documents.iter_mut().filter(|d| d.slot_only && rows.0.contains(&d.url_path)) {
        if doc.hidden_home.is_none() && doc.search_engines.is_none() {
            doc.search_engines = Some(false);
            doc.listed = Some(false);
        }
    }
}

/// Authored page-less rows (source path, linked folder in url space), which
/// would list a folder twice once the folder lists itself.
fn hand_written_rows(documents: &[ParsedDocument]) -> Vec<(String, String)> {
    let rows = documents.iter().filter(|d| d.is_partial() && d.listed == Some(true));
    rows.filter_map(|d| {
        let url = d.raw_frontmatter.get("external_url")?.as_str()?;
        let target = match url.strip_prefix('/') {
            Some(rooted) => rooted.to_string(),
            None if url.contains("://") => return None,
            None => moss_core::resolve::output_url::resolve_to_root_relative(url, &d.url_path),
        };
        let target = folder_of_index(&target).trim_end_matches('/');
        Some((d.source_path.clone()?, format!("{target}/")))
    })
    .collect()
}

fn fill_row(row: &mut ParsedDocument, dir: &str, url_path: &str, folder_url: &str, head: &HeadFacts) {
    let authored = |key: &str| row.raw_frontmatter.contains_key(key);
    let leaf = dir.rsplit('/').next().unwrap_or(dir);
    if !authored("title") {
        row.title = head.title.clone().unwrap_or_else(|| leaf.to_string());
        row.label = row.title.clone();
    }
    if !authored("description") {
        row.description = head.description.clone();
    }
    if !authored("cover") {
        row.cover = cover(head).map(|rel| moss_core::resolve::output_url::resolve_to_root_relative(&rel, url_path));
    }
    if !authored("date") {
        row.date = moss_core::date::parse_filename_stamp(leaf).map(|s| s.page_date());
    }
    row.listed = row.listed.or(Some(true));
    row.raw_frontmatter.insert("partial".into(), serde_json::Value::Bool(true));
    row.raw_frontmatter.entry("external_url".into()).or_insert_with(|| serde_json::Value::String(format!("/{folder_url}")));
    row.url_path = url_path.to_string();
    row.permalink = format!("/{url_path}"); // allow:served-path-url-construct (a row's own address is its folder's, never written)
}

/// The page's picture as a path from its folder. A link preview needs an
/// absolute `og:image`, so one under the page's own `og:url` is read as that
/// path; a page moved since keeps its picture.
fn cover(head: &HeadFacts) -> Option<String> {
    let image = head.og_image.as_deref()?;
    let own = head.og_url.as_deref().filter(|url| url.contains("://"));
    if let Some(rest) = own.and_then(|url| image.strip_prefix(url.trim_end_matches('/'))?.strip_prefix('/')) {
        return Some(rest.to_string());
    }
    let relative = !image.contains("://") && !image.starts_with('/') && !image.starts_with("data:");
    relative.then(|| image.to_string())
}

/// The folders (url space, `a/b/`) some page shows in an iframe: a
/// `![[folder/]]` embed, or an `<iframe src>` in the page's own HTML.
fn shown_in_iframes(
    documents: &[ParsedDocument],
    html_files: &[FileInfo],
    dir_overrides: &HashMap<String, String>,
) -> HashSet<String> {
    let folders = crate::build::folder_index::BuildFolderIndex { docs: documents, html_files, dir_overrides };
    let folder = |path: &str| folder_of_index(&served_index(folder_of_index(path).trim_end_matches('/'), dir_overrides)).to_string();
    let mut shown = HashSet::new();
    for doc in documents {
        for link in doc.outgoing_links.iter().filter(|l| l.link_type == moss_core::resolve::LinkType::Embed) {
            shown.insert(folder(link.target_path.trim_start_matches('/')));
        }
        let from = doc.source_path.as_deref().unwrap_or(&doc.url_path);
        for html in std::iter::once(&doc.html_content).chain(&doc.hero_html) {
            shown.extend(super::embedded_folders(html, from, &folders).iter().map(|f| folder(f)));
            for src in iframe_srcs(html) {
                let resolved = moss_core::resolve::output_url::resolve_to_root_relative(&src, &doc.url_path);
                shown.insert(folder(&resolved));
            }
        }
    }
    shown
}

fn iframe_srcs(html: &str) -> Vec<String> {
    use crate::build::markdown::html_post::html_reader;
    use lol_html::{element, Settings};
    if !html.contains("<iframe") {
        return Vec::new();
    }
    let srcs = std::cell::RefCell::new(Vec::new());
    let complete = {
        let mut rewriter = html_reader(Settings {
            element_content_handlers: vec![element!("iframe[src]", |el| {
                if let Some(src) = el.get_attribute("src") {
                    srcs.borrow_mut().push(moss_core::resolve::fuzzy_path::decode_html_reference_path(&src));
                }
                Ok(())
            })],
            ..Settings::default()
        });
        rewriter.write(html.as_bytes()).is_ok() && rewriter.end().is_ok()
    };
    if complete { srcs.into_inner() } else { Vec::new() }
}

#[cfg(test)]
#[path = "folder_rows_tests.rs"]
mod tests;
