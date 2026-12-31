//! File writer for saving scraped content
//!
//! Maps URLs to file paths *relative to the import target folder*, treating
//! the folder as the scope's root on disk (not a host mirror).
//!
//! On filename collisions, uses macOS-Finder-style suffix renaming
//! (`name.md` → `name 2.md` → `name 3.md`).

use std::path::{Path, PathBuf};
use std::io::Write;
use moss_core::content_graph::normalize_path;
use std::collections::{HashMap, HashSet};

use super::extractor::post_groups::{self, GroupRow, HomePosts, PostGroup};
use super::design::norm_url;
use url::Url;

use super::scope::UrlScope;
use crate::vault::import::items::{ImportedPages, PageState};

/// THE filename policy for everything the importer writes — one authority, so
/// a caller cannot pick the weaker of two.
///
/// Separators, the Windows-reserved punctuation and every control character
/// become spaces; runs of whitespace collapse; leading and trailing dots go,
/// which is what turns a `..` segment into nothing. 120 chars leaves headroom
/// under the common 255-byte limit even for multibyte (CJK) titles, plus the
/// `.md` and ` 2` suffixes.
///
/// `is_control` rather than the three whitespace escapes it subsumes: a URL may
/// carry `%00`, which reaches `Path::join` intact and makes the write fail —
/// and in a crawl that `?` ends the run over one bad link.
pub fn sanitize_filename(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            _ => c,
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_matches('.')
        .chars()
        .take(120)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Apply [`sanitize_filename`] to every segment of a relative path, dropping
/// the segments it empties.
///
/// This is what keeps a URL from escaping the import folder. `Url::parse` does
/// not collapse percent-encoding, so `https://host/%2e%2e%2f%2e%2e%2fetc/evil`
/// arrives here as the single opaque segment it was, and only decodes into
/// `../../etc/evil` at the line above the call. A `..` segment sanitizes to the
/// empty string and is dropped, so the result is always inside the folder.
fn sanitize_relative(relative: &str) -> String {
    relative
        .split('/')
        .map(sanitize_filename)
        .filter(|seg| !seg.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// Convert a URL to a file path *relative to the scope root*.
///
/// The target folder behaves as the import's site root, so paths are computed
/// after stripping the scope's path prefix.
///
/// Examples (scope = `https://example.com/blog/`):
/// - `https://example.com/blog/` → `index.md`
/// - `https://example.com/blog/post-1` → `post-1.md`
/// - `https://example.com/blog/2024/intro` → `2024/intro.md`
/// - `https://example.com/blog/2024/` → `2024/index.md`
///
/// Scope-root special case (scope = `https://example.com/2024/12/22/the-reporters-notebook/`):
/// - The scope-root URL itself → `the-reporters-notebook.md`
///   (last non-empty segment of the scope path becomes the filename, so a
///   leaf-article import lands as a single named file in the target folder,
///   not `index.md`)
pub fn url_to_file_path(url_str: &str, scope: &UrlScope) -> String {
    let url = match Url::parse(url_str) {
        Ok(u) => u,
        Err(_) => return "index.md".to_string(),
    };

    let raw_path = url.path();
    let decoded_path = urlencoding::decode(raw_path).unwrap_or_else(|_| raw_path.into());
    let decoded = decoded_path.as_ref();

    // Strip scope prefix → path relative to the target folder.
    let scope_prefix = urlencoding::decode(scope.path_prefix()).unwrap_or_else(|_| scope.path_prefix().into());
    let scope_trimmed = scope_prefix.trim_end_matches('/');

    let relative: &str = if scope_trimmed.is_empty() {
        decoded.trim_start_matches('/')
    } else if let Some(rest) = decoded.strip_prefix(scope_trimmed) {
        rest.trim_start_matches('/')
    } else {
        // Out-of-scope URL — caller should normally not reach this branch.
        // Fall back to the full path so we don't silently drop the page.
        decoded.trim_start_matches('/')
    };

    // Every segment goes through the one filename policy before it reaches a
    // `join`, so a decoded `..` cannot leave the import folder.
    let ends_in_slash = relative.ends_with('/');
    let safe = sanitize_relative(relative);

    if safe.is_empty() {
        // Scope root, or a path the policy emptied → one file at the folder's
        // top level, named from the scope's slug (or "index" at the host root).
        let slug = scope_trimmed
            .rsplit('/')
            .map(sanitize_filename)
            .find(|s| !s.is_empty())
            .unwrap_or_else(|| "index".to_string());
        return format!("{}.md", slug);
    }

    if ends_in_slash {
        return format!("{}/index.md", safe);
    }

    format!("{}.md", safe)
}

/// If the proposed file already exists, return a renamed version using the
/// macOS-Finder convention: `name.md` → `name 2.md` → `name 3.md`.
///
/// Only the basename changes; the directory portion is preserved.
pub fn rename_for_collision(folder: &Path, relative: &str) -> String {
    available_path(relative, |candidate| folder.join(candidate).exists())
}

fn available_path(relative: &str, occupied: impl Fn(&str) -> bool) -> String {
    if !occupied(relative) {
        return relative.to_string();
    }

    let (dir_part, file_part) = match relative.rsplit_once('/') {
        Some((d, f)) => (d, f),
        None => ("", relative),
    };

    let (stem, ext) = match file_part.rsplit_once('.') {
        Some((s, e)) => (s, e),
        None => (file_part, ""),
    };

    let mut n: u32 = 2;
    loop {
        let new_base = if ext.is_empty() {
            format!("{} {}", stem, n)
        } else {
            format!("{} {}.{}", stem, n, ext)
        };
        let new_rel = if dir_part.is_empty() {
            new_base.clone()
        } else {
            format!("{}/{}", dir_part, new_base)
        };
        if !occupied(&new_rel) {
            return new_rel;
        }
        n += 1;
    }
}


/// Converted content keeps source addresses until every destination is reserved.
pub(crate) struct PendingPage {
    pub source: String,
    content: tempfile::TempPath,
    /// The page's own `origin:`, which says which page of the folder it is.
    origin: Option<String>,
    /// The page with its post cards left out, and the groups they stood in.
    groups: Option<(tempfile::TempPath, Vec<PostGroup>)>,
}

fn spool(content: &str) -> Result<tempfile::TempPath, String> {
    let mut spool = tempfile::NamedTempFile::new().map_err(|e| format!("Cannot spool imported page: {e}"))?;
    spool.write_all(content.as_bytes()).map_err(|e| format!("Cannot spool imported page: {e}"))?;
    Ok(spool.into_temp_path())
}

impl PendingPage {
    pub fn new(source: &str, content: &str) -> Result<Self, String> {
        let origin = field(&moss_core::frontmatter::frontmatter_map(content), "origin");
        Ok(Self { source: source.to_string(), content: spool(content)?, origin, groups: None })
    }

    /// Offer the page with its post cards left out, and the groups they stood in.
    pub(super) fn with_groups(mut self, groups: Option<(String, Vec<PostGroup>)>) -> Result<Self, String> {
        self.groups = groups.map(|(rest, groups)| Ok::<_, String>((spool(&rest)?, groups))).transpose()?;
        Ok(self)
    }

    /// Show the posts of the page's cards moss's way if the folder has every
    /// page the cards linked to, so no card goes without its page being there.
    /// A page the folder already had never takes its cards: its empty body may
    /// be one a feed left, and moss lists the posts there.
    pub(super) fn place_posts(&mut self, paths: &OutputPaths, posts: &HashMap<String, String>, archives: &HashSet<String>, in_menu: Option<&str>, rows: &[GroupRow]) -> Result<HomePosts, String> {
        let held = paths.get(&self.source).is_some_and(|path| paths.kept(path));
        let Some((rest, groups)) = self.groups.take() else { return Ok(HomePosts::AsItWas) };
        let mut links = groups.iter().flat_map(|group| &group.cards).flat_map(|card| &card.links);
        if !held && !links.all(|link| paths.get(link).is_some()) { return Ok(HomePosts::AsItWas); }
        // allow:raw_read a temporary spool written by this import, never a cloud-backed input
        let note = std::fs::read_to_string(&rest).map_err(|e| format!("Cannot read spooled page: {e}"))?;
        if held {
            self.content = spool(&post_groups::without_marks(&note))?;
            return Ok(HomePosts::AsItWas);
        }
        let Some((note, outcome)) = post_groups::put_back(&note, &groups, posts, archives, in_menu, rows) else { return Ok(HomePosts::AsItWas) };
        self.content = spool(&note)?;
        Ok(outcome)
    }

    /// The page's `origin:` address, else where it was fetched.
    pub fn address(&self) -> &str {
        self.origin.as_deref().unwrap_or(&self.source)
    }

    /// The address that names this page: its `origin:`, else where it was fetched.
    pub fn identity(&self) -> Option<String> {
        origin_key(self.origin.as_deref().unwrap_or(&self.source))
    }
}

fn field(fields: &HashMap<String, serde_yaml::Value>, key: &str) -> Option<String> {
    fields.get(key).and_then(moss_core::frontmatter::value_as_string)
}

/// An imported page's address as one key: the scheme, a leading `www.`, the
/// fragment and a trailing slash do not make two pages. A `file:` address
/// (an imported table's) keys by its path.
pub(crate) fn origin_key(address: &str) -> Option<String> {
    let url = Url::parse(address.trim()).ok()?;
    let host = match url.host_str() {
        Some(host) => super::scope::bare_host(host),
        None if url.scheme() == "file" => "file:".to_string(),
        None => return None,
    };
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    Some(format!("{host}{port}{}{query}", url.path().trim_end_matches('/')))
}

/// What an import may add to a page the folder already had.
enum Adds {
    /// Nothing shows an import wrote it, so it may be the person's own.
    Nothing,
    /// The fields it lacks, less the placement ones its author may have removed.
    Absent,
    /// Every field it lacks: this import wrote it.
    All,
}

/// The crawl's final addresses, including collisions with existing author files.
pub(crate) struct OutputPaths {
    pub pages: HashMap<String, String>,
    /// Pages the folder already had, and what this import may add to each.
    kept: HashMap<String, Adds>,
    /// Where the scope root's page lands: the home page of this import.
    home: Option<String>,
    scope: UrlScope,
}

impl OutputPaths {
    #[cfg(test)]
    pub fn reserve(folder: &Path, scope: &UrlScope, pages: &[PendingPage]) -> Result<Self, String> {
        Self::reserve_with(folder, scope, pages, &ImportedPages::scan(folder), &OwnPaths::new())
    }

    /// One origin, one page: a page the folder already has keeps its file.
    /// `own` names this run's untouched first writes, which are placed again
    /// rather than counted as taken.
    pub fn reserve_with(folder: &Path, scope: &UrlScope, pages: &[PendingPage], held: &ImportedPages, own: &OwnPaths) -> Result<Self, String> {
        let desired = desired_paths(scope, pages);
        let mut occupied = Occupied::default();
        for path in &desired {
            occupied.inspect(folder, path, own)?;
        }
        let mut reserved = HashMap::new();
        let mut kept = HashMap::new();
        let mut home = None;
        for (page, desired) in pages.iter().zip(&desired) {
            let is_home = scope.path_on_site(&page.source).as_deref() == Some("/");
            let existing = page.identity().and_then(|key| held.get(&key));
            let relative = match existing {
                Some(held) => {
                    kept.insert(held.path.clone(), match held.state {
                        _ if !held.marked => Adds::Nothing,
                        PageState::Written => Adds::All,
                        _ => Adds::Absent,
                    });
                    held.path.clone()
                }
                None => match page.identity().and_then(|key| held.stub_path(&key)) {
                    Some(stub) => stub.to_string(),
                    None => occupied.new_page_path(folder, scope, is_home, desired, own),
                },
            };
            if is_home {
                home = Some(relative.clone());
            }
            occupied.paths.insert(normalize_path(&relative));
            if let Some(key) = source_key(&page.source) {
                reserved.insert(key, relative);
            }
        }
        // A slashless link may name a page fetched with a trailing slash.
        // Exact addresses win when a source serves both as distinct pages.
        for page in pages {
            if let (Some(exact), Some(alias)) = (source_key(&page.source), norm_url(&page.source)) {
                if let Some(path) = reserved.get(&exact).cloned() {
                    reserved.entry(alias).or_insert(path);
                }
            }
        }
        Ok(Self { pages: reserved, kept, home, scope: scope.clone() })
    }

    pub fn get(&self, source: &str) -> Option<&String> {
        self.pages.get(&source_key(source)?)
    }

    /// Only pages created by this run can receive the site's navigation and design.
    pub fn fresh(&self, pages: &[PendingPage]) -> HashMap<String, String> {
        pages.iter()
            .filter_map(|page| Some((norm_url(&page.source)?, self.get(&page.source)?.clone())))
            .filter(|(_, path)| !self.kept(path))
            .collect()
    }

    /// The home page's file, when the crawl reached the scope root.
    pub fn home(&self) -> Option<&str> {
        self.home.as_deref()
    }

    /// Whether `path` is a page the folder had before these pages were placed.
    pub fn kept(&self, path: &str) -> bool {
        self.kept.contains_key(path)
    }

    /// The pages written, and each kept one that went without something the
    /// source has for it, with what that is.
    pub fn write(
        &self,
        folder: &Path,
        pages: &[PendingPage],
        redirects: &HashMap<String, String>,
        recursive: bool,
    ) -> Result<(Vec<String>, Vec<(String, &'static str)>), String> {
        let (mut written, mut left_out) = (Vec::new(), Vec::new());
        let mut members = false;
        let no_pages = HashMap::new();
        for page in pages {
            let relative = self.get(&page.source)
                .ok_or_else(|| format!("No output path reserved for {}", page.source))?;
            // allow:raw_read a temporary spool written by this import, never a cloud-backed input
            let source = std::fs::read_to_string(&page.content).map_err(|e| format!("Cannot read imported page spool: {e}"))?;
            let content = render_note(&source, &page.source, relative,
                if recursive { &self.pages } else { &no_pages }, redirects, recursive.then_some(&self.scope));
            if let Some(adds) = self.kept.get(relative) {
                if matches!(adds, Adds::Nothing) {
                    let own = crate::editor::filesystem::read_frontmatter_only(&folder.join(relative));
                    if own.is_ok_and(|own| !own.contains_key("description")) && moss_core::frontmatter::frontmatter_map(&content).contains_key("description") {
                        left_out.push((relative.clone(), "description"));
                    }
                    continue;
                }
                let (merged, whole) = add_absent_fields(folder, relative, &content, matches!(adds, Adds::All));
                members |= merged.is_some_and(|merged| restricts(&merged));
                if !whole { left_out.push((relative.clone(), "members' text")); }
                continue;
            }
            crate::vault::import::page::write_note(folder, relative, &content)?;
            members |= restricts(&content);
            written.push(relative.clone());
        }
        if members { crate::vault::config::require_moss(folder, crate::vault::config::MEMBERS_MOSS)?; }
        Ok((written, left_out))
    }
}

/// Each page's path before collisions: `x/index.md` becomes `x.md` when no
/// other page sits under `x/`.
fn desired_paths(scope: &UrlScope, pages: &[PendingPage]) -> Vec<String> {
    let proposed: Vec<String> = pages.iter().map(|p| url_to_file_path(&p.source, scope)).collect();
    proposed.iter().map(|path| desired_path(path, &proposed)).collect()
}

fn desired_path(proposed: &str, all: &[String]) -> String {
    let Some(folder) = proposed.strip_suffix("/index.md") else { return proposed.to_string() };
    let under = format!("{folder}/");
    if all.iter().any(|other| other != proposed && other.starts_with(&under)) {
        proposed.to_string()
    } else {
        format!("{folder}.md")
    }
}

/// Untouched first writes, by resolver key. A disk can list the same name
/// in another Unicode form, but two distinct entries can also share a key.
type OwnPaths = HashMap<String, String>;

fn owns_entry(folder: &Path, written: &Path, listed: &Path) -> bool {
    if written == listed { return true; }
    let listed = folder.join(listed);
    !listed.is_symlink() && listed.canonicalize().is_ok_and(|actual| {
        folder.join(written).canonicalize().is_ok_and(|original| original == actual)
    })
}

/// Scan only destination parents, once per pass.
#[derive(Default)]
struct Occupied {
    parents: HashSet<PathBuf>,
    paths: HashSet<String>,
}

impl Occupied {
    fn inspect(&mut self, folder: &Path, desired: &str, own: &OwnPaths) -> Result<(), String> {
        let Some(parent) = Path::new(desired).parent() else { return Ok(()) };
        if !self.parents.insert(parent.to_owned()) { return Ok(()) }
        let dir = folder.join(parent);
        let error = |e| format!("Cannot inspect import destination {}: {e}", dir.display());
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(error(e)),
        };
        for entry in entries {
            let path = parent.join(entry.map_err(error)?.file_name());
            let key = normalize_path(&path.to_string_lossy());
            if !own.get(&key).is_some_and(|written| owns_entry(folder, Path::new(written), &path)) {
                self.paths.insert(key);
            }
        }
        Ok(())
    }

    fn new_page_path(&self, folder: &Path, scope: &UrlScope, is_home: bool, desired: &str, own: &OwnPaths) -> String {
        let taken = |candidate: &str| {
            let key = normalize_path(candidate);
            self.paths.contains(&key) || (own.get(&key).map(String::as_str) != Some(candidate) && folder.join(candidate).exists())
        };
        // Another page holds the root index: name this home after its host.
        if is_home && desired == "index.md" && taken(desired) {
            let host = moss_core::slug::generate_slug(&scope.bare_host().replace('.', " "));
            return available_path(&format!("{host}.md"), taken);
        }
        available_path(desired, taken)
    }
}

/// Pages written as they import, so the open site fills while the crawl
/// runs; the end pass settles each. Only the person writes a source page
/// during an import, so a file that changed since is theirs: it is held like
/// any page the folder had. An untouched one is placed again.
#[derive(Default)]
pub(crate) struct FirstWrites {
    occupied: Occupied,
    /// By path: the page's source address, its identity and the hash of what
    /// was written.
    files: HashMap<String, (String, String, u64)>,
}

fn content_hash(content: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut hasher);
    hasher.finish()
}

impl FirstWrites {
    /// Write `page`, unless the folder already holds it; `others` are the
    /// pages before it. A page written again lands on its own path, unless
    /// the person changed it since. Its links name pages by their path on the
    /// site, which still holds when a page moves at the end or the import stops.
    pub fn write(&mut self, folder: &Path, scope: &UrlScope, page: &PendingPage, others: &[PendingPage], held: &ImportedPages) -> Result<(), String> {
        let Some(key) = page.identity() else { return Ok(()) };
        if held.get(&key).is_some() || held.stub_path(&key).is_some() {
            return Ok(());
        }
        let earlier = self.files.iter().find(|(_, (source, _, _))| *source == page.source);
        let relative = match earlier {
            Some((path, (_, _, hash))) => {
                // allow:raw_read a page this import wrote moments ago
                let now = std::fs::read_to_string(folder.join(path)).ok();
                if now.is_some_and(|now| content_hash(&now) != *hash) { return Ok(()) }
                path.clone()
            }
            None => {
                let is_home = scope.path_on_site(&page.source).as_deref() == Some("/");
                let all: Vec<String> = others.iter().chain([page]).map(|p| url_to_file_path(&p.source, scope)).collect();
                let desired = desired_path(&url_to_file_path(&page.source, scope), &all);
                let own = OwnPaths::new();
                self.occupied.inspect(folder, &desired, &own)?;
                self.occupied.new_page_path(folder, scope, is_home, &desired, &own)
            }
        };
        // allow:raw_read a temporary spool written by this import, never a cloud-backed input
        let source = std::fs::read_to_string(&page.content).map_err(|e| format!("Cannot read imported page spool: {e}"))?;
        let content = render_note(&source, &page.source, &relative, &HashMap::new(), &HashMap::new(), Some(scope));
        crate::vault::import::page::write_note(folder, &relative, &content)?;
        self.occupied.paths.insert(normalize_path(&relative));
        self.files.insert(relative, (page.source.clone(), key, content_hash(&content)));
        Ok(())
    }

    /// Hold each page the person changed; return the untouched ones, to be
    /// placed again, and the held ones' paths, for the report.
    pub fn settle(&self, folder: &Path, held: &mut ImportedPages) -> (OwnPaths, Vec<String>) {
        let mut own = OwnPaths::new();
        let mut edited = Vec::new();
        for (path, (_, key, hash)) in &self.files {
            // allow:raw_read a page this import wrote moments ago
            match std::fs::read_to_string(folder.join(path)) {
                Ok(now) if content_hash(&now) != *hash => {
                    held.hold(key.clone(), path.clone());
                    edited.push(path.clone());
                }
                _ => { own.insert(normalize_path(path), path.clone()); }
            }
        }
        edited.sort();
        (own, edited)
    }

    /// Move each untouched page to its final path, renaming so an editor
    /// showing it follows, and remove one no page lands on.
    pub fn place(&self, folder: &Path, paths: &OutputPaths, own: &OwnPaths) {
        let finals: HashSet<String> = paths.pages.values().map(|p| normalize_path(p)).collect();
        for (path, (source, _, _)) in &self.files {
            if own.get(&normalize_path(path)) != Some(path) { continue; }
            let from = folder.join(path);
            if let Some(to) = paths.get(source).filter(|to| *to != path).map(|to| folder.join(to)) {
                if !to.exists() {
                    let moved = to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::rename(&from, &to));
                    if let Err(e) = moved { log::warn!("import: could not move {path}: {e}"); }
                    continue;
                }
            }
            if !finals.contains(&normalize_path(path)) {
                // allow:raw_write a page this import wrote moments ago and no page now lands on
                if let Err(e) = std::fs::remove_file(&from) { log::warn!("import: could not remove {path}: {e}"); }
            }
        }
    }
}

/// Fields that decide whether, to whom or where a page shows. A page this
/// import did not write takes them only with a body (see below).
const PLACEMENT: &[&str] = &["draft", "members", "nav", "order", "weight"];

/// Give a page the folder already had the fields of `incoming` it lacks, and
/// return the page as written, and whether it holds all of `incoming`'s
/// members' text. Every field it has stays, and so does its body, unless it
/// has none, or only the public opening of a restricted page (all a crawl
/// could read): then it takes `incoming`'s body, under the opening it has only
/// the members' part where a mark divides it, and `incoming`'s `draft` and
/// readers (`members` or `access`) replace the page's own, so a body never
/// lands without its visibility. A page an earlier import or the author wrote
/// never takes a placement field otherwise, so one the author removed stays
/// removed.
fn add_absent_fields(folder: &Path, relative: &str, incoming: &str, this_run: bool) -> (Option<String>, bool) {
    use moss_core::frontmatter::{members::MARKER, FieldEdit};
    let split = |text: &str| moss_core::frontmatter::frontmatter_span(text).and_then(|s| Some((text.get(..s.body)?.to_string(), text.get(s.body..)?.to_string())));
    let mapping: serde_yaml::Mapping = moss_core::frontmatter::frontmatter_map(incoming)
        .into_iter().map(|(k, v)| (serde_yaml::Value::String(k), v)).collect();
    let mut whole = true;
    let result = crate::build::cloud_readiness::rewrite_input(&folder.join(relative), |bytes| {
        let existing = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        let body = split(incoming).map(|(_, body)| body).filter(|b| !b.trim().is_empty());
        let own = split(existing).map(|(_, own)| own.trim().to_string());
        let body = body.zip(own).and_then(|(body, own)| {
            if own.is_empty() { return Some(body); }
            let members = body.split_once(MARKER).map_or(body.as_str(), |(_, members)| members).trim();
            if members.is_empty() || own.contains(members) { return None; }
            let opening = own.ends_with(MARKER);
            whole = opening || !restricts(incoming);
            opening.then(|| format!("{own}\n\n{members}\n"))
        });
        let mapping: serde_yaml::Mapping = mapping.iter().filter(|(key, _)| {
            let key = key.as_str().unwrap_or("");
            this_run || !PLACEMENT.contains(&key) || (body.is_some() && matches!(key, "draft" | "members"))
        }).map(|(k, v)| (k.clone(), v.clone())).collect();
        let (fields, _) = moss_core::frontmatter_typed::project_typed(&mapping);
        // One of the two names the readers; both at once would let nobody read.
        let gated = ["members", "access"].iter().any(|key| mapping.contains_key(*key));
        let visibility: Vec<FieldEdit> = ["draft", "members", "access"].into_iter()
            .filter(|_| body.is_some())
            .filter_map(|key| match mapping.get(key) {
                Some(value) => Some(FieldEdit::Set { key: key.into(), value: value.clone() }),
                None => (gated && key != "draft").then(|| FieldEdit::Remove { key: key.into() }),
            })
            .collect();
        let existing = &moss_core::frontmatter::edit_fields(existing, &visibility)?;
        let merged = crate::vault::import::page::with_fields_absent(existing, &fields);
        Ok(match (body, split(merged.as_deref().unwrap_or(existing))) {
            (Some(body), Some((head, _))) => Some(format!("{}\n\n{}", head.trim_end(), body.trim_start())),
            _ => merged.or_else(|| (existing.as_bytes() != bytes).then(|| existing.clone())),
        })
    });
    (result.unwrap_or_else(|e| {
        log::warn!("import: kept {relative} as it was; could not add the fields it lacks: {e}");
        None
    }), whole)
}

/// Whether an older moss would publish more of this page than this one does.
fn restricts(content: &str) -> bool {
    use moss_core::frontmatter::{source_policy::declared_cascade, members::public_source};
    matches!(public_source(content), std::borrow::Cow::Owned(_)) || declared_cascade(content).is_some()
}

fn render_note(
    content: &str,
    source: &str,
    relative: &str,
    pages: &HashMap<String, String>,
    redirects: &HashMap<String, String>,
    site: Option<&UrlScope>,
) -> String {
    let split = moss_core::frontmatter::frontmatter_span(content).map_or(0, |s| s.body);
    let (head, body) = content.split_at(split);
    let media_prefix = format!("./{}/", super::run::ASSETS_SUBDIR);
    let local_prefix = relative_path(relative, &format!("{}/", super::run::ASSETS_SUBDIR));
    let mut out = String::new();
    for line in head.split_inclusive('\n') {
        if line.starts_with("cover:") {
            out.push_str(&line.replace(&media_prefix, &local_prefix));
        } else {
            out.push_str(line);
        }
    }
    let body = map_link_targets(body, |target| {
        target.strip_prefix(&media_prefix).map(|file| format!("{local_prefix}{file}"))
    });
    out.push_str(&rewrite_links(&body, source, relative, pages, redirects, site));
    out
}

fn source_key(source: &str) -> Option<String> {
    let mut url = Url::parse(source).ok()?;
    url.set_fragment(None);
    Some(url.to_string())
}

/// Resolve only addresses that actually landed, preserving unknown destinations.
pub(super) fn rewrite_links(
    markdown: &str,
    source: &str,
    from: &str,
    pages: &HashMap<String, String>,
    redirects: &HashMap<String, String>,
    site: Option<&UrlScope>,
) -> String {
    let Ok(base) = Url::parse(source) else { return markdown.to_string() };
    map_link_targets(markdown, |target| {
        if target.starts_with('#') || super::crawler::is_non_page_file_url(target) {
            return None;
        }
        let address = base.join(target).ok()?;
        let key = source_key(address.as_str())?;
        let alias = norm_url(address.as_str())?;
        let fragment = address.fragment().map(|f| format!("#{f}")).unwrap_or_default();
        if let Some(path) = pages.get(&key).or_else(|| pages.get(&alias)) {
            let path = relative_path(from, path).replace('%', "%25").replace(' ', "%20")
                .replace('#', "%23").replace('(', "%28").replace(')', "%29");
            return Some(format!("{path}{fragment}"));
        }
        if let Some(destination) = redirects.get(&key).or_else(|| redirects.get(&alias)) {
            let mut destination = destination.replace(' ', "%20");
            if !fragment.is_empty() && !destination.contains('#') {
                destination.push_str(&fragment);
            }
            return Some(destination);
        }
        // A page of this site the import did not write keeps the address a
        // browser resolved, as a path on this site, so the build names it.
        // A target already naming a file in the folder is left as it is.
        if is_folder_file(target) {
            return None;
        }
        let site = site.filter(|site| super::scope::is_within_scope(site, address.as_str()))?;
        Some(format!("{}{fragment}", site.path_on_site(address.as_str())?))
    })
}

/// Whether `target` is a path to a note or a downloaded file in the folder,
/// as the writer puts it, rather than an address of the source.
fn is_folder_file(target: &str) -> bool {
    let mut rest = target.split(['#', '?']).next().unwrap_or("");
    while let Some(up) = rest.strip_prefix("./").or_else(|| rest.strip_prefix("../")) {
        rest = up;
    }
    rest.ends_with(".md") || rest.starts_with(&format!("{}/", super::run::ASSETS_SUBDIR))
}

/// Rewrite the target of every markdown link or image (`](target)`) and wiki
/// embed (`![[target]]`) in `text` that `rewrite` answers for, leaving fenced
/// and inline code, and everything else, as written.
pub(super) fn map_link_targets(text: &str, mut rewrite: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<char> = None;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let marker = trimmed.chars().next().filter(|c| (*c == '`' || *c == '~') && trimmed.starts_with(&c.to_string().repeat(3)));
        match (fence, marker) {
            (None, Some(c)) => fence = Some(c),
            (Some(open), Some(c)) if open == c => fence = None,
            _ => {}
        }
        if fence.is_some() || marker.is_some() {
            out.push_str(line);
            continue;
        }
        let b = line.as_bytes();
        let (mut i, mut last) = (0, 0);
        while i < b.len() {
            if b[i] == b'`' {
                let n = b[i..].iter().take_while(|&&c| c == b'`').count();
                let ticks = "`".repeat(n);
                i += n;
                if let Some(end) = line[i..].find(&ticks) {
                    i += end + n;
                }
                continue;
            }
            let (open, close) = if b[i..].starts_with(b"](") {
                (2, ")")
            } else if b[i..].starts_with(b"![[") {
                (3, "]]")
            } else {
                i += 1;
                continue;
            };
            let Some(len) = line[i + open..].find(close) else {
                i += 1;
                continue;
            };
            let inner = &line[i + open..i + open + len];
            let target = inner.split(|c: char| c.is_whitespace() || c == '|').next().unwrap_or("");
            // An embedded `/` is the whole folder's list, not a link to its home page.
            let folder_list = open == 3 && target == "/";
            if let Some(new) = (!folder_list).then(|| rewrite(target)).flatten() {
                out.push_str(&line[last..i + open]);
                out.push_str(&new);
                out.push_str(&inner[target.len()..]);
                last = i + open + len;
            }
            i += open + len;
        }
        out.push_str(&line[last..]);
    }
    out
}

