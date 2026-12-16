//! URL redirect management: the rename history, and the one writer of every
//! redirect stub and copy.
//!
//! When a user renames a page (changing its URL slug), old URLs should redirect
//! to new ones via HTML meta-refresh files. This module detects renames,
//! manages the persistent redirect map, and writes the build's redirects from
//! the merged table (`redirect_table`: renames, `[redirects]`, the generator's
//! former paths).
//!
//! ## Workflow
//!
//! 1. Compare previous and current `ArticleMap` to detect renames via stable UIDs
//! 2. Merge new renames into the persistent redirect map (with chain resolution)
//! 3. Merge in the other two sources, plan each entry's static form, and write
//!    the stubs and copies; a stub whose bytes are already on disk is left as it is

use crate::build::assets::paths::compute_binary_hash;
use crate::build::manifest::live_baseline::{self, Baseline, LiveBaseline, Unreadable};
use crate::build::scan::article_map::ArticleMap;
use crate::i18n::{t, Language};
#[cfg(test)]
use crate::types::content::file_entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// Detect URL renames by comparing page UIDs between what is live and what
/// this build produced.
///
/// For each UID present in both at different pretty-URLs, records
/// `old_url → new_url`. Articles and folder homes are matched alike; pages
/// without a UID are skipped.
///
/// The baseline is a [`LiveBaseline`] rather than a whole `ArticleMap` because
/// uid and URL are all this ever read of it — see
/// [`crate::build::manifest::live_baseline`] for what the other 300× was.
pub fn detect_renames(
    previous: &LiveBaseline,
    current_map: &ArticleMap,
) -> HashMap<String, String> {
    let prev_uid_to_url = previous.urls_by_uid();

    let curr_uid_to_url = current_urls_by_uid(current_map);
    let mut renames = HashMap::new();

    for (uid, old_url) in &prev_uid_to_url {
        if let Some(new_url) = curr_uid_to_url.get(uid) {
            if old_url != new_url {
                renames.insert(old_url.to_string(), new_url.to_string());
            }
        }
    }

    renames
}

/// Where each uid this build gave a page (article or folder home) is served.
fn current_urls_by_uid(map: &ArticleMap) -> HashMap<&str, &str> {
    let articles = map.articles.iter().filter_map(|(url, info)| Some((info.uid.as_deref()?, url.as_str())));
    let homes = map.page_uids.iter().map(|(url, uid)| (uid.as_str(), url.as_str()));
    articles.chain(homes).collect()
}

/// Forwards for the folders a rename moved, derived from the page renames: a
/// folder without an `index.md` has no uid of its own to follow. `a/b/c/ →
/// z/b/c/` proposes `a/ → z/` and `a/b/ → z/b/`. A proposal `F → G` holds when
/// the last publish served `F`, this build serves nothing there, and every
/// page `previous` held under `F` that this build still has is now at the same
/// place under `G`; two proposals for one `F` cancel out.
pub fn folder_forwards(
    renames: &HashMap<String, String>,
    previous: &LiveBaseline,
    previous_files: &HashMap<String, String>,
    current_by_uid: &HashMap<&str, &str>,
    current_urls: &HashSet<String>,
) -> HashMap<String, String> {
    let mut proposed: HashMap<String, Option<String>> = HashMap::new();
    for (old, new) in renames {
        let (o, n): (Vec<&str>, Vec<&str>) = (old.split_terminator('/').collect(), new.split_terminator('/').collect());
        let mut k = 1;
        while k < o.len() && k < n.len() && o[o.len() - k] == n[n.len() - k] {
            let folder = |segs: &[&str]| format!("{}/", segs.join("/"));
            let (from, to) = (folder(&o[..o.len() - k]), folder(&n[..n.len() - k]));
            proposed.entry(from).and_modify(|t| if t.as_deref() != Some(to.as_str()) { *t = None }).or_insert(Some(to));
            k += 1;
        }
    }
    proposed
        .into_iter()
        .filter_map(|(from, to)| Some((from, to?)))
        .filter(|(from, to)| {
            from != to
                && !renames.contains_key(from)
                && previous_files.contains_key(&pretty_url_to_fs_path(from))
                && !current_urls.contains(from)
                && previous.entries.iter().filter(|e| e.url.starts_with(from.as_str()) && e.url != *from).all(|e| {
                    current_by_uid.get(e.uid.as_str()).is_none_or(|now| e.url.strip_prefix(from.as_str()).is_some_and(|rel| *now == format!("{to}{rel}")))
                })
        })
        .collect()
}

/// Every URL a real page — article or folder index — will serve in this
/// build, in the pretty-URL format this module trades in ("foo/bar/", no
/// leading slash).
///
/// The one set two different stub sources must both check before emitting: a
/// detected rename here, or a term redirect from `terms::kind_move_stubs` or
/// `terms::claim_stubs`. Skipping the check silently buries a real page,
/// because the manifest is last-write-wins and a stub emitted after the
/// page's own write simply replaces it with a meta-refresh. `pages` matters
/// here as much as `articles`: a namespace ROOT stub (e.g. `authors/`) lands
/// squarely on the URL a hand-authored folder index uses.
pub fn current_build_urls(current_article_map: &ArticleMap) -> HashSet<String> {
    current_article_map
        .articles
        .keys()
        .chain(current_article_map.pages.keys())
        .cloned()
        .collect()
}

/// Merge new renames into the stored rename history.
///
/// Each rename stays its own edge, `old → new`, and is never collapsed here:
/// a rename detected against the last publish replaces its edge on every
/// build, so an address that only an unpublished build served must not end
/// up as some other entry's target. Collapsing is [`resolve_chains`]' job.
///
/// - New entries override existing ones for the same key
/// - An entry whose old address the current build serves again is dropped
/// - An entry caught in a cycle is dropped
pub fn merge_redirects(
    existing: &BTreeMap<String, String>,
    new_renames: &HashMap<String, String>,
    current_build_urls: &HashSet<String>,
) -> BTreeMap<String, String> {
    let mut history = existing.clone();
    history.extend(new_renames.iter().map(|(k, v)| (k.clone(), v.clone())));
    history.retain(|old_path, _| !current_build_urls.contains(old_path));
    let resolved = resolve_chains(&history);
    history.retain(|old_path, _| resolved.contains_key(old_path));
    history
}

/// Each entry followed to its final target (A→B and B→C give A→C), so every
/// stub forwards in one hop. An entry that loops back on itself has none.
pub fn resolve_chains(history: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let follow = |key: &String| {
        let mut target = history.get(key)?;
        let mut visited = HashSet::from([key]);
        while let Some(next) = history.get(target) {
            if !visited.insert(target) {
                return None;
            }
            target = next;
        }
        (target != key).then(|| (key.clone(), target.clone()))
    };
    history.keys().filter_map(follow).collect()
}

/// How every redirect stub begins. Its `<html>` tag then carries the site's
/// `lang`, so the head is not one fixed string: [`is_redirect_stub`] reads the
/// refresh on the fourth line instead.
const STUB_TOP: &str = "<!DOCTYPE html>\n<html";

/// Whether built HTML is a redirect stub this module wrote. A page's own head
/// is indented, so a stub's unindented refresh line on line four tells them apart.
pub fn is_redirect_stub(html: &str) -> bool {
    html.starts_with(STUB_TOP) && html.lines().nth(3).is_some_and(|line| line.starts_with("<meta http-equiv=\"refresh\""))
}

/// The language a stub it writes speaks: the site's `[site] lang`, English when
/// the config has none or cannot be read (its own errors are reported elsewhere).
pub(crate) fn site_language(paths: &crate::moss_paths::MossPaths) -> Language {
    let project = paths.project_root().to_string_lossy();
    crate::build::site_config::read_project_config(&project)
        .ok()
        .and_then(|config| config.site_lang().map(Language::from_bcp47_lenient))
        .unwrap_or_default()
}

