//! Email drafts — the compose surface persisted as a markdown file, decoupled
//! from the post. Stored at `.moss/data/email/drafts/<article-id>` (mirroring
//! the article's relative path). Frontmatter carries subject/preview/seeded_from;
//! the email body is the markdown. Lives under `.moss/data/` so it is never
//! published; the file watcher excludes `data/email/drafts/` so auto-saves do
//! not trigger rebuilds (see `build/watch.rs`).
//!
//! READ uses moss-core's proven frontmatter parser (CRLF-normalised, robust
//! delimiter handling, byte-exact body) so an externally-mangled draft never
//! corrupts the body. WRITE emits a clean `---\n<yaml>\n---\n<body>` form (moss
//! owns the file, so the format is controlled).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_yaml::Value as YamlValue;

use crate::email::storage;
use moss_build::moss_paths::MossPaths;

/// What the frontend sees. The on-disk format is markdown (see module doc).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Draft {
    pub subject: String,
    pub preview: String,
    pub body: String,
    /// SHA-256 hex of the seed body at draft creation (drift detection).
    pub seeded_from: String,
    /// Subscribers the author unticked in the composer: addresses to leave out
    /// of the send. Old draft files have none.
    #[serde(default)]
    pub left_out: Vec<String>,
}

/// A draft as the composer opens it.
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct OpenedDraft {
    #[serde(flatten)]
    pub draft: Draft,
    /// The post is for members only, and the draft may still have text below
    /// its members line.
    pub may_hold_members_text: bool,
}

/// Frontmatter half of the draft markdown file (write side only).
#[derive(Debug, Default, Serialize, Deserialize)]
struct DraftMeta {
    #[serde(default)]
    subject: String,
    #[serde(default)]
    preview: String,
    #[serde(default)]
    seeded_from: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    left_out: Vec<String>,
}

fn drafts_dir(project_path: &str) -> PathBuf {
    MossPaths::from_project_str(project_path)
        .data_dir()
        .join("email")
        .join("drafts")
}

/// `.moss/data/email/drafts/<article-id>`. None if `article_id` is unsafe
/// (empty / absolute / contains a `..` segment).
fn draft_path(project_path: &str, article_id: &str) -> Option<PathBuf> {
    if article_id.is_empty()
        || article_id.starts_with('/')
        || article_id.starts_with('\\')
        || article_id.split(['/', '\\']).any(|seg| seg == "..")
    {
        return None;
    }
    Some(drafts_dir(project_path).join(article_id))
}

fn field(fm: &HashMap<String, YamlValue>, k: &str) -> String {
    fm.get(k)
        .and_then(moss_core::frontmatter::value_as_string)
        .unwrap_or_default()
}

fn parse_draft(content: &str) -> Draft {
    let doc = moss_core::frontmatter::parse(content);
    let subject = field(&doc.frontmatter, "subject");
    let preview = field(&doc.frontmatter, "preview");
    let seeded_from = field(&doc.frontmatter, "seeded_from");
    let left_out = match doc.frontmatter.get("left_out") {
        Some(YamlValue::Sequence(items)) => items
            .iter()
            .filter_map(moss_core::frontmatter::value_as_string)
            .collect(),
        _ => Vec::new(),
    };
    Draft { subject, preview, seeded_from, left_out, body: doc.body }
}

fn serialize_draft(d: &Draft) -> String {
    // Strip stray C0/C1 control chars from every frontmatter string field
    // before serializing — same write-boundary defense-in-depth as
    // `moss_core::frontmatter::serialize` (macOS Tauri multiwebview arrow-key
    // bug, https://github.com/tauri-apps/tauri/issues/10194). This writer goes through `serde_yaml`
    // directly rather than `moss_core::frontmatter::serialize`, so it needs
    // its own strip.
    let meta = DraftMeta {
        subject: moss_core::frontmatter::strip_control_chars_str(&d.subject),
        preview: moss_core::frontmatter::strip_control_chars_str(&d.preview),
        seeded_from: moss_core::frontmatter::strip_control_chars_str(&d.seeded_from),
        left_out: d
            .left_out
            .iter()
            .map(|a| moss_core::frontmatter::strip_control_chars_str(a))
            .collect(),
    };
    // serde_yaml::to_string already ends with a newline.
    let yaml = serde_yaml::to_string(&meta).unwrap_or_default();
    format!("---\n{yaml}---\n{}", d.body)
}

