//! The site's derived files that no page on screen reads: the feeds,
//! `llms.txt`, `sitemap.xml` and the pages' markdown copies, and the copies a redirect keeps of them at a
//! former address. The render declares them and promises them to the
//! manifest; a background worker writes them after the preview paints. Both
//! read the one declaration, so a file the worker stops writing leaves a
//! promise unkept, and the seal withholds that generation instead of
//! publishing the site without it.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::sync::mpsc::Sender;

use crate::build::background::BuildError;
use crate::build::coordinator::EmitMessage;
use crate::build::manifest::{HashBucket, PendingManifest};
use crate::build::served_path::ServedPath;
use crate::build::types::ParsedDocument;
use crate::system::folder_session::FolderSession;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Rss,
    JsonFeed,
    Llms,
    Sitemap,
    NoJekyll,
}

impl Kind {
    const ALL: [Kind; 5] = [Kind::Rss, Kind::JsonFeed, Kind::Llms, Kind::Sitemap, Kind::NoJekyll];

    fn path(self) -> ServedPath {
        match self {
            Kind::Rss => ServedPath::for_rss("").expect("the root feed path is valid"),
            Kind::JsonFeed => ServedPath::for_json_feed(),
            Kind::Llms => ServedPath::for_llms_txt(),
            Kind::Sitemap => ServedPath::for_sitemap(),
            Kind::NoJekyll => ServedPath::for_nojekyll(),
        }
    }
}

/// Whether no page loads the output at `key`: a markdown file or a declared
/// kind.
pub(crate) fn no_page_loads(key: &str) -> bool {
    key.ends_with(".md") || Kind::ALL.iter().any(|k| k.path().as_str() == key)
}

#[derive(Debug, Clone)]
pub(crate) struct SiteFiles {
    kinds: Vec<Kind>,
    /// `(former address, the declared file it copies)`.
    copies: Vec<(ServedPath, String)>,
    /// The pages with a markdown copy, and the copies kept at a former address.
    markdown: Vec<(ServedPath, String)>,
    site_url: String,
    site_lang: crate::i18n::Language,
    dir_overrides: HashMap<String, String>,
    sitemap_pages: BTreeSet<String>,
    /// The site folder: a file it provides at one of these addresses is
    /// copied in as it is, and none is generated.
    folder: PathBuf,
    /// Variants this build will never make, each mapped to its original: a
    /// feed's `<img>` naming one names the original instead.
    never_made: HashMap<String, String>,
    /// Slices of the theme's Han fonts, encoded here so the first paint never waits on them.
    font_slices: Vec<crate::build::emit::font_slices::SliceJob>,
    /// What the line at the top of each markdown copy is drawn from.
    bar: crate::build::markdown::copy::SiteBar,
    /// Set when the source files are published, so each markdown copy links to its own.
    sources: Option<std::sync::Arc<crate::build::emit::source_copy::PublishedSource>>,
}

impl SiteFiles {
    pub(crate) fn new(
        folder: &Path,
        site_url: &str,
        site_lang: crate::i18n::Language,
        dir_overrides: &HashMap<String, String>,
    ) -> Self {
        Self {
            kinds: Vec::new(),
            copies: Vec::new(),
            markdown: Vec::new(),
            font_slices: Vec::new(),
            site_url: site_url.to_string(),
            site_lang,
            dir_overrides: dir_overrides.clone(),
            sitemap_pages: BTreeSet::new(),
            folder: folder.to_path_buf(),
            never_made: HashMap::new(),
            sources: None,
            bar: Default::default(),
        }
    }

    /// See [`Self::never_made`]; read from the promise, before any encode.
    pub(crate) fn never_made(&mut self, originals: HashMap<String, String>) {
        self.never_made = originals;
    }

    fn declare(&mut self, kinds: &[Kind]) {
        let provided = |k: &Kind| crate::build::scan::path_collision::on_disk(&self.folder, k.path().as_str()).is_file();
        let generated: Vec<Kind> = kinds.iter().copied().filter(|k| !provided(k)).collect();
        self.kinds.extend(generated);
    }

    /// `rss.xml`, and `feed.json` with the same articles plus the fields RSS
    /// has no element for.
    pub(crate) fn feeds(&mut self) {
        self.declare(&[Kind::Rss, Kind::JsonFeed]);
    }

    /// `llms.txt`: an index of the listed pages.
    pub(crate) fn llms(&mut self) {
        self.declare(&[Kind::Llms]);
    }

    /// The published source, when the site publishes it.
    pub(crate) fn published_source(&self) -> Option<&crate::build::emit::source_copy::PublishedSource> {
        self.sources.as_deref()
    }