/// Generate an HTML redirect page for the given target URL, in `lang`.
///
/// An immediate `<meta http-equiv="refresh">`, a `<link rel="canonical">`
/// naming the target and a fallback anchor link, the form static generators
/// share for an alias page. It also says `noindex`: a stub never wants to be
/// found by search, its target does, under its own address (and an unlisted
/// page's old address is as secret as its new one).
pub fn generate_redirect_html(target_url: &str, lang: Language) -> String {
    // Ensure absolute path (pretty URLs from article-map don't have leading /);
    // an external https URL is already absolute.
    let absolute = if target_url.starts_with('/') || target_url.starts_with("https://") {
        target_url.to_string()
    } else {
        format!("/{target_url}") // allow:served-path-url-construct (user-authored redirect target URL from frontmatter, not a framework asset)
    };
    // The target is author text (a `[redirects]` line, a `#fragment`): escaped
    // here, at the one place a stub is written, so no source can break out of
    // the attribute or the link text.
    let absolute = crate::build::page::meta::escape_html_attr(&absolute);
    let (title, moved_to) = (t(lang, "redirect_title"), t(lang, "redirect_moved_to"));
    let tag = lang.as_bcp47_attr();
    format!(
        r#"{STUB_TOP} lang="{tag}"><head>
<meta charset="utf-8">
<meta http-equiv="refresh" content="0; url={absolute}">
<meta name="robots" content="noindex">
<link rel="canonical" href="{absolute}">
<title>{title}</title>
</head><body>
<p>{moved_to} <a href="{absolute}">{absolute}</a>.</p>
</body></html>"#
    )
}

/// Convert a pretty URL to a filesystem path for the redirect stub.
///
/// All article pretty URLs map to `{path}/index.html` since moss generates
/// directory-style output (`slug/index.html`).
///
/// - `"foo/bar/"` → `"foo/bar/index.html"`
/// - `"foo/bar"` → `"foo/bar/index.html"`
/// - `""` → `"index.html"` (root)
pub fn pretty_url_to_fs_path(pretty_url: &str) -> String {
    let trimmed = pretty_url.trim_end_matches('/');
    if trimmed.is_empty() {
        "index.html".to_string()
    } else {
        format!("{}/index.html", trimmed)
    }
}

/// What the table needs beyond the persisted history and the article map.
#[derive(Default)]
pub struct TableInputs {
    /// Term redirects, `(old, new)`: namespace moves and claimed terms' generated addresses; recomputed every build, stored nowhere.
    pub term_stubs: Vec<(String, String)>,
    /// The site resolved a real (non-loopback) URL: only then does the build
    /// serve the generator's former paths.
    pub has_deployed_url: bool,
    /// The `[redirects]` entries of the config the build already parsed.
    pub declared: Vec<(String, String)>,
    /// Addresses the background phase writes after the table is planned.
    pub written_later: std::collections::BTreeSet<String>,
}

/// A copy of a file the background phase writes, `(old address, target)`:
/// that phase writes it from the bytes it holds for the target.
pub(crate) type LaterCopy = (crate::build::served_path::ServedPath, String);

/// Build-time entry point: detect renames, write every redirect into `pending`,
/// and persist `redirects.json`.
///
/// Call this in `generate_blocking_content` AFTER `build_article_map` so the in-memory
/// `current_article_map` is available. The baseline for rename detection is the
/// record of what is live (`manifest::live_baseline`), written by
/// `deploy::landed` when a publish lands — so it reflects what URLs are serving
/// at the point a new build starts. Returns what to tell the user about that
/// record; an unreadable one detects no renames rather than claiming none.
///
/// Stubs and copies are emitted into `pending` via `BuildContext::for_render`,
/// so `seal()` covers them and the generation-id is stable for all of them.
pub fn emit_redirect_table(
    paths: &crate::moss_paths::MossPaths,
    current_article_map: &ArticleMap,
    inputs: &TableInputs,
    output_dir: &Path,
    pending: &mut crate::build::manifest::PendingManifest,
) -> Result<(BaselineHealth, Vec<LaterCopy>), String> {
    use super::redirect_table::{self as table, Candidate, Form, Probe};
    use crate::build::context::BuildContext;
    use crate::build::manifest::HashBucket;

    let baseline = live_baseline::load(paths);

    // `Err` here means the file is present but could not be read — evicted by
    // the sync client, half-synced, bad permissions. The merge below would then
    // start from an empty history and the save would write that back, erasing
    // every redirect the site has ever accumulated. So an unreadable file
    // suppresses the SAVE, not the build: the stubs already on disk keep
    // serving, and the next build (after the download lands) writes the real
    // merge. Only a file that is provably absent is legitimately "no redirects
    // yet".
    let existing: Option<BTreeMap<String, String>> = load_redirects(paths);
    // An unreadable baseline detects NO new renames — not "no renames". The
    // difference is the one the uid-remint bug is about: a build that decides against a
    // record it could not read publishes that decision. Every stub already in
    // `redirects.json` keeps serving (they are merged below and re-emitted),
    // so the site loses nothing it has already earned; what it cannot do is
    // notice a move made since the last publish, and the advisory says so
    // instead of telling the user their site is complete.
    let mut new_renames = match &baseline {
        Baseline::Present(projection) => detect_renames(projection, current_article_map),
        Baseline::Absent | Baseline::Unreadable(_) => HashMap::new(),
    };
    use crate::build::manifest::{backfill, published_record};
    use crate::build::media::qr::qr_key_for_url_path;
    let current_urls = current_build_urls(current_article_map);
    let previous = published_record::load_address_baseline(paths, backfill::publish_target(paths).as_deref());
    if let (Baseline::Present(projection), Some(previous)) = (&baseline, &previous) {
        let by_uid = current_urls_by_uid(current_article_map);
        let folders = folder_forwards(&new_renames, projection, &previous.files, &by_uid, &current_urls);
        new_renames.extend(folders);
    }
    let mut history = merge_redirects(existing.as_ref().unwrap_or(&BTreeMap::new()), &new_renames, &current_urls);
    // QR codes are derived from the stubs on every build; drop the ones older builds saved.
    history.retain(|from, _| !from.starts_with("qr/"));

    match existing {
        Some(_) => {
            if let Err(e) = save_redirects(paths, &history, pending.input_evidence().as_ref()) {
                log::info!("Failed to save redirects.json: {}", e);
            }
        }
        None => crate::build::cli_output::log_note!(
            "redirects.json could not be read (still in the cloud?) — emitting the \
             redirects this build can see, but NOT rewriting the file: overwriting it \
             from an empty history would erase every earlier redirect"
        ),
    }

    // The three sources, weakest first: a later entry for the same old address
    // replaces an earlier one, so a hand-declared line beats the build's own
    // (unless it has no static form, see `plan`).
    let trusted = |from: &str, to: &str| Candidate { from: from.into(), to: to.into(), declared: false };
    let mut candidates: Vec<Candidate> = Vec::new();
    if inputs.has_deployed_url {
        candidates.extend(table::FORMER_PATHS.iter().map(|(from, to)| trusted(from, to)));
    }
    candidates.extend(resolve_chains(&history).iter().map(|(from, to)| trusted(from, to)));
    candidates.extend(inputs.term_stubs.iter().map(|(from, to)| trusted(from, to)));
    candidates.extend(
        inputs.declared.iter().map(|(from, to)| Candidate { from: from.clone(), to: to.clone(), declared: true }),
    );
    let project_root = paths.project_root();
    let probe = Probe { pending, source_root: project_root, written_later: &inputs.written_later };
    let table::Plan { entries: mut planned, folder_moves } = table::plan(candidates, &probe);
    // A page kept by a redirect keeps the address of what hangs off it: its QR
    // code and its markdown copy, each a copy of its target's.
    let mut keep_companion = |address: &dyn Fn(&str) -> Option<String>, made: &dyn Fn(&str) -> bool| {
        let kept: Vec<Candidate> = planned
            .iter()
            .filter(|p| p.form == Form::Stub)
            .filter_map(|p| match &p.to {
                table::Target::Internal(t, _) => Some((address(p.from.key())?, address(t.key())?)),
                table::Target::External(_) => None,
            })
            .filter(|(old, new)| previous.as_ref().is_some_and(|p| p.files.contains_key(old)) && made(new))
            .map(|(old, new)| trusted(&old, &new))
            .collect();
        planned.extend(table::plan(kept, &probe).entries);
    };
    keep_companion(&|url_path| Some(qr_key_for_url_path(url_path)), &|key| pending.is_registered(key));
    keep_companion(
        &|url_path| Some(crate::build::served_path::ServedPath::for_markdown_copy(url_path)?.as_str().to_string()),
        &|key| inputs.written_later.contains(key),
    );

    let records = crate::system::build_records::records();
    let folder_key = project_root.to_string_lossy().into_owned();
    // A copy of a file this build generated (the feed) is written now, from the
    // bytes it holds; a stage read at the seal could see a newer build's. A
    // folder file's copy waits for the seal, which has its served bytes (a
    // picture the image pipeline re-encoded after this table was planned).
    let mut copies: Vec<super::kept_addresses::KeptCopy> = Vec::new();
    let mut later_copies: Vec<LaterCopy> = Vec::new();
    for p in planned.iter().filter(|p| p.form == Form::Copy) {
        let table::Target::Internal(t, _) = &p.to else { continue };
        let staged = output_dir.join(t.key());
        if inputs.written_later.contains(t.key()) {
            later_copies.push((p.from.served_path().clone(), t.key().to_string()));
        } else if pending.is_registered(t.key()) && staged.is_file() {
            let bytes = std::fs::read(&staged).map_err(|e| format!("Failed to read '{}': {}", staged.display(), e))?;
            BuildContext::for_render(output_dir, pending)
                .emit_held(p.from.served_path(), bytes, HashBucket::Files)
                .map_err(|e| format!("Failed to emit redirect copy '{}': {}", p.from.key(), e))?;
        } else {
            copies.push(super::kept_addresses::KeptCopy { from: p.from.key().to_string(), to: t.key().to_string(), raw: t.raw().to_string() });
        }
    }
    records.record_late_redirects(&folder_key, super::kept_addresses::LateRedirects { copies, folder_moves });
    // An `.html` stub goes to the slot pass in memory, like a rendered page, so
    // no pass reads it back from the stage; the pass covers only `.html`.
    let pages: HashSet<String> = pending.source_to_output().values().cloned().collect();
    for p in planned.iter().filter(|p| p.form == Form::Stub) {
        let sp = p.from.served_path();
        let html = generate_redirect_html(&p.to.href(), site_language(paths));
        if sp.as_str().ends_with(".html") {
            pending.register_unwritten_page(sp, html);
        } else {
            BuildContext::for_render(output_dir, pending)
                .emit(sp, html.as_bytes(), HashBucket::Files)
                .map_err(|e| format!("Failed to emit redirect stub '{}': {}", sp.as_str(), e))?;
        }
        // A stub to one of the author's pages is that page's old address.
        if let table::Target::Internal(t, _) = &p.to {
            if pages.contains(t.key()) || t.is_html_file() {
                pending.register_page_stub(sp.as_str(), t.key());
            }
        }
    }
    if !planned.is_empty() {
        log::debug!("build: emitted {} redirect(s) into pending manifest", planned.len());
    }

    Ok((BaselineHealth::of(paths, &baseline), later_copies))
}

