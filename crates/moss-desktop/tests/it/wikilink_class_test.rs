//! Regression: `class="wikilink"` (which drives the hover-preview popover in
//! `apps/desktop/site/link-preview.ts`) must be emitted for `[[wikilink]]` SYNTAX
//! only — never for a regular Markdown link `[text](page)` that merely happens
//! to resolve to an internal page.
//!
//! A plain Markdown link to an internal page must not show a hover popover.
//!
//! Root cause: the `resolve_link` closure in `build/markdown/pipeline.rs`
//! tagged EVERY internal-page target with the `wikilink:` sentinel (→
//! `UrlKind::Wikilink` → `class="wikilink"`), keying off the link's *target*
//! (resolves to a page) instead of its *syntax* (`[[...]]`). Genuine wikilinks
//! are distinguished by the AST `is_wikilink` flag, which the renderer already
//! carries, so the sentinel was both redundant for wikilinks and wrong for
//! plain links.
//!
//! ## Running
//! ```bash
//! cargo test -p moss-desktop --test wikilink_class_test
//! ```

use std::fs;
use std::path::PathBuf;
use moss_build::moss_paths::MossPaths;

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Build a tiny site whose homepage links to the same internal page via BOTH
/// `[[about]]` wikilink syntax and `[about page](about)` Markdown syntax, then
/// assert the class is emitted for the wikilink only.
#[test]
fn wikilink_class_is_emitted_for_wikilink_syntax_only() {
    let temp_dir =
        std::env::temp_dir().join(format!("moss_wikiclass_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    let _cleanup = Cleanup(temp_dir.clone());

    // Two distinct display texts so the two anchors are individually
    // identifiable in the rendered HTML even though both resolve to `about/`.
    fs::write(
        temp_dir.join("index.md"),
        "---\ntitle: Home\n---\n\n# Home\n\nWiki link: [[about]]\n\nPlain link: [about page](about)\n",
    )
    .expect("write index.md");
    fs::write(
        temp_dir.join("about.md"),
        "---\ntitle: About\n---\n\n# About\n\nAbout us.\n",
    )
    .expect("write about.md");

    let result = moss::build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let home = fs::read_to_string(MossPaths::new(&temp_dir).staging_dir().join("index.html"))
        .expect("read staged index.html");

    // The `[[about]]` wikilink KEEPS the class (drives the popover).
    assert!(
        home.contains(r#"<a class="wikilink" href="about/">about</a>"#),
        "wikilink `[[about]]` must carry class=\"wikilink\". Got:\n{}",
        &home[..home.len().min(4000)]
    );

    // The plain `[about page](about)` Markdown link must NOT carry the class:
    // it renders as a bare anchor. Anchored on its distinct display text so the
    // assertion cannot be satisfied by the wikilink anchor above.
    assert!(
        home.contains(r#"<a href="about/">about page</a>"#),
        "plain Markdown link must render WITHOUT class=\"wikilink\". Got:\n{}",
        &home[..home.len().min(4000)]
    );
    assert!(
        !home.contains(r#"<a class="wikilink" href="about/">about page</a>"#),
        "plain Markdown link must NOT carry class=\"wikilink\" (only wikilink \
         syntax should show the hover popover). Got:\n{}",
        &home[..home.len().min(4000)]
    );
}

/// Companion regression for the `:::buttons` shortcode path — a second
/// consumer of the same `resolve_link` closure (via `classify_url_prod`'s
/// `ResolvedUrl.kind`, read directly by `render_shortcode`'s `Buttons` arm in
/// `crates/moss-core/src/ast/hooks.rs`, with no `is_wikilink` fallback of its
/// own). It is a second way to hit the bug (`:::buttons\n[Apply now](about)\n:::`) and must be
/// covered independently: `process_markdown_file`-level tests that pass
/// `graph: None` never reach the `moss-resolved:` sentinel branch where the
/// bug (and fix) live, so they cannot prove this path is correct. Building
/// through `build_sync`, as here, exercises the real content graph.
#[test]
fn wikilink_class_is_not_emitted_for_buttons_shortcode_internal_link() {
    let temp_dir =
        std::env::temp_dir().join(format!("moss_wikiclass_btn_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("create temp dir");
    let _cleanup = Cleanup(temp_dir.clone());

    fs::write(
        temp_dir.join("index.md"),
        "---\ntitle: Home\n---\n\n# Home\n\n:::buttons\n[Apply now](about)\n:::\n",
    )
    .expect("write index.md");
    fs::write(
        temp_dir.join("about.md"),
        "---\ntitle: About\n---\n\n# About\n\nAbout us.\n",
    )
    .expect("write about.md");

    let result = moss::build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result);

    let home = fs::read_to_string(MossPaths::new(&temp_dir).staging_dir().join("index.html"))
        .expect("read staged index.html");

    let button_line = home
        .lines()
        .find(|l| l.contains("moss-btn"))
        .unwrap_or_else(|| panic!("button anchor not found. Got:\n{}", &home[..home.len().min(4000)]));

    assert!(
        button_line.contains("Apply now"),
        "expected the 'Apply now' button anchor. Got: {}",
        button_line
    );
    assert!(
        !button_line.contains("wikilink"),
        ":::buttons item linking to a plain internal page must NOT carry the \
         wikilink class (only [[wikilink]] syntax should show the hover \
         popover). Got: {}",
        button_line
    );
}
