//! The one write path for a source of items (a Ghost bundle, a WordPress
//! export): which pages the folder already has, the pages' final paths and
//! files, old addresses as redirects, and the import report.
use std::{collections::{HashMap, HashSet}, path::Path};
use crate::{build::feeds::redirect_table::{Addr, Target}, vault::config::{load_managed_toml, subtable, write_managed_toml}};
use super::source::ImportResult;
use super::scrape::{run::{ScrapeProgress, ScrapeResult}, scope::UrlScope, writer::{origin_key, OutputPaths, PendingPage}};

/// How an import reports progress to its host.
pub(crate) type Progress<'a> = &'a (dyn Fn(ScrapeProgress) + Send + Sync);

/// The address a source's pages are placed under: its site, or a stand-in
/// when the source names none, in which case no page gets an `origin:`.
pub(crate) fn base_of(site: Option<&url::Url>) -> url::Url {
    site.cloned().unwrap_or_else(|| url::Url::parse("https://import.invalid/").expect("static url"))
}

/// A page of the folder an import names by its address.
pub(crate) struct HeldPage {
    pub path: String,
    pub state: PageState,
    /// Whether the page shows an import wrote it, by its `origin:` or `uid:`.
    /// One found only by the tag it is for may be the person's own, and keeps
    /// its bytes.
    pub marked: bool,
}

/// Where a page of the folder stands in the import under way.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PageState {
    /// Here before the import began, and not reached by it so far.
    Earlier,
    /// Here before the import began, reached by it and counted.
    Reached,
    /// Written by this import, so it takes every field the source has.
    Written,
}

/// The folder's imported pages by the address each came from, read from the
/// one record of that: each page's own `origin:` field (a failed fetch's stub,
/// by the `external_url` it failed on). Read once per import from each file's
/// frontmatter and kept current as pages land; never stored, so a page whose
/// `origin:` the author removed, or one still in the cloud, is not recognised.
///
/// The placeholder pages earlier imports wrote for a failed fetch are told
/// apart by whether anyone has touched them: an untouched one is the import's
/// own, to write its page over once it loads; an edited one is the person's,
/// held like any page.
#[derive(Default)]
pub(crate) struct ImportedPages {
    pages: HashMap<String, HeldPage>,
    /// Untouched placeholders, path by address key.
    stubs: HashMap<String, String>,
    /// Placeholders always listed as kept, by path: those the person has
    /// edited, and an untouched second one for an address that has one above.
    listed_stubs: Vec<String>,
    /// Every page with a `uid:`, and every tag page by the tag it is for: how a
    /// source that names no address finds its pages again. With each path,
    /// whether the page is [`HeldPage::marked`].
    by_uid: HashMap<String, (String, bool)>,
    by_tag: HashMap<String, (String, bool)>,
}

impl ImportedPages {
    pub fn scan(folder: &Path) -> Self {
        let mut held = Self::default();
        for entry in markdown_files(folder) {
            let path = entry.path();
            if crate::build::icloud::is_evicted(path) { continue; }
            let (Ok(fields), Ok(relative)) = (crate::editor::filesystem::read_frontmatter_only(path), path.strip_prefix(folder)) else { continue };
            let field = |key: &str| fields.get(key).and_then(moss_core::frontmatter::value_as_string);
            let relative = moss_core::slug::slashed(relative);
            let marked = field("origin").or_else(|| field("uid")).is_some();
            for (index, value) in [(&mut held.by_uid, field("uid")), (&mut held.by_tag, field("tag_page"))] {
                let Some(value) = value else { continue };
                if index.get(&value).is_none_or(|(p, _)| p.len() > relative.len()) { index.insert(value, (relative.clone(), marked)); }
            }
            let address = match (field("origin"), fields.contains_key("scrape_error")) {
                (Some(origin), _) => origin,
                (None, true) => {
                    let Some(address) = field("external_url") else { continue };
                    let text = crate::build::cloud_readiness::read_input_if_present(path).ok().flatten();
                    if text.is_some_and(|text| super::earlier_stub::is_untouched(&text)) {
                        let Some(key) = origin_key(&address) else { continue };
                        // Of two for one address, the shorter name is written over; the other is only listed.
                        if held.stubs.get(&key).is_some_and(|p| p.len() <= relative.len()) {
                            held.listed_stubs.push(relative);
                        } else {
                            held.listed_stubs.extend(held.stubs.insert(key, relative));
                        }
                        continue;
                    }
                    held.listed_stubs.push(relative.clone());
                    address
                }
                _ => continue,
            };
            let Some(key) = origin_key(&address) else { continue };
            // Of two pages from one address (copies an older import made), the shorter name.
            if held.pages.get(&key).is_none_or(|p| p.path.len() > relative.len()) {
                held.pages.insert(key, HeldPage { path: relative, state: PageState::Earlier, marked: true });
            }
        }
        held
    }