/// `target` as a path from the folder holding `from`: `./other.md` beside it,
/// `../about.md` from one folder down.
pub(super) fn relative_path(from: &str, target: &str) -> String {
    let from_dirs: Vec<&str> = from.split('/').collect();
    let from_dirs = &from_dirs[..from_dirs.len() - 1];
    let to: Vec<&str> = target.split('/').collect();
    let common = from_dirs.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let ups = from_dirs.len() - common;
    let rest = to[common..].join("/");
    if ups == 0 {
        format!("./{rest}")
    } else {
        format!("{}{rest}", "../".repeat(ups))
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn scope(url: &str) -> UrlScope {
        UrlScope::new(url).unwrap()
    }

    #[test]
    fn reservations_resolve_only_written_pages_and_preserve_link_titles() {
        let folder = tempfile::tempdir().unwrap();
        let scope = scope("https://example.test/blog/");
        let pages = vec![
            PendingPage::new("https://example.test/blog/", "Home").unwrap(),
            PendingPage::new("https://example.test/blog/post/", "Post").unwrap(),
        ];
        let paths = OutputPaths::reserve(folder.path(), &scope, &pages).unwrap();
        let md = "[home](/blog/#top) [post](https://example.test/blog/post/#part \"Title\") [missing](https://example.test/blog/missing/) [external](https://other.test/post/) ![](./assets/imported/a.png) [pdf](/blog/paper.pdf)";
        assert_eq!(rewrite_links(md, &pages[0].source, "blog.md", &paths.pages, &HashMap::new(), None),
            "[home](./blog.md#top) [post](./post.md#part \"Title\") [missing](https://example.test/blog/missing/) [external](https://other.test/post/) ![](./assets/imported/a.png) [pdf](/blog/paper.pdf)");
    }

    #[test]
    fn reservations_read_only_final_parents_and_keep_normalized_collisions() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("posts")).unwrap();
        std::fs::write(folder.path().join("posts/CAFÉ.md"), "Existing page").unwrap();
        let pages = vec![
            PendingPage::new("https://example.test/posts/caf%C3%A9/", "First").unwrap(),
            PendingPage::new("https://example.test/posts/cafe%CC%81/", "Second").unwrap(),
            PendingPage::new("https://example.test/new/deep/post/", "Third").unwrap(),
        ];
        let paths = OutputPaths::reserve(folder.path(), &scope("https://example.test/"), &pages).unwrap();
        assert_eq!(normalize_path(paths.get(&pages[0].source).unwrap()), "posts/café 2.md");
        assert_eq!(normalize_path(paths.get(&pages[1].source).unwrap()), "posts/café 3.md");
        assert_eq!(paths.get(&pages[2].source).unwrap(), "new/deep/post.md");
        paths.write(folder.path(), &pages, &HashMap::new(), true).unwrap();
        assert_eq!(std::fs::read_to_string(folder.path().join("posts/CAFÉ.md")).unwrap(), "Existing page");
        assert_eq!(std::fs::read_to_string(folder.path().join("new/deep/post.md")).unwrap(), "Third");
    }

    #[test]
    fn first_writes_respect_a_resolver_collision_before_the_crawl_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        std::fs::write(folder.join("CAFÉ.md"), "Author").unwrap();
        let page = PendingPage::new("https://example.test/cafe%CC%81", "Imported").unwrap();
        let mut first = FirstWrites::default();
        first.write(folder, &scope("https://example.test/"), &page, &[], &ImportedPages::scan(folder)).unwrap();
        assert!(folder.join("cafe\u{301} 2.md").is_file());
        assert_eq!(std::fs::read_to_string(folder.join("CAFÉ.md")).unwrap(), "Author");
    }

    #[test]
    fn an_accented_first_write_keeps_its_name_when_the_disk_decomposes_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let scope = scope("https://example.test/");
        let mut held = ImportedPages::scan(folder);
        let page = PendingPage::new("https://example.test/caf%C3%A9", "Imported").unwrap();
        let mut first = FirstWrites::default();
        first.write(folder, &scope, &page, &[], &held).unwrap();
        let (own, _) = first.settle(folder, &mut held);
        let paths = OutputPaths::reserve_with(folder, &scope, std::slice::from_ref(&page), &held, &own).unwrap();
        first.place(folder, &paths, &own);
        assert_eq!(paths.get(&page.source).unwrap(), "café.md");
        assert!(folder.join("café.md").is_file());
    }

    #[test]
    fn an_author_page_added_during_the_crawl_is_not_a_first_write() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let scope = scope("https://example.test/");
        let mut held = ImportedPages::scan(folder);
        let page = PendingPage::new("https://example.test/post", "Imported").unwrap();
        let mut first = FirstWrites::default();
        first.write(folder, &scope, &page, &[], &held).unwrap();
        // A leading space makes a distinct entry even on case-insensitive disks.
        std::fs::write(folder.join(" POST.md"), "Author").unwrap();
        let (own, _) = first.settle(folder, &mut held);
        let paths = OutputPaths::reserve_with(folder, &scope, std::slice::from_ref(&page), &held, &own).unwrap();
        assert_eq!(paths.get(&page.source).unwrap(), "post 2.md");
        first.place(folder, &paths, &own);
        assert_eq!(std::fs::read_to_string(folder.join(" POST.md")).unwrap(), "Author");
        assert!(!folder.join("post.md").exists());
    }

    #[test]
    fn reservations_report_errors_from_relevant_parents() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("posts"), "Not a directory").unwrap();
        let pages = vec![PendingPage::new("https://example.test/posts/article/", "Body").unwrap()];
        let error = OutputPaths::reserve(folder.path(), &scope("https://example.test/"), &pages).err().unwrap();
        assert!(error.contains("Cannot inspect import destination"), "{error}");
        assert!(error.contains("posts"), "{error}");
    }

    fn imported(origin: &str, rest: &str) -> String {
        format!("---\ntitle: \"Post\"\n{rest}origin: \"{origin}\"\n---\n\nBody\n")
    }

    #[test]
    fn an_address_is_one_key_whatever_its_scheme_www_slash_or_fragment() {
        let key = origin_key("https://example.test/a/").unwrap();
        for same in ["http://www.example.test/a", "https://EXAMPLE.test/a/#top", "https://example.test:443/a"] {
            assert_eq!(origin_key(same).unwrap(), key, "{same}");
        }
        for other in ["https://example.test/a/b", "https://example.test/a?p=2", "https://other.test/a/"] {
            assert_ne!(origin_key(other).unwrap(), key, "{other}");
        }
    }

    /// One origin, one page: a re-import gains the descriptive fields the page
    /// lacks, never a second copy beside it, the author's text, or a field
    /// that decides whether it shows (the author may have removed `draft:`).
    #[test]
    fn a_page_the_folder_already_has_keeps_its_file_and_body_and_gains_absent_fields() {
        let folder = tempfile::tempdir().unwrap();
        let edited = "---\ntitle: \"My own title\"\norigin: \"https://example.test/post/\"\n---\n\nThe author's edited body.\n";
        std::fs::write(folder.path().join("post.md"), edited).unwrap();
        let incoming = imported("https://www.example.test/post", "date: \"2024-05-01\"\ndraft: true\nnav: true\nweight: 2\n");
        let pages = vec![PendingPage::new("https://www.example.test/post", &incoming).unwrap()];
        let paths = OutputPaths::reserve(folder.path(), &scope("https://example.test/"), &pages).unwrap();
        let (written, _) = paths.write(folder.path(), &pages, &HashMap::new(), true).unwrap();
        assert!(written.is_empty(), "{written:?}");
        assert!(!folder.path().join("post 2.md").exists());
        let after = std::fs::read_to_string(folder.path().join("post.md")).unwrap();
        assert_eq!(after, edited.replace("---\n\nThe", "date: \"2024-05-01\"\n---\n\nThe"));
    }

    /// A page written empty takes the text an export brings, and the
    /// `members:` that keeps it private in the same write, and the folder's
    /// moss floor rises, so an older moss never publishes that text whole.
    #[test]
    fn an_empty_page_the_folder_has_takes_the_imported_body_with_its_visibility() {
        crate::system::seed_app_version("0.15.23");
        let folder = tempfile::tempdir().unwrap();
        let empty = "---\ntitle: \"Post\"\norigin: \"https://example.test/post/\"\n---\n\n";
        std::fs::write(folder.path().join("post.md"), empty).unwrap();
        let incoming = imported("https://example.test/post/", "members: \"subscribers\"\nnav: true\n");
        let pages = vec![PendingPage::new("https://example.test/post/", &incoming).unwrap()];
        let paths = OutputPaths::reserve(folder.path(), &scope("https://example.test/"), &pages).unwrap();
        paths.write(folder.path(), &pages, &HashMap::new(), true).unwrap();
        assert_eq!(
            std::fs::read_to_string(folder.path().join("post.md")).unwrap(),
            empty.replace("---\n\n", "members: subscribers\n---\n\nBody\n"),
        );
        let config = std::fs::read_to_string(folder.path().join(".moss/config.toml")).unwrap();
        assert!(config.contains("min_moss_version"), "{config}");
    }

    /// A page the build serves at another address than its old one (a path
    /// segment's underscore, a slug cut to the build's length) forwards from
    /// the old address; a page served where it was gets no redirect.
    #[test]
    fn a_page_served_at_a_changed_address_forwards_from_the_old_one() {
        let folder = tempfile::tempdir().unwrap();
        let site = Url::parse("https://portfolio.test/").unwrap();
        let long = "an-invented-title-long-enough-that-the-build-cuts-it-to-its-own-length-before-it-serves-the-page-at-a-shorter-address-than-it-had";
        let sources = [
            "https://portfolio.test/author/writer_7wsj3x".to_string(),
            format!("https://portfolio.test/{long}"),
            "https://portfolio.test/plain-page".to_string(),
        ];
        let pages: Vec<_> = sources.iter().map(|s| PendingPage::new(s, &imported(s, "")).unwrap()).collect();
        let paths = OutputPaths::reserve(folder.path(), &scope("https://portfolio.test/"), &pages).unwrap();
        crate::vault::import::items::add_changed_address_redirects(folder.path(), Some(&site), &paths, &pages).unwrap();
        let config: toml::Table = std::fs::read_to_string(folder.path().join(".moss/config.toml")).unwrap().parse().unwrap();
        let redirects = config["redirects"].as_table().unwrap();
        assert_eq!(redirects.get("/author/writer_7wsj3x").and_then(|v| v.as_str()), Some("/author/writer-7wsj3x/"), "{redirects:?}");
        let cut = redirects.get(&format!("/{long}")).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("{redirects:?}"));
        assert!(cut.starts_with("/an-invented-title-") && cut.len() < long.len() + 2, "{cut}");
        assert_eq!(redirects.len(), 2, "{redirects:?}");
    }

    /// A second site's home and its `/blog/` land beside the first site's,
    /// whose pages already serve `/` and `/blog/`: forwarding those addresses
    /// would fight pages the folder serves, so none is written.
    #[test]
    fn an_old_address_another_page_serves_is_not_forwarded() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("index.md"), imported("https://first.test/", "")).unwrap();
        std::fs::write(folder.path().join("blog.md"), imported("https://first.test/blog/", "")).unwrap();
        let site = Url::parse("https://second.test/").unwrap();
        let sources = ["https://second.test/", "https://second.test/blog/"];
        let pages: Vec<_> = sources.iter().map(|s| PendingPage::new(s, &imported(s, "")).unwrap()).collect();
        let paths = OutputPaths::reserve(folder.path(), &scope("https://second.test/"), &pages).unwrap();
        paths.write(folder.path(), &pages, &HashMap::new(), true).unwrap();
        crate::vault::import::items::add_changed_address_redirects(folder.path(), Some(&site), &paths, &pages).unwrap();
        let config = std::fs::read_to_string(folder.path().join(".moss/config.toml")).unwrap_or_default();
        assert!(!config.contains("[redirects]"), "{config}");
    }

    /// A page served at its own address needs no redirect, however the
    /// address is spelled.
    #[test]
    fn a_page_at_its_own_percent_encoded_address_gets_no_redirect() {
        let folder = tempfile::tempdir().unwrap();
        let site = Url::parse("https://example.test/").unwrap();
        let pages = vec![PendingPage::new("https://example.test/%E4%BD%A0/", "Body").unwrap()];
        let paths = OutputPaths::reserve(folder.path(), &scope("https://example.test/"), &pages).unwrap();
        let mut report = Vec::new();
        crate::vault::import::items::add_redirects(folder.path(), Some(&site), &paths, vec![("/%E4%BD%A0/".into(), "https://example.test/%E4%BD%A0/".into())], &mut report).unwrap();
        let config = std::fs::read_to_string(folder.path().join(".moss/config.toml")).unwrap_or_default();
        assert!(!config.contains("E4"), "{config}");
    }

    #[test]
    fn sanitize_filename_strips_separators_bounds_length_and_dots() {
        // Path separators removed → no traversal possible.
        assert!(!sanitize_filename("../../etc/passwd").contains('/'));
        assert_eq!(sanitize_filename("a/b\\c:d"), "a b c d");
        // All-dots → empty (caller falls back to the file stem).
        assert_eq!(sanitize_filename("..."), "");
        // Length is capped on a char boundary.
        assert!(sanitize_filename(&"字".repeat(500)).chars().count() <= 120);
    }

    /// A percent-encoded `..` survives `Url::parse` as one opaque segment and
    /// only becomes a separator when the path is decoded. Every segment goes
    /// through the filename policy after that, so the mapping stays inside the
    /// import folder.
    #[test]
    fn a_percent_encoded_traversal_cannot_escape_the_folder() {
        let s = scope("https://example.com/");
        let mapped = url_to_file_path("https://example.com/%2e%2e%2f%2e%2e%2fetc/evil", &s);
        assert!(
            !mapped.starts_with('/') && !mapped.split('/').any(|seg| seg == ".."),
            "mapped to {mapped}"
        );
        assert_eq!(mapped, "etc/evil.md");
    }

    #[test]
    fn root_scope_maps_to_index() {
        let s = scope("https://example.com/");
        let r = url_to_file_path("https://example.com/", &s);
        assert_eq!(r, "index.md");
    }

    #[test]
    fn root_scope_child_keeps_relative_path() {
        let s = scope("https://example.com/");
        let r = url_to_file_path("https://example.com/blog/post-1", &s);
        assert_eq!(r, "blog/post-1.md");
    }

    #[test]
    fn root_scope_trailing_slash_child_becomes_index() {
        let s = scope("https://example.com/");
        let r = url_to_file_path("https://example.com/blog/", &s);
        assert_eq!(r, "blog/index.md");
    }

    #[test]
    fn scoped_root_uses_last_path_segment_as_slug() {
        let s = scope("https://www.example.com/2024/12/22/the-reporters-notebook-abroad/");
        let r = url_to_file_path(
            "https://www.example.com/2024/12/22/the-reporters-notebook-abroad/",
            &s,
        );
        assert_eq!(r, "the-reporters-notebook-abroad.md");
    }

    #[test]
    fn scoped_root_no_trailing_slash_also_uses_slug() {
        let s = scope("https://example.com/about");
        let r = url_to_file_path("https://example.com/about", &s);
        assert_eq!(r, "about.md");
    }

    #[test]
    fn scoped_child_strips_prefix() {
        let s = scope("https://example.com/blog/");
        let r = url_to_file_path("https://example.com/blog/2024/intro", &s);
        assert_eq!(r, "2024/intro.md");
    }

    #[test]
    fn scoped_child_with_trailing_slash() {
        let s = scope("https://example.com/blog/");
        let r = url_to_file_path("https://example.com/blog/2024/", &s);
        assert_eq!(r, "2024/index.md");
    }

    #[test]
    fn url_decoding_applied_to_path() {
        let s = scope("https://example.com/");
        let r = url_to_file_path("https://example.com/blog/hello%20world", &s);
        assert_eq!(r, "blog/hello world.md");
    }

    #[test]
    fn collision_appends_finder_suffix() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();

        assert_eq!(rename_for_collision(base, "post.md"), "post.md");

        std::fs::write(base.join("post.md"), "x").unwrap();
        assert_eq!(rename_for_collision(base, "post.md"), "post 2.md");

        std::fs::write(base.join("post 2.md"), "x").unwrap();
        assert_eq!(rename_for_collision(base, "post.md"), "post 3.md");
    }

    #[test]
    fn collision_preserves_directory_part() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        std::fs::create_dir_all(base.join("sub")).unwrap();
        std::fs::write(base.join("sub/post.md"), "x").unwrap();

        assert_eq!(rename_for_collision(base, "sub/post.md"), "sub/post 2.md");
    }
}
