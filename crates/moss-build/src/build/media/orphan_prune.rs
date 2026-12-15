//! Ship-time pruning of unreferenced `.webp` variants.
//!
//! `scan.rs` walks and encodes every image file under the site folder — there
//! is no reference-graph filter anywhere in the encode path. Measurement on a
//! real site found 534 orphaned `.webp` files / 31.1 MB per generation:
//! vault images under `assets/` that no markdown, template, feed, or
//! plugin output ever links to.
//!
//! **Scope: `.webp` only, deliberately not the raster (`.png`/`.jpg`)
//! fallback tier.** The raster fallback is referenced a third way that never
//! appears in `stage_dir`: `infra/newsletter.rs`'s `ImageContext::EmailBody`
//! renders a bare `<img>` into an in-memory email string at send time, never
//! written to disk (verified — `render_email_html` returns `(String,
//! String)`, no `fs::write` call in that path). A ship-time-only scan is
//! structurally blind to that reference. `.webp` variants have no such
//! out-of-band consumer — the WebP `<source>` only ever exists inside
//! rendered `<picture>` markup that IS in `stage_dir` — so pruning them is
//! safe under invariant 6 without also solving the email case. Pruning the
//! raster tier is follow-up work, gated on either scanning
//! newsletter-eligible content or accepting that risk explicitly.
//!
//! ## How "referenced" is decided
//!
//! Every `.html`, `.xml`, `.json`, `.js`, `.txt`, `.css`, `.svg`, and
//! `.ipynb` file under `stage_dir` is scanned for any bare path-like token
//! ending in a known image extension — not an attribute- or tag-specific
//! parse. This is deliberate: `src=`/`srcset=`/`href=`/`data-*=`/CSS
//! `url(...)`/JSON string values/XML `<url>` and enclosure `url=` all put the
//! same shape of token (a quoted or bare path immediately followed by a
//! delimiter) in the output, so one generic scan catches a plugin, a feed,
//! an SVG, a notebook cell, and a stylesheet without a parser per format to
//! keep in sync — at the cost of occasional over-matching, which only makes
//! pruning MORE conservative (a spurious "referenced" verdict costs bytes,
//! never correctness). Per invariant 6, the failure this must never produce
//! is a false NEGATIVE — treating a live reference as absent — and a
//! permissive token match is biased against exactly that.
//!
//! The token's character class is a NEGATED class over URL/attribute
//! delimiters (whitespace, quotes, `<>()`, and `:` to block a URL scheme),
//! not an enumerated allowlist of "safe" bytes. An enumerated allowlist is
//! only ever as complete as the encoder it was copied from — moss shipped
//! exactly that failure once: one un-encoded asset-URL emitter produced raw
//! non-ASCII bytes the old ASCII-only class couldn't span, so the match
//! backtracked to a truncated tail and a live reference read as an orphan.
//! The negated
//! class survives *any* future emitter that ships raw bytes — CJK,
//! Cyrillic, Arabic, Devanagari, combining marks, emoji — because it does
//! not need to enumerate them in advance. See the inline comment on the
//! regex itself for the exact excluded set and why the start class is
//! narrower than the continuation class.
//!
//! Extracted tokens are decoded (percent/entity, query/fragment stripped) and
//! then read TWO ways, whose union is the reference set. Both are
//! over-approximations, and a union of over-approximations is still one —
//! the only direction invariant 6 permits.
//!
//! 1. **Path suffixes** of the token with its `./`/`../`/`/` prefixes
//!    stripped, matched against each `.webp` output key: a reference written
//!    at a different `../` depth than the manifest's site-root-relative key
//!    must still count. See [`path_suffixes`].
//! 2. **Resolved against the file the token was found in**, via
//!    `resolve_to_root_relative`. Suffixes only ever get SHORTER than the
//!    token, so reading (1) alone cannot match a reference written shallower
//!    than the key — which is the ordinary shape for every non-HTML type
//!    scanned here, whose URLs are relative to their own file. A
//!    `gallery/style.css` holding `url(assets/x.webp)` means
//!    `gallery/assets/x.webp`; by suffixes alone it reads as
//!    `assets/x.webp`, matches nothing, and a live reference is deleted.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// File extensions scanned for embedded image references.
///
/// `svg` and `ipynb` are text formats too (XML and JSON respectively) — a
/// `.webp` referenced only from an SVG `<image href>` or a notebook's
/// markdown/HTML cell output is exactly as prunable-in-error as one
/// referenced only from a feed or a plugin's data attribute. Both parse as
/// UTF-8 text under `std::fs::read_to_string`, so the generic token scan
/// below needs no format-specific change to cover them.
const SCAN_EXTENSIONS: &[&str] = &["html", "xml", "json", "js", "txt", "css", "svg", "ipynb"];

