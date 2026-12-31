//! CLI entry point for `moss import`.
//!
//! Wires the existing scrape pipeline to a command-line front-end. No Tauri
//! runtime, no AppHandle — progress is printed to stderr.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::vault::import::{import_source_in, waiting_readers, ImportOptions, ImportResult, ImportSession};
use crate::vault::import::scrape::design::written_as_headings;
use crate::vault::import::scrape::run::{widget_kinds, PageGap, ScrapeProgress, ScrapeResult};
use crate::vault::import::scrape::service::DEFAULT_MAX_PAGES;
use crate::vault::import::source::is_remote_url;
use crate::vault::import::widgets::grouped_kinds;

/// Top-level dispatcher for `moss import …`. Returns a process exit code.
pub fn run(args: &[String]) -> i32 {
    if let Some(code) = super::import_folder::dispatch(args) {
        return code;
    }
    let parsed = match parse_args(args) {
        Ok(p) => p,
        Err(msg) => {
            eprintln!("{}", msg);
            print_usage();
            return 1;
        }
    };

    let folder = match resolve_folder(parsed.folder.as_deref()) {
        Ok(p) => p,
        Err(msg) => {
            eprintln!("error: {}", msg);
            return 1;
        }
    };

    let urls = match collect_urls(&parsed) {
        Ok(u) => u,
        Err(msg) => {
            eprintln!("error: {}", msg);
            return 1;
        }
    };

    if urls.is_empty() {
        eprintln!("error: no URLs to import");
        print_usage();
        return 1;
    }

    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: failed to start runtime: {}", e);
            return 1;
        }
    };

    let mut totals = ImportTotals::default();
    let mut session = ImportSession::default();

    for url in &urls {
        eprintln!("→ {}", redact_query(url));
        let options = ImportOptions {
            recursive: parsed.recursive,
            private_members_dir: parsed.members_dir.as_ref().map(PathBuf::from),
            export: parsed.export.as_ref().map(PathBuf::from),
            // The typed address is the person's own site; a --list file's lines are not.
            own_site: (parsed.url.as_deref() == Some(url.as_str()) && is_remote_url(url)).then(|| url.clone()),
            table: parsed.table.clone(),
            ..Default::default()
        };
        let app_data = crate::infra::app_data::AppRoots::running().map(|roots| roots.roaming);
        let result = runtime.block_on(import_keeping_readers(&mut session, url, &folder, options, app_data.as_deref())).map(|(result, readers)| {
            for line in result.report.iter().chain(&readers) { eprintln!("  ↳ {line}"); }
            result.scrape
        });

        match result {
            Ok(res) => {
                eprintln!(
                    "  ✓ {} page(s) imported{}, {} not imported, {} broken on the source site, {} skipped (non-HTML), {} duplicate(s) skipped",
                    res.total_pages, noted(res.kept_pages, "already in the folder"), res.failed_pages, res.broken_pages, res.skipped_pages, res.duplicate_pages
                );
                for line in failure_lines(&res, &folder) {
                    eprintln!("{line}");
                }
                // A failed fetch of a query-string variant of a page already
                // imported is neither `failed_pages` (the content isn't
                // missing) nor `duplicate_pages` (it was never confirmed a
                // duplicate, just presumed one from its path) — said on its
                // own line so it doesn't inflate either count silently.
                if res.unreachable_variants > 0 {
                    eprintln!(
                        "  ↳ {} variant(s) of an already-imported page could not be \
                         reached (not written as a page; the content is already imported)",
                        res.unreachable_variants
                    );
                }
                // A failed fetch of a linked PDF/image/archive/etc. is
                // neither `failed_pages` (it was never a page) nor
                // `skipped_pages` (that fetch never came back, so nothing
                // was actually sniffed) — said on its own line for the same
                // reason as the variant count above.
                if res.unreachable_files > 0 {
                    eprintln!(
                        "  ↳ {} linked file(s) (PDF, image, archive, etc.) could not be \
                         reached and were not written as pages",
                        res.unreachable_files
                    );
                }
                if res.left_by_redirect > 0 {
                    eprintln!(
                        "  ↳ {} link(s) left the site by redirect and were not imported",
                        res.left_by_redirect
                    );
                }
                if res.linked_files_downloaded > 0 {
                    eprintln!(
                        "  ↳ {} linked file(s) downloaded into assets/imported",
                        res.linked_files_downloaded
                    );
                }
                if res.oversized_files > 0 {
                    eprintln!(
                        "  ↳ {} linked file(s) over the size limit were not downloaded; their links still point at the original",
                        res.oversized_files
                    );
                }
                // Widgets a static site cannot run: say what was kept as a
                // link and what had no static form (each of those also
                // logged by page and kind).
                let (carried, dropped) = (widget_kinds(&res.widget_carries), widget_kinds(&res.widget_gaps));
                if carried > 0 || dropped > 0 {
                    eprintln!(
                        "  ↳ {} widget(s) carried to their hosted page, {} with no static form",
                        carried, dropped
                    );
                }
                let sized = sized_heading_count(&res.sized_headings);
                if sized > 0 {
                    eprintln!("  ↳ {sized} block(s) read as headings by size");
                }
                if let Some(line) = res.chrome.line() {
                    eprintln!("  ↳ {line}");
                }
                for residual in &res.chrome.residuals {
                    eprintln!("  ↳ design not carried: {residual}");
                }
                // Silent when the site declared no sitemap at all — the
                // ordinary case, and the one this line must not clutter.
                if res.sitemap_urls > 0 {
                    eprintln!(
                        "  ↳ {} page(s) came from the site's own sitemap (imported regardless \
                         of the page cap)",
                        res.sitemap_urls
                    );
                }
                if res.sitemap_truncated {
                    eprintln!(
                        "  ⚠ the sitemap itself declared more than {} URLs and was truncated — \
                         some declared pages may be missing.",
                        crate::vault::import::scrape::sitemap::MAX_SITEMAP_URLS
                    );
                }
                // A capped crawl is incomplete even when every page it did
                // reach succeeded — real pages were left out, and before
                // this fix the only signal was the exit code below. Say so
                // plainly, with how many were left and how to get them.
                // `-r` is deliberately left off that follow-up command: with
                // `--list`, `-r` makes every listed URL its own fresh,
                // separately-capped crawl rather than just fetching it, so
                // it does not pick up "the rest" — it can re-walk pages
                // already imported and hit the cap again per URL.
                if res.capped {
                    eprintln!(
                        "  ⚠ stopped at the {}-page cap — {} more in-scope page(s) were \
                         found but not imported. Run `moss import --list <file> {}` (leave \
                         off -r, which would re-crawl each listed URL instead of just \
                         fetching it) with the missing URLs one per line to pick up the rest.",
                        DEFAULT_MAX_PAGES,
                        res.remaining_urls,
                        folder.display(),
                    );
                }
                // One line per host this crawl's own pacing had to slow
                // down for after a 429/503 — silent, like every other line
                // here, when nothing engaged it.
                for host in &res.rate_limited_hosts {
                    eprintln!(
                        "  ⚠ slowed to 1 request/{:.1}s for {} after rate limiting",
                        host.interval_ms as f64 / 1000.0,
                        host.host
                    );
                }
                totals.record(&res);
            }
            Err(e) => {
                eprintln!("  ✗ {}", e);
                totals.hard_errors += 1;
            }
        }
    }

    // One line per page that lost a widget the importer cannot run, before
    // the closing line.
    for line in widget_gap_lines(&totals.widget_carries, "carried").into_iter().chain(widget_gap_lines(&totals.widget_gaps, "not carried")) {
        eprintln!("{line}");
    }

    // One line per page with a block read by its size, those left as text too.
    for gap in &totals.sized_headings {
        eprintln!("  ↳ {}: {}", gap.page, gap.kinds.join("; "));
    }

    eprintln!(
        "Done: {} page(s) imported into {}{} ({} not imported, {} broken on the source site, {} skipped as non-HTML, {} duplicate(s) skipped{}{}{}{}{}{}{}{})",
        totals.pages,
        folder.display(),
        noted(totals.kept_pages, "already in the folder"),
        totals.failed_pages,
        totals.broken_pages,
        totals.skipped_pages,
        totals.duplicate_pages,
        noted(totals.unreachable_variants, "variant(s) unreachable"),
        noted(totals.unreachable_files, "linked file(s) unreachable"),
        noted(totals.left_by_redirect, "link(s) left the site by redirect"),
        noted(totals.linked_files_downloaded, "linked file(s) downloaded"),
        noted(totals.oversized_files, "oversized linked file(s) not downloaded"),
        if totals.widgets_carried() > 0 || totals.widgets_dropped() > 0 {
            format!(
                ", {} widget(s) carried to their hosted page, {} with no static form",
                totals.widgets_carried(),
                totals.widgets_dropped()
            )
        } else {
            String::new()
        },
        noted(sized_heading_count(&totals.sized_headings), "block(s) read as headings by size"),
        noted(totals.capped_leftovers, "left unimported by the page cap"),
    );

    totals.exit_code()
}

