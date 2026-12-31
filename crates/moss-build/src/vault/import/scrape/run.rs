//! The import engine: fetch a website (or read a local capture) and write
//! markdown into a folder.
//!
//! Host-agnostic by construction — no `AppHandle`, no event bus. Progress
//! leaves through the `on_progress` closure the caller supplies, which is a
//! Tauri emit in the app, a `TaskRegistry` handle behind the import panel,
//! and a no-op in `moss import`. The one Tauri wrapper that supplies the
//! second of those stays in the desktop app.

use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;
use tokio::sync::Semaphore;

use super::extractor::post_groups::{is_mark, HomePosts};
use super::converter::{
    extract_article_with_snapshot, linked_file_urls, rewrite_file_links,
};
use super::crawl_state::CrawlState;
use super::design::{self, has_text_link, norm_url, Capture, ChromeSummary, HomePage, HomeSheets};
use super::crawler::{
    extract_canonical_url, extract_links, host_of, is_non_page_file_url,
    looks_like_html_page,
};
use super::fetch::{fetch_page, observe_pace, Downloaded, FileProgress};
use super::scope::{is_within_scope, left_site_by_redirect, UrlScope};
use super::failures::{FailureKind, PageFailure};
use super::service::{imported_frontmatter, strip_outbound_ref, ScrapeConfig};
use super::writer::{origin_key, OutputPaths, PendingPage};
use super::crawl_state::{AssetMap, HostPacer};
use crate::vault::import::items::{ImportedPages, Progress};
use super::design::SizedHeading;
use crate::vault::import::widgets::WidgetCount;
use crate::vault::import::page::{ImportedPage, PageStyle, media::{MediaWriter, Picture}};

// Re-exported at this module's old path: a consumer outside this crate
// already names `refuse_unsafe_scrape_url` here, from before the SSRF/fetch
// stack moved into its own sibling module.
pub use super::fetch::refuse_unsafe_scrape_url;

/// Subdirectory inside the output folder where downloaded media lands.
/// Relative to `<output>/` so the saved markdown can reference assets
/// with portable `./assets/imported/…` paths.
pub const ASSETS_SUBDIR: &str = "assets/imported";
/// [`ASSETS_SUBDIR`] as a page at the folder's root links into it.
pub(crate) const ASSETS_PREFIX: &str = "./assets/imported/";

/// Maximum concurrent HTTP requests across the whole pipeline.
const SCRAPE_CONCURRENCY_LIMIT: usize = 5;

static SCRAPE_SEMAPHORE: LazyLock<Semaphore> =
    LazyLock::new(|| Semaphore::new(SCRAPE_CONCURRENCY_LIMIT));

/// Progress update emitted while scraping.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct ScrapeProgress {
    pub pages_scraped: usize,
    /// Pages the site's own sitemap declared, when it gave one.
    #[serde(default)]
    pub pages_total: Option<usize>,
    /// Pages the import did not finish, which a re-run may bring in.
    pub pages_failed: usize,
    /// Pages the source site itself serves broken.
    #[serde(default)]
    pub pages_broken: usize,
    pub current_url: Option<String>,
    pub complete: bool,
}

/// One page that lost widgets with no static form: its address (the URL path,
/// or the source file's name for a local import) and what each lost widget was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PageGap {
    pub page: String,
    pub kinds: Vec<String>,
}

/// Widgets across a list of pages: one per listed kind.
pub fn widget_kinds(gaps: &[PageGap]) -> usize {
    gaps.iter().map(|g| g.kinds.len()).sum()
}

