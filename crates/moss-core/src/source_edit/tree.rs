//! Build the editor tree from host-supplied directory facts.

use crate::page::site_page::{listing_facts, ListingFacts};
use super::policy::{is_hidden_reason, special_file_kind, SpecialFileKind};
pub use crate::date::DateSource;

/// Maximum source prefix used for tree frontmatter, in bytes.
pub const FRONTMATTER_PREFIX_BYTES: usize = 4096;

/// Parse tree frontmatter within the byte window, replacing incomplete UTF-8.
/// A block whose closing delimiter falls outside the window yields no fields.
pub fn frontmatter_from_prefix(bytes: &[u8]) -> std::collections::HashMap<String, serde_yaml::Value> {
    crate::frontmatter::frontmatter_map(&prefix_text(bytes))
}

/// The bytes inside the tree's frontmatter window, as text.
pub fn prefix_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[..bytes.len().min(FRONTMATTER_PREFIX_BYTES)]).into_owned()
}

/// Metadata about a file for the editor's file viewer.
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EditorFileInfo {
    /// File size in bytes.
    pub size: u64,
    /// Last modified time as ISO 8601 string, if available.
    pub modified: Option<String>,
    /// Image width in pixels (images only).
    pub width: Option<u32>,
    /// Image height in pixels (images only).
    pub height: Option<u32>,
}

/// A directory entry returned by `list_directory`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct DirEntry {
    /// File or folder name (not the full path).
    pub name: String,
    /// Absolute path to the entry.
    pub path: String,
    /// Whether this entry is a directory.
    pub is_dir: bool,
    /// Last modified time as seconds since UNIX epoch. None if unavailable.
    pub modified: Option<f64>,
    /// Opaque cross-platform identity for this filesystem entry, serialized as
    /// decimal u64 (`Some("42")`) or `None` when not extractable. Used by
    /// EntryRegistry.reconcileSnapshot to reuse EntryIds when a rename moves
    /// an existing file_id to a new path.
    ///
    /// Unix: `Some(metadata.ino().to_string())` via MetadataExt.
    /// Windows (v1): always `None` — stable Rust doesn't expose file_index
    /// without nightly. Future PR can wire the `file-id` crate (already
    /// transitive via notify-debouncer-full) for proper Windows support.
    pub file_id: Option<String>,
}

/// A recursive tree node for the full project file tree.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TreeNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    /// Last modified time as seconds since UNIX epoch. None if unavailable.
    pub modified: Option<f64>,
    /// The date a listing sorts the page by (`date:`, an event's start, or a
    /// date stamp on the file name), or `None`. A folder carries its home
    /// page's. Never read from the file's mtime.
    pub publish_date: Option<String>,
    /// Where a page's `publish_date` came from. Always `DateSource::None` for folders.
    pub date_source: DateSource,
    /// Whether this node is its parent folder's ELECTED home file — the single
    /// winner of `crate::home::detect_home_file_in_folder_marked` (order:
    /// `home: true` frontmatter marker › index stems › self-named folder note ›
    /// first document alphabetically), computed per folder in
    /// `build_tree_root` with the folder's REAL basename (so the project
    /// root's self-named home is recognized too). At most one child per folder
    /// is `true`; always `false` for directories. The frontend consumes this
    /// flag (`entries.find(e => e.is_home)`) instead of re-deriving the
    /// election — the core owns the home decision.
    pub is_home: bool,
    /// Children of this directory. `None` for files.
    pub children: Option<Vec<TreeNode>>,
    pub hidden: u32,
    /// See `DirEntry::file_id`.
    pub file_id: Option<String>,
    /// The file's role on the site when it has a special one, decided by
    /// `super::policy::special_file_kind`. Always `None` for folders.
    #[serde(default)]
    pub special: Option<SpecialFileKind>,
}

// ── Sort helpers ──────────────────────────────────────────────────────────

/// Sort comparator: directories first, then by mtime descending (newest
/// first), with case-insensitive alphabetical as tiebreaker.
pub fn cmp_dir_entry(a: &DirEntry, b: &DirEntry) -> std::cmp::Ordering {
    cmp_entry_fields(a.is_dir, a.modified, &a.name, b.is_dir, b.modified, &b.name)
}

