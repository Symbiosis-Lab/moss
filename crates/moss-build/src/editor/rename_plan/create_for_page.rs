//! Creating a page or a folder for the page the person is on.
//!
//! The one owner of where a new entry goes: in the page's own folder when the
//! page is that folder's own page, else the page first becomes a folder
//! (`About.md` to `About/About.md`) through the rename planner, so the links
//! that would stop resolving are rewritten. The move, the new page and the
//! reference written for it share one [`RenameApplyResult`], so one
//! [`undo_applied`] puts all of it back.

use std::path::Path;

use moss_core::resolve::fuzzy_path::{resolve_reference, wiki_note, ResolvedRef};
use moss_core::resolve::reference::{classify_reference, ReferenceContext};

use super::apply::missing_parents;
use super::served_address::Addresses;
use super::{
    apply_planned_moves, plan_moves, root_relative_existing, undo_applied, walk_all_files, AppliedEdit, CreatedFile, Indexes,
    RenameApplyResult, RenamePlan,
};
use crate::build::folder_index::NoUrlIndex;
use crate::editor::ref_rewrite::WIKI_UNWRITABLE;
use crate::vault_root::VaultRoot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum NewKind {
    Page,
    Folder,
}

/// Where a new entry for a page goes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PageDestination {
    /// Project-relative folder the entry lands in; empty is the site folder.
    pub dir: String,
    /// The page is not its folder's own page: it moves into `dir` first,
    /// keeping its file name.
    pub becomes_folder: bool,
}

impl PageDestination {
    /// The move that makes the page a folder, project-relative `(old, new)`.
    pub fn page_move(&self, page: &str) -> Option<(String, String)> {
        let name = page.rsplit('/').next().unwrap_or(page);
        self.becomes_folder.then(|| (page.to_string(), join(&self.dir, name)))
    }
}

/// What to create: a page named `name` (its file name, `.md` implied) with
/// `frontmatter`, or a folder `name/` holding its own page `name/name.md`.
pub struct NewEntry<'a> {
    pub kind: NewKind,
    pub name: &'a str,
    pub frontmatter: serde_json::Map<String, serde_json::Value>,
}

/// Where the reference goes in the page the person is on: a byte range of the
/// text on disk, replaced by the reference.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct ReferenceSlot {
    pub from: usize,
    pub to: usize,
}

