//! Full-text search index generation (Pagefind, embedded as a library).
//!
//! moss embeds the [`pagefind`] crate rather than shelling out to the CLI or
//! shipping a whole-index-in-one-file client library. Pagefind indexes
//! *already-rendered HTML* and writes a sharded, WASM-backed static bundle;
//! the browser fetches only the chunks a query touches. No server, no API
//! key — the CDN serving the site stays the only server.
//!
//! # Where this runs
//!
//! **Nowhere in the build.** This module is the pure indexing engine: hand it a
//! directory of rendered HTML, get a bundle back. Scheduling, publication and
//! manifest registration live in its sibling [`search_lane`], which owns the
//! whole of the adopt-don't-await contract.
//!
//! Pagefind is the archetypal **generation-free** worker: its output is a pure
//! function of the emitted page set, referenced by a fixed URL, and its cost
//! scales with *corpus size* rather than *delta size*: one edit re-indexes
//! every page. A save must not wait for it while holding the stage-write lock
//! the next save needs.
//!
//! [`search_lane`]: super::search_lane
//!
//! # Gating
//!
//! One switch: `[site].search` in the project's `.moss/config.toml` — the
//! per-site Services-tab toggle, absent key = off. Resolved once at the
//! `SiteConfig` construction site in `build/pipeline.rs` into
//! `LayoutConfig::assets.search` and read by both the nav button and the
//! lane. (Search graduated out of `experimental.preview_features`
//! 2026-08-31.)
//!
//! There is deliberately no second, mode-dependent switch. There used to be —
//! `site_url.is_deployed()` — and it meant an author who enabled search saw
//! nothing in preview at all. It was deleted rather than replaced with a
//! preview-mode bit, because build output is mode-independent by design; see
//! `render/blocking.rs`'s `has_search`.
//!
//! # Chinese segmentation
//!
//! Pagefind's plain indexer splits text on whitespace, so a run of Han
//! characters ("這是一段文字") indexes as one giant token and Chinese queries
//! match almost nothing — unacceptable given 河灣 (riverbend-review), the
//! feature's validation target, is majority-Chinese-content.
//!
//! Pagefind's own answer is its `extended` feature (charabia → lindera). moss
//! does not use it: it cost +48.1 MB of release binary and pulled a second
//! reqwest/hyper-util/rustls stack plus a dozen duplicate crate trees into a
//! repo whose dependency rule is "no duplicate stacks" (see the comment above
//! the `pagefind` line in `Cargo.toml`).
//!
//! Instead moss segments the text itself before Pagefind ever sees it, the
//! same trick `vitepress-plugin-pagefind` uses (it pre-segments with the
//! browser's `Intl.Segmenter`): [`segment_html`] rewrites every text node,
//! replacing each run of Han characters with its words joined by spaces.
//! Pagefind then indexes ordinary whitespace-delimited words.
//!
//! The words come from ICU's dictionary segmenter, the dictionary behind
//! `Intl.Segmenter` in browsers, because Pagefind's search script splits the
//! reader's query with `Intl.Segmenter` and prefix-matches each piece. An
//! index split by another dictionary misses pages: one that keeps 酷兒性 as
//! a word leaves the query 酷兒, split into 酷 and 兒, no word starting
//! with 兒 on that page.
//!
//! The segmented HTML is handed to Pagefind in memory; `site_dir` is the real
//! build output that gets deployed and is never written to.
//!
//! Scope: Han runs only. Japanese kana and Hangul are left untouched. Latin/ASCII text is
//! byte-for-byte unchanged. `<script>`, `<style>`, `<code>` and `<pre>` are
//! skipped so code samples and URLs are not corrupted.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use crate::infra::packs::{self, Pack};
use icu_provider_blob::BlobDataProvider;
use icu_segmenter::{options::WordBreakOptions, WordSegmenter, WordSegmenterBorrowed};
use lol_html::html_content::ContentType;
use lol_html::{element, text, HtmlRewriter, Settings};
use rayon::prelude::*;

/// One file of the generated Pagefind bundle, addressed by its path *within*
/// the bundle directory (e.g. `pagefind.js`, `wasm.en.pagefind`,
/// `fragment/en_1a2b3c.pf_fragment`).
#[derive(Debug, Clone)]
pub struct SearchIndexFile {
    /// Path relative to the bundle root, exactly as Pagefind reports it.
    pub rel_path: String,
    /// File contents (already gzip-compressed where Pagefind compresses).
    pub bytes: Vec<u8>,
}