/// What one scan learned: the reference set, and whether it is complete.
///
/// The token matching above errs wide on purpose — a spurious "referenced"
/// verdict costs bytes, never correctness. The I/O underneath it used to err
/// the other way: an unreadable page (a cloud eviction, a mid-flight write, a
/// permission fault) was skipped silently, which SHRINKS `tails`, and a smaller
/// reference set authorizes MORE deletion. One unreadable page could therefore
/// permit deleting every variant only that page referenced — and the
/// deletion is persisted as a cross-build verdict, so recovery takes several
/// builds. Pruning saves bytes; deleting wrongly costs the site, so the scan
/// reports its own blindness and the caller fails closed.
#[derive(Default)]
pub struct ReferenceScan {
    pub tails: HashSet<String>,
    /// Each token resolved against the file it was found in, and nothing
    /// else: what a reference actually points at. `tails` widens every token
    /// to all its path suffixes, which is right for deciding what NOT to
    /// delete and wrong for deciding what is missing — a page at `a/b/` that
    /// references its own `a/b/assets/x.webp` contributes `assets/x.webp` and
    /// `x.webp` to `tails`, keys that exist nowhere. Read this set when the
    /// question is "which references resolve to nothing".
    pub resolved: HashSet<String>,
    /// Paths the scan could not read. Non-empty means `tails` is a SUBSET of
    /// the truth, so pruning from it would delete referenced files.
    pub unreadable: Vec<std::path::PathBuf>,
    /// What the shipped-reference scan statted, for this seal only.
    pub(crate) ship_stats: ShipStats,
    /// Each page's root-relative links by manifest key, from the bytes the
    /// scan read. Only the shipped-reference scan keys by manifest key.
    pub(crate) page_links: PageLinks,
    /// What only the pages built for preview name, resolved like `resolved`:
    /// a picture no published file names. Those pages' references are in
    /// `tails` and `resolved` too, so the preview keeps its variants.
    pub(crate) preview_only: HashSet<String>,
}

/// A page's manifest key to the root-relative references in its HTML.
pub(crate) type PageLinks = HashMap<String, Vec<String>>;

/// Each manifest entry's ship source and that source's `symlink_metadata`,
/// taken once by the shipped-reference scan so the presence pass does not stat
/// it again. Never persisted; an entry absent from it is statted afresh.
pub(crate) type ShipStats = HashMap<String, (PathBuf, std::io::Result<std::fs::Metadata>)>;