/// Result of the scrape operation.
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct ScrapeResult {
    #[serde(default)]
    pub restricted_pages: usize,
    pub success: bool,
    /// Pages this import wrote.
    pub total_pages: usize,
    /// Pages this import reached that the folder already had, left as they were.
    #[serde(default)]
    pub kept_pages: usize,
    /// Pages the import did not finish (still refused after retries, a
    /// failed connection, a page with no content found): the ones that make
    /// the import partial. Nothing is written for them.
    pub failed_pages: usize,
    /// Pages the source site serves broken (404, 410, a redirect loop): not the
    /// import's to finish, so they do not make it partial. Nothing is written
    /// for them, and links to them stay as written.
    #[serde(default)]
    pub broken_pages: usize,
    /// Every page that did not import, with why and who linked to it.
    #[serde(default)]
    pub failures: Vec<PageFailure>,
    /// Placeholder pages an earlier import left that this one kept, by their path
    /// in the folder: those edited since, and those whose page did not load.
    #[serde(default)]
    pub kept_stubs: Vec<String>,
    /// Pages this import wrote that the person changed before it finished,
    /// kept as they left them, by their path in the folder.
    #[serde(default)]
    pub kept_edited: Vec<String>,
    /// Fetched responses whose Content-Type (declared, or sniffed when
    /// missing/generic) was not HTML/XHTML — a PDF, an image, a calendar
    /// file, an RSS feed, and the like. Never written as a `.md` page.
    pub skipped_pages: usize,
    /// Fetched HTML pages whose `<link rel="canonical">` identity already
    /// matched a page already written in this crawl, or — lacking a
    /// canonical — whose URL path (query string and fragment ignored)
    /// AND extracted body both matched an already-written page's. A
    /// recursive crawl's queue routinely fills with query-string variants
    /// of one page (lightbox `?itemId=…`, listing filters, calendar
    /// exports). Never written as a `.md` page, and, like `skipped_pages`,
    /// does not count against `max_pages`; its own links are still
    /// harvested before the duplicate verdict is reached.
    pub duplicate_pages: usize,
    /// A URL whose fetch failed (429 that outlasted every retry, host
    /// unreachable, …) but whose own [`path_identity`](super::crawler::path_identity)
    /// already names a path this crawl has already CONFIRMED produces
    /// duplicates (a prior URL at that same path was itself resolved as
    /// `Duplicate`, by rule 1 or rule 2) — a query-string variant (lightbox
    /// `?itemId=…`, a filter, a calendar export) of content already safely
    /// on disk, not a page gone missing. Deliberately narrower than "any
    /// page already written at that path": an old-CMS site that routes
    /// distinct posts through the same path (`?p=1`, `?p=2`, each with its
    /// own self-canonical) must still report a later sibling that fails
    /// just because an earlier sibling at the same path happened to import
    /// first — only a path with a CONFIRMED duplicate on it is treated as
    /// one that fails closed. Not counted in `failed_pages`, and — like
    /// `duplicate_pages` — never counted against `max_pages`.
    pub unreachable_variants: usize,
    /// A URL whose fetch failed outright but whose own path extension
    /// already names a file that is never a page (a PDF, an image, an
    /// archive, an Office document, `.ics`, a feed/data format, a
    /// stylesheet or script — see
    /// [`is_non_page_file_url`](super::crawler::is_non_page_file_url)). A
    /// successful fetch of the same URL would have been skipped by
    /// `skipped_pages` once its response came back; this is that same
    /// verdict reached from the URL alone, for a fetch that never got that
    /// far. Not counted in `failed_pages`, and — like `skipped_pages` —
    /// never counted against `max_pages`: the
    /// URL was never a page candidate to begin with, fetch or no fetch.
    pub unreachable_files: usize,
    /// Discovered links whose fetch redirected to another site. Not written
    /// and not counted against `max_pages`; links to them stay as written.
    pub left_by_redirect: usize,
    /// Files an imported page links to on its own site (a PDF, a score, an
    /// office document, an image, audio, an archive) downloaded into the
    /// assets folder, with the link rewritten to the copy. A file that
    /// failed to download counts in `unreachable_files` instead; one over
    /// the size cap counts in `oversized_files`. Both keep the original link.
    pub linked_files_downloaded: usize,
    /// Linked files over the size cap: not downloaded, link left as written.
    pub oversized_files: usize,
    /// Pages with widgets kept in a static form (a hosted page's frame or
    /// link, the page's contact address) because a static site cannot run
    /// them, each listed by what was carried as what.
    pub widget_carries: Vec<PageGap>,
    /// Pages that lost widgets with no static form, in crawl order. A widget
    /// with no static form is removed or left as markup, and listed here by
    /// kind instead of being marked in the page.
    pub widget_gaps: Vec<PageGap>,
    /// Pages with blocks drawn as headings by font size alone, each block as
    /// `h2: text`, or `left as text, …: text` when its size differs by width
    /// and it stayed a paragraph.
    pub sized_headings: Vec<PageGap>,
    /// True when `max_pages` stopped a recursive crawl before every
    /// discovered in-scope URL had been visited — distinct from a crawl that
    /// finished because its queue simply ran out.
    pub capped: bool,
    /// True when the import was stopped before every discovered URL had been
    /// fetched. The pages fetched until then are written.
    #[serde(default)]
    pub stopped: bool,
    /// Discovered, in-scope URLs still unvisited when the cap stopped the
    /// crawl (deduplicated). Zero whenever `capped` is false.
    pub remaining_urls: usize,
    /// In-scope URLs the site's own sitemap declared (after locale-alternate
    /// collapsing — see `sitemap::collapse_locale_alternates`), for a
    /// recursive crawl that found one. These are exempt from `max_pages`
    /// (rule 3: a site's declared page list is always imported) and are
    /// seeded ahead of link-discovered URLs, so they also win survivor
    /// choice when a link-discovered duplicate names the same page. Zero
    /// when the crawl was not recursive or the site declared no sitemap.
    pub sitemap_urls: usize,
    /// True when the sitemap itself declared more than
    /// `sitemap::MAX_SITEMAP_URLS` entries and was truncated.
    pub sitemap_truncated: bool,
    /// Hosts this crawl's own per-host pacing (`crawl_state::HostPacer`)
    /// slowed down after a 429/503 — see [`RateLimitedHost`]. Empty when
    /// every fetch stayed under every host's rate limit for the whole
    /// crawl, same as before pacing existed.
    pub rate_limited_hosts: Vec<RateLimitedHost>,
    /// What the import wrote for the site's chrome (name, nav, logo, footer,
    /// icon). Default when the run did not look: a single-page import.
    pub chrome: ChromeSummary,
    pub error: Option<String>,
}

/// One host [`ScrapeResult::rate_limited_hosts`] names, with the PEAK
/// pacing interval it reached — kept even if later successes decayed the
/// interval back down before the crawl finished, since "this host needed
/// slowing down" is the fact worth surfacing, not whatever the interval
/// happened to be at the very last request.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct RateLimitedHost {
    pub host: String,
    /// Peak pacing interval enforced for this host during the crawl, in
    /// milliseconds.
    pub interval_ms: u64,
}