/// The bundle's entry point: the first file Pagefind's loader fetches, naming
/// each language's index.
const ENTRY_FILE: &str = "pagefind-entry.json";

/// `pagefind-entry.json` as Pagefind 1.5 writes it, field for field and in its
/// field order, except that `languages` is sorted.
///
/// Pagefind builds `languages` from a hash map with a fresh random seed, so a
/// multilingual site's entry lists its languages in a different order on every
/// run. The bytes of the bundle feed the generation id, so an unchanged site
/// would get a new one each time search reindexed. Order carries no meaning:
/// the loader looks a language up by key, and when none matches, falls back to
/// the one with the most pages.
///
/// `deny_unknown_fields` makes a Pagefind upgrade that changes this shape fail
/// to parse rather than silently drop a field.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryMeta {
    version: String,
    languages: BTreeMap<String, EntryLanguage>,
    include_characters: Vec<char>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryLanguage {
    hash: String,
    wasm: Option<String>,
    page_count: usize,
}

/// Re-serialize an entry file with its languages sorted, compact as Pagefind
/// writes it, so the result differs from Pagefind's only in that order.
fn canonical_entry(bytes: &[u8]) -> serde_json::Result<Vec<u8>> {
    serde_json::to_vec(&serde_json::from_slice::<EntryMeta>(bytes)?)
}

/// One file of Pagefind's output as moss ships it: its path with `/`
/// separators, and the entry file in canonical order (see [`EntryMeta`]). An
/// entry file moss cannot put in that order fails the index: shipped in
/// Pagefind's order it would differ from run to run and machine to machine.
fn bundle_file(file: pagefind::api::SyntheticFile) -> Result<SearchIndexFile, String> {
    let rel_path = moss_core::slug::slashed(&file.filename);
    let mut bytes = file.contents;
    if rel_path == ENTRY_FILE {
        bytes = canonical_entry(&bytes).map_err(|e| format!("search index entry file has an unknown shape: {e}"))?;
    }
    Ok(SearchIndexFile { rel_path, bytes })
}

/// One built bundle, together with **how much of the corpus it actually
/// covers**.
///
/// The census is not diagnostics: it is what stops a partial index from being
/// published under the fingerprint of the complete page set. Every page-level
/// failure in [`segment_pages`] is a skip-with-a-warning (one malformed page
/// should cost its own indexing, not the whole site's), and the directory walk
/// swallows its own errors — so "zero pages" and "this site has no indexable
/// content" are the same value at this level. Only the caller, which knows how
/// many pages the page set contains, can tell them apart, and it can only do so
/// if the numbers travel with the bundle. See `search_lane::publish_bundle`.
#[derive(Debug, Clone, Default)]
pub struct SearchIndex {
    /// The bundle files, addressed within the bundle directory.
    pub files: Vec<SearchIndexFile>,
    /// Pages handed to Pagefind: found by the walk **and** read and segmented.
    pub pages: usize,
    /// Pages the walk found but that could not be read or rewritten. Non-zero
    /// means this bundle covers less than the tree it was pointed at.
    pub skipped: usize,
    /// Pages the walk left out on purpose: redirect stubs and the not-found
    /// page. They are part of the tree, so a check of coverage counts them.
    pub left_out: usize,
    /// Every page Pagefind took, with the URL it filed the page under.
    pub indexed: Vec<IndexedPage>,
}

/// A page in a bundle: where it was read from, its content key and its URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedPage {
    pub rel_path: String,
    pub key: u128,
    pub url: String,
}

/// Each fragment's id (a search result's `id`) by the URL of its page.
/// A fragment is gzip over `pagefind_dcd` and the page's JSON.
pub(crate) fn fragment_ids(files: &[SearchIndexFile]) -> HashMap<String, String> {
    #[derive(serde::Deserialize)]
    struct Fragment {
        url: String,
    }
    files
        .iter()
        .filter_map(|file| {
            let id = file.rel_path.strip_prefix("fragment/")?.strip_suffix(".pf_fragment")?;
            let mut json = Vec::new();
            std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&file.bytes[..]), &mut json).ok()?;
            let fragment: Fragment = serde_json::from_slice(json.strip_prefix(b"pagefind_dcd")?).ok()?;
            Some((fragment.url, id.to_string()))
        })
        .collect()
}

