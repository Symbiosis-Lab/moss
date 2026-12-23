//! Incremental render skip.
//!
//! The skip's one non-negotiable invariant is that it must never cost a page:
//! `remove_stale_html` deletes every `index*.html` under the persistent stage
//! dir whose key is absent from THIS build's `blocking_keys`, so a page the
//! render loop passes over is a page that must be carried forward into the
//! manifest or destroyed. The first test below
//! pins that.
//!
//! How a skip is observed: a sentinel is written over an untouched page's
//! staged HTML between builds. If the next build re-renders that page the
//! sentinel is gone; if it skips the page the sentinel survives. That makes
//! "did it skip" a fact about bytes on disk rather than a log line.
//!
//! Every test here takes `ENV_LOCK` because `MOSS_NO_INCREMENTAL` is
//! process-global and cargo runs a test binary's tests in parallel threads.

use std::fs;
use std::path::Path;

#[path = "it/incremental_build.rs"]
mod support;
use support::{content_only, create_test_dir, edit_body, env_lock, seed, stage_dir};

/// A small site with a folder index, two leaf articles, and a wikilink from
/// one leaf to the other — enough to exercise the listing-host rule and the
/// backlink widening at once.
fn write_site(dir: &Path) {
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nWelcome home.\n").unwrap();
    fs::create_dir_all(dir.join("notes")).unwrap();
    fs::write(
        dir.join("notes/alpha.md"),
        "---\ntitle: Alpha\ndescription: Alpha desc\n---\n\nAlpha body. See [[beta]].\n",
    )
    .unwrap();
    fs::write(
        dir.join("notes/beta.md"),
        "---\ntitle: Beta\ndescription: Beta desc\n---\n\nBeta body.\n",
    )
    .unwrap();
    fs::write(
        dir.join("notes/gamma.md"),
        "---\ntitle: Gamma\ndescription: Gamma desc\n---\n\nGamma body.\n",
    )
    .unwrap();
}

fn pages_on_disk(dir: &Path) -> Vec<String> {
    let mut pages = Vec::new();
    if !dir.exists() {
        return pages;
    }
    for entry in walkdir::WalkDir::new(dir).into_iter().filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.file_type().is_file() && name.starts_with("index") && name.ends_with(".html") {
            let rel = entry.path().strip_prefix(dir).unwrap();
            pages.push(moss_core::slug::normalize_separators(&rel.to_string_lossy()));
        }
    }
    pages.sort();
    pages
}

const SENTINEL: &str = "<!-- SENTINEL: this build did not re-render this page -->";

fn plant_sentinel(root: &Path, page: &str) {
    let path = stage_dir(root).join(page);
    assert!(path.is_file(), "expected {} to exist before planting", page);
    fs::write(&path, SENTINEL).unwrap();
}

fn sentinel_survived(root: &Path, page: &str) -> bool {
    fs::read_to_string(stage_dir(root).join(page)).unwrap_or_default() == SENTINEL
}

/// Save one file twice and assert
/// the full page count survives on disk. `remove_stale_html` runs inside the
/// real build, so this exercises the hazard end to end rather than calling the
/// sweep in isolation.
#[test]
fn content_only_rebuild_never_loses_a_page() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("no_page_loss");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    let baseline = pages_on_disk(&stage_dir(&root));
    assert!(
        baseline.len() >= 4,
        "fixture should produce home + folder index + 3 leaves, got {baseline:?}"
    );

    let edited = root.join("notes/gamma.md");
    for body in ["Gamma body, edited once.", "Gamma body, edited twice."] {
        edit_body(&edited, body);
        moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
            .expect("content-only rebuild");
        assert_eq!(
            pages_on_disk(&stage_dir(&root)),
            baseline,
            "a content-only rebuild dropped a page from the stage dir"
        );
    }

    let gamma = fs::read_to_string(stage_dir(&root).join("notes/gamma/index.html")).unwrap();
    assert!(
        gamma.contains("edited twice"),
        "the edited page must carry its new content"
    );
}

/// The skip is real: an untouched leaf keeps the bytes the previous build
/// wrote. Paired with the test above — which proves the page still exists —
/// this is what separates "skipped" from "rendered identically."
#[test]
fn content_only_rebuild_skips_an_untouched_leaf() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("skips_leaf");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    plant_sentinel(&root, "notes/gamma/index.html");

    let edited = root.join("notes/beta.md");
    edit_body(&edited, "Beta body, edited.");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
        .expect("content-only rebuild");

    assert!(
        sentinel_survived(&root, "notes/gamma/index.html"),
        "an untouched, unlinked leaf should have been skipped"
    );
    assert!(
        !pages_on_disk(&stage_dir(&root)).is_empty(),
        "the site must still have pages"
    );
}