/// What the crawl learned each address to be, by its normal form.
#[derive(Default)]
struct PageKinds {
    /// Pages that declare themselves a listing.
    listings: std::collections::HashSet<String>,
    /// Tag and author archives.
    archives: std::collections::HashSet<String>,
    /// Pages the platform keeps apart from its posts.
    standing: std::collections::HashSet<String>,
    /// The day of each of those that has one.
    standing_days: HashMap<String, String>,
    /// The day of every dated page that is none of these.
    posts: HashMap<String, String>,
    /// Where the home page linked and its imported text does not.
    home_left_out: Vec<String>,
    /// The page in the menu that kept the home page's feed from being a list.
    feed_kept_for: Option<String>,
}

impl PageKinds {
    fn note(&mut self, url: &str, metadata: &super::metadata::ArticleMetadata) {
        let Some(key) = norm_url(url) else { return };
        if metadata.archive { self.archives.insert(key.clone()); }
        if metadata.listing { self.listings.insert(key.clone()); }
        if metadata.standing {
            self.standing.insert(key.clone());
            if let Some(day) = &metadata.date { self.standing_days.insert(key.clone(), day.clone()); }
        }
        if metadata.listing || metadata.archive || metadata.standing { return; }
        if let Some(day) = &metadata.date { self.posts.insert(key, day.clone()); }
    }

    /// Put the posts of the home page's cards back on it, the only page read without them.
    fn place_posts(&mut self, pages: &mut [PendingPage], paths: &OutputPaths, home: Option<&HomePage>, sheets: &HomeSheets, menu: &[design::NavEntry]) -> Result<HomePosts, String> {
        let files: HashMap<String, String> = pages.iter().filter_map(|page| Some((norm_url(&page.source)?, paths.get(&page.source)?.clone()))).collect();
        let nav_bar = home.map(|home| design::nav_bar(home, menu, &files)).unwrap_or_default();
        let in_menu = self.standing_days.iter().filter(|(page, _)| files.get(*page).is_some_and(|file| nav_bar.contains(file)))
            .max_by_key(|(page, day)| (*day, *page));
        let rows = home.map(|home| design::group_rows(home, sheets)).unwrap_or_default();
        for page in pages {
            let placed = page.place_posts(paths, &self.posts, &self.archives, in_menu.map(|(_, day)| day.as_str()), &rows)?;
            if placed == HomePosts::Kept { self.feed_kept_for = in_menu.map(|(page, _)| page.clone()); }
            if placed != HomePosts::AsItWas { return Ok(placed); }
        }
        Ok(HomePosts::AsItWas)
    }

    fn posts_the_home_page_lost(&self) -> usize {
        let lost: std::collections::HashSet<String> = self.home_left_out.iter().filter_map(|link| norm_url(link)).collect();
        lost.iter().filter(|link| self.posts.contains_key(*link)).count()
    }
}

/// What became of one URL popped from the crawl queue.
enum PageOutcome {
    /// Composed into a note, ready to write.
    Written {
        page: PendingPage,
        widgets: WidgetCount,
        sized_headings: Vec<SizedHeading>,
    },
    /// Fetched (or attempted) but not imported, with a reason. Nothing is
    /// written for it; it is listed in the report.
    Failed { kind: FailureKind, reason: String, no_content: bool },
    /// The response was not an HTML/XHTML page. Never written as a `.md`
    /// file, and — because this is decided before any link discovery or
    /// asset download runs — its own body is never treated as a source of
    /// further links or media either.
    Skipped,
    /// Its `<link rel="canonical">` identity — or, lacking one, its own
    /// URL path together with its extracted body — already matched a page
    /// already written in this crawl. Unlike `Skipped`, its links were
    /// harvested (same as `Written`) before this verdict; unlike
    /// `Written`, nothing reaches disk and it costs no slot in the page
    /// cap.
    Duplicate,
    /// The fetch itself failed (a 429 that outlasted every retry, a host
    /// that went away mid-crawl, …) for a URL whose [`path_identity`]
    /// already names a path this crawl has already CONFIRMED produces
    /// duplicates (see `unreachable_variants`) — a query-string variant
    /// (`?itemId=…`) of a page already safely on disk, not a page gone
    /// missing. Unlike `Failed`, it is not reported as a page lost: the
    /// content it would have pointed at is already imported under its own
    /// URL. Counted on its own rather than
    /// folded into either `Failed` or `Duplicate`, since it is neither — a
    /// duplicate that could not be confirmed.
    VariantFetchFailed,
    /// The fetch itself failed, but the URL's own path extension already
    /// names a file that is never a page (see [`is_non_page_file_url`]) — a
    /// successful fetch of the same URL would have been [`Skipped`](Self::Skipped)
    /// once its Content-Type came back, so a failed one is not reported as a
    /// page lost just because it never got that far. Counted on
    /// its own (`unreachable_files`) rather than folded into `Skipped`,
    /// since unlike a real `Skipped` outcome nothing was actually fetched or
    /// sniffed here — the verdict comes from the URL alone.
    UnreachableFile,
    LeftSite,
}

/// Content hash half of the rule-2 duplicate fallback used when a page
/// declares no `<link rel="canonical">` of its own: xxh3 of the extracted
/// markdown BODY, never the raw HTML, so two pages that differ only in
/// boilerplate (ad slots, nonce attributes, a request-scoped id) that htmd
/// discards along with the rest of the clutter still compare equal. Never
/// consulted alone — rule 2 also requires [`path_identity`] to match, so a
/// short body two DIFFERENT pages happen to share (two templated "coming
/// soon" stubs at different addresses) never collapses them into one.
fn hash_body(body: &str) -> u64 {
    xxhash_rust::xxh3::xxh3_64(body.as_bytes())
}

