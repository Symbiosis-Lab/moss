//! Making, renaming and deleting list files, and the pages that name them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use moss_core::frontmatter::FieldEdit;
use moss_core::frontmatter::members::ListName;
use serde_yaml::Value;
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
                detail: match why { Refused::Name => vec![], Refused::Twin(files) => files.clone(), Refused::File(said) => vec![said.clone()] },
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
        return Err(format!("A list named {name} already exists."));
    }
    let dir = root.join(DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {DIR}: {e}"))?;
    // allow:raw_write a new list the person owns in the vault, never regenerated output
    let made = std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(format!("{name}.csv")));
    std::io::Write::write_all(&mut made.map_err(|e| format!("Cannot create {DIR}/{name}.csv: {e}"))?, b"email\n").map_err(|e| e.to_string())
}

/// Renames a list's file and the `access:` of every page and folder rule that
/// names it. A name with the same key (another case) renames the file only,
/// since every page naming the old spelling still finds it.
pub fn rename_list(root: &Path, old: &str, new: &str) -> Result<(), String> {
    use unicode_normalization::UnicodeNormalization;
    let new: String = new.nfc().collect();
    let (old_key, new_key) = (key_of(old)?, key_of(&new)?);
    let lists = Lists::load(root);
    let from = only(&lists, old_key, old)?.file.clone();
    if old_key != new_key && lists.entries().iter().any(|entry| entry.key == Some(new_key)) {
        return Err(format!("A list named {new} already exists."));
    }
    let rewrites = if old_key == new_key { Vec::new() } else { declaring(root, old_key, &new)? };
    let folder = root.join(DIR);
    let written: Vec<(PathBuf, String)> = rewrites.iter().filter_map(|(path, _)| std::fs::read_to_string(path).ok().map(|text| (path.clone(), text))).collect();
    for (path, text) in &rewrites {
        crate::infra::atomic_write::write_atomic(path, text)?;
    }
    if let Err(e) = std::fs::rename(folder.join(&from), folder.join(format!("{new}.csv"))) {
        for (path, text) in written {
            let _ = crate::infra::atomic_write::write_atomic(&path, text);
        }
        return Err(format!("Cannot rename {DIR}/{from}: {e}"));
    }
    Ok(())
}

/// Whether the list was deleted; if not, the pages that are for it.
#[derive(Debug, serde::Serialize, specta::Type)]
pub struct Deleted {
    pub deleted: bool,
    pub pages: Vec<String>,
}

pub fn delete_list(root: &Path, name: &str) -> Result<Deleted, String> {
    let key = key_of(name)?;
    let lists = Lists::load(root);
    let file = only(&lists, key, name)?.file.clone();
    let pages = used_by(root).remove(key.as_str()).unwrap_or_default();
    if !pages.is_empty() {
        return Ok(Deleted { deleted: false, pages });
    }
    std::fs::remove_file(root.join(DIR).join(&file)).map_err(|e| format!("Cannot delete {DIR}/{file}: {e}"))?;
    Ok(Deleted { deleted: true, pages })
}

fn key_of(name: &str) -> Result<ListName, String> {
    ListName::parse(name).ok_or_else(|| crate::infra::app_advisory::fmt("list_name_unusable", &[("file", name)]))
}

fn only<'a>(lists: &'a Lists, key: ListName, name: &str) -> Result<&'a Entry, String> {
    let mut found = lists.entries().iter().filter(|entry| entry.key == Some(key));
    match (found.next(), found.next()) {
        (Some(entry), None) => Ok(entry),
        (Some(_), Some(_)) => Err(format!("More than one file is named {name}, once capitals are folded.")),
        _ => Err(format!("There is no list named {name}.")),
    }
}

/// The pages and folder rules whose own `access:` names `key`, each with its
/// text rewritten to name `new`; or why one cannot be rewritten.
fn declaring(root: &Path, key: ListName, new: &str) -> Result<Vec<(PathBuf, String)>, String> {
    let names = |value: Option<&Value>| value.and_then(Value::as_str).is_some_and(|text| ListName::parse(text.trim()) == Some(key));
    let mut out = Vec::new();
    for file in crate::build::scan::members::site_pages(root, &crate::build::scan::members::plain_folders(root)) {
        let path = crate::build::scan::path_collision::on_disk(root, &file.path);
        // allow:raw_read frontmatter of a page whose access names a list being renamed
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let fields = moss_core::frontmatter::parse(&text).frontmatter;
        let value = || Value::String(new.to_string());
        let mut edits = Vec::new();
        if names(fields.get("access")) {
            edits.push(FieldEdit::Set { key: "access".into(), value: value() });
        }
        if names(fields.get("cascade").and_then(|cascade| cascade.get("access"))) {
            edits.push(FieldEdit::SetChild { parent: "cascade".into(), key: "access".into(), value: Some(value()) });
        }
        if edits.is_empty() { continue; }
        let rewritten = moss_core::frontmatter::edit_fields(&text, &edits).map_err(|e| format!("Cannot update the access of {}: {e}", file.path))?;
        out.push((path, rewritten));
    }
    Ok(out)
}

/// The pages each list gates, by key and source path, under the rule a build
/// applies: a page's own `access:`, else the folder or site rule that covers
/// it. A page that cannot be read is left out, since its rule is unknown.
pub fn used_by(root: &Path) -> BTreeMap<String, Vec<String>> {
    use crate::build::scan::members::{load, plain_folders, site_pages};
    use moss_core::frontmatter::members::{declared_access, Access};
    use moss_core::frontmatter::source_policy::SourcePolicy;
    let plain = plain_folders(root);
    let files = site_pages(root, &plain);
    let vault = crate::vault::paths::VaultRoot::resolve(root);
    let policy = load(&files, &vault, &crate::build::icloud::is_evicted);
    let reader = SourcePolicy::default().with_plain(plain, []);
    let mut by_list: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for file in &files {
        let path = crate::build::scan::path_collision::on_disk(root, &file.path);
        // allow:raw_read frontmatter only, to name the pages a list gates
        let Ok(content) = std::fs::read_to_string(path) else { continue };
        let content = reader.plain_source(&file.path, &content);
        if let Access::List(name) = SourcePolicy::effective(declared_access(&content), || policy.inherited_declarations(&file.path)) {
            by_list.entry(name.as_str().to_string()).or_default().push(file.path.clone());
        }
    }
    by_list.values_mut().for_each(|pages| pages.sort());
    by_list
}

#[cfg(test)]
#[path = "manage_tests.rs"]
mod tests;