/// What the caller should tell the user about the live-record baseline.
///
/// Returned rather than reported here because this module owns no reporter —
/// and because the two facts it carries are not redirect facts. They are facts
/// about the record, which duplicate-uid resolution reads too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaselineHealth {
    /// A record was read, or there is honestly nothing to read yet.
    Fine,
    /// A record exists and could not be used.
    Unusable(Unreadable),
    /// This site is published, but nothing here says what is live: either
    /// there is no record at all, or the records were written before moss kept
    /// note IDs in them. Either way the next rename leaves no forwarding link
    /// until one more publish rewrites the record.
    ///
    /// Told to the log, not to the author (2026-08-29): the next publish ends
    /// this on its own, so there is nothing for her to decide, and the notice
    /// that used to carry it read as a fault report.
    NoBaselineYet,
}

impl BaselineHealth {
    fn of(paths: &crate::moss_paths::MossPaths, baseline: &Baseline) -> Self {
        match baseline {
            // A record that predates note IDs is not damaged and waiting will
            // not improve it — it is simply an older shape, and one publish
            // replaces it. That is the same sentence as "no record yet", so it
            // gets the same verdict rather than an alarm of its own.
            Baseline::Unreadable(Unreadable::PredatesUids) => BaselineHealth::NoBaselineYet,
            Baseline::Unreadable(u) => BaselineHealth::Unusable(*u),
            Baseline::Present(_) => BaselineHealth::Fine,
            Baseline::Absent if site_has_been_published(paths) => BaselineHealth::NoBaselineYet,
            Baseline::Absent => BaselineHealth::Fine,
        }
    }
}

/// Has this site ever gone live, according to state kept outside the publish
/// record?
///
/// Asked so that "no baseline" can be told apart from "never published", which
/// is the ordinary state of a site nobody has shipped yet and deserves no
/// advisory at all.
fn site_has_been_published(paths: &crate::moss_paths::MossPaths) -> bool {
    crate::build::site_config::get_domain_config(&paths.project_root().to_string_lossy())
        .map(|c| c.last_deployment_at.is_some())
        .unwrap_or(false)
}

/// Load the redirect history from `.moss/redirects.json`, or, while there is
/// none, from where an older moss kept it, `.moss/data/redirects.json`. Once the
/// new file exists the old one is ignored: it stays in the folder, and read on,
/// it would bring back a redirect deleted since.
///
/// `None` means a file is present but could not be read — see
/// `emit_redirect_table`, where that is the difference between merging and
/// erasing. `Some(empty)` means both are genuinely absent (or empty), which is
/// the ordinary state of a site that has never renamed a page.
pub fn load_redirects(paths: &crate::moss_paths::MossPaths) -> Option<BTreeMap<String, String>> {
    for path in [paths.redirects(), paths.data_dir().join("redirects.json")] {
        match crate::build::cloud_readiness::read_input_if_present(&path) {
            Ok(Some(contents)) => return Some(serde_json::from_str(&contents).unwrap_or_default()),
            Ok(None) => {}
            Err(e) => {
                log::info!("could not read {} ({e})", path.display());
                return None;
            }
        }
    }
    Some(BTreeMap::new())
}