/// A page that links to the edited page is pulled into the render set, so its
/// sentinel is overwritten even though nothing about it changed.
#[test]
fn a_changed_pages_backlinks_are_re_rendered() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("backlinks");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    plant_sentinel(&root, "notes/alpha/index.html");

    // alpha.md links to beta.md; editing beta must re-render alpha.
    let edited = root.join("notes/beta.md");
    edit_body(&edited, "Beta body, edited.");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
        .expect("content-only rebuild");

    assert!(
        !sentinel_survived(&root, "notes/alpha/index.html"),
        "a backlinking page must be re-rendered when its target changes"
    );
}

/// `moss build`, `moss preview` and deploy all pass `BuildTrigger::Full`.
/// Their behavior must be untouched by this feature even with a warm cache.
#[test]
fn a_full_trigger_never_skips_even_with_a_warm_cache() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("full_trigger");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();

    // Warm the facade cache so every page's fingerprint matches.
    seed(&root_str);
    plant_sentinel(&root, "notes/gamma/index.html");

    moss::build_sync(&root_str, false).expect("third full build");

    assert!(
        !sentinel_survived(&root, "notes/gamma/index.html"),
        "a Full trigger must re-render every page regardless of the facade cache"
    );
}

/// A site whose folder index is a REAL `notes/index.md`, so the folder
/// listing host is a document the verdict can carry. (The synthetic folder
/// index in `write_site` has no source path, hence no facade entry, and is
/// rendered by the auto-generate loop outside the verdict entirely.)
fn write_host_site(dir: &Path, beta_description: bool) {
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nWelcome home.\n").unwrap();
    fs::create_dir_all(dir.join("notes")).unwrap();
    fs::write(dir.join("notes/index.md"), "---\ntitle: Notes\n---\n\nA folder.\n").unwrap();
    fs::write(
        dir.join("notes/alpha.md"),
        "---\ntitle: Alpha\ndescription: Alpha desc\n---\n\nAlpha body.\n",
    )
    .unwrap();
    let beta = if beta_description {
        "---\ntitle: Beta\ndescription: Beta desc\n---\n\nBeta lede.\n\nBeta tail.\n"
    } else {
        "---\ntitle: Beta\n---\n\nBeta lede.\n\nBeta tail.\n"
    };
    fs::write(dir.join("notes/beta.md"), beta).unwrap();
}

/// The listing-group acceptance criterion, end to end.
///
/// Without the listing groups, every page that COULD host a listing joins the
/// render set on every save, plus a slot rewrite for each. Beta carries a
/// frontmatter `description:`, so its body is invisible to the card
/// `notes/index.html` shows, and the host must be carried.
#[test]
fn a_listing_host_is_carried_when_no_card_it_shows_moved() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("host_carried");
    write_host_site(&root, true);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    plant_sentinel(&root, "notes/index.html");

    let edited = root.join("notes/beta.md");
    edit_body(&edited, "Beta lede.\n\nBeta tail, rewritten.");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
        .expect("content-only rebuild");

    assert!(
        sentinel_survived(&root, "notes/index.html"),
        "a listing host whose cards did not move must be carried, not re-rendered"
    );
}

/// The other direction, and the reason the projection stores the RESOLVED
/// excerpt rather than nothing at all: a child with no
/// `description:` gets its card text from its first paragraph, so a lede edit
/// MUST re-render the folder index. A narrowing that fails this ships a stale
/// card — a correctness regression that renders perfectly.
#[test]
fn a_listing_host_re_renders_when_a_cards_excerpt_moves() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("host_excerpt");
    write_host_site(&root, false);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    plant_sentinel(&root, "notes/index.html");

    let edited = root.join("notes/beta.md");
    edit_body(&edited, "A completely rewritten lede.\n\nBeta tail.");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
        .expect("content-only rebuild");

    assert!(
        !sentinel_survived(&root, "notes/index.html"),
        "the card excerpt moved, so its listing host must re-render"
    );
    let listing = fs::read_to_string(stage_dir(&root).join("notes/index.html")).unwrap();
    assert!(
        listing.contains("completely rewritten lede"),
        "the re-rendered listing must show the new excerpt"
    );
}