/// Walk `stage_dir` and collect every embedded image-path token from the
/// scannable text file types, normalized to a site-root-relative tail with no
/// leading `./`/`../`.
///
/// Pure text scan — no HTML/XML/JSON parsing, so it survives whatever shape
/// a plugin, theme template, or feed emits, per invariant 6.
///
/// Returns a [`ReferenceScan`], not a bare set: a caller that deletes from this
/// answer must know whether the walk could read everything. With `memo_dir`, a
/// process that holds no scan of this stage starts from the one a past process
/// kept there.
pub(crate) fn scan_stage(stage_dir: &Path, memo_dir: Option<&Path>) -> ReferenceScan {
    // The continuation class is a NEGATED class over URL/attribute
    // delimiters, not an enumerated allowlist — every byte that isn't a
    // structural delimiter is a legal filename byte, ASCII or not. This is
    // the defence-in-depth fix for moss's own contract violation that
    // shipped one un-encoded asset-URL emitter: the pruner is correct
    // against a fully-percent-encoded URL, but
    // an enumerated allowlist is only ever as complete as the encoder it was
    // copied from, and a *future* un-encoded emitter — raw CJK, Cyrillic,
    // Arabic, Devanagari, combining marks, emoji, whatever a plugin author
    // writes by hand — must not be able to reproduce that failure. A source
    // filename like `Grandma's House.png` is never slugified (only the
    // directory is; filename/case survive verbatim, see
    // `asset_paths::to_webp`), so its emitted URL is `grandma's-house.webp`,
    // apostrophe intact — and a raw CJK filename's URL is the filename
    // verbatim, non-ASCII intact. Missing a character from the continuation
    // class doesn't just mis-normalize the match — it SPLITS it: the regex
    // backtracks to the next start position and extracts a truncated tail
    // (e.g. `s-house.webp`, or the truncated tail of a multi-byte glyph)
    // whose suffixes never equal the real manifest key, so the file reads as
    // unreferenced and gets deleted — exactly the false negative invariant 6
    // forbids. The excluded set is deliberately narrow: whitespace, the two
    // HTML/attribute quote characters, `<`/`>` (tag boundaries), `(`/`)`
    // (CSS `url(...)`, Markdown link targets), and `:` (so a scheme like
    // `https:` can never be part of a match — see the `//`-guard below,
    // which handles the rest of "don't protect an external URL"). Notably
    // NOT excluded: `#`/`;` — `&` and `'` are HTML-escaped to `&amp;`/`&#39;`
    // by `html_escape` before they ever reach a file this scans, so the
    // token must span the whole entity for `html_entities::decode` (in
    // `decode_reference`) to turn it back into the real character
    // afterward.
    //
    // That escaping argument holds for HTML/XML but not for the other
    // `SCAN_EXTENSIONS` (`css`, `js`, `json`, `txt`, `svg`, `ipynb`), where a
    // literal `'` can appear — and neither spelling of the class is safe alone:
    //
    // - excluding `'`, `Grandma's-House.webp` in a `.js` file truncates to
    //   `s-House.webp`, whose suffixes never equal the key → deleted;
    // - including `'`, the far more common shape in those same files is a
    //   quoted list, and `'a.webp','b.webp'` matches as ONE token
    //   `a.webp','b.webp` whose only `/`-suffix is itself → BOTH deleted.
    //
    // So the scan runs BOTH, and unions the tails (see `TOKEN_PATTERNS`). Each
    // pass is an over-approximation of the reference set and a union of
    // over-approximations is still one, which is the only direction invariant 6
    // permits: the extra tokens each pass contributes are tails no manifest key
    // equals, so they protect nothing that should have been pruned. It costs a
    // second regex pass over text already in memory.
    //
    // Also NOT excluded: `,`/`?` — `decode_reference` strips everything
    // from the first `?`/`#` downstream, so over-including a query string in
    // the match is harmless (regex backtracking finds the real `.ext`
    // boundary), and `,` is a legal, unescaped filename byte. The START
    // class is narrower than the continuation class on purpose: it accepts
    // ASCII alnum/underscore, `%`, or any non-ASCII scalar value (so a token
    // can both START and CONTINUE in CJK/Cyrillic/Arabic/Devanagari/emoji), but
    // NOT the wider ASCII punctuation set the continuation class allows —
    // that keeps an unquoted attribute like `data-x=assets/a.webp` from
    // matching starting at the `=` (which would glue a spurious leading byte
    // onto the extracted tail and break the suffix comparison the other
    // direction). `%` IS in the start class, and that is load-bearing rather
    // than cosmetic: moss percent-encodes every non-ASCII segment, so a cover
    // under a CJK directory emits `/%E7%8D%8E%E9%A0%85/%E5%B0%81%E9%9D%A2.w800.webp`
    // — every byte before the extension sits inside an escape. Without `%`
    // the earliest legal start is the `E` of `%E7`, the extracted tail decodes
    // to garbage, no suffix equals the manifest key, and the live reference
    // reads as an orphan. That is the production incident this module's
    // invariant 6 exists to forbid, arriving through the *encoded* path rather
    // than the raw one; it survived the first fix and was caught by
    // `tests/staged_html_manifest_parity.rs`.
    // Case-insensitive on the extension alternation as defense
    // in depth — moss itself always emits lowercase, but nothing enforces
    // that on a plugin-authored reference. The patterns themselves live in
    // [`token_regexes`], the per-token work in [`collect_references`].
    let mut rescan = Rescan::new(&SCANNED, stage_dir, memo_dir);
    rescan.read_tree(stage_dir);
    rescan.finish()
}

/// `doc` when it is an HTML page, the only kind the link audit reads.
fn page_path(doc: Option<&str>) -> Option<&str> {
    doc.filter(|d| d.ends_with(".html"))
}

/// The root-relative links of the page `doc`; other files have none.
fn page_hrefs(doc: Option<&str>, text: &str) -> Vec<String> {
    page_path(doc).map_or_else(Vec::new, |_| crate::build::manifest::link_audit::root_relative_urls(text))
}

/// Whether the scan reads a file of this name. The extension is lowercased
/// first, so `index.HTML` is read like `index.html`.
pub(crate) fn is_scanned(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| SCAN_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
}

