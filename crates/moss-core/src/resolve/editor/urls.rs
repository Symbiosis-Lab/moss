//! `ArticleMapIndex` — a `UrlIndex` implementation over the inverted URL map.
//!
//! Built once per loaded map. Lookups are O(1) hash operations.

use std::collections::HashMap;
use crate::resolve::link_class::UrlIndex;

/// A `UrlIndex` over a loaded [`UrlMap`]. Built once per loaded map.
pub struct ArticleMapIndex {
    exact: std::collections::HashSet<String>,       // canonical URL keys (no leading slash)
    normalized: HashMap<String, Option<String>>,    // norm_key -> Some(/canonical/)|None(ambiguous)
    pub(super) by_source: HashMap<String, String>,
    by_stem: HashMap<String, Option<String>>,       // lowercased filename stem -> Some(/url/)|None
    moved: HashMap<String, String>,                 // norm_key of a gone URL -> /canonical/ it lives at
    // Folder-index pages, keyed by their normalized SOURCE directory (not a
    // stem — a full path, so a bare leaf never matches a nested folder) ->
    // canonical /url/. A separate tier from `by_stem`, consulted only after
    // it misses, so a same-name page (which IS in `by_stem`) always wins and
    // `by_stem`'s own ambiguity-collapsing construction is never touched by
    // this. See [`UrlMap::folder_indexes`].
    folder_indexes: HashMap<String, String>,
    // Folder key (`"annals/"`, `""` for the root) -> its index page's source.
    index_sources: HashMap<String, String>,
    // The index's source directory -> its source, plus a lowercased twin.
    sources_by_dir: HashMap<String, String>,
    sources_by_dir_ci: HashMap<String, String>,
}

fn norm(u: &str) -> String { u.trim_matches('/').to_lowercase() }
fn stem(source_path: &str) -> String {
    let file = source_path.rsplit('/').next().unwrap_or(source_path);
    file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file).to_lowercase()
}

impl ArticleMapIndex {
    pub fn from_map(m: &UrlMap) -> Self {
        let mut exact = std::collections::HashSet::new();
        let mut normalized: HashMap<String, Vec<String>> = HashMap::new();
        let mut stems: HashMap<String, Vec<String>> = HashMap::new();
        let mut by_source = HashMap::new();
        let mut add = |url: &str, source: &str| {
            let key = url.trim_matches('/').to_string();
            exact.insert(key.clone());
            let canonical = format!("/{}/", key).replace("//", "/");
            normalized.entry(norm(url)).or_default().push(canonical.clone());
            by_source.insert(source.to_owned(), canonical.clone());
            stems.entry(stem(source)).or_default().push(canonical);
        };
        for (url, source) in m.sourced_pages() { add(url, source); }
        // Synthesized index pages (index-less folders, generated term pages,
        // the term namespace roots) are deployed URLs with no source file: they
        // join the exact/normalized sets, never the stem set (nothing to open).
        for url in &m.generated {
            let key = url.trim_matches('/').to_string();
            exact.insert(key.clone());
            normalized.entry(norm(url)).or_default().push(format!("/{}/", key));
        }
        // A claimed term's generated URL is gone; the term lives at the claim.
        let moved = m.moved.iter().map(|(key, claim)| (norm(key), format!("/{claim}"))).collect();
        let collapse = |buckets: HashMap<String, Vec<String>>| {
            buckets.into_iter()
                .map(|(k, mut v)| { v.sort(); v.dedup(); (k, if v.len() == 1 { Some(v.remove(0)) } else { None }) })
                .collect()
        };
        // Keyed by the normalized full source directory, so an exact match
        // is required: with no leaf search over this map, a bare `[[notes]]`
        // never matches a nested `obsidian/notes/`, here as in the build.
        let folder_indexes = m
            .folder_indexes
            .iter()
            .map(|(dir, url)| (norm(dir), format!("/{}/", url.trim_matches('/'))))
            .collect();
        let mut sources_by_dir = HashMap::new();
        let mut sources_by_dir_ci = HashMap::new();
        for source in m.pages.values() {
            let dir = parent_dir(source);
            sources_by_dir_ci.insert(dir.to_lowercase(), source.clone());
            sources_by_dir.insert(dir, source.clone());
        }
        ArticleMapIndex {
            exact,
            normalized: collapse(normalized),
            by_source,
            by_stem: collapse(stems),
            moved,
            folder_indexes,
            index_sources: m.pages.clone(),
            sources_by_dir,
            sources_by_dir_ci,
        }
    }
}

