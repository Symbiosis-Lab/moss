//! Persisted frontmatter pre-scan cache for [`super::build_page_map`] /
//! [`super::build_external_url_map`] — see [`FrontmatterScanCache`] for the
//! corpus-scaled cost this closes.

use crate::build::scan::path_collision::on_disk;
use crate::build::stat::{recording_clock, FileStat};
use moss_core::frontmatter::plain_folders::PlainFolders;
use moss_core::frontmatter::source_policy::{declared_cascade, HomeCascade, SourcePolicy};
use moss_core::frontmatter::members::{declared_access, Access, Declaration};
use std::path::{Path, PathBuf};

/// One file's cached frontmatter pre-scan result, plus the stat identity it
/// was captured against. See [`FrontmatterScanCache`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct FrontmatterScanEntry {
    /// A stat field a file lacks reads as `None`; see [`FileStat`]'s serde shape.
    #[serde(flatten)]
    stat: FileStat,
    /// When the file was read for this entry, Unix seconds: the clock
    /// [`FileStat::vouches_for`] needs to trust an exact-zero sub-second mtime.
    /// No [`SCHEMA`] bump: a file written before the field reads it as `None`,
    /// which that rule fails open on — an unknown, never a wrong answer.
    #[serde(default)]
    recorded_at: Option<u64>,
    pub(super) url_override: Option<String>,
    external_url: Option<String>,
    /// The `lang:` this file declares, trimmed and allowlist-validated — the
    /// same string [`crate::i18n::declared_lang_in_file`] would return. Carried
    /// here so `folder_lang`'s declaration rung reads the folder's index out of
    /// the pass that already read every file, instead of re-reading one small
    /// file per folder on every build (118 of them on a 251-file vault).
    pub(super) lang: Option<String>,
    /// `partial: true`: the page is a transclusion source and never emitted.
    /// Read by the page-map pass so a partial is `slot_only` there too, not
    /// only once the full parse has run.
    partial: bool,
    /// The page's own access declaration, read fail-closed. Inherited access is not
    /// stored: it is the policy's, derived again on every build.
    access: Option<Declaration>,
    /// What the file's `cascade:` declares for the pages beneath it, which
    /// counts only while the file is its folder's home.
    cascade: Option<Declaration>,
    /// The home election's fields, from the file before members-only prose is cut.
    home: Option<bool>,
    translation_key: Option<String>,
}

/// Bump when stored answers change in shape or meaning. A prior result can
/// misstate which declarations a page or its folder home makes. A mismatch
/// discards the cache and costs one full re-scan.
const SCHEMA: u32 = 8;

/// Persisted `.moss/build.nosync/cache/frontmatter-scan.json`: the `url:` and
/// `external_url:` frontmatter fields `build_page_map`/`build_external_url_map`
/// pre-scan out of every markdown file, keyed by source path, so a rebuild
/// that touches one file does not re-read and re-parse all of them.
///
/// The corpus-scaled cost this closes: on a 226-page vault, editing ONE page
/// still paid ~150ms in `page_map` and ~180ms in `external_url_map` on
/// EVERY build — full time regardless of how many pages changed, and
/// `external_url_map` costs the same whether it finds 0 entries or 20,
/// because the cost is the read+parse of every file, not the size of the
/// result.
///
/// Correctness: an entry is trusted only while the file's stat still vouches
/// for it — the rule the hash index and the watcher's admission gate use too
/// ([`FileStat::vouches_for`]; this cache has no hash tier to demote to, so
/// where that rule declines it always falls through to a full re-parse). A
/// missed cache hit costs one extra file read; a false hit would silently ship
/// a stale URL, so the bar here is "never wrong", not "never re-parse".
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct FrontmatterScanCache {
    /// Derived from the homes' entries on every scan, never persisted: a home
    /// this build could not read restricts its folder instead of falling back
    /// to what an earlier build read.
    #[serde(skip)]
    pub(crate) source_policy: SourcePolicy,
    /// `#[serde(default)]` uses the FIELD type's default (0), not this
    /// struct's — which is what makes a legacy file readable-then-rejected
    /// rather than a parse error, while a cache built in memory carries the
    /// current schema and round-trips.
    #[serde(default)]
    schema: u32,
    /// The plain folders the entries were read under: what a page there may say
    /// depends on them, and a setting turned on changes no file.
    #[serde(default)]
    plain: PlainFolders,
    pub(super) entries: std::collections::HashMap<String, FrontmatterScanEntry>,
}