/// Elements whose text is markup, not prose. Segmenting them would insert
/// spaces into code samples, URLs, JS string literals and CSS.
const SKIP_TEXT_IN: &str = "script,style,code,pre";

/// Wall-clock breakdown of one index build, in milliseconds.
///
/// Which phase dominates was a load-bearing unknown, and it
/// is now measured: neither segment nor fossick, and not the index build
/// either — `emit_bundle` is ~78% of the run and ~78% of THAT is a
/// single-threaded gzip of the whole bundle. A retained per-page
/// `PagefindIndex` would not shrink it. Nothing in Pagefind's API has an
/// incremental form; the answer is to
/// stop *awaiting* the index rather than to make it smaller.
///
/// Exposed through [`last_index_timing`] rather than returned, mirroring
/// `build::parse_cache::last_stats` — the measurement is for a `--ignored`
/// real-vault test, and threading it back through `build_search_index` would
/// put a benchmark in the build's signature.
#[derive(Debug, Clone, Copy, Default)]
pub struct IndexTiming {
    pub pages: usize,
    /// Pages segmented afresh; every other page replayed [`SEGMENTED`].
    pub resegmented: usize,
    pub segment_ms: u128,
    pub fossick_ms: u128,
    /// `get_files()` end to end: `build_indexes()` + `write_files_to_memory()`
    /// (serialize and gzip).
    pub emit_bundle_ms: u128,
}

static LAST_TIMING: std::sync::Mutex<Option<IndexTiming>> = std::sync::Mutex::new(None);

/// Number of whole-site index computations this process has run. Test-facing:
/// what "N edits and one search read run one index, not N" is measured with.
static INDEX_BUILDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The most recent [`IndexTiming`], or `None` if no index has been built in
/// this process.
pub fn last_index_timing() -> Option<IndexTiming> {
    LAST_TIMING.lock().ok().and_then(|t| *t)
}

/// How many whole-site index builds have actually run (see [`INDEX_BUILDS`]).
pub fn index_build_count() -> usize {
    INDEX_BUILDS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Serializes every test that builds an index.
///
/// [`INDEX_BUILDS`] is process-global and `cargo test` runs the suite on
/// several threads, so without this a sibling test's index build lands inside
/// another's measured delta and "N edits ran one index" fails for a reason that
/// has nothing to do with the code under test.
#[cfg(test)]
pub(crate) fn lock_index_counter() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// ICU's word segmenter, built once from the icu-segmenter pack: the word-break
/// rules and the Chinese/Japanese dictionary. The pack holds no models for
/// Southeast Asian scripts, since only Han runs are ever segmented.
fn words() -> Result<WordSegmenterBorrowed<'static>, String> {
    static WORDS: OnceLock<WordSegmenter> = OnceLock::new();
    if let Some(words) = WORDS.get() {
        return Ok(words.as_borrowed());
    }
    let blob = packs::unpacked(Pack::IcuSegmenter).map_err(|e| e.to_string())?;
    let damaged = |e| format!("{} need the pack {}, which does not load: {e}", Pack::IcuSegmenter.feature(), Pack::IcuSegmenter.file_name());
    let provider = BlobDataProvider::try_new_from_static_blob(blob).map_err(damaged)?;
    let words = WordSegmenter::try_new_auto_with_buffer_provider(&provider, WordBreakOptions::default()).map_err(damaged)?;
    Ok(WORDS.get_or_init(|| words).as_borrowed())
}

