//! Parse cache end to end through a real build.
//!
//! The unit tests in `build/parse_cache.rs` prove the validity algebra against
//! synthetic documents. These prove the same decisions come out of an actual
//! `build_sync_with_trigger` over an actual vault — in particular that a
//! zero-edit rebuild invalidates NOTHING (the acceptance bar the design sets
//! before the cache may be trusted) and that a transclusion edit two hops down
//! reparses every ancestor.
//!
//! The store is process-global and holds one root, so every test here takes
//! `ENV_LOCK` — the same discipline `incremental_render_skip.rs` uses for
//! `MOSS_NO_INCREMENTAL`.

use moss::build::parse_cache::{last_stats, reset_for_tests, ParseCacheStats};
use std::fs;
use std::path::Path;
use moss_build::moss_paths::MossPaths;

#[path = "it/incremental_build.rs"]
mod support;
use support::{content_only, create_test_dir, edit_body, env_lock, seed, stage_dir};

/// A vault with a two-hop transclusion chain: `top.md` embeds `middle.md`
/// embeds `leaf.md`. Plus an unrelated leaf, so "everything reparsed" and
/// "the right things reparsed" are distinguishable.
fn write_site(dir: &Path) {
    fs::write(dir.join("index.md"), "---\ntitle: Home\n---\n\nWelcome home.\n").unwrap();
    fs::write(
        dir.join("top.md"),
        "---\ntitle: Top\n---\n\nTop body.\n\n![[middle]]\n",
    )
    .unwrap();
    fs::write(
        dir.join("middle.md"),
        "---\ntitle: Middle\n---\n\nMiddle body.\n\n![[leaf]]\n",
    )
    .unwrap();
    fs::write(dir.join("leaf.md"), "---\ntitle: Leaf\n---\n\nLeaf body.\n").unwrap();
    fs::write(
        dir.join("unrelated.md"),
        "---\ntitle: Unrelated\n---\n\nUnrelated body.\n",
    )
    .unwrap();
}

fn rebuild(root_str: &str, paths: &[&Path]) -> ParseCacheStats {
    moss::build_sync_with_trigger(root_str, false, content_only(paths)).expect("rebuild");
    last_stats().expect("a build always publishes parse-cache stats")
}

/// The acceptance bar: three consecutive rebuilds with nothing edited must not
/// invalidate a single page.
#[test]
fn a_no_op_rebuild_invalidates_nothing_three_times_running() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("noop");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    let touched = root.join("unrelated.md");
    for round in 1..=3 {
        let stats = rebuild(&root_str, &[&touched]);
        assert!(stats.eligible, "round {round}: {}", stats.reason);
        assert!(
            stats.misses.is_empty(),
            "round {round}: nothing was edited, but these pages were reparsed: {:?}",
            stats.misses
        );
        assert!(stats.hits > 0, "round {round}: the cache did nothing");
    }
    reset_for_tests();
}

/// Scenario 1: an edit to a directly transcluded page reparses its embedder,
/// and NOTHING else — not the page it itself embeds (invalidation travels up
/// the embed graph, never down) and not an unrelated leaf.
///
/// The exact-set assertion is what subsumes the old
/// `a_leaf_edit_reparses_only_that_page`: "only the affected set reparses" is
/// the same claim, stated over a fixture that also has an affected set to get
/// wrong.
#[test]
fn a_depth_one_transclusion_edit_reparses_its_embedder_and_nothing_else() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("depth1");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    // middle.md is embedded by top.md.
    let edited = root.join("middle.md");
    edit_body(&edited, "Middle body, edited.\n\n![[leaf]]");
    let stats = rebuild(&root_str, &[&edited]);

    assert!(stats.eligible, "{}", stats.reason);
    assert_eq!(
        stats.misses,
        ["middle.md", "top.md"],
        "the edited page and its embedder, and no other page"
    );
    reset_for_tests();
}