/// Compose one imported note: pick its cover, point every media reference at
/// whatever landed in `remote_to_local`, and prepend frontmatter.
///
/// The one owner of the tail both arms used to paste, under a "keep the two in
/// sync" comment they had already drifted apart under — only the local-file arm
/// refused an empty body, so a crawl that extracted nothing wrote an empty note
/// and reported success. `None` here is that refusal, and each arm answers it
/// the way its own failures are answered.
///
/// `links` is `None` for a local-file import (no site to resolve links
/// against). `remote_to_local` holds paths already relative to the note.
pub(crate) fn compose_note(
    article: &mut super::converter::Article,
    remote_to_local: &HashMap<String, String>,
    cover_remote: Option<String>,
    source_url: &str,
    links: Option<&UrlScope>,
) -> Option<String> {
    if let Some(remote) = cover_remote {
        if let Some(local) = remote_to_local.get(&remote) {
            article.metadata.cover = Some(local.clone());
        }
    }

    let mut page = ImportedPage {
        frontmatter: imported_frontmatter(&article.metadata, source_url),
        body: article.markdown.clone(),
    };
    if article.members_only {
        page.frontmatter.members = Some(moss_core::frontmatter::members::Members::Subscribers);
    }
    page.localize(remote_to_local);
    let mut markdown = page.body;
    if let Some(scope) = links {
        markdown = rewrite_file_links(&markdown, source_url, scope, remote_to_local);
        markdown = super::service::strip_outbound_refs(&markdown, scope);
    }

    if markdown.trim().is_empty() {
        // A locked post with nothing public still has its page.
        page.body = String::new();
        return article.members_only.then(|| page.render(PageStyle::Html));
    }

    if let Some(title) = article.metadata.title.clone() {
        let names: Vec<&str> = article.metadata.publisher.iter().map(String::as_str).collect();
        if let Some(settled) = super::finalize::without_title_heading(&markdown, &title, &names, true) {
            // A page that is only its title keeps it: an empty note is a failure.
            if settled.body.contains(|c: char| !c.is_whitespace() && !is_mark(c)) {
                markdown = settled.body;
                if settled.title.is_some() {
                    article.metadata.title = settled.title;
                }
            }
        }
    }

    // No "Originally published at …" attribution: the vault copy is
    // canonical, and the source is recorded as `origin` frontmatter
    // (provenance) rather than a linkblog banner implying the fetched page
    // is still where the content lives.
    page.frontmatter.title = imported_frontmatter(&article.metadata, source_url).title;
    page.body = markdown;
    Some(page.render(PageStyle::Html))
}

/// Run the import described by `config`.
///
/// In single-URL mode (`config.recursive == false`), fetch only `start_url`,
/// extract its article, download media, write one markdown file.
///
/// In recursive mode, BFS-walk every URL within the start URL's scope (same
/// host + path prefix), capped by `config.max_pages`.
pub async fn scrape_to_folder<F>(
    config: ScrapeConfig,
    on_progress: F,
) -> Result<ScrapeResult, String>
where
    F: Fn(ScrapeProgress) + Send + Sync + 'static,
{
    let mut held = ImportedPages::scan(&config.output_dir);
    let folder = config.output_dir.clone();
    let crawl = scrape_into(config, &mut held, &on_progress).await?;
    let lines: Vec<String> = crawl.home_lines().into_iter().chain([crate::vault::import::items::pages_line(&crawl.result)]).collect();
    let result = crawl.result;
    crate::vault::import::items::write_report(&folder, &lines, &result)?;
    Ok(result)
}

/// What a crawl leaves for a source read after it: the result, and the
/// files and pacing it settled, so later downloads reuse both.
pub(crate) struct Crawl {
    pub result: ScrapeResult,
    /// Pages the site answered with, whether or not the folder had them.
    pub fetched: usize,
    /// Tag and author pages left out of the folder's lists, and so of its
    /// feed and sitemap, because the home page now lists the posts itself.
    pub unlisted: usize,
    /// The pages in no menu left out of those lists for the same reason.
    pub unlisted_pages: Vec<String>,
    /// Posts the home page linked to that its imported text does not.
    pub home_missing: usize,
    /// The page in the menu that kept the home page's feed from being a list.
    pub feed_kept_for: Option<String>,
    pub assets: AssetMap,
    pub pacer: HostPacer,
}

impl Crawl {
    /// What the import report says of the home page's posts.
    pub fn home_lines(&self) -> Vec<String> {
        let unlisted = (self.unlisted > 0).then(|| format!("The home page lists the posts; tag and author pages left out of that list, the feed and the sitemap: {}.", self.unlisted));
        let missing = (self.home_missing > 0).then(|| format!("The home page may be missing posts it showed: {}.", self.home_missing));
        let pages = (!self.unlisted_pages.is_empty()).then(|| format!("The home page lists the posts; pages in no menu left out of that list, the feed and the sitemap: {}.", self.unlisted_pages.join(", ")));
        let kept = self.feed_kept_for.as_ref().map(|page| format!("The home page keeps the posts it showed and will not list new ones by itself: {page}, a page in the menu, would stand among them."));
        unlisted.into_iter().chain(pages).chain(kept).chain(missing).collect()
    }
}

