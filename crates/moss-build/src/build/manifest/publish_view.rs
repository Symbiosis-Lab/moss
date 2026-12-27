//! The publish view of a sealed manifest, and three records kept beside each
//! generation, like the original-identities receipt: which of its files are
//! built for preview only, the article map of the render that built it, and
//! what only moss's service is sent, and the gate of each gated file.
//!
//! The generation directory holds draft pages so the preview can serve them,
//! so anything that lists or reads that directory directly (a deploy plugin,
//! the site-file commands plugins call) needs the first to leave them out. A
//! publish reads the second, not `build.nosync/article-map.json`, which a later
//! render may have replaced while the generation uploaded.

use super::SealedManifest;
use crate::types::content::SiteHashes;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

pub(crate) fn receipt_path(generations: &Path, generation: &str) -> PathBuf {
    generations.join(format!(".{generation}.withheld.json"))
}

pub(crate) fn articles_path(generations: &Path, generation: &str) -> PathBuf {
    generations.join(format!(".{generation}.articles.json"))
}

/// Where a render keeps its article map under a name of its own until its
/// generation claims it, beside `article-map.json`.
pub(crate) fn private_articles_path(map_path: &Path) -> PathBuf {
    map_path.with_file_name(format!(".articles.{}.json", uuid::Uuid::new_v4().simple()))
}