/// Scenario 2 — THE case the corrected design exists for. top → middle → leaf;
/// editing the leaf must reparse all three. A flat filter over `embed_deps`
/// pairs whose source is `top.md` would stop at `middle.md` and serve a stale
/// `top.md`.
#[test]
fn a_depth_two_transclusion_edit_reparses_every_ancestor() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("depth2");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    let edited = root.join("leaf.md");
    edit_body(&edited, "Leaf body, edited.");
    let stats = rebuild(&root_str, &[&edited]);

    assert!(stats.eligible, "{}", stats.reason);
    assert!(stats.missed("leaf.md"), "{:?}", stats.misses);
    assert!(stats.missed("middle.md"), "direct embedder: {:?}", stats.misses);
    assert!(
        stats.missed("top.md"),
        "TWO-HOP ancestor — the bug this design fixes: {:?}",
        stats.misses
    );
    assert!(!stats.missed("unrelated.md"), "{:?}", stats.misses);

    // Note on what makes `top.md` miss: the live resolver does NOT splice two
    // hops deep — `![[leaf]]` inside `middle.md` is still wikilink syntax when
    // `top.md`'s embed pass runs, so `top.md`'s own `embed_deps` records only
    // `middle.md`. The closure is built from the UNION of every page's pairs
    // (`middle.md` contributes `leaf.md → middle.md`), so `top.md` is
    // invalidated anyway. That is the conservative direction: the graph
    // over-approximates what is spliced, never under-approximates.
    reset_for_tests();
}

/// Scenario 3: a folder index's `url:` override reshapes `page_map` for a whole
/// subtree without touching any other file's bytes. The whole build's parse
/// cache is bypassed, not just the edited page's entry.
#[test]
fn a_url_frontmatter_edit_bypasses_the_cache_for_the_whole_build() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("url_override");
    write_site(&root);
    fs::create_dir_all(root.join("notes")).unwrap();
    fs::write(
        root.join("notes/index.md"),
        "---\ntitle: Notes\n---\n\nNotes index.\n",
    )
    .unwrap();
    fs::write(
        root.join("notes/one.md"),
        "---\ntitle: One\n---\n\nOne body.\n",
    )
    .unwrap();
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    // Sanity: a plain body edit here IS eligible, so the assertion below is
    // about the `url:` field and not about the fixture.
    let index = root.join("notes/index.md");
    edit_body(&index, "Notes index, edited.");
    assert!(rebuild(&root_str, &[&index]).eligible);

    let existing = fs::read_to_string(&index).unwrap();
    fs::write(&index, existing.replacen("---\n", "---\nurl: writing\n", 1)).unwrap();
    let stats = rebuild(&root_str, &[&index]);

    assert!(
        !stats.eligible,
        "a page_map-moving edit must disable the parse cache for the build"
    );
    assert!(
        stats.reason.contains("parse inputs"),
        "unexpected reason: {}",
        stats.reason
    );
    reset_for_tests();
}

/// Scenario 4a: an IMAGE in the batch. moss has no per-page asset-dependency
/// tracking, and image dimensions / LQIP / the `<picture><source>` wrap are
/// baked into HTML at parse time, so replaying a cached parse across an image
/// edit would serve stale variant markup. The whole build falls back
/// rather than guessing which pages care.
#[test]
fn an_image_in_the_batch_bypasses_the_cache() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("non_markdown");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    let md = root.join("unrelated.md");
    edit_body(&md, "Unrelated body, edited.");
    fs::create_dir_all(root.join("assets")).unwrap();
    let png = root.join("assets/photo.png");
    fs::write(&png, [0u8; 8]).unwrap();

    let stats = rebuild(&root_str, &[&md, &png]);
    assert!(
        !stats.eligible,
        "an image in the batch must disable the parse cache for the build"
    );

    // …and so must an extension nobody has proved parse-irrelevant. The
    // allowlist is the whole safety argument, so its default is DENY.
    // (`.moss/config.toml` is no probe: an edit that moves only its
    // fingerprinted keys is admitted.)
    let yaml = root.join("data.yaml");
    fs::write(&yaml, "key: value\n").unwrap();
    let stats = rebuild(&root_str, &[&yaml]);
    assert!(
        !stats.eligible,
        "an unlisted extension must disable the parse cache for the build"
    );
    reset_for_tests();
}