/// The segmented HTML of every page the most recent index build read, keyed
/// by the xxh3-128 of the page bytes it was made from.
///
/// Segmentation is a pure function of those bytes (the dictionary is
/// static), so a page that did not change replays its previous output instead
/// of paying for segmentation and a rewrite pass again — on a one-page edit, every
/// page but one. Keyed by content rather than path, so a hit is sound whatever
/// tree, generation or folder the bytes were read from.
///
/// In-process only, like `build::parse_cache`: the saving exists only in a
/// long-lived process that re-indexes as the author edits. Each whole index
/// replaces the map with exactly the pages it read, so it never holds more
/// than one corpus and the edits since; two folders indexed in turn miss.
///
/// The cost is that corpus, segmented, kept for the life of the process:
/// 12.3 MiB for a 473-page bilingual site (logged at debug level after every
/// build). A build adds little on top: its pages share these allocations, a
/// changed page's old entry is dropped before segmentation starts, and each
/// page is copied once, one at a time, as Pagefind takes it.
static SEGMENTED: LazyLock<Mutex<HashMap<u128, Arc<str>>>> = LazyLock::new(Default::default);

/// True for the Han ranges moss segments. Kana and Hangul are
/// deliberately absent — see the module docs.
fn is_han(c: char) -> bool {
    matches!(c as u32,
        0x3400..=0x4DBF        // CJK Unified Ideographs Extension A
        | 0x4E00..=0x9FFF      // CJK Unified Ideographs
        | 0xF900..=0xFAFF      // CJK Compatibility Ideographs
        | 0x2_0000..=0x2_A6DF  // Extension B
        | 0x2_A700..=0x2_EBEF  // Extensions C–F
        | 0x2_F800..=0x2_FA1F  // Compatibility Ideographs Supplement
    )
}

/// Whether `text` holds a Han character. The bytes are asked first, since every
/// Han character starts with one of 0xE3 or above and Latin text, with its
/// accents, dashes and quotes, has none: that check is many times faster than
/// decoding, and most sites end there.
fn holds_han(text: &str) -> bool {
    may_hold_han(text.as_bytes()) && text.contains(is_han)
}

fn may_hold_han(bytes: &[u8]) -> bool {
    // A fold over each chunk vectorises; a byte-wise `any` does not.
    bytes.chunks(4096).any(|chunk| chunk.iter().fold(false, |found, byte| found | (*byte >= 0xE3)))
}

/// Replace every run of Han characters with its words joined by single
/// spaces, leaving everything else byte-for-byte alone. Returns `None` when
/// the input has no Han at all, so pure-Latin text costs one scan and no
/// allocation.
///
/// A space is also inserted where a Han run abuts non-space text ("moss是一個"
/// → "moss 是 一個"): without it Pagefind would index "moss是" as one token.
// Every slice below is bounded by an index from `str::find`/`str::len`, which
// only ever land on a char boundary — none of these can panic.
#[allow(clippy::string_slice)]
fn segment_han_runs(words: WordSegmenterBorrowed<'static>, text: &str) -> Option<String> {
    if !text.chars().any(is_han) {
        return None;
    }

    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut rest = text;
    while let Some(start) = rest.find(is_han) {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let end = tail.find(|c: char| !is_han(c)).unwrap_or(tail.len());

        if out.chars().next_back().is_some_and(|c| !c.is_whitespace()) {
            out.push(' ');
        }
        let run = &tail[..end];
        let breaks: Vec<usize> = words.segment_str(run).collect();
        let words: Vec<&str> = breaks.windows(2).filter_map(|w| run.get(w[0]..w[1])).collect();
        out.push_str(&words.join(" "));

        rest = &tail[end..];
        if rest.chars().next().is_some_and(|c| !c.is_whitespace()) {
            out.push(' ');
        }
    }
    out.push_str(rest);
    Some(out)
}

