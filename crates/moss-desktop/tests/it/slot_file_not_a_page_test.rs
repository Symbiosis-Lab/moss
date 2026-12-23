//! Integration tests for "a slot file is chrome, not a page".
//!
//! `footer.md` at the site (or language-tree) root fills the `footer-left`
//! slot on every page and emits no page of its own. Three things follow, and
//! all three were broken:
//!
//!   1. It must not appear in `article-map.json`. `build_article_map` had no
//!      `slot_only` gate, so it landed under the key `footer/` — and that map
//!      entry was the ONLY reason anything believed the URL existed. The
//!      editor's preview follower resolved it and navigated to a 404, and
//!      `resolve_page_source` reported `is_article: true`, which arms the
//!      syndicate path in `plugins::syndicate`.
//!   2. It must not be given a uid. A uid identifies a published page (rename
//!      detection, comment threads, dedup); minting one dirties the author's
//!      `footer.md` and makes the footer participate in `detect_renames`.
//!   3. It must still render into every page's `<footer>` — the gate must
//!      exclude it from the *map*, not from the *build*.
//!
//! Harness mirrors `tests/draft_renders_unlisted_test.rs`.

use std::fs;
use std::path::PathBuf;
use moss_build::moss_paths::MossPaths;

/// Create a repo-local temp directory under `crates/moss-desktop/target/test-tmp/`.
fn repo_local_temp(label: &str) -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-tmp/slot_file_not_a_page")
        .join(label);
    fs::create_dir_all(&base).expect("create scoped temp base");
    tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create repo-local TempDir")
}

/// A custom `footer.md` renders as chrome on every page, emits no page of its
/// own, stays out of the article map, and is never given a uid.
#[test]
fn footer_is_chrome_not_an_article() {
    let tmp = repo_local_temp("footer_chrome");
    let dir = tmp.path();

    fs::write(
        dir.join("index.md"),
        b"---\ntitle: Home\n---\n\nHome body.\n",
    )
    .expect("write index.md");
    fs::write(
        dir.join("about.md"),
        b"---\ntitle: About\n---\n\nAbout body.\n",
    )
    .expect("write about.md");
    // No frontmatter — the shape both in-repo fixtures use.
    fs::write(dir.join("footer.md"), b"Custom footer marker text.\n")
        .expect("write footer.md");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result.err());

    let site = MossPaths::new(&dir).current_ptr();

    // (3) The footer still renders as chrome on every page.
    for page in ["index.html", "about/index.html"] {
        let html = fs::read_to_string(site.join(page))
            .unwrap_or_else(|e| panic!("read {page}: {e}"));
        assert!(
            html.contains("Custom footer marker text."),
            "{page} must carry the custom footer body"
        );
    }

    // The slot file emits no page of its own.
    assert!(
        !site.join("footer/index.html").exists(),
        "footer.md must not emit a page"
    );
    assert!(
        !site.join("footer.html").exists(),
        "footer.md must not emit a flat page either"
    );

    // (1) It must not be in the article map — the entry that caused the 404.
    let map_raw = fs::read_to_string(MossPaths::new(&dir).article_map())
        .expect("read article-map.json");
    let map: serde_json::Value =
        serde_json::from_str(&map_raw).expect("parse article-map.json");
    let articles = map
        .get("articles")
        .and_then(|a| a.as_object())
        .expect("articles object");
    assert!(
        !articles.contains_key("footer/"),
        "slot file must not be in the article map; keys were {:?}",
        articles.keys().collect::<Vec<_>>()
    );
    // The gate must not swallow ordinary pages.
    assert!(
        articles.contains_key("about/"),
        "normal page must survive the gate; keys were {:?}",
        articles.keys().collect::<Vec<_>>()
    );

    // (2) No uid was minted into the author's footer.md.
    let footer_src = fs::read_to_string(dir.join("footer.md")).expect("read footer.md");
    assert!(
        !footer_src.contains("uid:"),
        "a slot file must not be given a uid; footer.md is now:\n{footer_src}"
    );
    assert_eq!(
        footer_src, "Custom footer marker text.\n",
        "footer.md must be left byte-for-byte untouched"
    );

}

/// The exclusion is filename-equality at a tree root, not a prefix match.
/// `docs/footer.md` and `footer-blog.md` are ordinary pages.
#[test]
fn footer_lookalikes_are_ordinary_pages() {
    let tmp = repo_local_temp("lookalikes");
    let dir = tmp.path();

    fs::create_dir_all(dir.join("docs")).expect("create docs/");
    fs::write(dir.join("index.md"), b"---\ntitle: Home\n---\n\nHome.\n")
        .expect("write index.md");
    fs::write(
        dir.join("docs/footer.md"),
        b"---\ntitle: Footer Docs\n---\n\nHow footers work.\n",
    )
    .expect("write docs/footer.md");
    fs::write(
        dir.join("footer-blog.md"),
        b"---\ntitle: Footer Blog\n---\n\nAbout our footer.\n",
    )
    .expect("write footer-blog.md");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build failed: {:?}", result.err());

    let site = MossPaths::new(&dir).current_ptr();
    assert!(
        site.join("docs/footer/index.html").exists(),
        "docs/footer.md is a normal page and must emit HTML"
    );
    assert!(
        site.join("footer-blog/index.html").exists(),
        "footer-blog.md is a normal page and must emit HTML"
    );

    let map_raw = fs::read_to_string(MossPaths::new(&dir).article_map())
        .expect("read article-map.json");
    let map: serde_json::Value =
        serde_json::from_str(&map_raw).expect("parse article-map.json");
    let articles = map
        .get("articles")
        .and_then(|a| a.as_object())
        .expect("articles object");
    assert!(
        articles.contains_key("docs/footer/"),
        "docs/footer.md must be in the article map; keys were {:?}",
        articles.keys().collect::<Vec<_>>()
    );
    assert!(
        articles.contains_key("footer-blog/"),
        "footer-blog.md must be in the article map; keys were {:?}",
        articles.keys().collect::<Vec<_>>()
    );
}