/// Scenario 4b: a stylesheet in the batch does NOT bypass the cache.
///
/// A `.css` edit cannot change any markdown file's parse — stylesheets are
/// referenced by the shell at render time via `css_version`, never read while
/// a document is parsed — and the render side gates them independently
/// (`FacadeCache::asset_versions` → `FullCause::AssetVersionsMoved`). Before
/// the allowlist this cost a real 217-file site 23-67s in the markdown phase
/// for a theme tweak, against 94ms for a markdown edit.
#[test]
fn a_stylesheet_edit_keeps_the_parse_cache_warm() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("stylesheet");
    write_site(&root);
    fs::create_dir_all(root.join(".moss/theme")).unwrap();
    let css = root.join(".moss/theme/custom.css");
    fs::write(&css, "body { color: #111; }\n").unwrap();
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    fs::write(&css, "body { color: #222; }\n").unwrap();
    let stats = rebuild(&root_str, &[&css]);

    assert!(stats.eligible, "a css-only batch must keep the cache: {}", stats.reason);
    assert!(
        stats.misses.is_empty(),
        "no markdown moved, so nothing should have been reparsed: {:?}",
        stats.misses
    );
    assert!(stats.hits > 0, "the cache did nothing");
    reset_for_tests();
}

/// `[site].heading_anchors` reaches `process_markdown_file` and changes
/// `html_content`, so it must be inside the parse-cache inputs fingerprint: a
/// `config.toml` edit keeps the cache, and this flag must still reparse every
/// page. The guard on the tuple in `render/blocking.rs`.
#[test]
fn a_heading_anchors_flip_reparses_every_page() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("heading_anchors");
    write_site(&root);
    fs::write(
        root.join("unrelated.md"),
        "---\ntitle: Unrelated\n---\n\n## A heading\n\nUnrelated body.\n",
    )
    .unwrap();
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    // Sanity: this same edit IS eligible while the flag holds still, so the
    // assertion below is about `heading_anchors` and not about the fixture.
    let edited = root.join("unrelated.md");
    edit_body(&edited, "## A heading\n\nUnrelated body, edited.");
    assert!(rebuild(&root_str, &[&edited]).eligible);

    moss::domain::config::save_site_bool(&root_str, "heading_anchors", false)
        .expect("write [site].heading_anchors = false");
    edit_body(&edited, "## A heading\n\nUnrelated body, edited again.");
    let stats = rebuild(&root_str, &[&edited, &MossPaths::new(&root).config()]);

    assert!(
        !stats.eligible,
        "a heading_anchors flip changes every page's HTML, so no cached parse \
         may be replayed — the inputs fingerprint must have moved"
    );
    assert!(
        stats.reason.contains("parse inputs"),
        "unexpected reason: {}",
        stats.reason
    );
    reset_for_tests();
}

/// One kill switch for all of the incremental build: `MOSS_NO_INCREMENTAL`
/// turns off the parse cache too. There is no `MOSS_NO_PARSE_CACHE`.
#[test]
fn moss_no_incremental_disables_the_parse_cache() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("kill_switch");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    let edited = root.join("unrelated.md");
    edit_body(&edited, "Unrelated body, edited.");

    // SAFETY: every test in this binary holds `ENV_LOCK` for its whole body.
    unsafe { std::env::set_var("MOSS_NO_INCREMENTAL", "1") };
    let stats = rebuild(&root_str, &[&edited]);
    unsafe { std::env::remove_var("MOSS_NO_INCREMENTAL") };

    assert!(!stats.eligible, "the kill switch must reach the parse cache");
    reset_for_tests();
}