/// Rewrite the text nodes of an HTML document through [`segment_han_runs`].
///
/// Streaming rewrite via `lol_html` (moss's existing HTML-rewriting tool, cf.
/// `build/site_meta/spa_inject.rs`) rather than a DOM parse: only text nodes
/// are ever touched, so tag names, attributes (`href`, `src`, `id`, `class`,
/// `data-*`) and document structure round-trip unchanged.
///
/// Text nodes can arrive in several chunks; they are buffered and replaced as
/// one at `last_in_text_node` so a word is never split across a chunk
/// boundary. Replacement uses `ContentType::Html` because `as_str()` hands
/// back the raw source text — entities such as `&amp;` must go back out as
/// they came in, not re-escaped. `None` when the page holds no Han.
fn segment_html(words: WordSegmenterBorrowed<'static>, html: &str) -> Result<Option<String>, String> {
    if !holds_han(html) {
        return Ok(None);
    }
    // Depth of the innermost SKIP_TEXT_IN element we are inside, if any.
    let skip_depth = Rc::new(RefCell::new(0usize));
    let depth_for_open = Rc::clone(&skip_depth);
    let buffer = RefCell::new(String::new());

    let mut output = Vec::with_capacity(html.len());
    {
        let mut rewriter = HtmlRewriter::new(
            Settings {
                element_content_handlers: vec![
                    element!(SKIP_TEXT_IN, move |el| {
                        let closing = Rc::clone(&depth_for_open);
                        // No end tag in the source (self-closing / malformed)
                        // means no text children to protect, so no depth.
                        if let Some(handlers) = el.end_tag_handlers() {
                            *depth_for_open.borrow_mut() += 1;
                            handlers.push(Box::new(move |_end| {
                                let mut d = closing.borrow_mut();
                                *d = d.saturating_sub(1);
                                Ok(())
                            }));
                        }
                        Ok(())
                    }),
                    text!("*", |chunk| {
                        if *skip_depth.borrow() > 0 {
                            return Ok(());
                        }
                        let mut buf = buffer.borrow_mut();
                        buf.push_str(chunk.as_str());
                        if chunk.last_in_text_node() {
                            let replacement =
                                segment_han_runs(words, &buf).unwrap_or_else(|| buf.clone());
                            chunk.replace(&replacement, ContentType::Html);
                            buf.clear();
                        } else {
                            chunk.remove();
                        }
                        Ok(())
                    }),
                ],
                ..Settings::default()
            },
            |c: &[u8]| output.extend_from_slice(c),
        );
        rewriter.write(html.as_bytes()).map_err(|e| e.to_string())?;
        rewriter.end().map_err(|e| e.to_string())?;
    }

    String::from_utf8(output).map(Some).map_err(|e| e.to_string())
}

/// One page of the site, segmented and held in memory for Pagefind.
struct SegmentedPage {
    /// Path relative to the site root. Pagefind derives the page URL from it
    /// exactly as it does for a file it walked to itself, so
    /// `posts/hello/index.html` is still reported as `/posts/hello/`.
    rel_path: String,
    /// Content key of the page's unsegmented bytes (see [`SEGMENTED`]).
    key: u128,
    html: Arc<str>,
}

/// One page of a tree as the indexer reads it, before segmentation.
pub(crate) struct PageSource {
    pub(crate) rel_path: String,
    /// Content key of `source` (see [`SEGMENTED`]).
    pub(crate) key: u128,
    source: String,
}

/// Read every `.html` page under `site_dir`, in walk order, for [`segment_pages`].
/// Only `.html` files are read — Pagefind's own default glob — and everything
/// else in the build output (assets, JSON, the bundle itself) is irrelevant to
/// indexing. A future exclusion (e.g. skipping `_moss/`) belongs in this walk.
///
/// Nothing is written anywhere: the pages go to Pagefind through its in-memory
/// `add_html_file`. They used to be written to a scratch copy of the tree for
/// Pagefind to walk and read back, and that round trip cost more CPU than
/// segmentation itself.
///
/// **Walk order is output order.** Pagefind numbers pages in the order it
/// receives them, and those numbers are baked into its index files. The walk
/// is sorted by composed (NFC) file name so the bundle is a function of the
/// pages alone; an unsorted or byte-sorted walk follows the filesystem's
/// directory order or its spelling of accented names, which differ between
/// machines (and, on tmpfs, between runs).
///
/// A file that fails to read is skipped with a warning rather than failing the
/// build: one unreadable page should cost its own indexing, not the whole
/// site's. [`PageRead::unreadable`] counts them — the census [`SearchIndex`]
/// carries onward. A skip is a *shortfall*, not a detail: the bundle covers
/// fewer pages than the tree, and only the caller can decide whether that is
/// publishable. [`PageRead::left_out`] counts the pages left out on purpose,
/// which is not a shortfall.
///
/// Keep small sites on the caller: waking workers for individual files can
/// cost more than the reads. Larger walks retain at most eight batches of
/// paths, and Rayon's indexed chunks preserve the walk's page numbers.
pub(crate) fn read_pages(site_dir: &Path) -> PageRead {
    page_batches(site_dir).reduce(|mut all, batch| {
        all.pages.extend(batch.pages);
        all.unreadable += batch.unreadable;
        all.left_out += batch.left_out;
        all
    }).unwrap_or_default()
}