/// [`scrape_to_folder`] into a folder whose imported pages `held` names,
/// recording the pages it writes there.
pub(crate) async fn scrape_into(
    config: ScrapeConfig,
    held: &mut ImportedPages,
    on_progress: Progress<'_>,
) -> Result<Crawl, String> {
    let scope = UrlScope::new(&config.start_url).map_err(|e| format!("Invalid URL: {}", e))?;
    let out_dir = config.output_dir.as_path();
    if !out_dir.exists() {
        return Err("Output directory does not exist".to_string());
    }

    let assets_dir = out_dir.join(ASSETS_SUBDIR);

    // The site's own declared page list — read before the link-following
    // walk starts, so an unlinked page is queued regardless and, seeded
    // ahead of every link-discovered URL below, is also the one on disk
    // when a link-discovered duplicate names the same page (rule 1 compares
    // only against identities already WRITTEN, so whichever is written
    // first survives).
    let sitemap = if config.recursive {
        super::sitemap::discover(&scope, &config.start_url, &config.client).await
    } else {
        super::sitemap::SitemapDiscovery::default()
    };

    // One record per crawl concern (frontier, page cap, duplicate
    // detection, the asset map, the outcome tally) instead of a dozen loose
    // mutables threaded through the loop by hand — see `crawl_state` for
    // the rules each sub-record owns and why.
    let assets = super::crawl_state::AssetMap::beside(out_dir, Some(&config.start_url))?;
    let mut state = CrawlState::new(&config.start_url, &sitemap, assets);
    let mut pending = Vec::new();
    let mut first_writes = super::writer::FirstWrites::default();
    let mut restricted_pages = 0;
    let mut left_site = HashMap::new();
    // Addresses that serve a page already written, by that page's address.
    let mut duplicates = HashMap::new();
    // The author's own markdown for recent posts, from the feed the first page declares.
    let mut own_markdown: Option<super::own_markdown::OwnMarkdown> = None;
    let mut kinds = PageKinds::default();
    // Where the site's chrome is read from: the start page, else the first page.
    let mut home_page: Option<HomePage> = None;
    let mut post_html: Option<String> = None;
    // The start page's `og:image`: the share image a builder gives every page
    // that declares none, so a page carrying it took no cover of its own.
    let mut site_image: Option<String> = None;

    let mut stopped = false;
    // A declared sitemap gives the crawl a known size to show progress against.
    let pages_total = (!sitemap.urls.is_empty()).then_some(sitemap.urls.len());
    'crawl: while let Some(url) = state.frontier.pop() {
        if state.frontier.is_visited(&url) {
            continue;
        }
        if config.cancel.is_cancelled() {
            stopped = true;
            break;
        }

        let is_declared = state.cap.is_declared(&url);

        if !is_declared && !state.cap.has_room(config.max_pages) {
            // Popped but never visited or processed: put it back so the
            // leftover count computed after the loop includes it.
            state.frontier.requeue_front(url);
            state.cap.mark_capped();
            break;
        }
        state.frontier.visit(&url);

        on_progress(ScrapeProgress {
            pages_scraped: state.tally.scraped(),
            pages_total,
            pages_failed: state.tally.failed(),
            pages_broken: state.tally.broken(),
            current_url: Some(url.clone()),
            complete: false,
        });

        let _permit = SCRAPE_SEMAPHORE.acquire().await.map_err(|e| e.to_string())?;

        // Every way this page can end — fetched and composed, refused with a
        // reason, or skipped as non-HTML — leaves through one value, so the
        // file it lands in (or doesn't) is decided in exactly one place
        // below. A fourth outcome cannot forget to do that.
        let outcome: PageOutcome = 'page: {
        let fetch_host = host_of(&url);
        tokio::select! {
            _ = state.pacer.wait(&fetch_host) => {}
            _ = config.cancel.cancelled() => {
                stopped = true;
                break 'crawl;
            }
        }
        // A link found on the site that leads off it is reported, not fetched.
        let link_of_site = config.recursive && norm_url(&url) != norm_url(&config.start_url);
        let page_result = fetch_page(&url, &config.client, link_of_site.then_some(&scope)).await;
        observe_pace(&mut state.pacer, &fetch_host, &page_result);
        let (html, content_type, final_url) = match page_result {
            Ok(v) => v,
            Err(e) => {
                // A URL whose own path extension already names a file that
                // is never a page (a PDF, an image, …) would have been
                // skipped once its Content-Type came back — see
                // `is_non_page_file_url`. A failed fetch of it is not a
                // page lost just because it never got far enough to prove
                // that itself. Checked first: this URL
                // was never a page candidate regardless of the dedupe state
                // the check below reads.
                if is_non_page_file_url(&url) {
                    log::warn!(
                        "import: fetch failed for a URL whose extension already names a \
                         non-page file, not reported as a page: {url}: {e}"
                    );
                    break 'page PageOutcome::UnreachableFile;
                }
                // A failed fetch on a path this crawl has already
                // CONFIRMED produces duplicates is a query-string variant
                // that couldn't be reconfirmed, not a page gone missing —
                // see `Dedupe::is_known_variant` and
                // `PageOutcome::VariantFetchFailed`. A genuinely new URL
                // that fails is reported as `Failed` below.
                if state.dedupe.is_known_variant(&url) {
                    log::warn!(
                        "import: fetch failed for a query-string variant of an \
                         already-imported page, not reported as a page: {url}: {e}"
                    );
                    break 'page PageOutcome::VariantFetchFailed;
                }
                break 'page PageOutcome::Failed { kind: e.kind(), reason: e.into(), no_content: false };
            }
        };

        if link_of_site && left_site_by_redirect(&scope, &final_url) {
            log::warn!("import: {url} redirected off the site to {final_url}, not imported");
            if let Some(key) = norm_url(&url) {
                left_site.insert(key, strip_outbound_ref(&final_url, &scope.bare_host()));
            }
            break 'page PageOutcome::LeftSite;
        }

        // A recursive crawl follows every same-host, same-prefix link it
        // finds, and not everything at such a link is a page: a linked PDF,
        // image, calendar file, or the site's own RSS feed all live at
        // in-scope URLs. Decided before any extraction, link discovery, or
        // asset download runs, so a non-page's body is never mined for
        // further links or images either.
        if !looks_like_html_page(&content_type, &html) {
            break 'page PageOutcome::Skipped;
        }
        if own_markdown.is_none() {
            own_markdown = Some(super::own_markdown::OwnMarkdown::read(&html, &url, &scope, &config.client).await);
        }

        if config.recursive {
            let is_start = norm_url(&url) == norm_url(&config.start_url);
            if home_page.as_ref().is_none_or(|h| is_start && !h.is_start) {
                home_page = Some(HomePage { url: url.clone(), html: html.clone(), is_start });
            } else if post_html.is_none() && has_text_link(&html) {
                post_html = Some(html.clone());
            }
        }

        // The page's own declared identity — same-host `<link
        // rel="canonical">` only (see `extract_canonical_url`). Read before
        // any of the more expensive extraction below, so a duplicate never
        // pays for a snapshot fetch or article extraction it will discard.
        let canonical = extract_canonical_url(&html, &url);

        if config.recursive {
            for link in extract_links(&html, &url) {
                if state.block_locale_alternate(&link, &sitemap.locale_alternates) {
                    continue;
                }
                if is_within_scope(&scope, &link) {
                    state.frontier.enqueue_linked_from(&url, link);
                }
            }
            // Manifest-declared pages (client-rendered viewers have no
            // server-side anchors to follow).
            for page in crate::vault::import::engine::discover_pages(&html, &url) {
                if state.block_locale_alternate(&page, &sitemap.locale_alternates) {
                    continue;
                }
                if is_within_scope(&scope, &page) {
                    state.frontier.enqueue_linked_from(&url, page);
                }
            }
        }

        // Rule 1 — see `Dedupe::is_duplicate_identity` for why this is
        // checked against identities already WRITTEN, never against an
        // unvisited target still sitting in the queue.
        if let Some(canon) = &canonical {
            if state.dedupe.is_duplicate_identity(&url, canon) {
                duplicates.insert(url.clone(), canon.clone());
                break 'page PageOutcome::Duplicate;
            }
        }

        // Client-rendered builders keep their content in a pre-rendered
        // snapshot the page's state JSON points at — one extra fetch, scoped
        // to the site's own account. Fetch failure just falls back to the
        // page's own DOM (generic scorer).
        let snapshot_html = match crate::vault::import::engine::snapshot_request(&html, &url) {
            Some(snapshot_url) => {
                let snapshot_host = host_of(&snapshot_url);
                state.pacer.wait(&snapshot_host).await;
                let snapshot_result = fetch_page(&snapshot_url, &config.client, None).await;
                observe_pace(&mut state.pacer, &snapshot_host, &snapshot_result);
                match snapshot_result {
                    Ok((s, _, _)) => Some(s),
                    // The page degrades to its own (often empty) DOM — loud,
                    // not silent: for a client-rendered viewer this loses
                    // the body.
                    Err(e) => {
                        log::warn!("import: snapshot fetch failed for {url}: {snapshot_url}: {e}");
                        None
                    }
                }
            }
            None => None,
        };
        let mut article = extract_article_with_snapshot(&html, snapshot_html.as_deref(), own_markdown.as_ref().and_then(|o| o.get(&url)), &url);
        if article.members_only { restricted_pages += 1; }
        let body_hash = hash_body(&article.markdown);

        // Rule 2, the fallback for a page with no canonical of its own —
        // see `Dedupe::is_duplicate_body`.
        if canonical.is_none() && state.dedupe.is_duplicate_body(&url, body_hash) {
            break 'page PageOutcome::Duplicate;
        }

        // The REMOTE cover URL, looked up in the asset map after the downloads
        // below; a cover whose download failed leaves `cover:` unset rather
        // than pointing at a file that never landed.
        // The start page is popped first, so it reads `site_image` unset.
        let cover_remote = super::metadata::cover_source(&article.metadata, &article.markdown, &url, site_image.as_deref());
        if norm_url(&url) == norm_url(&config.start_url) {
            site_image = article.metadata.og_image.clone();
            kinds.home_left_out = super::converter::links_left_out(&html, &article.markdown, &url);
        }

        let mut without_cards = (config.recursive && norm_url(&url) == norm_url(&config.start_url))
            .then(|| super::converter::extract_article_without_feed(&html, &url)).flatten();
        if let Some(rest) = &without_cards {
            article.media_urls.extend(rest.media_urls.iter().cloned());
        }

        let linked_files = linked_file_urls(&article.markdown, &url, &scope);
        // A picture is often linked as well as shown, so count each address once.
        let downloads: std::collections::HashSet<&String> =
            article.media_urls.iter().chain(&linked_files).filter(|u| !state.assets.is_settled(u)).collect();
        let mut progress = FileProgress::new(downloads.len());

        // The page goes in the folder now, its pictures at their live
        // addresses, and is written again once they are local.
        if config.recursive && !downloads.is_empty() {
            let title = article.metadata.title.clone();
            if let Some(note) = compose_note(&mut article, &HashMap::new(), None, &url, Some(&scope)) {
                first_writes.write(out_dir, &scope, &PendingPage::new(&url, &note)?, &pending, held)?;
            }
            article.metadata.title = title;
        }

        let images = pictures_in_order(&article.markdown, &article.media_urls);
        let media = MediaWriter {
            directory: &assets_dir, prefix: ASSETS_PREFIX,
            client: &config.client, referer: Some(&url),
        };
        media.download(&images, &mut state.assets, Some((&mut state.pacer, &mut progress))).await;

        // Files the page links to (a score, a document) get the same
        // treatment as its images: downloaded once into the assets folder,
        // the link pointed at the copy by `compose_note`.
        for file_url in linked_files {
            if !state.assets.is_settled(&file_url) {
                let result = media.linked(&file_url, &mut state.assets, &mut state.pacer, config.linked_file_max_bytes).await;
                progress.finished_one(state.pacer.current_interval(&host_of(&file_url)));
                match result {
                    Ok(Downloaded::Saved(_)) => state.tally.record_linked_file_downloaded(),
                    Ok(Downloaded::TooLarge) => {
                        log::warn!(
                            "import: linked file over {} MB, not downloaded and left as a remote link: {file_url}",
                            config.linked_file_max_bytes / (1024 * 1024)
                        );
                        state.tally.record_oversized_file();
                    }
                    Err(e) => {
                        log::warn!("import: linked file download failed, keeping remote URL: {file_url}: {e}");
                        state.tally.record_unreachable_file();
                    }
                }
            }
        }

        // Nothing extracted is a page failure, not a crawl failure: one
        // unparseable page in a hundred must not cost the other ninety-nine.
        let local = state.assets.local_map();
        let groups = without_cards.as_mut().and_then(|rest| {
            Some((compose_note(rest, &local, cover_remote.clone(), &url, Some(&scope))?, std::mem::take(&mut rest.groups)))
        });
        match compose_note(&mut article, &local, cover_remote, &url, Some(&scope)) {
            Some(note) => {
                // Record this page's identity so a later duplicate of it —
                // by canonical (rule 1) or by same-path body (rule 2) — is
                // caught. See `Dedupe::record_written`.
                state.dedupe.record_written(&url, canonical.as_deref(), body_hash);
                let page = PendingPage::new(&url, &note)?.with_groups(groups)?;
                kinds.note(&url, &article.metadata);
                PageOutcome::Written { page, widgets: article.widgets, sized_headings: article.sized_headings }
            }
            None => PageOutcome::Failed {
                kind: FailureKind::Incomplete,
                reason: "no article content found (unsupported page or empty body)".to_string(),
                no_content: true,
            },
        }
        };

        match outcome {
            PageOutcome::Written { page, widgets, sized_headings } => {
                pending.push(page);
                if config.recursive {
                    let (page, others) = pending.split_last().expect("a page was just pushed");
                    first_writes.write(out_dir, &scope, page, others, held)?;
                }
                state.tally.record_scraped();
                let page = url::Url::parse(&url).map_or_else(|_| url.clone(), |u| u.path().to_string());
                state.tally.record_widgets(&page, &widgets);
                state.tally.record_sized_headings(&page, &sized_headings);
                state.cap.record_progress(is_declared);
            }
            PageOutcome::Failed { kind, reason, no_content } => {
                log::warn!("import: not imported ({kind:?}): {url}: {reason}");
                state.tally.record_failure(PageFailure {
                    url: url.clone(), kind, reason, no_content,
                    linked_from: state.frontier.referrers_of(&url),
                    in_sitemap: is_declared,
                });
                state.cap.record_progress(is_declared);
            }
            // Never written as a `.md` file at all.
            PageOutcome::Skipped => {
                state.tally.record_skipped();
                state.cap.record_progress(is_declared);
            }
            // Also never written — its links were already harvested above.
            // Never counted against the cap regardless of provenance, same
            // as before this fix.
            PageOutcome::Duplicate => {
                state.tally.record_duplicate();
            }
            // Not reported as a lost page — the content it would have
            // pointed at is already on disk under its own path. Not counted
            // against the cap, same as `Duplicate`: this URL was never a
            // real additional page to begin with.
            PageOutcome::VariantFetchFailed => {
                state.tally.record_unreachable_variant();
            }
            // Not reported as a lost page — the fetch never even reached
            // the point of proving the URL wasn't a page; the extension
            // already did. Not counted against the cap, same as
            // `VariantFetchFailed`: this URL was never a real additional
            // page to begin with.
            PageOutcome::UnreachableFile => {
                state.tally.record_unreachable_file();
            }
            PageOutcome::LeftSite => {}
        }
    }

    let failures = state.tally.failures();
    let redirects = link_rewrites(left_site.clone(), &duplicates, &scope);
    // Before the settle: no network wait may fall between placing files and writing them.
    let sheets = match &home_page { Some(home) => design::fetch_sheets(home, &config.client, &mut state.pacer).await, None => HomeSheets::default() };
    let (own, kept_edited) = first_writes.settle(out_dir, held);
    let paths = OutputPaths::reserve_with(out_dir, &scope, &pending, held, &own)?;
    first_writes.place(out_dir, &paths, &own);
    // Only the folder's own home page lists the folder's pages.
    let home_posts = if paths.home() == Some("index.md") { kinds.place_posts(&mut pending, &paths, home_page.as_ref(), &sheets, &config.menu)? } else { HomePosts::AsItWas };
    let (written, _) = paths.write(out_dir, &pending, &redirects, config.recursive)?;
    crate::vault::import::items::add_changed_address_redirects(out_dir, url::Url::parse(&config.start_url).ok().as_ref(), &paths, &pending)?;
    let kept_pages = held.note(&pending, &paths);
    let kept_stubs = held.kept_stubs(&pending);
    let written_urls = paths.fresh(&pending);
    drop(pending);

    // The site's chrome is written first: the home note's title becomes the
    // site name, which is the name the pass below strips from every title.
    let mut chrome = match &home_page {
        Some(home) => {
            let capture = Capture {
                out_dir,
                client: &config.client,
                home,
                sheets: &sheets,
                keep_title: false,
                assets: Some(&state.assets),
                listed: match &home_posts { HomePosts::Listed(links) => Some(links), _ => None },
                post: post_html.as_deref(),
                written: &written_urls,
                menu: &config.menu,
                newsletter: false,
            };
            design::capture_site_chrome(&capture, &mut state.pacer).await?
        }
        None => ChromeSummary::default(),
    };

    // What only the finished crawl can decide: a folder written after its
    // index page, and the site name every title shares.
    // The address table already names each listing's final path.
    let files_of = |urls: &std::collections::HashSet<String>| -> std::collections::HashSet<String> {
        urls.iter().filter_map(|u| written_urls.get(u)).cloned().collect()
    };
    let home_written = written.iter().any(|path| Some(path.as_str()) == paths.home());
    let home_missing = if home_posts != HomePosts::AsItWas || !home_written { 0 } else { kinds.posts_the_home_page_lost() };
    let lists = (home_written && matches!(home_posts, HomePosts::Embedded | HomePosts::Listed(_))).then(|| super::finalize::HomeList {
        follows_the_page: matches!(home_posts, HomePosts::Listed(_)),
        archives: files_of(&kinds.archives),
        standing: files_of(&kinds.standing),
    });
    let unlisted_pages = super::finalize::finalize_written_pages(out_dir, &written, &files_of(&kinds.listings), paths.home(), lists.as_ref())?;
    super::design::lift_repeated_tail(out_dir, &written, &mut chrome)?;

    on_progress(ScrapeProgress {
        pages_scraped: written.len() + kept_pages,
        pages_total,
        pages_failed: state.tally.failed(),
        pages_broken: state.tally.broken(),
        current_url: None,
        complete: true,
    });

    // Discovered, in-scope URLs the cap left behind — see
    // `Frontier::remaining_unvisited_count`.
    let remaining_urls =
        if state.cap.capped() { state.frontier.remaining_unvisited_count() } else { 0 };

    let rate_limited_hosts: Vec<RateLimitedHost> = state
        .pacer
        .rate_limited_hosts()
        .into_iter()
        .map(|(host, interval)| RateLimitedHost { host, interval_ms: interval.as_millis() as u64 })
        .collect();

    let result = ScrapeResult {
        restricted_pages,
        success: true,
        total_pages: written.len(),
        kept_pages,
        failed_pages: state.tally.failed(),
        broken_pages: state.tally.broken(),
        failures,
        kept_stubs,
        kept_edited,
        skipped_pages: state.tally.skipped(),
        duplicate_pages: state.tally.duplicate(),
        unreachable_variants: state.tally.unreachable_variants(),
        unreachable_files: state.tally.unreachable_files(),
        left_by_redirect: left_site.len(),
        linked_files_downloaded: state.tally.linked_files_downloaded(),
        oversized_files: state.tally.oversized_files(),
        widget_carries: state.tally.widget_carries(),
        widget_gaps: state.tally.widget_gaps(),
        sized_headings: state.tally.sized_headings(),
        capped: state.cap.capped(),
        stopped,
        remaining_urls,
        sitemap_urls: sitemap.urls.len(),
        sitemap_truncated: sitemap.truncated,
        rate_limited_hosts,
        chrome,
        error: None,
    };
    Ok(Crawl { result, fetched: state.tally.scraped(), unlisted: lists.map_or(0, |lists| lists.archives.len()), unlisted_pages, home_missing, feed_kept_for: kinds.feed_kept_for, assets: std::mem::take(&mut state.assets), pacer: std::mem::take(&mut state.pacer) })
}

