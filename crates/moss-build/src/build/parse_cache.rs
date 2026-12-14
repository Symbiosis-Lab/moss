//! Loop A parse cache.
//!
//! Measurement showed Loop A — read + Obsidian-resolve + parse, `render/blocking.rs` —
//! at ~70-74% of render wall time (~16-18s of ~22s on a 216-page site
//! vault). The render skip only ever skips Loop B, so a one-file save still paid for
//! parsing all 216 pages. This module lets an unchanged page replay the
//! `ParsedDocument` the previous build produced instead.
//!
//! # The snapshot boundary
//!
//! An entry is the `ParsedDocument` **exactly as Loop A's per-file work leaves
//! it**, strictly before any whole-corpus "Reduce" pass (`uid_dedup::assign_note_ids`,
//! `resolve_duplicate_slugs_with_lang`, `apply_cascade`,
//! `populate_direct_children_sorts`, `folder_embed::expand_markers_in_documents`,
//! `email::stamp_inline_subscribe_scopes`, translation-linking). Those passes then run over the assembled vector —
//! some entries replayed, some fresh — unchanged in shape, every build, exactly
//! as today. Caching a POST-Reduce document would carry another page's
//! inherited cascade/translation state forward, which is why the boundary is
//! the whole soundness argument here.
//!
//! # Where the store lives
//!
//! In memory for the life of the process, holding ONE root's entries (a
//! folder switch replaces it rather than accumulating), and in a file kept
//! for the next process (`persist`). The app proves an unchanged site from
//! its seal when it opens and builds nothing, so without the file the first
//! edit of every session would parse every page.
//!
//! A sealed build hands its entries to its own seal, which writes them once
//! that generation is promoted: off the edit path, in the seal's debounced
//! phase, which a folder close, switch or quit also completes. The file names
//! that generation. A process reads it only at its first eligible build of
//! the root, and only when a proof showed that nothing but page text moved
//! since that same seal ([`note_proven_seal`]): the open's stop at its
//! entry, or a build proved from the manifest. The per-page checks below then
//! run as for an entry kept in memory. Without that proof an image could have
//! changed between the two processes while no page did, and a replayed page
//! would carry the old image's dimensions.
//!
//! `persist` names every `ParsedDocument` field explicitly, so a new field
//! requires a capture decision. Supported values use its own serde shape plus
//! the fields that shape skips. Typed fields, AST-backed render plans and
//! later-pass term cards, term lines or section accents are not kept: a page
//! holding any of them is parsed again.
//!
//! # Validity
//!
//! An entry for X is replayable when, and only when:
//!
//! * the build is eligible at all (see [`ParseSession::begin`]),
//! * X's own source bytes hash to what they hashed to when the entry was written,
//! * every file in X's **transitive embed closure** still hashes to what it
//!   hashed to then. Transclusion splices a target's raw bytes into the host's
//!   markdown before parsing, so a host whose own bytes never moved can still
//!   need a reparse. The closure is computed with
//!   [`moss_core::dep_graph::DepGraph::embed_closure`] over
//!   `ParsedDocument::embed_deps`, which is a multi-hop walk: `index.md` embeds
//!   `a.md` embeds `b.md` means editing `b.md` misses `index.md` too. (Filtering
//!   the raw pair list on `index.md` — the obvious-looking implementation —
//!   returns only `a.md`.) Note the depth-2 invalidation is a conservative
//!   over-approximation, not a correctness requirement: the live resolver
//!   splices ONE hop, so `b.md`'s bytes never reach `index.md`'s HTML. The
//!   DEPTH-1 case is the load-bearing one: missing it ships a stale page.
//! * every question the parse asked of the rest of the site (which file a
//!   link or embed names, the URL a page is served at, its folder's inferred
//!   language) still gets the answer it got then ([`Read`]). Re-asking is the
//!   check, so a new page that satisfies a dangling link, a deleted one that
//!   breaks it, or a same-named file that becomes the nearer match reparses
//!   exactly the pages that asked.
//!
//! Content hashes go through [`HashIndex`], the existing `stat → sha256`
//! accelerator, so an unchanged file is not re-read to be hashed. It trusts a
//! hash only for the file's full stat record, so a same-size edit in the same
//! second as the last one is not mistaken for no edit.
//!
//! # What this deliberately does NOT track
//!
//! Loop A also reads per-build inputs that are not any markdown file's bytes
//! and that no page records: `dir_overrides` (folder `url:` overrides),
//! `external_url_map`, `event_level_image_lookup` (image dimensions), the asset
//! snapshot, and site-level flags. The first group is folded into a single
//! build-level [`ParseSession::begin`] fingerprint — a mismatch disables the
//! cache for the WHOLE build (full Loop A, cache refreshed for next time),
//! never a partial reuse.
//!
//! Asset-derived inputs are covered by a coarser rule instead: the cache is
//! gated on `SiteConfig::incremental.parse_cache`, resolved by
//! `ChangeProof::allows_parse_cache_reuse`, which requires every changed
//! path in the batch to be markdown OR on a **parse-irrelevant allowlist**
//! (`css`, `js`, `mjs`, and web-font extensions — see
//! `PARSE_IRRELEVANT_EXTENSIONS` in `build.rs`). An image edit therefore still
//! disables the parse cache for that entire build rather than for the pages
//! that happen to reference it — moss has no per-page asset-dependency
//! tracking. So does any extension nobody has proved parse-irrelevant:
//! unrecognised means ineligible, which is the "over-approximate, never
//! under-approximate" choice. A `.moss/config.toml` edit keeps the cache: the
//! `[site]` values a parse reads are in [`inputs_fingerprint`], and a derived
//! fragment is re-asked per page.
//!
//! The allowlist exists because it was measured. On a real 217-file site a
//! `footer.md` edit spent 94ms in the markdown phase and a
//! `.moss/theme/style.css` edit spent 23-67s — the stylesheet was switching off
//! a cache it cannot invalidate. Stylesheets, scripts and fonts are referenced
//! by the SHELL at render time via `css_version`/`user_css_version`, never read
//! while a document is parsed, and the render side gates them independently
//! (`FacadeCache::asset_versions` → `FullCause::AssetVersionsMoved`).
//!
//! # Kill switch
//!
//! `MOSS_NO_INCREMENTAL` — the same one the render skip uses. It is read once,
//! in `ChangeProof::for_build`, which answers both gates, and delivered here as
//! `SiteConfig::incremental.parse_cache`. There is deliberately no second flag:
//! the two gates differ only in which changed paths they tolerate, and the kill
//! switch turns both off at once, so anyone bisecting "the incremental build
//! served something stale" needs neither to remember a second variable.
//!
//! `MOSS_PARSE_CACHE_SHADOW` is NOT a kill switch — it is the rollout/diagnostic
//! mode described in the design doc: decisions are computed and logged but never
//! acted on (every page is parsed for real), and each would-be hit is verified
//! against the freshly parsed document's facade so a stale reuse shows up as a
//! logged error instead of a wrong page.
//!
//! # A second, unrelated process-lifetime cache lives here too
//!
//! [`math_cache_lookup`]/[`math_cache_store`], near the bottom of this file,
//! are the in-memory level of the math-equation render cache
//! (`markdown::math`'s "Render caching" module doc section) — NOT part of
//! the Loop A parse-cache design above. They are co-located here rather than
//! threaded through [`ParseSession`] because math rendering runs in a later
//! pipeline phase with no session in scope, and because they need none of
//! this module's VALIDITY machinery: a rendered equation is a pure function
//! of its own text (plus two process-wide constants), so a HIT, when there is
//! one, is correct forever — there is no per-build eligibility to gate a
//! lookup on, unlike `entries` above. RETENTION is a separate question, and
//! it does share `ROOT`'s shape: [`math_cache_finish_build`] persists a
//! root-scoped snapshot that gets replaced wholesale on a root switch, the
//! same as `entries`, and additionally drops whichever of a root's own
//! equations are no longer in its corpus — see that function's doc for why
//! the sweep is computed from the build's parsed documents rather than
//! tracked live, and for the production call site (later than
//! `ParseSession::finish`, at the true end of the build).

use crate::build::cache::HashIndex;
use crate::build::stat::FileStat;
use crate::build::markdown::math::TypesetMath;
use crate::build::types::ParsedDocument;
use moss_core::content_graph::{ContentGraph, GraphRead};
use moss_core::dep_graph::DepGraph;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
#[cfg(test)]
use std::{cell::Cell, sync::MutexGuard};

/// One page's replayable parse plus everything needed to prove it still applies.
#[derive(Debug)]
struct ParseCacheEntry {
    /// SHA-256 of the exact final source bytes recorded with this snapshot.
    content_hash: String,
    /// What the parse read beyond its own bytes, each with what it got. The
    /// entry replays only while every one of them still gives that answer.
    reads: Vec<Read>,
    /// Shared with the entry a replay carried it from, so a replayed page is
    /// not copied again. Held in [`kept_shape`]: read it through [`Self::doc`].
    doc: Arc<ParsedDocument>,
    /// The problems the parse reported, which a replay reports again.
    problems: Vec<crate::build::cli_output::Problem>,
    /// Where the kept file already holds this entry, so a save appends only
    /// the entries it does not.
    kept: Mutex<Option<persist::Kept>>,
}