/// A `Full` trigger — `moss build`, `moss preview`, deploy — never replays a
/// cached parse, however warm the cache is.
#[test]
fn a_full_trigger_never_replays_a_cached_parse() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("full_trigger");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    moss::build_sync(&root_str, false).expect("full build over a warm cache");
    let stats = last_stats().expect("stats");
    assert!(!stats.eligible);
    assert_eq!(stats.hits, 0);
    reset_for_tests();
}

/// Shadow mode is the rollout tool, not a kill switch: decisions are computed
/// and verified against the real parse, and nothing is replayed.
#[test]
fn shadow_mode_computes_decisions_without_replaying_them() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("shadow");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    let edited = root.join("leaf.md");
    edit_body(&edited, "Leaf body, edited in shadow mode.");

    // SAFETY: see above — the whole test body holds ENV_LOCK.
    unsafe { std::env::set_var("MOSS_PARSE_CACHE_SHADOW", "1") };
    let stats = rebuild(&root_str, &[&edited]);
    unsafe { std::env::remove_var("MOSS_PARSE_CACHE_SHADOW") };

    assert!(stats.shadow);
    assert!(stats.eligible, "{}", stats.reason);
    // The same decisions as the live run…
    assert!(stats.missed("leaf.md"));
    assert!(stats.missed("middle.md"));
    assert!(stats.missed("top.md"));
    assert!(stats.hits > 0);
    // …and every would-be hit really did match the parse that ran.
    assert!(
        stats.stale_hits.is_empty(),
        "shadow verification found stale would-be hits: {:?}",
        stats.stale_hits
    );
    reset_for_tests();
}


// ---------------------------------------------------------------------------
// Render-level proofs
//
// Everything above asserts `ParseCacheStats` — what the cache DECIDED. The two
// tests below assert what a reader would actually be served: the HTML bytes on
// disk after a real `generate_blocking_content` run. Post-implementation review
// flagged that the transclusion story had been verified only at the decision
// layer and traced (not executed) through to the render layer.
// ---------------------------------------------------------------------------

/// Collect every staged page's HTML, keyed by its path under the stage dir.
fn staged_pages(root: &Path) -> std::collections::BTreeMap<String, String> {
    let dir = stage_dir(root);
    let mut pages = std::collections::BTreeMap::new();
    for entry in walkdir::WalkDir::new(&dir).into_iter().filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if entry.file_type().is_file() && name.starts_with("index") && name.ends_with(".html") {
            let rel = entry.path().strip_prefix(&dir).unwrap().to_string_lossy().to_string();
            pages.insert(rel, fs::read_to_string(entry.path()).unwrap());
        }
    }
    pages
}