impl Default for FrontmatterScanCache {
    fn default() -> Self {
        Self { source_policy: SourcePolicy::default(), schema: SCHEMA, plain: PlainFolders::default(), entries: std::collections::HashMap::new() }
    }
}

impl FrontmatterScanCache {
    /// [`Self::load`] for a build of the scanned site.
    pub(crate) fn for_build(path: &Path, site: &crate::types::content::ProjectStructure) -> Self {
        let pictures = site.image_files.iter().map(|f| f.path.as_str())
            .filter(|path| crate::build::scan::scan::is_raster_image(&Path::new(path).extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase())));
        Self::load(path, &site.plain, pictures)
    }

    /// Load from disk. A missing or unparsable file is a cold cache, not an
    /// error — same fail-open convention as `cache::HashIndex::load`.
    pub(crate) fn load<'a>(path: &Path, plain: &PlainFolders, pictures: impl IntoIterator<Item = &'a str>) -> Self {
        let read = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .filter(|c| c.schema == SCHEMA && c.plain == *plain)
            .unwrap_or_default();
        Self { source_policy: SourcePolicy::default().with_plain(plain.clone(), pictures), plain: plain.clone(), ..read }
    }

    /// A cache populated by the real scan over `files`, for tests that need
    /// the declarations the page-map pass would have left behind.
    #[cfg(test)]
    pub(super) fn scanned_for_test(
        files: &[crate::types::content::FileInfo],
        source_path: &Path,
    ) -> Self {
        let mut cache = Self::default();
        let root = crate::vault::paths::VaultRoot::resolve(source_path);
        let locate = |p: &str| on_disk(source_path, p);
        let (overrides, winners) = super::elect_homes_with_evicted(files, &root, &Default::default(), &locate, &|_| false, &cache);
        let members_config = crate::build::scan::members::config_declares_members(source_path);
        scan_frontmatter_urls_with_evicted(files, &super::folder_homes(&winners, &overrides, root.name()), &locate, &mut cache, &|_| false, members_config);
        cache
    }

    /// The validated `lang:` recorded for one source path, if that file
    /// declares one.
    ///
    /// Deliberately NOT equivalent to re-reading the file, and the difference
    /// cuts both ways. A file that was evicted or unreadable THIS build keeps
    /// the entry it had, so a declaration survives a cloud eviction instead of
    /// collapsing to inference — but the same mechanism serves a STALE
    /// declaration for an index edited on another machine and then evicted
    /// locally, where the read this replaced would have fallen to inference.
    /// Bounded: the next download corrects it, and the direction is deliberate
    /// — a language the author declared beats one guessed from bodies.
    pub(super) fn declared_lang(&self, source_path: &str) -> Option<&str> {
        if self.access(source_path) == Access::Denied { return None; }
        self.entries.get(source_path)?.lang.as_deref()
    }

    fn access(&self, source_path: &str) -> Access {
        SourcePolicy::effective(self.entries.get(source_path).and_then(|e| e.access), || self.source_policy.inherited_declarations(source_path))
    }

    /// Whether the page's effective access restricts its public view.
    pub(crate) fn is_members(&self, source_path: &str) -> bool {
        self.access(source_path).is_restricted()
    }

    /// Whether any of `files` declares page or folder access, by what a
    /// build read of it, this one or an earlier one.
    pub(crate) fn declares_members(&self, files: &[crate::types::content::FileInfo]) -> bool {
        files.iter().filter_map(|f| self.entries.get(&f.path)).any(|e| e.access.is_some() || e.cascade.is_some())
    }

    /// Whether any of `files` is restricted, by its own `members:` or by inheritance.
    pub(crate) fn restricts_pages(&self, files: &[crate::types::content::FileInfo]) -> bool {
        files.iter().any(|f| self.is_members(&f.path))
    }

    /// The entry for `source_path` while the file's stat now, `current`, still vouches for it.
    fn vouched(&self, source_path: &str, current: Option<&FileStat>) -> Option<&FrontmatterScanEntry> {
        let (current, entry) = (current?, self.entries.get(source_path)?);
        entry.stat.vouches_for(current, entry.recorded_at).then_some(entry)
    }

    /// The home election's `(home, translation_key)` for a file the cache
    /// vouches for; `None` means the file must be read.
    pub(super) fn vouched_home_claim(&self, source_path: &str, current: Option<&FileStat>) -> Option<(Option<bool>, Option<String>)> {
        self.vouched(source_path, current).map(|entry| (entry.home, entry.translation_key.clone()))
    }

    pub(super) fn is_partial(&self, source_path: &str) -> bool {
        self.access(source_path) != Access::Denied && self.entries.get(source_path).is_some_and(|e| e.partial)
    }

    /// Persist to disk. Goes through `io_utils` because this file lives
    /// under `.moss/build.nosync/` (dataless is treated as absent there).
    pub(crate) fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        crate::build::io_utils::write_output(path, &json)
    }
}

