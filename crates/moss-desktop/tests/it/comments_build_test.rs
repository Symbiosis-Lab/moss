//! Comments must bake identically in serve and non-serve builds:
//! the preview shim handles preview behavior at serve time; the artifact on
//! disk is mode-independent.
//!
//! Serve mode is invoked via `moss::build_sync(path, true)` — the `true`
//! argument sets `PipelineConfig::serve = true`, which becomes `is_serving =
//! true` inside `build::features::generate_native_slots`.  Before the
//! fix, `is_serving` skipped the entire comments block so no `<moss-comments>`
//! section was baked.  After the fix the baked artifact is mode-independent:
//! the comment section is present regardless of whether `serve` was true or
//! false, while the preview-only shim (`moss-comment-preview-shim`) is never
//! on disk (it is injected at serve time by the preview server's iframe bridge,
//! not written to `.moss/build.nosync/staging/`).
//!
//! # Directory naming note
//!
//! The build scan's `filter_entry` excludes dot-prefixed directories (`.git`,
//! `.moss`, etc.).  `TempDir::new_in` on macOS/Linux creates `.tmpXXXX` names
//! — a dot-prefixed leaf — which causes the scan to filter out the entire
//! project root and find no markdown files.  We therefore use explicitly NAMED
//! directories (no leading dot) under `target/test-tmp/`, matching the pattern
//! used by `crates/moss-build/tests/snapshot_tests.rs` in `test_comments_precede_series_nav_in_dom_order`.

use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use moss_build::moss_paths::MossPaths;

/// Manifest dir (crates/moss-desktop/).
const MANIFEST: &str = env!("CARGO_MANIFEST_DIR");