/// The literal homepage (`index.html`) is a listing host
/// too (the root homepage's default "list everything" card grid,
/// `listing::groups_read_by`), so it takes part in the render/carry
/// partition and is not rendered on every build. This is the same carried-host
/// proof as `a_listing_host_is_carried_when_no_card_it_shows_moved` above,
/// aimed at `index.html` instead of a folder index.
#[test]
fn the_homepage_is_carried_when_no_card_it_shows_moved() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("home_carried");
    write_host_site(&root, true);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    plant_sentinel(&root, "index.html");

    // Beta carries a frontmatter `description:`, so its body is invisible to
    // the card the homepage's default listing shows.
    let edited = root.join("notes/beta.md");
    edit_body(&edited, "Beta lede.\n\nBeta tail, rewritten.");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
        .expect("content-only rebuild");

    assert!(
        sentinel_survived(&root, "index.html"),
        "the homepage's card listing did not move, so it must be carried, not re-rendered"
    );
}

/// The other direction — and the one that matters most, per the page-loss
/// trap: a child's title/excerpt/cover/sort-order change MUST invalidate the
/// homepage's card for it. A narrowing that fails this ships a stale card on
/// the site's most-visited page.
#[test]
fn the_homepage_re_renders_when_a_cards_excerpt_moves() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("home_excerpt");
    write_host_site(&root, false);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    plant_sentinel(&root, "index.html");

    // Beta has no `description:`, so its card excerpt is the resolved first
    // paragraph — editing it must move the homepage's own listing digest.
    let edited = root.join("notes/beta.md");
    edit_body(&edited, "A completely rewritten lede.\n\nBeta tail.");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
        .expect("content-only rebuild");

    assert!(
        !sentinel_survived(&root, "index.html"),
        "the card excerpt moved, so the homepage must re-render"
    );
    let home = fs::read_to_string(stage_dir(&root).join("index.html")).unwrap();
    assert!(
        home.contains("completely rewritten lede"),
        "the re-rendered homepage must show the new excerpt"
    );
}

/// The kill switch ships with the skip, not after it.
#[test]
fn moss_no_incremental_forces_a_full_render() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("kill_switch");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    plant_sentinel(&root, "notes/gamma/index.html");

    let edited = root.join("notes/beta.md");
    edit_body(&edited, "Beta body, edited.");

    // SAFETY: every test in this binary holds `ENV_LOCK` for its whole body,
    // so no other thread reads the environment while it is mutated here.
    unsafe { std::env::set_var("MOSS_NO_INCREMENTAL", "1") };
    let result = moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]));
    unsafe { std::env::remove_var("MOSS_NO_INCREMENTAL") };
    result.expect("content-only rebuild with the kill switch set");

    assert!(
        !sentinel_survived(&root, "notes/gamma/index.html"),
        "MOSS_NO_INCREMENTAL must force every page to re-render"
    );
}

/// A non-markdown path in the batch (a CSS or config edit) moves build-globals
/// that are baked into every page's HTML while moving no page's fingerprint —
/// the one way this design could serve a stale whole site.
#[test]
fn a_non_markdown_path_in_the_batch_forces_a_full_render() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("non_markdown");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    plant_sentinel(&root, "notes/gamma/index.html");

    let md = root.join("notes/beta.md");
    edit_body(&md, "Beta body, edited.");
    let css = root.join(".moss/theme/custom.css");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&md, &css]))
        .expect("mixed-extension rebuild");

    assert!(
        !sentinel_survived(&root, "notes/gamma/index.html"),
        "a batch containing a non-markdown path must fall back to a full render"
    );
}