impl ParseCacheEntry {
    fn kept(&self) -> Option<persist::Kept> {
        *self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The document as the parse produced it.
    fn doc(&self) -> ParsedDocument {
        let mut doc = (*self.doc).clone();
        if let Some(plan) = &doc.body_plan {
            doc.html_content = plan.to_html();
        }
        doc
    }
}

/// `doc` as an entry holds it, with the body once: a page with a plan drops
/// `html_content`, which is that plan flattened. A members page is not kept,
/// since its full version is a second parse of other bytes; nor is a page
/// whose two bodies disagree. Either parses again.
fn kept_shape(doc: &ParsedDocument) -> Option<ParsedDocument> {
    if doc.members_full.is_some() {
        return None;
    }
    let mut kept = doc.clone();
    if let Some(plan) = &doc.body_plan {
        if plan.to_html() != doc.html_content {
            return None;
        }
        kept.html_content = String::new();
    }
    Some(kept)
}

/// The reads that outlive this process: a graph identity is stable only within it.
fn lasting(reads: &[Read]) -> impl Iterator<Item = &Read> {
    reads.iter().filter(|read| !matches!(read, Read::GraphIdentity(_)))
}

/// Whether `was` and `now` hold the same lasting reads, in any order: a
/// replay re-derives its embed closure, which can grow through another page.
fn same_reads(was: &[Read], now: &[Read]) -> bool {
    let (was, now): (Vec<&Read>, Vec<&Read>) = (lasting(was).collect(), lasting(now).collect());
    was.len() == now.len() && was.iter().all(|read| now.contains(read))
}

/// One thing a parse read beyond its own bytes, with what it read then.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Read {
    /// A file in the page's transitive embed closure, by content hash.
    /// Materialized at write time so checking it does not re-derive the graph.
    Bytes { path: String, hash: String },
    /// A question asked of the content graph: which file a link names, and
    /// the like. A file added, removed or renamed moves only the answers it
    /// changes, so it reparses only the pages that asked.
    Graph(GraphRead),
    /// The identity of the graph the `Graph` reads were answered by. While it
    /// is unchanged every one of them holds, so they are not re-asked.
    GraphIdentity(u64),
    /// The URL a source path is served at.
    Url { source: String, answer: Option<String> },
    /// The language inferred for the page's folder, which a file entering or
    /// leaving the folder can move.
    FolderLang { folder: String, answer: Option<crate::i18n::Language> },
    /// The file elected home of the page's folder. Read only by a page that
    /// could be that home: in a folder without an index the first file by name
    /// is elected, and no other page's parse depends on which one it is.
    Home { folder: String, answer: Option<String> },
    /// A plugin-derived fragment the page embeds, by the hash of what it read.
    /// The derived text moves with the plugin's version and its options in
    /// `config.toml`, none of which are the source file's bytes.
    Derived { path: String, fragment: String, answer_hash: String },
}

/// What a page reads of `fragment` derived from `path`, as recorded and as re-asked.
fn derived_fragment(derived: Option<&crate::system::derive::site::DerivedSite>, path: &str, fragment: &str) -> moss_core::resolve::embeds::derived::DerivedFragment {
    derived.map_or(moss_core::resolve::embeds::derived::DerivedFragment::Pending, |d| d.read(path, fragment))
}

impl Read {
    fn holds(&self, hasher: &FileHasher, answers: &Answers<'_>) -> bool {
        match self {
            Self::Bytes { path, hash } => hasher.hash(path).as_deref() == Some(hash.as_str()),
            Self::Graph(read) => {
                #[cfg(test)]
                GRAPH_REASKS.with(|n| n.set(n.get() + 1));
                read.holds(answers.graph)
            }
            Self::GraphIdentity(_) => true,
            Self::Url { source, answer } => answers.page_map.get(source) == answer.as_ref(),
            Self::FolderLang { folder, answer } => answers.folder_languages.get(folder) == answer.as_ref(),
            Self::Home { folder, answer } => answers.home_of(folder) == answer.as_deref(),
            Self::Derived { path, fragment, answer_hash } => {
                crate::build::facade::debug_hash(&derived_fragment(answers.derived, path, fragment)) == *answer_hash
            }
        }
    }
}

/// This build's answers to what a parse reads of the rest of the site.
pub struct Answers<'a> {
    pub graph: &'a ContentGraph,
    pub page_map: &'a HashMap<String, String>,
    pub folder_languages: &'a HashMap<String, crate::i18n::Language>,
    pub home_winners: &'a std::collections::HashSet<String>,
    pub derived: Option<&'a crate::system::derive::site::DerivedSite>,
}

impl Answers<'_> {
    fn home_of(&self, folder: &str) -> Option<&str> {
        self.home_winners.iter().map(String::as_str).find(|winner| crate::build::scan::page_map::folder_of(winner) == folder)
    }

    /// Whether `path` is named like its folder's home, sits at the root, or
    /// is served at its folder's own address (a `home: true` page).
    fn could_be_home(&self, path: &str, folder: &str) -> bool {
        let stem = Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
        let folder_index = if folder.is_empty() { "index.html".to_owned() } else { format!("{folder}/index.html") };
        folder.is_empty()
            || moss_core::home::is_home_file(&stem, folder.rsplit('/').next().unwrap_or(folder))
            || self.page_map.get(path) == Some(&folder_index)
    }
}

/// One root's cached Loop A output, plus the build-level input fingerprint the
/// entries were produced under.
#[derive(Debug, Clone, Default)]
struct ParseCache {
    inputs_fingerprint: String,
    entries: HashMap<String, Arc<ParseCacheEntry>>,
}

/// What the process knows about the one root it is building. Switching folders
/// replaces the whole record, so this does not grow with the folders opened.
struct RootParse {
    root: PathBuf,
    /// The last build's cache, which the next build replays.
    cache: Option<Arc<ParseCache>>,
    /// The last build's seal has not yet taken `cache` ([`take_for_seal`]).
    unsealed: bool,
    /// A seal generation that nothing but page text has moved since, as a
    /// proof showed it. The next [`ParseSession::begin`] takes it whether or
    /// not that build may consult the cache, so a build that changed an image
    /// in between leaves no proof for the one after it.
    proven: Option<String>,
}

static ROOT: Mutex<Option<RootParse>> = Mutex::new(None);

/// The record for `root`, replacing one kept for another root.
fn root_record<'a>(slot: &'a mut Option<RootParse>, root: &Path) -> &'a mut RootParse {
    if slot.as_ref().is_none_or(|r| r.root != root) {
        *slot = Some(RootParse { root: root.to_path_buf(), cache: None, unsealed: false, proven: None });
    }
    slot.as_mut().expect("just set")
}

mod persist;

/// Record that `generation`'s seal holds for `root` but for page text: the
/// next build of `root` may start from the cache kept for that generation.
pub(crate) fn note_proven_seal(root: &Path, generation: String) {
    if let Ok(mut slot) = ROOT.lock() {
        root_record(&mut slot, root).proven = Some(generation);
    }
}

/// The cache kept in a file for the seal generation a proof showed holds.
fn kept_for(root: &Path, generation: String) -> Option<Arc<ParseCache>> {
    let _trace = crate::build::phase::PhaseTrace::start("parse_cache_load");
    let started = std::time::Instant::now();
    let kept = persist::read(&crate::moss_paths::MossPaths::new(root).memo_dir(), &generation)?;
    log::info!(target: "incremental", "parse cache: {} pages loaded from the kept cache in {:?}", kept.entries.len(), started.elapsed());
    Some(Arc::new(kept))
}

/// One build's parse cache, carried to its seal.
pub(crate) struct KeptParse(Arc<ParseCache>);

impl KeptParse {
    /// Keep it in `memo_dir` as the parse of the generation sealed as `generation`.
    pub(crate) fn write(&self, memo_dir: &Path, generation: &str) {
        persist::write(memo_dir, generation, &self.0);
    }
}

/// The cache the build of `root` that is sealing now left, if it left one.
pub(crate) fn take_for_seal(root: &Path) -> Option<KeptParse> {
    let mut slot = ROOT.lock().ok()?;
    let record = slot.as_mut().filter(|r| r.root == root && r.unsealed)?;
    record.unsealed = false;
    record.cache.clone().map(KeptParse)
}

/// What the last build's parse cache did. Read by tests and by anyone reading
/// the `incremental` log target.
static LAST_STATS: Mutex<Option<ParseCacheStats>> = Mutex::new(None);

/// Outcome of one build's parse-cache pass.
#[derive(Debug, Clone, Default)]
pub struct ParseCacheStats {
    /// Was the cache eligible to be consulted at all this build?
    pub eligible: bool,
    /// Why not, when `eligible` is false.
    pub reason: String,
    /// Running in `MOSS_PARSE_CACHE_SHADOW` mode — decisions logged, never used.
    pub shadow: bool,
    /// Pages Loop A considered.
    pub total: usize,
    /// Pages whose cached parse was (or, in shadow mode, would have been) reused.
    pub hits: usize,
    /// Source paths that were parsed for real, sorted.
    pub misses: Vec<String>,
    /// Shadow-mode failures: a page the cache called a HIT whose freshly parsed
    /// facade does NOT match the cached one. Must always be empty; a non-empty
    /// list means flipping to real reuse would serve a stale page.
    pub stale_hits: Vec<String>,
}

impl ParseCacheStats {
    /// Was this page reparsed this build?
    pub fn missed(&self, path: &str) -> bool {
        self.misses.iter().any(|p| p == path)
    }
}

/// The last completed build's parse-cache outcome, or `None` before any build.
pub fn last_stats() -> Option<ParseCacheStats> {
    LAST_STATS.lock().ok().and_then(|s| s.clone())
}

/// Forget everything. Test-only lever: cargo runs a test binary's tests in one
/// process, so two tests over two temp vaults would otherwise share a store.
pub fn reset_for_tests() {
    #[cfg(test)]
    assert!(cache_test_is_active(), "reset_for_tests requires store_lock_for_tests");
    ROOT.lock().unwrap_or_else(|e| e.into_inner()).take();
    #[cfg(test)]
    if let Ok(mut stats) = LAST_STATS.lock() {
        *stats = None;
    }
}

/// Every document the store holds, as the next build would replay it.
#[cfg(test)]
pub(crate) fn cached_documents() -> Vec<ParsedDocument> {
    let slot = ROOT.lock().unwrap_or_else(|e| e.into_inner());
    slot.iter().flat_map(|r| r.cache.iter()).flat_map(|cache| cache.entries.values().map(|entry| entry.doc())).collect()
}

/// Opt a test into owning the process-global parse cache.
///
/// Only the focused parse-cache stories take this guard. Other test builds do
/// not publish their disabled or incidental cache sessions into the singleton.
#[cfg(test)]
pub(crate) fn store_lock_for_tests() -> ParseCacheTestGuard {
    static LOCK: Mutex<()> = Mutex::new(());
    let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    CACHE_TEST_ACTIVE.with(|active| {
        assert!(!active.replace(true), "nested parse-cache test guards are unsupported");
    });
    ParseCacheTestGuard { _lock: lock }
}