    pub fn get(&self, key: &str) -> Option<&HeldPage> {
        self.pages.get(key)
    }

    /// The file holding the page imported from `address`, if the folder has one.
    pub fn path_of(&self, address: &str) -> Option<&str> {
        self.pages.get(&origin_key(address)?).map(|p| p.path.as_str())
    }

    /// The imported pages whose address key starts with `prefix`, as `(key, path)`.
    pub fn under<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.pages.iter().filter(move |(key, page)| key.starts_with(prefix)).map(|(key, page)| (key.as_str(), page.path.as_str()))
    }

    /// Record the pages placed this run; return how many of the folder's earlier pages they are the first to reach.
    pub fn note(&mut self, pages: &[PendingPage], paths: &OutputPaths) -> usize {
        let mut reached = 0;
        for page in pages {
            let (Some(key), Some(path)) = (page.identity(), paths.get(&page.source)) else { continue };
            if !paths.kept(path) {
                self.pages.insert(key, HeldPage { path: path.clone(), state: PageState::Written, marked: true });
            } else if let Some(held) = self.pages.get_mut(&key).filter(|held| held.state == PageState::Earlier) {
                held.state = PageState::Reached;
                reached += 1;
            }
        }
        reached
    }

    /// Hold the folder's page for the post `uid` or the tag `tag` as the one
    /// from `address`, unless a page already names that address.
    pub fn recognise(&mut self, address: &str, uid: Option<&str>, tag: Option<&str>) {
        let Some(key) = origin_key(address).filter(|key| !self.pages.contains_key(key)) else { return };
        let path = uid.and_then(|uid| self.by_uid.get(uid)).or_else(|| tag.and_then(|tag| self.by_tag.get(tag)));
        if let Some((path, marked)) = path.cloned() { self.pages.insert(key, HeldPage { path, state: PageState::Earlier, marked }); }
    }

    /// Hold a page this import wrote and the person has since changed.
    pub fn hold(&mut self, key: String, path: String) {
        self.pages.insert(key, HeldPage { path, state: PageState::Earlier, marked: true });
    }

    /// The untouched placeholder an earlier import wrote for the address `key`:
    /// a page that loads now is written over it, so its address stays.
    pub fn stub_path(&self, key: &str) -> Option<&str> {
        self.stubs.get(key).map(String::as_str)
    }

    /// The placeholders this import leaves: the listed ones, and the untouched
    /// ones whose page did not load this time.
    pub fn kept_stubs(&self, pages: &[PendingPage]) -> Vec<String> {
        let loaded: HashSet<String> = pages.iter().filter_map(PendingPage::identity).collect();
        let mut kept: Vec<String> = self.stubs.iter().filter(|(key, _)| !loaded.contains(*key)).map(|(_, path)| path.clone())
            .chain(self.listed_stubs.iter().cloned()).collect();
        kept.sort();
        kept
    }
}

