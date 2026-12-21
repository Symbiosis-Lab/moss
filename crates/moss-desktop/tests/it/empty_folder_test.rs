//! Integration tests for the empty-folder onboarding render path.
//!
//! Covers the empty-folder case:
//! when a folder contains zero markdown files (per the canonical
//! `articles.is_empty()` predicate), moss must emit a real
//! `.moss/build.nosync/staging/index.html` with a blank `<article>` body and the
//! standard moss chrome (theme toggle, nav skeleton, footer). The page
//! replaces what was previously a missing-file diagnostic. No injected H1
//! or placeholder text — the editor's onboarding cards handle the CTA.
//!
//! ## Test layout
//!
//! Two groups:
//!
//! 1. **`articles_is_empty` predicate** — table-driven over the 7 spec edge
//!    cases from § Trigger predicate. Each case constructs a temp folder
//!    matching the spec scenario and asserts whether moss treats it as
//!    "empty" (no markdown files found by the scan) or not. The check
//!    reuses `moss::is_excluded_dir_name` (re-exported at the crate root
//!    from `build::scan::classify`) so the test verifies the same canonical
//!    predicate the build uses.
//!
//! 2. **End-to-end empty render** — builds a folder containing zero
//!    markdown, asserts `index.html` exists with the expected structure.

use std::fs;
use std::path::{Path, PathBuf};

use moss::is_excluded_dir_name;
use walkdir::WalkDir;
use moss_build::moss_paths::MossPaths;

/// Create a temp directory scoped to the repo-local `target/test-tmp/` tree.
///
/// All test artefacts (including the `.moss/build.nosync/staging/` rendered by the
/// e2e cases) land under `crates/moss-desktop/target/test-tmp/empty_folder/` so the
/// repo `target/` gitignore covers them and they can be inspected after a
/// run. Per the test-artifact policy.
///
/// `TempDir`'s built-in RAII cleans up on drop (we don't need a custom guard).
/// `label` becomes a sibling subdir so concurrent test cases never collide on
/// `TempDir`'s short random suffix.
///
/// **Non-hidden prefix:** `tempfile::Builder::prefix("moss")` overrides the
/// default `.tmp` prefix. moss's scanner excludes leading-dot folder names
/// (see `is_excluded_dir_name`), so a `.tmpXXXX` test root would itself be
/// classified as hidden and the README-only test would see zero markdown
/// files. Mirrors the rationale in `tests/email_no_seta_auth_build.rs`.
fn repo_local_temp(label: &str) -> tempfile::TempDir {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-tmp/empty_folder")
        .join(label);
    fs::create_dir_all(&base).expect("create scoped temp base");
    tempfile::Builder::new()
        .prefix("moss")
        .tempdir_in(&base)
        .expect("create repo-local TempDir")
}

/// The canonical `articles.is_empty()` predicate exactly as the build sees it.
///
/// Mirrors [`moss::build::scan::scan::scan_folder`]'s `markdown_files` walk:
/// `WalkDir(folder).filter_entry(!is_excluded_dir_name).filter(is_markdown)`.
/// Markdown extensions match the build's classifier (`md`, `markdown`,
/// `mdown`, `mkd`). Files in excluded directories (dot-prefixed,
/// `node_modules/`) are skipped because the directory itself is pruned.
///
/// Returns `true` when no markdown file is found anywhere under `root`.
fn articles_is_empty(root: &Path) -> bool {
    let mut found_markdown = false;
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            if !e.file_type().is_dir() {
                return true;
            }
            // The root dir itself must pass unconditionally — `filter_entry`
            // applies to the root too, and a temp root happens to start with
            // a hidden segment on some systems.
            if e.depth() == 0 {
                return true;
            }
            !is_excluded_dir_name(&e.file_name().to_string_lossy())
        })
    {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let ext = entry
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd") {
            found_markdown = true;
            break;
        }
    }
    !found_markdown
}

// ---- Group 1: table-driven `articles.is_empty()` predicate ----

/// One spec edge case: folder layout to materialize + expected emptiness.
struct PredicateCase {
    name: &'static str,
    /// (relative_path, content). Path "" implies directory creation only.
    files: &'static [(&'static str, &'static str)],
    /// Directories with no files (e.g. `images/` empty subdir).
    empty_dirs: &'static [&'static str],
    expect_empty: bool,
}