/// How many addresses of each kind the summary names before pointing at the report.
const NAMED_FAILURES: usize = 5;

/// The addresses that did not import, a few of each kind, then where the
/// report lists them all with the pages that link to them.
fn failure_lines(res: &ScrapeResult, folder: &std::path::Path) -> Vec<String> {
    use crate::vault::import::scrape::failures::FailureKind;
    let mut lines = Vec::new();
    for (kind, what) in [(FailureKind::SourceBroken, "broken on the source site"), (FailureKind::Incomplete, "not imported, try again")] {
        let of_kind: Vec<_> = res.failures.iter().filter(|f| f.kind == kind).collect();
        for failure in of_kind.iter().take(NAMED_FAILURES) {
            lines.push(format!("  ↳ {what}: {}", failure.url));
        }
        if of_kind.len() > NAMED_FAILURES {
            lines.push(format!("  ↳ and {} more {what}", of_kind.len() - NAMED_FAILURES));
        }
    }
    if !res.failures.is_empty() || !res.kept_stubs.is_empty() {
        lines.push(format!("  ↳ report: {}", folder.join(".moss/data/import/report.md").display()));
    }
    lines
}

/// Blocks across `gaps` that were written as headings.
fn sized_heading_count(gaps: &[PageGap]) -> usize {
    gaps.iter().map(|g| written_as_headings(&g.kinds)).sum()
}