/// Shared sort logic: directories first, then mtime descending, then
/// alphabetical.
pub fn cmp_entry_fields(
    a_is_dir: bool,
    a_modified: Option<f64>,
    a_name: &str,
    b_is_dir: bool,
    b_modified: Option<f64>,
    b_name: &str,
) -> std::cmp::Ordering {
    match (a_is_dir, b_is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => {
            let time_ord = match (b_modified, a_modified) {
                (Some(bm), Some(am)) => bm.partial_cmp(&am).unwrap_or(std::cmp::Ordering::Equal),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            };
            time_ord.then_with(|| a_name.to_lowercase().cmp(&b_name.to_lowercase()))
        }
    }
}

// ── The site's order ──────────────────────────────────────────────────────

/// What a page's frontmatter tells the listing sort, read once from the
/// frontmatter prefix; hosts may keep it between walks.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TreeSortFacts {
    /// The date a listing sorts the page by; never the file's mtime.
    pub date: Option<String>,
    pub date_source: DateSource,
    /// `home: true`.
    pub home: bool,
    pub order: Option<i32>,
    /// The `sort:` the page declares for its folder's children.
    pub sort: Option<crate::sort::SortField>,
    /// The title a listing shows, which the title axis orders by.
    pub label: String,
}

/// The sort facts of the page at `path` from its frontmatter prefix. Two
/// limits against the build: the page's math setting is not known, so `math`
/// is on, and only an explicit `home: true` counts as a home override, not a
/// home the folder falls back to.
pub fn sort_facts(path: &str, root_name: &str, prefix: &str) -> TreeSortFacts {
    let (mut fm, body) = crate::frontmatter::read_page(prefix);
    fm.normalize();
    let stem = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let folder = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let parent_name = folder.rsplit('/').next().filter(|_| !folder.is_empty()).unwrap_or(root_name);
    let marked_home = fm.home == Some(true) && !crate::home::is_home_file(&stem.to_lowercase(), parent_name);
    let ListingFacts { date, dated, label, .. } = listing_facts(&mut fm, path, stem, &body, root_name, marked_home, true);
    let date_source = match (dated, &date) {
        (true, _) => DateSource::Frontmatter,
        (false, Some(_)) => DateSource::FilenamePrefix,
        (false, None) => DateSource::None,
    };
    TreeSortFacts { date, date_source, home: fm.home.unwrap_or(false), order: fm.order, sort: fm.sort, label }
}

/// One row of a folder as the build's listing sort sees it.
struct SortRow {
    slot: usize,
    url_path: String,
    stem: String,
    /// What an explicit `sort: [a, b]` names the row by.
    match_name: String,
    is_folder: bool,
    facts: TreeSortFacts,
}

impl crate::sort::SortableDoc for SortRow {
    fn url_path(&self) -> &str { &self.url_path }
    fn date(&self) -> Option<&str> { self.facts.date.as_deref() }
    fn order(&self) -> Option<i32> { self.facts.order }
    fn declared_sort(&self) -> Option<&crate::sort::SortField> { self.facts.sort.as_ref() }
    fn clean_stem(&self) -> &str { &self.stem }
    fn is_folder_index(&self) -> bool { self.is_folder }
    fn order_match_name(&self) -> &str { &self.match_name }
}

impl crate::sort::SortableLabel for SortRow {
    fn label(&self) -> &str { &self.facts.label }
}