/// Create a named temporary project directory under `target/test-tmp/<scope>/`
/// with a UUID suffix so parallel test runs don't collide.  Returns the path
/// and a `Cleanup` guard that removes the directory on drop.
///
/// We do NOT use `TempDir::new_in` here because it creates `.tmpXXXX` names.
/// Dot-prefixed names are filtered out by the build scan's `filter_entry`
/// (which excludes hidden directories), causing `build_sync` to find no
/// source files and produce no article pages.
fn named_temp_dir(scope: &str) -> (PathBuf, Cleanup) {
    let base = Path::new(MANIFEST)
        .join("../../target/test-tmp")
        .join(scope);
    fs::create_dir_all(&base).expect("create target/test-tmp base dir");
    let dir = base.join(format!("run-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create named temp dir");
    let path = dir.clone();
    (dir, Cleanup(path))
}

/// RAII guard that removes the temp directory on drop.
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Serve-mode build bakes the comment section (the artifact is mode-independent).
///
/// This is the primary regression guard: if `is_serving` is ever re-introduced
/// around the comments block this test will fail.
#[test]
fn serve_mode_build_bakes_comment_section() {
    let (dir, _cleanup) = named_temp_dir("comments-build");

    // --- project layout ---
    fs::create_dir_all(dir.join(".moss")).expect("mkdir .moss");

    // config.toml: enable moss-operated comments (enabled = true, no
    // server_url override → resolved_server_url uses env default), plus the
    // authored domain so resolved_server_url can derive the server URL from
    // the environment (requires domain != None).
    fs::write(
        dir.join(".moss/config.toml"),
        "schema_version = 4\n[site]\ndomain = \"example.com\"\n[services.comments]\nenabled = true\n",
    )
    .expect("write config.toml");

    // Explicit homepage so hello.md is treated as an article, not the home page.
    fs::write(
        dir.join("index.md"),
        "---\ntitle: Test Site\n---\n# Test Site\n",
    )
    .expect("write index.md");

    // An article with a stable uid so the comment section is keyed by
    // the article's uid. A `date:` field makes it an article (not a page),
    // so it gets its own rendered page under /hello/index.html.
    fs::write(
        dir.join("hello.md"),
        "---\nuid: abc12345\ndate: 2026-01-01\n---\nHello world.\n",
    )
    .expect("write hello.md");

    // --- SERVE-mode build ---
    // build_sync(path, true) → PipelineConfig { serve: true, … }
    // → is_serving = true inside generate_native_slots.
    let result = moss::build_sync(&dir.to_string_lossy(), true);
    assert!(result.is_ok(), "Serve-mode build failed: {:?}", result);

    let site_dir = MossPaths::new(&dir).staging_dir();

    // The article hello.md gets rendered to /hello/index.html (url_path = hello/).
    // This is the per-article page where the comment section is injected.
    let article_page = site_dir.join("hello").join("index.html");
    assert!(
        article_page.exists(),
        "Expected hello.md to produce a baked article page at hello/index.html. \
         Files in site_dir:\n{}",
        {
            let mut files = Vec::new();
            for e in WalkDir::new(&site_dir) {
                if let Ok(e) = e {
                    files.push(format!(
                        "{}",
                        e.path()
                            .strip_prefix(&site_dir)
                            .unwrap_or(e.path())
                            .display()
                    ));
                }
            }
            files.join("\n")
        }
    );
    let html = fs::read_to_string(&article_page).expect("read baked article page HTML");

    // 1. Comment section must be present.
    assert!(
        html.contains("moss-comments"),
        "Serve-mode build must bake the comment section. \
         Got no 'moss-comments' in baked HTML.\n\
         First 2000 chars of HTML:\n{}",
        &html[..html.len().min(2000)]
    );

    // 2. Page key must match the article's stable uid, not the pathname.
    assert!(
        html.contains("data-page-key=\"abc12345\""),
        "Baked comment form must carry data-page-key equal to the article uid. \
         HTML snippet around 'data-page-key':\n{}",
        html.find("data-page-key")
            .map(|i| &html[i.saturating_sub(50)..(i + 100).min(html.len())])
            .unwrap_or("<not found>")
    );
    assert!(
        !html.contains("data-page-key=\"/"),
        "Baked HTML must not contain any pathname-shaped page key."
    );

    // 3. The resolved server URL must be the moss-operated Artalk endpoint,
    // and the baked artifact must not contain the old official Artalk CDN widget.
    assert!(
        !html.contains("Artalk.js") && !html.contains("Artalk.css") && !html.contains("artalk-comments"),
        "Baked HTML must not contain the removed official Artalk widget assets."
    );

    // 4. Baking must use the resolved environment's moss-operated endpoint.
    // This harness also runs under staging; environment policy has its own tests.
    let expected_server = moss::domain::config::resolve_environment(&dir.to_string_lossy())
        .comments_server_url();
    assert!(
        html.contains(&format!("data-server-url=\"{expected_server}\"")),
        "Baked comment form must reference the moss-operated server URL. \
         HTML snippet around 'data-server-url':\n{}",
        html.find("data-server-url")
            .map(|i| &html[i.saturating_sub(10)..(i + 120).min(html.len())])
            .unwrap_or("<not found>")
    );

    // 5. The preview-only shim must NOT be in the baked artifact.
    //    The shim is injected at serve time by iframe_bridge.rs, never written
    //    to disk — so a 'not-contains' assertion here is the regression guard
    //    for that boundary.
    assert!(
        !html.contains("moss-comment-preview-shim"),
        "Preview-only shim must not appear in the baked artifact. \
         Found 'moss-comment-preview-shim' in the baked HTML."
    );

    // 6. Native comments CSS must reach the page wrapped in @layer plugins.
    //    This is the cascade contract: user `.moss/theme/style.css` lives in
    //    @layer themes, which beats @layer plugins, so a theme can restyle
    //    .comment-* without specificity fights.
    //
    //    The sheet is a hashed <link> emitted once
    //    (`emit::feature_styles`) rather than an inline <style> replicated into
    //    every commented page — 18 kB per page on a site with comments. So the
    //    assertion has two halves, and the second is the load-bearing one: the
    //    URL in the page must name a file that exists and whose bytes carry the
    //    layer. A link to a sheet `remove_stale_files` deleted, or to bytes that
    //    lost their wrapper, is the failure this guards.
    let href = html
        .find("/_moss/css/comments.")
        .map(|i| {
            let rest = &html[i..];
            &rest[..rest.find('"').expect("href is quoted")]
        })
        .unwrap_or_else(|| {
            panic!(
                "Baked page must <link> the native comments stylesheet. \
                 Snippet around 'comments':\n{}",
                html.find("comments")
                    .map(|i| &html[i.saturating_sub(10)..(i + 200).min(html.len())])
                    .unwrap_or("<not found>")
            )
        });
    let sheet = site_dir.join(href.trim_start_matches('/'));
    let css = fs::read_to_string(&sheet).unwrap_or_else(|e| {
        panic!("Page links {href} but {} is unreadable: {e}", sheet.display())
    });
    assert!(
        css.starts_with("@layer plugins {"),
        "Native comments CSS must be wrapped in @layer plugins{{...}} so user theme CSS \
         (in @layer themes) can override .comment-* selectors without specificity fights.\n\
         {href} starts with:\n{}",
        &css[..css.len().min(120)]
    );
}