#[cfg(test)]
thread_local! {
    static CACHE_TEST_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

#[cfg(test)]
pub(crate) struct ParseCacheTestGuard {
    _lock: MutexGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for ParseCacheTestGuard {
    fn drop(&mut self) {
        CACHE_TEST_ACTIVE.with(|active| active.set(false));
    }
}

#[cfg(test)]
pub(crate) fn cache_test_is_active() -> bool {
    CACHE_TEST_ACTIVE.with(Cell::get)
}

/// Content hashing for the current build, memoized.
///
/// Memoization is not just a speed-up: `finish` must record for X exactly the
/// final bytes whose evidence travels in the cached document.
struct FileHasher {
    root: PathBuf,
    index: Mutex<HashIndex>,
    computed: Mutex<HashMap<String, Option<Hashed>>>,
}

/// A file's hash with the stat taken before the bytes were hashed, when known:
/// together they are the manifest's record of the bytes a cached parse came from.
#[derive(Clone)]
struct Hashed {
    hash: String,
    stat: Option<FileStat>,
}

impl FileHasher {
    fn new(root: &Path, index: HashIndex) -> Self {
        Self {
            root: root.to_path_buf(),
            index: Mutex::new(index),
            computed: Mutex::new(HashMap::new()),
        }
    }

    /// SHA-256 of `relative_path`'s current bytes, or `None` if it can't be
    /// read (a missing embed target, say — which every caller must treat as
    /// "cannot prove unchanged", i.e. a miss).
    fn hash(&self, relative_path: &str) -> Option<String> {
        self.hashed(relative_path).map(|h| h.hash)
    }

    fn hashed(&self, relative_path: &str) -> Option<Hashed> {
        if let Some(hit) = self
            .computed
            .lock()
            .ok()
            .and_then(|c| c.get(relative_path).cloned())
        {
            return hit;
        }
        let computed = self.compute(relative_path);
        if let Ok(mut cache) = self.computed.lock() {
            cache.insert(relative_path.to_string(), computed.clone());
        }
        computed
    }

    fn compute(&self, relative_path: &str) -> Option<Hashed> {
        self.compute_with(relative_path, |abs| std::fs::read(abs).ok())
    }

    /// [`compute`](Self::compute) with the read passed in, so a test can change the
    /// file between the read and the record. The index does the rest — stat before the
    /// read, no read of a page still in the cloud, the record — as it does for every
    /// other reader of it. Rayon's Loop A calls this from many threads; the index
    /// lock is held across a miss's read (a page is small), and a hit, the usual
    /// answer, holds it only for the lookup.
    fn compute_with(&self, relative_path: &str, read: impl FnOnce(&Path) -> Option<Vec<u8>>) -> Option<Hashed> {
        let abs = crate::build::scan::path_collision::on_disk(&self.root, relative_path);
        // A hit is a stat and a lookup: stat outside the lock, so the threads
        // asking about different pages do not queue behind each other's stat.
        let stat = FileStat::of(&std::fs::metadata(&abs).ok()?);
        let mut index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(hash) = index.lookup(relative_path, &stat) {
            return Some(Hashed { hash: hash.to_owned(), stat: Some(stat) });
        }
        index
            .hash_and_record(
                &stat,
                &abs,
                relative_path,
                |path| read(path).map(|bytes| format!("{:x}", Sha256::digest(&bytes))).ok_or_else(|| "unreadable".to_string()),
                crate::build::icloud::is_still_in_the_cloud,
            )
            .ok()
            .map(|hash| Hashed { hash, stat: Some(stat) })
    }

    /// Memoize the hash of bytes the caller has ALREADY read, without touching
    /// the stat-keyed index.
    ///
    /// The caller passes the bytes it parsed, so cache identity and source
    /// evidence agree with the bytes the next build reads.
    ///
    /// With the file's `stat` from before those bytes were read (or from the
    /// write that put them there) and a clock sampled before that, the hash is
    /// recorded in the index too — otherwise a build that parsed every page
    /// leaves no page in it, and the next one reads and hashes them all again.
    fn note_bytes(&self, relative_path: &str, bytes: &[u8], stat: Option<FileStat>, recorded_at: Option<u64>) {
        let hash = format!("{:x}", Sha256::digest(bytes));
        if let Some(stat) = stat {
            let mut index = self.index.lock().unwrap_or_else(|e| e.into_inner());
            index.update_read_at(relative_path.to_string(), &stat, hash.clone(), recorded_at);
        }
        if let Ok(mut cache) = self.computed.lock() {
            cache.insert(relative_path.to_string(), Some(Hashed { hash, stat }));
        }
    }

    fn into_index(self) -> HashIndex {
        self.index.into_inner().unwrap_or_else(|e| e.into_inner())
    }
}

/// One build's use of the parse cache. Created before Loop A, consumed after it.
pub struct ParseSession {
    root: PathBuf,
    index_path: PathBuf,
    /// The previous build's cache, present only when this build may consult it.
    previous: Option<Arc<ParseCache>>,
    inputs_fingerprint: String,
    shadow: bool,
    hasher: FileHasher,
    /// When this session began, before Loop A read any page: the recording
    /// clock for the page hashes [`Self::note_source_bytes`] records.
    began_at: Option<u64>,
    /// Decisions taken during Loop A: `path → hit`.
    decisions: Mutex<HashMap<String, bool>>,
    /// Each page's reads this build, from its parse or carried with its replay.
    reads: Mutex<HashMap<String, Vec<Read>>>,
    /// Each page's problems this build, from its parse or its replay.
    problems: Mutex<HashMap<String, Vec<crate::build::cli_output::Problem>>>,
    /// Pages that showed a block that is not final (derived text still being read).
    withheld: Mutex<std::collections::HashSet<String>>,
    stats: Mutex<ParseCacheStats>,
    #[cfg(test)]
    publish_global_cache: bool,
}

impl ParseSession {
    /// Open the parse cache for this build.
    ///
    /// `enabled` is `SiteConfig::incremental.parse_cache` — already false for
    /// every entry point but a watch rebuild whose whole batch is markdown or
    /// parse-irrelevant, and false whenever `MOSS_NO_INCREMENTAL` is set. `inputs_fingerprint` covers Loop A's
    /// non-content inputs (see [`inputs_fingerprint`]); a change disables reuse
    /// for the whole build while still refreshing the cache for the next one.
    pub fn begin(
        root: &Path,
        index_path: &Path,
        enabled: bool,
        inputs_fingerprint: String,
    ) -> Self {
        let shadow = std::env::var("MOSS_PARSE_CACHE_SHADOW").is_ok();
        let (held, proven) = ROOT
            .lock()
            .ok()
            .and_then(|mut slot| slot.as_mut().filter(|r| r.root == root).map(|r| (r.cache.clone(), r.proven.take())))
            .unwrap_or_default();
        let stored = held.or_else(|| kept_for(root, proven.filter(|_| enabled)?));

        let (previous, reason) = if !enabled {
            (None, "not an incremental-eligible build".to_string())
        } else {
            match stored {
                None => (None, "cold cache (no previous build in this process, none kept for a proved seal)".to_string()),
                Some(cache) if cache.inputs_fingerprint != inputs_fingerprint => (
                    None,
                    "build-level parse inputs changed (page_map/url overrides/site flags)"
                        .to_string(),
                ),
                Some(cache) => (Some(cache), String::new()),
            }
        };

        let stats = ParseCacheStats {
            eligible: previous.is_some(),
            reason,
            shadow,
            ..Default::default()
        };

        Self {
            root: root.to_path_buf(),
            index_path: index_path.to_path_buf(),
            previous,
            inputs_fingerprint,
            shadow,
            hasher: FileHasher::new(root, HashIndex::load(index_path)),
            began_at: crate::build::stat::recording_clock(),
            decisions: Mutex::new(HashMap::new()),
            reads: Mutex::new(HashMap::new()),
            problems: Mutex::new(HashMap::new()),
            withheld: Mutex::new(std::collections::HashSet::new()),
            stats: Mutex::new(stats),
            #[cfg(test)]
            publish_global_cache: enabled && cache_test_is_active(),
        }
    }

    /// True when nothing this build can consult the cache — Loop A callers can
    /// skip the per-file lookup entirely.
    pub fn is_cold(&self) -> bool {
        self.previous.is_none()
    }

    /// The cached parse for `relative_path`, if it provably still applies.
    ///
    /// Records the decision either way. Returns `None` in shadow mode even on a
    /// hit, so the caller always does the real work — the decision is still
    /// recorded, and [`Self::verify_shadow`] checks it against the real parse.
    pub fn lookup(&self, relative_path: &str, answers: &Answers<'_>) -> Option<ParsedDocument> {
        let hit = self.decide(relative_path, answers);
        if let Ok(mut decisions) = self.decisions.lock() {
            decisions.insert(relative_path.to_string(), hit.is_some());
        }
        if self.shadow {
            return None;
        }
        let (doc, problems) = hit?;
        problems.iter().for_each(crate::build::cli_output::Problem::report);
        self.note_problems(relative_path, problems);
        Some(doc)
    }

    fn decide(&self, relative_path: &str, answers: &Answers<'_>) -> Option<(ParsedDocument, Vec<crate::build::cli_output::Problem>)> {
        let previous = self.previous.as_ref()?;
        let entry = previous.entries.get(relative_path)?;
        if self.hasher.hash(relative_path).as_deref() != Some(entry.content_hash.as_str()) {
            return None;
        }
        let identity = answers.graph.identity();
        let same_graph = entry.reads.contains(&Read::GraphIdentity(identity));
        let mut to_check = entry.reads.iter().filter(|read| !(same_graph && matches!(read, Read::Graph(_))));
        if !to_check.all(|read| read.holds(&self.hasher, answers)) {
            return None;
        }
        // Embed bytes are re-derived at `finish` from this build's closure, and
        // the identity is this build's: every graph read was just shown to hold.
        let carried = entry.reads.iter().filter(|read| !matches!(read, Read::Bytes { .. } | Read::GraphIdentity(_))).cloned();
        self.note_reads(relative_path, carried.chain([Read::GraphIdentity(identity)]));
        Some((entry.doc(), entry.problems.clone()))
    }

    /// Run `parse` for `relative_path`, recording what it asked of the rest of
    /// the site: each question put to the graph, the URL of the page itself
    /// and of every page a link resolved to, and its folder's language.
    pub fn recording<R>(&self, relative_path: &str, answers: &Answers<'_>, parse: impl FnOnce() -> R) -> R {
        let ((value, graph_reads), problems) =
            crate::build::cli_output::recorded_problems(|| moss_core::content_graph::recorded(parse));
        self.record(relative_path, graph_reads, answers);
        match problems {
            Some(problems) => self.note_problems(relative_path, problems),
            None => self.withhold(relative_path),
        }
        value
    }

    fn note_problems(&self, relative_path: &str, problems: Vec<crate::build::cli_output::Problem>) {
        if let Ok(mut all) = self.problems.lock() {
            all.entry(relative_path.to_owned()).or_default().extend(problems);
        }
    }

    fn record(&self, relative_path: &str, graph_reads: Vec<GraphRead>, answers: &Answers<'_>) {
        let url = |source: &str| Read::Url { source: source.to_owned(), answer: answers.page_map.get(source).cloned() };
        let folder = crate::build::scan::page_map::folder_of(relative_path);
        let mut reads = vec![url(relative_path), Read::GraphIdentity(answers.graph.identity())];
        if answers.could_be_home(relative_path, &folder) {
            reads.push(Read::Home { folder: folder.clone(), answer: answers.home_of(&folder).map(str::to_owned) });
        }
        reads.push(Read::FolderLang { answer: answers.folder_languages.get(&folder).copied(), folder });
        reads.extend(graph_reads.iter().filter_map(GraphRead::resolved_path).map(url));
        reads.extend(graph_reads.into_iter().map(Read::Graph));
        self.note_reads(relative_path, reads);
    }

    /// Read `fragment` derived from `path` for `relative_path`'s parse, and record what it read.
    pub(crate) fn read_derived(
        &self,
        relative_path: &str,
        derived: Option<&crate::system::derive::site::DerivedSite>,
        path: &str,
        fragment: &str,
    ) -> moss_core::resolve::embeds::derived::DerivedFragment {
        let state = derived_fragment(derived, path, fragment);
        let answer_hash = crate::build::facade::debug_hash(&state);
        self.note_reads(relative_path, [Read::Derived { path: path.to_owned(), fragment: fragment.to_owned(), answer_hash }]);
        state
    }

    fn note_reads(&self, relative_path: &str, reads: impl IntoIterator<Item = Read>) {
        if let Ok(mut all) = self.reads.lock() {
            let page = all.entry(relative_path.to_owned()).or_default();
            for read in reads {
                if !page.contains(&read) {
                    page.push(read);
                }
            }
        }
    }

    /// The manifest's record of each page this build replayed from the cache:
    /// the hash the replay was validated against, with the stat taken before
    /// that hash. The previous manifest cannot stand in for it: until the last
    /// build's seal writes it, it can describe older bytes than the cached parse.
    pub fn replayed_sources(&self) -> Vec<(String, crate::build::types::SourceMetadata)> {
        if self.shadow {
            return Vec::new();
        }
        let replayed: Vec<String> = self.decisions.lock().map(|d| d.iter().filter(|(_, hit)| **hit).map(|(path, _)| path.clone()).collect()).unwrap_or_default();
        replayed
            .into_iter()
            .filter_map(|path| {
                // A hit was proved by `compute_with`, which memoizes the stat
                // with the hash; a page missing here would be recorded at the
                // previous manifest's hash instead of the one it rendered from.
                let replayed = self.hasher.hashed(&path).and_then(|Hashed { hash, stat }| Some((hash, stat?)));
                debug_assert!(replayed.is_some(), "replayed page {path} has no memoized hash and stat");
                replayed.map(|(hash, stat)| (path, crate::build::types::SourceMetadata::from_stat(hash, stat)))
            })
            .collect()
    }

    /// Tell the session what a page's source bytes were at the moment Loop A
    /// parsed them (see [`FileHasher::note_bytes`] for why this is not the same
    /// as hashing the file again afterwards). `stat` is the file's stat from
    /// before those bytes were read, or `None` when they are not what the file
    /// holds; with it, the hash is recorded for the next build as well.
    pub fn note_source_bytes(&self, relative_path: &str, bytes: &[u8], stat: Option<FileStat>) {
        self.hasher.note_bytes(relative_path, bytes, stat, self.began_at);
    }

    /// Shadow-mode falsifier: a page the cache called a HIT must parse to the
    /// same facade it was cached with. Called after the real parse; a no-op
    /// outside shadow mode.
    pub fn verify_shadow(&self, relative_path: &str, fresh: &ParsedDocument) {
        if !self.shadow {
            return;
        }
        let Some(previous) = self.previous.as_ref() else {
            return;
        };
        let was_hit = self
            .decisions
            .lock()
            .ok()
            .and_then(|d| d.get(relative_path).copied())
            .unwrap_or(false);
        if !was_hit {
            return;
        }
        let Some(entry) = previous.entries.get(relative_path) else {
            return;
        };
        if crate::build::facade::compute_page_facade(&entry.doc())
            != crate::build::facade::compute_page_facade(fresh)
        {
            log::error!(
                target: "incremental",
                "parse-cache SHADOW STALE HIT: {relative_path} would have replayed a parse that no longer matches"
            );
            if let Ok(mut stats) = self.stats.lock() {
                stats.stale_hits.push(relative_path.to_string());
            }
        }
    }

    /// Keep `path`'s parse out of this build's cache entries.
    pub fn withhold(&self, path: &str) {
        self.withheld.lock().map(|mut w| w.insert(path.to_string())).ok();
    }

    /// Record this build's Loop A output as the next build's cache, publish
    /// stats, and persist the hash index.
    ///
    /// `documents` must be the PRE-Reduce snapshot — see the module docs.
    pub fn finish(self, documents: &[ParsedDocument]) {
        // Group every recorded transclusion pair by its immediate embedder, so
        // multi-hop chains are walked, not filtered. Pairs repeat once per
        // ancestor; `with_embed_pairs` collapses them.
        let pairs: Vec<(&str, &str)> = documents
            .iter()
            .flat_map(|doc| {
                doc.embed_deps
                    .iter()
                    .map(|(target, embedder)| (target.as_str(), embedder.as_str()))
            })
            .collect();
        let graph = DepGraph::default().with_embed_pairs(pairs);

        let withheld = self.withheld.lock().map(|w| w.clone()).unwrap_or_default();
        let mut recorded = std::mem::take(&mut *self.reads.lock().unwrap_or_else(|e| e.into_inner()));
        let mut problems = std::mem::take(&mut *self.problems.lock().unwrap_or_else(|e| e.into_inner()));
        let decisions = self.decisions.into_inner().unwrap_or_else(|e| e.into_inner());
        let previous = self.previous.as_deref().filter(|_| !self.shadow);
        let mut entries: HashMap<String, Arc<ParseCacheEntry>> = HashMap::new();
        for doc in documents {
            let Some(path) = doc.source_path.as_ref().filter(|p| !withheld.contains(*p)) else {
                continue;
            };
            let Some(content_hash) = self.hasher.hash(path) else {
                continue;
            };
            let mut reads = Vec::new();
            let mut incomplete = false;
            for dep in graph.embed_closure(path) {
                match self.hasher.hash(&dep) {
                    Some(hash) => reads.push(Read::Bytes { path: dep, hash }),
                    // An embed target we cannot hash (missing file, unreadable)
                    // can never be proven unchanged, so caching the page would
                    // only produce a guaranteed miss — or worse, a hit that
                    // ignores it. Drop the entry instead.
                    None => {
                        incomplete = true;
                        break;
                    }
                }
            }
            if incomplete {
                continue;
            }
            reads.extend(recorded.remove(path).unwrap_or_default());
            // A replay hands Loop A the cached document untouched, so the entry
            // shares it; the kept file still holds it while what it read is the same.
            let replayed = decisions.get(path).copied().unwrap_or(false).then(|| previous.and_then(|p| p.entries.get(path))).flatten();
            let (doc, kept) = match replayed {
                Some(was) => (was.doc.clone(), was.kept().filter(|_| same_reads(&was.reads, &reads))),
                None => match kept_shape(doc) {
                    Some(kept) => (Arc::new(kept), None),
                    None => continue,
                },
            };
            let problems = problems.remove(path).unwrap_or_default();
            entries.insert(path.clone(), Arc::new(ParseCacheEntry { content_hash, reads, doc, problems, kept: Mutex::new(kept) }));
        }
        let mut stats = self.stats.into_inner().unwrap_or_else(|e| e.into_inner());
        stats.total = decisions.len().max(documents.iter().filter(|d| d.source_path.is_some()).count());
        stats.hits = decisions.values().filter(|hit| **hit).count();
        stats.misses = decisions
            .iter()
            .filter(|(_, hit)| !**hit)
            .map(|(path, _)| path.clone())
            .collect();
        stats.misses.sort();

        if stats.eligible {
            log::info!(
                target: "incremental",
                "parse cache{}: {} of {} pages replayed, {} reparsed{}",
                if stats.shadow { " (SHADOW — nothing reused)" } else { "" },
                stats.hits,
                stats.total,
                stats.misses.len(),
                if stats.stale_hits.is_empty() {
                    String::new()
                } else {
                    format!(", {} STALE HITS", stats.stale_hits.len())
                },
            );
            if !stats.misses.is_empty() && stats.misses.len() <= 20 {
                log::debug!(target: "incremental", "parse cache reparsed: {:?}", stats.misses);
            }
        } else {
            log::info!(
                target: "incremental",
                "parse cache not consulted: {}",
                stats.reason
            );
        }

        #[cfg(test)]
        let publish_global_cache = self.publish_global_cache;
        #[cfg(not(test))]
        let publish_global_cache = true;
        if publish_global_cache {
            if let Ok(mut last) = LAST_STATS.lock() {
                *last = Some(stats);
            }

            let cache = Arc::new(ParseCache {
                inputs_fingerprint: self.inputs_fingerprint,
                entries,
            });
            if let Ok(mut slot) = ROOT.lock() {
                let record = root_record(&mut slot, &self.root);
                record.cache = Some(cache);
                record.unsealed = true;
            }
        }

        // Merge, don't overwrite: the background image/video workers own
        // disjoint keys in the same index (see `HashIndex::save_merging`).
        if let Err(e) = self.hasher.into_index().save_merging(&self.index_path) {
            log::info!(target: "incremental", "failed to save hash index: {e}");
        }
    }
}

/// The build-level scalars `process_markdown_file` reads, as the
/// `site_scalars` argument of [`inputs_fingerprint`]. A function rather than a
/// tuple written at the call site so a test can build exactly what production
/// hashes: `render/blocking.rs` passes the same `SiteMarkdown` value to the
/// call, so the two cannot disagree about which `[site]` flags a parse reads.
pub fn site_scalars<'a>(
    site_lang: crate::i18n::Language,
    site_id: Option<&'a str>,
    seta_url: &'a str,
    site: crate::build::markdown::SiteMarkdown<'a>,
    emit_source_lines: bool,
    has_content_folders: bool,
    page_ground: crate::build::markdown::hero_ink::PageGround,
) -> impl std::fmt::Debug + 'a {
    (site_lang, site_id, seta_url, site, emit_source_lines, has_content_folders, page_ground)
}

