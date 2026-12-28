//! Pipeline Correctness Tests
//!
//! These tests verify the observable behavior of the build pipeline.
//! They are designed to survive the pipeline re-architecture:
//! they test input→output mappings, not internal function signatures.
//!
//! ## Test Strategy
//! - Use `build_sync()` (no Tauri runtime needed)
//! - Create temp directories with known input
//! - Assert on output structure and content
//! - All tests must pass before AND after the refactor
//!
//! ## Running
//! ```bash
//! cargo test --test pipeline_correctness
//! ```

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::copy_dir;
use copy_dir::copy_dir_recursive;
use moss_build::moss_paths::MossPaths;

/// Strip staging/ preview annotation attributes from HTML before content assertions.
///
/// staging/ carries `data-source-line`, `data-source-fm`, `data-source-none`, and
/// `data-moss-preview` attributes for editor scroll-sync. These are stripped in the
/// deploy-ready output by the ship phase. Tests that assert on content structure should
/// call this helper so assertions stay portable between staging/ and deploy output.
fn strip_moss_preview_attrs(html: &str) -> String {
    // data-source-line="<number>"
    let re_line = regex::Regex::new(r#" data-source-line="\d+""#).unwrap();
    let s = re_line.replace_all(html, "");
    // data-source-fm="<value>"
    let re_fm = regex::Regex::new(r#" data-source-fm="[^"]*""#).unwrap();
    let s = re_fm.replace_all(&s, "");
    // data-source-none (boolean attribute, no value)
    let re_none = regex::Regex::new(r#" data-source-none"#).unwrap();
    let s = re_none.replace_all(&s, "");
    // data-moss-preview (boolean attribute, no value)
    let re_preview = regex::Regex::new(r#" data-moss-preview"#).unwrap();
    let s = re_preview.replace_all(&s, "");
    // data-source-range="<value>" (used on shortcode/embed container elements)
    let re_range = regex::Regex::new(r#" data-source-range="[^"]*""#).unwrap();
    re_range.replace_all(&s, "").into_owned()
}

/// Get the project root directory (where Cargo.toml is)
fn project_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Get the test fixtures directory
fn fixtures_dir() -> PathBuf {
    project_root().join("../../apps/desktop/tests").join("fixtures")
}

/// Create a unique temp directory for a test.
/// Returns (dir_path, cleanup_guard).
fn create_test_dir(name: &str) -> (PathBuf, impl Drop) {
    let dir = std::env::temp_dir().join(format!(
        "moss_pipeline_test_{}_{}", name, uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&dir).expect("create test dir");

    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    (dir.clone(), Cleanup(dir))
}

/// Copy a fixture's input directory into a temp directory.
fn setup_fixture(fixture_name: &str) -> (PathBuf, impl Drop) {
    let (test_dir, cleanup) = create_test_dir(fixture_name);
    let fixture_input = fixtures_dir().join(fixture_name).join("input");
    copy_dir_recursive(&fixture_input, &test_dir)
        .unwrap_or_else(|e| panic!("copy fixture {}: {}", fixture_name, e));
    (test_dir, cleanup)
}

/// Walk a source folder the way the scanner does (`build/scan/classify.rs`):
/// skip every excluded directory and every OS metadata file. A build writes
/// files the scanner never reads (agent guidance under `.claude/`, Finder's
/// `Icon\r` folder stamp), and the invariants below must not demand output
/// for them.
fn source_walk(root: &Path) -> impl Iterator<Item = walkdir::DirEntry> {
    let root = root.to_path_buf();
    walkdir::WalkDir::new(&root)
        .into_iter()
        .filter_entry(move |e| {
            let name = e.file_name().to_string_lossy();
            if e.file_type().is_dir() {
                e.path() == root || !moss::is_excluded_dir_name(&name)
            } else {
                !moss_build::build::scan::classify::is_os_metadata_file(&name)
            }
        })
        .filter_map(|e| e.ok())
}

/// Collect all file paths under a directory (relative to the directory).
///
/// Relative paths are normalized to `/`-form so set membership and
/// `format!("{}/...", stem)` comparisons are separator-agnostic — on Windows
/// `strip_prefix(...).to_string_lossy()` yields backslash paths that would
/// otherwise never equal the `/`-form expected paths the callers build.
fn collect_files(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    if !dir.exists() {
        return files;
    }
    for entry in walkdir::WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        if entry.file_type().is_file() {
            let rel = entry.path().strip_prefix(dir).unwrap();
            files.push(moss_core::slug::normalize_separators(&rel.to_string_lossy()));
        }
    }
    files.sort();
    files
}

/// Extract the `<article class="container">…</article>` slice of a rendered
/// page that contains `needle`, or `None` if no such article block exists.
///
/// The immersive-mode controls are gated client-side on the iframe's DOM
/// position — `main > article.container > :scope > iframe` — so asserting that
/// an embed marker merely appears *somewhere* on the page is too weak: the
/// iframe must live INSIDE the article container. This walks each
/// `<article class="container"` block (the opening tag may carry extra
/// attributes, e.g. `data-comments`, before its `>`) and returns the first one
/// whose `</article>` is reached only after `needle`.
fn article_container_slice_containing<'a>(html: &'a str, needle: &str) -> Option<&'a str> {
    const OPEN: &str = r#"<article class="container""#;
    const CLOSE: &str = "</article>";
    let mut search_from = 0;
    while let Some(rel_open) = html[search_from..].find(OPEN) {
        let open = search_from + rel_open;
        // End of this article block (first `</article>` after the open tag).
        let close = match html[open..].find(CLOSE) {
            Some(rel_close) => open + rel_close + CLOSE.len(),
            None => return None, // unterminated <article> — malformed output
        };
        let slice = &html[open..close];
        if slice.contains(needle) {
            return Some(slice);
        }
        search_from = close;
    }
    None
}

/// The `<footer>…</footer>` region of a built page, so slot assertions can't
/// accidentally match a link in the article body.
fn footer_slice(html: &str) -> &str {
    let open = html.find("<footer").expect("built page must have a <footer>");
    let close = html[open..].find("</footer>").expect("unterminated <footer>");
    &html[open..open + close]
}

/// Read hashes.json from a built site's .moss directory.
/// Returns the `files` map from SiteHashes (output path → SHA-256 hash).
fn read_hashes(test_dir: &Path) -> HashMap<String, String> {
    let hashes_path = MossPaths::new(&test_dir).hashes();
    if !hashes_path.exists() {
        return HashMap::new();
    }
    let content = fs::read_to_string(&hashes_path).expect("read hashes.json");
    // SiteHashes has { files: {}, sources: {}, video_outputs: [] }
    let value: serde_json::Value = serde_json::from_str(&content).unwrap_or_default();
    match value.get("files") {
        Some(files_val) => {
            serde_json::from_value(files_val.clone()).unwrap_or_default()
        }
        None => HashMap::new(),
    }
}

// ===========================================================================
// Pipeline Correctness: File→Output Mapping
// ===========================================================================

/// Every .md file should produce a corresponding .html in the output.
#[test]
fn test_every_md_produces_html() {
    let (test_dir, _cleanup) = setup_fixture("basic-site");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();

    // basic-site has: index.md, about.md, contact.md
    assert!(site_dir.join("index.html").exists(), "index.md → index.html");
    assert!(site_dir.join("about/index.html").exists(), "about.md → about/index.html");
    assert!(site_dir.join("contact/index.html").exists(), "contact.md → contact/index.html");
}

/// Every folder with content should produce an index.html.
#[test]
fn test_folders_produce_index_html() {
    let (test_dir, _cleanup) = setup_fixture("collection-site");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();

    // collection-site has: index.md, blog/index.md, blog/first-post.md, blog/second-post.md
    assert!(site_dir.join("index.html").exists(), "root index");
    assert!(site_dir.join("blog/index.html").exists(), "blog folder index");
    assert!(site_dir.join("blog/first-post/index.html").exists(), "blog post");
    assert!(site_dir.join("blog/second-post/index.html").exists(), "blog post");
}

/// Deeply nested folders (3 levels) should all produce output.
#[test]
fn test_nested_folders_produce_output() {
    let (test_dir, _cleanup) = setup_fixture("media-site/pipeline-nested");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();

    // Level 0
    assert!(site_dir.join("index.html").exists(), "root index");
    // Level 1
    assert!(site_dir.join("blog/index.html").exists(), "blog index");
    assert!(site_dir.join("docs/index.html").exists(), "docs index");
    // Level 2
    assert!(site_dir.join("docs/guides/getting-started/index.html").exists(),
        "level-2 doc page");
    // Level 3
    assert!(site_dir.join("blog/2024/first-post/index.html").exists(),
        "level-3 blog post");
}

/// Non-markdown static files (CSS) should be present in output.
#[test]
fn test_static_files_present_in_output() {
    let (test_dir, _cleanup) = setup_fixture("media-site/pipeline-assets");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();

    // Generated CSS and JS are emitted with content-hash filenames; verify by prefix scan.
    let has_hashed_css = std::fs::read_dir(site_dir.join("_moss"))
        .map(|entries| entries.flatten().any(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with("style.") && s.ends_with(".css")
        }))
        .unwrap_or(false);
    assert!(has_hashed_css, "generated _moss/style.<hash>.css");
    let has_hashed_theme_js = std::fs::read_dir(site_dir.join("_moss/js"))
        .map(|entries| entries.flatten().any(|e| {
            let n = e.file_name();
            let s = n.to_string_lossy();
            s.starts_with("theme.") && s.ends_with(".js")
        }))
        .unwrap_or(false);
    assert!(has_hashed_theme_js, "generated _moss/js/theme.<hash>.js");
}

// ===========================================================================
// Pipeline Correctness: Caching Behavior
// ===========================================================================

/// Compiling twice should produce identical hashes.json (idempotent).
#[test]
fn test_idempotent_compilation() {
    let (test_dir, _cleanup) = setup_fixture("basic-site");

    // First build
    let result1 = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result1.is_ok(), "first build failed: {:?}", result1);
    let hashes1 = read_hashes(&test_dir);

    // Second build
    let result2 = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result2.is_ok(), "second build failed: {:?}", result2);
    let hashes2 = read_hashes(&test_dir);

    // Hashes should be identical
    assert_eq!(hashes1, hashes2,
        "Compiling twice should produce identical hashes.\nFirst: {:?}\nSecond: {:?}",
        hashes1, hashes2);
}