/// A count for a summary line, left out when it is zero.
fn noted(count: usize, what: &str) -> String {
    if count > 0 { format!(", {count} {what}") } else { String::new() }
}

/// The summary's widget lines: one per page that lost a widget, then a count
/// of the pages past the cap, so a site built from script widgets stays readable.
fn widget_gap_lines(gaps: &[PageGap], what: &str) -> Vec<String> {
    const CAP: usize = 20;
    let mut lines: Vec<String> = gaps
        .iter()
        .take(CAP)
        .map(|g| format!("  ↳ {}: {what}: {}", g.page, grouped_kinds(&g.kinds).join(", ")))
        .collect();
    if gaps.len() > CAP {
        lines.push(format!("  ↳ and {} more page(s) with widgets {what}", gaps.len() - CAP));
    }
    lines
}

/// Imports one source. Once it has ended, the readers a local export carries
/// become the waiting list of the site in `folder`, the one the app keeps when
/// it opens the same file. With `--members-dir`, a list already waiting or no
/// private storage, their files stay where the lines say.
async fn import_keeping_readers(
    session: &mut ImportSession, source: &str, folder: &Path, mut options: ImportOptions, app_data: Option<&Path>,
) -> Result<(ImportResult, Vec<String>), String> {
    // Where the list has no place, the engine keeps the files or says why it cannot.
    let staged = app_data.filter(|_| waiting_readers::PRIVATE_STORAGE && options.private_members_dir.is_none() && !is_remote_url(source))
        .and_then(|data| Some((data, waiting_readers::staging(data, folder).ok()?)));
    if let Some((_, staged)) = &staged { options.private_members_dir = Some(staged.clone()); }
    let result = import_source_in(session, source, folder, options, &print_progress).await;
    let files = result.as_ref().ok().and_then(|result| result.subscribers.as_ref()).map(|handoff| &handoff.files);
    let mut lines = Vec::new();
    if let Some((data, staged)) = staged {
        if files.is_none() {
            let _ = fs::remove_dir_all(&staged);
        } else {
            match waiting_readers::put_in_place(data, folder, &staged) {
                Ok(()) => {
                    lines.push(format!("The export's readers are waiting for {}. After the first publish, open that folder in the moss app and press Add to subscribers in its settings, under Email Newsletter ▸ Subscribers.", folder.display()));
                    return Ok((result?, lines));
                }
                Err(why) => lines.push(why),
            }
        }
    }
    lines.extend(files.into_iter().flatten().map(|path| format!("Reader list retained privately: {}", path.display())));
    Ok((result?, lines))
}