const SPEC_EDGE_CASES: &[PredicateCase] = &[
    // 1. Folder with only `.DS_Store` and `.git/` → empty
    PredicateCase {
        name: "ds_store_and_git",
        files: &[(".DS_Store", "fake mac metadata"), (".git/config", "[core]")],
        empty_dirs: &[],
        expect_empty: true,
    },
    // 2. Folder with only `README.md` → NOT empty
    PredicateCase {
        name: "only_readme",
        files: &[("README.md", "# Readme\n")],
        empty_dirs: &[],
        expect_empty: false,
    },
    // 3. Folder with `assets/cover.jpg` only → empty
    PredicateCase {
        name: "assets_cover_jpg_only",
        // .jpg in assets/ is NOT markdown; folder has no markdown anywhere.
        files: &[("assets/cover.jpg", "fake jpeg bytes")],
        empty_dirs: &[],
        expect_empty: true,
    },
    // 4. Folder with `assets/notes.md` → NOT empty (markdown anywhere outside
    //    excluded dirs counts; assets/ is NOT excluded — see classify.rs).
    PredicateCase {
        name: "assets_notes_md",
        files: &[("assets/notes.md", "# Notes\n")],
        empty_dirs: &[],
        expect_empty: false,
    },
    // 5. Folder with `images/` subdir containing no markdown → empty
    PredicateCase {
        name: "images_subdir_no_markdown",
        files: &[("images/picture.png", "fake png")],
        empty_dirs: &["images/empty-subdir"],
        expect_empty: true,
    },
    // 6. Folder with `_drafts/post.md` → NOT empty (`_` prefix is no longer
    //    excluded — see classify.rs:60-65).
    PredicateCase {
        name: "underscore_drafts_post",
        files: &[("_drafts/post.md", "# Draft\n")],
        empty_dirs: &[],
        expect_empty: false,
    },
    // 7. Folder with `posts/draft.md` (any non-excluded subfolder) → NOT empty
    PredicateCase {
        name: "posts_draft_md",
        files: &[("posts/draft.md", "# Post\n")],
        empty_dirs: &[],
        expect_empty: false,
    },
];

#[test]
fn articles_is_empty_matches_spec_edge_cases() {
    for case in SPEC_EDGE_CASES {
        let tmp = repo_local_temp(case.name);
        let dir = tmp.path();

        for (rel, content) in case.files {
            let path = dir.join(rel);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent");
            }
            fs::write(&path, content).expect("write file");
        }
        for sub in case.empty_dirs {
            fs::create_dir_all(dir.join(sub)).expect("create empty dir");
        }

        let actual = articles_is_empty(dir);
        assert_eq!(
            actual, case.expect_empty,
            "case `{}`: expected empty={}, got empty={} (files={:?}, empty_dirs={:?})",
            case.name, case.expect_empty, actual, case.files, case.empty_dirs,
        );
    }
}

/// Spot-check: the test predicate matches `is_excluded_dir_name` for the
/// directory names referenced in the spec. If `is_excluded_dir_name` ever
/// changes (e.g. someone re-adds `assets`), the table above will silently
/// disagree with the build unless this anchor test catches it.
#[test]
fn is_excluded_dir_name_anchors_for_spec_cases() {
    // Excluded — case 1 (dot-prefixed) and the historical SSG-list audit.
    assert!(is_excluded_dir_name(".git"));
    assert!(is_excluded_dir_name(".moss"));
    assert!(is_excluded_dir_name("node_modules"));

    // NOT excluded — cases 3/4 (assets/), 5 (images/), 6 (_drafts/), 7 (posts/).
    // These were once excluded by SSG convention; classify.rs:21-23 documents
    // why moss treats them as ordinary content folders.
    assert!(!is_excluded_dir_name("assets"));
    assert!(!is_excluded_dir_name("images"));
    assert!(!is_excluded_dir_name("_drafts"));
    assert!(!is_excluded_dir_name("posts"));
}

// ---- Group 2: end-to-end empty render ----

/// Build an empty folder and assert the expected index.html structure.
///
/// This is the integration test for the empty-folder render. The build is invoked
/// via `moss::build_sync`, the same entry point the CLI's `moss build` uses,
/// so any drift in the high-level build wiring (e.g. a future refactor that
/// short-circuits empty folders before the render phase) fails this test.
#[test]
fn empty_folder_emits_homepage_with_site_chrome_and_blank_body() {
    let tmp = repo_local_temp("e2e_render");
    let dir = tmp.path();
    // Drop a `.DS_Store` to mimic a Finder-touched folder; should not
    // change the outcome (it's not markdown and `.`-prefixed if it were a dir).
    fs::write(dir.join(".DS_Store"), b"fake").expect("write .DS_Store");

    // Build. `auto_serve: false` keeps it headless (no preview server spun up).
    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync failed for empty folder: {:?}", result);

    let site = MossPaths::new(&dir).staging_dir();
    let index = site.join("index.html");
    assert!(
        index.exists(),
        "empty folder build should emit index.html at {:?}",
        index,
    );

    let html = fs::read_to_string(&index).expect("read index.html");

    // No injected H1 or placeholder text — the article body is blank.
    // The editor's onboarding cards handle the call-to-action.
    assert!(
        !html.contains("moss-folder-empty-body"),
        "index.html must not contain the old empty-body placeholder class\nfull html:\n{}",
        html,
    );
    assert!(
        !html.contains("no posts yet"),
        "index.html must not contain the old placeholder text\nfull html:\n{}",
        html,
    );

    // Theme toggle present in chrome (existing behavior; assert so the
    // empty-folder branch doesn't accidentally drop it).
    assert!(
        html.contains("nav-theme-btn"),
        "index.html missing theme toggle button\nfull html:\n{}",
        html,
    );

    // Folder name flows into the `<title>` and OG site_name (LayoutConfig
    // fallback). This is the contract that lets the editor's folder-mode
    // header match the preview's site title without extra plumbing.
    let folder_name = dir.file_name().unwrap().to_string_lossy().to_string();
    let expected_title_tag = format!("<title>{}</title>", folder_name);
    assert!(
        html.contains(&expected_title_tag),
        "index.html `<title>` should be folder name `{}`\nfull html:\n{}",
        folder_name, html,
    );
}