/// Save the redirect history to `.moss/redirects.json`.
///
/// Deliberately NOT an `io_utils` output write. This file is user state — a
/// site's rename history, it syncs on purpose, and it is not regenerable — so
/// the "dataless is absent" rule for regenerable output does not reach it. If
/// the sync client has evicted it, clobbering it with a map that has lost the
/// history is worse than failing.
pub fn save_redirects(
    paths: &crate::moss_paths::MossPaths,
    redirects: &BTreeMap<String, String>,
    evidence: Option<&crate::build::cloud_ledger::InputEvidence>,
) -> Result<(), String> {
    let path = paths.redirects();
    let json = serde_json::to_string_pretty(redirects)
        .map_err(|e| format!("Failed to serialize redirects: {}", e))?;
    if !std::fs::read(&path).is_ok_and(|existing| existing == json.as_bytes()) {
        if let Some(parent) = path.parent() {
            // allow:raw_write .moss, not the build tree
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create {}: {}", parent.display(), e))?;
        }
        std::fs::write(&path, json.as_bytes())  // allow:raw_write user state under .moss, not regenerable output
            .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
    }
    if let Some(evidence) = evidence {
        evidence.moss_left(&path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`emit_redirect_table`], then write the stubs it leaves to the slot pass,
    /// which these tests do not run.
    fn emit_and_stage(
        paths: &crate::moss_paths::MossPaths,
        map: &ArticleMap,
        inputs: &TableInputs,
        output_dir: &Path,
        pending: &mut crate::build::manifest::PendingManifest,
    ) -> Result<BaselineHealth, String> {
        let (health, _) = emit_redirect_table(paths, map, inputs, output_dir, pending)?;
        crate::build::emit::slots::write_as_rendered(output_dir, pending.take_unwritten_pages()).map_err(crate::build::outcome::BuildStopped::into_message)?;
        Ok(health)
    }
    use crate::build::scan::article_map::ArticleInfo;
    use std::collections::{BTreeMap, HashMap};

    /// Helper to create an ArticleInfo with the given UID (other fields use defaults).
    fn article_info_with_uid(uid: Option<&str>) -> ArticleInfo {
        ArticleInfo {
            source_path: String::new(),
            title: String::new(),
            body: None,
            frontmatter: HashMap::new(),
            url_path: String::new(),
            date: None,
            tags: vec![],
            uid: uid.map(|s| s.to_string()),
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        }
    }

    /// What a map says is live, as a landed publish would have recorded it.
    fn projection_of(map: &ArticleMap) -> LiveBaseline {
        live_baseline::from_article_map(map)
    }

    /// `folder_forwards` over a folder `river/` whose pages were at `before`
    /// and are now at `after` (`None`: deleted), the folder served last time.
    fn forwards_for(before: &[(&str, &str)], after: &[(&str, Option<&str>)]) -> HashMap<String, String> {
        let entry = |uid: &str, url: &str| crate::build::manifest::change_set::LiveEntry {
            uid: uid.into(), url: url.into(), source_path: String::new(), title: String::new(),
        };
        let previous = LiveBaseline { entries: before.iter().map(|(uid, url)| entry(uid, url)).collect(), ..Default::default() };
        let by_uid: HashMap<&str, &str> = after.iter().filter_map(|(uid, now)| Some((*uid, (*now)?))).collect();
        let old = |uid: &str| before.iter().find(|(u, _)| *u == uid).unwrap().1.to_string();
        let renames: HashMap<String, String> =
            by_uid.iter().filter(|(uid, now)| old(uid) != **now).map(|(uid, now)| (old(uid), now.to_string())).collect();
        let files = HashMap::from([("river/index.html".to_string(), "h".to_string())]);
        let urls: HashSet<String> = by_uid.values().map(|u| u.to_string()).collect();
        folder_forwards(&renames, &previous, &files, &by_uid, &urls)
    }

    #[test]
    fn a_renamed_folder_forwards_its_own_address() {
        let before = [("u1", "river/flood/"), ("u2", "river/banks/high/")];
        let moved = forwards_for(&before, &[("u1", Some("stream/flood/")), ("u2", Some("stream/banks/high/"))]);
        assert_eq!(moved, HashMap::from([("river/".to_string(), "stream/".to_string())]), "river/banks/ was never served");
        let one_deleted = forwards_for(&before, &[("u1", Some("stream/flood/")), ("u2", None)]);
        assert_eq!(one_deleted.get("river/").map(String::as_str), Some("stream/"));
    }

    #[test]
    fn a_folder_whose_pages_did_not_all_move_together_is_not_forwarded() {
        let before = [("u1", "river/flood/"), ("u2", "river/rain/")];
        assert!(forwards_for(&before, &[("u1", Some("stream/flood/")), ("u2", Some("river/rain/"))]).is_empty(), "a page stayed");
        assert!(forwards_for(&before, &[("u1", Some("stream/flood/")), ("u2", Some("lake/rain/"))]).is_empty(), "two new folders");
    }

    // ---------------------------------------------------------------
    // detect_renames
    // ---------------------------------------------------------------

    /// A folder under `target/test-tmp`, its paths, and its output directory.
    fn qr_fixture() -> (tempfile::TempDir, crate::moss_paths::MossPaths, std::path::PathBuf) {
        let test_tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().join("target/test-tmp");
        std::fs::create_dir_all(&test_tmp).unwrap();
        let tmp = tempfile::TempDir::new_in(&test_tmp).unwrap();
        let paths = crate::moss_paths::MossPaths::new(tmp.path());
        let output = tmp.path().join("output");
        (tmp, paths, output)
    }

    #[test]
    fn published_folder_paths_and_qr_files_survive_slug_changes() {
        use crate::build::context::BuildContext;
        use crate::build::manifest::{change_set::PublishedSnapshot, published_record, HashBucket, PendingManifest};
        use crate::build::media::qr::qr_key_for_url_path;
        use crate::build::scan::article_map::to_pretty_url;
        use crate::build::served_path::ServedPath;
        use crate::types::content::SiteHashes;

        let (_tmp, paths, output) = qr_fixture();
        let cases = [
            ("cafe\u{301}/index.md", "cafe/index.html", "café/index.html", "home0001"),
            ("folder/index.md", "share-id/index.html", "share/id/index.html", "home0002"),
            ("ordinary.md", "path-item/index.html", "path/item/index.html", "arti0001"),
            ("note-e\u{301}.md", "note-e/index.html", "note-é/index.html", "arti0002"),
        ];
        let mut previous_map = ArticleMap::new();
        let mut current_map = ArticleMap::new();
        let mut record = PublishedSnapshot { target: "moss:fixture".into(), ..Default::default() };
        let mut pending = PendingManifest::new(SiteHashes::default());
        for (source, old, new, uid) in cases {
            record.source_to_output.insert(source.into(), old.into());
            record.files.insert(old.into(), "old-page".into());
            record.files.insert(qr_key_for_url_path(old), "old-qr".into());
            let mut info = article_info_with_uid(Some(uid));
            info.source_path = source.into();
            previous_map.articles.insert(to_pretty_url(old), info.clone());
            if source.ends_with("index.md") {
                current_map.pages.insert(to_pretty_url(new), source.into());
                current_map.page_uids.insert(to_pretty_url(new), uid.into());
            } else {
                current_map.articles.insert(to_pretty_url(new), info);
            }
            let page = ServedPath::from_source(new).unwrap();
            pending.register_source_mapping(source.into(), &page);
            for (key, bytes) in [(new.to_string(), b"<html>current page</html>".as_slice()), (qr_key_for_url_path(new), b"<svg>current QR</svg>".as_slice())] {
                BuildContext::for_render(&output, &mut pending)
                    .emit(&ServedPath::from_source(&key).unwrap(), bytes, HashBucket::Files).unwrap();
            }
        }
        record.triples = Some(projection_of(&previous_map).entries);
        published_record::save(&paths, &record).unwrap();
        emit_and_stage(&paths, &current_map, &TableInputs { has_deployed_url: true, ..Default::default() }, &output, &mut pending).unwrap();
        let mut sealed = pending.seal();
        let late = crate::system::build_records::records().late_redirects(&paths.project_root().to_string_lossy());
        crate::build::feeds::kept_addresses::keep(&paths, &output, &mut sealed, &late);
        for (_, old, new, _) in cases {
            assert!(sealed.files().contains_key(old), "old page missing from seal: {old}");
            assert!(std::fs::read_to_string(output.join(old)).unwrap().contains(&format!("url=/{}", to_pretty_url(new))));
            let old_qr = qr_key_for_url_path(old);
            assert!(sealed.files().contains_key(&old_qr), "old QR missing from seal: {old_qr}");
            assert_eq!(std::fs::read(output.join(&old_qr)).unwrap(), std::fs::read(output.join(qr_key_for_url_path(new))).unwrap());
        }
        let saved = load_redirects(&paths).unwrap();
        assert!(!saved.keys().any(|k| k.starts_with("qr/")), "QR codes are derived each build, never saved: {saved:?}");
    }

    /// A page whose source is gone but whose address a redirect keeps, from
    /// redirects.json or a `[redirects]` line, keeps its QR code's address as a
    /// copy of the target's code, whatever `#part` or capitals the target has.
    #[test]
    fn a_redirected_pages_qr_code_keeps_its_address() {
        use crate::build::context::BuildContext;
        use crate::build::manifest::{change_set::PublishedSnapshot, published_record, HashBucket, PendingManifest};
        use crate::build::media::qr::qr_key_for_url_path;
        use crate::build::served_path::ServedPath;
        use crate::types::content::SiteHashes;

        let (_tmp, paths, output) = qr_fixture();
        let mut record = PublishedSnapshot { target: "moss:fixture".into(), ..Default::default() };
        for (source, old) in [("notes/a.md", "notes/a/index.html"), ("sources.md", "sources/index.html"), ("frag.md", "frag/index.html"), ("caps.md", "caps/index.html")] {
            record.source_to_output.insert(source.into(), old.into());
            record.files.insert(old.into(), "old-page".into());
            record.files.insert(qr_key_for_url_path(old), "old-qr".into());
        }
        published_record::save(&paths, &record).unwrap();
        let saved_by_an_older_build = ("qr/notes/a.svg".to_string(), "qr/records.svg".to_string());
        save_redirects(&paths, &BTreeMap::from([("notes/a/".to_string(), "records/".to_string()), saved_by_an_older_build]), None).unwrap();
        let mut pending = PendingManifest::new(SiteHashes::default());
        let page = ServedPath::from_source("records/index.html").unwrap();
        pending.register_source_mapping("records.md".into(), &page);
        for (key, bytes) in [("records/index.html", b"<html>records</html>".as_slice()), ("qr/records.svg", b"<svg>records QR</svg>".as_slice())] {
            BuildContext::for_render(&output, &mut pending).emit(&ServedPath::from_source(key).unwrap(), bytes, HashBucket::Files).unwrap();
        }
        let declared = [("/sources/", "/records/"), ("/frag/", "/records/#held"), ("/caps/", "/Records/")];
        let inputs = TableInputs { has_deployed_url: true, declared: declared.iter().map(|(f, t)| (f.to_string(), t.to_string())).collect(), ..Default::default() };
        emit_and_stage(&paths, &ArticleMap::new(), &inputs, &output, &mut pending).unwrap();
        let mut sealed = pending.seal();
        let late = crate::system::build_records::records().late_redirects(&paths.project_root().to_string_lossy());
        crate::build::feeds::kept_addresses::keep(&paths, &output, &mut sealed, &late);
        for old_qr in ["qr/notes/a.svg", "qr/sources.svg", "qr/frag.svg", "qr/caps.svg"] {
            assert!(sealed.files().contains_key(old_qr), "old QR missing from seal: {old_qr}");
            assert_eq!(std::fs::read(output.join(old_qr)).unwrap(), b"<svg>records QR</svg>", "{old_qr}");
        }
        assert!(!load_redirects(&paths).unwrap().keys().any(|k| k.starts_with("qr/")), "a QR entry an older build saved is retired");
    }

    #[test]
    fn detect_renames_same_uid_different_url() {
        let mut prev = ArticleMap::new();
        prev.articles.insert(
            "posts/old-slug/".to_string(),
            article_info_with_uid(Some("uid-abc")),
        );

        let mut curr = ArticleMap::new();
        curr.articles.insert(
            "posts/new-slug/".to_string(),
            article_info_with_uid(Some("uid-abc")),
        );

        let renames = detect_renames(&projection_of(&prev), &curr);
        assert_eq!(renames.len(), 1);
        assert_eq!(renames.get("posts/old-slug/").unwrap(), "posts/new-slug/");
    }

    #[test]
    fn detect_renames_same_uid_same_url_no_rename() {
        let mut prev = ArticleMap::new();
        prev.articles.insert(
            "posts/article/".to_string(),
            article_info_with_uid(Some("uid-123")),
        );

        let mut curr = ArticleMap::new();
        curr.articles.insert(
            "posts/article/".to_string(),
            article_info_with_uid(Some("uid-123")),
        );

        let renames = detect_renames(&projection_of(&prev), &curr);
        assert!(renames.is_empty());
    }

    #[test]
    fn detect_renames_uid_only_in_previous_no_rename() {
        let mut prev = ArticleMap::new();
        prev.articles.insert(
            "posts/deleted/".to_string(),
            article_info_with_uid(Some("uid-del")),
        );

        let curr = ArticleMap::new(); // empty — page was deleted

        let renames = detect_renames(&projection_of(&prev), &curr);
        assert!(renames.is_empty());
    }

    #[test]
    fn detect_renames_uid_only_in_current_no_rename() {
        let prev = ArticleMap::new(); // empty — new page

        let mut curr = ArticleMap::new();
        curr.articles.insert(
            "posts/brand-new/".to_string(),
            article_info_with_uid(Some("uid-new")),
        );

        let renames = detect_renames(&projection_of(&prev), &curr);
        assert!(renames.is_empty());
    }

    #[test]
    fn detect_renames_multiple_renames() {
        let mut prev = ArticleMap::new();
        prev.articles.insert(
            "posts/old-a/".to_string(),
            article_info_with_uid(Some("uid-a")),
        );
        prev.articles.insert(
            "posts/old-b/".to_string(),
            article_info_with_uid(Some("uid-b")),
        );

        let mut curr = ArticleMap::new();
        curr.articles.insert(
            "posts/new-a/".to_string(),
            article_info_with_uid(Some("uid-a")),
        );
        curr.articles.insert(
            "posts/new-b/".to_string(),
            article_info_with_uid(Some("uid-b")),
        );

        let renames = detect_renames(&projection_of(&prev), &curr);
        assert_eq!(renames.len(), 2);
        assert_eq!(renames.get("posts/old-a/").unwrap(), "posts/new-a/");
        assert_eq!(renames.get("posts/old-b/").unwrap(), "posts/new-b/");
    }

    #[test]
    fn detect_renames_skips_none_uid() {
        let mut prev = ArticleMap::new();
        prev.articles.insert(
            "posts/no-uid/".to_string(),
            article_info_with_uid(None),
        );

        let mut curr = ArticleMap::new();
        curr.articles.insert(
            "posts/moved-no-uid/".to_string(),
            article_info_with_uid(None),
        );

        let renames = detect_renames(&projection_of(&prev), &curr);
        assert!(renames.is_empty(), "Articles without UIDs should not produce renames");
    }

    #[test]
    fn detect_renames_mixed_uid_and_none() {
        let mut prev = ArticleMap::new();
        prev.articles.insert(
            "posts/has-uid/".to_string(),
            article_info_with_uid(Some("uid-x")),
        );
        prev.articles.insert(
            "posts/no-uid/".to_string(),
            article_info_with_uid(None),
        );

        let mut curr = ArticleMap::new();
        curr.articles.insert(
            "posts/renamed/".to_string(),
            article_info_with_uid(Some("uid-x")),
        );
        curr.articles.insert(
            "posts/also-moved/".to_string(),
            article_info_with_uid(None),
        );

        let renames = detect_renames(&projection_of(&prev), &curr);
        assert_eq!(renames.len(), 1);
        assert_eq!(renames.get("posts/has-uid/").unwrap(), "posts/renamed/");
    }

    // ---------------------------------------------------------------
    // merge_redirects
    // ---------------------------------------------------------------

    #[test]
    fn merge_redirects_chain_resolution() {
        // Existing: A → B. New rename: B → C. Should collapse to A → C.
        let mut existing = BTreeMap::new();
        existing.insert("a/".to_string(), "b/".to_string());

        let mut new_renames = HashMap::new();
        new_renames.insert("b/".to_string(), "c/".to_string());

        let current_urls = HashSet::new();

        let history = merge_redirects(&existing, &new_renames, &current_urls);
        assert_eq!(history.get("a/").unwrap(), "b/", "the history keeps each rename as its own edge");
        let result = resolve_chains(&history);
        assert_eq!(result.get("a/").unwrap(), "c/");
        assert_eq!(result.get("b/").unwrap(), "c/");
    }

    /// Two builds between publishes, with the page renamed in each: the
    /// second build's rename replaces the first's edge from the published
    /// address, and an older entry through that address follows it to the
    /// page's newest address, not the one only the first build served.
    #[test]
    fn an_unpublished_rename_does_not_strand_an_older_entry() {
        let existing = BTreeMap::from([("old/".to_string(), "published/".to_string())]);
        let none = HashSet::new();
        let first = merge_redirects(&existing, &HashMap::from([("published/".to_string(), "draft/".to_string())]), &none);
        let second = merge_redirects(&first, &HashMap::from([("published/".to_string(), "final/".to_string())]), &none);
        let resolved = resolve_chains(&second);
        assert_eq!(resolved.get("old/").map(String::as_str), Some("final/"));
        assert_eq!(resolved.get("published/").map(String::as_str), Some("final/"));
    }

    #[test]
    fn merge_redirects_staleness_removal() {
        // Old redirect A → B, but A now exists as a real page
        let mut existing = BTreeMap::new();
        existing.insert("a/".to_string(), "b/".to_string());

        let new_renames = HashMap::new();

        let mut current_urls = HashSet::new();
        current_urls.insert("a/".to_string());

        let result = merge_redirects(&existing, &new_renames, &current_urls);
        assert!(result.is_empty(), "Redirect should be removed when old path exists in current build");
    }

    #[test]
    fn merge_redirects_self_loop_removal() {
        // A → B → A is a cycle — both entries become self-loops and are removed
        let mut existing = BTreeMap::new();
        existing.insert("a/".to_string(), "b/".to_string());

        let mut new_renames = HashMap::new();
        new_renames.insert("b/".to_string(), "a/".to_string());

        let current_urls = HashSet::new();

        let result = merge_redirects(&existing, &new_renames, &current_urls);
        // Both a/ → b/ → a/ and b/ → a/ → b/ are cycles → self-loops → removed
        assert!(result.is_empty(), "All cyclic redirects should be removed");
    }

    #[test]
    fn merge_redirects_new_overrides_existing() {
        let mut existing = BTreeMap::new();
        existing.insert("a/".to_string(), "b/".to_string());

        let mut new_renames = HashMap::new();
        new_renames.insert("a/".to_string(), "c/".to_string());

        let current_urls = HashSet::new();

        let result = merge_redirects(&existing, &new_renames, &current_urls);
        assert_eq!(result.get("a/").unwrap(), "c/");
    }

    #[test]
    fn merge_redirects_empty_inputs() {
        let existing = BTreeMap::new();
        let new_renames = HashMap::new();
        let current_urls = HashSet::new();

        let result = merge_redirects(&existing, &new_renames, &current_urls);
        assert!(result.is_empty());
    }

    #[test]
    fn merge_redirects_longer_chain() {
        // Simulate three successive renames: A→B, then B→C, then C→D
        // All accumulated in existing.
        let mut existing = BTreeMap::new();
        existing.insert("a/".to_string(), "b/".to_string());
        existing.insert("b/".to_string(), "c/".to_string());

        let mut new_renames = HashMap::new();
        new_renames.insert("c/".to_string(), "d/".to_string());

        let current_urls = HashSet::new();

        let result = resolve_chains(&merge_redirects(&existing, &new_renames, &current_urls));
        // All should point to the final destination
        assert_eq!(result.get("a/").unwrap(), "d/");
        assert_eq!(result.get("b/").unwrap(), "d/");
        assert_eq!(result.get("c/").unwrap(), "d/");
    }

    // ---------------------------------------------------------------
    // generate_redirect_html
    // ---------------------------------------------------------------

    #[test]
    fn generate_redirect_html_contains_meta_refresh() {
        let html = generate_redirect_html("posts/new-article/", Language::En);
        assert!(html.contains(r#"content="0; url=/posts/new-article/""#));
    }

    #[test]
    fn generate_redirect_html_contains_canonical() {
        let html = generate_redirect_html("posts/new-article/", Language::En);
        assert!(html.contains(r#"<link rel="canonical" href="/posts/new-article/">"#));
    }

    #[test]
    fn generate_redirect_html_contains_fallback_anchor() {
        let html = generate_redirect_html("posts/new-article/", Language::En);
        assert!(html.contains(r#"<a href="/posts/new-article/">/posts/new-article/</a>"#));
    }

    #[test]
    fn generate_redirect_html_has_doctype() {
        let html = generate_redirect_html("somewhere/", Language::En);
        assert!(html.starts_with("<!DOCTYPE html>"));
    }

    // A page's head is indented, and a stub's refresh sits unindented on line four:
    // this is what keeps the search index from dropping every page.
    #[test]
    fn is_redirect_stub_tells_stubs_from_pages() {
        assert!(is_redirect_stub(&generate_redirect_html("x/", Language::De)));
        let old_stub = "<!DOCTYPE html>\n<html><head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"refresh\" content=\"0; url=/x/\">\n";
        assert!(is_redirect_stub(old_stub));
        let page = "<!DOCTYPE html>\n<html data-moss-html-version=\"1\" lang=\"en\">\n<head>\n    <meta charset=\"UTF-8\">\n    <meta http-equiv=\"refresh\" content=\"0; url=/x/\">\n";
        assert!(!is_redirect_stub(page));
    }

    #[test]
    fn generate_redirect_html_already_absolute() {
        let html = generate_redirect_html("/posts/new-article/", Language::En);
        // Should not double-prefix
        assert!(html.contains(r#"url=/posts/new-article/"#));
        assert!(!html.contains("url=//"));
    }

    // ---------------------------------------------------------------
    // pretty_url_to_fs_path
    // ---------------------------------------------------------------

    #[test]
    fn pretty_url_trailing_slash() {
        assert_eq!(pretty_url_to_fs_path("foo/bar/"), "foo/bar/index.html");
    }

    #[test]
    fn pretty_url_no_trailing_slash() {
        assert_eq!(pretty_url_to_fs_path("foo/bar"), "foo/bar/index.html");
    }

    #[test]
    fn pretty_url_empty_is_root() {
        assert_eq!(pretty_url_to_fs_path(""), "index.html");
    }

    #[test]
    fn pretty_url_single_segment_trailing_slash() {
        assert_eq!(pretty_url_to_fs_path("about/"), "about/index.html");
    }

    #[test]
    fn pretty_url_single_segment_no_slash() {
        assert_eq!(pretty_url_to_fs_path("about"), "about/index.html");
    }

    // ---------------------------------------------------------------
    // load / save round-trip
    // ---------------------------------------------------------------

    #[test]
    fn load_save_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.path().to_path_buf());

        let mut redirects = BTreeMap::new();
        redirects.insert("old/page/".to_string(), "new/page/".to_string());
        redirects.insert("posts/draft/".to_string(), "posts/published/".to_string());

        save_redirects(&paths, &redirects, None).unwrap();
        let loaded = load_redirects(&paths);

        assert_eq!(loaded, Some(redirects));
    }

    #[test]
    fn load_nonexistent_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.path().join("nonexistent_subdir"));

        // Provably absent — `Some(empty)`, not `None`. The difference decides
        // whether `emit_redirect_table` rewrites the file or leaves it alone.
        assert_eq!(load_redirects(&paths), Some(BTreeMap::new()));
    }

    #[test]
    fn save_creates_parent_dir() {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.path().join("a").join("b").join(".moss"));

        save_redirects(&paths, &BTreeMap::new(), None).unwrap();

        assert!(paths.redirects().exists());
    }

    #[test]
    fn save_redirects_is_idempotent() {
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.path().to_path_buf());
        let mut redirects = BTreeMap::new();
        redirects.insert("/old".to_string(), "/new".to_string());
        redirects.insert("/other".to_string(), "/target".to_string());

        save_redirects(&paths, &redirects, None).unwrap();
        let path = paths.redirects();
        let mtime_before = fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));

        save_redirects(&paths, &redirects, None).unwrap();
        let mtime_after = fs::metadata(&path).unwrap().modified().unwrap();
        assert_eq!(mtime_before, mtime_after,
            "second save of identical map must not touch mtime");
    }

    // ---------------------------------------------------------------
    // emit_redirect_table (build-time, PendingManifest integration)
    // ---------------------------------------------------------------

    #[test]
    fn emit_redirect_table_stub_in_sealed_manifest() {
        use crate::build::context::BuildContext;
        use crate::build::manifest::{HashBucket, PendingManifest};
        use crate::build::served_path::ServedPath;
        use crate::moss_paths::MossPaths;
        use crate::types::content::SiteHashes;

        // PORTABLE TempDir pattern: artifacts go inside the repo target/ tree.
        let test_tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
            .parent()
            .unwrap()
            .join("target")
            .join("test-tmp");
        std::fs::create_dir_all(&test_tmp).unwrap();
        let tmp = tempfile::TempDir::new_in(&test_tmp).unwrap();

        // Set up a .moss directory structure that MossPaths expects.
        let moss_dir = tmp.path().join(".moss");
        let data_dir = moss_dir.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let deploy_dir = moss_dir.join("deploy");
        std::fs::create_dir_all(&deploy_dir).unwrap();
        let output_dir = tmp.path().join("output");
        std::fs::create_dir_all(&output_dir).unwrap();

        // Write a deployed snapshot: uid X was at "old/page/"
        let deployed_map = {
            let mut m = ArticleMap::new();
            m.articles.insert(
                "old/page/".to_string(),
                article_info_with_uid(Some("uid-X")),
            );
            m
        };
        let snapshot_path = deploy_dir.join("deployed-article-map.json");
        std::fs::write(&snapshot_path, serde_json::to_string(&deployed_map).unwrap()).unwrap();

        // Current article-map: uid X now at "new/page/"
        let mut current_map = ArticleMap::new();
        current_map.articles.insert(
            "new/page/".to_string(),
            article_info_with_uid(Some("uid-X")),
        );

        let paths = MossPaths::from_moss_dir(moss_dir);

        let mut pending = PendingManifest::new(SiteHashes::default());

        // Also emit "new/page/index.html" so it counts as a touched entry
        // in the build (the new URL is a real page that will appear in sealed.files()).
        let new_sp = ServedPath::from_source("new/page/index.html").unwrap();
        BuildContext::for_render(&output_dir, &mut pending)
            .emit(&new_sp, b"<html>new</html>", HashBucket::Files)
            .unwrap();
        pending.register_source_mapping("page.md".into(), &new_sp);

        // Call the new function.
        emit_and_stage(&paths, &current_map, &TableInputs::default(), &output_dir, &mut pending).unwrap();

        // Seal and inspect.
        let sealed = pending.seal();
        assert_eq!(
            sealed.page_stubs().get("old/page/index.html").map(String::as_str),
            Some("new/page/index.html"),
            "the stub is recorded as the page's old address"
        );

        // The stub for old/page/ must appear in the sealed manifest.
        let stub_key = "old/page/index.html";
        assert!(
            sealed.files().contains_key(stub_key),
            "sealed manifest must contain redirect stub '{}'; got keys: {:?}",
            stub_key,
            sealed.files().keys().collect::<Vec<_>>()
        );

        // The stub file must exist on disk.
        let stub_file = output_dir.join(stub_key);
        assert!(stub_file.exists(), "stub file must exist at {:?}", stub_file);

        // The recorded hash must match file_entry(compute_binary_hash(...)).
        let expected_html = generate_redirect_html("new/page/", Language::En);
        let expected_hash = file_entry(&compute_binary_hash(expected_html.as_bytes()));
        assert_eq!(
            sealed.files().get(stub_key).unwrap(),
            &expected_hash,
            "stub hash must equal file_entry(compute_binary_hash(redirect_html))"
        );

        // A rebuild in the same process re-registers the unchanged stub without
        // writing it; under a mount its entry is still of the bytes that ship.
        let mut again = PendingManifest::new(SiteHashes::default());
        again.set_site_url("https://example.edu/~alice");
        BuildContext::for_render(&output_dir, &mut again).emit(&new_sp, b"<html>new</html>", HashBucket::Files).unwrap();
        emit_and_stage(&paths, &current_map, &TableInputs::default(), &output_dir, &mut again).unwrap();
        let mount = crate::build::site_meta::mount::Mount::of_site_url("https://example.edu/~alice");
        let shipped = file_entry(&crate::build::ship::shipped_hash(stub_key, &mount, expected_html.as_bytes()));
        assert_eq!(again.seal().files().get(stub_key), Some(&shipped), "the re-registered stub names what ships under the mount");
    }


    /// `current_build_urls` unions `articles` and `pages` (fix for the
    /// namespace-move redirect clobbering a real folder index at the old
    /// address) — this consumer, the persisted-rename path, must get the
    /// same protection for the same reason: a rename's old URL can just as
    /// easily be reclaimed by a real folder index as by a real article, and
    /// `merge_redirects`'s staleness check is oblivious to which `ArticleMap`
    /// bucket the URL came from. Regresses to `.articles.keys()` alone by
    /// reverting the `current_build_urls` call in `emit_redirect_table`.
    #[test]
    fn emit_redirect_table_skips_a_rename_whose_old_url_is_now_a_pages_entry() {
        use crate::build::context::BuildContext;
        use crate::build::manifest::{HashBucket, PendingManifest};
        use crate::build::served_path::ServedPath;
        use crate::moss_paths::MossPaths;
        use crate::types::content::SiteHashes;

        let test_tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
            .parent()
            .unwrap()
            .join("target")
            .join("test-tmp");
        std::fs::create_dir_all(&test_tmp).unwrap();
        let tmp = tempfile::TempDir::new_in(&test_tmp).unwrap();

        let moss_dir = tmp.path().join(".moss");
        let data_dir = moss_dir.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let deploy_dir = moss_dir.join("deploy");
        std::fs::create_dir_all(&deploy_dir).unwrap();
        let output_dir = tmp.path().join("output");
        std::fs::create_dir_all(&output_dir).unwrap();

        // Write a deployed snapshot: uid X was at "old/page/"
        let deployed_map = {
            let mut m = ArticleMap::new();
            m.articles.insert(
                "old/page/".to_string(),
                article_info_with_uid(Some("uid-X")),
            );
            m
        };
        let snapshot_path = deploy_dir.join("deployed-article-map.json");
        std::fs::write(&snapshot_path, serde_json::to_string(&deployed_map).unwrap()).unwrap();

        // Current article-map: uid X moved to "new/page/" (a rename this
        // build would otherwise detect), AND "old/page/" is now a real
        // folder-index page — `pages`, not `articles` — reoccupying the
        // address the rename would have redirected.
        let mut current_map = ArticleMap::new();
        current_map.articles.insert(
            "new/page/".to_string(),
            article_info_with_uid(Some("uid-X")),
        );
        current_map.pages.insert("old/page/".to_string(), "old/page/index.md".to_string());

        let paths = MossPaths::from_moss_dir(moss_dir);
        let mut pending = PendingManifest::new(SiteHashes::default());

        let new_sp = ServedPath::from_source("new/page/index.html").unwrap();
        BuildContext::for_render(&output_dir, &mut pending)
            .emit(&new_sp, b"<html>new</html>", HashBucket::Files)
            .unwrap();
        // The real folder-index page this build actually serves at the old
        // address — what a redirect stub there would silently clobber.
        let old_sp = ServedPath::from_source("old/page/index.html").unwrap();
        BuildContext::for_render(&output_dir, &mut pending)
            .emit(&old_sp, b"<html>real page</html>", HashBucket::Files)
            .unwrap();

        emit_and_stage(&paths, &current_map, &TableInputs::default(), &output_dir, &mut pending).unwrap();

        let sealed = pending.seal();
        let stub_key = "old/page/index.html";
        assert_eq!(
            sealed.files().get(stub_key).map(|h| h.as_str()),
            Some(file_entry(&compute_binary_hash(b"<html>real page</html>")).as_str()),
            "the real page's own bytes must survive — no redirect stub may \
             overwrite them: {:?}",
            sealed.files().get(stub_key)
        );

        let redirects_path = paths.redirects();
        let saved: std::collections::BTreeMap<String, String> = serde_json::from_str(
            &std::fs::read_to_string(&redirects_path).unwrap(),
        )
        .unwrap();
        assert!(
            !saved.contains_key("old/page/"),
            "redirects.json must not persist a redirect over a real pages \
             entry: {:?}",
            saved
        );
    }

    /// The uid-remint bug's shape on the redirect side: the record exists and cannot
    /// be read. Every stub the site has already earned must keep being emitted
    /// — the accumulated `redirects.json` is a separate file and is readable —
    /// while the rename this build would otherwise have detected is NOT
    /// invented, and the caller is handed the fact so it can tell the user.
    #[test]
    fn an_unreadable_record_keeps_old_stubs_and_claims_no_new_rename() {
        use crate::build::manifest::PendingManifest;
        use crate::moss_paths::MossPaths;
        use crate::types::content::SiteHashes;

        let test_tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
            .parent()
            .unwrap()
            .join("target")
            .join("test-tmp");
        std::fs::create_dir_all(&test_tmp).unwrap();
        let tmp = tempfile::TempDir::new_in(&test_tmp).unwrap();
        let moss_dir = tmp.path().join(".moss");
        let data_dir = moss_dir.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let deploy_dir = moss_dir.join("deploy");
        std::fs::create_dir_all(&deploy_dir).unwrap();
        let output_dir = tmp.path().join("output");
        std::fs::create_dir_all(&output_dir).unwrap();

        // A redirect earned by some earlier build, and a record of what is live
        // that parses as neither format.
        let mut earned = BTreeMap::new();
        earned.insert("ancient/page/".to_string(), "current/page/".to_string());
        save_redirects(&crate::moss_paths::MossPaths::from_moss_dir(moss_dir.clone()), &earned, None).unwrap();
        std::fs::write(deploy_dir.join("deployed-article-map.json"), "not json").unwrap();

        // uid-X moved, and this build has no way to know it.
        let mut current_map = ArticleMap::new();
        current_map
            .articles
            .insert("new/page/".to_string(), article_info_with_uid(Some("uid-X")));

        let paths = MossPaths::from_moss_dir(moss_dir);
        let mut pending = PendingManifest::new(SiteHashes::default());
        let health =
            emit_and_stage(&paths, &current_map, &TableInputs::default(), &output_dir, &mut pending).unwrap();

        assert_eq!(health, BaselineHealth::Unusable(Unreadable::Corrupt));
        let sealed = pending.seal();
        // Exactly the one stub the site had already earned, and no other: a
        // negative assertion naming a URL would pass just as well if the
        // baseline logic were absent altogether.
        let emitted: Vec<&String> = sealed.all_files().keys().collect();
        assert_eq!(
            emitted,
            vec!["ancient/page/index.html"],
            "an unreadable record keeps what the site has earned and claims nothing new"
        );
    }

    // ---------------------------------------------------------------
    // emit_redirect_table (the re-emission gate)
    // ---------------------------------------------------------------

    /// Sets up a moss folder with one earned rename (uid-X: `old/page/` ->
    /// whatever `current_map` says), and returns everything a caller needs to
    /// call `emit_redirect_table` more than once against it.
    fn gate_test_fixture() -> (crate::moss_paths::MossPaths, std::path::PathBuf, tempfile::TempDir) {
        let test_tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
            .parent()
            .unwrap()
            .join("target")
            .join("test-tmp");
        std::fs::create_dir_all(&test_tmp).unwrap();
        let tmp = tempfile::TempDir::new_in(&test_tmp).unwrap();

        let moss_dir = tmp.path().join(".moss");
        std::fs::create_dir_all(moss_dir.join("data")).unwrap();
        let deploy_dir = moss_dir.join("deploy");
        std::fs::create_dir_all(&deploy_dir).unwrap();
        let output_dir = tmp.path().join("output");
        std::fs::create_dir_all(&output_dir).unwrap();

        let deployed_map = {
            let mut m = ArticleMap::new();
            m.articles.insert(
                "old/page/".to_string(),
                article_info_with_uid(Some("uid-X")),
            );
            m
        };
        std::fs::write(
            deploy_dir.join("deployed-article-map.json"),
            serde_json::to_string(&deployed_map).unwrap(),
        )
        .unwrap();

        let paths = crate::moss_paths::MossPaths::from_moss_dir(moss_dir);
        (paths, output_dir, tmp)
    }

    // ---------------------------------------------------------------
    // where the history lives: `.moss/redirects.json`, and until there is one
    // `.moss/data/redirects.json`
    // ---------------------------------------------------------------

    fn read_map(path: &Path) -> BTreeMap<String, String> {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn build_once(paths: &crate::moss_paths::MossPaths, output_dir: &Path) -> std::collections::BTreeSet<String> {
        use crate::build::manifest::PendingManifest;
        use crate::types::content::SiteHashes;
        let mut current_map = ArticleMap::new();
        current_map.articles.insert("new/page/".to_string(), article_info_with_uid(Some("uid-X")));
        let mut pending = PendingManifest::new(SiteHashes::default());
        emit_and_stage(paths, &current_map, &TableInputs::default(), output_dir, &mut pending).unwrap();
        pending.seal().files().keys().cloned().collect()
    }

    #[test]
    fn history_in_the_tracked_file_is_served() {
        let (paths, output_dir, _tmp) = gate_test_fixture();
        std::fs::write(paths.root().join("redirects.json"), r#"{"hand/old/": "new/page/"}"#).unwrap();

        let emitted = build_once(&paths, &output_dir);

        assert!(emitted.contains("hand/old/index.html"), "emitted: {emitted:?}");
    }

    #[test]
    fn history_in_the_old_place_answers_until_there_is_a_tracked_file() {
        let (paths, output_dir, _tmp) = gate_test_fixture();
        let old = paths.root().join("data/redirects.json");
        std::fs::write(&old, r#"{"hand/old/": "new/page/"}"#).unwrap();

        let emitted = build_once(&paths, &output_dir);

        assert!(emitted.contains("hand/old/index.html"), "stubs come from the same build: {emitted:?}");
        let moved = read_map(&paths.root().join("redirects.json"));
        assert_eq!(moved.get("hand/old/").map(String::as_str), Some("new/page/"));
        assert!(old.exists());

        std::fs::write(paths.root().join("redirects.json"), "{}").unwrap();
        let emitted = build_once(&paths, &output_dir);
        assert!(!emitted.contains("hand/old/index.html"), "a redirect deleted since does not return: {emitted:?}");
    }

    /// A tracked file that cannot be read (a directory stands in for an
    /// evicted or half-synced one) must not be replaced by a smaller set, and
    /// the old file must survive as the only copy.
    #[test]
    fn an_unreadable_tracked_file_is_never_overwritten_or_the_old_copy_deleted() {
        let (paths, output_dir, _tmp) = gate_test_fixture();
        let old = paths.root().join("data/redirects.json");
        std::fs::write(&old, r#"{"hand/old/": "new/page/"}"#).unwrap();
        let new = paths.root().join("redirects.json");
        std::fs::create_dir_all(&new).unwrap();

        build_once(&paths, &output_dir);

        assert!(new.is_dir(), "the unreadable file is left alone");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), r#"{"hand/old/": "new/page/"}"#);
    }

    /// A second build with the same baseline and the same article map — no
    /// rename detected, `redirects.json` untouched between the two calls —
    /// must not rewrite the stub already on disk: an unconditional write in
    /// `BuildContext::emit` turns this red, since it bumps the mtime.
    #[test]
    fn emit_redirect_table_skips_rewrite_when_nothing_relevant_changed() {
        use crate::build::manifest::PendingManifest;
        use crate::types::content::SiteHashes;

        let (paths, output_dir, _tmp) = gate_test_fixture();
        let mut current_map = ArticleMap::new();
        current_map.articles.insert(
            "new/page/".to_string(),
            article_info_with_uid(Some("uid-X")),
        );

        let mut pending1 = PendingManifest::new(SiteHashes::default());
        emit_and_stage(&paths, &current_map, &TableInputs::default(), &output_dir, &mut pending1).unwrap();
        let stub_path = output_dir.join("old/page/index.html");
        let mtime1 = std::fs::metadata(&stub_path).unwrap().modified().unwrap();
        let sealed1 = pending1.seal();
        assert!(sealed1.files().contains_key("old/page/index.html"));

        std::thread::sleep(std::time::Duration::from_millis(20));

        // Second build in the same process, nothing redirect-relevant changed.
        let mut pending2 = PendingManifest::new(SiteHashes::default());
        emit_and_stage(&paths, &current_map, &TableInputs::default(), &output_dir, &mut pending2).unwrap();
        let mtime2 = std::fs::metadata(&stub_path).unwrap().modified().unwrap();
        assert_eq!(
            mtime1, mtime2,
            "unchanged redirects.json and article map must not rewrite the stub file"
        );

        let sealed2 = pending2.seal();
        assert!(
            sealed2.files().contains_key("old/page/index.html"),
            "the stub must stay registered even when the write is skipped, or \
             seal's mark-and-sweep (and remove_stale_html) would delete it"
        );
    }

    /// A second build whose article map moves the SAME uid to a different
    /// URL is exactly the "article map changed" half of the gate: it must
    /// re-emit, with the new target.
    #[test]
    fn emit_redirect_table_reemits_when_article_map_changes() {
        use crate::build::manifest::PendingManifest;
        use crate::types::content::SiteHashes;

        let (paths, output_dir, _tmp) = gate_test_fixture();
        let stub_path = output_dir.join("old/page/index.html");

        let mut first_map = ArticleMap::new();
        first_map.articles.insert(
            "new/page/".to_string(),
            article_info_with_uid(Some("uid-X")),
        );
        let mut pending1 = PendingManifest::new(SiteHashes::default());
        emit_and_stage(&paths, &first_map, &TableInputs::default(), &output_dir, &mut pending1).unwrap();
        pending1.seal();
        let html1 = std::fs::read_to_string(&stub_path).unwrap();
        assert!(html1.contains("url=/new/page/"));

        // Same uid, moved again — a different article map from the one the
        // last build in this process saw.
        let mut second_map = ArticleMap::new();
        second_map.articles.insert(
            "newer/page/".to_string(),
            article_info_with_uid(Some("uid-X")),
        );
        let mut pending2 = PendingManifest::new(SiteHashes::default());
        emit_and_stage(&paths, &second_map, &TableInputs::default(), &output_dir, &mut pending2).unwrap();
        pending2.seal();
        let html2 = std::fs::read_to_string(&stub_path).unwrap();
        assert!(
            html2.contains("url=/newer/page/"),
            "a changed article map must re-emit the stub with the new target, got: {html2}"
        );
        assert_ne!(html1, html2);
    }
}
