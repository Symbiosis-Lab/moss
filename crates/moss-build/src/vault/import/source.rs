//! The host-neutral URL-or-file import entry, shared by CLI and native hosts.
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};
use specta::Type;
use super::scrape::{fetch::Client, run::{ScrapeProgress, ScrapeResult}, service::ScrapeConfig};

#[derive(Debug, Clone, Default)]
pub struct ImportOptions {
    pub recursive: bool,
    /// A persistent private directory outside the project. Native hosts can
    /// supply their own app-data directory; the CLI uses the app-data default.
    pub private_members_dir: Option<PathBuf>,
    /// A WordPress export added to an address: read after the address is crawled.
    pub export: Option<PathBuf>,
    /// The address the person typed or confirmed. When it is a literal on a
    /// private network, that site is fetched and no other private address is.
    /// Fill it only from what the person gave, never from a file or a page.
    pub own_site: Option<String>,
    /// Only after a Ghost sign-in, read the public site once the session has ended.
    pub capture_ghost_design: bool,
    /// For a table: the columns that give each row's title and key.
    pub table: super::table::TableColumns,
    /// Cancelling it stops a crawl between pages and during the crawl-delay
    /// wait; the pages already fetched are still written.
    pub cancel: tokio_util::sync::CancellationToken,
}

/// One import run into one folder, across the sources given to it: the
/// folder's imported pages are read once and kept current as pages land.
#[derive(Default)]
pub struct ImportSession {
    held: Option<(PathBuf, super::items::ImportedPages)>,
}

