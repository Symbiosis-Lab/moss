//! Making, renaming and deleting list files, and the pages that name them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use moss_core::frontmatter::FieldEdit;
use moss_core::frontmatter::members::ListName;
use moss_core::frontmatter::source_policy::SourcePolicy;
use serde_yaml::Value;
use crate::infra::app_advisory::fmt;
use super::{Entry, Lists, Refused, DIR};

/// A list a page can use.
#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ListSummary {
    /// The file's own name, as the screen shows it.
    pub name: String,
    /// What matching, uniqueness and the host use.
    pub key: String,
    pub people: usize,
    /// Source paths of the pages it is for.
    pub pages: Vec<String>,
}

/// A file in the lists folder that no page can use.
#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RefusedFile {
    pub file: String,
    /// `name`, `twin` or `file`.
    pub reason: String,
    /// The sentence for a `file` reason; the other files of a `twin` group.
    pub detail: Vec<String>,
}

#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ListsRead {
    pub lists: Vec<ListSummary>,
    pub refused: Vec<RefusedFile>,
}

pub fn read_lists(root: &Path) -> ListsRead {
    let used = used_by(root);
    let (mut lists, mut refused) = (Vec::new(), Vec::new());
    for entry in Lists::load(root).entries() {
        match (&entry.read, entry.key) {
            (Ok(list), Some(key)) => lists.push(ListSummary {
                name: entry.name().to_string(),
                key: key.as_str().to_string(),
                people: list.report.people,
                pages: used.get(key.as_str()).cloned().unwrap_or_default(),
            }),
            (Ok(_), None) => {}
            (Err(why), _) => refused.push(RefusedFile {
                file: entry.file.clone(),
                reason: match why { Refused::Name => "name", Refused::Twin(_) => "twin", Refused::File(_) => "file" }.to_string(),
                detail: match why { Refused::Name => vec![], Refused::Twin(files) => files.clone(), Refused::File(why) => vec![why.said(crate::i18n::app_language())] },
            }),
        }
    }
    ListsRead { lists, refused }
}

/// A new empty list: the header row and nothing else, no byte-order mark.
pub fn create_list(root: &Path, name: &str) -> Result<(), String> {
    use unicode_normalization::UnicodeNormalization;
    let name: String = name.nfc().collect();
    let key = key_of(&name)?;
    if Lists::load(root).entries().iter().any(|entry| entry.key == Some(key)) {
        return Err(fmt("list_exists", &[("name", &name)]));
    }
    let (dir, file) = (root.join(DIR), format!("{name}.csv"));
    let failed = |e: std::io::Error| fmt("list_file_unchanged", &[("file", &file), ("error", &e.to_string())]);
    std::fs::create_dir_all(&dir).map_err(failed)?;
    // allow:raw_write a new list the person owns in the vault, never regenerated output
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(&file));
    std::io::Write::write_all(&mut made.map_err(failed)?, b"email\n").map_err(failed)
}

/// Renames a list's file and the `access:` of every page and folder rule that
/// names it. A name with the same key (another case) renames the file only,
/// since every page naming the old spelling still finds it. The file moves
/// first, since a failure there touches nothing; a page that cannot be
/// written puts back the pages before it and the file's name.
pub fn rename_list(root: &Path, old: &str, new: &str) -> Result<(), String> {
    use unicode_normalization::UnicodeNormalization;
    use crate::infra::atomic_write::write_atomic;
    let new: String = new.nfc().collect();
    let (old_key, new_key) = (key_of(old)?, key_of(&new)?);
    let lists = Lists::load(root);
    let from = only(&lists, old_key, old)?.file.clone();
    if old_key != new_key && lists.entries().iter().any(|entry| entry.key == Some(new_key)) {
        return Err(fmt("list_exists", &[("name", &new)]));
    }
    let rewrites = if old_key == new_key { Vec::new() } else { declaring(root, old_key, &new)? };
    let (folder, to) = (root.join(DIR), format!("{new}.csv"));
    std::fs::rename(folder.join(&from), folder.join(&to)).map_err(|e| fmt("list_file_unchanged", &[("file", &from), ("error", &e.to_string())]))?;
    for (done, page) in rewrites.iter().enumerate() {
        if let Err(e) = write_atomic(&page.path, &page.now) {
            for page in &rewrites[..done] {
                let _ = write_atomic(&page.path, &page.was);
            }
            let _ = std::fs::rename(folder.join(&to), folder.join(&from));
            return Err(fmt("list_page_unchanged", &[("file", &page.source), ("error", &e)]));
        }
    }
    Ok(())
}

/// Whether the list was deleted; if not, the pages that are for it.
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct Deleted {
    pub deleted: bool,
    pub pages: Vec<String>,
}

/// Move the list to the Trash, unless a page is for it.
pub fn delete_list(root: &Path, name: &str) -> Result<Deleted, String> {
    delete_list_with(root, name, crate::vault::fs::delete_entry_inner)
}