/// Fingerprint of Loop A's non-content inputs.
///
/// Every one of these is a whole-corpus pre-scan result threaded into
/// `process_markdown_file`, so a change to any of them can alter a page's parse
/// output without touching that page's bytes — the classic example being a
/// folder index's frontmatter `url:`, which moves `dir_overrides` for its
/// whole subtree. A mismatch bypasses the cache for the entire build.
///
/// Maps arrive as `HashMap`s whose `Debug` order is per-instance random, so
/// they are sorted into `BTreeMap`/`Vec` before hashing, as in the facade hash.
///
/// NOT included, deliberately: the file list, the content graph built from it,
/// `page_map` and the folder homes elected from them. A page records the questions it asked of them with their
/// answers ([`Read`]), so a file added, removed or renamed reparses only the
/// pages whose answers it moved. Nor the asset/media inputs
/// (`event_level_image_lookup`, the asset snapshot) — see the module docs for
/// why those are handled by the whole-build markdown-only gate instead.
///
/// SEE ALSO — there are TWO whole-build bypasses, not one, and they are
/// computed by entirely separate code paths. This one is PRE-parse and input-
/// SHAPE-based; its post-parse, CONTENT-based sibling is the
/// `global_invalidator_changed` check in `render/incremental/verdict.rs`,
/// which forces a full RENDER when a slot page's body or a home page's
/// extracted excerpt moves. If you are bisecting a stale-page report, check
/// both — neither one subsumes the other.
pub fn inputs_fingerprint(
    dir_overrides: &HashMap<String, String>,
    external_url_map: &HashMap<String, String>,
    root_folder_name: &str,
    site_scalars: &dyn std::fmt::Debug,
) -> String {
    use std::collections::BTreeMap;
    let ordered = (
        dir_overrides.iter().collect::<BTreeMap<_, _>>(),
        external_url_map.iter().collect::<BTreeMap<_, _>>(),
        root_folder_name,
        format!("{site_scalars:?}"),
    );
    crate::build::facade::debug_hash(&ordered)
}

