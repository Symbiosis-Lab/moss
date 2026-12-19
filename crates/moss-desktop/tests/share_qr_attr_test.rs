//! `data-share-qr` — the page tells the reader's share card which QR code is
//! its own, instead of the card recomputing the filename from `location`.
//!
//! The invariant is a two-way one, and it needs a real build to check because
//! the two halves are written by different modules in different passes:
//!
//! - every attribute names a file the build actually emitted, and
//! - every emitted code is claimed by a page.
//!
//! Either half alone fails silently. A stale attribute 404s and the card just
//! has an empty corner; an orphan file is a code nobody scans. Both shipped:
//! one site served fourteen codes for the wrong pages, and every folder note on
//! another had no code at all.
//!
//! Which pages qualify is decided in `build/media/qr.rs` and unit-tested there.
//! This file only asserts that the writer and the reader agree.
//!
//! Directory-naming note: the build scan filters dot-prefixed directories, so
//! temp dirs are explicitly named under `target/test-tmp/` (same reason as
//! `share_cover_attr_test.rs`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use moss_build::moss_paths::MossPaths;

const MANIFEST: &str = env!("CARGO_MANIFEST_DIR");

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn named_temp_dir(scope: &str) -> (PathBuf, Cleanup) {
    let base = Path::new(MANIFEST).join("../../target/test-tmp").join(scope);
    fs::create_dir_all(&base).expect("create target/test-tmp base dir");
    let dir = base.join(format!("run-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create named temp dir");
    (dir.clone(), Cleanup(dir))
}

/// The `data-share-qr="…"` value on a page's `<article>`, if any.
fn share_qr(html: &str) -> Option<&str> {
    let i = html.find("data-share-qr=\"")? + "data-share-qr=\"".len();
    let rest = &html[i..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Every `index.html` under `root`, as (url-ish label, contents).
fn all_pages(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read staging dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("html") {
                let label = path
                    .strip_prefix(root)
                    .expect("path under root")
                    .to_string_lossy()
                    .to_string();
                out.push((label, fs::read_to_string(&path).expect("read page")));
            }
        }
    }
    out
}

/// Every emitted `qr/**/*.svg`, as a root-relative served path (`/qr/x.svg`).
fn all_codes(root: &Path) -> HashSet<String> {
    let mut out = HashSet::new();
    let qr_root = root.join("qr");
    if !qr_root.exists() {
        return out;
    }
    let mut stack = vec![qr_root];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read qr dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
            } else {
                // `/`-separated on every platform: these are compared against
                // URLs the build emits into HTML, which always use `/`.
                out.insert(format!(
                    "/{}",
                    path.strip_prefix(root)
                        .expect("path under root")
                        .to_string_lossy()
                        .replace('\\', "/")
                ));
            }
        }
    }
    out
}

#[test]
fn every_page_names_a_code_that_exists_and_every_code_is_named() {
    let (dir, _cleanup) = named_temp_dir("share-qr");

    // A deployed site: an unpublished one has no real URL to encode, so it
    // correctly emits no codes at all and this test would prove nothing.
    // SAFETY: single-test binary, no other thread reads the environment.
    unsafe { std::env::set_var("MOSS_SITE_URL", "https://qr.test") };

    // Share, and the QR codes it carries, ship only when the site turns them on.
    fs::create_dir_all(dir.join(".moss")).expect("mkdir .moss");
    fs::write(dir.join(".moss/config.toml"), "[site]\nselection_tools = true\n").expect("write config.toml");
    fs::write(dir.join("index.md"), "---\ntitle: Test Site\n---\n# Test Site\n")
        .expect("write index.md");
    fs::write(
        dir.join("leaf.md"),
        "---\ndate: 2026-01-01\ntitle: A Leaf\n---\nBody.\n",
    )
    .expect("write leaf.md");

    // A folder note: a full article that happens to live at a folder's URL.
    // This is a shape that must not be skipped.
    fs::create_dir_all(dir.join("essays")).expect("mkdir essays");
    fs::write(
        dir.join("essays/essays.md"),
        "---\ndate: 2026-01-02\ntitle: Essays\n---\nA folder note with a body.\n",
    )
    .expect("write essays/essays.md");
    fs::write(
        dir.join("essays/inside.md"),
        "---\ndate: 2026-01-03\ntitle: Inside\n---\nBody.\n",
    )
    .expect("write essays/inside.md");

    // A draft is not public, so it gets no code — and must not claim one.
    fs::write(
        dir.join("secret.md"),
        "---\ndate: 2026-01-04\ntitle: Secret\ndraft: true\n---\nBody.\n",
    )
    .expect("write secret.md");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);
    let site = MossPaths::new(&dir).staging_dir();

    let pages = all_pages(&site);
    let codes = all_codes(&site);
    assert!(!codes.is_empty(), "a deployed site must emit QR codes");

    let mut claimed: HashSet<String> = HashSet::new();
    let mut with_attr = 0;
    for (label, html) in &pages {
        let Some(attr) = share_qr(html) else { continue };
        with_attr += 1;
        assert!(
            codes.contains(attr),
            "{label} names {attr}, which the build never emitted"
        );
        claimed.insert(attr.to_string());
    }

    assert!(
        with_attr >= 3,
        "expected the homepage, the leaf and the folder note to carry the \
         attribute; only {with_attr} page(s) did"
    );

    let orphans: Vec<_> = codes.difference(&claimed).collect();
    assert!(
        orphans.is_empty(),
        "these codes were emitted but no page claims them: {orphans:?}"
    );

    // The folder note is the regression: a full article at a folder's URL.
    let folder_note = pages
        .iter()
        .find(|(label, _)| label.starts_with("essays") && label.ends_with("index.html"))
        .map(|(_, html)| html)
        .expect("essays/index.html must be built");
    assert_eq!(
        share_qr(folder_note),
        Some("/qr/essays.svg"),
        "a folder note gets a code like any other article"
    );

    // A draft renders (unlisted) but is not public, so it has no code.
    if let Some((_, draft)) = pages.iter().find(|(label, _)| label.starts_with("secret")) {
        assert_eq!(share_qr(draft), None, "a draft must not carry a QR code");
    }
}