/// Write a source's pages and old addresses into `folder`, add the report's
/// last line and write the report.
pub(crate) fn write_items(
    folder: &Path, site: Option<&url::Url>, held: &mut ImportedPages, pages: &[PendingPage],
    redirects: Vec<(String, String)>, mut report: Vec<String>, mut scrape: ScrapeResult,
) -> Result<(ImportResult, OutputPaths), String> {
    let scope = UrlScope::new(base_of(site).as_str()).map_err(|e| e.to_string())?;
    let paths = OutputPaths::reserve_with(folder, &scope, pages, held, &Default::default())?;
    let (written, left_out) = paths.write(folder, pages, &HashMap::new(), true)?;
    report.extend(left_out.iter().map(|(page, what)| format!("{page}: your own text stays; the export's {what} was not added.")));
    scrape.kept_pages += held.note(pages, &paths);
    scrape.total_pages += written.len();
    add_redirects(folder, site, &paths, redirects, &mut report)?;
    report.push(pages_line(&scrape));
    write_report(folder, &report, &scrape)?;
    scrape.success = true;
    Ok((ImportResult { scrape, report, subscribers: None }, paths))
}

/// Notify the host only once a preview can read the pages and their source metadata.
pub(crate) fn pages_ready(scrape: &ScrapeResult, progress: Progress<'_>) {
    progress(ScrapeProgress { pages_scraped: scrape.total_pages + scrape.kept_pages, pages_failed: scrape.failed_pages, pages_broken: scrape.broken_pages, current_url: None, complete: true, ..Default::default() });
}

/// The report's closing line: what the import wrote and what it left.
pub(crate) fn pages_line(scrape: &ScrapeResult) -> String {
    format!("Pages written: {}; pages the folder already had, their text kept: {}.", scrape.total_pages, scrape.kept_pages)
}

/// Write `report` to the folder, with the pages the crawl could not import after it.
pub(crate) fn write_report(folder: &Path, report: &[String], scrape: &ScrapeResult) -> Result<(), String> {
    let lines: Vec<_> = report.iter().map(|s| format!("- {s}")).collect();
    let mut text = format!("# Import report\n\n{}\n", lines.join("\n"));
    let sections = super::scrape::failures::report_sections(&scrape.failures, &scrape.kept_stubs, &scrape.kept_edited);
    if !sections.is_empty() { text.push_str(&format!("\n{}\n", sections.trim_end())); }
    super::page::write_note(folder, ".moss/data/import/report.md", &text)
}

/// Add `(from, to)` rows to `[redirects]`: `from` an exact path on the old
/// site, `to` an address on it, pointed at the page the import wrote for it.
/// A redirect the folder already has stays.
pub(crate) fn add_redirects(folder: &Path, site: Option<&url::Url>, paths: &OutputPaths, rows: Vec<(String, String)>, report: &mut Vec<String>) -> Result<(), String> {
    let config_path = folder.join(".moss/config.toml");
    let _held = crate::vault::config::hold_config();
    let mut config = load_managed_toml(&config_path)?;
    let redirects = subtable(&mut config.root, "redirects")?;
    for (from, to) in rows {
        let Some(site) = site else { report.push(format!("Redirect {from} skipped: the source host is unknown.")); continue };
        let from = match own_path(&from, site) {
            Some(from) if !from.contains(['*', '[', ']', '(', ')', '^', '$', '|']) && Addr::parse(&from).is_ok() => from,
            _ => { report.push(format!("Redirect {from} skipped: source must be an exact path on the original host, without queries or fragments.")); continue; }
        };
        let to = own_path(&to, site).unwrap_or(to);
        let to = if let Ok(mut address) = site.join(&to) {
            let suffix = format!("{}{}", address.query().map(|q| format!("?{q}")).unwrap_or_default(), address.fragment().map(|f| format!("#{f}")).unwrap_or_default());
            address.set_query(None); address.set_fragment(None);
            paths.get(address.as_str()).map(|p| format!("{}{suffix}", served_path(p))).unwrap_or(to)
        } else { to };
        if Target::parse(&to).is_err() { report.push(format!("Redirect {from} skipped: unsupported target.")); continue; }
        let decoded = |p: &str| urlencoding::decode(p).map(|d| d.into_owned()).unwrap_or_else(|_| p.to_string());
        if decoded(&from) == decoded(&to) { continue; }
        if redirects.contains_key(&from) { report.push(format!("Existing redirect {from} was preserved.")); continue; }
        redirects.insert(from, toml::Value::String(to));
    }
    std::fs::create_dir_all(folder.join(".moss")).map_err(|e| e.to_string())?;
    write_managed_toml(&config_path, &config.original, &config.root, crate::config::migrations::CURRENT_VERSION)
}