    /// A markdown copy of every page that `markdown::copy::settle` left one.
    /// GitHub Pages would run Jekyll over them, so it is told not to.
    pub(crate) fn markdown_copies(&mut self, documents: &[ParsedDocument], bar: crate::build::markdown::copy::SiteBar, sources: Option<std::sync::Arc<crate::build::emit::source_copy::PublishedSource>>) {
        self.bar = bar;
        self.sources = sources;
        let pages = documents.iter().filter(|d| d.markdown_copy.is_some());
        self.markdown = pages.filter_map(|d| Some((ServedPath::for_markdown_copy(&d.url_path)?, d.url_path.clone()))).collect();
        if !self.markdown.is_empty() {
            self.declare(&[Kind::NoJekyll]);
        }
    }

    /// Declared before the redirect table, which keeps copies only of what is
    /// declared; its pages are known only after the table ([`Self::list_in_sitemap`]).
    pub(crate) fn sitemap(&mut self) {
        self.declare(&[Kind::Sitemap]);
    }

    pub(crate) fn list_in_sitemap(&mut self, pages: BTreeSet<String>) {
        self.sitemap_pages = pages;
    }

    /// The addresses of the declared files, for the redirect table, which
    /// counts them as served before they are written.
    pub(crate) fn addresses(&self) -> impl Iterator<Item = String> + '_ {
        let pages = self.markdown.iter().map(|(path, _)| path.as_str().to_string());
        self.kinds.iter().map(|k| k.path().as_str().to_string()).chain(pages).chain(self.font_slices.iter().map(|s| s.path.as_str().to_string()))
    }

    pub(crate) fn theme_font_slices(&mut self, jobs: Vec<crate::build::emit::font_slices::SliceJob>) {
        self.font_slices = jobs;
    }

    /// Keep `to`'s bytes at `from` too, when `to` is one of the declared files.
    pub(crate) fn keep_copy(&mut self, from: ServedPath, to: &str) {
        if self.kinds.iter().any(|k| k.path().as_str() == to) {
            self.copies.push((from, to.to_string()));
        } else if let Some(page) = self.markdown.iter().find(|(path, _)| path.as_str() == to).map(|(_, page)| page.clone()) {
            self.markdown.push((from, page));
        }
    }

    /// Every file the worker writes, which the render promises to the manifest.
    pub(crate) fn promise(&self, pending: &mut PendingManifest) {
        let slices = self.font_slices.iter().map(|s| s.path.clone());
        for path in self.kinds.iter().map(|k| k.path()).chain(self.copies.iter().map(|(from, _)| from.clone())).chain(self.markdown.iter().map(|(path, _)| path.clone())).chain(slices) {
            pending.promise(&path);
        }
    }

    /// The bytes of every declared file and copy, in memory. The markdown copies are not among them: [`Self::each_markdown`].
    fn render(&self, documents: &[ParsedDocument]) -> Vec<(ServedPath, Vec<u8>)> {
        let home = documents.iter().find(|d| d.url_path == "index.html");
        let site_title = home.map(|d| d.title.as_str()).unwrap_or(crate::i18n::t(self.site_lang, "site"));
        let url = self.site_url.as_str();
        let items = self.kinds.iter().any(|k| matches!(k, Kind::Rss | Kind::JsonFeed)).then(|| crate::build::feeds::rss::feed_items(documents, url, &self.never_made));
        let mut out: Vec<(ServedPath, Vec<u8>)> = Vec::new();
        for &kind in &self.kinds {
            let bytes = match kind {
                Kind::Rss => crate::build::feeds::rss::rss_feed(
                    items.as_deref().unwrap_or_default(),
                    site_title,
                    url,
                    None,
                    home.and_then(|d| d.analytics.as_ref()),
                ),
                Kind::JsonFeed => crate::build::feeds::json_feed::json_feed(
                    items.as_deref().unwrap_or_default(),
                    site_title,
                    url,
                    self.site_lang.as_bcp47_attr(),
                    &self.dir_overrides,
                ),
                Kind::Llms => llms_txt(documents, site_title, url),
                Kind::Sitemap => crate::build::feeds::sitemap::generate_sitemap(
                    &crate::build::feeds::sitemap::entries_for_pages(&self.sitemap_pages, documents),
                    url,
                ),
                Kind::NoJekyll => "Served as built, without Jekyll.\n".to_string(),
            };
            out.push((kind.path(), bytes.into_bytes()));
        }
        for (from, to) in &self.copies {
            if let Some(bytes) = out.iter().find(|(path, _)| path.as_str() == to).map(|(_, b)| b.clone()) {
                out.push((from.clone(), bytes));
            }
        }
        use rayon::prelude::*;
        let slices: Vec<_> = self.font_slices.par_iter().map(|job| (job.path.clone(), crate::build::emit::font_slices::encoded(job))).collect();
        for (path, encoded) in slices {
            // Written after paint, where a problem line is the only way to say so.
            match encoded {
                Ok(bytes) => out.push((path, bytes)),
                Err(e) => crate::build::cli_output::log_warn_problem!("{}", e),
            }
        }
        out
    }

    /// Every markdown copy, made and handed to `write` one at a time.
    fn each_markdown<E>(&self, documents: &[ParsedDocument], mut write: impl FnMut(ServedPath, Vec<u8>) -> Result<(), E>) -> Result<(), E> {
        if self.markdown.is_empty() {
            return Ok(());
        }
        let site = crate::build::site_url::SiteUrl::parse(&self.site_url).ok().filter(|u| u.is_deployed()).map(|_| self.site_url.as_str());
        let copies = crate::build::markdown::copy::Copies::of(documents, &self.bar, site, &self.dir_overrides, self.sources.as_deref());
        for (at, page) in &self.markdown {
            if let Some(text) = copies.text(page, at) {
                write(at.clone(), text.into_bytes())?;
            }
        }
        Ok(())
    }

    /// Write every file now, for a caller with no background phase.
    pub(crate) fn write_now(
        &self,
        documents: &[ParsedDocument],
        output_dir: &Path,
        pending: &mut PendingManifest,
    ) -> Result<(), String> {
        let mut emit = |path: ServedPath, bytes: Vec<u8>| {
            crate::build::context::BuildContext::for_render(output_dir, pending)
                .emit_held(&path, bytes, HashBucket::Files)
                .map_err(|e| format!("Failed to emit {}: {}", path.as_str(), e))
        };
        for (path, bytes) in self.render(documents) {
            emit(path, bytes)?;
        }
        self.each_markdown(documents, emit)
    }

    /// What the worker needs, taken at dispatch; `None` when nothing is declared.
    pub(crate) fn after_paint(
        self,
        documents: &Arc<Vec<ParsedDocument>>,
        output: &Path,
        session: Option<Arc<FolderSession>>,
    ) -> Option<AfterPaint> {
        (!self.kinds.is_empty() || !self.markdown.is_empty() || !self.font_slices.is_empty()).then(|| AfterPaint {
            files: self,
            documents: documents.clone(),
            output: output.to_path_buf(),
            // Held from dispatch, so a publish waits for this worker even
            // before the blocking pool starts it.
            held: session.as_ref().map(|s| s.hold_ui_bound()),
            session,
        })
    }
}