/// Links the writer rewrites besides the pages it wrote: those that left the
/// site, and those to an address serving a page already written, which point
/// at that page.
fn link_rewrites(mut left_site: HashMap<String, String>, duplicates: &HashMap<String, String>, scope: &UrlScope) -> HashMap<String, String> {
    left_site.extend(duplicates.iter().filter_map(|(url, page)| Some((norm_url(url)?, scope.path_on_site(page)?))));
    left_site
}

/// The page's pictures in document order with their alt text, then the
/// other media it queued (the cover, file embeds) sorted, so names are
/// claimed the same way on every import.
fn pictures_in_order(markdown: &str, media_urls: &std::collections::HashSet<String>) -> Vec<Picture> {
    let mut seen = std::collections::HashSet::new();
    let mut pictures: Vec<Picture> = super::converter::extract_images_in_markdown(markdown)
        .into_iter()
        .filter(|(url, _)| media_urls.contains(url) && seen.insert(url.clone()))
        .map(|(url, alt)| Picture { raw: url.clone(), url, alt })
        .collect();
    let mut rest: Vec<&String> = media_urls.iter().filter(|u| !seen.contains(*u)).collect();
    rest.sort();
    pictures.extend(rest.into_iter().map(|u| Picture::at(u)));
    pictures
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "failure_tests.rs"]
mod failure_tests;