/// One scan in progress, beside the references each file gave the last scan
/// of the same kind. A long-lived process scans the same stage after every
/// edit, and a file whose stat still vouches for that read is not read again.
pub(crate) struct Rescan {
    kind: &'static Kind,
    stage_dir: PathBuf,
    memo_dir: Option<PathBuf>,
    last: HashMap<RefsKey, FileRefs>,
    kept: HashMap<RefsKey, FileRefs>,
    /// Whether any file was read rather than vouched for: only then is there
    /// anything new to keep for the next process.
    read_any: bool,
    scan: ReferenceScan,
    /// Manifest keys of the pages built for preview only, and what they name.
    previews: HashSet<String>,
    preview_refs: (HashSet<String>, HashSet<String>),
}

impl Rescan {
    fn new(kind: &'static Kind, stage_dir: &Path, memo_dir: Option<&Path>) -> Self {
        let last = kind.memo.take(stage_dir)
            .or_else(|| memo_dir.and_then(|dir| kind.file.read::<Vec<(RefsKey, FileRefs)>>(dir)).map(|kept| kept.into_iter().collect()))
            .unwrap_or_default();
        Self {
            kind,
            stage_dir: stage_dir.to_path_buf(),
            memo_dir: memo_dir.map(Path::to_path_buf),
            last,
            kept: HashMap::new(),
            read_any: false,
            scan: ReferenceScan::default(),
            previews: HashSet::new(),
            preview_refs: Default::default(),
        }
    }

    /// A scan of what a sealed generation ships. It remembers apart from the
    /// stage walk: the two alternate every build over different files, so one
    /// memo would only ever hold the other's. `previews` are the manifest keys
    /// of its pages built for preview only, whose references are kept apart
    /// for [`ReferenceScan::preview_only`].
    pub(crate) fn shipped(stage_dir: &Path, memo_dir: Option<&Path>, previews: HashSet<String>) -> Self {
        Self { previews, ..Self::new(&SHIPPED, stage_dir, memo_dir) }
    }

    /// Where the references of `doc` go: apart when it is built for preview only.
    fn refs_of(&mut self, doc: Option<&str>) -> (&mut HashSet<String>, &mut HashSet<String>) {
        if doc.is_some_and(|d| self.previews.contains(d)) {
            (&mut self.preview_refs.0, &mut self.preview_refs.1)
        } else {
            (&mut self.scan.tails, &mut self.scan.resolved)
        }
    }

    /// Read every scannable file under `dir`, which is the stage or a subtree
    /// of it, each resolved against its path under the stage.
    pub(crate) fn read_tree(&mut self, dir: &Path) {
        let (files, unreadable) = walk_files(dir, |_| false);
        self.scan.unreadable.extend(unreadable);
        for path in files.into_iter().filter(|p| is_scanned(p)) {
            let doc = path.strip_prefix(&self.stage_dir).ok().and_then(|r| r.to_str()).map(moss_core::slug::normalize_separators);
            if self.read_file(&path, doc.as_deref()).is_err() {
                self.blind(path);
            }
        }
    }

    /// Add `path`'s references, resolved against `doc`, its staging-relative
    /// path. Bytes that are not UTF-8 add none: nothing moss emits into a
    /// scannable extension is binary, so there is no reference to miss. A
    /// read error is the caller's to judge (see [`Rescan::blind`]).
    pub(crate) fn read_file(&mut self, path: &Path, doc: Option<&str>) -> std::io::Result<()> {
        let md = std::fs::symlink_metadata(path);
        self.read_file_stat(path, doc, md.as_ref().ok())
    }

    /// [`Rescan::read_file`] for a caller that already took `path`'s
    /// `symlink_metadata`.
    pub(crate) fn read_file_stat(&mut self, path: &Path, doc: Option<&str>, md: Option<&std::fs::Metadata>) -> std::io::Result<()> {
        let key = (path.to_path_buf(), doc.map(str::to_owned));
        let stat = md.map(crate::build::stat::FileStat::of);
        let held = stat.as_ref().zip(self.last.remove(&key)).filter(|(stat, file)| file.stat.vouches_for(stat, file.read_at));
        if let Some((_, file)) = held {
            let (tails, resolved) = self.refs_of(doc);
            tails.extend(file.tails.iter().cloned());
            resolved.extend(file.resolved.iter().cloned());
            self.note_links(doc, &file.hrefs);
            self.kept.insert(key, file);
            return Ok(());
        }
        let read_at = crate::build::stat::recording_clock();
        self.read_any = true;
        #[cfg(test)]
        FILES_READ.with(|n| n.set(n.get() + 1));
        let bytes = std::fs::read(path)?;
        let (mut tails, mut resolved) = (HashSet::new(), HashSet::new());
        let mut hrefs = Vec::new();
        if let Ok(text) = std::str::from_utf8(&bytes) {
            collect_references(text, doc, &mut tails, &mut resolved);
            hrefs = page_hrefs(doc, text);
        }
        let (all_tails, all_resolved) = self.refs_of(doc);
        all_tails.extend(tails.iter().cloned());
        all_resolved.extend(resolved.iter().cloned());
        self.note_links(doc, &hrefs);
        if let Some(stat) = stat {
            self.kept.insert(key, FileRefs { stat, read_at, tails: tails.into_iter().collect(), resolved: resolved.into_iter().collect(), hrefs });
        }
        Ok(())
    }