/// Editing one .md file's body content should change that file's output hash.
/// Note: Navigation is derived from page titles, so changing a title affects
/// all pages. This test changes only body content to isolate the effect.
#[test]
fn test_incremental_rebuild_changes_modified_file() {
    let (test_dir, _cleanup) = setup_fixture("basic-site");

    // First build
    let result1 = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result1.is_ok(), "first build failed: {:?}", result1);
    let hashes1 = read_hashes(&test_dir);

    // Modify about.md body only (keep same title to avoid nav changes)
    let about_path = test_dir.join("about.md");
    let original = fs::read_to_string(&about_path).unwrap_or_default();
    let modified = format!("{}\n\nExtra paragraph added for incremental test.", original);
    fs::write(&about_path, &modified).expect("write about.md");

    // Second build
    let result2 = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result2.is_ok(), "second build failed: {:?}", result2);
    let hashes2 = read_hashes(&test_dir);

    // about/index.html hash should change
    let about_key = hashes1.keys().find(|k| k.contains("about")).cloned();
    if let Some(key) = about_key {
        assert_ne!(hashes1.get(&key), hashes2.get(&key),
            "Modified file's hash should change: {}", key);
    }

    // Static assets (style.css, theme.js) should NOT change
    if let (Some(css1), Some(css2)) = (hashes1.get("style.css"), hashes2.get("style.css")) {
        assert_eq!(css1, css2, "style.css should not change when only content is modified");
    }
}

// ===========================================================================
// Pipeline Correctness: Entry Point Equivalence
// ===========================================================================

/// Empty folder should build successfully (for file watcher use case).
#[test]
fn test_empty_folder_succeeds() {
    let (test_dir, _cleanup) = create_test_dir("empty");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "empty folder should succeed: {:?}", result);

    // Staging is what an unbuilt folder serves, so it must exist even here.
    assert!(MossPaths::new(&test_dir).staging_dir().exists(),
        "staging must exist for an empty folder — it is the serve dir");
}

/// Staging directory persists after build for mtime/size cache optimization.
#[test]
fn test_staging_cleanup() {
    let (test_dir, _cleanup) = setup_fixture("basic-site");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    // staging persists for mtime/size cache optimization on subsequent builds
    assert!(MossPaths::new(&test_dir).staging_dir().exists(),
        "staging should persist after build for incremental cache optimization");
}

/// build and build --no-plugins should produce identical output
/// when no plugins are configured.
#[test]
fn test_no_plugins_produces_same_output() {
    // Use basic-site which has no plugin config
    let (test_dir1, _cleanup1) = setup_fixture("basic-site");
    let (test_dir2, _cleanup2) = setup_fixture("basic-site");

    // Build both
    let result1 = moss::build_sync(&test_dir1.to_string_lossy(), false);
    assert!(result1.is_ok(), "build 1 failed: {:?}", result1);

    let result2 = moss::build_sync(&test_dir2.to_string_lossy(), false);
    assert!(result2.is_ok(), "build 2 failed: {:?}", result2);

    // Compare output file lists
    let files1 = collect_files(&test_dir1.join(".moss/site"));
    let files2 = collect_files(&test_dir2.join(".moss/site"));

    assert_eq!(files1, files2,
        "Two identical compiles should produce the same file list");
}

/// Content added after empty build should build on second run.
#[test]
fn test_content_added_after_empty_build() {
    let (test_dir, _cleanup) = create_test_dir("add-content");

    // Build empty
    let result1 = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result1.is_ok(), "empty build failed: {:?}", result1);

    // Add content
    fs::write(test_dir.join("index.md"), "# Added Later\n\nContent.").unwrap();

    // Clear previous build output to force full rebuild
    let _ = fs::remove_dir_all(MossPaths::new(&test_dir).staging_dir());

    // Rebuild
    let result2 = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result2.is_ok(), "rebuild failed: {:?}", result2);

    // index.html should now exist
    assert!(MossPaths::new(&test_dir).staging_dir().join("index.html").exists(),
        "index.html should exist after adding content and rebuilding");
}

// ===========================================================================
// Pipeline Correctness: Output Content Verification
// ===========================================================================

/// Generated HTML should contain the markdown content.
#[test]
fn test_html_contains_markdown_content() {
    let (test_dir, _cleanup) = setup_fixture("basic-site");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let index_html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html"))
        .expect("read index.html");

    // The markdown heading "# Basic Site Homepage" should appear as <h1>
    assert!(index_html.contains("Basic Site Homepage"),
        "HTML should contain the markdown heading text");
}

/// Generated site should include navigation.
#[test]
fn test_site_has_navigation() {
    let (test_dir, _cleanup) = setup_fixture("basic-site");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let index_html = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html"))
        .expect("read index.html");

    // Should have a <nav> element
    assert!(index_html.contains("<nav"),
        "Generated HTML should include navigation");
}

/// Hashes.json should be written after a successful build.
#[test]
fn test_hashes_json_written() {
    let (test_dir, _cleanup) = setup_fixture("basic-site");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let hashes_path = MossPaths::new(&test_dir).hashes();
    assert!(hashes_path.exists(), "hashes.json should be written after build");

    let hashes = read_hashes(&test_dir);
    assert!(!hashes.is_empty(), "hashes.json should have entries");

    // Should contain index.html entry
    let has_index = hashes.keys().any(|k| k.contains("index.html"));
    assert!(has_index, "hashes.json should contain index.html entry");
}

// ===========================================================================
// Design Invariant Tests
// ===========================================================================

/// INVARIANT: Same input via same pipeline produces identical output.
/// Guards: All entry points share run_pipeline() — deterministic output.
#[test]
fn test_entry_point_output_determinism() {
    let (dir_a, _ca) = setup_fixture("basic-site");
    let (dir_b, _cb) = setup_fixture("basic-site");

    let r1 = moss::build_sync(&dir_a.to_string_lossy(), false);
    let r2 = moss::build_sync(&dir_b.to_string_lossy(), false);
    assert!(r1.is_ok());
    assert!(r2.is_ok());

    let hashes_a = read_hashes(&dir_a);
    let hashes_b = read_hashes(&dir_b);
    assert_eq!(hashes_a, hashes_b,
        "INVARIANT: Same input via same pipeline must produce identical hashes");

    let files_a = collect_files(&dir_a.join(".moss/site"));
    let files_b = collect_files(&dir_b.join(".moss/site"));
    assert_eq!(files_a, files_b,
        "INVARIANT: Same input via same pipeline must produce identical file list");
}

/// INVARIANT: Rebuild with no content changes produces identical hashes.
/// Guards: Watcher's change detection can suppress unnecessary refresh.
#[test]
fn test_no_output_change_detected_on_identical_rebuild() {
    let (test_dir, _cleanup) = setup_fixture("basic-site");

    let r1 = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(r1.is_ok());
    let hashes_before = read_hashes(&test_dir);

    let r2 = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(r2.is_ok());
    let hashes_after = read_hashes(&test_dir);

    assert_eq!(hashes_before, hashes_after,
        "INVARIANT: Identical rebuild must produce identical hashes (watcher suppresses refresh)");
}

/// INVARIANT: Empty folder does not error (file watcher must be able to start).
/// Guards: "zero-content is not an error" design principle.
#[test]
fn test_empty_folder_invariant_not_error() {
    let (test_dir, _cleanup) = create_test_dir("empty_invariant");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(),
        "INVARIANT: Empty folder must succeed, not error. Error: {:?}", result);
    assert!(MossPaths::new(&test_dir).staging_dir().exists(),
        "INVARIANT: Output directory must be created even for empty folder");
}