/// Strip one layer of matching surrounding quotes, as a YAML load would — for
/// the simplified dialect only, whose parser hands back raw text.
fn unquote(v: &str) -> &str {
    for q in ['"', '\''] {
        if let Some(inner) = v.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return inner;
        }
    }
    v
}

/// Scans every markdown file's frontmatter for `url:` and `external_url:` in
/// ONE read+parse pass per file — both fields live on the same parsed
/// frontmatter struct, so `build_page_map`/`build_external_url_map` running
/// separately used to each pay for their own pass over the same bytes.
/// Consults `cache` first and skips the read entirely for a file whose stat
/// identity still matches what was recorded when its entry was cached.
///
/// Returns `path -> (url_override, external_url)` for every markdown file
/// that is not cloud-evicted or unreadable, and updates `cache` in place
/// with a fresh entry for every file it actually read (cache hits are left
/// untouched). Stale entries for files no longer in `markdown_files` are
/// left in the map too — harmless, and pruning them is the caller's call
/// since eviction/deletion already has its own stale-cleanup pass.
///
/// Each file is read from `locate(path)`, which is the path under the site
/// folder for every build. `homes` are the elected folder homes, whose
/// entries set `cache.source_policy`; `members_config` is whether the site's
/// settings name members.
pub(super) fn scan_frontmatter_urls_with_evicted(
    markdown_files: &[crate::types::content::FileInfo],
    homes: &[&str],
    locate: &dyn Fn(&str) -> PathBuf,
    cache: &mut FrontmatterScanCache,
    is_evicted: &dyn Fn(&Path) -> bool,
    members_config: bool,
) -> std::collections::HashMap<String, (Option<String>, Option<String>)> {
    use std::collections::HashMap;

    let mut out: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    let mut pending = std::collections::HashSet::new();

    for file_info in markdown_files {
        let file_path = &file_info.path;
        let source_file_path = locate(file_path);

        if is_evicted(&source_file_path) {
            pending.insert(file_path.as_str());
            continue;
        }

        let stat = std::fs::metadata(&source_file_path).ok().as_ref().map(FileStat::of);
        if let Some(entry) = cache.vouched(file_path, stat.as_ref()) {
            out.insert(file_path.clone(), (entry.url_override.clone(), entry.external_url.clone()));
            continue;
        }

        let recorded_at = recording_clock();
        let raw = match std::fs::read_to_string(&source_file_path) {
            Ok(c) => c,
            Err(e) => {
                log::info!("frontmatter scan skipping unreadable '{}': {}", file_path, e);
                continue;
            }
        };

        let raw = cache.source_policy.plain_source(file_path, &raw);
        let cascade = declared_cascade(&raw);
        let written = moss_core::frontmatter::typed(&raw);
        let (home, translation_key) = (written.home, written.translation_key.clone());
        // The page's own access only: inheritance needs every home's entry.
        let content = moss_core::frontmatter::members::public_source(&raw);
        let access = declared_access(&raw);
        // A members-only page's public view can carry other frontmatter.
        let fm = match &content { std::borrow::Cow::Borrowed(_) => written, std::borrow::Cow::Owned(public) => moss_core::frontmatter::typed(public) };
        // The simplified dialect's parser splits on the first colon and hands
        // back the raw text, so `lang: "zh-hant"` still wears its quotes. The
        // YAML parser already unquoted; stripping again there would newly
        // accept `lang: '"en"'`.
        let lang_raw = if crate::build::markdown::is_simplified_frontmatter(&content) { fm.lang.map(|c| unquote(c.trim()).to_string()) } else { fm.lang };
        let (frontmatter_url, external_url_raw, partial, nav) = (fm.url, fm.external_url, fm.partial == Some(true), fm.nav);

        // Validated HERE, not at the read site, so a stored code is always one
        // the language rungs may act on — the same allowlist gate
        // `crate::i18n::declared_lang_in_file` applies. That allowlist also
        // contains the one dialect difference this parser has from the
        // serde_yaml reader in `declared_lang_in_file`: the simplified dialect
        // has no comment concept, so `lang: en # note` is the value `en # note`
        // here and `en` there. Rejecting it costs that folder its declaration
        // (it falls to inference) rather than acting on a language nobody
        // declared, and it keeps `lang` reading like every other field of that
        // dialect, which stores `foo # bar` verbatim too.
        let lang = lang_raw
            .map(|c| c.trim().to_string())
            .filter(|c| moss_core::home::is_known_language_code(c));

        if let Some(raw) = external_url_raw.as_deref() {
            // http(s) only — same safety guard as the card-href substitution
            // in page.rs and the wikilink resolver in pipeline.rs. Warn
            // before silently dropping so the user knows why.
            super::warn_invalid_external_url(raw, file_path);
        }
        if partial && nav == Some(true) && !external_url_raw.as_deref().map(str::trim).is_some_and(super::is_valid_nav_target) {
            // A partial is no page, so its nav entry is a link or nothing.
            log::warn!(
                target: "frontmatter",
                "{}: `partial: true` with `nav: true` has no `external_url:`, so it adds nothing to the nav bar. \
                 Set `external_url:` to the address the entry links to, or remove `nav: true`.",
                file_path,
            );
        }
        let external_url = external_url_raw.filter(|u| super::is_valid_external_url(u));

        if let Some(stat) = stat {
            cache.entries.insert(
                file_path.clone(),
                FrontmatterScanEntry {
                    stat,
                    recorded_at,
                    url_override: frontmatter_url.clone(),
                    external_url: external_url.clone(),
                    lang,
                    partial,
                    access,
                    cascade,
                    home,
                    translation_key,
                },
            );
        } else {
            // Stat unavailable (raced delete between the eviction check and
            // here): drop any stale entry rather than caching against an
            // identity we couldn't observe.
            cache.entries.remove(file_path);
        }

        out.insert(file_path.clone(), (frontmatter_url, external_url));
    }

    // Only an entry this build read or stat-vouched speaks for a home.
    let uses_members = members_config || cache.declares_members(markdown_files);
    cache.source_policy = SourcePolicy::from_homes(homes.iter().map(|&home| {
        let current = out.contains_key(home).then(|| cache.entries.get(home)).flatten();
        let unread = if pending.contains(home) { HomeCascade::Pending } else { HomeCascade::Unreadable };
        (home, current.map_or(unread, |entry| HomeCascade::Read(entry.cascade)))
    }), uses_members).with_plain_of(&cache.source_policy);
    for (path, urls) in &mut out {
        if cache.access(path) == Access::Denied { *urls = (None, None); }
    }
    for file in markdown_files {
        let misplaced = out.contains_key(&file.path) && !homes.contains(&file.path.as_str())
            && cache.entries.get(&file.path).is_some_and(|entry| entry.cascade.is_some() && entry.access.is_none());
        if misplaced {
            crate::build::cli_output::log_warn_problem!(
                "[{}] `cascade:` declares access, but this page is not its folder's home (`index.md`, a page named like \
                 its folder, or `home: true`), so it has no effect: nothing beneath it is for members only.",
                file.path
            );
        }
    }
    out
}