// ---------------------------------------------------------------------------
// Math render cache — in-memory level (see this module's doc, above)
// ---------------------------------------------------------------------------

/// The process-global WORKING map, keyed by
/// [`crate::build::emit::math_png::content_hash`]. `lookup`/`store` need no
/// per-build setup — a caller that never reaches
/// [`math_cache_finish_build`] (a unit test, a fragment-render path) just
/// gets an always-on cache that grows for the life of the process. That is
/// fine there (short-lived, few distinct equations) and is NOT how this
/// map's size is actually bounded in production — see
/// `math_cache_finish_build`.
static MATH_RENDER_CACHE: OnceLock<Mutex<HashMap<String, TypesetMath>>> = OnceLock::new();

fn math_render_cache() -> &'static Mutex<HashMap<String, TypesetMath>> {
    MATH_RENDER_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// A previously typeset equation for `key`, if this process has already paid
/// for it. See `markdown::math::typeset`, the only caller.
pub fn math_cache_lookup(key: &str) -> Option<TypesetMath> {
    math_render_cache().lock().ok()?.get(key).cloned()
}

/// Record a freshly typeset equation under `key`.
pub fn math_cache_store(key: String, value: TypesetMath) {
    if let Ok(mut cache) = math_render_cache().lock() {
        cache.insert(key, value);
    }
}

/// One root's math cache as of its own last completed build: what
/// [`math_cache_finish_build`] persists and the next call for the SAME root
/// reads back, purely to compute which of THAT root's keys it contributed
/// last time. Root-scoped and replaced wholesale — the same shape as
/// [`ROOT`] — so a folder switch drops the old root's accounting instead of
/// accumulating across roots. (The equations themselves stay shareable in
/// [`MATH_RENDER_CACHE`] regardless of which root asked for them first —
/// content-addressed, so a hit is correct no matter who populated it; only
/// this bookkeeping is per-root.)
static MATH_STORE: Mutex<Option<(PathBuf, HashMap<String, TypesetMath>)>> = Mutex::new(None);

/// Bound the math render cache's growth for one build: drop whichever of
/// `root`'s PREVIOUSLY-cached equations are no longer in `documents`' corpus
/// (an edited-away equation's stale key), then record `root`'s current set
/// as the baseline the next call diffs against. Without this, repeated
/// edits of one equation leave every prior version live forever; this
/// sweep is what makes only the CURRENT version survive, so the cache stays
/// bounded to the current site's equations rather than every equation it
/// has ever seen. Verified by
/// `the_in_memory_math_cache_drops_superseded_equations_at_build_end`
/// (ablate by skipping the removal loop below: red).
///
/// Deliberately NOT a live `used_this_build` set mutated from inside
/// `math_cache_lookup`/`store`: those run on whichever rayon worker is
/// rendering a page, and — unlike `ParseSession`, which is a value the
/// caller threads through Loop A by hand — `typeset` has no per-build handle
/// to carry such a set on (that gap is exactly why `math_cache_lookup`/
/// `store` are free functions over a process global in the first place; see
/// `math.rs`'s "Render caching" doc). A live set would also need to survive
/// this process potentially building SEVERAL roots concurrently — moss's own
/// test suite does this routinely — and a set that is really "per build" but
/// lives in one global slot would have builds for different roots stomping
/// each other's bookkeeping. Deriving the live set from `documents` here
/// instead needs no shared mutable state at all: it is pure, so two builds
/// finishing concurrently for two different roots never contend, and — the
/// property that actually matters for test safety — a build for a root with
/// no math, or a root this process has never seen before, has nothing stored
/// for it and so removes nothing from the shared working map, never an
/// unrelated concurrent build's equations.
///
/// A root SWITCH is the other case this must handle: if [`MATH_STORE`] holds
/// a DIFFERENT root when this runs, that other root's whole key set is freed
/// right away rather than left behind — it can never be reached by a diff
/// again, because every future call diffs against its OWN root. Verified by
/// `a_root_switch_frees_the_old_roots_math_cache` (ablate by skipping that
/// branch's removal loop: red).
///
/// Called once per build, at the TRUE end — not at [`ParseSession::finish`],
/// which runs at the end of Loop A, well BEFORE `emit_math_pngs`'s later
/// site-wide sweep in the SAME build (`render/blocking.rs`'s
/// `generate_blocking_content_for_build` runs both). Sweeping that early
/// would evict entries math_png is about to look up again a few hundred
/// lines later, turning an in-memory hit into an avoidable disk round trip
/// within the same build. Production call site: the end of that function,
/// immediately before it returns.
pub fn math_cache_finish_build(root: &Path, documents: &[ParsedDocument]) {
    #[cfg(test)]
    let _not_during_a_guarded_test = math_cache_shared_for_tests();
    let live_keys: std::collections::HashSet<String> = documents
        .iter()
        .flat_map(|d| crate::build::emit::math_png::collect_math_events(&d.content))
        .map(|(tex, display)| crate::build::emit::math_png::content_hash(&tex, display))
        .collect();

    // Same root as last time: the keys IT contributed, diffed against its
    // CURRENT corpus below. A DIFFERENT root (or no previous build at all):
    // nothing to diff — but if a different root really was stored, every one
    // of its keys is now unreachable from any future call, since every
    // future call diffs against its OWN root, never this one. Free them
    // right here instead of leaving them in the shared map forever; that gap
    // is exactly what let a folder switch leak the old site's equations
    // before this fix.
    let previous_for_root: std::collections::HashSet<String> = match MATH_STORE.lock() {
        Ok(mut store) => match store.take() {
            Some((stored_root, keys)) if stored_root == root => keys.into_keys().collect(),
            Some((_, stale_keys)) => {
                if let Ok(mut working) = math_render_cache().lock() {
                    for key in stale_keys.keys() {
                        working.remove(key.as_str());
                    }
                }
                std::collections::HashSet::new()
            }
            None => std::collections::HashSet::new(),
        },
        Err(_) => std::collections::HashSet::new(),
    };

    let dropped: Vec<&String> = previous_for_root.difference(&live_keys).collect();
    if !dropped.is_empty() {
        if let Ok(mut working) = math_render_cache().lock() {
            for key in &dropped {
                working.remove(key.as_str());
            }
        }
    }

    let snapshot: HashMap<String, TypesetMath> = math_render_cache()
        .lock()
        .ok()
        .map(|working| {
            live_keys
                .iter()
                .filter_map(|k| working.get(k).cloned().map(|v| (k.clone(), v)))
                .collect()
        })
        .unwrap_or_default();
    if let Ok(mut store) = MATH_STORE.lock() {
        *store = Some((root.to_path_buf(), snapshot));
    }
}

/// Tests that assert on [`MATH_STORE`] / [`MATH_RENDER_CACHE`] hold this
/// exclusively. Every other `math_cache_finish_build` call (any full build in
/// a test) holds it shared, so no other root's build can free a guarded
/// test's keys mid-test; the guarded test's own calls skip the shared take.
#[cfg(test)]
static MATH_TEST_LOCK: std::sync::RwLock<()> = std::sync::RwLock::new(());