/// THE render-level proof for the transclusion story.
///
/// The parse-cache tests above assert reparse DECISIONS. This one asserts the
/// bytes a reader gets. Two claims, and a finding about the third:
///
/// 1. **A transcluded page's edit must reach its embedder's HTML on disk.**
///    `middle.md` embeds `leaf.md`; editing only `leaf.md` must land the new
///    text inside `middle/index.html`. This is the load-bearing one — the
///    entire `embed_deps` → `DepGraph::embed_closure` → parse-cache-invalidation
///    chain exists to make it true. Delete the closure check and `middle.md`
///    becomes a cache HIT whose replayed `html_content` still says "Leaf body."
///
/// 2. **Nothing anywhere goes stale.** Every staged page after the incremental
///    rebuild must be byte-identical to the same page after a `MOSS_NO_INCREMENTAL`
///    full rebuild — which disables the parse cache AND the render skip
///    at once. Any page the incremental path replayed or skipped incorrectly
///    shows up as a byte diff, no matter which of the two mechanisms did it.
///
/// FINDING: moss does **not** splice two hops.
/// `lower_transclusion_and_folder_wikilinks` lowers `![[…]]` to a
/// `<!-- moss-embed: -->` marker for the HOST page's body only; the bytes
/// `resolve_embeds` splices in from `middle.md` still contain raw `![[leaf]]`
/// wikilink syntax, which no later pass expands. `top/index.html` therefore
/// contains `Middle body.` and a literal, unexpanded `<!-- moss-embed:leaf.md -->`
/// — never leaf's text. So "the two-hop ancestor's HTML carries the leaf's new
/// content" is not a constructible assertion in this codebase; the two-hop
/// invalidation the parse cache performs is a conservative over-approximation
/// (correct, just not load-bearing), and claim 2 is what pins it.
#[test]
fn a_transclusion_edit_reaches_the_rendered_html_on_disk() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("render_level");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    let middle_html = stage_dir(&root).join("middle/index.html");
    let top_html = stage_dir(&root).join("top/index.html");
    assert!(
        fs::read_to_string(&middle_html).unwrap().contains("Leaf body."),
        "fixture check: middle/index.html must carry the transcluded leaf body"
    );
    assert!(
        fs::read_to_string(&top_html).unwrap().contains("Middle body."),
        "fixture check: top/index.html must carry the transcluded middle body"
    );

    // Edit ONLY the leaf, two hops below `top.md` and one below `middle.md`.
    let edited = root.join("leaf.md");
    edit_body(&edited, "Leaf body, EDITED-AT-RENDER-LEVEL.");
    let stats = rebuild(&root_str, &[&edited]);
    assert!(stats.eligible, "{}", stats.reason);
    assert!(stats.missed("middle.md"), "{:?}", stats.misses);
    assert!(stats.missed("top.md"), "{:?}", stats.misses);

    // Claim 1: the embedder's HTML on disk carries the new bytes.
    let after = fs::read_to_string(&middle_html).unwrap();
    assert!(
        after.contains("Leaf body, EDITED-AT-RENDER-LEVEL."),
        "the embedder's staged HTML did not pick up its transcluded page's edit"
    );
    assert!(
        !after.contains("Leaf body.<"),
        "the embedder's staged HTML still carries the pre-edit transclusion"
    );

    // Claim 2: every page matches what a fully non-incremental build produces.
    let incremental = staged_pages(&root);
    assert!(incremental.len() >= 5, "fixture check: {:?}", incremental.keys());

    // SAFETY: every test in this binary holds ENV_LOCK for its whole body.
    unsafe { std::env::set_var("MOSS_NO_INCREMENTAL", "1") };
    let full = std::panic::catch_unwind(|| {
        moss::build_sync(&root_str, false).expect("forced-full rebuild");
        staged_pages(&root)
    });
    unsafe { std::env::remove_var("MOSS_NO_INCREMENTAL") };
    let full = full.expect("forced-full rebuild panicked");

    assert_eq!(
        incremental.keys().collect::<Vec<_>>(),
        full.keys().collect::<Vec<_>>(),
        "the incremental build produced a different set of pages"
    );
    for (page, bytes) in &incremental {
        assert_eq!(
            bytes,
            &full[page],
            "STALE PAGE: {page} differs between the incremental rebuild and a \
             MOSS_NO_INCREMENTAL full rebuild"
        );
    }
    reset_for_tests();
}