impl ImportSession {
    pub(super) fn pages(&mut self, folder: &Path) -> &mut super::items::ImportedPages {
        if self.held.as_ref().is_none_or(|(f, _)| f != folder) {
            self.held = Some((folder.to_path_buf(), super::items::ImportedPages::scan(folder)));
        }
        &mut self.held.as_mut().expect("just set").1
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SubscriberHandoff {
    /// Retained outside the project until list import consumes or discards it.
    pub files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ImportResult {
    pub scrape: ScrapeResult,
    pub report: Vec<String>,
    pub subscribers: Option<SubscriberHandoff>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind { Ghost, Wordpress, Site, File }

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RecognisedSource {
    pub kind: SourceKind,
    pub host: Option<String>,
    pub title: Option<String>,
    /// The site is on the person's own network.
    pub local: bool,
}

/// Inspect the origin homepage for URL sources, or export contents for local sources.
/// A subpage need not repeat its platform's generator metadata. `own_site` is the
/// address the person gave, as in [`ImportOptions::own_site`].
pub async fn recognise_source(source: &str, own_site: Option<&str>) -> Result<RecognisedSource, String> {
    let source = source.trim();
    let client = Client::new(own_site);
    if is_remote_url(source) {
        client.check(source)?;
        let mut home = url::Url::parse(source).map_err(|e| e.to_string())?;
        home.set_path("/");
        home.set_query(None);
        home.set_fragment(None);
        let (html, _, final_url) = super::scrape::fetch::fetch_page(home.as_str(), &client, None)
            .await.map_err(|e| e.to_string())?;
        let doc = scraper::Html::parse_document(&html);
        let generator = scraper::Selector::parse("meta[name=generator]").unwrap();
        let generator = doc.select(&generator).filter_map(|n| n.value().attr("content")).collect::<Vec<_>>().join(" ").to_lowercase();
        let kind = if generator.contains("ghost") { SourceKind::Ghost } else if generator.contains("wordpress") { SourceKind::Wordpress } else { SourceKind::Site };
        let title = scraper::Selector::parse("title").unwrap();
        return Ok(RecognisedSource { kind, host: url::Url::parse(&final_url).ok().and_then(|u| u.host_str().map(str::to_string)), title: doc.select(&title).next().map(|n| n.text().collect()), local: client.local_host().is_some() });
    }
    let path = local_path(source)?;
    if let Some(head) = super::wordpress::wxr::sniff(&path) {
        return Ok(RecognisedSource { kind: SourceKind::Wordpress, host: head.site.and_then(|u| url::Url::parse(&u).ok()).and_then(|u| u.host_str().map(str::to_string)), title: head.title, local: false });
    }
    if let Some(bundle) = super::ghost::bundle::Bundle::open(&path)? {
        return Ok(RecognisedSource { kind: SourceKind::Ghost, host: bundle.site_url().and_then(|u| url::Url::parse(&u).ok()).and_then(|u| u.host_str().map(str::to_string)), title: bundle.setting("title"), local: false });
    }
    Ok(RecognisedSource { kind: SourceKind::File, host: None, title: path.file_name().map(|s| s.to_string_lossy().into_owned()), local: false })
}

pub async fn import_source<F>(source: &str, folder: &Path, options: ImportOptions, on_progress: F) -> Result<ImportResult, String>
where F: Fn(ScrapeProgress) + Send + Sync + 'static {
    import_source_in(&mut ImportSession::default(), source, folder, options, &on_progress).await
}

/// [`import_source`] as one of several sources imported into one folder.
pub async fn import_source_in(
    session: &mut ImportSession, source: &str, folder: &Path, options: ImportOptions,
    on_progress: &(dyn Fn(ScrapeProgress) + Send + Sync),
) -> Result<ImportResult, String> {
    let client = Client::new(options.own_site.as_deref());
    let mut result = import_with(&client, session, source, folder, options, on_progress).await?;
    if let Some(host) = client.local_host() { result.report.insert(0, format!("{host} is on your network.")); }
    result.report.extend(client.refused_report());
    Ok(result)
}

async fn import_with(
    client: &Client, session: &mut ImportSession, source: &str, folder: &Path, options: ImportOptions,
    on_progress: &(dyn Fn(ScrapeProgress) + Send + Sync),
) -> Result<ImportResult, String> {
    let source = source.trim();
    if !folder.is_dir() { return Err("Output directory does not exist".into()); }
    let table = super::table::table_delimiter(source);
    if is_remote_url(source) {
        client.check(source)?;
        if let Some(delimiter) = table {
            let (text, _, _) = super::scrape::fetch::fetch_page(source, client, None).await.map_err(|e| e.to_string())?;
            let address = url::Url::parse(source).map_err(|e| e.to_string())?;
            return super::table::import(&text, delimiter, &address, folder, &options.table, session, on_progress);
        }
        if let Some(export) = &options.export {
            if super::wordpress::wxr::sniff(export).is_none() { return Err("--export takes a WordPress export file (Tools → Export).".into()); }
            return super::wordpress::import(export, Some(source), folder, client, session.pages(folder), on_progress).await;
        }
        let mut config = ScrapeConfig::new(source, folder);
        config.recursive = options.recursive;
        config.client = client.clone();
        config.cancel = options.cancel.clone();
        let crawl = super::scrape::run::scrape_into(config, session.pages(folder), on_progress).await?;
        let home_lines = crawl.home_lines();
        let scrape = crawl.result;
        let mut report = if scrape.restricted_pages > 0 { vec![format!("{} posts are for subscribers only; add a Ghost export to bring their text.", scrape.restricted_pages)] } else { Vec::new() };
        report.extend(home_lines);
        if scrape.stopped { report.push("The import was stopped before the whole site was fetched.".into()); }
        if scrape.capped { report.push(format!("The page cap left about {} pages of the site unimported.", scrape.remaining_urls)); }
        super::items::write_report(folder, &[report.clone(), vec![super::items::pages_line(&scrape)]].concat(), &scrape)?;
        return Ok(ImportResult { report, subscribers: None, scrape });
    }
    let path = local_path(source)?;
    if let Some(delimiter) = table {
        // allow:raw_read the table the person named, an import source rather than a page of the site
        let text = std::fs::read_to_string(&path).map_err(|e| format!("Cannot read the table: {e}"))?;
        // The file's name alone: an `origin:` is kept in the site, and a path would publish the person's folders.
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let address = url::Url::parse(&format!("file:///{}", urlencoding::encode(&name))).map_err(|e| e.to_string())?;
        return super::table::import(&text, delimiter, &address, folder, &options.table, session, on_progress);
    }
    if super::wordpress::wxr::sniff(&path).is_some() {
        return super::wordpress::import(&path, None, folder, client, session.pages(folder), on_progress).await;
    }
    if let Some(bundle) = super::ghost::bundle::Bundle::open(&path)? {
        return super::ghost::import(bundle, folder, options, client, session.pages(folder), on_progress).await;
    }
    let (scrape, report) = if super::douban::is_tofu_backup(&path) {
        let (scrape, report) = super::douban::import_tofu_backup(&path, folder, client).await?;
        (scrape, report.lines())
    } else { (super::scrape::import_local::import_local_file(&path, folder, client).await?, Vec::new()) };
    let mut report = report;
    if scrape.restricted_pages > 0 { report.push("This saved page contains a Ghost lock box; add the export to bring its text.".into()); }
    Ok(ImportResult { scrape, report, subscribers: None })
}

pub(crate) fn is_remote_url(source: &str) -> bool { let source = source.trim().to_ascii_lowercase(); source.starts_with("https://") || source.starts_with("http://") }
fn local_path(source: &str) -> Result<PathBuf, String> {
    if source.starts_with("file://") {
        return url::Url::parse(source).map_err(|e| e.to_string())?.to_file_path().map_err(|_| "Invalid local file URL".into());
    }
    Ok(PathBuf::from(source))
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