const READ_BATCH: usize = 512;

fn page_batches(site_dir: &Path) -> impl Iterator<Item = PageRead> + '_ {
    let gated = site_dir.join(crate::build::served_path::GATED_PREFIX);
    let mut walk = walkdir::WalkDir::new(site_dir).sort_by(crate::build::scan::path_collision::nfc_name_order).into_iter()
        .filter_entry(move |e| e.path() != gated).filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && e.path().extension().and_then(|x| x.to_str()) == Some("html"));
    std::iter::from_fn(move || {
        let window: Vec<_> = walk.by_ref().take(8 * READ_BATCH).collect();
        if window.is_empty() {
            return None;
        }
        if window.len() <= READ_BATCH {
            return Some(vec![read_batch(site_dir, &window)]);
        }
        Some(window.par_chunks(READ_BATCH).map(|chunk| read_batch(site_dir, chunk)).collect())
    }).flatten()
}

fn read_batch(site_dir: &Path, entries: &[walkdir::DirEntry]) -> PageRead {
    let mut skipped = 0;
    let mut left_out = 0;
    let pages = entries.iter()
        .filter_map(|entry| {
            let Ok(rel) = entry.path().strip_prefix(site_dir) else {
                skipped += 1;
                return None;
            };
            // The not-found page, at both of its addresses, is not content a
            // reader searches for.
            if crate::build::served_path::is_not_found_address(&moss_core::slug::slashed(rel)) {
                left_out += 1;
                return None;
            }
            let source = match std::fs::read_to_string(entry.path()) {
                Ok(source) => source,
                Err(e) => {
                    log::info!(target: "search", "skipping {:?} for search index: {}", rel, e);
                    skipped += 1;
                    return None;
                }
            };
            // A redirect stub is an old address, not a page to find.
            if crate::build::feeds::redirects::is_redirect_stub(&source) || leaves_search(&source) {
                left_out += 1;
                return None;
            }
            let key = xxhash_rust::xxh3::xxh3_128(source.as_bytes());
            Some(PageSource { rel_path: rel.to_string_lossy().into_owned(), key, source })
        })
        .collect();
    PageRead { pages, unreadable: skipped, left_out }
}