/// A folder's children in its listing's order: the home first, then pages and
/// subfolders by the folder's resolved `sort:`, then the files that are not
/// pages. `rows[i]` is `children[i]`'s row; `None` for a file that is not a page.
fn in_listing_order(children: Vec<TreeNode>, rows: Vec<Option<SortRow>>) -> Vec<TreeNode> {
    use crate::sort::{cmp_labels, resolve_folder_sort, sort_by_resolved};
    let home = children.iter().position(|c| c.is_home);
    let declared = home.and_then(|i| rows[i].as_ref()).and_then(|r| r.facts.sort.clone());
    let folder = SortRow {
        slot: 0, url_path: String::new(), stem: String::new(), match_name: String::new(), is_folder: true,
        facts: TreeSortFacts { date: None, date_source: DateSource::None, home: false, order: None, sort: declared, label: String::new() },
    };
    let listed: Vec<&SortRow> = rows.iter().flatten().filter(|r| Some(r.slot) != home).collect();
    let resolved = resolve_folder_sort(&folder, &listed);
    let mut order: Vec<usize> = home.into_iter().chain(sort_by_resolved(&listed, &resolved).into_iter().map(|r| r.slot)).collect();
    let mut files: Vec<usize> = (0..children.len()).filter(|&i| rows[i].is_none()).collect();
    files.sort_by(|&a, &b| cmp_labels(&children[a].name, &children[b].name).then_with(|| children[a].path.cmp(&children[b].path)));
    order.extend(files);
    let mut slots: Vec<Option<TreeNode>> = children.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// A flat directory fact. Paths use `/` separators relative to the project.
/// Hosts include directory entries, including empty directories. Markdown
/// frontmatter is text from the start of the file; only the first
/// `FRONTMATTER_PREFIX_BYTES` bytes participate in tree policy.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ListingEntry {
    pub path: String,
    pub is_dir: bool,
    #[serde(default)]
    pub size: u64,
    pub modified: Option<f64>,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub frontmatter: Option<String>,
    /// An optional memo of `sort_facts`, for hosts caching parsed frontmatter.
    #[serde(default)]
    pub facts: Option<TreeSortFacts>,
    /// Curated entries omitted by a host that filters before reading metadata.
    /// Supply zero for an unfiltered listing; core counts its hidden entries.
    #[serde(default)]
    pub hidden: u32,
}

/// Identity and presentation facts that cannot be inferred from a flat listing.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TreeOptions {
    /// The actual project folder basename, resolved by the host.
    pub root_name: String,
    /// Optional host path prefix for returned paths; empty yields relative paths.
    #[serde(default)]
    pub path_prefix: String,
    /// Directory to return, relative to the project; empty means project root.
    #[serde(default)]
    pub directory: String,
    #[serde(default)]
    pub show_internal: bool,
    /// Directories whose index page supplies a verbatim HTML page's settings.
    #[serde(default)]
    pub page_settings_dirs: std::collections::HashSet<String>,
    /// Parsed `[build].passthrough` entries. Core derives settings roles from
    /// these and the listing; the optional set above supports host memoization.
    #[serde(default)]
    pub passthrough: Vec<String>,
}

/// The visible, sorted forest directly under `options.directory`.
pub fn build_tree(entries: &[ListingEntry], options: &TreeOptions) -> Vec<TreeNode> {
    build_tree_root(entries, options).children.unwrap_or_default()
}

/// The engine's `list_tree` shape, including the containing folder and counts.
/// Entries can arrive in any order. Missing parents do not create folders.
pub fn build_tree_root(entries: &[ListingEntry], options: &TreeOptions) -> TreeNode {
    let mut options = options.clone();
    let files: Vec<&str> = entries.iter().filter(|e| !e.is_dir).map(|e| e.path.as_str()).collect();
    options.page_settings_dirs.extend(super::policy::page_settings_dirs(&options.passthrough, &files));
    let mut by_parent: std::collections::HashMap<&str, Vec<&ListingEntry>> = Default::default();
    for entry in entries {
        if !entry.path.is_empty() {
            let (parent, _) = entry.path.rsplit_once('/').unwrap_or(("", &entry.path));
            by_parent.entry(parent).or_default().push(entry);
        }
    }
    let root_entry = entries.iter().find(|entry| entry.path == options.directory && entry.is_dir);
    folder_node(&options.directory, root_entry, &by_parent, &options).0
}

fn output_path(relative: &str, options: &TreeOptions) -> String {
    if options.path_prefix.is_empty() { return relative.to_string(); }
    if relative.is_empty() { return options.path_prefix.clone(); }
    std::path::Path::new(&options.path_prefix).join(relative).to_string_lossy().to_string()
}

