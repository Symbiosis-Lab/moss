//! `moss doctor` templates: a folder that keeps gaining dated pages and has no
//! template to start the next one. Information, never a problem: an archive
//! that gets no new pages is not a fault.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The fewest dated pages that make a folder a kind of page added regularly.
const MIN_DATED_PAGES: usize = 3;

/// The guide section this note enforces, as `moss guide` arguments.
pub(super) const GUIDE: &[&str] = &["authoring", "Templates"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// As a template names it: `posts/`, or `""` for the site root.
    pub folder: String,
    pub pages: usize,
    /// Templates that name no folder, so may already be the one for these pages.
    pub unscoped: Vec<String>,
}

/// Every folder holding at least `MIN_DATED_PAGES` dated pages that no
/// template's `_template_folder` names. A language tree's folder counts as the
/// default tree's, as templates place pages there.
pub fn audit(folder: &Path) -> Vec<Note> {
    use moss_core::template::{folder_in_default_tree, normalise_folder};
    let templates = crate::templates::list_templates(folder).map(|l| l.templates).unwrap_or_default();
    let named: BTreeSet<String> = templates.iter().filter_map(|t| t.folder.as_deref()).map(normalise_folder).collect();
    let unscoped: Vec<String> = templates.iter().filter(|t| t.folder.is_none()).map(|t| t.name.clone()).collect();
    let langs = crate::templates::site_languages(folder).ok();

    let mut dated: BTreeMap<String, usize> = BTreeMap::new();
    for path in super::markdown_files(folder) {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if !moss_core::frontmatter::parse(&text).frontmatter.contains_key("date") {
            continue;
        }
        let rel = path.strip_prefix(folder).unwrap_or(&path);
        let dir: Vec<String> = rel.parent().into_iter().flat_map(Path::components).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        let dir = format!("{}/", dir.join("/"));
        let dir = langs.as_ref().map_or(dir.as_str(), |l| folder_in_default_tree(&dir, l).0);
        *dated.entry(normalise_folder(dir)).or_default() += 1;
    }
    dated
        .into_iter()
        .filter(|(dir, pages)| *pages >= MIN_DATED_PAGES && !named.contains(dir))
        .map(|(folder, pages)| Note { folder, pages, unscoped: unscoped.clone() })
        .collect()
}

pub fn to_json(notes: &[Note]) -> serde_json::Value {
    let rows: Vec<_> = notes.iter().map(|n| serde_json::json!({ "folder": n.folder, "pages": n.pages, "unscoped_templates": n.unscoped })).collect();
    serde_json::json!({ "folders": rows })
}

pub fn render_text(notes: &[Note]) -> String {
    if notes.is_empty() {
        return "Every folder of dated pages has a template.\n".to_string();
    }
    let mut out = format!("Folders of dated pages with no template for the next one ({}):\n", super::guide_ref(GUIDE));
    let label = |n: &Note| if n.folder.is_empty() { "the site root".to_string() } else { n.folder.clone() };
    let width = notes.iter().map(|n| label(n).chars().count()).max().unwrap_or(0);
    for n in notes {
        let advice = match n.unscoped.as_slice() {
            [] => "save one of these pages as a template".to_string(),
            names => {
                let names: Vec<String> = names.iter().map(|t| format!("\"{t}\"")).collect();
                format!("{} names no folder: if it is for these pages, add `_template_folder: {}` to it", names.join(", "), n.folder)
            }
        };
        out.push_str(&format!("  {:<width$}  {} dated pages; {advice}\n", label(n), n.pages));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn dated(root: &Path, folder: &str, n: usize) {
        for i in 0..n {
            write(root, &format!("{folder}/p{i}.md"), &format!("---\ntitle: P{i}\ndate: 2026-01-0{}\n---\n\nText.\n", i + 1));
        }
    }

    fn template(root: &Path, id: &str, folder: Option<&str>) {
        let folder = folder.map_or_else(String::new, |f| format!("_template_folder: {f}\n"));
        write(root, &format!(".moss/templates/{id}.md"), &format!("---\n_template_name: {id}\n_template_kind: page\n{folder}---\n\nText.\n"));
    }

    #[test]
    fn a_dated_folder_without_a_template_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        dated(root, "posts", 3);
        dated(root, "events", 3);
        template(root, "event", Some("events/"));
        dated(root, "notes", MIN_DATED_PAGES - 1);
        write(root, "about.md", "About.\n");
        let notes = audit(root);
        assert_eq!(notes, vec![Note { folder: "posts/".into(), pages: 3, unscoped: vec![] }]);
        let text = render_text(&notes);
        assert!(text.contains("posts/") && text.contains("3 dated pages"), "{text}");
        assert!(text.contains("moss guide authoring Templates"), "{text}");
    }

    #[test]
    fn an_unscoped_template_is_named_with_the_folder_to_add() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        dated(root, "posts", 4);
        template(root, "post", None);
        let notes = audit(root);
        assert_eq!(notes, vec![Note { folder: "posts/".into(), pages: 4, unscoped: vec!["post".into()] }]);
        let text = render_text(&notes);
        assert!(text.contains("\"post\"") && text.contains("_template_folder: posts/"), "{text}");
    }

    #[test]
    fn nothing_to_note_says_so() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "index.md", "Home.\n");
        assert!(audit(dir.path()).is_empty());
        assert!(!render_text(&[]).is_empty());
    }
}