/// A folder with one `README.md` should NOT trigger the empty-folder path —
/// README.md is a home-file candidate per `home.rs` precedence, so the build
/// uses it as the real homepage and our synthetic placeholder must stay out
/// of the way.
#[test]
fn folder_with_only_readme_uses_real_homepage_not_synthetic() {
    let tmp = repo_local_temp("readme_only");
    let dir = tmp.path();
    fs::write(dir.join("README.md"), b"# My Real Site\n\nReal content.\n")
        .expect("write README.md");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync failed: {:?}", result);

    let index = MossPaths::new(&dir).staging_dir().join("index.html");
    assert!(index.exists(), "README.md folder should emit index.html");
    let html = fs::read_to_string(&index).expect("read index.html");

    // The synthetic placeholder must NOT appear when a real homepage exists.
    assert!(
        !html.contains("moss-folder-empty-body"),
        "real README.md homepage should not carry the empty-body placeholder\nfull html:\n{}",
        html,
    );
    assert!(
        !html.contains("(no posts yet)"),
        "real README.md homepage should not carry the empty placeholder text\nfull html:\n{}",
        html,
    );

    // Real content from README.md appears.
    assert!(
        html.contains("Real content."),
        "README.md body should render\nfull html:\n{}",
        html,
    );
}

/// A completely empty SUBfolder (no home note, no child files) must still get
/// its own index page — the "generate a page for every folder" product
/// decision. Before this change the build recorded only files, so an empty
/// subfolder left zero footprint and the preview server 404'd for it.
///
/// Superseded: an empty folder publishes nothing, so
/// no title-only page is generated for it.
#[test]
fn empty_subfolder_publishes_nothing() {
    let tmp = repo_local_temp("empty_subfolder");
    let dir = tmp.path();
    // One real home note at the root, and one EMPTY subdirectory.
    fs::write(dir.join("index.md"), b"# Home\n\nHome note body.\n").expect("write index.md");
    fs::create_dir_all(dir.join("My 1st Folder")).expect("create empty subdir");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync failed: {:?}", result);

    let site = MossPaths::new(&dir).staging_dir();
    let empty_index = site.join("my-1st-folder").join("index.html");
    assert!(
        !empty_index.exists(),
        "empty subfolder must not emit a page at {:?}",
        empty_index,
    );
}