    /// Keep `hrefs` as the links of the page `doc`; other files have none.
    fn note_links(&mut self, doc: Option<&str>, hrefs: &[String]) {
        if let Some(page) = page_path(doc) {
            self.scan.page_links.insert(page.to_owned(), hrefs.to_vec());
        }
    }

    /// Record `key`'s ship source and stat for the presence pass.
    pub(crate) fn record_ship_stat(&mut self, key: &str, path: PathBuf, md: std::io::Result<std::fs::Metadata>) {
        self.scan.ship_stats.insert(key.to_owned(), (path, md));
    }

    /// Add the references in bytes held in memory, which have no stat to
    /// remember them by.
    pub(crate) fn read_bytes(&mut self, doc: Option<&str>, bytes: &[u8]) {
        if let Ok(text) = std::str::from_utf8(bytes) {
            let (tails, resolved) = self.refs_of(doc);
            collect_references(text, doc, tails, resolved);
            self.note_links(doc, &page_hrefs(doc, text));
        }
    }

    /// A file the scan could not read: it may hold references the scan will
    /// never see, so it is reported and the caller declines to delete.
    pub(crate) fn blind(&mut self, path: PathBuf) {
        self.scan.unreadable.push(path);
    }

    /// The scan's answer; what it read is remembered for the next scan of its
    /// kind.
    pub(crate) fn finish(mut self) -> ReferenceScan {
        if let Some(dir) = self.memo_dir.as_deref().filter(|_| self.read_any) {
            self.kind.file.write(dir, &self.kept.iter().collect::<Vec<_>>());
        }
        self.kind.memo.keep(&self.stage_dir, self.kept);
        let (tails, resolved) = self.preview_refs;
        self.scan.preview_only = resolved.iter().filter(|key| !self.scan.tails.contains(*key)).cloned().collect();
        self.scan.tails.extend(tails);
        self.scan.resolved.extend(resolved);
        self.scan
    }
}

/// A file and the path its references were resolved against: one CAS blob
/// ships under every key whose page has its bytes.
type RefsKey = (PathBuf, Option<String>);

/// One scanned file's references and the stat they were read under. Kept
/// across processes too: `FileStat::vouches_for` judges the stat the same way
/// in any process, and `read_at` is wall-clock time.
#[derive(serde::Serialize, serde::Deserialize)]
struct FileRefs {
    stat: crate::build::stat::FileStat,
    read_at: Option<u64>,
    tails: Vec<String>,
    resolved: Vec<String>,
    /// For an HTML page: its root-relative links, as the link audit reads them.
    hrefs: Vec<String>,
}