/// Running counts across every URL passed to one `moss import` invocation.
/// A recursive crawl can hit the page cap independently for each URL, and a
/// URL can fail to fetch at all before any `ScrapeResult` exists — folding
/// both into one struct is what lets the exit code below be a single
/// derivation instead of an `any_failed` flag set from three different arms.
#[derive(Debug, Default)]
struct ImportTotals {
    pages: usize,
    kept_pages: usize,
    failed_pages: usize,
    broken_pages: usize,
    skipped_pages: usize,
    duplicate_pages: usize,
    unreachable_variants: usize,
    unreachable_files: usize,
    left_by_redirect: usize,
    linked_files_downloaded: usize,
    oversized_files: usize,
    /// Pages that kept widgets in a static form, across every URL.
    widget_carries: Vec<PageGap>,
    /// Pages that lost widgets with no static form, across every URL.
    widget_gaps: Vec<PageGap>,
    /// Pages with blocks read as headings by font size, across every URL.
    sized_headings: Vec<PageGap>,
    capped_leftovers: usize,
    hard_errors: usize,
}

impl ImportTotals {
    fn record(&mut self, res: &ScrapeResult) {
        self.pages += res.total_pages;
        self.kept_pages += res.kept_pages;
        self.failed_pages += res.failed_pages;
        self.broken_pages += res.broken_pages;
        self.skipped_pages += res.skipped_pages;
        self.duplicate_pages += res.duplicate_pages;
        self.unreachable_variants += res.unreachable_variants;
        self.unreachable_files += res.unreachable_files;
        self.left_by_redirect += res.left_by_redirect;
        self.linked_files_downloaded += res.linked_files_downloaded;
        self.oversized_files += res.oversized_files;
        self.widget_carries.extend(res.widget_carries.iter().cloned());
        self.widget_gaps.extend(res.widget_gaps.iter().cloned());
        self.sized_headings.extend(res.sized_headings.iter().cloned());
        if res.capped {
            self.capped_leftovers += res.remaining_urls;
        }
    }

    fn widgets_carried(&self) -> usize {
        widget_kinds(&self.widget_carries)
    }

    fn widgets_dropped(&self) -> usize {
        widget_kinds(&self.widget_gaps)
    }

    /// Pages the source serves broken do not make an import partial, unless
    /// they are all it found.
    fn any_failed(&self) -> bool {
        let nothing_imported = self.pages + self.kept_pages == 0;
        self.failed_pages > 0 || self.capped_leftovers > 0 || self.hard_errors > 0 || (nothing_imported && self.broken_pages > 0)
    }

    fn exit_code(&self) -> i32 {
        match (self.any_failed(), self.pages + self.kept_pages) {
            (true, 0) => 1,
            (true, _) => 2,
            (false, _) => 0,
        }
    }
}

#[derive(Debug, Default)]
struct ParsedArgs {
    url: Option<String>,
    folder: Option<String>,
    list_file: Option<String>,
    members_dir: Option<String>,
    /// A WordPress export added to the address.
    export: Option<String>,
    recursive: bool,
    /// A table's title and key columns.
    table: crate::vault::import::TableColumns,
}