pub fn read(project_path: &str, article_id: &str) -> Option<Draft> {
    let p = draft_path(project_path, article_id)?;
    let content = std::fs::read_to_string(&p).ok()?;
    Some(parse_draft(&content))
}

/// Whether a draft file exists for this article (the `has-draft` lamp input).
pub fn exists(project_path: &str, article_id: &str) -> bool {
    draft_path(project_path, article_id)
        .map(|p| p.exists())
        .unwrap_or(false)
}

pub fn write(project_path: &str, article_id: &str, draft: &Draft) -> Result<(), String> {
    let p = draft_path(project_path, article_id).ok_or("invalid article id")?;
    storage::atomic_write(&p, &serialize_draft(draft)).map_err(|e| e.to_string())
}

pub fn delete(project_path: &str, article_id: &str) -> Result<(), String> {
    let p = match draft_path(project_path, article_id) {
        Some(p) => p,
        None => return Ok(()),
    };
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn d(subject: &str, body: &str) -> Draft {
        Draft {
            subject: subject.into(),
            preview: "a preview".into(),
            body: body.into(),
            seeded_from: "abc123".into(),
            left_out: vec![],
        }
    }

    fn proj() -> TempDir {
        TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap()
    }

    #[test]
    fn roundtrip_preserves_body_and_meta() {
        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        let draft = d("Hi there", "line1\n\nline2\n");
        write(p, "posts/foo.md", &draft).unwrap();
        let got = read(p, "posts/foo.md").unwrap();
        assert_eq!(got.subject, "Hi there");
        assert_eq!(got.preview, "a preview");
        assert_eq!(got.seeded_from, "abc123");
        assert_eq!(got.body, "line1\n\nline2\n");
    }

    #[test]
    fn left_out_roundtrips_and_old_drafts_parse_with_none() {
        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        let mut draft = d("S", "body\n");
        draft.left_out = vec!["a@x.com".into(), "b@y.org".into()];
        write(p, "new.md", &draft).unwrap();
        assert_eq!(read(p, "new.md").unwrap().left_out, ["a@x.com", "b@y.org"]);

        // A draft written before the field existed, and an empty list on disk.
        let dir = tmp.path().join(".moss/data/email/drafts");
        std::fs::write(dir.join("old.md"), "---\nsubject: S\npreview: P\nseeded_from: h\n---\nbody\n").unwrap();
        assert!(read(p, "old.md").unwrap().left_out.is_empty());
        write(p, "none.md", &d("S", "B")).unwrap();
        let raw = std::fs::read_to_string(dir.join("none.md")).unwrap();
        assert!(!raw.contains("left_out"), "empty list is not written; got:\n{raw}");
    }

    #[test]
    fn path_mirrors_article_path() {
        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        write(p, "en/2026/post.md", &d("S", "B")).unwrap();
        assert!(tmp
            .path()
            .join(".moss/data/email/drafts/en/2026/post.md")
            .exists());
    }

    #[test]
    fn rejects_unsafe_article_ids() {
        assert!(draft_path("/proj", "../escape.md").is_none());
        assert!(draft_path("/proj", "/abs.md").is_none());
        assert!(draft_path("/proj", "a/../../b.md").is_none());
        assert!(draft_path("/proj", "ok/post.md").is_some());
    }

    #[test]
    fn body_may_contain_horizontal_rule() {
        // A body with its own `---` line must survive the round-trip — the closing
        // frontmatter delimiter is the first `---` after the YAML, before the body.
        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        let body = "intro\n\n---\n\nmore body\n";
        write(p, "hr.md", &d("S", body)).unwrap();
        assert_eq!(read(p, "hr.md").unwrap().body, body);
    }

    #[test]
    fn read_tolerates_crlf_and_trailing_whitespace() {
        // moss-core's parser normalises CRLF and trims the closing delimiter line —
        // a draft mangled by git autocrlf / an external editor still parses.
        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        let dir = tmp.path().join(".moss/data/email/drafts");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("messy.md"),
            "---\r\nsubject: Win\r\npreview: P\r\nseeded_from: h\r\n---  \r\nthe body\r\n",
        )
        .unwrap();
        let got = read(p, "messy.md").unwrap();
        assert_eq!(got.subject, "Win");
        assert_eq!(got.preview, "P");
        assert_eq!(got.seeded_from, "h");
        assert!(got.body.contains("the body"));
    }

    #[test]
    fn exists_tracks_the_draft_file() {
        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        assert!(!exists(p, "posts/foo.md"));
        write(p, "posts/foo.md", &d("S", "B")).unwrap();
        assert!(exists(p, "posts/foo.md"));
        delete(p, "posts/foo.md").unwrap();
        assert!(!exists(p, "posts/foo.md"));
        assert!(!exists(p, "../escape.md")); // unsafe id -> false, never panics
    }

    #[test]
    fn delete_is_idempotent() {
        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        delete(p, "missing.md").unwrap();
        write(p, "x.md", &d("S", "B")).unwrap();
        delete(p, "x.md").unwrap();
        assert!(read(p, "x.md").is_none());
    }

    #[test]
    fn draft_ops_never_touch_the_article_path() {
        // Foundation of the byte-unchanged-article guarantee: draft writes/deletes
        // live under .moss/data/email/drafts/, never the article at the project root.
        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        std::fs::create_dir_all(tmp.path().join("posts")).unwrap();
        let article = tmp.path().join("posts/foo.md");
        std::fs::write(&article, "ORIGINAL ARTICLE\n").unwrap();
        write(p, "posts/foo.md", &d("Email subject", "a different email body")).unwrap();
        delete(p, "posts/foo.md").unwrap();
        assert_eq!(std::fs::read_to_string(&article).unwrap(), "ORIGINAL ARTICLE\n");
    }

    #[test]
    fn serialize_draft_strips_stray_control_chars_from_subject_and_preview() {
        // Regression test mirroring moss_core::frontmatter's write-boundary
        // strip (macOS Tauri multiwebview arrow-key bug, https://github.com/tauri-apps/tauri/issues/10194):
        // `serialize_draft` bypasses moss_core::frontmatter::serialize (it
        // builds DraftMeta + calls serde_yaml::to_string directly), so it needs
        // its own strip to guarantee a corrupted subject/preview never reaches
        // disk.
        let control = "\u{1D}".repeat(3);
        let draft = Draft {
            subject: format!("Hello{control}"),
            preview: format!("Preview{control}"),
            body: "body text".into(),
            seeded_from: format!("abc{control}123"),
            left_out: vec![],
        };

        let tmp = proj();
        let p = tmp.path().to_str().unwrap();
        write(p, "posts/ctrl.md", &draft).unwrap();

        let raw = std::fs::read_to_string(
            tmp.path().join(".moss/data/email/drafts/posts/ctrl.md"),
        )
        .unwrap();
        assert!(
            !raw.contains('\u{1D}'),
            "control chars must not reach disk; got:\n{raw}"
        );

        let got = read(p, "posts/ctrl.md").unwrap();
        assert_eq!(got.subject, "Hello");
        assert_eq!(got.preview, "Preview");
        assert_eq!(got.seeded_from, "abc123");
    }
}