#[cfg(test)]
thread_local! {
    /// Files the scans on this thread have read.
    pub(crate) static FILES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Forget what this process holds for `stage`, as a new process starts with
/// nothing.
#[cfg(test)]
pub(crate) fn new_process(stage: &Path) {
    SCANNED.memo.take(stage);
    SHIPPED.memo.take(stage);
}

/// One kind of scan's memo, and the file it is kept in between processes.
struct Kind {
    memo: crate::build::cache::ProcessMemo<HashMap<RefsKey, FileRefs>>,
    file: crate::build::cache::MemoFile,
}

static SCANNED: Kind = Kind {
    memo: crate::build::cache::ProcessMemo::new(crate::build::cache::ROOTS),
    file: crate::build::cache::MemoFile::new("references-stage", 2),
};
static SHIPPED: Kind = Kind {
    memo: crate::build::cache::ProcessMemo::new(crate::build::cache::ROOTS),
    file: crate::build::cache::MemoFile::new("references-shipped", 2),
};

/// The image references in one scanned file's `text`, read both ways
/// [`scan_stage`] reads them, and unioned the same way —
/// suffixes plus resolution against `doc`, the file's site-root-relative
/// path. For a caller asking whether one page shows an image.
pub fn references_in(text: &str, doc: &str) -> HashSet<String> {
    let mut tails = HashSet::new();
    collect_references(text, Some(doc), &mut tails, &mut HashSet::new());
    tails
}

/// The file name of every image a scannable file in the folder names, read
/// from the folder rather than from staging: a build copies those files while
/// its pictures are dispatched, so staging may not hold them yet. Names, not
/// paths, since a copy may move a reference's folders. `None` when anything
/// could not be read, or is in the cloud, where a read would wait for a
/// download: nothing may then be judged unreferenced.
fn names_referenced_in_folder(root: &Path) -> Option<HashSet<String>> {
    let (files, failed) = walk_files(root, |entry| crate::build::scan::classify::left_out_of_site(entry).is_some());
    if !failed.is_empty() {
        return None;
    }
    let mut names = HashSet::new();
    for path in files.iter().filter(|p| is_scanned(p)) {
        if crate::build::icloud::is_evicted(path) {
            return None;
        }
        let bytes = std::fs::read(path).ok()?;
        let Ok(text) = std::str::from_utf8(&bytes) else { continue };
        let doc = path.strip_prefix(root).ok()?.to_string_lossy().into_owned();
        names.extend(references_in(text, &doc).iter().filter_map(|r| r.rsplit('/').next()).map(str::to_string));
    }
    Some(names)
}

/// The sources among `joined` (each a source path and the variant paths its
/// worker will stage) that neither a page of this build's staging nor a file
/// of the folder names, by any of its variants or its own file name. Empty
/// whenever either side could not be read in full. The folder is asked only
/// for sources no staged page names.
pub(crate) fn unnamed_sources<'a>(stage_dir: &Path, memo_dir: &Path, root: &Path, joined: impl Iterator<Item = (&'a str, &'a [String])>) -> HashSet<String> {
    let scan = scan_stage(stage_dir, Some(memo_dir));
    if !scan.unreadable.is_empty() {
        return HashSet::new();
    }
    let unembedded: Vec<_> = joined.filter(|(_, keys)| keys.iter().all(|key| !scan.tails.contains(key.as_str()))).collect();
    if unembedded.is_empty() {
        return HashSet::new();
    }
    let Some(named) = names_referenced_in_folder(root) else { return HashSet::new() };
    let is_named = |path: &str| path.rsplit('/').next().is_some_and(|name| named.contains(name));
    unembedded.into_iter().filter(|(source, keys)| !std::iter::once(*source).chain(keys.iter().map(String::as_str)).any(is_named)).map(|(source, _)| source.to_string()).collect()
}

/// Two spellings of the same token class, differing only in whether `'` ends
/// a token — see the discussion in [`scan_stage`]: each alone
/// has a false negative the other does not, and the union of the two has
/// neither. Compiled once per process.
fn token_regexes() -> &'static [regex::Regex; 2] {
    static RES: std::sync::OnceLock<[regex::Regex; 2]> = std::sync::OnceLock::new();
    RES.get_or_init(|| {
        [
            r#"[A-Za-z0-9_%\x{80}-\x{10FFFF}][^\s"'<>():]*\.(?i:webp|png|jpe?g|gif|svg|avif)"#,
            r#"[A-Za-z0-9_%\x{80}-\x{10FFFF}][^\s"<>():]*\.(?i:webp|png|jpe?g|gif|svg|avif)"#,
        ]
        .map(|p| regex::Regex::new(p).expect("static regex"))
    })
}