/// Cached, merged variant of `build_page_map` + `build_external_url_map`:
/// one frontmatter pass per file (via [`scan_frontmatter_urls_with_evicted`])
/// instead of two, with `cache` absorbing the corpus-scaled cost for files
/// unchanged since it was last written. Returns the same three maps
/// production code already computed with two separate calls:
/// `(page_map, dir_overrides, external_url_map)`.
pub(crate) fn build_page_map_and_external_urls_cached(
    markdown_files: &[crate::types::content::FileInfo],
    source_path: &Path,
    root_folder_name: &str,
    home_file_winners: &std::collections::HashSet<String>,
    home_overrides: &std::collections::HashMap<String, String>,
    cache: &mut FrontmatterScanCache,
) -> (
    std::collections::HashMap<String, String>,
    std::collections::HashMap<String, String>,
    std::collections::HashMap<String, String>,
) {
    build_page_map_and_external_urls_cached_with_evicted(
        markdown_files,
        source_path,
        root_folder_name,
        home_file_winners,
        home_overrides,
        cache,
        &crate::build::icloud::is_evicted_and_requested,
    )
}

/// Same as [`build_page_map_and_external_urls_cached`] with an injectable
/// eviction predicate — see `build_page_map_with_evicted` for the same pattern.
pub(crate) fn build_page_map_and_external_urls_cached_with_evicted(
    markdown_files: &[crate::types::content::FileInfo],
    source_path: &Path,
    root_folder_name: &str,
    home_file_winners: &std::collections::HashSet<String>,
    home_overrides: &std::collections::HashMap<String, String>,
    cache: &mut FrontmatterScanCache,
    is_evicted: &dyn Fn(&Path) -> bool,
) -> (
    std::collections::HashMap<String, String>,
    std::collections::HashMap<String, String>,
    std::collections::HashMap<String, String>,
) {
    let homes = super::folder_homes(home_file_winners, home_overrides, root_folder_name);
    let members_config = crate::build::scan::members::config_declares_members(source_path);
    let scanned = scan_frontmatter_urls_with_evicted(markdown_files, &homes, &|p| on_disk(source_path, p), cache, is_evicted, members_config);
    let (entries, dir_overrides, external_url_map) =
        assemble_page_map(markdown_files, &scanned, root_folder_name, home_file_winners, home_overrides);
    let page_map = entries.into_iter().map(|(k, v, _)| (k, v)).collect();
    (page_map, dir_overrides, external_url_map)
}