/// A passthrough subtree — a pre-built app the user drops in, i.e. a folder
/// with its own verbatim `index.html` — must NEVER get moss listing pages
/// injected into it.
///
/// The "generate a page for every folder" change records every non-excluded
/// directory in `ProjectStructure.dirs`. Without reconciling those against the
/// passthrough roots, moss would (a) inject title-only listing pages at
/// `my-app/blog/index.html`, `my-app/blog/post-1/index.html`, etc., and (b)
/// register a moss-listing hash for `my-app/index.html` that collides with the
/// verbatim copy of the app's own page. Regression guard for the passthrough
/// half of `fix(build): don't inject folder pages into passthrough subtrees or
/// empty lang folders`.
///
/// A passthrough root is auto-detected as any non-root directory containing an
/// `index.html` (see `build::scan::classify::compute_passthrough_roots`).
#[test]
fn passthrough_subtree_gets_no_injected_moss_pages() {
    let tmp = repo_local_temp("passthrough_subtree");
    let dir = tmp.path();

    // Real root home note so the site has ordinary content too.
    fs::write(dir.join("index.md"), b"# Home\n\nHome note body.\n").expect("write index.md");

    // A pre-built app dropped in at `my-app/`: its own `index.html` (the
    // passthrough root marker) + a verbatim asset + a NESTED `blog/` subdir
    // (and a deeper `blog/post-1/`) that have NO `index.html` of their own —
    // exactly the directories moss used to inject a listing page into.
    const PASSTHROUGH_INDEX: &[u8] =
        b"<!DOCTYPE html><html><head><title>Pre-built App</title></head>\
          <body><h1>Pre-built app root</h1><script src=\"app.js\"></script></body></html>";
    let app = dir.join("my-app");
    fs::create_dir_all(app.join("blog").join("post-1")).expect("create nested passthrough dirs");
    fs::write(app.join("index.html"), PASSTHROUGH_INDEX).expect("write passthrough index.html");
    fs::write(app.join("app.js"), b"console.log('app');\n").expect("write app.js");
    fs::write(app.join("blog").join("styles.css"), b"body{}\n").expect("write blog asset");
    fs::write(app.join("blog").join("post-1").join("data.json"), b"{}\n")
        .expect("write nested asset");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync failed: {:?}", result);

    let site = MossPaths::new(&dir).staging_dir();

    // (a) moss must NOT inject listing pages into the passthrough subtree.
    let injected_blog = site.join("my-app").join("blog").join("index.html");
    assert!(
        !injected_blog.exists(),
        "moss injected a listing page into a passthrough subtree at {:?}",
        injected_blog,
    );
    let injected_post = site
        .join("my-app")
        .join("blog")
        .join("post-1")
        .join("index.html");
    assert!(
        !injected_post.exists(),
        "moss injected a listing page into a nested passthrough subtree at {:?}",
        injected_post,
    );

    // The ONLY `index.html` anywhere under `my-app/` must be the passthrough's
    // own root page — walk the whole subtree to prove no listing was injected.
    let app_out = site.join("my-app");
    let index_htmls: Vec<PathBuf> = WalkDir::new(&app_out)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && e.file_name() == "index.html")
        .map(|e| e.path().to_path_buf())
        .collect();
    assert_eq!(
        index_htmls.len(),
        1,
        "passthrough subtree should contain exactly the app's own index.html, found: {:?}",
        index_htmls,
    );

    // (b) the passthrough's own `index.html` is served BYTE-FOR-BYTE unchanged —
    // no moss-listing hash collision, no SPA meta injection.
    let root_index = app_out.join("index.html");
    assert!(
        root_index.exists(),
        "passthrough index.html should be copied to {:?}",
        root_index,
    );
    let bytes = fs::read(&root_index).expect("read passthrough index.html");
    assert_eq!(
        bytes.as_slice(),
        PASSTHROUGH_INDEX,
        "passthrough index.html must be served verbatim (got a moss-rewritten page)",
    );
}

/// An EMPTY language-named folder (e.g. `en/` with no content of its own) must
/// not produce an orphan page. Block 1 already drops lang-prefix dirs from
/// synthetic-doc creation, so before this fix the HTML-emit block (Block 2)
/// would emit `en/index.html` with no synthetic doc backing it — a page with no
/// nav/parent/breadcrumb entry. Regression guard for the lang-folder half of
/// the fix.
#[test]
fn empty_lang_folder_does_not_produce_orphan_page() {
    let tmp = repo_local_temp("empty_lang_folder");
    let dir = tmp.path();
    // Root home note + a completely empty `en/` (a recognized language code).
    fs::write(dir.join("index.md"), b"# Home\n\nHome note body.\n").expect("write index.md");
    fs::create_dir_all(dir.join("en")).expect("create empty en/ dir");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync failed: {:?}", result);

    let site = MossPaths::new(&dir).staging_dir();
    let orphan = site.join("en").join("index.html");
    assert!(
        !orphan.exists(),
        "empty language-named folder must not emit an orphan page at {:?}",
        orphan,
    );
}

/// A folder that has an explicit home note must render that note — the
/// every-folder change only ADDS pages for folders that get none, it never
/// overrides an existing folder index.
#[test]
fn subfolder_with_home_note_still_renders_the_note() {
    let tmp = repo_local_temp("subfolder_home_note");
    let dir = tmp.path();
    fs::write(dir.join("index.md"), b"# Home\n").expect("write index.md");
    fs::create_dir_all(dir.join("posts")).expect("create posts dir");
    fs::write(dir.join("posts").join("index.md"), b"# Posts\n\nExplicit posts home.\n")
        .expect("write posts/index.md");

    let result = moss::build_sync(&dir.to_string_lossy(), false);
    assert!(result.is_ok(), "build_sync failed: {:?}", result);

    let posts_index = MossPaths::new(&dir)
        .staging_dir()
        .join("posts")
        .join("index.html");
    assert!(posts_index.exists(), "posts/ should emit index.html");
    let html = fs::read_to_string(&posts_index).expect("read posts index.html");
    assert!(
        html.contains("Explicit posts home."),
        "folder with a home note must render the note, not a synthetic listing\nfull html:\n{}",
        html,
    );
}