/// A page whose image's `AssetRegistry` entry changed state between builds is
/// replayed byte-for-byte — the cache-hit path bakes in no registry state.
///
/// Why this needs its own harness: the registry only exists on the GUI/preview
/// path (`BuildServices::headless()` carries `assets: None`), so `build_sync`
/// cannot construct the scenario. This drives `generate_blocking_content`
/// directly with a live `Arc<AssetRegistry>`, the same wiring `pipeline::run`
/// gives a GUI build (as `instant_preview_media_parity_test.rs` does) — and
/// stops before the background encode worker runs, so the test owns every state
/// transition.
///
/// The scenario IS constructible and does happen in production: the encode
/// worker calls `set_ready` asynchronously, so a page's variant can be Pending
/// during build N and Ready during build N+1 with no source edit in between.
///
/// It is safe by construction, and this test pins the construction: the
/// `<picture><source srcset>`
/// wrap is gated on `is_raster_original(src)` — a pure EXTENSION test in
/// `moss_core::render::image` — and the URL is `to_webp(src)`, a pure string
/// rewrite. The registry reaches Loop A through exactly one channel,
/// `AssetSnapshot::variants` (built by `iter_registered_variants`), whose only
/// reader is `has_webp_for_source`, which has no call sites in the emission
/// path at all. That is the invariant as code: readiness is resolved at HTTP-request
/// time by `handle_asset_request`, never baked into parsed HTML.
///
/// Both directions are asserted — Pending→Ready and Pending→Failed, the one transition that DOES move `iter_registered_variants`
/// (Failed entries are skipped). If a future change wires
/// `variants` into emission, that second assertion is what fires.
#[test]
fn a_cache_hit_replay_is_byte_identical_across_asset_registry_state_changes() {
    use std::sync::Arc;

    use moss::build::manifest::PendingManifest;
    use moss::build::render::{generate_blocking_content, IncrementalGates, SiteConfig};
    use moss::types::assets::{AssetRegistry, AssetState};
    use moss::types::content::SiteHashes;
    use moss::types::services::BuildServices;

    /// One blocking build against a caller-owned registry. Returns the staged
    /// homepage HTML. `parse_cache` is the parse cache's only gate; the render
    /// skip is held OFF so every build here really re-renders the page from
    /// whatever parse it got — a carried-forward page would make the
    /// byte-equality assertions below vacuous.
    fn blocking_build(dir: &Path, registry: &Arc<AssetRegistry>, parse_cache: bool) -> String {
        let mut services = BuildServices::headless();
        services.assets = Some(registry.clone());
        let structure = moss::scan_folder(&dir.to_string_lossy()).expect("scan_folder");
        let staging = MossPaths::new(&dir).staging_dir();
        fs::create_dir_all(&staging).expect("create staging dir");
        let mut pending = PendingManifest::for_build(SiteHashes::default(), moss::build::cloud_ledger::InputEvidence::new(dir));
        generate_blocking_content(
            &moss::vault::paths::VaultRoot::resolve(dir),
            &structure,
            &staging,
            Some(&services),
            None,
            true,
            SiteConfig {
                incremental: IncrementalGates { render_skip: false, parse_cache, defer_image_placeholders: false },
                ..SiteConfig::default()
            },
            &mut pending,
        )
        .expect("generate_blocking_content");
        fs::read_to_string(staging.join("index.html")).expect("read staged index.html")
    }

    /// Every `.webp` URL the emitted HTML promises, in bare registry-key form.
    fn promised_webp_urls(html: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut search = 0;
        while let Some(rel) = html[search..].find("srcset=\"") {
            let start = search + rel + "srcset=\"".len();
            let Some(end) = html[start..].find('"') else {
                break;
            };
            for cand in html[start..start + end].split(',') {
                let url = cand.split_whitespace().next().unwrap_or("");
                let bare = url.trim_start_matches("./").trim_start_matches('/');
                if bare.ends_with(".webp") {
                    out.push(bare.to_string());
                }
            }
            search = start + end;
        }
        out.sort();
        out.dedup();
        out
    }

    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("asset_state");
    image::RgbImage::from_pixel(2000, 1500, image::Rgb([90, 120, 160]))
        .save(root.join("photo.jpg"))
        .expect("write raster fixture");
    fs::write(
        root.join("index.md"),
        "---\ntitle: Home\ndate: 2026-01-01\n---\n\nA photo:\n\n![a photo](photo.jpg)\n",
    )
    .unwrap();
    reset_for_tests();

    let registry = Arc::new(AssetRegistry::new());
    // Build 1 mints and writes back a `uid:`, so its cached hashes describe
    // bytes that no longer exist; build 2 is the steady state whose parse the
    // cache actually gets to replay.
    blocking_build(&root, &registry, true);
    let pending_html = blocking_build(&root, &registry, true);

    let promised = promised_webp_urls(&pending_html);
    assert!(
        !promised.is_empty(),
        "fixture check: the page must promise at least one webp variant URL"
    );
    for url in &promised {
        assert!(
            matches!(registry.get(url), Some(AssetState::Pending(_))),
            "fixture check: {url} should be Pending before the flip, is {:?}",
            registry.get(url)
        );
    }

    // Flip Pending → Ready. No markdown edit, no image edit — exactly what the
    // background encode worker does between two builds.
    for url in &promised {
        assert!(
            registry.set_ready(url.clone()),
            "{url} should have been a real Pending→Ready transition"
        );
    }

    // Build 3: the page is a cache HIT and its HTML must not have moved.
    let replayed_html = blocking_build(&root, &registry, true);
    let stats = last_stats().expect("stats");
    assert!(stats.eligible, "{}", stats.reason);
    assert!(
        !stats.missed("index.md"),
        "the page must be a cache HIT for this test to prove anything: {:?}",
        stats.misses
    );
    assert_eq!(
        replayed_html, pending_html,
        "the replayed page's HTML moved when only the AssetRegistry's state did"
    );

    // Build 4: the same registry state with the cache OFF. This is what makes
    // build 3 a proof rather than an echo — a fresh parse agrees, so the cache
    // is not merely repeating itself past a real change.
    let fresh_html = blocking_build(&root, &registry, false);
    assert_eq!(
        fresh_html, pending_html,
        "a FRESH parse disagrees across the Pending→Ready flip — the emitted \
         markup is registry-dependent and the parse cache cannot be sound"
    );

    // Pending→Failed: the one transition that moves `iter_registered_variants`.
    for url in &promised {
        registry.set_failed(url.clone(), moss::types::assets::Failure::encode("synthetic encode failure"));
    }
    let after_failed_fresh = blocking_build(&root, &registry, false);
    assert_eq!(
        after_failed_fresh, pending_html,
        "a FRESH parse disagrees across the Pending→Failed flip — emission has \
         become registry-dependent, so a cache-hit replay could bake in stale \
         variant state"
    );
    reset_for_tests();
}

