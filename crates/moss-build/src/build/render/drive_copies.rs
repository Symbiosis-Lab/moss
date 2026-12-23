//! A cloud drive keeps both versions of a page two people edited: the original
//! and a copy beside it (`About 2.md`, `About (conflicted copy …).md`). The copy
//! is held back from the site and the person is asked; a page honestly named
//! `Chapter 2` is published. Design: `docs/proposals/drive-conflict-copies/`.
//!
//! The names are [`crate::nested_roots::sync_copy_base`]'s, the one list moss
//! also reads its own files' copies by. A page is a copy only when its original
//! is beside it, and a numbered name also needs the two to share an identity.

use crate::nested_roots::{file_copy_of, CopyKind};
use crate::build::manifest::live_baseline::Baseline;
use crate::build::types::ParsedDocument;

/// A page left out of the build because it is a drive's copy of `original`.
#[derive(Debug, Clone, PartialEq)]
pub struct HeldCopy {
    /// Site-relative source path of the copy.
    pub copy: String,
    /// Site-relative source path of the page it copies.
    pub original: String,
    /// False when no uid or title is declared by both files: it may be a page
    /// of its own, and the question says so.
    pub certain: bool,
    /// The last publish served the original under another uid than its file
    /// declares, because the copy held that one: comments posted on the
    /// original since are keyed to the other uid and no longer show.
    pub comments_left_behind: bool,
}

/// The source path a drive's copy was made from: same folder, the name
/// without the mark. Never for a name only moss's own files are copied under.
fn original_of(path: &str) -> Option<(String, CopyKind)> {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (d, n));
    let (original, kind) = file_copy_of(name).filter(|(_, kind)| *kind != CopyKind::Annotated)?;
    Some((if dir.is_empty() { original } else { format!("{dir}/{original}") }, kind))
}

/// The title a file declares: its front matter `title`, else its first `#`
/// heading. A title moss made from the file name is not declared.
fn declared_title(doc: &ParsedDocument) -> Option<&str> {
    let src = doc.source_path.as_deref()?;
    if !doc.title.is_empty() && doc.title != moss_core::heading::filename_text(src) {
        return Some(&doc.title);
    }
    doc.content.lines().find_map(|line| line.strip_prefix("# ")).map(str::trim).filter(|t| !t.is_empty())
}

/// `Some(certain)` when `copy` is held back as a copy of `original`. A field
/// is compared only when both files declare it, the uid before the title. The
/// original's title counts even when it is its file's name, which a declared
/// title cannot be told apart from (`title: About` in `About.md`).
fn judge(kind: CopyKind, copy: &ParsedDocument, original: &ParsedDocument) -> Option<bool> {
    if kind == CopyKind::Marked {
        return Some(true);
    }
    if let (Some(a), Some(b)) = (&copy.uid, &original.uid) {
        return (a == b).then_some(true);
    }
    let Some(title) = declared_title(copy) else { return Some(false) };
    match declared_title(original) {
        _ if title == original.title => Some(true),
        Some(other) => (title == other).then_some(true),
        None => Some(false),
    }
}

/// The pages among `documents` that are a drive's copy of another. Read before
/// uids are assigned, so `uid` is the one each file declares.
/// The publish record is read only when a copy is held.
pub fn held_copies(documents: &[ParsedDocument], record: impl FnOnce() -> Baseline) -> Vec<HeldCopy> {
    let by_source: std::collections::HashMap<&str, &ParsedDocument> =
        documents.iter().filter_map(|d| Some((d.source_path.as_deref()?, d))).collect();
    let mut held: Vec<HeldCopy> = by_source
        .iter()
        .filter_map(|(src, doc)| {
            let (original, kind) = original_of(src)?;
            let certain = judge(kind, doc, by_source.get(original.as_str())?)?;
            Some(HeldCopy { copy: src.to_string(), original, certain, comments_left_behind: false })
        })
        .collect();
    held.sort_by(|a, b| a.copy.cmp(&b.copy));
    if held.is_empty() {
        return held;
    }
    if let Baseline::Present(live) = record() {
        let published = live.uid_by_path();
        for h in &mut held {
            let declared = by_source.get(h.original.as_str()).and_then(|d| d.uid.as_deref());
            h.comments_left_behind = declared.is_some_and(|u| published.get(&h.original).is_some_and(|p| p != u));
        }
    }
    held
}