/// One file's share of [`scan_stage`]: every token in `text`,
/// into `tails` (suffixes and resolution, unioned) and `resolved`
/// (resolution only). `doc` is the file's site-root-relative path; without
/// it only the suffix reading is possible.
fn collect_references(
    text: &str,
    doc: Option<&str>,
    tails: &mut HashSet<String>,
    resolved: &mut HashSet<String>,
) {
    for m in token_regexes().iter().flat_map(|re| re.find_iter(text)) {
        // The token charset excludes `:`, so an absolute URL's scheme
        // (`https:`) can never be PART of a match — but the regex still
        // finds a match starting right after "//", e.g. the
        // `example.com/x.webp` tail of `https://example.com/x.webp`.
        // That tail's suffixes would otherwise collide with a same-named
        // local file's key. Reject any match immediately preceded by
        // `//` (covers `https://`, `http://`, and protocol-relative
        // `//`) so an external URL can never falsely protect a local
        // orphan.
        if text.as_bytes()[..m.start()].ends_with(b"//") {
            continue;
        }
        // The start class cannot begin a token on `/` or `.`, so a match
        // never carries its own `/`, `./` or `../` prefix. Taken back here,
        // or the resolution below reads `/a/b/x.webp` on a page in `a/b/`
        // as `a/b/a/b/x.webp`, and `../x.webp` as a sibling of the page.
        // The suffix reading strips the prefix again, so it is unchanged.
        let prefix = text.as_bytes()[..m.start()]
            .iter()
            .rev()
            .take_while(|b| matches!(b, b'.' | b'/'))
            .count();
        let Some(decoded) = decode_reference(&text[m.start() - prefix..m.end()]) else {
            continue;
        };
        // Two readings of the same token, unioned, because neither alone
        // is complete and invariant 6 only permits erring wide.
        //
        // SUFFIXES of the token cover a reference written DEEPER than the
        // key — a page at `a/b/c/` writing `../../../assets/x.webp` — and
        // a data file listing site-root-relative keys without a leading
        // `/`.
        //
        // RESOLUTION against the file the token was found in covers the
        // opposite direction, which suffixes structurally cannot: a
        // reference written SHALLOWER than the key. That is the ordinary
        // shape for every non-HTML scanned type, whose URLs are relative
        // to their own file — `gallery/style.css` with
        // `url(assets/x.webp)` means `gallery/assets/x.webp`, and by
        // suffixes alone it reads as `assets/x.webp`, matches no key, and
        // the live reference is pruned. That used to be a
        // deletion the next build undid; now the verdict is persisted and
        // `suppressed_variants` reads it back through this same set, so
        // the variant would stay missing while a stylesheet still asks
        // for it. `resolve_to_root_relative` is the canonical resolver
        // (it already backs frontmatter `cover:`), so this is one call,
        // not a second implementation.
        tails.extend(path_suffixes(&strip_relative_prefixes(&decoded)));
        if let Some(doc) = doc {
            let resolved_key =
                crate::build::markdown::html_post::resolve_to_root_relative(&decoded, doc);
            if !resolved_key.is_empty() {
                tails.insert(resolved_key.clone());
                resolved.insert(resolved_key);
            }
        }
    }
}

/// The `.webp` variants a producer must NOT put back into `stage_dir`.
///
/// ONE authority, three readers. The ship-time prune is the only pass in the
/// build that knows what "referenced" means with full information — it runs
/// after every plugin, notebook and feed has written into staging — and its
/// verdict is persisted as `SiteHashes::pruned_image_outputs`. This function
/// hands that verdict to the two producers that run EARLIER and would
/// otherwise each derive their own answer from the disk scan: the image
/// encoder in `run_image_conversion`, and the fingerprint-skip self-heal in
/// `dispatch_image_conversions`.
///
/// Before this fix both derived it themselves, from `scan.rs`'s walk of every
/// image file under the vault, so on any site holding an unreferenced image
/// the producers and the prune disagreed by construction and each build
/// re-created exactly what the previous build had deleted. Measured on
/// riverbend 2026-08-19: sixteen consecutive builds, each logging `self-heal:
/// re-materialized 96 staged .webp file(s)` and then `orphan prune: removed 96
/// unreferenced .webp file(s), 3553600 bytes freed` — identical counts,
/// identical bytes, work that could never settle.
///
/// Suppression takes nothing away. Every key in `previous_pruned` is ALREADY
/// absent from staging, because the prune deleted it; declining to re-make it
/// cannot strand a reference that would otherwise have resolved. That is what
/// makes reading a carried verdict safe here even though this call site cannot
/// see the whole staging tree yet.
///
/// The one thing it must still notice is a reference that appeared since, and
/// the scan below is the current build's staging tree — which by this point
/// already holds the rendered pages, the notebook output and whatever the
/// enhance hook wrote, all of which run before the media phase. The one thing
/// it can miss is a reference inside a file the background asset copy has not
/// finished writing: that worker runs CONCURRENTLY with the image worker
/// (`pipeline.rs`, workers 1 and 3 in the same `JoinSet`), so a `.css`/`.js`
/// copied verbatim from the vault may or may not be on disk yet. That is a
/// race with a bounded cost, not a hole: the ship-time prune sees the file,
/// declines to delete the key, and drops it from the verdict, so the next
/// build produces it again — one build of latency, never a permanent
/// deletion. Per invariant 6, the failure this must never produce is a false
/// NEGATIVE, and both paths out are biased against one.
pub fn suppressed_variants(
    stage_dir: &Path,
    previous_pruned: &HashSet<String>,
    memo_dir: Option<&Path>,
) -> HashSet<String> {
    if previous_pruned.is_empty() {
        return HashSet::new(); // cold vault / first build — nothing judged yet
    }
    let scan = scan_stage(stage_dir, memo_dir);
    if !scan.unreadable.is_empty() {
        // The scan is blind to part of the tree, so "no reference here" is not
        // an answer — suppress nothing and let the producers re-make every
        // carried key. Costs one build's encoding; the alternative withholds a
        // variant whose only reference may sit in the file that would not read.
        return HashSet::new();
    }
    previous_pruned
        .iter()
        .filter(|k| !scan.tails.contains(k.as_str()))
        .cloned()
        .collect()
}