/// The listed pages, with the home page's one-sentence description quoted in
/// a header line, reduced like the description tags so `_..._` does not ship
/// its markers.
fn llms_txt(documents: &[ParsedDocument], site_title: &str, site_url: &str) -> String {
    let homepage_desc: Option<String> = documents
        .iter()
        .find(|d| d.url_path == "index.html")
        .and_then(|d| d.description.as_deref())
        .map(crate::build::page::meta::strip_markdown_inline)
        .filter(|s| !s.trim().is_empty());
    crate::build::feeds::llms_txt::generate_llms_txt(documents, site_title, homepage_desc.as_deref(), site_url)
}

pub(crate) struct AfterPaint {
    files: SiteFiles,
    documents: Arc<Vec<ParsedDocument>>,
    output: PathBuf,
    session: Option<Arc<FolderSession>>,
    held: Option<crate::system::folder_session::UiBoundHold>,
}

impl AfterPaint {
    pub(crate) fn spawn(
        self,
        workers: &mut tokio::task::JoinSet<Result<(), BuildError>>,
        tx: Sender<EmitMessage>,
        render: crate::build::lifecycle::Render,
    ) {
        crate::build::background::spawn_traced_worker(workers, move || self.run(render, tx));
    }

    /// Make the bytes outside any lock, then, holding the stage write lock,
    /// write them only if no newer render has been admitted. A newer render's
    /// own worker writes these files; this one tells the coordinator, so its
    /// render is not promoted without them.
    fn run(self, render: crate::build::lifecycle::Render, tx: Sender<EmitMessage>) -> Result<(), BuildError> {
        let _phase = crate::build::phase::PhaseTrace::start("background_site_files");
        let session = self.session.as_ref();
        let files = self.files.render(&self.documents);
        let _stage_write = session.map(|s| s.blocking_lock_stage_write());
        if session.is_some_and(|s| s.cancel.is_cancelled()) || !render.is_latest() {
            return tx
                .blocking_send(EmitMessage::Superseded)
                .map_err(|_| BuildError::Worker("site files coordinator closed".into()));
        }
        let write = |path: ServedPath, bytes: Vec<u8>| {
            crate::build::io_utils::write_output_if_changed(&path.to_disk(&self.output), &bytes)
                .map_err(|e| BuildError::Worker(format!("Failed to write {}: {e}", path.as_str())))?;
            tx.blocking_send(EmitMessage::Held { path, bytes, bucket: HashBucket::Files })
                .map_err(|_| BuildError::Worker("site files coordinator closed".into()))
        };
        for (path, bytes) in files {
            write(path, bytes)?;
        }
        self.files.each_markdown(&self.documents, write)
    }
}

#[cfg(test)]
#[path = "site_files_tests.rs"]
mod tests;