impl UrlIndex for ArticleMapIndex {
    fn lookup_exact(&self, url_path: &str) -> bool { self.exact.contains(url_path.trim_matches('/')) }
    fn lookup_normalized(&self, url_path: &str) -> Option<String> { self.normalized.get(&norm(url_path)).cloned().flatten() }
    fn lookup_moved(&self, url_path: &str) -> Option<String> { self.moved.get(&norm(url_path)).cloned() }
    // The stem lookup is site-wide: `from_source` does not narrow it.
    //
    // A page always wins: `by_stem` is tried first and `folder_indexes` is
    // only ever consulted on a miss, so a same-named page and its folder can
    // never race — if the page exists, `by_stem`'s bucket for that stem is a
    // singleton and this returns at the first check.
    fn resolve_reference_to_url(&self, reference: &str, _from: &str) -> Option<String> {
        if let Some(found) = self.by_stem.get(&stem(reference)).cloned().flatten() {
            return Some(found);
        }
        self.folder_indexes.get(&reference.trim_matches('/').to_lowercase()).cloned()
    }
}

/// Project-relative parent directory of a source path, no trailing slash.
/// `"年鑑/年鑑.md"` → `"年鑑"`; `"index.md"` → `""`.
fn parent_dir(source_path: &str) -> String {
    match source_path.rsplit_once('/') {
        Some((dir, _)) => dir.to_string(),
        None => String::new(),
    }
}

impl ArticleMapIndex {
    /// The project-relative source file of the folder index page a folder
    /// embed names, or `None` when the folder publishes no index source (an
    /// index the build synthesized has nothing to open).
    ///
    /// The author-typed target may be URL space or disk space, and the two
    /// part under a slug override: a folder whose index is `年鑑/年鑑.md`
    /// publishes at `annals/`, and `<root>/annals` names nothing on disk.
    /// Tried in order: the URL key as typed, its slugified form, then the
    /// index's own source directory (exact, then case-insensitive).
    pub fn folder_index_source(&self, target_path: &str) -> Option<&str> {
        let t = target_path.trim_matches('/');
        let by_key = |key: String| self.index_sources.get(&key).map(String::as_str);
        if t.is_empty() {
            return by_key(String::new());
        }
        by_key(format!("{t}/"))
            .or_else(|| by_key(format!("{}/", crate::slug::slugify_path_segments(t))))
            .or_else(|| self.sources_by_dir.get(t).map(String::as_str))
            .or_else(|| self.sources_by_dir_ci.get(&t.to_lowercase()).map(String::as_str))
    }
}


/// The part of the build's URL map a reference resolve reads, under the
/// build's own field names. No rendered content is needed.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct UrlMap {
    pub articles: HashMap<String, Article>,
    pub pages: HashMap<String, String>,
    pub dir_overrides: HashMap<String, String>,
    pub generated: Vec<String>,
    /// Gone URL key to the claiming page's pretty URL key.
    pub moved: HashMap<String, String>,
    /// Folder-index pages: source directory (root-relative, no trailing slash)
    /// → the URL key it publishes at, after any `url:` override. The build
    /// writes it directly rather than leaving it to be derived from
    /// `generated` minus term pages, so a bare `[[folder]]` reaches a folder
    /// whose index the build synthesized, while a same-named page still wins.
    pub folder_indexes: HashMap<String, String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Article {
    pub source_path: String,
}

impl UrlMap {
    fn sourced_pages(&self) -> impl Iterator<Item = (&str, &str)> {
        self.articles.iter().map(|(url, a)| (url.as_str(), a.source_path.as_str()))
            .chain(self.pages.iter().map(|(url, source)| (url.as_str(), source.as_str())))
    }

    pub fn source_path_for_url(&self, url: &str) -> Option<String> {
        source_path_for_url(url, |key| self.articles.get(key).map(|a| a.source_path.as_str()),
            |key| self.pages.get(key).map(String::as_str))
    }
}

/// The source file a built URL came from, over any host's two maps keyed by URL:
/// articles first, then other pages. Drops a fragment or query and accepts a key
/// stored with or without its trailing slash.
pub fn source_path_for_url<'a>(
    url: &str,
    article: impl Fn(&str) -> Option<&'a str>,
    page: impl Fn(&str) -> Option<&'a str>,
) -> Option<String> {
    let bare = url.split(['#', '?']).next().unwrap_or(url).trim_matches('/');
    let with_slash = format!("{bare}/");
    article(bare).or_else(|| article(&with_slash))
        .or_else(|| page(bare).or_else(|| page(&with_slash)))
        .map(str::to_string)
}

#[cfg(test)]
#[path = "urls_tests.rs"]
mod tests;