/// Whether a page asks to stay out of search. moss's own pages say it with
/// `data-pagefind-ignore="all"` on the body (`ParsedDocument::is_indexable`),
/// since their `noindex` can be the site-wide switch, which leaves the site's
/// own search whole. A raw page says it with its own `noindex`.
fn leaves_search(page: &str) -> bool {
    let open_tag = |name: &str| page.split_once(name).and_then(|(_, rest)| rest.split_once('>')).map(|(attrs, _)| attrs);
    if open_tag("<html").is_some_and(|attrs| attrs.contains("data-moss-html-version")) {
        open_tag("<body").is_some_and(|attrs| attrs.contains(r#"data-pagefind-ignore="all""#))
    } else {
        crate::build::feeds::sitemap::head_declares_noindex(page.as_bytes())
    }
}

/// What [`read_pages`] found: the pages to index and the two counts of pages it did not hand on.
#[derive(Default)]
pub(crate) struct PageRead {
    pub pages: Vec<PageSource>,
    pub unreadable: usize,
    pub left_out: usize,
}

/// What a bundle indexed from `pages` is a function of: their paths and bytes,
/// in walk order, and the binary that segments and indexes them. Equal keys
/// mean byte-identical bundles, so a build that finds the key of the bundle it
/// holds can serve that bundle instead of indexing again.
pub(crate) fn corpus_key(pages: &[PageSource]) -> String {
    let builder = crate::plugins::fingerprint::builder_fingerprint();
    let mut buf: Vec<u8> = Vec::with_capacity(builder.len() + pages.len() * 80);
    buf.extend_from_slice(builder.as_bytes());
    for page in pages {
        buf.push(b'\n');
        buf.extend_from_slice(page.rel_path.as_bytes());
        buf.push(b'\x00');
        buf.extend_from_slice(&page.key.to_le_bytes());
    }
    format!("{:032x}", xxhash_rust::xxh3::xxh3_128(&buf))
}

/// Segment `pages`, replaying [`SEGMENTED`] for every page whose bytes it holds.
/// Returns the segmented pages, how many failed to rewrite (skipped, like an
/// unreadable page), and how many were segmented afresh. A whole corpus
/// replaces the cache; a delta adds to it, since the next whole index replays
/// the pages the delta did not read.
///
/// Segmentation runs on rayon's global pool, like the markdown-parse and
/// HTML-render loops in `render/blocking.rs`. It runs to completion *before*
/// Pagefind is handed the pages, so the two never contend for the pool. Keep
/// them sequential phases — see `scan/scan.rs` and `media/image.rs`, which
/// both carry scars from nesting.
///
/// A missing or damaged segmenter pack fails the index rather than dropping
/// every Han page from it.
fn segment_pages(pages: Vec<PageSource>, scope: Scope) -> Result<(Vec<SegmentedPage>, usize, usize), String> {
    let words = if pages.par_iter().any(|page| holds_han(&page.source)) { Some(words()?) } else { None };
    // Taken, not locked for the pass: a concurrent index build finds the map
    // empty and misses, which costs time and never correctness.
    let mut prior = std::mem::take(&mut *SEGMENTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    let slots: Vec<Result<SegmentedPage, PageSource>> = pages
        .into_iter()
        .map(|page| match prior.get(&page.key) {
            Some(html) => Ok(SegmentedPage { rel_path: page.rel_path, key: page.key, html: Arc::clone(html) }),
            None => Err(page),
        })
        .collect();
    if scope == Scope::Whole {
        prior.clear();
    }

    // Segment the rest in parallel.
    let resegmented = slots.iter().filter(|s| s.is_err()).count();
    let segmented: Vec<Option<SegmentedPage>> = slots
        .into_par_iter()
        .map(|slot| match slot {
            Ok(page) => Some(page),
            Err(PageSource { rel_path, key, source }) => match words.map_or(Ok(None), |words| segment_html(words, &source)) {
                Ok(html) => Some(SegmentedPage { rel_path, key, html: html.map_or_else(|| source.into(), Into::into) }),
                Err(e) => {
                    log::info!(target: "search", "skipping {:?} for search index: {}", rel_path, e);
                    None
                }
            },
        })
        .collect();
    let failed = segmented.iter().filter(|page| page.is_none()).count();
    let pages: Vec<SegmentedPage> = segmented.into_iter().flatten().collect();
    let held: usize = pages.iter().map(|p| p.html.len()).sum();
    log::debug!(target: "search", "segmentation cache: {} pages, {} KiB", pages.len(), held / 1024);
    prior.extend(pages.iter().map(|p| (p.key, Arc::clone(&p.html))));
    *SEGMENTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = prior;
    Ok((pages, failed, resegmented))
}

/// Forget every cached segmentation, so the next index build is a cold one.
#[cfg(test)]
pub(crate) fn clear_segment_cache() {
    SEGMENTED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
}

/// Build a Pagefind index over a directory of rendered HTML and return the
/// bundle as in-memory files. Reads `site_dir` and writes nothing (see
/// [`segment_pages`]); publishing the bundle is the caller's job (see
/// [`search_lane`][super::search_lane]).
///
/// # Async bridging
///
/// `pagefind`'s programmatic API (`pagefind::api::PagefindIndex`) is
/// tokio-async, while `generate_blocking_content` — the whole blocking render
/// phase — is synchronous and may itself be running inside a `spawn_blocking`
/// worker of moss's main runtime. Building a nested runtime and calling
/// `block_on` from a runtime *thread* panics, so this spawns a plain
/// `std::thread`, stands up a private current-thread runtime there, and joins
/// it. That is unconditionally safe regardless of the ambient context, and
/// costs one thread per index.
///
/// Returns `Err` with a human-readable message on any indexing failure. The
/// caller treats that as non-fatal: a site that can't be indexed still ships.
pub fn build_search_index(site_dir: &Path) -> Result<SearchIndex, String> {
    let _phase = crate::build::phase::PhaseTrace::start("search_index");
    index_pages(read_pages(site_dir), Scope::Whole)
}

/// Whether an index covers a whole corpus or only the pages that changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    Whole,
    Delta,
}

/// Pages handed to Pagefind per parallel parse: enough to keep every core busy,
/// few enough that the owned HTML copies stay a few MB.
const FOSSICK_CHUNK: usize = 512;

/// [`build_search_index`] over pages already read.
pub(crate) fn index_pages(
    PageRead { pages, unreadable, left_out }: PageRead,
    scope: Scope,
) -> Result<SearchIndex, String> {
    INDEX_BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    let t_segment = std::time::Instant::now();
    let (pages, failed, resegmented) = segment_pages(pages, scope)?;
    let skipped = unreadable + failed;
    let readable = pages.len();
    crate::build::phase::record_count("search_pages", readable);
    crate::build::phase::record_count("search_resegmented", resegmented);
    let segment_ms = t_segment.elapsed().as_millis();

    std::thread::Builder::new()
        .name("moss-pagefind".into())
        .spawn(move || -> Result<SearchIndex, String> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("failed to start search-index runtime: {}", e))?;

            rt.block_on(async move {
                // `None` config = Pagefind's own defaults: root selector
                // `html`, `keep_index_url` false (so `/posts/hello/index.html`
                // is reported as `/posts/hello/`, matching moss's pretty
                // URLs), no playground output, language read per-page from
                // `<html lang>` (moss emits per-page `lang`, so a bilingual
                // site gets one index per language automatically).
                let mut index = pagefind::api::PagefindIndex::new(None)
                    .map_err(|e| format!("failed to create search index: {}", e))?;

                // Pagefind parses each chunk on rayon's pool, after
                // segmentation has finished with it. Chunks bound the owned
                // copies of page HTML held at once. A page Pagefind cannot
                // parse is left out, as its own directory walk left it out.
                let t_fossick = std::time::Instant::now();
                let mut indexed = Vec::with_capacity(pages.len());
                let mut pages = pages.into_iter().peekable();
                while pages.peek().is_some() {
                    let chunk: Vec<_> = pages.by_ref().take(FOSSICK_CHUNK).collect();
                    let html = chunk
                        .iter()
                        .map(|page| (Some(page.rel_path.clone()), None, page.html.to_string()))
                        .collect();
                    let added = index
                        .add_html_files(html)
                        .await
                        .map_err(|e| format!("failed to index pages: {}", e))?;
                    // One result per input, in input order.
                    for (page, result) in chunk.into_iter().zip(added) {
                        match result {
                            Ok(added) => indexed.push(IndexedPage { rel_path: page.rel_path, key: page.key, url: added.page_url }),
                            Err(e) => log::info!(target: "search", "search index skipped a page: {}", e),
                        }
                    }
                }
                let page_count = indexed.len();
                let fossick_ms = t_fossick.elapsed().as_millis();

                if page_count == 0 {
                    // Not an error and not necessarily a success — the census
                    // travels so `publish_bundle` can tell "no indexable
                    // content" from "the tree went away".
                    return Ok(SearchIndex { files: Vec::new(), pages: readable, skipped, left_out, indexed });
                }

                let t_build = std::time::Instant::now();
                let files = index
                    .get_files()
                    .await
                    .map_err(|e| format!("failed to build search index: {}", e))?;

                let timing = IndexTiming {
                    pages: page_count,
                    resegmented,
                    segment_ms,
                    fossick_ms,
                    emit_bundle_ms: t_build.elapsed().as_millis(),
                };
                log::info!(
                    target: "timing",
                    "[search] {} pages ({} resegmented): segment {}ms, fossick {}ms, emit_bundle {}ms (index build + gzip)",
                    timing.pages,
                    timing.resegmented,
                    timing.segment_ms,
                    timing.fossick_ms,
                    timing.emit_bundle_ms,
                );
                if let Ok(mut slot) = LAST_TIMING.lock() {
                    *slot = Some(timing);
                }

                Ok(SearchIndex {
                    files: files.into_iter().map(bundle_file).collect::<Result<_, _>>()?,
                    pages: readable,
                    skipped,
                    left_out,
                    indexed,
                })
            })
        })
        .map_err(|e| format!("failed to spawn search-index thread: {}", e))?
        .join()
        .map_err(|_| "search-index thread panicked".to_string())?
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