/// Forward each page's old address to where the build serves it, for the
/// pages whose served address differs from their `origin:` path. The served
/// path comes from the build's own address function, not a copy of its rules.
/// An old address another page in the folder serves (a second site's `/`
/// beside the first site's home) is left to that page.
pub(crate) fn add_changed_address_redirects(folder: &Path, site: Option<&url::Url>, paths: &OutputPaths, pages: &[PendingPage]) -> Result<(), String> {
    let Some(site) = site else { return Ok(()) };
    let decoded = |p: &str| urlencoding::decode(p).map(|d| d.trim_end_matches('/').to_string()).unwrap_or_else(|_| p.trim_end_matches('/').to_string());
    let served_here: HashSet<String> = markdown_files(folder)
        .filter_map(|e| e.path().strip_prefix(folder).ok().map(|r| decoded(&served_path(&moss_core::slug::slashed(r)))))
        .collect();
    let rows: Vec<(String, String)> = pages.iter()
        .filter_map(|page| {
            let old = own_path(page.address(), site)?;
            let served = served_path(paths.get(&page.source)?);
            (decoded(&old) != decoded(&served) && !served_here.contains(&decoded(&old))).then(|| (old, page.source.clone()))
        })
        .collect();
    if rows.is_empty() { return Ok(()); }
    add_redirects(folder, Some(site), paths, rows, &mut Vec::new())
}

/// The imported files that pages not imported from `site` show: another
/// site's pages and the author's own. An import from `site` must not write
/// over them, so a page that cannot be read stops the import.
pub(crate) fn assets_shown_beside(folder: &Path, site: &str) -> Result<HashSet<String>, String> {
    let host_of = |key: String| key.split('/').next().map(str::to_string);
    let host = origin_key(site).and_then(host_of);
    let marker = format!("{}/", super::scrape::run::ASSETS_SUBDIR);
    let mut names = HashSet::new();
    for entry in markdown_files(folder) {
        let path = entry.path();
        if crate::build::icloud::is_evicted(path) { continue; }
        let text = crate::build::cloud_readiness::read_input_if_present(path)
            .map_err(|e| format!("Could not read {}: {e}", path.display()))?.unwrap_or_default();
        let origin = moss_core::frontmatter::frontmatter_map(&text).get("origin")
            .and_then(moss_core::frontmatter::value_as_string)
            .and_then(|origin| origin_key(&origin)).and_then(host_of);
        if origin.is_some() && origin == host { continue; }
        for rest in text.split(marker.as_str()).skip(1) {
            let name = rest.split(|c: char| matches!(c, ')' | '"' | '\'' | '>' | ']' | '|' | '?' | '#') || c.is_whitespace()).next().unwrap_or("");
            if !name.is_empty() {
                names.insert(urlencoding::decode(name).map_or_else(|_| name.to_string(), |n| n.into_owned()));
            }
        }
    }
    Ok(names)
}

/// The folder's `.md` files, outside hidden folders such as `.moss`.
fn markdown_files(folder: &Path) -> impl Iterator<Item = walkdir::DirEntry> {
    walkdir::WalkDir::new(folder).into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "md"))
}

fn own_path(value: &str, site: &url::Url) -> Option<String> {
    if value.starts_with('/') && !value.starts_with("//") { return Some(value.into()); }
    let url = url::Url::parse(value).ok()?;
    (url.origin() == site.origin() && url.query().is_none() && url.fragment().is_none()).then(|| url.path().into())
}

fn served_path(path: &str) -> String {
    let stem = Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("index");
    let output = moss_core::frontmatter_typed::compute_url_path(path, stem == "index", None, stem);
    format!("/{}", crate::build::scan::article_map::to_pretty_url(&output))
}