#[derive(Debug)]
pub struct CreatedForPage {
    pub applied: RenameApplyResult,
    /// Project-relative path of the page made (a folder's own page for a folder).
    pub path: String,
    /// What to write to reach it from the page: `[[Title]]`, or `![[Name/]]` for a folder.
    pub reference: String,
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

/// The rule: a new entry goes in the page's folder when the page is that
/// folder's own page (`home: true`, an index name, or the folder's own name),
/// else in a folder named for the page, which the page then moves into.
pub fn destination_for_page(root: &Path, page: &str) -> Result<PageDestination, String> {
    let (parent, file) = page.rsplit_once('/').unwrap_or(("", page));
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let folder = if parent.is_empty() {
        VaultRoot::resolve(root).name().to_string()
    } else {
        parent.rsplit('/').next().unwrap_or(parent).to_string()
    };
    let marked = std::fs::read_to_string(root.join(page)).is_ok_and(|text| moss_core::frontmatter::typed(&text).home == Some(true));
    if marked || moss_core::home::is_home_file(&stem.to_lowercase(), &folder.to_lowercase()) {
        return Ok(PageDestination { dir: parent.to_string(), becomes_folder: false });
    }
    let bare = moss_core::home::strip_lang_suffix(stem).unwrap_or(stem);
    Ok(PageDestination { dir: join(parent, bare), becomes_folder: true })
}

/// The shortest spelling that resolves from `from` to `target`: the bare name,
/// then with one more folder above it, and so on.
fn shortest_spelling(files: &[String], from: &str, target: &str, folder: bool) -> Option<String> {
    let idx = Indexes::build(files);
    let urls = NoUrlIndex;
    let ctx = ReferenceContext { assets: &idx.graph, folders: &idx.folders, urls: &urls };
    let bare = target.strip_suffix(".md").unwrap_or(target);
    let parts: Vec<&str> = bare.split('/').collect();
    (0..parts.len()).rev().find_map(|start| {
        let spelling = parts[start..].join("/");
        let reaches = if folder {
            let hit = classify_reference(&format!("{spelling}/"), from, true, &ctx).target_path;
            hit.is_some_and(|t| t == bare || t == target)
        } else {
            match wiki_note(&spelling, &idx.graph, from) {
                Some(note) => note.only() == Some(target),
                None => matches!(resolve_reference(&spelling, &idx.graph, from), ResolvedRef::Found(p) if p == target),
            }
        };
        reaches.then(|| if folder { format!("{spelling}/") } else { spelling })
    }).or_else(|| (!folder).then(|| format!("/{target}")))
}

/// Create `entry` for `page` (absolute, existing). A failure after anything
/// was written puts it all back before returning the error.
pub fn create_for_page(
    root: &Path,
    page: &str,
    entry: &NewEntry<'_>,
    slot: Option<ReferenceSlot>,
) -> Result<CreatedForPage, String> {
    let canonical_root = std::fs::canonicalize(root).map_err(|e| format!("Cannot canonicalize root: {e}"))?;
    let page_rel = root_relative_existing(&canonical_root, Path::new(page))?;
    let name = crate::vault::fs::sanitize_entry_name(entry.name)?;
    if entry.kind == NewKind::Page && name.contains(WIKI_UNWRITABLE) {
        return Err(format!("'{name}' has a character a link cannot carry"));
    }
    let dest = destination_for_page(&canonical_root, &page_rel)?;
    let files = walk_all_files(&canonical_root);
    let served_before = served_address(&canonical_root, &files, &page_rel)?;

    let page_move = dest.page_move(&page_rel);
    let plan: Option<RenamePlan> = match &page_move {
        Some((old, new)) => Some(plan_moves(&canonical_root, &[(abs(&canonical_root, old), abs(&canonical_root, new))])?),
        None => None,
    };
    let page_post = page_move.as_ref().map_or(page_rel.clone(), |(_, new)| new.clone());

    let (new_dir, new_file) = match entry.kind {
        NewKind::Page => (dest.dir.clone(), name.clone()),
        NewKind::Folder => {
            let folder = join(&dest.dir, &name);
            if canonical_root.join(&folder).exists() {
                return Err(format!("'{}' already exists", canonical_root.join(&folder).display()));
            }
            (folder, format!("{name}.md"))
        }
    };

    let mut applied = match &plan {
        Some(plan) => apply_planned_moves(&canonical_root, plan)?,
        None => RenameApplyResult::default(),
    };
    let outcome = write_entry(&canonical_root, &mut applied, plan.as_ref(), &page_post, &new_dir, &new_file, entry, slot)
        .and_then(|(path, reference)| {
            let after = served_address(&canonical_root, &walk_all_files(&canonical_root), &page_post)?;
            if after != served_before {
                return Err(format!("'{page_rel}' would move from {served_before} to {after}"));
            }
            Ok((path, reference))
        });
    match outcome {
        Ok((path, reference)) => Ok(CreatedForPage { applied, path, reference }),
        Err(cause) => match undo_applied(&canonical_root, &applied) {
            Ok(undone) if undone.skipped.is_empty() => Err(cause),
            _ => Err(format!("{cause}; what was already changed could not be fully put back")),
        },
    }
}

fn abs(root: &Path, rel: &str) -> String {
    root.join(rel).to_string_lossy().into_owned()
}

fn served_address(root: &Path, files: &[String], page: &str) -> Result<String, String> {
    Addresses::new(root, files, files)
        .after_moves(page)
        .map(str::to_string)
        .map_err(|why| format!("'{page}' {}", why.reason()))
}

/// Make the page, work out its reference and write that into `page_post`.
/// Everything done is recorded in `applied` before the next step runs.
#[allow(clippy::too_many_arguments)]
fn write_entry(
    root: &Path,
    applied: &mut RenameApplyResult,
    plan: Option<&RenamePlan>,
    page_post: &str,
    new_dir: &str,
    new_file: &str,
    entry: &NewEntry<'_>,
    slot: Option<ReferenceSlot>,
) -> Result<(String, String), String> {
    let dir_abs = root.join(new_dir);
    let would_be = dir_abs.join(new_file);
    let created_dirs = missing_parents(&would_be, root);
    let made = crate::vault::fs::create_files_inner(
        root,
        &[crate::vault::fs::NewFile { dir: dir_abs.to_string_lossy().into_owned(), name: new_file.to_string(), frontmatter: entry.frontmatter.clone() }],
    )?;
    let made_abs = Path::new(&made[0]);
    let path = root_relative_existing(root, made_abs)?;
    applied.created_dirs.extend(created_dirs);
    applied.created_files.push(CreatedFile { path: path.clone(), text: std::fs::read_to_string(made_abs).unwrap_or_default() });

    let (target, folder) = match entry.kind {
        NewKind::Page => (path.clone(), false),
        NewKind::Folder => (new_dir.to_string(), true),
    };
    let files = walk_all_files(root);
    let spelling = shortest_spelling(&files, page_post, &target, folder)
        .ok_or_else(|| format!("no link from '{page_post}' reaches '{path}'"))?;
    let reference = if folder { format!("![[{spelling}]]") } else { format!("[[{spelling}]]") };

    if let Some(slot) = slot {
        let edits = || plan.into_iter().flat_map(|p| p.edits.iter()).filter(|e| e.file == page_post);
        if edits().any(|e| e.byte_from < slot.to && e.byte_to > slot.from) {
            return Err(format!("'{page_post}' changed since the line was chosen"));
        }
        let shift: isize = edits()
            .filter(|e| e.byte_to <= slot.from)
            .map(|e| e.new_text.len() as isize - (e.byte_to - e.byte_from) as isize)
            .sum();
        let (from, to) = ((slot.from as isize + shift) as usize, (slot.to as isize + shift) as usize);
        let abs = root.join(page_post);
        let text = std::fs::read_to_string(&abs).map_err(|e| format!("Cannot read '{page_post}': {e}"))?;
        let old = text.get(from..to).ok_or_else(|| format!("'{page_post}' changed since the line was chosen"))?.to_string();
        let rewritten = format!("{}{reference}{}", &text[..from], &text[to..]);
        crate::infra::atomic_write::replace_page(&abs, rewritten.as_bytes()).map_err(|e| format!("Failed to write '{page_post}': {e}"))?;
        applied.edits.push(AppliedEdit {
            file: page_post.to_string(),
            byte_from: from,
            byte_to: from + reference.len(),
            old_text: old,
            new_text: reference.clone(),
        });
    }
    Ok((path, reference))
}

#[cfg(test)]
#[path = "create_for_page_tests.rs"]
mod tests;
