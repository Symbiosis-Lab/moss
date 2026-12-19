//! Integration tests for "draft = renders but is excluded from feeds/listings".
//!
//! Verifies:
//!   - A document with `draft: true` **does** produce an HTML page.
//!   - A draft is **excluded** from sitemap.xml and rss.xml.
//!   - A live (non-draft) document **is** present in sitemap.xml.
//!
//! Test harness mirrors `tests/empty_folder_test.rs` and
//! `tests/snapshot_tests.rs`: invoke `moss::build_sync` over a temp folder
//! and inspect the emitted files.
//!
//! ## Why a domain is needed
//!
//! RSS and sitemap are only emitted when a real `https://` URL is resolved
//! (the `has_rss` gate in `build/render/blocking.rs`). Configuring
//! `domain = "example.com"` in `.moss/config.toml` (under `[site]`)
//! satisfies that gate.

use std::fs;
use std::path::PathBuf;
use moss_build::moss_paths::MossPaths;

/// Create a repo-local temp directory under `crates/moss-desktop/target/test-tmp/`.
///
/// All test artifacts (rendered site) land inside the repo's `target/`
/// tree, which is git-ignored and can be inspected after a run.
fn repo_local_temp(label: &str) -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-tmp/draft_renders_unlisted")
        .join(label);
    fs::create_dir_all(&base).expect("create scoped temp base");
    tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create repo-local TempDir")
}

/// Build a two-page site — one live page and one draft — and assert the
/// draft renders to HTML but is excluded from sitemap and RSS.
///
/// Source files:
///   - `live.md`  — title "Live", date 2026-01-01, normal article
///   - `wip.md`   — title "WIP", date 2026-01-02, `draft: true`
///
/// `.moss/config.toml` sets `domain = "example.com"` (under `[site]`) so
/// that `has_rss` fires and both sitemap.xml and rss.xml are emitted.
#[test]
fn draft_renders_but_excluded_from_sitemap_and_rss() {
    let tmp = repo_local_temp("render_and_exclude");
    let dir = tmp.path();

    // ── Source documents ──────────────────────────────────────────────────
    fs::write(
        dir.join("live.md"),
        b"---\ntitle: Live\ndate: 2026-01-01\n---\n\nLive page body.\n",
    )
    .expect("write live.md");

    // nav: true is explicit so this page would appear in the nav bar if not a draft.
    // This makes the draft-guard assertion below a real regression test.
    fs::write(
        dir.join("wip.md"),
        b"---\ntitle: WIP\ndate: 2026-01-02\ndraft: true\nnav: true\n---\n\nDraft page body.\n",
    )
    .expect("write wip.md");

    // ── Config: real domain so sitemap + RSS are emitted ──────────────────
    // The authored domain lives in `.moss/config.toml` under [site], which
    // is where `domain::config::get_domain_config` reads it.
    let moss_dir = dir.join(".moss");
    fs::create_dir_all(&moss_dir).expect("create .moss dir");
    fs::write(
        moss_dir.join("config.toml"),
        b"[site]\ndomain = \"example.com\"\n",
    )
    .expect("write config.toml");

    // ── Build ─────────────────────────────────────────────────────────────
    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(
        result.is_ok(),
        "build_sync should succeed: {:?}",
        result
    );

    // The deploy artifact is the sealed generation, reached via the
    // `.moss/build.nosync/current` symlink (deploy-stage1 immutable generations).
    // Asserting against it confirms drafts are actually *deployed*, not just
    // staged. (`.moss/build.nosync/site` is the legacy, now-empty path.)
    let site = MossPaths::new(&dir).current_ptr();

    // ── 1. Draft DID render to a deployed HTML page ───────────────────────
    // The draft has slug "wip", so it renders to wip/index.html.
    let draft_html = site.join("wip").join("index.html");
    assert!(
        draft_html.exists(),
        "draft page should render to wip/index.html; site dir = {:?}",
        site
    );
    let draft_content = fs::read_to_string(&draft_html).expect("read wip/index.html");
    assert!(
        draft_content.contains("Draft page body."),
        "wip/index.html should contain draft body text\n\nhtml:\n{}",
        &draft_content[..draft_content.len().min(2000)]
    );

    // ── 1b. Draft page carries a noindex robots directive ─────────────────
    // Drafts are reachable by direct URL but must stay out of search engines.
    assert!(
        draft_content.contains(r#"<meta name="robots" content="noindex">"#),
        "draft page HTML must contain the noindex robots meta\n\nhtml (head):\n{}",
        &draft_content[..draft_content.len().min(1500)]
    );

    // ── 2. Live page IS present in sitemap.xml ───────────────────────────
    let sitemap_path = site.join("sitemap.xml");
    assert!(
        sitemap_path.exists(),
        "sitemap.xml should be emitted when domain is configured"
    );
    let sitemap = fs::read_to_string(&sitemap_path).expect("read sitemap.xml");
    assert!(
        sitemap.contains("/live") || sitemap.contains("live/"),
        "sitemap.xml should include the live page\n\nsitemap:\n{}",
        sitemap
    );

    // ── 3. Draft is NOT present in sitemap.xml ───────────────────────────
    assert!(
        !sitemap.contains("/wip") && !sitemap.contains("wip/"),
        "sitemap.xml must NOT include the draft (wip) page\n\nsitemap:\n{}",
        sitemap
    );

    // ── 4. Draft is NOT present in rss.xml ───────────────────────────────
    let rss_path = site.join("rss.xml");
    assert!(
        rss_path.exists(),
        "rss.xml should be emitted when domain is configured"
    );
    let rss = fs::read_to_string(&rss_path).expect("read rss.xml");
    assert!(
        !rss.contains("WIP") && !rss.contains("/wip"),
        "rss.xml must NOT include the draft (wip) page\n\nrss:\n{}",
        rss
    );

    // ── 5. Draft does NOT appear in the live page's top navigation ───────
    // wip.md has `nav: true` so it WOULD appear in nav if the draft guard
    // were missing. Read any rendered live page and confirm no nav link
    // points to the draft URL (/wip).
    //
    // We read index.html (the site home) which always contains the nav bar.
    let index_html_path = site.join("index.html");
    let nav_source = if index_html_path.exists() {
        fs::read_to_string(&index_html_path).expect("read index.html")
    } else {
        // Flat mode may place live at live/index.html; fall back to the draft
        // page's own HTML — the nav bar is in every page.
        fs::read_to_string(&draft_html).expect("read wip/index.html for nav check")
    };
    assert!(
        !nav_source.contains("href=\"/wip") && !nav_source.contains("href=\"/wip/"),
        "top nav must NOT contain a link to the draft (wip) page\n\nhtml (first 3000 chars):\n{}",
        &nav_source[..nav_source.len().min(3000)]
    );

    // ── 6. Draft IS in article-map.json (enables editor→preview nav) ──────
    // The original complaint: the editor couldn't navigate the preview to a
    // draft because the draft had no built page / article-map entry.
    // `resolve_url_for_file` reads the article map, so the
    // draft's source must appear there for navigation to resolve.
    let article_map_path = MossPaths::new(&dir).article_map();
    assert!(
        article_map_path.exists(),
        "article-map.json should be emitted at {:?}",
        article_map_path
    );
    let article_map = fs::read_to_string(&article_map_path).expect("read article-map.json");
    assert!(
        article_map.contains("wip"),
        "article-map.json must reference the draft (wip) so the editor can \
         navigate the preview to it\n\narticle-map:\n{}",
        &article_map[..article_map.len().min(2000)]
    );
}