/// Every `.webp` key in `image_outputs` whose normalized path is not among
/// `referenced_tails`.
///
/// Pure set arithmetic, and deliberately so: the keys it returns leave the
/// sealed manifest, and `ship_phase` copies `sealed.files()` and nothing else,
/// so dropping the entry is already the whole of "this variant does not ship".
/// This used to unlink the staged file here as well, which is a write into the
/// directory the preview server is reading — see the sweep in
/// `build::pipeline`, which does the unlinking at the next build's start.
pub fn orphaned_webp_keys(
    image_outputs: &HashSet<String>,
    referenced_tails: &HashSet<String>,
) -> HashSet<String> {
    image_outputs
        .iter()
        // `.png`/`.jpg` are the raster fallback tier — see module docs.
        .filter(|key| key.ends_with(".webp"))
        .filter(|key| !referenced_tails.contains(key.as_str()))
        .cloned()
        .collect()
}

/// Decode an extracted token to a path via the shared HTML-reference
/// normalizer ([`moss_core::resolve::fuzzy_path::decode_html_reference_path`]),
/// which every pass deriving an asset key from emitted HTML must use so their
/// keys cannot disagree. Returns `None` for anything that is not a same-site
/// path (an address in any URI scheme, or protocol-relative).
fn decode_reference(raw: &str) -> Option<String> {
    if moss_core::resolve::link_class::has_scheme(raw) || raw.starts_with("//") {
        return None;
    }
    let path_only = moss_core::resolve::fuzzy_path::decode_html_reference_path(raw);
    if path_only.is_empty() {
        None
    } else {
        Some(path_only)
    }
}

/// Drop a leading `/` and any run of `./` / `../`, leaving the tail whose
/// suffixes are compared against manifest keys.
fn strip_relative_prefixes(path: &str) -> String {
    let mut s = path.strip_prefix('/').unwrap_or(path);
    loop {
        if let Some(rest) = s.strip_prefix("../") {
            s = rest;
        } else if let Some(rest) = s.strip_prefix("./") {
            s = rest;
        } else {
            break;
        }
    }
    s.to_string()
}

/// All path-component suffixes of `path`, most-specific first:
/// `"a/b/c.webp"` → `["a/b/c.webp", "b/c.webp", "c.webp"]`.
///
/// The matcher only needs membership, so the caller flattens these into one
/// `HashSet` rather than caring about order — this is what makes a reference
/// written at a different relative-`../` depth than the manifest's
/// site-root-relative key still resolve as a match.
fn path_suffixes(path: &str) -> impl Iterator<Item = String> + '_ {
    let parts: Vec<&str> = path.split('/').collect();
    (0..parts.len()).map(move |i| parts[i..].join("/"))
}

/// Every file under `root` that `skip` does not leave out, plus every path the
/// walk could not read. A symlink is listed, never followed, so a cycle ends.
///
/// An unreadable directory hides a whole subtree of possible references, so it
/// is the same blindness as an unreadable file and travels out the same way —
/// see [`ReferenceScan`].
fn walk_files(root: &Path, skip: impl Fn(&walkdir::DirEntry) -> bool) -> (Vec<std::path::PathBuf>, Vec<std::path::PathBuf>) {
    let mut out = Vec::new();
    let mut failed = Vec::new();
    for entry in walkdir::WalkDir::new(root).into_iter().filter_entry(|e| !skip(e)) {
        match entry {
            Ok(e) if !e.file_type().is_dir() => out.push(e.into_path()),
            Ok(_) => {}
            Err(e) => failed.push(e.path().unwrap_or(root).to_path_buf()),
        }
    }
    (out, failed)
}

#[cfg(test)]
#[path = "orphan_prune_tests.rs"]
mod tests;