/// `trash` takes the site folder and the list's absolute path.
fn delete_list_with(root: &Path, name: &str, trash: impl Fn(&Path, &str) -> Result<(), String>) -> Result<Deleted, String> {
    let key = key_of(name)?;
    let lists = Lists::load(root);
    let list = only(&lists, key, name)?;
    let pages = used_by(root).remove(key.as_str()).unwrap_or_default();
    if !pages.is_empty() {
        return Ok(Deleted { deleted: false, pages });
    }
    // The Trash's own sentence names the hidden folder and points to Finder; it logs the cause.
    trash(root, &root.join(DIR).join(&list.file).to_string_lossy()).map_err(|_| fmt("list_not_trashed", &[("name", list.name())]))?;
    Ok(Deleted { deleted: true, pages })
}

fn key_of(name: &str) -> Result<ListName, String> {
    ListName::parse(name).ok_or_else(|| fmt("list_name_unusable", &[("file", name)]))
}

fn only<'a>(lists: &'a Lists, key: ListName, name: &str) -> Result<&'a Entry, String> {
    let mut found = lists.entries().iter().filter(|entry| entry.key == Some(key));
    match (found.next(), found.next()) {
        (Some(entry), None) => Ok(entry),
        (Some(one), Some(other)) => Err(fmt("list_name_twin", &[("file", &one.file), ("other", &other.file)])),
        _ => Err(fmt("list_missing", &[("name", name)])),
    }
}

/// A page as a build reads it: `raw` is the file, `read` the text its rule
/// comes from, which in a plain folder holds neither `access` nor `cascade`.
struct Page {
    source: String,
    path: PathBuf,
    raw: String,
    read: String,
}

/// Every page that can be read, and the folder rules over them. A page that
/// cannot be read is left out, since its rule is unknown.
fn pages(root: &Path) -> (Vec<Page>, SourcePolicy) {
    use crate::build::scan::members::{load, plain_folders, site_pages};
    let plain = plain_folders(root);
    let files = site_pages(root, &plain);
    let policy = load(&files, &crate::vault::paths::VaultRoot::resolve(root), &crate::build::icloud::is_evicted);
    let reader = SourcePolicy::default().with_plain(plain, []);
    let pages = files.into_iter().filter_map(|file| {
        let path = crate::build::scan::path_collision::on_disk(root, &file.path);
        // allow:raw_read frontmatter only, for the list a page names
        let raw = std::fs::read_to_string(&path).ok()?;
        let read = reader.plain_source(&file.path, &raw).into_owned();
        Some(Page { source: file.path, path, raw, read })
    }).collect();
    (pages, policy)
}

struct Rewrite {
    source: String,
    path: PathBuf,
    was: String,
    now: String,
}

/// The pages and folder rules whose own `access:` names `key`, each with its
/// text rewritten to name `new`; or why one cannot be rewritten.
fn declaring(root: &Path, key: ListName, new: &str) -> Result<Vec<Rewrite>, String> {
    let names = |value: Option<&Value>| value.and_then(Value::as_str).is_some_and(|text| ListName::parse(text.trim()) == Some(key));
    let value = || Value::String(new.to_string());
    let mut out = Vec::new();
    for page in pages(root).0 {
        let fields = moss_core::frontmatter::parse(&page.read).frontmatter;
        let mut edits = Vec::new();
        if names(fields.get("access")) {
            edits.push(FieldEdit::Set { key: "access".into(), value: value() });
        }
        if names(fields.get("cascade").and_then(|cascade| cascade.get("access"))) {
            edits.push(FieldEdit::SetChild { parent: "cascade".into(), key: "access".into(), value: Some(value()) });
        }
        if edits.is_empty() { continue; }
        let now = moss_core::frontmatter::edit_fields(&page.raw, &edits).map_err(|e| fmt("list_page_unchanged", &[("file", &page.source), ("error", &e.to_string())]))?;
        out.push(Rewrite { source: page.source, path: page.path, was: page.raw, now });
    }
    Ok(out)
}

/// The pages each list gates, by key and source path, under the rule a build
/// applies: a page's own `access:`, else the folder or site rule that covers it.
pub fn used_by(root: &Path) -> BTreeMap<String, Vec<String>> {
    use moss_core::frontmatter::members::{declared_access, Access};
    let (pages, policy) = pages(root);
    let mut by_list: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for page in pages {
        if let Access::List(name) = SourcePolicy::effective(declared_access(&page.read), || policy.inherited_declarations(&page.source)) {
            by_list.entry(name.as_str().to_string()).or_default().push(page.source);
        }
    }
    by_list.values_mut().for_each(|pages| pages.sort());
    by_list
}

#[cfg(test)]
#[path = "manage_tests.rs"]
mod tests;