/// The Settings switch "Floating navigation" writes `[site].floating_nav` and
/// the watcher rebuilds from that one `config.toml` path. The flag changes every
/// page's shell, which is rendered, and no page's parse: `floating_nav` is not
/// among the parse inputs the fingerprint holds, so the cached parses replay
/// while every page still gains the row.
#[test]
fn a_floating_nav_switch_keeps_the_parse_cache_and_renders_the_row() {
    let _guard = env_lock();
    let (root, _cleanup) = create_test_dir("floating_nav");
    write_site(&root);
    let root_str = root.to_string_lossy().to_string();
    seed(&root_str);

    moss::domain::config::save_site_bool(&root_str, "floating_nav", true)
        .expect("write [site].floating_nav = true");
    let config = MossPaths::new(&root).config();
    let stats = rebuild(&root_str, &[&config]);

    assert!(stats.eligible, "a shell-only config switch must keep the cache: {}", stats.reason);
    assert!(stats.misses.is_empty(), "no parse input moved: {:?}", stats.misses);
    assert!(stats.hits > 0, "the cache did nothing");
    for page in ["index.html", "top/index.html", "unrelated/index.html"] {
        let html = fs::read_to_string(stage_dir(&root).join(page)).unwrap();
        assert!(html.contains("data-header-morph="), "{page} lacks the row");
    }
    reset_for_tests();
}