/// INVARIANT: Every source markdown file has a corresponding output path.
/// Guards: "every file has a corresponding output" design principle.
#[test]
fn test_every_source_file_has_output() {
    let (test_dir, _cleanup) = setup_fixture("media-site/pipeline-nested");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    // Collect source markdown files
    let mut source_mds: Vec<String> = Vec::new();
    for entry in source_walk(&test_dir) {
        let path = entry.path();
        if path.extension().map(|e| e == "md").unwrap_or(false) {
            // Normalize to `/`-form: the expected-path below is built with
            // `/` literals and compared against `collect_files` (also `/`-form).
            let rel = moss_core::slug::normalize_separators(
                &path.strip_prefix(&test_dir).unwrap().to_string_lossy(),
            );
            source_mds.push(rel);
        }
    }

    let site_dir = MossPaths::new(&test_dir).staging_dir();
    let output_files = collect_files(&site_dir);

    // Every .md should produce an index.html in corresponding output path
    for md in &source_mds {
        let stem = md.trim_end_matches(".md");
        let expected = if stem == "index" || stem.ends_with("/index") {
            // index.md → index.html at same level
            format!("{}.html", stem)
        } else {
            // about.md → about/index.html
            format!("{}/index.html", stem)
        };
        assert!(output_files.iter().any(|f| f == &expected),
            "INVARIANT: Source '{}' must have output '{}'. Output files: {:?}",
            md, expected, output_files);
    }
}

// ===========================================================================
// Pipeline Correctness: Source HTML Asset Copying
// ===========================================================================

/// Source HTML files (p5.js sketches, interactive embeds) referenced by iframes
/// must be copied to the output directory as assets. They are NOT generated
/// by the blocking phase — only markdown-derived HTML is generated.
#[test]
fn test_source_html_files_copied_to_output() {
    let (test_dir, _cleanup) = setup_fixture("immersive-site");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();

    // The source HTML file (particle.html) must be copied as an asset
    assert!(
        site_dir.join("interactive/particle.html").exists(),
        "Source HTML file (p5.js sketch) must be copied to output. \
         It is referenced by an iframe in article.md and is NOT generated \
         by the blocking phase."
    );

    // The article page generated from article.md must carry the iframe that
    // references the copied source HTML. (Immersive-mode controls are gated
    // client-side on the iframe's DOM position — `main > article.container >
    // iframe` — so there is no server-emitted body class to assert here.)
    let article_html = fs::read_to_string(
        site_dir.join("interactive/article/index.html"),
    )
    .expect("read generated article HTML");

    assert!(
        article_html.contains("<iframe"),
        "Generated article HTML should embed the local iframe referencing the \
         copied source HTML."
    );

    // Stronger guard matching the comment above: the iframe must land INSIDE
    // `<article class="container">…</article>`, because that DOM position is the
    // sole client-side gate for immersive-mode controls. Existence anywhere on
    // the page is not enough.
    let article_block = article_container_slice_containing(&article_html, "<iframe")
        .unwrap_or_else(|| {
            panic!(
                "iframe must appear inside <article class=\"container\">; \
                 no such article block found. Page HTML:\n{}",
                article_html
            )
        });
    assert!(
        article_block.contains("<iframe"),
        "iframe must be inside <article class=\"container\">, not merely present \
         on the page. Article block:\n{}",
        article_block
    );
}