fn parse_args(args: &[String]) -> Result<ParsedArgs, String> {
    let mut out = ParsedArgs::default();
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--members-dir" => {
                i += 1;
                out.members_dir = Some(args.get(i).ok_or("--members-dir requires a private directory")?.clone());
            }
            "--export" => {
                i += 1;
                out.export = Some(args.get(i).ok_or("--export requires a WordPress export file")?.clone());
            }
            "--title" | "--key" => {
                i += 1;
                let column = Some(args.get(i).ok_or_else(|| format!("{a} requires a column name"))?.clone());
                if a == "--title" { out.table.title = column } else { out.table.key = column }
            }
            "--list" => {
                i += 1;
                if i >= args.len() {
                    return Err("--list requires a file path".to_string());
                }
                out.list_file = Some(args[i].clone());
            }
            s if s.starts_with("--list=") => {
                out.list_file = Some(s.strip_prefix("--list=").unwrap_or(s).to_string());
            }
            "-r" | "--recursive" => {
                out.recursive = true;
            }
            "-h" | "--help" => {
                print_usage();
                std::process::exit(0);
            }
            // A `-`-prefixed argument is a flag, never a URL or a folder.
            // Without this arm `--bogus-flag <url>` fell into the positional
            // slots and the error read `folder does not exist: <url>` — the
            // "your argument is wrong" failure `cli::commands::help_for`
            // documents the repo already fixed for six other verbs.
            s if s.starts_with('-') && s != "-" => {
                return Err(format!("unknown option: {}", s));
            }
            _ => positional.push(a.clone()),
        }
        i += 1;
    }

    if out.list_file.is_some() && out.export.is_some() {
        return Err("--export adds one export to one address, not to a --list".to_string());
    }
    match (positional.len(), out.list_file.is_some()) {
        (0, false) => return Err("missing URL".to_string()),
        (0, true) => {}
        (1, false) => {
            out.url = Some(positional.remove(0));
        }
        (1, true) => {
            out.folder = Some(positional.remove(0));
        }
        (2, false) => {
            out.url = Some(positional.remove(0));
            out.folder = Some(positional.remove(0));
        }
        (2, true) => {
            return Err("with --list, pass at most one positional argument (the folder)".to_string());
        }
        _ => return Err("too many positional arguments".to_string()),
    }

    Ok(out)
}

fn resolve_folder(arg: Option<&str>) -> Result<PathBuf, String> {
    let folder = match arg {
        Some(p) => PathBuf::from(p),
        None => std::env::current_dir()
            .map_err(|e| format!("could not determine current directory: {}", e))?,
    };
    // A target the caller named but that is not there yet is created, parents
    // included: an agent running `moss import <url> <new-folder>` should not
    // need a separate `mkdir`. Only an explicit argument is created; the
    // current directory always exists.
    if arg.is_some() && !folder.exists() {
        std::fs::create_dir_all(&folder)
            .map_err(|e| format!("could not create folder {}: {}", folder.display(), e))?;
    }
    if !folder.exists() {
        return Err(format!("folder does not exist: {}", folder.display()));
    }
    if !folder.is_dir() {
        return Err(format!("not a directory: {}", folder.display()));
    }
    // `vault::paths` owns normalization; the exists/is_dir checks above are this
    // command's UX contract and stay here.
    Ok(crate::vault::paths::resolve_input(&folder))
}

fn collect_urls(parsed: &ParsedArgs) -> Result<Vec<String>, String> {
    let mut urls: Vec<String> = Vec::new();

    if let Some(single) = &parsed.url {
        urls.push(single.clone());
    }

    if let Some(list_path) = &parsed.list_file {
        let body = fs::read_to_string(list_path)
            .map_err(|e| format!("cannot read --list file {}: {}", list_path, e))?;
        for line in body.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            urls.push(trimmed.to_string());
        }
    }

    Ok(urls)
}

fn print_progress(p: ScrapeProgress) {
    if p.complete {
        return;
    }
    if let Some(url) = &p.current_url {
        let _ = writeln!(
            io::stderr(),
            "    [{}] {}",
            p.pages_scraped + p.pages_failed + p.pages_broken + 1,
            redact_query(url)
        );
    }
}

/// Strip the query string from a URL before logging — share tokens
/// (`?utm_*`, `?token=…`) and unlisted-share params can leak via a tailed
/// log or pasted bug report. Falls back to the raw URL if parsing fails.
fn redact_query(url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(url) else {
        return url.to_string();
    };
    if parsed.query().is_none() {
        return url.to_string();
    }
    parsed.set_query(None);
    let s = parsed.to_string();
    format!("{} (query redacted)", s.trim_end_matches('?'))
}