/// The page map of [`build_page_map_and_external_urls_cached`] as
/// `(path, url_path, is_index)` in `markdown_files` order, where `is_index`
/// says the page is its folder's home, plus the other two maps, from the
/// pre-scanned `url:` and `external_url:` of each file.
#[allow(clippy::type_complexity)]
pub(super) fn assemble_page_map(
    markdown_files: &[crate::types::content::FileInfo],
    scanned: &std::collections::HashMap<String, (Option<String>, Option<String>)>,
    root_folder_name: &str,
    home_file_winners: &std::collections::HashSet<String>,
    home_overrides: &std::collections::HashMap<String, String>,
) -> (
    Vec<(String, String, bool)>,
    std::collections::HashMap<String, String>,
    std::collections::HashMap<String, String>,
) {
    use std::collections::HashMap;

    let mut entries: Vec<(String, String, bool)> = Vec::new();
    let mut dir_overrides: HashMap<String, String> = HashMap::new();
    let mut external_url_map: HashMap<String, String> = HashMap::new();

    for file_info in markdown_files {
        let file_path = &file_info.path;
        let Some((frontmatter_url, external_url)) = scanned.get(file_path) else {
            // Evicted or unreadable — same skip as build_page_map_with_evicted.
            continue;
        };
        if let Some(url) = external_url {
            external_url_map.insert(file_path.clone(), url.clone());
        }

        let (url_path, is_index, dir_override) = super::page_map_entry(
            file_path,
            frontmatter_url.as_deref(),
            root_folder_name,
            home_file_winners,
            home_overrides,
        );
        if let Some((dir, slug)) = dir_override {
            dir_overrides.insert(dir, slug);
        }

        entries.push((file_path.to_string(), url_path, is_index));
    }

    super::apply_cascading_dir_overrides(&mut entries, &dir_overrides);
    (entries, dir_overrides, external_url_map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::content::FileInfo;

    /// `en/` with a page that declares the election's fields and one that does not.
    fn site() -> (tempfile::TempDir, Vec<FileInfo>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("en")).unwrap();
        std::fs::write(dir.path().join("en/mountain.md"), "---\ntitle: Mountain\ntranslationKey: peak\n---\nBody").unwrap();
        std::fs::write(dir.path().join("en/river.md"), "River").unwrap();
        let files = ["en/mountain.md", "en/river.md"].map(|path| FileInfo { path: path.into(), file_type: "md".into(), size: 0, modified: None }).into();
        (dir, files)
    }

    fn elect(dir: &Path, files: &[FileInfo], cache: &FrontmatterScanCache) -> std::collections::HashMap<String, String> {
        let root = crate::vault::paths::VaultRoot::resolve(dir);
        super::super::compute_home_overrides_with_evicted(files, &root, &|p| on_disk(dir, p), &|_| false, cache)
    }

    #[test]
    fn cached_route_fields_follow_the_current_cascade() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("notes")).unwrap();
        let home = "notes/index.md";
        let child = "notes/report.md";
        let files = [home, child].map(|path| FileInfo { path: path.into(), file_type: "md".into(), size: 0, modified: None });
        std::fs::write(root.join(home), "---\ncascade: {members: paid, access: subscribers}\n---\nNotes").unwrap();
        std::fs::write(root.join(child), "---\nurl: author-path\nexternal_url: https://journal.example/report\nlang: de\npartial: true\n---\nExample report").unwrap();
        let scan = |cache: &mut FrontmatterScanCache| {
            build_page_map_and_external_urls_cached_with_evicted(&files, root, "journal", &[home.to_string()].into(), &Default::default(), cache, &|_| false)
        };
        let check_denied = |cache: &mut FrontmatterScanCache| {
            let (pages, _, external) = scan(cache);
            assert_eq!(pages[child], "notes/report/index.html");
            assert!(!external.contains_key(child));
            assert_eq!(cache.declared_lang(child), None);
            assert!(!cache.is_partial(child));
        };

        let mut cold = FrontmatterScanCache::default();
        check_denied(&mut cold);
        let cache_path = root.join("cached-scan.json");
        cold.save(&cache_path).unwrap();
        let mut warm = FrontmatterScanCache::load(&cache_path, &PlainFolders::default(), []);
        let stat = FileStat::of(&std::fs::metadata(root.join(child)).unwrap());
        assert!(warm.vouched(child, Some(&stat)).is_some());
        check_denied(&mut warm);

        std::fs::write(root.join(home), "---\ncascade: {members: public, access: public}\n---\nNotes").unwrap();
        let (pages, _, external) = scan(&mut warm);
        assert_ne!(pages[child], "notes/report/index.html");
        assert_eq!(external[child], "https://journal.example/report");
        assert_eq!(warm.declared_lang(child), Some("de"));
        assert!(warm.is_partial(child));
    }

    #[test]
    fn the_scan_records_the_home_elections_fields() {
        let (dir, files) = site();
        let cache = FrontmatterScanCache::scanned_for_test(&files, dir.path());
        let entry = &cache.entries["en/mountain.md"];
        assert_eq!((entry.home, entry.translation_key.as_deref()), (None, Some("peak")));
    }

    /// While a file's stat vouches for its entry (the fixture relies on a
    /// sub-second mtime), the election takes the claim from the entry and
    /// does not read the file again.
    #[test]
    fn the_home_election_trusts_a_vouched_entry_over_the_file() {
        let (dir, files) = site();
        let mut cache = FrontmatterScanCache::scanned_for_test(&files, dir.path());
        cache.entries.get_mut("en/mountain.md").unwrap().home = Some(true);
        assert_eq!(elect(dir.path(), &files, &cache).get("en").map(String::as_str), Some("en/mountain.md"));
    }

    #[test]
    fn the_home_election_reads_a_file_changed_since_the_scan() {
        let (dir, files) = site();
        let cache = FrontmatterScanCache::scanned_for_test(&files, dir.path());
        std::fs::write(dir.path().join("en/river.md"), "---\nhome: true\n---\nRiver").unwrap();
        assert_eq!(elect(dir.path(), &files, &cache).get("en").map(String::as_str), Some("en/river.md"));
    }
}