/// Every page must reference a stylesheet that exists.
///
/// The hazard: the stylesheet's filename is its content hash, and
/// `remove_stale_files` deletes anything absent from the current manifest. So
/// when a build ships a different set of CSS partials, every page the render
/// skip passes over keeps carried-forward HTML pointing at a file that is now
/// gone.
///
/// **What this test does and does not prove.** Measured by mutation: disabling
/// the `asset_versions` invalidator leaves this test green, because
/// `PageFeatures` is part of the page *surface* fingerprint — so the callout
/// edit already trips the existing `surface_changed` full-render gate, and
/// every `SiteAssets`-driven change is covered that way. That is exactly why
/// the invalidator is keyed on the emitted `css_version`/`js_version` instead
/// of on `SiteAssets`: the uncovered residue is a changed `tokens.json`, a
/// changed `site.css`, or a different moss binary, none of which a test
/// running one binary against one tree can construct.
///
/// So this is a **regression net**, not a proof of the invalidator: it pins
/// that `PageFeatures` stays in the surface fingerprint, and it fails for any
/// cause of a dangling stylesheet, not just this one. The invalidator's own
/// mechanism is unit-tested at `facade::tests::asset_versions_*`.
#[test]
fn changing_the_shipped_asset_set_never_leaves_a_dangling_stylesheet() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("asset_set_invalidation");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();

    seed(&root_str);
    // Baseline: the fixture has no callouts, so the callouts partial is absent.
    assert_assets_resolve(&root, "seed build");
    plant_sentinel(&root, "notes/gamma/index.html");

    // Introduce a callout on ONE page. `gamma` is untouched and unlinked, so
    // by page-fingerprint logic alone it would be skipped — but the site's
    // partial set just grew, so its `<link href>` is now stale.
    let edited = root.join("notes/beta.md");
    edit_body(&edited, "> [!warning] Heads up\n> Beta body, edited.");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
        .expect("content-only rebuild that adds a callout");

    assert_assets_resolve(&root, "after adding a callout");
    assert!(
        !sentinel_survived(&root, "notes/gamma/index.html"),
        "a change to the shipped asset set must force every page to re-render"
    );

    // And back again: removing the last callout shrinks the set, which is the
    // same hazard in the other direction.
    plant_sentinel(&root, "notes/gamma/index.html");
    edit_body(&edited, "Beta body, no callout.");
    moss::build_sync_with_trigger(&root_str, false, content_only(&[&edited]))
        .expect("content-only rebuild that removes the callout");

    assert_assets_resolve(&root, "after removing the callout");
    assert!(
        !sentinel_survived(&root, "notes/gamma/index.html"),
        "shrinking the shipped asset set must also force a full re-render"
    );
}

/// Assert that every hashed asset URL in every staged page resolves to a file
/// that exists — stylesheets, `<script src>`, and the lazy share-card chunk's
/// `data-share-card` URL.
///
/// Scripts are in scope because they are hashed and gated the same way sheets
/// are (`emit::scripts::SITE_SCRIPTS`), and the share-card URL is in scope
/// because it reaches the browser through an attribute rather than an element:
/// nothing else in the suite would notice it pointing at a file the build never
/// wrote, and the symptom — Share does nothing — is invisible server-side.
fn assert_assets_resolve(root: &Path, phase: &str) {
    let stage = stage_dir(root);
    let pages = pages_on_disk(&stage);
    assert!(!pages.is_empty(), "{phase}: no pages on disk to check");
    let mut sheets = 0;
    let mut scripts = 0;
    for page in &pages {
        let html = fs::read_to_string(stage.join(page)).unwrap();
        for href in stylesheet_hrefs(&html) {
            // Root-relative (`/_moss/style.<hash>.css`) → strip the leading
            // slash to land inside the stage dir. User themes and absolute
            // URLs are not this test's concern.
            let Some(rel) = href.strip_prefix('/') else { continue };
            assert!(
                stage.join(rel).is_file(),
                "{phase}: {page} references {href}, which does not exist in the staged site",
            );
            sheets += 1;
        }
        for src in script_urls(&html) {
            let Some(rel) = src.strip_prefix('/') else { continue };
            assert!(
                stage.join(rel).is_file(),
                "{phase}: {page} references script {src}, which does not exist in the staged site",
            );
            scripts += 1;
        }
    }
    assert!(
        sheets >= pages.len(),
        "{phase}: expected at least one stylesheet link per page, found {sheets} across {} pages",
        pages.len()
    );
    assert!(
        scripts >= pages.len() * 2,
        "{phase}: expected at least a theme <script src> and its data-share-card URL on every \
         page, found {scripts} across {} pages",
        pages.len()
    );
}

/// Every root-relative script URL a page publishes: `<script src>` plus the
/// `data-share-card` and `data-header-morph` attributes that carry the lazy
/// chunks' URLs.
fn script_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for tag in html.split("<script ").skip(1) {
        let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
        for attr in ["src=\"", "data-share-card=\"", "data-header-morph=\""] {
            if let Some(rest) = tag.split_once(attr) {
                if let Some((url, _)) = rest.1.split_once('"') {
                    out.push(url.to_string());
                }
            }
        }
    }
    out
}

fn stylesheet_hrefs(html: &str) -> Vec<String> {
    html.split("<link ")
        .skip(1)
        // Bound to the tag before looking for `href`: a `<link rel="stylesheet">`
        // with no href would otherwise borrow the next tag's, which reads as a
        // resolving reference and hides the failure this test exists to catch.
        .map(|tag| &tag[..tag.find('>').unwrap_or(tag.len())])
        .filter(|tag| tag.contains("rel=\"stylesheet\""))
        .filter_map(|tag| {
            let rest = tag.split_once("href=\"")?.1;
            rest.split_once('"').map(|(href, _)| href.to_string())
        })
        .collect()
}