/// `![[folder/]]` wikiembed of a folder with a source `index.html` resolves
/// to an `<iframe>` via the folder-embed marker pipeline. The page hosting
/// the embed must end up with that iframe as a direct child of
/// `main > article.container` — that DOM position is the sole gate the runtime
/// immersive JS keys on to wrap the iframe with fullscreen + open-in-new-tab
/// controls. (There is no longer a server-emitted body class to assert.)
///
/// Regression test for the bug where folder-form wikiembeds were missed:
/// `MARKER_FOLDER_LIST` resolves late (in `render/blocking.rs`), so any
/// per-document detection that ran before would not see the injected iframe.
#[test]
fn test_folder_wikiembed_emits_article_iframe() {
    let (test_dir, _cleanup) = create_test_dir("folder_wikiembed_immersive");

    // Site root index — required so the test dir is recognised as a site.
    fs::write(test_dir.join("index.md"), "# Folder Wikiembed Site\n").unwrap();

    // Article uses the folder-form wikiembed: `![[my-app/]]`.
    let article_md = "---\n\
        title: Folder Wikiembed\n\
        uid: 11aa22bb\n\
        date: 2026-05-18\n\
        ---\n\n\
        # Folder Wikiembed\n\n\
        Below is a folder-form wikiembed.\n\n\
        ![[my-app/]]\n";
    fs::write(test_dir.join("article.md"), article_md).unwrap();

    // The embed target — a folder with a source index.html, no content doc.
    let app_dir = test_dir.join("my-app");
    fs::create_dir_all(&app_dir).unwrap();
    fs::write(
        app_dir.join("index.html"),
        "<!DOCTYPE html><html><body><h1>Embedded App</h1></body></html>",
    )
    .unwrap();

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();
    let article_html = fs::read_to_string(site_dir.join("article/index.html"))
        .expect("read generated article HTML");

    // Folder-embed marker resolution must inject the iframe. This is the real
    // regression guard: the iframe landing inside `article.container` is what
    // lets the client-side immersive JS find it. Match on `class="moss-embed"`
    // (not the full `<iframe class=` prefix) so a future attribute reorder
    // doesn't break the assertion.
    assert!(
        article_html.contains(r#"class="moss-embed""#),
        "expected folder-form wikiembed to emit a moss-embed iframe; got:\n{}",
        article_html
    );

    // Stronger guard matching the comment above: the moss-embed iframe must land
    // INSIDE `<article class="container">…</article>`. That DOM position
    // (`main > article.container > :scope > iframe`) is the sole gate the runtime
    // immersive JS keys on — emitting the marker anywhere else on the page would
    // pass the existence check but silently break immersive controls.
    let article_block =
        article_container_slice_containing(&article_html, r#"class="moss-embed""#)
            .unwrap_or_else(|| {
                panic!(
                    "moss-embed iframe must appear inside <article class=\"container\">; \
                     no such article block found. Page HTML:\n{}",
                    article_html
                )
            });
    assert!(
        article_block.contains(r#"class="moss-embed""#),
        "moss-embed iframe must be inside <article class=\"container\">, not merely \
         present on the page. Article block:\n{}",
        article_block
    );
}

/// INVARIANT: Every non-content source file (not markdown, not video, not doc)
/// must appear at its relative path in the output directory. This catches
/// regressions where new file types are accidentally excluded from copying.
#[test]
fn test_non_content_source_files_appear_in_output() {
    let (test_dir, _cleanup) = setup_fixture("immersive-site");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();

    // Extensions that are transformed (not copied as-is)
    let content_exts = [
        "md", "markdown", "mdown", "mkd",          // markdown → HTML
        "mov", "mp4", "webm", "avi", "mkv",        // video → converted
        "pages", "docx", "doc",                      // docs → HTML
    ];

    // Walk source directory, collecting non-content files
    let mut missing = Vec::new();
    for entry in source_walk(&test_dir) {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        // Skip content types that are transformed, not copied
        if content_exts.contains(&ext.as_str()) {
            continue;
        }

        let rel = path.strip_prefix(&test_dir).unwrap();
        let check_path = site_dir.join(rel);
        if !check_path.exists() {
            missing.push(moss_core::slug::normalize_separators(&rel.to_string_lossy()));
        }
    }

    assert!(
        missing.is_empty(),
        "INVARIANT: All non-content source files must appear in output. \
         Missing files: {:?}",
        missing
    );
}

// ===========================================================================
// Title simplification: stop injecting article-title H1
// ===========================================================================
// Spec: article titles come from the body H1, not an injected title.
//
// Before: article pages auto-emit <h1 class="article-title">{title}</h1>
// above content.
// After: the body H1 (if any) is the only visible heading. Frontmatter
// title becomes a chrome-only label (<title>, nav, RSS, meta).

/// Build a minimal article fixture with given source, return the article's
/// rendered HTML from .moss/build.nosync/staging/<slug>/index.html (or index.html at root).
fn compile_minimal_article(name: &str, markdown: &str, out_rel: &str) -> String {
    compile_minimal_article_named(name, markdown, out_rel, "article.md")
}

/// Like `compile_minimal_article` but with a custom filename for the article
/// file under test. Lets tests assert filename-vs-title behavior.
fn compile_minimal_article_named(
    name: &str,
    markdown: &str,
    out_rel: &str,
    article_filename: &str,
) -> String {
    let (test_dir, _cleanup) = create_test_dir(name);
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\nHome page.\n")
        .expect("write index.md");
    fs::write(test_dir.join(article_filename), markdown).expect("write article file");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();
    let out_path = site_dir.join(out_rel);
    assert!(out_path.exists(), "expected output file missing: {:?}", out_path);

    // Strip data-source-* annotation attributes that staging/ carries for preview
    // scroll sync. Content assertions should not be sensitive to these debug
    // attributes (they are stripped in the deploy-ready output by ship_phase).
    let raw = fs::read_to_string(&out_path).expect("read output html");
    strip_moss_preview_attrs(&raw)
}

/// Strict-title contract: moss always injects an
/// `<h1 class="moss-article-title">` derived from frontmatter `title:` (or
/// title-cased filename if absent). When the resolved title matches a
/// leading body H1, that body H1 is deduplicated.
///
/// Spec: strict title contract.
#[test]
fn test_article_no_longer_injects_article_title_h1() {
    let html = compile_minimal_article(
        "title-simplification-body-h1",
        "---\ntitle: Hello\n---\n# Hello\n\nbody text\n",
        "article/index.html",
    );
    // The article's own body H1 is what renders; moss injects no title H1.
    assert!(
        !html.contains(r#"class="moss-article-title""#),
        "moss must not inject a moss-article-title H1; found:\n{}",
        html
    );
    assert!(
        html.contains(r#"<h1 id="hello">Hello</h1>"#),
        "the body H1 must render; found:\n{}",
        html
    );
}

/// Auto-H1 injection: an article with no body
/// H1 gets an `<h1 class="moss-article-title">` injected from the frontmatter
/// title (or title-cased filename), restoring the Obsidian/Notion mental
/// model. The frontmatter label still drives the <title> tag.
///
/// An article without a body H1 gets the title injected.
#[test]
fn test_article_without_body_h1_injects_title_h1() {
    let html = compile_minimal_article(
        "title-simplification-no-h1",
        "---\ntitle: Hello\n---\nbody text with no heading\n",
        "article/index.html",
    );
    // Auto-injected article-title H1 should be present (derived from
    // frontmatter title:).
    assert!(
        html.contains(r#"class="moss-article-title""#),
        "auto-injected article-title H1 missing when body has no H1; found:\n{}",
        html
    );
    // And the <title> tag still shows the label.
    assert!(
        html.contains("<title>Hello"),
        "<title> tag missing label; HTML:\n{}",
        html
    );
}

#[test]
fn test_article_with_body_h1_only_preserves_heading() {
    // Page with body H1 but no frontmatter title. Before fix: H1 stripped,
    // no heading visible. After fix: H1 remains in body as the visible heading.
    let html = compile_minimal_article(
        "title-simplification-h1-only",
        "# Hello\n\nbody text",
        "article/index.html",
    );
    // Level-1 headings never carry the `#` permalink anchor:
    // a title is not a section a reader deep-links into.
    assert!(
        html.contains(r#"<h1 id="hello">Hello</h1>"#),
        "body H1 should survive when there is no frontmatter title; got:\n{}",
        html
    );
    assert!(
        !html.contains(r#"class="article-title""#),
        "no article-title class should appear; got:\n{}",
        html
    );
}

// ===========================================================================
// Title consolidation: title: drives both H1 + chrome
// ===========================================================================

#[test]
fn test_title_frontmatter_drives_chrome_label() {
    let html = compile_minimal_article(
        "title-chrome",
        "---\ntitle: Custom Heading\n---\n\nBody.\n",
        "article/index.html",
    );
    assert!(
        html.contains("<title>Custom Heading"),
        "<title> should use frontmatter.title; got:\n{}",
        html
    );
    assert!(
        html.contains(r#"<meta property="og:title" content="Custom Heading">"#),
        "og:title should use frontmatter.title; got:\n{}",
        html
    );
}

#[test]
fn test_dedup_strips_body_h1_matching_title() {
    let html = compile_minimal_article(
        "dedup-title",
        "---\ntitle: Foo\n---\n\n# Foo\n\nContent\n",
        "article/index.html",
    );
    let count = html.matches(r#"<h1 id="foo">Foo</h1>"#).count();
    assert_eq!(
        count, 1,
        "expected exactly one Foo h1 after dedup; got {}: {}",
        count, html
    );
    assert!(!html.contains("moss-article-title"), "no injected title H1; got: {}", html);
}

#[test]
fn test_empty_title_string_suppresses_h1() {
    let html = compile_minimal_article(
        "empty-title",
        "---\ntitle: \"\"\n---\n\nBody.\n",
        "article/index.html",
    );
    assert!(
        !html.contains(r#"class="moss-article-title""#),
        "title: \"\" should suppress the auto-injected H1; got:\n{}",
        html
    );
    // Chrome falls back to filename so <title></title> doesn't ship.
    assert!(
        html.contains("<title>article"),
        "chrome should fall back to filename for empty title; got:\n{}",
        html
    );
}

#[test]
fn test_hero_at_top_suppresses_h1() {
    let html = compile_minimal_article(
        "hero-top",
        "---\ntitle: Custom\n---\n\n:::hero\n# Custom\n:::\n\nBody.\n",
        "article/index.html",
    );
    assert!(
        !html.contains(r#"class="moss-article-title">Custom"#),
        "hero at top should suppress the auto H1 even with title set; got:\n{}",
        html
    );
}

#[test]
fn test_image_only_hero_at_top_does_not_suppress_h1() {
    // The companion case, and the one that shipped broken: an empty hero draws
    // only its image and never reads `title:`, so suppressing here loses the
    // title outright. See `hero_at_top_owns_title` in moss-core.
    let html = compile_minimal_article(
        "hero-cover",
        "---\ntitle: Custom\n---\n\n:::hero {image=cover.jpg}\n:::\n\nBody.\n",
        "article/index.html",
    );
    assert!(
        html.contains(r#"class="moss-article-title""#) && html.contains("Custom"),
        "an image-only hero renders no title, so moss must inject one; got:\n{}",
        html
    );
}

#[test]
fn test_missing_title_falls_back_to_filename() {
    let html = compile_minimal_article_named(
        "filename-fallback",
        "---\n---\n\nBody.\n",
        "my-post/index.html",
        "my-post.md",
    );
    assert!(
        html.contains(r#"<h1 class="moss-article-title">my post</h1>"#),
        "filename should drive H1 when title: is missing; got:\n{}",
        html
    );
}

/// Per Obsidian-match: an authored body `# H1` is content
/// and stays verbatim, even when it matches the chrome `title:`. The chrome
/// `<title>` is sourced from frontmatter/filename only; body H1 is never the
/// title source and is never deduped against it.
#[test]
fn test_homepage_preserves_body_h1_matching_title() {
    use std::fs;
    let (test_dir, _cleanup) = create_test_dir("homepage-h1-preserved");
    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: 週報\n---\n\n# 週報\n\nWelcome.\n",
    ).expect("write index.md");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let raw = fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html"))
        .expect("read homepage");
    // Strip staging/ preview annotation attributes (data-source-line, data-source-fm,
    // data-source-none) before content assertions — ship_phase strips these for
    // deploy-ready output; tests must not be sensitive to them.
    let html = strip_moss_preview_attrs(&raw);

    // The auto-injected article-title H1 must NOT appear on index pages.
    assert!(
        !html.contains(r#"class="moss-article-title""#),
        "homepage should not have moss-article-title; got:\n{}",
        html
    );
    // The body's `# 週報` is preserved verbatim (Obsidian-match). The
    // permalink anchor appends after the text but before
    // `</h1>`, so match the heading opening + text run rather than the
    // exact tail.
    assert!(
        html.contains(r#"<h1 id="週報">週報"#),
        "body H1 must be preserved verbatim per Obsidian-match; got:\n{}",
        html
    );
}

// ===========================================================================
// Chrome surface invariant: <title>, og:title, JSON-LD headline are plain text
// ===========================================================================
// A title derived from a body H1 would carry rendered inline markup that chrome
// would have to strip. Strict contract:
// title is `frontmatter.title` (plain string) or filename (plain string), so
// there is no path for rendered markdown markup to enter chrome.
//
// This test now guards the simpler post-contract invariant: when a frontmatter
// title contains markdown-like characters, chrome surfaces emit them verbatim
// without rendering to <em>/<strong>.
//
// Spec: strict title contract.

#[test]
fn test_chrome_emits_plain_text_for_h1_derived_titles() {
    // Frontmatter title contains asterisks. The strict contract takes the
    // title as a literal string — no markdown rendering on title fields.
    let html = compile_minimal_article(
        "title-simplification-chrome-label",
        "---\ntitle: \"*Italic* Title\"\n---\n\nbody\n",
        "article/index.html",
    );

    // <title> tag should show the frontmatter title verbatim, no <em> markup.
    let title_open = html.find("<title>").expect("HTML missing <title> tag");
    let title_close = html[title_open..].find("</title>").expect("HTML missing </title>");
    let title_region = &html[title_open..title_open + title_close + 8];
    assert!(
        title_region.contains("*Italic* Title"),
        "<title> tag should show frontmatter title verbatim; got:\n{}",
        title_region
    );
    assert!(
        !title_region.contains("<em>") && !title_region.contains("&lt;em&gt;"),
        "<title> tag should not contain rendered markup; got:\n{}",
        title_region
    );

    // og:title must not contain rendered markup either.
    if let Some(og_idx) = html.find(r#"property="og:title""#) {
        // Find the enclosing <meta ...> tag.
        let tag_start = html[..og_idx].rfind('<').expect("meta tag start");
        let tag_end = og_idx + html[og_idx..].find('>').expect("meta tag end") + 1;
        let og_tag = &html[tag_start..tag_end];
        assert!(
            !og_tag.contains("<em>") && !og_tag.contains("&lt;em&gt;"),
            "og:title leaked rendered markup: {}",
            og_tag
        );
        assert!(
            og_tag.contains("*Italic* Title"),
            "og:title should contain frontmatter title verbatim; got: {}",
            og_tag
        );
    }

    // JSON-LD headline must not leak rendered markup either.
    if let Some(h_idx) = html.find(r#""headline":"#) {
        let line_end = h_idx + html[h_idx..].find('\n').unwrap_or(100);
        let headline_line = &html[h_idx..line_end.min(html.len())];
        assert!(
            !headline_line.contains("<em>") && !headline_line.contains("&lt;em&gt;"),
            "JSON-LD headline leaked rendered markup: {}",
            headline_line
        );
    }
}

// ===========================================================================
// Folder-cover: renders a single moss-folder-title h1
// ===========================================================================
// Spec: folder H1 consolidation.
//
// Folder index pages with `cover:` render `<h1 class="moss-folder-title">`
// inside `.moss-collection-cover-body` (replaces the prior plain-text
// `<span class="moss-cover-label">`). The pipeline-time index-page dedup
// strips a leading body H1 matching the resolved title, so an author
// writing `# Foo` in `foo/foo.md` body sees one h1, not two.

/// Build a minimal folder-index fixture with a cover image, return the
/// folder index HTML at `.moss/build.nosync/staging/<folder>/index.html`.
fn compile_minimal_folder_index(folder: &str, files: &[(&str, &str)]) -> String {
    let (test_dir, _cleanup) = create_test_dir(&format!("folder-cover-{}", folder));
    // Root index so there's a valid homepage.
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\nHome.\n")
        .expect("write root index.md");

    let folder_dir = test_dir.join(folder);
    fs::create_dir_all(&folder_dir).expect("create folder dir");
    for (name, content) in files {
        fs::write(folder_dir.join(name), *content).expect("write folder file");
    }
    // Placeholder cover image so the path resolves.
    fs::write(folder_dir.join("hero.jpg"), [0u8; 1]).expect("write hero.jpg");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let out_path = MossPaths::new(&test_dir).staging_dir().join(folder).join("index.html");
    assert!(out_path.exists(), "expected folder index missing: {:?}", out_path);
    fs::read_to_string(&out_path).expect("read folder index html")
}

#[test]
#[test]
fn folder_index_with_an_overlay_hero_renders_exactly_one_title() {
    // A folder note that opens with a hero carrying its own heading must not get
    // BOTH that heading and an injected `moss-folder-title` — two titles stacked
    // on every index that adopts a full-bleed cover. The
    // article path asks "does a hero already own the title slot?"; the folder
    // path must ask it too.
    let html = compile_minimal_folder_index(
        "recipes",
        &[
            (
                "index.md",
                "---\ntitle: Recipes\n---\n\n:::hero {image=hero.jpg}\n# Recipes\n:::\n\nWelcome.",
            ),
            ("bread.md", "---\ntitle: Bread\n---\n\nrecipe body"),
        ],
    );
    assert_eq!(
        html.matches(r#"class="moss-folder-title""#).count(),
        0,
        "the hero already shows the title, so moss must not inject one; got:\n{}",
        html
    );
}

#[test]
fn folder_index_with_an_image_only_hero_still_renders_its_title() {
    // And the other side of the same rule: an empty hero draws only its image,
    // so the folder keeps its own title. Without this pair the fix above could
    // be "satisfied" by suppressing the folder title for every hero.
    let html = compile_minimal_folder_index(
        "recipes",
        &[
            (
                "index.md",
                "---\ntitle: Recipes\n---\n\n:::hero {image=hero.jpg}\n:::\n\nWelcome.",
            ),
            ("bread.md", "---\ntitle: Bread\n---\n\nrecipe body"),
        ],
    );
    assert_eq!(
        html.matches(r#"class="moss-folder-title""#).count(),
        1,
        "an empty hero renders no title, so the folder keeps its own; got:\n{}",
        html
    );
}

fn test_folder_cover_renders_moss_folder_title_h1() {
    let html = compile_minimal_folder_index(
        "recipes",
        &[
            ("index.md", "---\ntitle: Recipes\ncover: hero.jpg\n---\n\nWelcome to recipes."),
            ("bread.md", "---\ntitle: Bread\n---\n# Bread\n\nrecipe body"),
        ],
    );
    // Folder-index pages with cover render a single <h1 class="moss-folder-title">
    // inside the cover body. The article-title class never appears on index pages.
    assert!(
        !html.contains(r#"class="article-title""#),
        "cover body should not inject article-title H1; got:\n{}", html
    );
    assert!(
        !html.contains(r#"class="moss-cover-label""#),
        "moss-cover-label span is replaced by moss-folder-title h1; got:\n{}", html
    );
    // Read from staging/, which carries the editor-preview source annotations
    // (see the module header). The heading names the field it came from, so a
    // click on it in the preview reaches the `title` chip.
    assert!(
        html.contains(r#"<h1 class="moss-folder-title" data-source-fm="title">Recipes</h1>"#),
        "expected moss-folder-title h1 with label text; got:\n{}", html
    );
}

#[test]
fn test_folder_cover_preserves_body_h1_matching_title() {
    // Folder-h1 consolidation: the cover renders one
    // `<h1 class="moss-folder-title">` from the chrome label. Per
    // Obsidian-match: a body `# H1` is content and
    // stays verbatim, even when its text matches the folder title — the
    // pipeline-time dedup was removed because it deleted authored content.
    let html = compile_minimal_folder_index(
        "recipes",
        &[
            ("index.md", "---\ntitle: Recipes\ncover: hero.jpg\n---\n# Recipes\n\nWelcome."),
            ("bread.md", "---\ntitle: Bread\n---\n# Bread\n\nrecipe body"),
        ],
    );
    // Exactly one moss-folder-title h1 (the cover one). The body H1 has no
    // special class and is not counted here.
    assert_eq!(
        html.matches(r#"class="moss-folder-title""#).count(),
        1,
        "expected exactly one moss-folder-title h1; got:\n{}", html
    );
    // The authored body `# Recipes` is preserved verbatim (Obsidian-match).
    // Level-1 headings never carry the `#` permalink anchor,
    // so the exact tail is `</h1>` with no anchor in between;
    // staging/ still carries the preview scroll-sync attribute this helper
    // doesn't strip.
    assert!(
        html.contains(r#"<h1 id="recipes" data-source-line="1">Recipes</h1>"#),
        "body H1 must be preserved verbatim per Obsidian-match; got:\n{}", html
    );
    // The legacy moss-cover-label class is gone (consolidated into moss-folder-title).
    assert!(
        !html.contains(r#"class="moss-cover-label""#),
        "moss-cover-label class is replaced by moss-folder-title h1; got:\n{}", html
    );
    // No article-title class (auto-injection still excluded for index pages).
    assert!(
        !html.contains(r#"class="article-title""#),
        "article-title class should not appear on index pages; got:\n{}", html
    );
}

// ===========================================================================
// Non-image wikilink embeds route to synth
// ===========================================================================
//
// Guard the end-to-end path from `![[clip.mp4]]` / `![[doc.pdf]]` /
// `![[song.mp3]]` / `![[widget.html]]` / `![[scene.glb]]` markdown source
// through pulldown-cmark's `ENABLE_WIKILINKS`, the dispatcher closure in
// `pipeline.rs::process_markdown_file`, the `AssetSnapshot` threading
// added with it, and finally `moss_core::render::*::synthesize_*_html`.
//
// `parse_title` was deleted once `format_img_tag` retired the
// `moss:` markdown-title channel — so before the fix, `![[clip.mp4]]`
// rendered as a plain `<a href="clip.mp4">clip</a>` instead of
// `<video src=…>`. The unit tests in `wikilink_dispatch.rs` cover the
// dispatcher in isolation; this test guards the call-site wiring through
// the full pipeline.
//
// We stub the binary assets with zero-byte files. moss's media pipeline
// is robust to empty content for the kinds covered here — pdf / html /
// glb / audio pass through unchanged, and video lands in the scan but
// its synth output ignores `data-thumb-src` / `width` / `height`
// resolution from the empty file (the dispatcher still emits the
// element shape).

#[test]
fn test_wikilink_video_embed_routes_to_synth() {
    let (test_dir, _cleanup) = create_test_dir("wikilink_video");
    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Test\n---\n\n![[clip.mp4]]\n",
    )
    .unwrap();
    // Zero-byte stub — moss's scan + pass-through path is fine with this.
    fs::write(test_dir.join("clip.mp4"), b"").unwrap();

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);
    let html =
        fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        html.contains("<video"),
        "expected <video> tag from synth, got:\n{}",
        html
    );
    assert!(
        html.contains(r#"class="moss-embed moss-embed-video""#),
        "expected synth class, got:\n{}",
        html
    );
    // The dispatcher must NOT degrade to a plain anchor (the bug this guards).
    assert!(
        !html.contains(r#"<a href="clip.mp4""#),
        "wikilink video must not fall back to bare <a>; got:\n{}",
        html
    );
}

#[test]
fn test_wikilink_pdf_embed_routes_to_synth() {
    let (test_dir, _cleanup) = create_test_dir("wikilink_pdf");
    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Test\n---\n\n![[report.pdf]]\n",
    )
    .unwrap();
    fs::write(test_dir.join("report.pdf"), b"%PDF-1.4\n%stub\n").unwrap();

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);
    let html =
        fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        html.contains(r#"<object class="moss-embed""#),
        "expected <object> tag from PDF synth, got:\n{}",
        html
    );
    assert!(
        html.contains(r#"type="application/pdf""#),
        "expected pdf MIME, got:\n{}",
        html
    );
    // PdfRenderer's synth output legitimately contains a `<a
    // href="…pdf">Download …</a>` as the `<object>` inline fallback for
    // browsers that can't render PDFs natively — that's NOT the
    // dispatcher-fallback bug. We assert the `<object>` shape itself: if
    // the dispatcher had short-circuited to plain markdown, no `<object>`
    // would appear at all.
}

#[test]
fn test_wikilink_audio_embed_routes_to_synth() {
    let (test_dir, _cleanup) = create_test_dir("wikilink_audio");
    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Test\n---\n\n![[song.mp3]]\n",
    )
    .unwrap();
    fs::write(test_dir.join("song.mp3"), b"").unwrap();

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);
    let html =
        fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        html.contains(r#"<audio class="moss-embed moss-embed-audio""#),
        "expected <audio> from synth, got:\n{}",
        html
    );
    assert!(
        html.contains(r#"type="audio/mpeg""#),
        "expected mp3 MIME, got:\n{}",
        html
    );
}

#[test]
fn test_wikilink_iframe_embed_routes_to_synth() {
    let (test_dir, _cleanup) = create_test_dir("wikilink_iframe");
    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Test\n---\n\n![[widget.html]]\n",
    )
    .unwrap();
    fs::write(test_dir.join("widget.html"), b"<p>hi</p>").unwrap();

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);
    let html =
        fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        html.contains(r#"<iframe class="moss-embed""#),
        "expected <iframe> from synth, got:\n{}",
        html
    );
    assert!(
        html.contains(r#"loading="lazy""#),
        "expected lazy loading, got:\n{}",
        html
    );
}

#[test]
fn test_wikilink_model_embed_routes_to_synth() {
    let (test_dir, _cleanup) = create_test_dir("wikilink_model");
    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: Test\n---\n\n![[scene.glb]]\n",
    )
    .unwrap();
    fs::write(test_dir.join("scene.glb"), b"").unwrap();

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);
    let html =
        fs::read_to_string(MossPaths::new(&test_dir).staging_dir().join("index.html")).unwrap();
    assert!(
        html.contains(r#"<model-viewer class="moss-embed""#),
        "expected <model-viewer> from synth, got:\n{}",
        html
    );
    assert!(
        html.contains("camera-controls"),
        "expected default model-viewer flags, got:\n{}",
        html
    );
}

// ─── Bilingual (zh-hans site + en/ subfolder) helpers and tests ─────────────

/// Build a minimal bilingual vault: Chinese site default, English content
/// under `en/`, and a Chinese-only footer doc at the root.
///
/// Fixture layout:
///   .moss/config.toml     lang = "zh-hans"
///   index.md              Chinese homepage
///   友链.md                footer: true, lang: zh-hans  (must NOT appear on en/ pages)
///   en/Mira Vale.md       date: 2024-01-15  (date triggers list style → folder count visible)
///   en/writing/index.md   Authored folder index
///   en/writing/post-{1,2,3}.md
fn build_bilingual_site() -> (std::path::PathBuf, impl Drop) {
    let (test_dir, cleanup) = create_test_dir("bilingual_lang");

    fs::create_dir_all(test_dir.join(".moss")).unwrap();
    fs::write(
        test_dir.join(".moss/config.toml"),
        "[site]\nlang = \"zh-hans\"\n",
    )
    .unwrap();

    fs::write(
        test_dir.join("index.md"),
        "---\ntitle: 週報\n---\n\n欢迎。\n",
    )
    .unwrap();

    // Chinese footer-nav doc. Must NOT appear on English pages after the fix.
    fs::write(
        test_dir.join("友链.md"),
        "---\nfooter: true\nlang: zh-hans\nurl: links\n---\n\n一些有趣的站点。\n",
    )
    .unwrap();

    fs::create_dir_all(test_dir.join("en/writing")).unwrap();

    // Date with no body: triggers list style (has_rich=false, any_has_date=true)
    // so the writing/ folder card shows its article count.
    fs::write(
        test_dir.join("en/Mira Vale.md"),
        "---\ntitle: Mira Vale\ndate: 2024-01-15\n---\n",
    )
    .unwrap();

    fs::write(
        test_dir.join("en/writing/index.md"),
        "---\ntitle: Writing\n---\n",
    )
    .unwrap();

    fs::create_dir_all(test_dir.join("en/writing/archive")).unwrap();
    fs::write(
        test_dir.join("en/writing/archive/index.md"),
        "---\ntitle: Archive\n---\n",
    )
    .unwrap();
    for i in 1..=3u8 {
        fs::write(
            test_dir.join(format!("en/writing/archive/old-{i}.md")),
            format!("---\ntitle: Old {i}\ndate: 2023-01-0{i}\n---\n"),
        )
        .unwrap();
    }

    for i in 1..=3u8 {
        fs::write(
            test_dir.join(format!("en/writing/post-{i}.md")),
            format!("---\ntitle: Post {i}\n---\n\nContent.\n"),
        )
        .unwrap();
    }

    (test_dir, cleanup)
}

#[test]
fn test_bilingual_english_page_colophon_uses_english() {
    // Colophon on English pages must say "Published with moss", not "青苔发布".
    let (test_dir, _cleanup) = build_bilingual_site();
    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let en_index = fs::read_to_string(
        MossPaths::new(&test_dir).staging_dir().join("en/index.html"),
    )
    .expect("en/index.html must exist");

    assert!(
        en_index.contains("Published with moss"),
        "English page must show 'Published with moss', got colophon area:\n{}",
        &en_index[en_index.find("colophon").unwrap_or(0)..
            (en_index.find("colophon").unwrap_or(0) + 200).min(en_index.len())]
    );
    assert!(
        !en_index.contains("青苔发布"),
        "English page must NOT show '青苔发布'"
    );
}

#[test]
fn test_bilingual_english_folder_index_uses_english_article_counter() {
    // The archive/ folder card on the English writing/ page must show "3 articles", not "3 篇".
    // (list style is auto-selected because the archive posts have a date and no body)
    let (test_dir, _cleanup) = build_bilingual_site();
    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let en_index = fs::read_to_string(
        MossPaths::new(&test_dir).staging_dir().join("en/writing/index.html"),
    )
    .expect("en/writing/index.html must exist");

    assert!(
        !en_index.contains("篇"),
        "English folder index must NOT contain '篇': found in output"
    );
    assert!(
        en_index.contains("articles"),
        "English folder index must show 'articles' count for writing/ card"
    );
}

#[test]
fn test_bilingual_chinese_footer_doc_hidden_from_english_pages() {
    // 友链.md (footer: true, lang: zh-hans) must not appear as a footer link
    // on English-language pages.
    let (test_dir, _cleanup) = build_bilingual_site();
    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let en_index = fs::read_to_string(
        MossPaths::new(&test_dir).staging_dir().join("en/index.html"),
    )
    .expect("en/index.html must exist");

    // 友链.md uses url: links → renders as /links/
    assert!(
        !en_index.contains(r#"href="/links/"#),
        "English page must NOT show Chinese footer link /links/"
    );
}

// =============================================================================
// Home headings are hidden landmarks; nested folder headings remain visible.
// =============================================================================

/// Helper: set up the bilingual-lang-tree-site fixture in a temp dir.
fn setup_bilingual_lang_tree() -> (std::path::PathBuf, impl Drop) {
    setup_fixture("bilingual-lang-tree-site")
}

/// These fixture bodies supply no h1, so the renderer owns exactly one title.
/// Parse headings rather than matching class text also used by inline scripts.
fn assert_single_folder_heading(html: &str, expected_class: &str, expected_title: &str) {
    let document = scraper::Html::parse_document(html);
    let selector = scraper::Selector::parse("h1").unwrap();
    let headings: Vec<_> = document.select(&selector)
        .map(|heading| (
            heading.value().attr("class").unwrap_or("").to_string(),
            heading.text().collect::<String>(),
        ))
        .collect();
    assert_eq!(
        headings,
        vec![(expected_class.to_string(), expected_title.to_string())],
        "expected one resolved folder heading with the correct visibility"
    );
}

#[test]
fn test_lang_tree_root_home_keeps_hidden_heading() {
    let (test_dir, _cleanup) = setup_bilingual_lang_tree();
    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "bilingual-lang-tree build failed: {:?}", result);

    let zh_home = fs::read_to_string(
        MossPaths::new(&test_dir).staging_dir().join("zh-hans/index.html"),
    )
    .expect("zh-hans/index.html must be built");
    assert_single_folder_heading(
        &zh_home, "moss-folder-title visually-hidden", "我的双语站点",
    );
}

/// A nested section keeps its visible title rather than inheriting home styling.
#[test]
fn test_lang_tree_section_index_keeps_folder_title() {
    let (test_dir, _cleanup) = setup_bilingual_lang_tree();
    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "bilingual-lang-tree build failed: {:?}", result);

    let zh_news = fs::read_to_string(
        MossPaths::new(&test_dir).staging_dir().join("zh-hans/news/index.html"),
    )
    .expect("zh-hans/news/index.html must be built");
    assert_single_folder_heading(&zh_news, "moss-folder-title", "最新消息");
}

#[test]
fn test_lang_tree_en_root_home_keeps_hidden_heading() {
    let (test_dir, _cleanup) = setup_bilingual_lang_tree();
    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "bilingual-lang-tree build failed: {:?}", result);

    let en_home = fs::read_to_string(
        MossPaths::new(&test_dir).staging_dir().join("index.html"),
    )
    .expect("index.html must be built");
    assert_single_folder_heading(
        &en_home, "moss-folder-title visually-hidden", "My Bilingual Site",
    );
}

/// zh-hans/footer.md must NOT generate a standalone page.
/// It must be excluded from pages (slot_only), not appear in nav, and must
/// not produce a zh-hans/footer/index.html output file.
#[test]
fn test_lang_footer_not_a_page() {
    let (test_dir, _cleanup) = setup_bilingual_lang_tree();
    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "bilingual-lang-tree build failed: {:?}", result);

    let staging_dir = MossPaths::new(&test_dir).staging_dir();
    let zh_footer_page = staging_dir.join("zh-hans/footer/index.html");
    assert!(
        !zh_footer_page.exists(),
        "zh-hans/footer.md must not produce a standalone page at \
         zh-hans/footer/index.html (it is a slot-only file)"
    );
}

/// Root footer.md must still NOT generate a standalone page.
/// Regression guard: our changes must not break the existing root footer exclusion.
#[test]
fn test_root_footer_still_not_a_page() {
    let (test_dir, _cleanup) = setup_bilingual_lang_tree();
    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "bilingual-lang-tree build failed: {:?}", result);

    let staging_dir = MossPaths::new(&test_dir).staging_dir();
    let root_footer_page = staging_dir.join("footer/index.html");
    assert!(
        !root_footer_page.exists(),
        "footer.md must not produce a standalone page at footer/index.html"
    );
}

/// A slot file is rendered ONCE and its HTML injected byte-identically into
/// every page at every depth. A URL relative to the slot file's own notional
/// position is therefore wrong on all of them — `footer.md` would be served at
/// `/footer/` if it were a page, so every internal link came out one level up
/// (`../collections/`), which 404s from the root and lands somewhere else again from
/// a nested page. Slot links must be root-absolute.
///
/// Covers both link syntaxes, since both take the same page_map branch: a
/// wikilink and a plain markdown link.
#[test]
fn test_slot_file_links_are_root_absolute_at_every_depth() {
    use std::fs;
    let (test_dir, _cleanup) = create_test_dir("slot-link-depth");
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n")
        .expect("write index.md");
    fs::write(test_dir.join("collections.md"), "---\ntitle: Collections\n---\n\nCollections.\n")
        .expect("write collections.md");
    fs::create_dir_all(test_dir.join("deep")).expect("create deep/");
    fs::write(
        test_dir.join("deep/nested.md"),
        "---\ntitle: Nested\n---\n\nNested, linking to [[collections]].\n",
    )
    .expect("write deep/nested.md");
    fs::write(
        test_dir.join("footer.md"),
        "[[collections]] and [Collections](collections.md)\n",
    )
    .expect("write footer.md");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let staging = MossPaths::new(&test_dir).staging_dir();
    // Root (depth 0) and a page two levels down — the same footer bytes must
    // work on both, which only a root-absolute href can do.
    for page in ["index.html", "deep/nested/index.html"] {
        let raw = fs::read_to_string(staging.join(page))
            .unwrap_or_else(|e| panic!("read {}: {}", page, e));
        let html = strip_moss_preview_attrs(&raw);
        let footer = footer_slice(&html);
        assert_eq!(
            footer.matches(r#"href="/collections/""#).count(),
            2,
            "both the wikilink and the markdown link in footer.md must emit \
             href=\"/collections/\" on {}; got footer:\n{}",
            page,
            footer
        );
        assert!(
            !footer.contains(r#"href="../"#) && !footer.contains(r#"href="collections/"#),
            "no slot link may be relative to the slot file's own position on {}; \
             got footer:\n{}",
            page,
            footer
        );
    }

    // The counterpart guard: only SLOT files go absolute. An ordinary page is
    // rendered once at a known depth, so its own body links stay relative —
    // otherwise the branch added for slots would have quietly changed every
    // link on the site.
    let nested = strip_moss_preview_attrs(
        &fs::read_to_string(staging.join("deep/nested/index.html")).expect("read nested"),
    );
    let article = nested
        .split("<footer")
        .next()
        .expect("content before the footer");
    assert!(
        article.contains(r#"href="../../collections/""#),
        "a body link on an ordinary page must stay relative to that page; got:\n{}",
        article
    );
}

/// A language-tree footer must resolve inside its own language.
///
/// Root-absolute hrefs are computed from `url_path`, which keeps the language
/// prefix, so `[[./collections]]` in `zh-hans/footer.md` has to land on
/// `/zh-hans/collections/` and not on the English page. Worth pinning explicitly:
/// before slot links went absolute, `../collections/` from a `zh-hans/` page
/// resolved to the Chinese page by accident of depth rather than by language.
#[test]
fn test_language_tree_slot_links_stay_in_their_language() {
    use std::fs;
    let (test_dir, _cleanup) = create_test_dir("slot-link-lang-tree");
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\nHome.\n")
        .expect("write index.md");
    fs::write(test_dir.join("collections.md"), "---\ntitle: Collections\n---\n\nCollections.\n")
        .expect("write collections.md");
    fs::write(test_dir.join("footer.md"), "[[./collections]]\n").expect("write footer.md");

    fs::create_dir_all(test_dir.join("zh-hans")).expect("create zh-hans/");
    fs::write(
        test_dir.join("zh-hans/index.md"),
        "---\ntitle: 首页\n---\n\n首页。\n",
    )
    .expect("write zh-hans/index.md");
    fs::write(
        test_dir.join("zh-hans/collections.md"),
        "---\ntitle: 选集\n---\n\n选集。\n",
    )
    .expect("write zh-hans/collections.md");
    fs::write(test_dir.join("zh-hans/footer.md"), "[[./collections]]\n")
        .expect("write zh-hans/footer.md");

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let staging = MossPaths::new(&test_dir).staging_dir();
    let zh = strip_moss_preview_attrs(
        &fs::read_to_string(staging.join("zh-hans/index.html")).expect("read zh-hans page"),
    );
    let zh_footer = footer_slice(&zh);
    assert!(
        zh_footer.contains(r#"href="/zh-hans/collections/""#),
        "the zh-hans footer must link to the zh-hans collections page; got:\n{}",
        zh_footer
    );

    let root = strip_moss_preview_attrs(
        &fs::read_to_string(staging.join("index.html")).expect("read root page"),
    );
    let root_footer = footer_slice(&root);
    assert!(
        root_footer.contains(r#"href="/collections/""#) && !root_footer.contains("/zh-hans/"),
        "the default-language footer must link to the default-language page; got:\n{}",
        root_footer
    );
}

// ── Per-page language: English page in a Chinese-majority site ──────────────
//
// Regression for the site_lang-instead-of-doc.lang render-path family. An
// English page (`lang: en`, or nested in an `en/` tree) inside a site whose
// default language is Chinese must localize its per-page chrome in English:
// grid folder-card counts, children-list counts, and the sidebar labels.
// The root `index.md` sets `lang: zh-hans` so the SITE default is
// deterministically Chinese (frontmatter lang wins over content detection).

/// Locate the built HTML for a given relative url path under staging.
fn read_staging_html(test_dir: &Path, rel: &str) -> String {
    let path = MossPaths::new(&test_dir).staging_dir().join(rel);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {}", path.display(), e))
}

#[test]
fn english_page_in_chinese_site_localizes_grid_count_in_english() {
    let (test_dir, _cleanup) = create_test_dir("per_page_lang_grid");

    // Root home fixes the SITE default language to Chinese.
    fs::write(
        test_dir.join("index.md"),
        "---\nlang: zh-hans\ntitle: 首页\n---\n\n# 首页\n\n这是中文网站的首页，用于把站点默认语言固定为简体中文。",
    )
    .unwrap();

    // English folder index carrying a :::grid that links to a sub-folder.
    fs::create_dir_all(test_dir.join("en")).unwrap();
    fs::write(
        test_dir.join("en/index.md"),
        "---\nlang: en\ntitle: English Home\n---\n\n:::grid 1\n[Writing](writing/)\n:::\n",
    )
    .unwrap();

    // Three English articles inside en/writing so the "Writing" folder card
    // renders a count. The explicit index.md makes en/writing a resolvable
    // folder (indexless folders nested under a language prefix are not
    // auto-synthesized).
    fs::create_dir_all(test_dir.join("en/writing")).unwrap();
    fs::write(
        test_dir.join("en/writing/index.md"),
        "---\nlang: en\ntitle: Writing\n---\n\nEssays and notes.",
    )
    .unwrap();
    for (slug, title) in [("a", "First"), ("b", "Second"), ("c", "Third")] {
        fs::write(
            test_dir.join(format!("en/writing/{slug}.md")),
            format!("---\nlang: en\ntitle: {title}\ndate: 2025-06-0{}\n---\n\nEnglish article body about writing and craft.", slug.as_bytes()[0] - b'a' + 1),
        )
        .unwrap();
    }

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let en_home = strip_moss_preview_attrs(&read_staging_html(&test_dir, "en/index.html"));

    // The grid card for the "writing" folder must count in English.
    assert!(
        en_home.contains("3 articles"),
        "English page's grid card must render the English count '3 articles'; got:\n{}",
        article_container_slice_containing(&en_home, "moss-card").unwrap_or(&en_home)
    );
    assert!(
        !en_home.contains("篇"),
        "English page must NOT render the Chinese counter '篇'; got:\n{}",
        article_container_slice_containing(&en_home, "moss-card").unwrap_or(&en_home)
    );
}

#[test]
fn english_folder_index_localizes_auto_children_count_in_english() {
    // Covers the children-marker path (resolve_markers): an English folder
    // index that auto-lists a counted sub-folder as a grid card must render
    // the English count on a Chinese-default site.
    let (test_dir, _cleanup) = create_test_dir("per_page_lang_children");

    fs::write(
        test_dir.join("index.md"),
        "---\nlang: zh-hans\ntitle: 首页\n---\n\n# 首页\n\n把站点默认语言固定为简体中文的中文首页内容。",
    )
    .unwrap();

    // English section folder that auto-lists its children as a grid.
    fs::create_dir_all(test_dir.join("en/section")).unwrap();
    fs::write(
        test_dir.join("en/section/index.md"),
        "---\nlang: en\ntitle: Section\nchildren_style: grid\n---\n\nSection landing.",
    )
    .unwrap();

    // A counted sub-folder under the section.
    fs::create_dir_all(test_dir.join("en/section/topic")).unwrap();
    fs::write(
        test_dir.join("en/section/topic/index.md"),
        "---\nlang: en\ntitle: Topic\n---\n\nTopic landing.",
    )
    .unwrap();
    for slug in ["a", "b"] {
        fs::write(
            test_dir.join(format!("en/section/topic/{slug}.md")),
            format!("---\nlang: en\ntitle: Post {slug}\n---\n\nEnglish article body."),
        )
        .unwrap();
    }

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let section = strip_moss_preview_attrs(&read_staging_html(&test_dir, "en/section/index.html"));
    assert!(
        section.contains("2 articles"),
        "English folder index must render the English child-folder count '2 articles'; got:\n{}",
        article_container_slice_containing(&section, "moss-card").unwrap_or(&section)
    );
    assert!(
        !section.contains("篇"),
        "English folder index must NOT render the Chinese counter '篇'; got:\n{}",
        article_container_slice_containing(&section, "moss-card").unwrap_or(&section)
    );
}

#[test]
fn english_page_folder_list_embed_localizes_count_in_english() {
    // Covers the folder-list BODY embed twin (blocking.rs resolve_markers on
    // documents[i].html_content): an English page that embeds a folder
    // listing via `![[/folder/]]` must localize its counts in English on a
    // Chinese-default site. This is the blocking-side twin of the html.rs
    // children-marker path.
    let (test_dir, _cleanup) = create_test_dir("per_page_lang_embed");

    fs::write(
        test_dir.join("index.md"),
        "---\nlang: zh-hans\ntitle: 首页\n---\n\n# 首页\n\n把站点默认语言固定为简体中文的首页内容。",
    )
    .unwrap();

    // English host page embedding the section folder listing in its body.
    fs::create_dir_all(test_dir.join("en")).unwrap();
    fs::write(
        test_dir.join("en/host.md"),
        "---\nlang: en\ntitle: Host\n---\n\nBefore.\n\n![[/en/section/]]\n\nAfter.",
    )
    .unwrap();
    fs::create_dir_all(test_dir.join("en/section/topic")).unwrap();
    fs::write(
        test_dir.join("en/section/index.md"),
        "---\nlang: en\ntitle: Section\nsort: title\n---\n\nSection.",
    )
    .unwrap();
    // No body → no description, so the folder card surfaces its count.
    fs::write(
        test_dir.join("en/section/topic/index.md"),
        "---\nlang: en\ntitle: Topic\nsort: title\n---\n",
    )
    .unwrap();
    for slug in ["a", "b"] {
        fs::write(
            test_dir.join(format!("en/section/topic/{slug}.md")),
            format!("---\nlang: en\ntitle: Post {slug}\n---\n\nBody."),
        )
        .unwrap();
    }

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let host = strip_moss_preview_attrs(&read_staging_html(&test_dir, "en/host/index.html"));
    assert!(
        host.contains("2 articles"),
        "English page's folder-list embed must render the English count '2 articles'; got:\n{}",
        article_container_slice_containing(&host, "moss-card").unwrap_or(&host)
    );
    assert!(
        !host.contains("篇"),
        "English page's folder-list embed must NOT render the Chinese counter '篇'; got:\n{}",
        article_container_slice_containing(&host, "moss-card").unwrap_or(&host)
    );
}

#[test]
fn synthetic_index_for_nested_language_folder_is_that_language() {
    // Covers the synthetic-index lang fix: an indexless NESTED language folder
    // (`notes/en/`, top segment `notes` so it survives the top-segment retain
    // filter) must get a synthetic folder index in ITS language (English), not
    // the site default (Chinese).
    let (test_dir, _cleanup) = create_test_dir("per_page_lang_synth");

    fs::write(
        test_dir.join("index.md"),
        "---\nlang: zh-hans\ntitle: 首页\n---\n\n# 首页\n\n把站点默认语言固定为简体中文的首页内容。",
    )
    .unwrap();

    // notes/en/ has content but NO index.md → synthetic index synthesized.
    fs::create_dir_all(test_dir.join("notes/en")).unwrap();
    for slug in ["a", "b"] {
        fs::write(
            test_dir.join(format!("notes/en/{slug}.md")),
            format!("---\nlang: en\ntitle: Note {slug}\n---\n\nEnglish note body."),
        )
        .unwrap();
    }

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let synth = read_staging_html(&test_dir, "notes/en/index.html");
    let html_tag = synth
        .lines()
        .find(|l| l.contains("<html"))
        .expect("output has an <html> tag")
        .to_string();
    assert!(
        html_tag.contains("lang=\"en\""),
        "synthetic index for notes/en/ must declare <html lang=\"en\">; got:\n{html_tag}"
    );
    assert!(
        !html_tag.contains("zh-hans") && !html_tag.contains("zh-Hans"),
        "synthetic index for notes/en/ must NOT declare the site-default Chinese lang; got:\n{html_tag}"
    );
}

/// Images beside a folder home note must NOT each become their own page.
///
/// Regression: a folder home beside many images is
/// indistinguishable from a "gallery" under the old image-as-page heuristic,
/// so every image emitted a junk `<uuid>/index.html` with an empty body.
/// A photography gallery is explicit (the media-collection marker), never inferred.
#[test]
fn test_images_beside_folder_home_do_not_become_pages() {
    let (test_dir, _cleanup) = create_test_dir("image_as_page");

    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Home\n").unwrap();
    fs::create_dir_all(test_dir.join("gallery")).unwrap();
    fs::write(
        test_dir.join("gallery/gallery.md"),
        "---\nuid: u1\n---\n\n# Gallery\n",
    )
    .unwrap();
    // Valid 1x1 transparent PNG.
    let png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x64,
        0x60, 0xF8, 0x5F, 0x0F, 0x00, 0x02, 0x87, 0x01, 0x80, 0xEB, 0x47, 0xBA, 0x92, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    fs::write(test_dir.join("gallery/pic.png"), &png).unwrap();

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let site_dir = MossPaths::new(&test_dir).staging_dir();
    assert!(
        site_dir.join("gallery/pic.png").exists(),
        "the image file itself must still be copied to the site"
    );
    assert!(
        !site_dir.join("gallery/pic/index.html").exists(),
        "no per-image page may be generated for gallery/pic.png"
    );
}

/// A real build writes none of the `ExcludedRegenerable` rows into the folder:
/// its output and caches live on this computer, outside anything a sync client
/// sees.
#[test]
fn a_build_leaves_no_regenerable_dir_in_the_folder() {
    let (test_dir, _cleanup) = create_test_dir("regenerable_outside");
    fs::write(test_dir.join("index.md"), "---\ntitle: Home\n---\n\n# Hi\n").unwrap();

    let result = moss::build_sync(&test_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);
    assert!(MossPaths::new(&test_dir).staging_dir().join("index.html").exists());

    use moss_build::moss_paths::{CloudPolicy, MOSS_PATH_RULES};
    let excluded_rules: Vec<&str> = MOSS_PATH_RULES
        .iter()
        .filter(|rule| rule.cloud == CloudPolicy::ExcludedRegenerable)
        .map(|rule| rule.rel)
        .collect();
    assert!(!excluded_rules.is_empty(), "no ExcludedRegenerable rows to check");
    for rel in &excluded_rules {
        assert!(!test_dir.join(rel.trim_end_matches('/')).exists(), "{rel} is in the folder after a build");
    }
}