/// Remove the private article maps of renders whose generation never claimed
/// one (withheld, superseded, cut off). A render still in flight loses only
/// the saving: its seal writes the map instead.
pub(crate) fn sweep_unclaimed_articles(build_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(build_dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(".articles.") && name.ends_with(".json") {
            // allow:unlink an unclaimed second name for a render's article map
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub(crate) fn service_path(generations: &Path, generation: &str) -> PathBuf {
    generations.join(format!(".{generation}.service.json"))
}

/// The files only moss's service is sent, by the path its server reads them
/// at: the welcome letters and the Reply-to. They carry a personal address,
/// so they stay out of the output, which a person or a hook may publish as it is.
pub type ServiceFiles = std::collections::BTreeMap<String, serde_json::Value>;

/// Path → manifest entry of each of `files`, as a publish declares them.
pub(crate) fn service_entries(files: &ServiceFiles) -> HashMap<String, String> {
    let entry = |json: &serde_json::Value| crate::types::content::file_entry(&crate::build::assets::paths::compute_binary_hash(json.to_string().as_bytes()));
    files.iter().map(|(path, json)| (path.clone(), entry(json))).collect()
}

/// What `generation` sends moss's service; empty when it sends nothing, or
/// was sealed before these were kept.
pub fn service_files(generations: &Path, generation: &str) -> ServiceFiles {
    // allow:raw_read regenerable build output under `.moss/build.nosync/`
    std::fs::read(service_path(generations, generation)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub(crate) fn gates_path(generations: &Path, generation: &str) -> PathBuf {
    generations.join(format!(".{generation}.gates.json"))
}

/// The gate of each gated file `generation` holds. A generation with no gated
/// file has no record; one that will not read is an error, never "no gates".
pub fn gates(generations: &Path, generation: &str) -> Result<crate::build::emit::members::Gates, String> {
    let path = gates_path(generations, generation);
    // allow:raw_read regenerable build output under `.moss/build.nosync/`
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("The gates of {generation} will not read: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(format!("The gates of {generation} will not read: {e}")),
    }
}

impl SiteHashes {
    /// The output-path → mode-tagged-hash entries that are published: every
    /// built file except what is [withheld][Self::withheld]. Every publish path (the
    /// upload, the change set, the sitemap-adjacent counts) reads this view.
    /// Borrowed when nothing is withheld, which is the common case.
    pub fn files(&self) -> std::borrow::Cow<'_, HashMap<String, String>> {
        let withheld = self.withheld();
        if withheld.is_empty() {
            return std::borrow::Cow::Borrowed(&self.files);
        }
        std::borrow::Cow::Owned(
            self.files.iter()
                .filter(|(key, _)| !withheld.contains(key.as_str()))
                .map(|(key, entry)| (key.clone(), entry.clone()))
                .collect(),
        )
    }

    /// Everything the generation holds, drafts included. Preview serves it and
    /// the generation directory is copied from it; nothing that publishes may.
    pub fn all_files(&self) -> &HashMap<String, String> {
        &self.files
    }

    /// [`source_to_output`][Self::source_to_output] without the drafts: the page
    /// set a publish serves.
    pub fn published_source_to_output(&self) -> std::borrow::Cow<'_, HashMap<String, String>> {
        let withheld = self.withheld();
        if withheld.is_empty() {
            return std::borrow::Cow::Borrowed(&self.source_to_output);
        }
        std::borrow::Cow::Owned(
            self.source_to_output.iter()
                .filter(|(_, out)| !withheld.contains(out.as_str()))
                .map(|(src, out)| (src.clone(), out.clone()))
                .collect(),
        )
    }

    /// Every published page's metadata by source path, whose uids a landing
    /// stamps into frontmatter.
    pub fn published_uids(&self) -> impl Iterator<Item = (&str, &crate::types::content::PageMeta)> + '_ {
        let published = self.published_source_to_output();
        self.page_meta.iter()
            .filter(move |(source, _)| published.contains_key(*source))
            .map(|(source, meta)| (source.as_str(), meta))
    }

    /// Output paths built for preview only: the pages whose source says
    /// `draft: true` or is empty, and the pictures only they show. The pages
    /// come from the persisted page metadata, so a page carried forward
    /// unrendered stays withheld.
    pub fn withheld(&self) -> HashSet<&str> {
        let mut withheld = self.preview_pages();
        withheld.extend(self.preview_media.iter().map(String::as_str));
        withheld
    }

    /// The pages of [`withheld`][Self::withheld], without their pictures.
    pub(crate) fn preview_pages(&self) -> HashSet<&str> {
        self.outputs_where(|meta| meta.draft)
    }

    /// The withheld pages the author took off the site with `draft: true`. A
    /// source that turned up empty is not among them.
    pub fn withheld_by_author(&self) -> HashSet<&str> {
        self.outputs_where(crate::types::content::PageMeta::withheld_by_author)
    }

    fn outputs_where(&self, keep: impl Fn(&crate::types::content::PageMeta) -> bool) -> HashSet<&str> {
        self.page_meta.iter()
            .filter(|(_, meta)| keep(meta))
            .filter_map(|(source, _)| self.source_to_output.get(source).map(String::as_str))
            .collect()
    }
}

impl SealedManifest {
    pub fn files(&self) -> std::borrow::Cow<'_, HashMap<String, String>> { self.inner.files() }
    pub fn all_files(&self) -> &HashMap<String, String> { self.inner.all_files() }
    pub fn published_source_to_output(&self) -> std::borrow::Cow<'_, HashMap<String, String>> { self.inner.published_source_to_output() }
    pub fn published_uids(&self) -> impl Iterator<Item = (&str, &crate::types::content::PageMeta)> + '_ { self.inner.published_uids() }
    pub fn withheld(&self) -> HashSet<&str> { self.inner.withheld() }
    pub fn withheld_by_author(&self) -> HashSet<&str> { self.inner.withheld_by_author() }

    pub(crate) fn write_publish_view(&self, generations: &Path) -> std::io::Result<()> {
        let withheld: BTreeSet<&str> = self.withheld().into_iter().collect();
        let json = serde_json::to_string(&withheld).map_err(std::io::Error::other)?;
        crate::infra::atomic_write::write_atomic(&receipt_path(generations, self.generation_id()), &json)
            .map_err(std::io::Error::other)?;
        if let Some(service) = &self.service {
            let json = serde_json::to_string(service.as_ref()).map_err(std::io::Error::other)?;
            crate::infra::atomic_write::write_atomic(&service_path(generations, self.generation_id()), &json)
                .map_err(std::io::Error::other)?;
        }
        if !self.gates.is_empty() {
            let json = serde_json::to_string(&self.gates).map_err(std::io::Error::other)?;
            crate::infra::atomic_write::write_atomic(&gates_path(generations, self.generation_id()), &json)
                .map_err(std::io::Error::other)?;
        }
        let Some(articles) = &self.articles else { return Ok(()) };
        let record = articles_path(generations, self.generation_id());
        // allow:unlink claim the render's own article map as this generation's record
        if self.articles_link.as_ref().is_some_and(|link| std::fs::rename(link, &record).is_ok()) {
            // allow:raw_write opens the claimed record only to fsync it; writes no bytes
            return std::fs::OpenOptions::new().write(true).open(&record)?.sync_all();
        }
        let json = serde_json::to_string(articles.as_ref()).map_err(std::io::Error::other)?;
        crate::infra::atomic_write::write_atomic(&record, &json)
            .map_err(std::io::Error::other)
    }
}

/// What the site's last publish did with a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishState {
    /// The site serves it.
    Served,
    /// Built for preview only: the site does not serve it.
    HeldBack,
    /// That publish had no such page.
    Absent,
    /// Nothing says: the site has not been published, or that publish kept no
    /// record of its pages.
    Unknown,
}

/// The pages of the site's last publish, as it built them: what a step that
/// follows the upload (a newsletter) reads, so it names the pages and addresses
/// the site serves whatever the folder says now.
pub struct PublishedPages {
    map: crate::build::scan::article_map::ArticleMap,
    /// Pretty addresses of the pages built for preview only.
    held_back: BTreeSet<String>,
    /// The publish's built files, kept while it is the last one.
    files: PathBuf,
}

/// The last publish's pages; `None` before the site's first publish, or when
/// that publish kept no record of them.
pub fn published_pages(folder: &Path) -> Option<PublishedPages> {
    let generation = crate::build::site_config::get_domain_config(&folder.to_string_lossy()).ok()?.last_deployed_generation_id?;
    let generations = crate::moss_paths::MossPaths::new(folder).generations_dir();
    let map = crate::build::scan::article_map::ArticleMap::from_generation(&crate::moss_paths::MossPaths::new(folder), &generation)?;
    let held_back = read_withheld(&generations, &generation).iter().map(|out| crate::build::scan::article_map::to_pretty_url(out)).collect();
    Some(PublishedPages { map, held_back, files: generations.join(&generation) })
}

impl PublishedPages {
    /// What the publish did with the page at `source_path`; never `Unknown`.
    pub fn state(&self, source_path: &str) -> PublishState {
        let source = crate::build::scan::path_collision::logical_path(source_path);
        let address = self.map.articles.values().find(|a| a.source_path == source).map(|a| &a.url_path)
            .or_else(|| self.map.pages.iter().find(|(_, s)| **s == source).map(|(address, _)| address));
        match address {
            None => PublishState::Absent,
            Some(address) if self.held_back.contains(address) => PublishState::HeldBack,
            Some(_) => PublishState::Served,
        }
    }

    /// The article at `source_path` as the site serves it.
    pub fn article(&self, source_path: &str) -> Option<&crate::build::scan::article_map::ArticleInfo> {
        let source = crate::build::scan::path_collision::logical_path(source_path);
        self.articles().find(|a| a.source_path == source)
    }

    /// What the publish's render says of its pages: their language, the site's name.
    pub(crate) fn map(&self) -> &crate::build::scan::article_map::ArticleMap {
        &self.map
    }

    pub(crate) fn files(&self) -> &Path {
        &self.files
    }

    /// The articles the site serves.
    pub fn articles(&self) -> impl Iterator<Item = &crate::build::scan::article_map::ArticleInfo> {
        self.map.articles.values().filter(|a| !self.held_back.contains(&a.url_path))
    }

    /// The home and section pages the site serves, as (address, title).
    pub fn index_pages(&self) -> impl Iterator<Item = (&str, &str)> {
        self.map.pages.keys().filter(|address| !self.held_back.contains(*address))
            .map(|address| (address.as_str(), self.map.page_titles.get(address).map_or("", String::as_str)))
    }
}

/// [`PublishedPages::state`] for one page, `Unknown` when there is nothing to read.
pub fn last_publish_state(folder: &Path, source_path: &str) -> PublishState {
    published_pages(folder).map_or(PublishState::Unknown, |pages| pages.state(source_path))
}

/// The page at `source_path` as the site's last publish built it: the text on
/// the site, whatever the folder says now, so a step that follows the upload
/// (a newsletter) sends what the site published even when the page was edited
/// while it uploaded. `None` unless that publish serves it as an article; an
/// error, naming the publish, when its text cannot be read.
pub fn published_article(folder: &Path, source_path: &str) -> Result<Option<crate::syndication::record::PublishedPost>, String> {
    let Some(pages) = published_pages(folder) else { return Ok(None) };
    pages.article(source_path).map(|article| crate::syndication::record::PublishedPost::new(article, pages.map())).transpose()
}

/// Keeps `map` beside `generation` as the article map its render built, so a
/// test outside this crate can stand up a landed publish without the file's name.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn keep_articles_for_tests(folder: &Path, generation: &str, map: &crate::build::scan::article_map::ArticleMap) -> std::io::Result<()> {
    let generations = crate::moss_paths::MossPaths::new(folder).generations_dir();
    // allow:raw_write a test fixture; no production build compiles it
    std::fs::create_dir_all(&generations)?;
    // allow:raw_write a test fixture; no production build compiles it
    std::fs::write(articles_path(&generations, generation), serde_json::to_vec(map).map_err(std::io::Error::other)?)
}