fn print_usage() {
    eprintln!("Usage: moss import <url|file> [<folder>] [-r|--recursive]");
    eprintln!("       moss import <address> <folder> --export <export.xml>");
    eprintln!("       moss import <table.csv|.tsv|address> <folder> [--title <column>] [--key <column>]");
    eprintln!("       moss import --list <file> [<folder>] [-r|--recursive]");
    eprintln!("       moss import <folder> [--with <derivation-id>]");
    eprintln!("       moss import --status [<site>] [--json]");
    eprintln!();
    eprintln!("Imports your own content — published on the web or saved as a file —");
    eprintln!("as markdown into <folder> (default: current directory).");
    eprintln!();
    eprintln!("Ghost export folders and All data zips bring posts, tags and restricted text.");
    eprintln!("A WordPress export (Tools → Export → All content) brings drafts, private pages,");
    eprintln!("custom post types, dates, terms, the menu and the media library. moss crawls the");
    eprintln!("site it names first, so published pages keep the body visitors see; --export adds");
    eprintln!("an export to an address.");
    eprintln!("A table (CSV or TSV, a file or a spreadsheet's CSV export address) becomes one page");
    eprintln!("per row: --title names the column for the title (default the first), and every");
    eprintln!("other column becomes a field. Importing it again updates the pages by --key");
    eprintln!("(default the title) and keeps their text.");
    eprintln!("A Ghost export's readers wait in the moss app, to be added once the site is published.");
    eprintln!("--members-dir keeps the reader files in a private directory of yours instead.");
    eprintln!("A URL (http/https) is fetched and distilled with a defuddle-based");
    eprintln!("extractor; metadata is read from schema.org, OpenGraph, and <html lang>.");
    eprintln!("A local .mhtml/.mht web-archive (\"Save Page As\") or .html file is parsed");
    eprintln!("offline, with embedded images written alongside the note — useful for");
    eprintln!("login-gated or JS-heavy pages a plain fetch can't reach.");
    eprintln!();
    eprintln!("By default imports only the URL given. Pass --recursive (-r) to walk");
    eprintln!("every in-scope page (same host + path prefix), up to {} pages. Before", DEFAULT_MAX_PAGES);
    eprintln!("walking links, -r also reads the site's own sitemap (from robots.txt's");
    eprintln!("`Sitemap:` line, else /sitemap.xml): every page it declares is imported");
    eprintln!("regardless of the page cap, which only limits link-discovered extras. If");
    eprintln!("more link-discovered pages are found than the cap allows, the crawl stops");
    eprintln!("there; the summary says how many were left, and you can pass the missing");
    eprintln!("URLs to `--list` (without -r — each listed URL is fetched directly, not");
    eprintln!("re-crawled) to pick up the rest.");
    eprintln!("A non-HTML response found while crawling (a PDF, an image, a feed, a");
    eprintln!("calendar file, ...) is skipped, never written as a page. A page whose own");
    eprintln!("canonical URL (or, lacking one, its extracted body) already matches a page");
    eprintln!("already imported — a lightbox, listing-filter, or calendar-export variant");
    eprintln!("of the same page — is a duplicate: also never written, and does not count");
    eprintln!("against the page cap. On filename collisions between two distinct pages,");
    eprintln!("the new file is renamed `name 2.md`, `name 3.md`, etc.");
    eprintln!();
    eprintln!("A `429 Too Many Requests` (or a `503` naming a Retry-After) is retried —");
    eprintln!("honoring the host's own Retry-After wait when it sent one, else a short");
    eprintln!("backoff — for a bounded number of attempts before giving up. If the URL");
    eprintln!("that never came back is a variant of a page already imported (same path,");
    eprintln!("different query string), it is counted as \"variant(s) unreachable\"");
    eprintln!("instead of being reported; a genuinely new page that never came back is");
    eprintln!("listed as \"not imported\" — unless its own extension already names a");
    eprintln!("non-HTML file (a PDF, an image, ...), in which case it is counted as");
    eprintln!("\"linked file(s) unreachable\" instead, same as a non-HTML response that");
    eprintln!("was actually fetched.");
    eprintln!();
    eprintln!("No page is written for an address that did not import. One the source");
    eprintln!("site itself serves broken (404, 410, a redirect loop) is listed in the");
    eprintln!("report, `.moss/data/import/report.md`, with the pages that link to it, and");
    eprintln!("links to it stay pointing where the source pointed. One the import could");
    eprintln!("not finish (still refused after retries, a failed connection, a page with");
    eprintln!("no content found) is listed there to try again.");
    eprintln!();
    eprintln!("{}", super::import_folder::USAGE);
    eprintln!();
    eprintln!("The vault copy is canonical; the source URL is recorded in `origin`");
    eprintln!("frontmatter as provenance, not as a claim that the content also lives");
    eprintln!("there. Import is for content you have the right to republish.");
    eprintln!();
    eprintln!("Exit codes: 0 every page the site serves was imported (addresses the site");
    eprintln!("itself serves broken are reported and do not change it); 1 nothing was");
    eprintln!("imported at all; 2 partial — some pages could not be imported, or a");
    eprintln!("recursive crawl was stopped early by the page cap (a skipped non-HTML");
    eprintln!("response alone does not cause exit 2).");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn is_remote_url_distinguishes_urls_from_local_paths() {
        assert!(is_remote_url("https://book.douban.com/review/1234567/"));
        assert!(is_remote_url("http://example.com"));
        assert!(is_remote_url("  HTTPS://Example.com  "));
        assert!(!is_remote_url("/Users/me/Downloads/note.mhtml"));
        assert!(!is_remote_url("relative/page.html"));
        assert!(!is_remote_url("file:///Users/me/note.mhtml"));
    }

    #[test]
    fn parses_single_url_no_folder() {
        let p = parse_args(&s(&["https://example.com/"])).unwrap();
        assert_eq!(p.url.as_deref(), Some("https://example.com/"));
        assert!(p.folder.is_none());
        assert!(p.list_file.is_none());
    }

    #[test]
    fn parses_url_and_folder() {
        let p = parse_args(&s(&["https://example.com/", "/tmp/out"])).unwrap();
        assert_eq!(p.url.as_deref(), Some("https://example.com/"));
        assert_eq!(p.folder.as_deref(), Some("/tmp/out"));
    }

    #[test]
    fn parses_list_long_flag() {
        let p = parse_args(&s(&["--list", "urls.txt"])).unwrap();
        assert_eq!(p.list_file.as_deref(), Some("urls.txt"));
        assert!(p.url.is_none());
    }

    #[test]
    fn parses_list_with_folder() {
        let p = parse_args(&s(&["--list", "urls.txt", "/tmp/out"])).unwrap();
        assert_eq!(p.list_file.as_deref(), Some("urls.txt"));
        assert_eq!(p.folder.as_deref(), Some("/tmp/out"));
    }

    #[test]
    fn parses_list_equals_form() {
        let p = parse_args(&s(&["--list=urls.txt"])).unwrap();
        assert_eq!(p.list_file.as_deref(), Some("urls.txt"));
    }

    #[test]
    fn rejects_no_args() {
        assert!(parse_args(&s(&[])).is_err());
    }

    #[test]
    fn rejects_too_many_positional() {
        assert!(parse_args(&s(&["a", "b", "c"])).is_err());
    }

    #[test]
    fn a_failure_beside_pages_the_folder_already_had_is_partial_and_the_summary_names_them() {
        let mut totals = ImportTotals::default();
        totals.record(&ScrapeResult { success: true, kept_pages: 3, failed_pages: 1, ..Default::default() });
        assert_eq!(totals.exit_code(), 2);
        assert_eq!(noted(totals.kept_pages, "already in the folder"), ", 3 already in the folder");
        assert_eq!(noted(0, "already in the folder"), "");
    }

    #[test]
    fn pages_the_source_serves_broken_leave_the_exit_code_alone_unless_they_are_all_there_was() {
        let mut totals = ImportTotals::default();
        totals.record(&ScrapeResult { success: true, total_pages: 4, broken_pages: 2, ..Default::default() });
        assert_eq!(totals.exit_code(), 0);
        let mut nothing = ImportTotals::default();
        nothing.record(&ScrapeResult { success: true, broken_pages: 1, ..Default::default() });
        assert_eq!(nothing.exit_code(), 1);
    }

    #[test]
    fn the_summary_names_a_few_addresses_of_each_kind_and_the_report() {
        use crate::vault::import::scrape::failures::{FailureKind, PageFailure};
        let failure = |n: usize, kind| PageFailure { url: format!("https://a.test/{n}/"), kind, reason: "x".into(), linked_from: Vec::new(), in_sitemap: false, no_content: false };
        let mut res = ScrapeResult::default();
        res.failures = (0..7).map(|n| failure(n, FailureKind::SourceBroken)).chain([failure(9, FailureKind::Incomplete)]).collect();
        let lines = failure_lines(&res, std::path::Path::new("/site"));
        assert_eq!(lines.iter().filter(|l| l.contains("broken on the source site: ")).count(), NAMED_FAILURES);
        assert!(lines.contains(&"  ↳ and 2 more broken on the source site".to_string()), "{lines:?}");
        assert!(lines.contains(&"  ↳ not imported, try again: https://a.test/9/".to_string()), "{lines:?}");
        assert_eq!(lines.last().unwrap(), "  ↳ report: /site/.moss/data/import/report.md");
        assert!(failure_lines(&ScrapeResult::default(), std::path::Path::new("/site")).is_empty());
    }

    #[test]
    fn rejects_url_with_list() {
        assert!(parse_args(&s(&["https://x.example/", "--list", "u.txt", "/tmp"])).is_err());
    }

    #[test]
    fn collect_urls_from_list_skips_blanks_and_comments() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("urls.txt");
        std::fs::write(
            &p,
            "https://a.example/\n\n# a comment\nhttps://b.example/post\n  \n",
        )
        .unwrap();

        let parsed = ParsedArgs { list_file: Some(p.to_string_lossy().to_string()), ..Default::default() };
        let urls = collect_urls(&parsed).unwrap();
        assert_eq!(
            urls,
            vec![
                "https://a.example/".to_string(),
                "https://b.example/post".to_string(),
            ]
        );
    }

    /// The `-`-prefixed arm. Without it `--bogus <url>` fell into a positional
    /// slot and the error read `folder does not exist: <url>`.
    #[test]
    fn an_unknown_option_is_refused_rather_than_read_as_a_path() {
        let args = ["--bogus".to_string(), "https://x.example/".to_string()];
        let err = parse_args(&args).expect_err("an unknown option must not parse");
        assert!(err.contains("--bogus"), "the message must name it: {err}");
    }

    #[test]
    fn a_missing_target_folder_is_created_with_its_parents() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("new").join("site");
        let resolved = resolve_folder(target.to_str()).expect("a missing folder is created");
        assert!(target.is_dir());
        assert!(resolved.ends_with("site"));
    }

    #[test]
    fn widget_gap_lines_name_twenty_pages_then_count_the_rest() {
        let gaps: Vec<PageGap> = (0..25)
            .map(|i| PageGap { page: format!("/p{i}/"), kinds: vec!["contact form".into()] })
            .collect();
        let lines = widget_gap_lines(&gaps, "not carried");
        assert_eq!(lines.len(), 21);
        assert_eq!(lines[0], "  ↳ /p0/: not carried: contact form");
        assert_eq!(lines[19], "  ↳ /p19/: not carried: contact form");
        assert_eq!(lines[20], "  ↳ and 5 more page(s) with widgets not carried");
    }

    #[test]
    fn widget_gap_lines_fold_a_repeated_kind_with_its_count() {
        let kinds = vec!["script widget demo-row".into(), "script widget demo-row".into(), "script widget demo-row".into(), "script widget donate-widget".into()];
        let gaps = vec![PageGap { page: "/".into(), kinds }];
        assert_eq!(widget_gap_lines(&gaps, "not carried"), ["  ↳ /: not carried: script widget demo-row (×3), script widget donate-widget"]);
    }

    #[test]
    fn widget_gap_lines_name_a_carried_widget_with_its_page() {
        let gaps = vec![PageGap { page: "/about/".into(), kinds: vec!["newsletter signup as a link (switch it to :::subscribe once the list is in moss)".into()] }];
        assert_eq!(widget_gap_lines(&gaps, "carried"), ["  ↳ /about/: carried: newsletter signup as a link (switch it to :::subscribe once the list is in moss)"]);
    }
}