#[cfg(test)]
thread_local! {
    static HOLDS_MATH_TEST_LOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many graph questions this thread's cache checks re-asked.
    static GRAPH_REASKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn math_cache_test_lock() -> MathCacheTestGuard {
    let lock = MATH_TEST_LOCK.write().unwrap_or_else(|e| e.into_inner());
    HOLDS_MATH_TEST_LOCK.with(|h| h.set(true));
    MathCacheTestGuard { _lock: lock }
}

#[cfg(test)]
fn math_cache_shared_for_tests() -> Option<std::sync::RwLockReadGuard<'static, ()>> {
    if HOLDS_MATH_TEST_LOCK.with(|h| h.get()) {
        return None;
    }
    Some(MATH_TEST_LOCK.read().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(test)]
struct MathCacheTestGuard {
    _lock: std::sync::RwLockWriteGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for MathCacheTestGuard {
    fn drop(&mut self) {
        HOLDS_MATH_TEST_LOCK.with(|h| h.set(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::stat::FileStat;

    fn no_answers() -> Answers<'static> {
        static GRAPH: std::sync::LazyLock<ContentGraph> = std::sync::LazyLock::new(|| ContentGraph::from_paths(&[]));
        static PAGES: std::sync::LazyLock<HashMap<String, String>> = std::sync::LazyLock::new(HashMap::new);
        static LANGS: std::sync::LazyLock<HashMap<String, crate::i18n::Language>> = std::sync::LazyLock::new(HashMap::new);
        static HOMES: std::sync::LazyLock<std::collections::HashSet<String>> = std::sync::LazyLock::new(Default::default);
        Answers { graph: &GRAPH, page_map: &PAGES, folder_languages: &LANGS, home_winners: &HOMES, derived: None }
    }

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn fingerprint_of(dir_overrides: &HashMap<String, String>) -> String {
        inputs_fingerprint(dir_overrides, &HashMap::new(), "site", &("en", true))
    }

    #[test]
    fn inputs_fingerprint_is_stable_across_map_instances() {
        // Two HashMaps with the same contents hash the same even though their
        // iteration orders differ. Build the second map in the opposite insertion order.
        let mut reversed = HashMap::new();
        for (k, v) in [("z", "zz"), ("y", "yy"), ("x", "xx")] {
            reversed.insert(k.to_string(), v.to_string());
        }
        let forward = map(&[("x", "xx"), ("y", "yy"), ("z", "zz")]);
        assert_eq!(fingerprint_of(&forward), fingerprint_of(&reversed));
    }

    #[test]
    fn a_folder_url_override_moves_the_inputs_fingerprint() {
        let before = map(&[("notes", "notes")]);
        let after = map(&[("notes", "writing")]);
        assert_ne!(fingerprint_of(&before), fingerprint_of(&after));
    }

    #[test]
    fn a_site_scalar_moves_the_inputs_fingerprint() {
        let fingerprint = |flag: bool| {
            inputs_fingerprint(&HashMap::new(), &HashMap::new(), "site", &("en", flag))
        };
        assert_ne!(fingerprint(true), fingerprint(false));
    }

    #[test]
    fn a_changed_block_declaration_moves_the_inputs_fingerprint() {
        let manifest = crate::plugins::types::PluginManifest::parse(
            r#"{"name":"catalog","version":"1.0.0","contributes":{"blocks":{"card":{"element":"demo-card"}}}}"#,
        ).unwrap();
        let plugin = crate::plugins::types::Plugin { manifest, path: "catalog".into() };
        let fingerprint = |plugins: &[crate::plugins::types::Plugin]| {
            let cfg = crate::build::render::config::SiteConfig {
                blocks: std::sync::Arc::new(crate::plugins::contributions::blocks::BlockPlan::from_plugins(plugins)),
                ..Default::default()
            };
            let scalars = site_scalars(crate::i18n::Language::En, None, "", cfg.markdown(), false, false, Default::default());
            inputs_fingerprint(&HashMap::new(), &HashMap::new(), "site", &scalars)
        };
        assert_ne!(fingerprint(&[]), fingerprint(std::slice::from_ref(&plugin)));
    }

    #[test]
    fn a_site_typesetting_toggle_moves_the_inputs_fingerprint() {
        // A vertical page's body images declare a different `sizes=`, so a
        // `[site] typesetting` edit must not replay bodies parsed under the
        // old value.
        let fingerprint = |typesetting: Option<&str>| {
            let cfg = crate::build::render::config::SiteConfig {
                typesetting: typesetting.map(String::from),
                ..Default::default()
            };
            let scalars = site_scalars(crate::i18n::Language::En, None, "", cfg.markdown(), false, false, Default::default());
            inputs_fingerprint(&HashMap::new(), &HashMap::new(), "site", &scalars)
        };
        assert_ne!(fingerprint(None), fingerprint(Some("vertical")));
    }

    /// One build of a site whose pages each resolve some references: records
    /// what each page asked, as Loop A does, and seals the cache. Returns the
    /// pages it reparsed.
    fn build_once(dir: &Path, files: &[&str], links: &[(&str, &str)]) -> Vec<String> {
        let graph = ContentGraph::from_paths(files);
        let page_map: HashMap<String, String> =
            files.iter().map(|f| (f.to_string(), f.replace(".md", "/index.html"))).collect();
        let langs = HashMap::new();
        let homes = std::collections::HashSet::new();
        let answers = Answers { graph: &graph, page_map: &page_map, folder_languages: &langs, home_winners: &homes, derived: None };
        let session = ParseSession::begin(dir, &dir.join("hash-index.json"), true, "fp".to_string());
        let mut reparsed = Vec::new();
        for page in files {
            if session.lookup(page, &answers).is_some() {
                continue;
            }
            reparsed.push(page.to_string());
            session.recording(page, &answers, || {
                for (_, target) in links.iter().filter(|(from, _)| from == page) {
                    graph.resolve_path(target, page);
                }
            });
        }
        let docs: Vec<ParsedDocument> =
            files.iter().map(|p| ParsedDocument { source_path: Some(p.to_string()), ..Default::default() }).collect();
        session.finish(&docs);
        reparsed
    }

    #[test]
    fn a_page_added_or_deleted_reparses_only_the_pages_whose_answers_it_moved() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.md", "c.md"] {
            std::fs::write(dir.path().join(name), "body").unwrap();
        }
        reset_for_tests();
        // `a` links to a page that does not exist yet; `c` links to `a`.
        let links = [("a.md", "b"), ("c.md", "a")];
        build_once(dir.path(), &["a.md", "c.md"], &links);

        std::fs::write(dir.path().join("b.md"), "body").unwrap();
        let reparsed = build_once(dir.path(), &["a.md", "b.md", "c.md"], &links);
        assert_eq!(reparsed, ["a.md", "b.md"], "the new page satisfies only a's link");

        // `c` was replayed above, so this miss proves its reads rode along.
        std::fs::remove_file(dir.path().join("a.md")).unwrap();
        let reparsed = build_once(dir.path(), &["b.md", "c.md"], &links);
        assert_eq!(reparsed, ["c.md"], "deleting a breaks c's link and nothing else");
        reset_for_tests();
    }

    #[test]
    fn a_page_is_re_asked_its_graph_questions_only_when_the_graph_moved() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.md", "b.md", "c.md"] {
            std::fs::write(dir.path().join(name), "body").unwrap();
        }
        reset_for_tests();
        let links = [("a.md", "b"), ("b.md", "a")];
        let reasks = || GRAPH_REASKS.with(|n| n.replace(0));
        build_once(dir.path(), &["a.md", "b.md"], &links);

        reasks();
        assert!(build_once(dir.path(), &["a.md", "b.md"], &links).is_empty());
        assert_eq!(reasks(), 0, "an equal graph answers every question as before");

        assert_eq!(build_once(dir.path(), &["a.md", "b.md", "c.md"], &links), ["c.md"]);
        assert_eq!(reasks(), 2, "a moved graph re-asks each replayed page's question");

        assert!(build_once(dir.path(), &["a.md", "b.md", "c.md"], &links).is_empty());
        assert_eq!(reasks(), 0, "a replay that held carries this build's identity");
        reset_for_tests();
    }

    #[test]
    fn a_moved_url_reparses_the_pages_linking_to_it() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.md", "b.md"] {
            std::fs::write(dir.path().join(name), "body").unwrap();
        }
        reset_for_tests();
        let graph = ContentGraph::from_paths(&["a.md", "b.md"]);
        let langs = HashMap::new();
        let homes = std::collections::HashSet::new();
        let before = map(&[("a.md", "a/index.html"), ("b.md", "b/index.html")]);
        let answers = Answers { graph: &graph, page_map: &before, folder_languages: &langs, home_winners: &homes, derived: None };
        let session = ParseSession::begin(dir.path(), &dir.path().join("hash-index.json"), true, "fp".to_string());
        session.recording("a.md", &answers, || graph.resolve_path("b", "a.md"));
        session.recording("b.md", &answers, || ());
        let docs: Vec<ParsedDocument> =
            ["a.md", "b.md"].iter().map(|p| ParsedDocument { source_path: Some(p.to_string()), ..Default::default() }).collect();
        session.finish(&docs);

        // `b` declares `url: elsewhere`: same files, a different URL for it.
        let after = map(&[("a.md", "a/index.html"), ("b.md", "elsewhere/index.html")]);
        let answers = Answers { graph: &graph, page_map: &after, folder_languages: &langs, home_winners: &homes, derived: None };
        let session = ParseSession::begin(dir.path(), &dir.path().join("hash-index.json"), true, "fp".to_string());
        assert!(session.lookup("a.md", &answers).is_none(), "a's link to b must point at b's new URL");
        session.finish(&docs);
        reset_for_tests();
    }

    #[test]
    fn a_folder_note_that_loses_its_home_reparses_and_its_siblings_do_not() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("work")).unwrap();
        for name in ["work/work.md", "work/z.md", "work/index.md"] {
            std::fs::write(dir.path().join(name), "body").unwrap();
        }
        reset_for_tests();
        let graph = ContentGraph::from_paths(&["work/work.md", "work/z.md"]);
        let (page_map, langs) = (HashMap::new(), HashMap::new());
        let build = |winner: &str, pages: &[&str]| {
            let homes = std::collections::HashSet::from([winner.to_owned()]);
            let answers = Answers { graph: &graph, page_map: &page_map, folder_languages: &langs, home_winners: &homes, derived: None };
            let session = ParseSession::begin(dir.path(), &dir.path().join("hash-index.json"), true, "fp".to_string());
            let reparsed: Vec<&str> = pages.iter().copied().filter(|p| session.lookup(p, &answers).is_none()).collect();
            for page in &reparsed {
                session.recording(page, &answers, || ());
            }
            let docs: Vec<ParsedDocument> =
                pages.iter().map(|p| ParsedDocument { source_path: Some(p.to_string()), ..Default::default() }).collect();
            session.finish(&docs);
            reparsed.into_iter().map(str::to_owned).collect::<Vec<_>>()
        };
        build("work/work.md", &["work/work.md", "work/z.md"]);
        let reparsed = build("work/index.md", &["work/index.md", "work/work.md", "work/z.md"]);
        assert_eq!(reparsed, ["work/index.md", "work/work.md"], "z.md was never a home, so who is cannot reach its parse");
        reset_for_tests();
    }

    #[test]
    fn parse_session_stays_send_and_sync_for_rayon() {
        fn assert_send_and_sync<T: Send + Sync>() {}
        assert_send_and_sync::<ParseSession>();
    }

    /// The body is kept once, in the store and on file, and replays whole. A
    /// members page is not kept: its full version is a second parse of other bytes.
    #[test]
    fn a_kept_page_holds_its_body_once_and_a_members_page_parses_again() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "hello").unwrap();
        std::fs::write(dir.path().join("m.md"), "members").unwrap();
        reset_for_tests();
        let session = || ParseSession::begin(dir.path(), &dir.path().join("hash-index.json"), true, "fp".to_string());
        let html = "<p>a body only the plan should hold</p>".to_string();
        let page = ParsedDocument {
            source_path: Some("a.md".into()),
            body_plan: Some(crate::build::markdown::body_plan::BodyPlan::opaque(html.clone())),
            html_content: html.clone(),
            ..Default::default()
        };
        let members = ParsedDocument { source_path: Some("m.md".into()), members_full: Some(Box::new(page.clone())), ..Default::default() };
        session().finish(&[page, members]);

        let cache = ROOT.lock().unwrap().as_ref().and_then(|r| r.cache.clone()).expect("the session kept a cache");
        assert!(!cache.entries.contains_key("m.md"), "a members page is not kept");
        assert!(cache.entries["a.md"].doc.html_content.is_empty(), "the plan alone holds the body");
        let memo = dir.path().join("memo");
        persist::write(&memo, "g", &cache);
        let on_file = std::fs::read(std::fs::read_dir(&memo).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "data")).unwrap()).unwrap();
        assert_eq!(String::from_utf8_lossy(&on_file).matches(html.as_str()).count(), 1, "the file holds the body once");
        assert_eq!(persist::read(&memo, "g").unwrap().entries["a.md"].doc().html_content, html, "read back, it flattens again");

        let hot = session();
        assert_eq!(hot.lookup("a.md", &no_answers()).map(|doc| doc.html_content), Some(html), "a replay gets the whole body");
        assert!(hot.lookup("m.md", &no_answers()).is_none());
        reset_for_tests();
    }

    #[test]
    fn a_disabled_session_never_hits() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "hello").unwrap();
        reset_for_tests();

        // Warm the store with a real entry.
        let warm = ParseSession::begin(
            dir.path(),
            &dir.path().join("hash-index.json"),
            true,
            "fp".to_string(),
        );
        assert!(warm.is_cold(), "first session in a process is always cold");
        let doc = ParsedDocument {
            source_path: Some("a.md".to_string()),
            ..Default::default()
        };
        warm.finish(std::slice::from_ref(&doc));

        // Same fingerprint, enabled → hit.
        let hot = ParseSession::begin(
            dir.path(),
            &dir.path().join("hash-index.json"),
            true,
            "fp".to_string(),
        );
        assert!(!hot.is_cold());
        assert!(hot.lookup("a.md", &no_answers()).is_some());
        hot.finish(std::slice::from_ref(&doc));

        // `enabled == false` (a Full trigger, or MOSS_NO_INCREMENTAL) → cold.
        let disabled = ParseSession::begin(
            dir.path(),
            &dir.path().join("hash-index.json"),
            false,
            "fp".to_string(),
        );
        assert!(disabled.is_cold());
        assert!(disabled.lookup("a.md", &no_answers()).is_none());
        disabled.finish(std::slice::from_ref(&doc));
        reset_for_tests();
    }

    #[test]
    fn a_withheld_page_is_not_replayed_by_the_next_session() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("hash-index.json");
        for name in ["a.md", "b.md"] {
            std::fs::write(dir.path().join(name), "hello").unwrap();
        }
        reset_for_tests();
        let docs: Vec<ParsedDocument> = ["a.md", "b.md"]
            .iter()
            .map(|p| ParsedDocument { source_path: Some(p.to_string()), ..Default::default() })
            .collect();

        let first = ParseSession::begin(dir.path(), &index, true, "fp".to_string());
        first.withhold("a.md");
        first.finish(&docs);

        let second = ParseSession::begin(dir.path(), &index, true, "fp".to_string());
        assert!(second.lookup("a.md", &no_answers()).is_none(), "a page that showed a placeholder must be rendered again");
        assert!(second.lookup("b.md", &no_answers()).is_some());
        reset_for_tests();
    }

    #[test]
    fn a_cache_disabled_test_session_does_not_publish_global_state() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("hash-index.json");
        std::fs::write(dir.path().join("a.md"), "hello").unwrap();
        let doc = ParsedDocument {
            source_path: Some("a.md".to_string()),
            ..Default::default()
        };
        reset_for_tests();

        ParseSession::begin(dir.path(), &index, false, "fp".to_string())
            .finish(std::slice::from_ref(&doc));

        assert!(last_stats().is_none(), "a non-cache test build published cache stats");
        let enabled = ParseSession::begin(dir.path(), &index, true, "fp".to_string());
        assert!(enabled.is_cold(), "a non-cache test build seeded the global cache");
        enabled.finish(std::slice::from_ref(&doc));
        reset_for_tests();
    }

    #[test]
    fn an_edit_to_the_page_itself_misses() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("hash-index.json");
        std::fs::write(dir.path().join("a.md"), "hello").unwrap();
        reset_for_tests();
        let doc = ParsedDocument {
            source_path: Some("a.md".to_string()),
            ..Default::default()
        };

        ParseSession::begin(dir.path(), &index, true, "fp".to_string())
            .finish(std::slice::from_ref(&doc));
        std::fs::write(dir.path().join("a.md"), "hello, edited").unwrap();

        let session = ParseSession::begin(dir.path(), &index, true, "fp".to_string());
        assert!(session.lookup("a.md", &no_answers()).is_none());
        session.finish(std::slice::from_ref(&doc));
        reset_for_tests();
    }

    /// A same-size edit in the same wall-clock second as the write the last build
    /// hashed is still an edit. The content hash comes from the stat-keyed index, and
    /// a stat that cannot tell the two writes apart replays the old parse.
    #[test]
    fn a_same_size_edit_in_the_same_second_misses() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("hash-index.json");
        let page = dir.path().join("a.md");
        std::fs::write(&page, "hello").unwrap();
        reset_for_tests();
        let doc = ParsedDocument {
            source_path: Some("a.md".to_string()),
            ..Default::default()
        };

        ParseSession::begin(dir.path(), &index, true, "fp".to_string())
            .finish(std::slice::from_ref(&doc));
        let before = std::fs::metadata(&page).unwrap().modified().unwrap();
        std::fs::write(&page, "world").unwrap();
        FileStat::stamp_in_the_second_of(&page, before);

        let session = ParseSession::begin(dir.path(), &index, true, "fp".to_string());
        assert!(session.lookup("a.md", &no_answers()).is_none());
        session.finish(std::slice::from_ref(&doc));
        reset_for_tests();
    }

    /// A replace-via-rename — the atomic-save pattern — that carries the old mtime
    /// across and keeps the size: only the inode says the page is a different file.
    #[cfg(unix)]
    #[test]
    fn a_page_replaced_by_rename_with_its_size_and_mtime_kept_misses() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("hash-index.json");
        let page = dir.path().join("a.md");
        std::fs::write(&page, "hello").unwrap();
        reset_for_tests();
        let doc = ParsedDocument {
            source_path: Some("a.md".to_string()),
            ..Default::default()
        };

        ParseSession::begin(dir.path(), &index, true, "fp".to_string())
            .finish(std::slice::from_ref(&doc));
        FileStat::replace_by_rename_keeping_mtime(&page, b"world");

        let session = ParseSession::begin(dir.path(), &index, true, "fp".to_string());
        assert!(session.lookup("a.md", &no_answers()).is_none(), "replayed the parse of the page that was replaced");
        session.finish(std::slice::from_ref(&doc));
        reset_for_tests();
    }

    /// What `compute` feeds the index: the file's whole stat record. A record that
    /// differs in any one field is not this file's — and the hash in it, planted here
    /// so a wrongly trusted entry is visible, must not come back. The exact record is
    /// the control: a hit is answered from the index without reading the file.
    #[test]
    fn the_hasher_trusts_an_entry_only_for_the_files_whole_stat_record() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("a.md");
        std::fs::write(&page, "hello").unwrap();
        let real = FileStat::of(&std::fs::metadata(&page).unwrap());
        let read = format!("{:x}", Sha256::digest(b"hello"));

        let hashed_with_entry_recorded_at = |recorded: &FileStat| {
            let mut index = HashIndex::new();
            index.update("a.md".to_string(), recorded, "planted".to_string());
            FileHasher::new(dir.path(), index).hash("a.md")
        };

        assert_eq!(hashed_with_entry_recorded_at(&real).as_deref(), Some("planted"), "control: the exact record hits");
        for (field, changed) in real.each_field_changed() {
            assert_eq!(
                hashed_with_entry_recorded_at(&changed).as_deref(),
                Some(read.as_str()),
                "an entry recorded for another {field} was trusted"
            );
        }
    }

    /// The stat is taken before the bytes are read, so a write landing during the read
    /// leaves an entry the file no longer matches. Recording the stat afterwards would
    /// pair the new file's stat with the old bytes' hash and vouch for it. The read is
    /// injected, so the write lands exactly between the two.
    #[test]
    fn the_hasher_records_the_stat_the_file_had_before_it_was_read() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("a.md");
        std::fs::write(&page, "hello").unwrap();
        let hasher = FileHasher::new(dir.path(), HashIndex::new());

        let hash = hasher.compute_with("a.md", |abs| {
            let bytes = std::fs::read(abs).ok();
            std::fs::write(abs, "rewritten while it was being hashed").unwrap();
            bytes
        }).map(|h| h.hash);

        assert_eq!(hash, Some(format!("{:x}", Sha256::digest(b"hello"))), "the hash is of the bytes that were read");
        let now = FileStat::of(&std::fs::metadata(&page).unwrap());
        assert!(
            hasher.into_index().lookup("a.md", &now).is_none(),
            "the index vouches for the rewritten file with the hash of the old bytes"
        );
    }

    /// A page still in the cloud is not read to learn its hash. The desktop app's
    /// fail-fast policy turns that read into an error and a miss, but the headless CLI's
    /// watch rebuild would block on the download. A provider re-materialising a page
    /// changes its ctime and inode, so the index no longer vouches for it and a hasher
    /// that reads on a miss would read exactly the pages the provider just evicted. The
    /// entry here was recorded before that; the file is marked evicted once it is on disk.
    #[test]
    fn the_hasher_does_not_read_a_page_that_is_still_in_the_cloud() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("a.md");
        std::fs::write(&page, "hello").unwrap();
        let real = FileStat::of(&std::fs::metadata(&page).unwrap());
        let mut index = HashIndex::new();
        index.update("a.md".to_string(), &FileStat { ctime: Some(1), inode: Some(1), ..real }, "old".to_string());
        let hasher = FileHasher::new(dir.path(), index);
        let _cloud = crate::build::icloud::pretend::evicted(&page);

        let mut read_called = false;
        let hash = hasher.compute_with("a.md", |abs| {
            read_called = true;
            std::fs::read(abs).ok()
        }).map(|h| h.hash);

        assert!(!read_called, "the hasher read a page that is still in the cloud");
        assert_eq!(hash, None, "a page that cannot be read cannot be proven unchanged");
    }

    #[test]
    fn an_edit_two_embed_hops_down_misses_the_top_page() {
        // index.md ← a.md ← b.md. Editing b.md must miss ALL THREE, which a
        // flat `embed_deps` filter on index.md would get wrong.
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index_json = dir.path().join("hash-index.json");
        for (name, body) in [("index.md", "top"), ("a.md", "mid"), ("b.md", "leaf")] {
            std::fs::write(dir.path().join(name), body).unwrap();
        }
        reset_for_tests();

        let doc = |path: &str, deps: &[(&str, &str)]| ParsedDocument {
            source_path: Some(path.to_string()),
            embed_deps: deps
                .iter()
                .map(|(t, s)| (t.to_string(), s.to_string()))
                .collect(),
            ..Default::default()
        };
        // As `resolve_embeds` reports it: nested pairs carry the intermediate
        // file as their source and bubble up to every ancestor.
        let docs = vec![
            doc("index.md", &[("a.md", "index.md"), ("b.md", "a.md")]),
            doc("a.md", &[("b.md", "a.md")]),
            doc("b.md", &[]),
        ];

        ParseSession::begin(dir.path(), &index_json, true, "fp".to_string()).finish(&docs);
        std::fs::write(dir.path().join("b.md"), "leaf, edited").unwrap();

        let session = ParseSession::begin(dir.path(), &index_json, true, "fp".to_string());
        assert!(session.lookup("b.md", &no_answers()).is_none(), "the edited leaf");
        assert!(session.lookup("a.md", &no_answers()).is_none(), "its direct embedder");
        assert!(
            session.lookup("index.md", &no_answers()).is_none(),
            "the two-hop ancestor — the bug this design fixes"
        );
        session.finish(&docs);
        reset_for_tests();
    }

    #[test]
    fn an_unrelated_edit_leaves_an_embed_chain_hot() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index_json = dir.path().join("hash-index.json");
        for name in ["index.md", "a.md", "b.md", "other.md"] {
            std::fs::write(dir.path().join(name), "body").unwrap();
        }
        reset_for_tests();
        let doc = |path: &str, deps: &[(&str, &str)]| ParsedDocument {
            source_path: Some(path.to_string()),
            embed_deps: deps
                .iter()
                .map(|(t, s)| (t.to_string(), s.to_string()))
                .collect(),
            ..Default::default()
        };
        let docs = vec![
            doc("index.md", &[("a.md", "index.md"), ("b.md", "a.md")]),
            doc("a.md", &[("b.md", "a.md")]),
            doc("b.md", &[]),
            doc("other.md", &[]),
        ];
        ParseSession::begin(dir.path(), &index_json, true, "fp".to_string()).finish(&docs);
        std::fs::write(dir.path().join("other.md"), "body, edited").unwrap();

        let session = ParseSession::begin(dir.path(), &index_json, true, "fp".to_string());
        assert!(session.lookup("other.md", &no_answers()).is_none());
        assert!(session.lookup("index.md", &no_answers()).is_some());
        assert!(session.lookup("a.md", &no_answers()).is_some());
        assert!(session.lookup("b.md", &no_answers()).is_some());
        session.finish(&docs);
        reset_for_tests();
    }

    #[test]
    fn a_warm_entry_replays_its_missing_reference_evidence() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index_json = dir.path().join("hash-index.json");
        std::fs::write(dir.path().join("a.md"), "![alt](gone.png)\n").unwrap();
        reset_for_tests();
        let doc = ParsedDocument {
            source_path: Some("a.md".to_string()),
            missing_reference_occurrences: vec![crate::build::types::ReferenceOccurrence {
                source_path: "a.md".to_string(),
                source_revision: crate::build::types::SourceRevision::from_source("revision"),
                reference: "gone.png".to_string(),
                source_span: crate::build::types::SourceSpan {
                    start_byte: 7,
                    end_byte: 15,
                    line: 1,
                },
            }],
            ..Default::default()
        };
        ParseSession::begin(dir.path(), &index_json, true, "fp".to_string()).finish(&[doc]);

        let session = ParseSession::begin(dir.path(), &index_json, true, "fp".to_string());
        let replayed = session.lookup("a.md", &no_answers()).expect("unchanged source is warm");
        assert_eq!(replayed.missing_reference_occurrences.len(), 1);
        assert_eq!(replayed.missing_reference_occurrences[0].reference, "gone.png");
        session.finish(&[replayed]);
        reset_for_tests();
    }

    #[test]
    fn every_replay_prints_the_problems_its_parse_printed() {
        use crate::build::cli_output::{problem_mark, problems_since};
        let _guard = store_lock_for_tests();
        let _build = crate::build::phase::test_build_scope();
        let dir = tempfile::tempdir().unwrap();
        let index_json = dir.path().join("hash-index.json");
        std::fs::write(dir.path().join("a.md"), "[[gone]]\n").unwrap();
        reset_for_tests();
        let doc = ParsedDocument { source_path: Some("a.md".to_string()), ..Default::default() };
        let session = ParseSession::begin(dir.path(), &index_json, true, "fp".to_string());
        session.recording("a.md", &no_answers(), || crate::build::cli_output::cli_warn!("[a.md] unresolved link: gone"));
        session.finish(std::slice::from_ref(&doc));

        for replay in 0..2 {
            let mark = problem_mark();
            let session = ParseSession::begin(dir.path(), &index_json, true, "fp".to_string());
            let replayed = session.lookup("a.md", &no_answers()).expect("unchanged source is warm");
            assert_eq!(problems_since(&mark), Some(vec!["[a.md] unresolved link: gone".to_string()]), "replay {replay}");
            session.finish(&[replayed]);
        }
        reset_for_tests();
    }

    #[test]
    fn a_changed_inputs_fingerprint_disables_the_whole_build() {
        let _guard = store_lock_for_tests();
        let dir = tempfile::tempdir().unwrap();
        let index_json = dir.path().join("hash-index.json");
        for name in ["a.md", "b.md"] {
            std::fs::write(dir.path().join(name), "body").unwrap();
        }
        reset_for_tests();
        let docs: Vec<ParsedDocument> = ["a.md", "b.md"]
            .iter()
            .map(|p| ParsedDocument {
                source_path: Some(p.to_string()),
                ..Default::default()
            })
            .collect();
        ParseSession::begin(dir.path(), &index_json, true, "fp-1".to_string()).finish(&docs);

        // Nothing on disk changed, but a folder index's `url:` moved page_map.
        let session = ParseSession::begin(dir.path(), &index_json, true, "fp-2".to_string());
        assert!(session.is_cold());
        assert!(session.lookup("a.md", &no_answers()).is_none());
        assert!(session.lookup("b.md", &no_answers()).is_none());
        session.finish(&docs);
        reset_for_tests();
    }

    // ---- Math render cache: growth bound ----

    #[test]
    fn the_in_memory_math_cache_drops_superseded_equations_at_build_end() {
        let _guard = math_cache_test_lock();
        // A literal, not a tempdir: `math_cache_finish_build`'s `root` is a
        // pure lookup key here, never touched for I/O, and a fixed string
        // unique to this test can never collide with a real vault path or
        // another test's root.
        let root = Path::new("test-root-math-cache-generational-probe-7e21");
        let mut keys = Vec::new();

        // Edit the "same" equation 10 times — same base identity, different
        // text each time, exactly what a person iterating on one formula
        // does. Each edit gets its own `finish_build` call, standing in for
        // one build per edit (the real watch-loop cadence).
        for i in 0..10 {
            let tex = format!(r"\delta_{{cache_probe_gen_7e21_{i}}}");
            crate::build::markdown::math::render_math(&tex, false).expect("should typeset");
            keys.push(crate::build::emit::math_png::content_hash(&tex, false));
            let doc = ParsedDocument {
                content: format!("${tex}$"),
                ..Default::default()
            };
            math_cache_finish_build(root, std::slice::from_ref(&doc));
        }

        for (i, old_key) in keys[..9].iter().enumerate() {
            assert!(
                math_cache_lookup(old_key).is_none(),
                "edit {i}'s superseded version must not survive a later edit's build-end sweep"
            );
        }
        assert!(
            math_cache_lookup(&keys[9]).is_some(),
            "the CURRENT (10th) version must still be cached after its own build finished"
        );
    }

    #[test]
    fn a_root_switch_frees_the_old_roots_math_cache() {
        let _guard = math_cache_test_lock();
        let root_a = Path::new("test-root-math-cache-switch-probe-a-4b2c");
        let root_b = Path::new("test-root-math-cache-switch-probe-b-4b2c");

        let tex_a = r"\epsilon_{cache_probe_switch_4b2c}";
        crate::build::markdown::math::render_math(tex_a, false).expect("should typeset");
        let key_a = crate::build::emit::math_png::content_hash(tex_a, false);
        let doc_a = ParsedDocument {
            content: format!("${tex_a}$"),
            ..Default::default()
        };
        math_cache_finish_build(root_a, std::slice::from_ref(&doc_a));
        assert!(
            math_cache_lookup(&key_a).is_some(),
            "root A's equation must be cached once its own build has finished"
        );

        // A completely different root, with no math of its own at all.
        let doc_b = ParsedDocument {
            content: "no math here".to_string(),
            ..Default::default()
        };
        math_cache_finish_build(root_b, std::slice::from_ref(&doc_b));

        assert!(
            math_cache_lookup(&key_a).is_none(),
            "switching roots must free the OLD root's whole equation set, not just \
             whatever it happened to lose since its own last build"
        );
    }

    /// A build parses every page it did not replay, and notes the bytes it parsed
    /// rather than hashing the file again. Unless that note is recorded in the
    /// index, a cold build leaves no page there and the first rebuild after it
    /// reads and hashes every page. Recorded with the stat from before the read,
    /// the next session answers the page from the index; without a stat (a page
    /// whose bytes are not what the file holds) nothing is recorded.
    #[test]
    fn a_noted_page_is_recorded_so_the_next_build_answers_it_from_the_index() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "hello").unwrap();
        std::fs::write(dir.path().join("b.md"), "world").unwrap();
        let index_path = dir.path().join("hash-index.json");

        let session = ParseSession::begin(dir.path(), &index_path, false, "fp".to_string());
        for (page, vouched) in [("a.md", true), ("b.md", false)] {
            let (stat, bytes) = crate::build::stat::stat_then(&dir.path().join(page), |path| std::fs::read(path));
            session.note_source_bytes(page, &bytes.unwrap(), stat.filter(|_| vouched));
        }
        session.finish(&[]);

        let index = HashIndex::load(&index_path);
        let now = |page: &str| FileStat::of(&std::fs::metadata(dir.path().join(page)).unwrap());
        assert_eq!(index.lookup("a.md", &now("a.md")), Some(format!("{:x}", Sha256::digest(b"hello")).as_str()));
        assert!(index.lookup("b.md", &now("b.md")).is_none(), "an unvouched note must not be recorded");
    }
}