/// The answer "publish it as its own page": the copy gets a uid of its own, and
/// the original, if it declares none, the uid it was published under (or a new
/// one). Two different uids make the copy an honest page on the next build, on
/// every computer the folder syncs to.
pub fn publish_copy_as_page(root: &std::path::Path, copy: &str, original: &str) -> Result<(), String> {
    use crate::build::manifest::live_baseline::{load, Baseline};
    use crate::build::scan::slug::generate_uid;
    let published = match load(&crate::moss_paths::MossPaths::new(root)) {
        Baseline::Present(live) => live.uid_by_path().remove(original),
        _ => None,
    };
    let original_uid = published.unwrap_or_else(|| generate_uid(original, "own page"));
    crate::build::cloud_readiness::rewrite_input(&root.join(original), |bytes| {
        crate::deploy::landed::with_uid_stamp(std::str::from_utf8(bytes).map_err(|e| e.to_string())?, &original_uid)
    })?;
    let set = moss_core::frontmatter::FieldEdit::Set { key: "uid".into(), value: serde_yaml::Value::String(generate_uid(copy, "own page")) };
    crate::build::cloud_readiness::rewrite_input(&root.join(copy), |bytes| {
        moss_core::frontmatter::edit_fields(std::str::from_utf8(bytes).map_err(|e| e.to_string())?, std::slice::from_ref(&set)).map(Some)
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(src: &str, uid: Option<&str>, title: Option<&str>) -> ParsedDocument {
        ParsedDocument {
            source_path: Some(src.into()),
            uid: uid.map(Into::into),
            title: title.map_or_else(|| moss_core::heading::filename_text(src), Into::into),
            ..Default::default()
        }
    }

    fn held(docs: &[ParsedDocument]) -> Vec<(String, bool)> {
        held_copies(docs, || Baseline::Absent).into_iter().map(|h| (h.copy, h.certain)).collect()
    }

    fn published(entries: &[(&str, &str)]) -> Baseline {
        use crate::build::manifest::live_baseline::{LiveBaseline, LiveEntry};
        let entry = |(src, uid): &(&str, &str)| LiveEntry { uid: uid.to_string(), url: String::new(), source_path: src.to_string(), title: String::new() };
        Baseline::Present(LiveBaseline { entries: entries.iter().map(entry).collect(), hashes: Default::default() })
    }

    /// The reported history: `About (1).md` sorted first and took the uid both
    /// files declare, so `About.md` went out under a stand-in. Holding the copy
    /// gives the original its uid back, and nothing re-keys the stand-in's
    /// comments to it, so the question says they no longer show.
    #[test]
    fn the_question_says_when_the_originals_comments_stay_behind() {
        let docs = [page("About.md", Some("u1"), None), page("About (1).md", Some("u1"), None)];
        let left_behind = |record: Baseline| held_copies(&docs, || record)[0].comments_left_behind;
        assert!(left_behind(published(&[("About (1).md", "u1"), ("About.md", "u9")])));
        assert!(!left_behind(published(&[("About.md", "u1")])), "the original went out under its own uid");
        assert!(!left_behind(Baseline::Absent), "never published");
    }

    #[test]
    fn the_record_is_not_read_when_no_copy_is_held() {
        let docs = [page("Chapter.md", None, None)];
        assert!(held_copies(&docs, || unreachable!("read the publish record for nothing")).is_empty());
    }

    #[test]
    fn a_numbered_copy_is_held_when_it_shares_the_uid_or_the_title() {
        let docs = [page("a/About.md", Some("u1"), None), page("a/About 2.md", Some("u1"), None)];
        assert_eq!(held(&docs), [("a/About 2.md".to_string(), true)]);
        let docs = [page("About.md", None, Some("About us")), page("About (1).md", None, Some("About us"))];
        assert_eq!(held(&docs), [("About (1).md".to_string(), true)]);
    }

    #[test]
    fn a_numbered_page_with_its_own_uid_or_title_is_published() {
        let docs = [page("Chapter.md", Some("u1"), Some("Same")), page("Chapter 2.md", Some("u2"), Some("Same"))];
        assert!(held(&docs).is_empty(), "the uid decides before the title");
        let docs = [page("Chapter.md", None, Some("Prologue")), page("Chapter 2.md", None, Some("The road"))];
        assert!(held(&docs).is_empty());
        let docs = [page("Chapter 1.md", None, None), page("Chapter 2.md", None, None)];
        assert!(held(&docs).is_empty(), "no original beside it");
    }

    #[test]
    fn a_field_only_one_file_declares_is_not_compared() {
        let docs = [page("About.md", Some("u1"), Some("About")), page("About 2.md", None, Some("About"))];
        assert_eq!(held(&docs), [("About 2.md".to_string(), true)], "the title decides when only one has a uid");
        let docs = [page("About.md", None, None), page("About 2.md", Some("u9"), None)];
        assert_eq!(held(&docs), [("About 2.md".to_string(), false)], "nothing both declare: held, and the question says may");
    }

    #[test]
    fn a_marked_copy_is_held_whatever_it_declares() {
        let docs = [page("About.md", Some("u1"), None), page("About (conflicted copy 2026-12-03).md", Some("u2"), Some("Other"))];
        assert_eq!(held(&docs), [("About (conflicted copy 2026-12-03).md".to_string(), true)]);
    }

    #[test]
    fn a_title_from_the_first_heading_counts_as_declared() {
        let mut a = page("About.md", None, None);
        let mut b = page("About 2.md", None, None);
        a.content = "# Who we are\n\nOne.".into();
        b.content = "# Who we are\n\nTwo.".into();
        assert_eq!(held(&[a, b]), [("About 2.md".to_string(), true)]);
    }
}
