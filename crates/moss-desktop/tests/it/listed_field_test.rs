//! Integration test for `listed: false` — off-feed but indexable.
//!
//! A `listed: false` page must:
//!   - render to a deployed HTML page reachable at its URL,
//!   - be ABSENT from sitemap.xml and rss.xml,
//!   - carry NO `noindex` robots meta (unlike a draft),
//!   - keep a canonical link (it is a real public page),
//!   - still appear as a footer link when `footer: true` (footer keys on the
//!     explicit `footer:` field, not on listing membership).
//! A live page is the positive control (present in sitemap).
//!
//! Harness mirrors `tests/draft_renders_unlisted_test.rs`: `moss::build_sync`
//! over a repo-local temp folder, asserting against the sealed generation at
//! `.moss/build.nosync/current`. An authored `[site] domain` satisfies the `has_rss` gate
//! so sitemap.xml + rss.xml are emitted.

use std::fs;
use std::path::PathBuf;
use moss_build::moss_paths::MossPaths;

fn repo_local_temp(label: &str) -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-tmp/listed_field")
        .join(label);
    fs::create_dir_all(&base).expect("create scoped temp base");
    tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create repo-local TempDir")
}

#[test]
fn listed_false_is_offfeed_but_indexable_and_footer_linked() {
    let tmp = repo_local_temp("offfeed_indexable");
    let dir = tmp.path();

    // Live control page.
    fs::write(
        dir.join("live.md"),
        b"---\ntitle: Live\ndate: 2026-01-01\n---\n\nLive page body.\n",
    )
    .expect("write live.md");

    // listed:false page with footer:true (a curated, finished, footer-linked page).
    fs::write(
        dir.join("links.md"),
        b"---\ntitle: Friends\ndate: 2026-01-02\nlisted: false\nfooter: true\n---\n\nFriend links body.\n",
    )
    .expect("write links.md");

    // Domain so sitemap + RSS are emitted.
    let moss_dir = dir.join(".moss");
    fs::create_dir_all(&moss_dir).expect("create .moss dir");
    fs::write(
        moss_dir.join("config.toml"),
        b"[site]\ndomain = \"example.com\"\n",
    )
    .expect("write config.toml");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync should succeed: {:?}", result);

    let site = MossPaths::new(&dir).current_ptr();

    // 1. Rendered + reachable.
    let page_html = site.join("links").join("index.html");
    assert!(
        page_html.exists(),
        "listed:false page should render to links/index.html; site = {:?}",
        site
    );
    let page = fs::read_to_string(&page_html).expect("read links/index.html");
    assert!(page.contains("Friend links body."), "page should contain its body");

    // 2. NOT noindex (the key difference from draft).
    assert!(
        !page.contains(r#"<meta name="robots" content="noindex">"#),
        "listed:false page must NOT carry a noindex robots meta\n\nhead:\n{}",
        &page[..page.len().min(1500)]
    );

    // 3. Has a canonical link (real public page).
    assert!(
        page.contains("rel=\"canonical\""),
        "listed:false page should emit a canonical link\n\nhead:\n{}",
        &page[..page.len().min(1500)]
    );

    // 3b. Keeps its og share card (gated on is_public_page, not is_listable).
    // Guards against a future regression that re-gates the card on is_listable.
    assert!(
        page.contains("og:title"),
        "listed:false page should still emit an og share card\n\nhead:\n{}",
        &page[..page.len().min(1500)]
    );

    // 4. ABSENT from sitemap; live present.
    let sitemap = fs::read_to_string(site.join("sitemap.xml")).expect("read sitemap.xml");
    assert!(
        sitemap.contains("/live") || sitemap.contains("live/"),
        "sitemap should include live\n{}",
        sitemap
    );
    assert!(
        !sitemap.contains("/links") && !sitemap.contains("links/"),
        "sitemap must NOT include the listed:false page\n{}",
        sitemap
    );

    // 5. ABSENT from RSS.
    let rss = fs::read_to_string(site.join("rss.xml")).expect("read rss.xml");
    assert!(
        !rss.contains("Friends") && !rss.contains("/links"),
        "rss must NOT include the listed:false page\n{}",
        rss
    );

    // 6. STILL a footer link (footer keys on `footer:`, not on is_listable).
    let live_html = site.join("live").join("index.html");
    let nav_source = if live_html.exists() {
        fs::read_to_string(&live_html).expect("read live/index.html")
    } else {
        fs::read_to_string(site.join("index.html")).expect("read index.html")
    };
    assert!(
        nav_source.contains("/links"),
        "footer should still link to the listed:false page (footer:true)\n\nhtml (first 4000):\n{}",
        &nav_source[..nav_source.len().min(4000)]
    );
}