/// Marks `outputs` as built for preview only in `generation`, for the same tests.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn hold_back_for_tests(folder: &Path, generation: &str, outputs: &[&str]) -> std::io::Result<()> {
    let generations = crate::moss_paths::MossPaths::new(folder).generations_dir();
    // allow:raw_write a test fixture; no production build compiles it
    std::fs::create_dir_all(&generations)?;
    // allow:raw_write a test fixture; no production build compiles it
    std::fs::write(receipt_path(&generations, generation), serde_json::to_vec(outputs).map_err(std::io::Error::other)?)
}

/// The files of the generation at `dir` built for preview only. Read strictly:
/// an unreadable list taken for an empty one would let every draft through.
pub(crate) fn preview_only(dir: &Path) -> std::io::Result<BTreeSet<String>> {
    let (Some(generations), Some(generation)) = (dir.parent(), dir.file_name()) else {
        return Err(std::io::ErrorKind::NotFound.into());
    };
    // allow:raw_read regenerable build output
    let receipt = std::fs::read(receipt_path(generations, &generation.to_string_lossy()))?;
    Ok(serde_json::from_slice(&receipt)?)
}

/// The paths of `generation` that must not leave the machine; empty when the
/// generation has no receipt (it holds no drafts).
pub(crate) fn read_withheld(generations: &Path, generation: &str) -> BTreeSet<String> {
    std::fs::read(receipt_path(generations, generation))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// [`read_withheld`] for the generation `current` names.
pub(crate) fn withheld_in_current(mp: &crate::moss_paths::MossPaths) -> BTreeSet<String> {
    mp.current_generation_id()
        .map(|generation| read_withheld(&mp.generations_dir(), &generation))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::scan::article_map::ArticleMap;

    #[test]
    fn a_page_is_read_as_the_last_publish_built_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_string_lossy().to_string();
        let generations = crate::moss_paths::MossPaths::new(dir.path()).generations_dir();
        assert!(published_article(dir.path(), "notes/caf\u{e9}.md").unwrap().is_none(), "nothing has been published");
        assert_eq!(last_publish_state(dir.path(), "notes/draft.md"), PublishState::Unknown, "nothing has been published");

        std::fs::create_dir_all(&generations).unwrap();
        let page = |source: &str, url: &str| -> crate::build::scan::article_map::ArticleInfo {
            serde_json::from_value(serde_json::json!({ "source_path": source, "title": "", "url_path": url, "date": null })).unwrap()
        };
        let mut map = ArticleMap::default();
        for a in [page("notes/caf\u{e9}.md", "notes/cafe/"), page("notes/draft.md", "notes/draft/")] {
            map.articles.insert(a.url_path.clone(), a);
        }
        crate::build::scan::article_bodies::give_bodies(dir.path(), &mut map, &[("notes/cafe/", "As published.", None), ("notes/draft/", "As published.", None)]).unwrap();
        for (address, source, title) in [("", "index.md", "Home"), ("wip/", "wip/index.md", "In progress")] {
            map.pages.insert(address.into(), source.into());
            map.page_titles.insert(address.into(), title.into());
        }
        keep_articles_for_tests(dir.path(), "g1", &map).unwrap();
        hold_back_for_tests(dir.path(), "g1", &["notes/draft/index.html", "wip/index.html"]).unwrap();
        let config = crate::config::deployment::DomainDeploymentConfig { site_id: Some("example".into()), last_deployed_generation_id: Some("g1".into()), ..Default::default() };
        crate::vault::deployment_state::save_domain_config(&folder, &config).unwrap();
        crate::vault::deployment_state::record_site_id(&folder, "example").unwrap();

        let decomposed = "notes/cafe\u{301}.md";
        assert_eq!(published_article(dir.path(), decomposed).unwrap().map(|a| a.content).as_deref(), Some("As published."));
        assert!(published_article(dir.path(), "notes/draft.md").unwrap().is_none(), "a draft the publish withheld");
        assert!(published_article(dir.path(), "notes/other.md").unwrap().is_none());
        let states: Vec<PublishState> = [decomposed, "notes/draft.md", "notes/other.md", "index.md", "wip/index.md"].iter().map(|p| last_publish_state(dir.path(), p)).collect();
        use PublishState::{Absent, HeldBack, Served};
        assert_eq!(states, [Served, HeldBack, Absent, Served, HeldBack]);

        let pages = published_pages(dir.path()).unwrap();
        assert_eq!(pages.articles().map(|a| a.url_path.as_str()).collect::<Vec<_>>(), ["notes/cafe/"], "a held-back article is not listed");
        assert_eq!(pages.index_pages().collect::<Vec<_>>(), [("", "Home")], "nor a held-back section page");

        std::fs::remove_file(articles_path(&generations, "g1")).unwrap();
        assert_eq!(last_publish_state(dir.path(), "notes/draft.md"), PublishState::Unknown, "a publish that kept no record of its pages");
    }
}