/// The folder's node, and the sort facts of its elected home page.
fn folder_node(
    relative: &str,
    entry: Option<&ListingEntry>,
    by_parent: &std::collections::HashMap<&str, Vec<&ListingEntry>>,
    options: &TreeOptions,
) -> (TreeNode, Option<TreeSortFacts>) {
    let name = if relative.is_empty() { options.root_name.as_str() }
        else { relative.rsplit('/').next().unwrap_or(relative) };
    let mut hidden = entry.map_or(0, |e| e.hidden);
    let mut children = Vec::new();
    let mut rows: Vec<Option<SortRow>> = Vec::new();
    let mut marked = Vec::new();
    for child in by_parent.get(relative).into_iter().flatten() {
        let child_name = child.path.rsplit('/').next().unwrap_or(&child.path);
        if let Some(reason) = is_hidden_reason(child_name, relative, options.show_internal) {
            hidden += u32::from(reason.is_curated());
            continue;
        }
        let slot = children.len();
        if child.is_dir {
            let (node, home) = folder_node(&child.path, Some(child), by_parent, options);
            let mut facts = home.unwrap_or_else(|| TreeSortFacts { date: None, date_source: DateSource::None, home: false, order: None, sort: None, label: child_name.to_string() });
            facts.date_source = DateSource::None;
            let url_path = format!("{}/index.html", child.path);
            rows.push(Some(SortRow {
                slot, match_name: crate::sort::order_match_name(true, Some(&format!("{}/index", child.path)), &url_path, child_name).to_string(),
                url_path, stem: child_name.to_string(), is_folder: true, facts: facts.clone(),
            }));
            children.push(TreeNode { publish_date: facts.date, ..node });
        } else {
            let facts = super::policy::is_page_path(std::path::Path::new(child_name)).then(|| {
                child.facts.clone().unwrap_or_else(|| sort_facts(&child.path, &options.root_name, &prefix_text(child.frontmatter.as_deref().unwrap_or("").as_bytes())))
            });
            if facts.as_ref().is_some_and(|f| f.home) { marked.push(child_name); }
            let stem = crate::i18n::clean_stem_only(std::path::Path::new(child_name).file_stem().and_then(|s| s.to_str()).unwrap_or(child_name));
            children.push(TreeNode {
                name: child_name.to_string(), path: output_path(&child.path, options), is_dir: false,
                modified: child.modified,
                publish_date: facts.as_ref().and_then(|f| f.date.clone()),
                date_source: facts.as_ref().map_or(DateSource::None, |f| f.date_source),
                is_home: false, children: None, hidden: 0, file_id: child.file_id.clone(),
                special: special_file_kind(&child.path, &options.page_settings_dirs),
            });
            rows.push(facts.map(|facts| SortRow {
                slot, url_path: format!("{}/index.html", child.path.rsplit_once('.').map_or(&*child.path, |(p, _)| p)),
                match_name: crate::sort::order_match_name(false, None, "", &stem).to_string(), stem, is_folder: false, facts,
            }));
        }
    }
    elect_home(&mut children, name, &marked, relative.is_empty());
    let home_facts = children.iter().position(|c| c.is_home).and_then(|i| rows[i].as_ref()).map(|r| r.facts.clone());
    let modified = children.iter().filter_map(|c| c.modified)
        .fold(None::<f64>, |acc, m| Some(acc.map_or(m, |a| a.max(m))));
    let node = TreeNode {
        name: name.to_string(), path: output_path(relative, options), is_dir: true,
        modified, publish_date: None, date_source: DateSource::None, is_home: false,
        children: Some(in_listing_order(children, rows)), hidden, file_id: entry.and_then(|e| e.file_id.clone()), special: None,
    };
    (node, home_facts)
}

fn elect_home(children: &mut [TreeNode], name: &str, marked: &[&str], is_root: bool) {
    let names: Vec<&str> = children.iter().filter(|c| !c.is_dir).map(|c| c.name.as_str()).collect();
    let elected = crate::home::detect_home_file_in_folder_marked(&names, name, marked)
        .filter(|candidate| {
            let stem = std::path::Path::new(candidate).file_stem().and_then(|s| s.to_str()).unwrap_or(candidate);
            !is_root || marked.iter().any(|m| m.eq_ignore_ascii_case(candidate)) || crate::home::is_home_file(stem, name)
        }).map(str::to_string);
    if let Some(elected) = elected {
        for child in children { child.is_home = !child.is_dir && child.name == elected; }
    }
}
