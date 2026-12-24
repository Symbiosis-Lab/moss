//! Full-build-equivalence tests for the surface-dependents narrowing
//! (`build::render::incremental::dependents`).
//!
//! The claim under test: for every one of the six non-graph channels a
//! page's surface is load-bearing for (site nav, breadcrumbs, series
//! siblings, homepage title, folder-embed listings, and the classified/
//! unclassified boundary itself), an INCREMENTAL rebuild after a single-field
//! edit must serve byte-identical output to a FROM-SCRATCH full build of the
//! same edited vault. `verdict_tests.rs` pins the render-SET math in
//! isolation; this file is the end-to-end check that the real pipeline
//! (scan -> parse -> render -> emit -> slot injection) agrees with it on
//! actual bytes, not just on which paths a `RenderVerdict` names.
//!
//! Every page in the output tree is compared, not just the edited one — a
//! narrowing bug's symptom is exactly a page NOBODY thought to check staying
//! stale.

use moss_build::moss_paths::MossPaths;
use std::path::{Path, PathBuf};

#[path = "it/copy_dir.rs"]
mod copy_dir;

/// A fixed instant for every fixture file's mtime, so two independently
/// written copies of the same content hash identically end to end — a
/// source mtime can fold into a content hash downstream (`copy_dir.rs`'s own
/// doc comment, re: `og_card.rs`'s cover-image hash), and this suite writes
/// each tree with `std::fs::write` rather than a single `copy_dir_recursive`
/// call, so nothing else pins that timestamp for it.
fn fixed_mtime() -> std::time::SystemTime {
    std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)
}

fn write(root: &Path, rel: &str, contents: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, contents).unwrap();
    std::fs::File::open(&path).unwrap().set_modified(fixed_mtime()).unwrap();
}

/// A rich fixture covering every channel under test: nav items in two
/// languages, breadcrumbs on, nested folders with index pages (two levels),
/// a series folder, a tag page and a place page (both term-derived), a
/// translated pair (`about.md` / `zh-hans/about.md`, matched by stem across
/// language trees), an inline folder-embed listing on the homepage, and a
/// homepage with a title.
fn write_vault(root: &Path) {
    write(
        root,
        ".moss/config.toml",
        r#"schema_version = 6

[site]
lang = "en"

[terms.tags]
fields = ["tags"]
title = "Tags"

[terms.places]
type = "place"
fields = ["location"]
title = "Places"
"#,
    );
    write(
        root,
        ".moss/places.toml",
        r#"["Riverside"]
lat = 1.0
lng = 2.0
precision = "city"
"#,
    );

    write(
        root,
        "index.md",
        r#"---
title: Riverside Notes
uid: home-en
lang: en
breadcrumb: true
---

# Riverside Notes

The homepage, with an inline folder-embed listing of the writings folder.

![[/writings/]]
"#,
    );
    write(
        root,
        "about.md",
        r#"---
title: About
uid: about-en
lang: en
nav: true
order: 10
---

About this site.
"#,
    );
    write(
        root,
        "contact.md",
        r#"---
title: Contact
uid: contact-en
lang: en
nav: true
order: 20
---

Contact us.
"#,
    );

    write(
        root,
        "writings/index.md",
        r#"---
title: Writings
uid: writings-index
lang: en
---

# Writings

A nested folder index.
"#,
    );
    write(
        root,
        "writings/alpha.md",
        r#"---
title: Alpha
uid: writings-alpha
lang: en
tags:
  - craft
location:
  - Riverside
---

Alpha's own body.
"#,
    );
    write(
        root,
        "writings/beta.md",
        r#"---
title: Beta
uid: writings-beta
lang: en
---

Beta's own body.
"#,
    );
    write(
        root,
        "writings/deep/index.md",
        r#"---
title: Deep
uid: writings-deep-index
lang: en
---

# Deep

A second level of nesting, so a breadcrumb trail has more than one middle
segment to carry.
"#,
    );
    write(
        root,
        "writings/deep/leaf.md",
        r#"---
title: Leaf
uid: writings-deep-leaf
lang: en
---

The deepest page.
"#,
    );

    write(
        root,
        "series/index.md",
        r#"---
title: Series
uid: series-index
lang: en
series: true
---

# Series

A series folder — its direct children form a reading-order chain.
"#,
    );
    write(
        root,
        "series/part-1.md",
        r#"---
title: Part One
uid: series-part-1
lang: en
order: 1
---

The first step.
"#,
    );
    write(
        root,
        "series/part-2.md",
        r#"---
title: Part Two
uid: series-part-2
lang: en
order: 2
---

The second step.
"#,
    );
    write(
        root,
        "series/part-3.md",
        r#"---
title: Part Three
uid: series-part-3
lang: en
order: 3
---

The third step.
"#,
    );

    // A series reading through its subfolders: the last page of one group
    // links to the first page of the next.
    for (rel, title, extra) in [
        ("guide/index.md", "Guide", "series: true\nchildren_depth: all\nsort: order\n"),
        ("guide/basics/index.md", "Basics", "order: 1\nsort: order\n"),
        ("guide/basics/one.md", "One", "order: 1\n"),
        ("guide/basics/two.md", "Two", "order: 2\n"),
        ("guide/more/index.md", "More", "order: 2\nsort: order\n"),
        ("guide/more/three.md", "Three", "order: 1\n"),
    ] {
        write(root, rel, &format!("---\ntitle: {title}\nlang: en\n{extra}---\n\n{title}.\n"));
    }

    write(
        root,
        "zh-hans/index.md",
        r#"---
title: 河岸笔记
uid: home-zh
lang: zh-hans
---

欢迎来到这个网站。这是中文主页。
"#,
    );
    write(
        root,
        "zh-hans/about.md",
        r#"---
title: 关于
uid: about-zh
lang: zh-hans
---

关于这个网站。
"#,
    );

    // Two footer-only pages (not nav items) so an order edit has a second
    // entry to reorder past — with only one, the footer's rendered HTML
    // would be identical either way and the scenario below would prove
    // nothing.
    write(
        root,
        "support.md",
        r#"---
title: Support Us
uid: footer-support
lang: en
nav: false
footer: true
order: 5
---

A footer-only link, not in the nav.
"#,
    );
    write(
        root,
        "donate.md",
        r#"---
title: Donate
uid: footer-donate
lang: en
nav: false
footer: true
order: 15
---

A second footer-only link, so an order change is observable.
"#,
    );

    // A `writings/` child carrying only untyped custom frontmatter
    // (`external_url:`/`publisher:`, `child_list.rs`'s `external_url`/
    // `publisher` helpers) — shown on both `writings/index.html`'s own
    // listing and the homepage's `![[/writings/]]` folder embed.
    write(
        root,
        "writings/gamma.md",
        r#"---
title: Gamma
uid: writings-gamma
lang: en
external_url: https://example.com/gamma
publisher: Example Press
---

Gamma is syndicated from elsewhere.
"#,
    );

    // A row with no page (`partial: true` + `listed: true`): it lives only in
    // the `writings/` listing and the homepage's embed of it.
    write(
        root,
        "writings/delta.md",
        r#"---
title: Delta
uid: writings-delta
lang: en
partial: true
listed: true
---
"#,
    );
}

/// Reconstruction of the desktop app's `moss::build_sync` from moss-build's
/// own public API — same shape `snapshot_tests.rs` uses, parameterized by
/// `trigger` so a second call against the same folder can pass
/// `BuildTrigger::ContentOnly` and actually engage the incremental skip
/// (`IncrementalGates::render_skip`, decided from the trigger in
/// `build/incremental_gates.rs`, not from watch mode).
fn build(folder_path: &str, trigger: moss_build::build::BuildTrigger) -> Result<String, String> {
    build_with_site_url(folder_path, trigger, None)
}

fn build_with_site_url(
    folder_path: &str,
    trigger: moss_build::build::BuildTrigger,
    site_url_override: Option<&str>,
) -> Result<String, String> {
    use moss_build::build::{run_pipeline, PipelineConfig, PluginMode};
    use moss_build::cli::host::cli_host_ports;
    use moss_build::vault_root::VaultRoot;

    let source = PathBuf::from(folder_path);
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&source),
        progress: moss_build::build::stdout_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: cli_host_ports(&moss_build::system::folder_session::FolderSession::new(std::path::PathBuf::from(folder_path))),
        trigger, reason: None,
        exits_after_build: true,
        site_url_override: site_url_override.map(str::to_string),
        server_port: None,
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }))
}

fn staging_dir(root: &Path) -> PathBuf {
    MossPaths::new(root).staging_dir()
}

/// Every file under `dir`, keyed by its path relative to `dir`.
fn list_files(dir: &Path) -> std::collections::BTreeMap<String, PathBuf> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let rel = e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
            (rel, e.path().to_path_buf())
        })
        .collect()
}

/// Byte-compare every file in two build output trees. Panics with a message
/// naming every divergence, missing file, and extra file — not just the
/// first one — so a single run pins the whole shape of a failure.
#[track_caller]
fn assert_trees_byte_identical(scenario: &str, incremental_root: &Path, full_root: &Path) {
    // `_moss/og/<hash>.png` is content-addressed and, confirmed by direct
    // comparison against a two-FULL-build sequence (which produces exactly
    // the same 14 files a single full build does), reused/kept rather than
    // swept when a build is incremental — the stale-file sweep for image
    // outputs runs on a Full build, not a `ContentOnly` one. That is a
    // property of the pre-existing carry-forward machinery
    // (`render/blocking.rs`'s `to_carry` loop registers a carried page's
    // HTML manifest entry but not its card's `ImageOutputs` entry), present
    // for any incremental rebuild regardless of this narrowing, and not
    // something this file's scenarios fix. A leftover card is unreferenced
    // by any page's HTML (checked directly), so it is inert, not stale
    // content — exclude the directory from the extra/missing check; every
    // OTHER path, including
    // every page's own HTML, still has to match exactly.
    let is_content_addressed_cache = |rel: &str| rel.starts_with("_moss/og/");

    let incremental = list_files(&staging_dir(incremental_root));
    let full = list_files(&staging_dir(full_root));

    let mut problems: Vec<String> = Vec::new();
    for (rel, full_path) in &full {
        match incremental.get(rel) {
            None => problems.push(format!("missing from the incremental build: {rel}")),
            Some(inc_path) => {
                let a = std::fs::read(inc_path).unwrap();
                let b = std::fs::read(full_path).unwrap();
                if a != b {
                    problems.push(format!(
                        "DIVERGES: {rel} ({} bytes incremental vs {} bytes full)",
                        a.len(),
                        b.len()
                    ));
                }
            }
        }
    }
    for rel in incremental.keys() {
        if !full.contains_key(rel) && !is_content_addressed_cache(rel) {
            problems.push(format!("extra in the incremental build, absent from full: {rel}"));
        }
    }

    assert!(
        problems.is_empty(),
        "[{scenario}] incremental vs from-scratch full build diverged:\n{}",
        problems.join("\n")
    );
}

struct Scenario<'a> {
    name: &'a str,
    /// Applied to BOTH the incremental tree (after its first full build) and
    /// the fresh tree (before its only, full build).
    edit: fn(&Path),
    /// The source path the edit touched — the trigger a real autosave would
    /// carry.
    changed: &'a str,
}

/// Every test in this file that calls `build()` holds this for its whole
/// scenario. Only `nav_weight_edit_verdict_log_shows_a_narrowed_incremental_render`
/// actually needs exclusivity (it reads a GLOBAL, process-wide log capture,
/// which every other test's builds would otherwise also write into) — but
/// gating every scenario on the same lock is what makes that guarantee hold
/// regardless of run order or `--test-threads`, rather than depending on
/// this file's current test list never growing another log-reading test.
static SEQUENTIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn run_scenario(s: &Scenario<'_>) {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let tmp = tempfile::tempdir().unwrap();
    let incremental_root = tmp.path().join("incremental");
    let full_root = tmp.path().join("full");

    write_vault(&incremental_root);
    let baseline = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(baseline.is_ok(), "[{}] baseline full build failed: {:?}", s.name, baseline);

    (s.edit)(&incremental_root);
    let changed_path = incremental_root.join(s.changed);
    let incremental_result = build(
        &incremental_root.to_string_lossy(),
        moss_build::build::BuildTrigger::ContentOnly(vec![changed_path]),
    );
    assert!(incremental_result.is_ok(), "[{}] incremental rebuild failed: {:?}", s.name, incremental_result);

    write_vault(&full_root);
    (s.edit)(&full_root);
    let full_result = build(&full_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(full_result.is_ok(), "[{}] from-scratch full build failed: {:?}", s.name, full_result);

    assert_trees_byte_identical(s.name, &incremental_root, &full_root);
}

fn edit_frontmatter(root: &Path, rel: &str, from: &str, to: &str) {
    let path = root.join(rel);
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.contains(from), "fixture drift: {rel} no longer contains {from:?}");
    let edited = content.replacen(from, to, 1);
    std::fs::write(&path, edited).unwrap();
    // Advance past `fixed_mtime()` so a parse-cache/facade path that happens
    // to read mtime (none currently do for markdown; belt and suspenders)
    // sees a real change, and so this write can never collide with the
    // timestamp every unedited sibling file still carries.
    std::fs::File::open(&path)
        .unwrap()
        .set_modified(fixed_mtime() + std::time::Duration::from_secs(1))
        .unwrap();
}

// ---- title edits on every role the design's dependency table names --------

#[test]
fn title_edit_on_a_leaf_article() {
    run_scenario(&Scenario {
        name: "title: leaf article",
        edit: |root| edit_frontmatter(root, "writings/beta.md", "title: Beta", "title: Beta Renamed"),
        changed: "writings/beta.md",
    });
}

#[test]
fn title_edit_on_a_pageless_listing_entry() {
    run_scenario(&Scenario {
        name: "title: page-less listing entry",
        edit: |root| edit_frontmatter(root, "writings/delta.md", "title: Delta", "title: Delta Renamed"),
        changed: "writings/delta.md",
    });
}

#[test]
fn a_pageless_listing_entry_leaves_its_listing() {
    run_scenario(&Scenario {
        name: "listed: page-less entry leaves its listing",
        edit: |root| edit_frontmatter(root, "writings/delta.md", "listed: true", "listed: false"),
        changed: "writings/delta.md",
    });
}

#[test]
fn title_edit_on_a_folder_index_page() {
    run_scenario(&Scenario {
        name: "title: folder-index page",
        edit: |root| edit_frontmatter(root, "writings/index.md", "title: Writings", "title: Writings Renamed"),
        changed: "writings/index.md",
    });
}

#[test]
fn title_edit_on_a_nav_item() {
    run_scenario(&Scenario {
        name: "title: nav item",
        edit: |root| edit_frontmatter(root, "about.md", "title: About", "title: About Renamed"),
        changed: "about.md",
    });
}

#[test]
fn title_edit_on_a_series_member() {
    run_scenario(&Scenario {
        name: "title: series member",
        edit: |root| edit_frontmatter(root, "series/part-1.md", "title: Part One", "title: Part One Renamed"),
        changed: "series/part-1.md",
    });
}

#[test]
fn weight_edit_moves_a_page_across_a_series_group_boundary() {
    // `two` was the last of its group, so `three`'s previous; now `one` is.
    run_scenario(&Scenario {
        name: "order: deep series member",
        edit: |root| edit_frontmatter(root, "guide/basics/two.md", "order: 2", "order: 0"),
        changed: "guide/basics/two.md",
    });
}

#[test]
fn a_subfolder_turning_its_own_series_on_takes_its_pages_back() {
    // `three` leaves the guide's chain for its own folder's, so `two` loses its next.
    run_scenario(&Scenario {
        name: "series: deep series subfolder",
        edit: |root| edit_frontmatter(root, "guide/more/index.md", "sort: order", "sort: order\nseries: true"),
        changed: "guide/more/index.md",
    });
}

#[test]
fn weight_edit_reorders_the_groups_of_a_series() {
    run_scenario(&Scenario {
        name: "order: deep series group",
        edit: |root| edit_frontmatter(root, "guide/more/index.md", "order: 2", "order: 0"),
        changed: "guide/more/index.md",
    });
}

#[test]
fn title_edit_on_the_homepage() {
    run_scenario(&Scenario {
        name: "title: homepage",
        edit: |root| edit_frontmatter(root, "index.md", "title: Riverside Notes", "title: Riverside Notes Renamed"),
        changed: "index.md",
    });
}

#[test]
fn title_edit_on_a_translated_page() {
    run_scenario(&Scenario {
        name: "title: translated page",
        edit: |root| edit_frontmatter(root, "zh-hans/about.md", "title: 关于", "title: 关于我们"),
        changed: "zh-hans/about.md",
    });
}

#[test]
fn title_edit_on_a_page_listed_in_a_folder_embed() {
    // `writings/alpha.md` is both an inline `![[/writings/]]` embed member
    // (homepage) and an auto-listed child of `writings/index.md`'s own
    // folder-embed — the same page satisfies both readings of "listed in a
    // folder embed."
    run_scenario(&Scenario {
        name: "title: folder-embed member",
        edit: |root| edit_frontmatter(root, "writings/alpha.md", "title: Alpha", "title: Alpha Renamed"),
        changed: "writings/alpha.md",
    });
}

// ---- the other classified fields ------------------------------------------

#[test]
fn label_edit_on_a_folder_index() {
    // moss has no independently-authored `label:` frontmatter key — `doc.label`
    // (the chrome text nav/breadcrumbs/listings show) is always the "chrome
    // label cascade" computed from `title:` (else the filename), never a
    // separate field an author sets on its own
    // (`markdown/pipeline.rs`'s `label`/`heading::compute` — confirmed by
    // grepping every `.label =`/`label:` assignment in production code: none
    // read a `label:` key). So on a REAL page the only way to move `label`
    // is the same edit as `title_edit_on_a_folder_index_page` — this
    // scenario is kept separate anyway: on THIS folder (not nav-eligible,
    // not a home) it isolates the breadcrumb-ancestor channel from the nav/
    // homepage-title channels a title edit could otherwise also touch.
    run_scenario(&Scenario {
        name: "label: folder index (breadcrumb ancestor)",
        edit: |root| edit_frontmatter(root, "writings/index.md", "title: Writings", "title: Writings Renamed"),
        changed: "writings/index.md",
    });
}

#[test]
fn lang_change_on_a_nav_item() {
    run_scenario(&Scenario {
        name: "lang: nav item",
        edit: |root| edit_frontmatter(root, "contact.md", "lang: en", "lang: zh-hans"),
        changed: "contact.md",
    });
}

#[test]
fn weight_change_on_a_nav_item() {
    // Crosses `contact.md`'s order (20), not just moves within it — a
    // same-side reweigh leaves the nav bar's rendered ORDER unchanged on
    // every other page, which would make this scenario pass even with the
    // nav-globals channel ablated away. The point of this edit is that the
    // link sequence in every OTHER "en" page's nav bar visibly flips.
    run_scenario(&Scenario {
        name: "order: nav item",
        edit: |root| edit_frontmatter(root, "about.md", "order: 10", "order: 25"),
        changed: "about.md",
    });
}

#[test]
fn location_change_refreshes_generated_place_map_pages() {
    run_scenario(&Scenario {
        name: "location: generated place map member",
        edit: |root| edit_frontmatter(root, "writings/alpha.md", "Riverside", "North Shore"),
        changed: "writings/alpha.md",
    });
}

// ---- the fail-safe: an unclassified field must still be provably safe -----

#[test]
fn unclassified_field_edit_stays_safe_via_the_full_render_fallback() {
    // `sidebar:` is not in the classified set (`dependents::field_is_classified`),
    // so this build takes the OLD path — `FullCause::SurfaceChanged`, render
    // everything — pinned directly at `verdict_tests.rs`'s
    // `an_unclassified_field_edit_still_forces_full`. What this integration
    // test adds is the same byte-equivalence guarantee for that path: a
    // full-render bypass is trivially safe (every page is re-rendered, none
    // carried), and this proves the fixture's plumbing doesn't quietly
    // disagree.
    run_scenario(&Scenario {
        name: "unclassified: sidebar",
        edit: |root| edit_frontmatter(root, "writings/deep/index.md", "title: Deep", "title: Deep\nsidebar: writings"),
        changed: "writings/deep/index.md",
    });
}

#[test]
fn weight_edit_on_a_footer_page() {
    // `order` is classified only when `doc.footer != Some(true)`
    // (`dependents::field_is_classified`) — a footer page's own order
    // feeds `generate_footer`'s sort order on EVERY other page's rendered
    // footer, a whole-corpus channel nothing here narrows. Reordering
    // `support.md` past `donate.md` (order 5 -> 20, `donate.md` is 15) must
    // take the Full fallback so every other page's footer actually reorders.
    run_scenario(&Scenario {
        name: "footer: order reorders past a sibling",
        edit: |root| edit_frontmatter(root, "support.md", "order: 5", "order: 20"),
        changed: "support.md",
    });
}

#[test]
fn custom_key_edit_on_a_page_shown_on_anothers_listing_card() {
    // `publisher:` has no typed struct field — it is read straight out of
    // `raw_frontmatter` by `child_list.rs`'s `publisher()` helper, on
    // whichever page hosts a listing that shows this child's card
    // (`writings/index.html`'s own listing, and the homepage's
    // `![[/writings/]]` embed). Proves the fix for the raw_frontmatter
    // confound — stripping the eight TYPED keys before the surface hash —
    // left an UNTYPED key's own value still reaching the pre-existing
    // listing-group digest (`listing::project_child`, which hashes the
    // whole stripped `ParsedDocument`, `raw_frontmatter` included) that
    // updates a card on its host.
    run_scenario(&Scenario {
        name: "custom key: publisher on a listed child",
        edit: |root| edit_frontmatter(root, "writings/gamma.md", "publisher: Example Press", "publisher: New Press"),
        changed: "writings/gamma.md",
    });
}

// ---- proof the narrowing actually engages, not just that it is safe -------
//
// Every scenario above proves SAFETY: incremental and from-scratch-full
// output match. None of them by itself proves the narrowing ever fired
// rather than every build quietly taking the old blanket `Full` path (which
// would ALSO pass every byte-comparison above, trivially). This is not a
// hypothetical: the fixture's own `raw_frontmatter` catch-all field
// initially reproduced exactly that trap — every frontmatter edit moved it
// alongside the named field being tested, so `FullCause::SurfaceChanged`
// fired every time regardless of classification, and the whole ablation
// pass below was silently testing nothing until `facade::surface_debug`
// started stripping the typed keys back out of it
// (`dependents::strip_typed_frontmatter_keys`). This test is what would have
// caught that: it reads the verdict's own log line rather than trusting the
// output comparison alone.

struct CapturingLogger {
    lines: std::sync::Mutex<Vec<String>>,
}

static CAPTURE: std::sync::OnceLock<CapturingLogger> = std::sync::OnceLock::new();
static INSTALL: std::sync::Once = std::sync::Once::new();

impl log::Log for CapturingLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) && record.target() == "incremental" {
            self.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}

/// Install the capturing logger once per process and return its handle.
/// `log::set_boxed_logger` is a single global assignment, so this is the
/// only logger any test in this binary gets — fine here, since this file's
/// other tests don't depend on log output at all.
fn capture() -> &'static CapturingLogger {
    let logger = CAPTURE.get_or_init(|| CapturingLogger { lines: std::sync::Mutex::new(Vec::new()) });
    INSTALL.call_once(|| {
        log::set_max_level(log::LevelFilter::Info);
        let _ = log::set_logger(logger);
    });
    logger
}

/// A nav-eligible page's `order` edit must produce an `Incremental` verdict
/// that actually skips pages — not merely "no divergence," which a
/// permanently-`Full` build would also produce.
#[test]
fn nav_weight_edit_verdict_log_shows_a_narrowed_incremental_render() {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let logger = capture();
    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();

    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("incremental");
    write_vault(&root);
    let baseline = build(&root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(baseline.is_ok(), "{baseline:?}");
    // The cold-cache first build legitimately logs "full render: skip
    // disabled" — clear it so only the SECOND build's verdict is under test.
    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();

    edit_frontmatter(&root, "about.md", "order: 10", "order: 25");
    let changed = root.join("about.md");
    let result = build(&root.to_string_lossy(), moss_build::build::BuildTrigger::ContentOnly(vec![changed]));
    assert!(result.is_ok(), "{result:?}");

    let lines = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let verdict_line = lines.iter().find(|l| l.contains("tracked pages"));
    assert!(
        verdict_line.is_some_and(|l| l.contains("by surface dependents") && !l.contains("skipping 0")),
        "expected a narrowed incremental verdict that actually skips pages, got: {lines:?}"
    );
    assert!(
        !lines.iter().any(|l| l.starts_with("full render:")),
        "a classified order edit must not take the Full fallback, got: {lines:?}"
    );
}

/// QR codes exist only on a site with Share on selected text.
const SELECTION_TOOLS_ON: &str = "schema_version = 6\n\n[site]\nlang = \"en\"\nselection_tools = true\n";

#[test]
fn a_deployed_site_without_selection_tools_carries_pages_that_have_no_code() {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let logger = capture();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("no-tools");
    write(&root, "index.md", "---\ntitle: Home\n---\n\nHome page.\n");
    write(&root, "notes/child.md", "---\ntitle: Child\n---\n\nFirst paragraph.\n");
    let site = Some("https://example.com");
    assert!(build_with_site_url(&root.to_string_lossy(), moss_build::build::BuildTrigger::Full, site).is_ok());
    assert!(!staging_dir(&root).join("qr").exists());

    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    let noop = build_with_site_url(
        &root.to_string_lossy(),
        moss_build::build::BuildTrigger::ContentOnly(vec![root.join("index.md")]),
        site,
    );
    assert!(noop.is_ok(), "{noop:?}");
    let log = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).join("\n");
    assert!(log.contains("0 generated folder indexes rendered, 1 carried"), "a page with no code to prove is carried:\n{log}");
}

#[test]
fn generated_folder_index_carries_with_its_qr_and_rerenders_for_child_excerpt_changes() {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let logger = capture();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("generated");
    write(&root, ".moss/config.toml", SELECTION_TOOLS_ON);
    write(&root, "index.md", "---\ntitle: Home\n---\n\nHome page.\n");
    write(&root, "notes/child.md", "---\ntitle: Child\n---\n\nFirst paragraph.\n\nTail.\n");

    let baseline = build_with_site_url(
        &root.to_string_lossy(),
        moss_build::build::BuildTrigger::Full,
        Some("https://example.com"),
    );
    assert!(baseline.is_ok(), "{baseline:?}");
    let generated_html = staging_dir(&root).join("notes/index.html");
    let generated_qr = staging_dir(&root).join("qr/notes.svg");
    assert!(generated_html.is_file());
    assert!(generated_qr.is_file());
    let previous_html = std::fs::read(&generated_html).unwrap();
    let previous_qr = std::fs::read(&generated_qr).unwrap();
    let qr_modified = fixed_mtime() + std::time::Duration::from_secs(24 * 60 * 60);
    std::fs::File::open(&generated_qr).unwrap().set_modified(qr_modified).unwrap();

    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    let noop = build_with_site_url(
        &root.to_string_lossy(),
        moss_build::build::BuildTrigger::ContentOnly(vec![root.join("index.md")]),
        Some("https://example.com"),
    );
    assert!(noop.is_ok(), "{noop:?}");
    let noop_log = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).join("\n");
    assert!(noop_log.contains("0 generated folder indexes rendered, 1 carried"), "{noop_log}");
    assert_eq!(std::fs::read(&generated_html).unwrap(), previous_html);
    assert_eq!(std::fs::read(&generated_qr).unwrap(), previous_qr);
    assert_eq!(std::fs::metadata(&generated_qr).unwrap().modified().unwrap(), qr_modified, "a carried QR must not be regenerated by the later bulk emission pass");

    for missing in [&generated_qr, &generated_html] {
        std::fs::remove_file(missing).unwrap();
        logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
        let repaired = build_with_site_url(
            &root.to_string_lossy(),
            moss_build::build::BuildTrigger::ContentOnly(vec![root.join("index.md")]),
            Some("https://example.com"),
        );
        assert!(repaired.is_ok(), "{repaired:?}");
        let repair_log = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).join("\n");
        assert!(repair_log.contains("1 generated folder indexes rendered, 0 carried"), "{repair_log}");
        assert!(generated_html.is_file());
        assert!(generated_qr.is_file());
    }

    edit_frontmatter(&root, "notes/child.md", "First paragraph.", "Updated first paragraph.");
    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    let changed = build_with_site_url(
        &root.to_string_lossy(),
        moss_build::build::BuildTrigger::ContentOnly(vec![root.join("notes/child.md")]),
        Some("https://example.com"),
    );
    assert!(changed.is_ok(), "{changed:?}");
    let changed_log = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).join("\n");
    assert!(changed_log.contains("1 generated folder indexes rendered, 0 carried"), "{changed_log}");

    let full_root = tmp.path().join("full");
    write(&full_root, ".moss/config.toml", SELECTION_TOOLS_ON);
    write(&full_root, "index.md", "---\ntitle: Home\n---\n\nHome page.\n");
    write(&full_root, "notes/child.md", "---\ntitle: Child\n---\n\nUpdated first paragraph.\n\nTail.\n");
    std::fs::File::open(full_root.join("notes/child.md"))
        .unwrap()
        .set_modified(fixed_mtime() + std::time::Duration::from_secs(1))
        .unwrap();
    let full = build_with_site_url(
        &full_root.to_string_lossy(),
        moss_build::build::BuildTrigger::Full,
        Some("https://example.com"),
    );
    assert!(full.is_ok(), "{full:?}");
    assert_trees_byte_identical("generated folder excerpt", &root, &full_root);

    // Isolate one generated page so the existing shadow verifier proves that
    // its pre-render bytes are compared with post-slot output, too.
    let verify_root = tmp.path().join("verify");
    write(&verify_root, "index.md", "---\ntitle: Home\n---\n\nHome page.\n");
    // A row with no page of its own gives its folder a generated index, the
    // one page here that is neither changed nor authored.
    write(&verify_root, "files/note.md", "---\ntitle: Note\npartial: true\nlisted: true\n---\n");
    let verify_baseline = build_with_site_url(
        &verify_root.to_string_lossy(),
        moss_build::build::BuildTrigger::Full,
        Some("https://example.com"),
    );
    assert!(verify_baseline.is_ok(), "{verify_baseline:?}");
    let previous_verify = std::env::var_os("MOSS_INCREMENTAL_VERIFY");
    std::env::set_var("MOSS_INCREMENTAL_VERIFY", "1");
    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    let verified = build_with_site_url(
        &verify_root.to_string_lossy(),
        moss_build::build::BuildTrigger::ContentOnly(vec![verify_root.join("index.md")]),
        Some("https://example.com"),
    );
    if let Some(previous) = previous_verify {
        std::env::set_var("MOSS_INCREMENTAL_VERIFY", previous);
    } else {
        std::env::remove_var("MOSS_INCREMENTAL_VERIFY");
    }
    assert!(verified.is_ok(), "{verified:?}");
    let verify_log = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).join("\n");
    assert!(verify_log.contains("1 carried pages verified byte-identical after slot injection"), "{verify_log}");
}

// ---- a placeholder arriving after the build that rendered without it -------

/// A PNG with a gradient, so its dominant colour and LQIP are its own.
fn write_png(root: &Path, rel: &str, tint: [u8; 3]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let img = image::RgbImage::from_fn(64, 48, |x, y| {
        image::Rgb([tint[0].wrapping_add(x as u8), tint[1].wrapping_add(y as u8), tint[2]])
    });
    img.save(&path).unwrap();
    std::fs::File::open(&path).unwrap().set_modified(fixed_mtime()).unwrap();
}

/// `write_vault`, plus one image in each place a placeholder reaches HTML:
/// a listing-card cover (`writings/alpha.md`'s `cover:`, shown on
/// `writings/index.html` and the homepage's folder embed), a hero and a
/// hand-built grid cell (`gallery.md`), and a body image on a translated
/// page (`zh-hans/about.md`).
fn write_image_vault(root: &Path) {
    write_vault(root);
    write_png(root, "writings/cover.png", [200, 40, 40]);
    write_png(root, "hero.png", [40, 200, 40]);
    write_png(root, "cell.png", [40, 40, 200]);
    write_png(root, "zh-hans/photo.png", [200, 200, 40]);
    edit_frontmatter(root, "writings/alpha.md", "title: Alpha\n", "title: Alpha\ncover: cover.png\n");
    write(
        root,
        "gallery.md",
        "---\ntitle: Gallery\nuid: gallery\nlang: en\n---\n\n\
         :::hero {image=\"hero.png\"}\nOverlay copy\n:::\n\n\
         :::grid\n![](cell.png)\n\nA hand-built cell.\n---\nA second plain cell.\n:::\n",
    );
    edit_frontmatter(root, "zh-hans/about.md", "关于这个网站。", "关于这个网站。\n\n![](photo.png)");
}

/// `build`, as the preview builds: image placeholders are deferred to the
/// background encoder, which fills them in for the NEXT build to read.
fn build_deferred(folder_path: &str, trigger: moss_build::build::BuildTrigger) -> Result<String, String> {
    use moss_build::build::{run_pipeline, PipelineConfig, PluginMode};
    use moss_build::cli::host::cli_host_ports;
    use moss_build::vault_root::VaultRoot;

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(run_pipeline(PipelineConfig {
        root: VaultRoot::resolve(&PathBuf::from(folder_path)),
        progress: moss_build::build::stdout_sink(),
        plugins: PluginMode::Skip,
        watch: false,
        start_server: false,
        host: cli_host_ports(&moss_build::system::folder_session::FolderSession::new(std::path::PathBuf::from(folder_path))),
        trigger, reason: None,
        exits_after_build: true,
        site_url_override: None,
        server_port: Some(1),
        admission_epoch: None,
        live_port: None,
        rename_pairs: Vec::new(),
    }))
}

/// The first edit after a cold start. The cold build rendered every image
/// without its dominant colour or LQIP; the encoder filled them in; the next
/// build sees them move with nothing about the images edited. That build is
/// incremental, and must still serve what a full build of the same state
/// serves: every page showing one of those images picks up its placeholder,
/// wherever on the page the image sits.
///
/// A body image, a hero, a grid cell and a folder embed are baked into the
/// page's own parsed body, so their placeholder moves the page's facade. A
/// listing card's cover is not — it is read from another page at render
/// time — so `writings/index.html` is the page only the placeholder channel
/// re-renders, and the one that goes stale without it.
#[test]
fn a_placeholder_arriving_after_a_cold_build_reaches_every_page_that_shows_the_image() {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let tmp = tempfile::tempdir().unwrap();
    let incremental_root = tmp.path().join("incremental");
    let full_root = tmp.path().join("full");
    let edit = |root: &Path| edit_frontmatter(root, "contact.md", "Contact us.", "Contact us today.");

    for root in [&incremental_root, &full_root] {
        write_image_vault(root);
        let cold = build_deferred(&root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
        assert!(cold.is_ok(), "cold build failed: {cold:?}");
        edit(root);
    }
    let incremental = build_deferred(
        &incremental_root.to_string_lossy(),
        moss_build::build::BuildTrigger::ContentOnly(vec![incremental_root.join("contact.md")]),
    );
    assert!(incremental.is_ok(), "incremental rebuild failed: {incremental:?}");
    let full = build_deferred(&full_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(full.is_ok(), "full rebuild failed: {full:?}");

    // Guard against a vacuous pass: the placeholders must actually have
    // arrived between the two builds, or there was nothing to carry stale.
    let gallery = std::fs::read_to_string(staging_dir(&full_root).join("gallery/index.html")).unwrap();
    assert!(gallery.contains("data:image/"), "the second build must see the LQIP the encoder wrote");

    assert_trees_byte_identical("placeholder arrival", &incremental_root, &full_root);
}


#[test]
fn generated_language_switchers_follow_publish_draft_publish_incrementally() {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let tmp = tempfile::tempdir().unwrap();
    let incremental_root = tmp.path().join("incremental");
    let full_root = tmp.path().join("full");
    let edition = "zh-hans/notes/story.md";
    for root in [&incremental_root, &full_root] {
        write(root, ".moss/config.toml", "[site]\nlang = \"en\"\n");
        write(root, "index.md", "---\ntitle: Garden\nuid: home-en\nlang: en\n---\nAn English homepage.");
        write(root, "notes/stable.md", "---\ntitle: Stable\nuid: stable-en\nlang: en\n---\nAn unchanged English page.");
    }
    for (step, draft) in [false, true, false].into_iter().enumerate() {
        for root in [&incremental_root, &full_root] {
            write(root, edition, &format!("---\ntitle: 故事\nuid: story-zh\nlang: zh-hans\ndraft: {draft}\n---\n这是故事。"));
        }
        let trigger = if step == 0 { moss_build::build::BuildTrigger::Full }
            else { moss_build::build::BuildTrigger::ContentOnly(vec![incremental_root.join(edition)]) };
        let incremental = build(&incremental_root.to_string_lossy(), trigger);
        assert!(incremental.is_ok(), "incremental step {step}: {incremental:?}");
        let full = build(&full_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
        assert!(full.is_ok(), "full step {step}: {full:?}");
        for path in ["index.html", "notes/index.html", "zh-hans/index.html", "zh-hans/notes/index.html"] {
            let page = staging_dir(&incremental_root).join(path);
            // An edition whose only page is a draft has no folder pages.
            if draft && path.starts_with("zh-hans/") {
                assert!(!page.exists(), "step {step}: {path} must go with its last published page");
                continue;
            }
            let html = std::fs::read_to_string(page).unwrap();
            assert_eq!(html.contains("nav-lang-toggle"), !draft,
                "step {step}: the generated/root switcher must follow published source eligibility on {path}");
        }
        assert_trees_byte_identical(&format!("language edition step {step}"), &incremental_root, &full_root);
    }
}

// ---- a page drawing another page's card through no link in its body -------

/// `work/b.md` is drawn as a card by pages that have no link to it in their
/// body: `next-reader.md` through a page field placed at `end`, and
/// `grid-reader.md` through a grid cell whose link is `/`-rooted.
/// `folder-reader.md` draws the `work/` folder's card, which counts the
/// pages beneath it. All three find their target only while
/// rendering. `work/other.md` keeps both pictures in use.
fn write_card_reader_vault(root: &Path) {
    write(root, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n\n[fields.next]\ntype = \"page\"\nplace = \"end\"\n");
    write(root, "index.md", "---\ntitle: Home\n---\n\nThe homepage.\n");
    write_png(root, "work/first.png", [200, 40, 40]);
    write_png(root, "work/second.png", [40, 40, 200]);
    write(root, "work/b.md", "---\ntitle: Bee\ndate: 2026-01-05\ncover: first.png\n---\n\nThe page every reader shows.\n");
    write(root, "work/other.md", "---\ntitle: Other\ndate: 2025-06-01\n---\n\n![](first.png)\n\n![](second.png)\n");
    write(root, "next-reader.md", "---\ntitle: Next Reader\nnext: \"[[b]]\"\n---\n\nA page whose end field names b.\n");
    write(root, "grid-reader.md", "---\ntitle: Grid Reader\n---\n\n:::grid\n[Bee](/work/b/)\n+++\nA plain cell.\n:::\n");
    write(root, "folder-reader.md", "---\ntitle: Folder Reader\n---\n\n:::grid \n[Work](/work/)\n+++\nA plain cell.\n:::\n");
}

/// An edit on `work/b.md` that the verdict classifies, so the build is
/// incremental and only the dependency edges decide who renders.
fn card_reader_scenario(name: &str, from: &str, to: &str) {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let logger = capture();
    let tmp = tempfile::tempdir().unwrap();
    let incremental_root = tmp.path().join("incremental");
    let full_root = tmp.path().join("full");

    write_card_reader_vault(&incremental_root);
    let baseline = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(baseline.is_ok(), "[{name}] {baseline:?}");
    for reader in ["next-reader/index.html", "grid-reader/index.html"] {
        let html = std::fs::read_to_string(staging_dir(&incremental_root).join(reader)).unwrap();
        assert!(html.contains("first") && html.contains("Bee"), "fixture drift: {reader} does not draw b's card");
    }
    let folder_card = std::fs::read_to_string(staging_dir(&incremental_root).join("folder-reader/index.html")).unwrap();
    assert!(folder_card.contains("2 articles"), "fixture drift: the folder card does not count its pages");
    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();

    edit_frontmatter(&incremental_root, "work/b.md", from, to);
    let changed = incremental_root.join("work/b.md");
    let result = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::ContentOnly(vec![changed]));
    assert!(result.is_ok(), "[{name}] {result:?}");
    let lines = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    assert!(
        lines.iter().any(|l| l.contains("tracked pages") && !l.contains("skipping 0")),
        "[{name}] the edit must take the incremental path, got: {lines:?}"
    );

    write_card_reader_vault(&full_root);
    edit_frontmatter(&full_root, "work/b.md", from, to);
    let full = build(&full_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(full.is_ok(), "[{name}] {full:?}");

    assert_trees_byte_identical(name, &incremental_root, &full_root);
}

#[test]
fn a_cover_edit_reaches_pages_that_draw_its_card_without_a_body_link() {
    card_reader_scenario("card readers: cover", "cover: first.png", "cover: second.png");
}

#[test]
fn a_title_edit_reaches_pages_that_draw_its_card_without_a_body_link() {
    card_reader_scenario("card readers: title", "title: Bee", "title: Bee Renamed");
}

#[test]
fn a_date_edit_reaches_pages_that_draw_its_card_without_a_body_link() {
    card_reader_scenario("card readers: date", "date: 2026-01-05", "date: 2027-03-09");
}

/// A draft leaves the count on its folder's card.
#[test]
fn a_draft_toggle_reaches_pages_that_draw_its_folders_card() {
    card_reader_scenario("card readers: draft", "date: 2026-01-05", "draft: true\ndate: 2026-01-05");
}

/// A page entering or leaving the site. `change` is applied to the
/// incremental tree after its first build and to a fresh tree before its only
/// one; the second build is told the `moved` paths as a structural batch, the
/// way the watcher reports a create, delete or rename. `replays` says whether
/// the batch lets the parse cache replay the pages it did not reach (a
/// picture still turns the cache off for the whole build), and `scoped`
/// whether the render carries the pages nothing moved (a folder's or home's
/// page entering or leaving still renders everything).
fn membership_scenario(name: &str, setup: fn(&Path), change: fn(&Path), moved: &[&str], replays: bool, scoped: bool) {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let logger = capture();
    let tmp = tempfile::tempdir().unwrap();
    let incremental_root = tmp.path().join("incremental");
    let full_root = tmp.path().join("full");

    setup(&incremental_root);
    let baseline = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(baseline.is_ok(), "[{name}] {baseline:?}");

    change(&incremental_root);
    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    let moved: Vec<PathBuf> = moved.iter().map(|p| incremental_root.join(p)).collect();
    let result = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::Structural(moved));
    assert!(result.is_ok(), "[{name}] {result:?}");
    let lines = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let replayed = lines.iter().any(|l| l.starts_with("parse cache: ") && l.contains(" pages replayed,") && !l.starts_with("parse cache: 0 of"));
    assert_eq!(replayed, replays, "[{name}] parse cache replay, got: {lines:?}");
    let carried = lines.iter().any(|l| l.contains("tracked pages") && !l.contains("skipping 0"));
    assert_eq!(carried, scoped, "[{name}] render carried pages, got: {lines:?}");

    setup(&full_root);
    change(&full_root);
    let full = build(&full_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(full.is_ok(), "[{name}] {full:?}");

    assert_trees_byte_identical(name, &incremental_root, &full_root);
}

/// `linker.md` names a page that does not exist yet in its body, and
/// `waiting-grid.md` in a grid cell, which finds its page only while rendering.
fn write_card_reader_vault_with_a_dangling_link(root: &Path) {
    write_card_reader_vault(root);
    write(root, "linker.md", "---\ntitle: Linker\n---\n\nSee [[Arrival]] when it lands.\n");
    write(root, "waiting-grid.md", "---\ntitle: Waiting Grid\n---\n\n:::grid\n[Arrival](/work/arrival/)\n+++\nA plain cell.\n:::\n");
}

/// `work/b.md` named in a body link (`body-linker.md`), a grid cell
/// (`grid-reader.md`) and counted on `work/`'s card (`folder-reader.md`),
/// but in no page's front matter.
fn write_card_reader_vault_with_a_body_link(root: &Path) {
    write_card_reader_vault(root);
    std::fs::remove_file(root.join("next-reader.md")).unwrap();
    write(root, "body-linker.md", "---\ntitle: Body Linker\n---\n\nSee [[b]] for the bee.\n");
}

#[test]
fn a_new_page_satisfies_a_dangling_link() {
    membership_scenario(
        "membership: add",
        write_card_reader_vault_with_a_dangling_link,
        |root| write(root, "work/arrival.md", "---\ntitle: Arrival\ndate: 2026-02-01\n---\n\nIt landed.\n"),
        &["work/arrival.md"], true, true,
    );
}

#[test]
fn a_deleted_page_leaves_every_page_that_named_or_counted_it() {
    membership_scenario(
        "membership: delete",
        write_card_reader_vault_with_a_body_link,
        |root| std::fs::remove_file(root.join("work/b.md")).unwrap(),
        &["work/b.md"], true, true,
    );
}

/// In a folder without an index the first file by name is its home: a page
/// added ahead of every other one in `work/` takes that election.
#[test]
fn a_page_added_first_by_name_in_a_folder_without_an_index() {
    membership_scenario(
        "membership: first by name",
        write_card_reader_vault,
        |root| write(root, "work/aardvark.md", "---\ntitle: Aardvark\ndate: 2026-02-01\n---\n\nFirst by name.\n"),
        &["work/aardvark.md"], true, true,
    );
}

/// A self-named folder note loses its folder's home to a new `index.md`.
#[test]
fn a_new_index_takes_its_folders_home_from_a_folder_note() {
    membership_scenario(
        "membership: new index",
        |root| {
            write_card_reader_vault(root);
            write(root, "notes/notes.md", "---\ntitle: Notes\n---\n\nThe folder note.\n");
            write(root, "notes/leaf.md", "---\ntitle: Leaf\n---\n\nSee [[notes]].\n");
        },
        |root| write(root, "notes/index.md", "---\ntitle: Notes Index\n---\n\nThe new home.\n"),
        &["notes/index.md"], true, false,
    );
}

#[test]
fn a_renamed_page_leaves_its_old_name_and_takes_its_new_one() {
    membership_scenario(
        "membership: rename",
        write_card_reader_vault_with_a_body_link,
        |root| std::fs::rename(root.join("work/b.md"), root.join("work/bee.md")).unwrap(),
        &["work/b.md", "work/bee.md"], true, true,
    );
}

#[test]
fn a_picture_added_after_a_page_named_it() {
    membership_scenario(
        "membership: picture",
        |root| {
            write_card_reader_vault(root);
            write(root, "work/later.md", "---\ntitle: Later\n---\n\n![A view](later.png)\n");
        },
        |root| write_png(root, "work/later.png", [40, 160, 40]),
        &["work/later.png"], false, false,
    );
}

/// A folder whose only home was a language variant gains its plain `index.md`:
/// the variant keeps the home's address but stops being the folder's page.
#[test]
fn a_new_index_turns_its_folders_language_home_into_a_variant() {
    membership_scenario(
        "membership: variant home",
        |root| {
            write_card_reader_vault(root);
            write(root, "notes/index.zh-hans.md", "---\ntitle: 筆記\n---\n\n中文首頁。\n");
            write(root, "notes/leaf.md", "---\ntitle: Leaf\n---\n\nA leaf.\n");
        },
        |root| write(root, "notes/index.md", "---\ntitle: Notes\n---\n\nThe English home.\n"),
        &["notes/index.md"],
        true,
        false,
    );
}

/// `next-reader.md` names `work/b.md` in front matter, so its front matter
/// reads differently once b is gone: an unclassified surface move.
#[test]
fn a_deleted_page_named_in_front_matter_renders_everything() {
    membership_scenario(
        "membership: delete named in front matter",
        write_card_reader_vault,
        |root| std::fs::remove_file(root.join("work/b.md")).unwrap(),
        &["work/b.md"],
        true,
        false,
    );
}

/// Two pages in `work/` carry `home: true`; the first by name is the home.
/// Deleting it hands the home to the other, which already exists, so no
/// generated folder page enters. The departed home's recorded kind renders
/// everything, and so does the heir's own surface, which moves with it.
#[test]
fn a_deleted_home_by_marker_renders_everything() {
    membership_scenario(
        "membership: delete home by marker",
        |root| {
            write_card_reader_vault(root);
            write(root, "work/a-front.md", "---\ntitle: Front\nhome: true\n---\n\nThe work folder.\n");
            write(root, "work/b-front.md", "---\ntitle: Second Front\nhome: true\n---\n\nAlso the work folder.\n");
        },
        |root| std::fs::remove_file(root.join("work/a-front.md")).unwrap(),
        &["work/a-front.md"],
        true,
        false,
    );
}

/// The site's first footnote: its sidenote script is linked from every page.
#[test]
fn a_new_page_with_a_feature_no_page_had_renders_everything() {
    membership_scenario(
        "membership: first footnote",
        write_card_reader_vault,
        |root| write(root, "work/noted.md", "---\ntitle: Noted\n---\n\nA claim.[^1]\n\n[^1]: Its source.\n"),
        &["work/noted.md"],
        true,
        false,
    );
}

/// The site's first `sidebar:` page: every page's `<html>` takes the sidebar
/// layout class while any page asks for it.
#[test]
fn a_new_page_asking_for_the_sidebar_layout_renders_everything() {
    membership_scenario(
        "membership: first sidebar page",
        write_card_reader_vault,
        |root| write(root, "work/side.md", "---\ntitle: Side\nsidebar: work\n---\n\nA page.\n"),
        &["work/side.md"],
        true,
        false,
    );
}

/// `children_motion` is outside `PageFeatures` but gates `marquee.js`, which
/// every page then links; the script's hash is in the asset key whether or
/// not it is linked, so only the asset set moves.
#[test]
fn a_new_page_with_the_first_marquee_renders_everything() {
    membership_scenario(
        "membership: first marquee",
        write_card_reader_vault,
        |root| write(root, "work/strip.md", "---\ntitle: Strip\nchildren_motion: marquee\n---\n\nA page.\n"),
        &["work/strip.md"],
        true,
        false,
    );
}

#[test]
fn a_new_page_with_the_first_subscribe_block_renders_everything() {
    membership_scenario(
        "membership: first subscribe block",
        write_card_reader_vault,
        |root| write(root, "work/letters.md", "---\ntitle: Letters\n---\n\nNews by email.\n\n:::subscribe\n:::\n"),
        &["work/letters.md"],
        true,
        false,
    );
}

// ---- random edit sequences --------------------------------------------------
//
// Each scenario above proves one edit on a fresh cache. A sequence also
// proves what a build persists for the next one: digests written by a full
// render are read by the scoped build after it. Every edit kind below moves
// something another page reads (its title in a listing or nav, its date in a
// dated rail, its terms, its place, a card's answer, membership, a site-wide
// feature), so every cross-page reader is exercised. After each step the
// incremental tree must be byte-identical to a from-scratch build of a copy
// of the same source.

/// The rich fixture plus the card readers: an `end` field, a grid cell and a
/// folder card naming `work/`, a dangling link and a grid cell waiting for
/// `work/arrival.md`.
fn write_sequence_vault(root: &Path) {
    write_card_reader_vault(root);
    write_vault(root);
    let config = std::fs::read_to_string(root.join(".moss/config.toml")).unwrap();
    write(root, ".moss/config.toml", &format!("{config}\n[fields.next]\ntype = \"page\"\nplace = \"end\"\n"));
    // `work/b.md` is named only in bodies, a grid cell and a folder card, so
    // its removal is judged page by page; a page named in front matter
    // renders everything when it goes.
    write(root, "next-reader.md", "---\ntitle: Next Reader\nnext: \"[[alpha]]\"\n---\n\nA page whose end field names alpha.\n");
    write(root, "linker.md", "---\ntitle: Linker\n---\n\nSee [[Arrival]] when it lands, and [[b]] meanwhile.\n");
    write(root, "waiting-grid.md", "---\ntitle: Waiting Grid\n---\n\n:::grid\n[Arrival](/work/arrival/)\n+++\nA plain cell.\n:::\n");
}

#[derive(Debug, Clone)]
enum SequenceEdit {
    Body(usize),
    Title(usize),
    Date(usize),
    Tags(usize, usize),
    Place(usize),
    Nav(usize),
    Footnote(usize),
    Sidebar(usize),
    Retarget(usize),
    Add(usize),
    Delete(usize),
    Rename(usize),
}

fn sequence_edit() -> impl proptest::strategy::Strategy<Value = SequenceEdit> {
    use proptest::prelude::*;
    let page = 0usize..64;
    prop_oneof![
        1 => page.clone().prop_map(SequenceEdit::Body),
        1 => page.clone().prop_map(SequenceEdit::Title),
        1 => page.clone().prop_map(SequenceEdit::Date),
        1 => (page.clone(), 0usize..3).prop_map(|(p, t)| SequenceEdit::Tags(p, t)),
        1 => page.clone().prop_map(SequenceEdit::Place),
        1 => page.clone().prop_map(SequenceEdit::Nav),
        1 => page.clone().prop_map(SequenceEdit::Footnote),
        1 => page.clone().prop_map(SequenceEdit::Sidebar),
        1 => page.clone().prop_map(SequenceEdit::Retarget),
        2 => page.clone().prop_map(SequenceEdit::Add),
        2 => page.clone().prop_map(SequenceEdit::Delete),
        2 => page.prop_map(SequenceEdit::Rename),
    ]
}

/// The markdown pages under `root`, outside `.moss/`, sorted.
fn pages(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if rel.starts_with(".moss") {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if rel.ends_with(".md") {
                out.push(rel);
            }
        }
    }
    out.sort();
    out
}

/// Sets (or replaces) one front-matter key, dropping the indented lines of a
/// block value it replaces.
fn set_field(root: &Path, rel: &str, key: &str, value: &str) {
    let text = std::fs::read_to_string(root.join(rel)).unwrap();
    let Some(rest) = text.strip_prefix("---\n") else {
        return write(root, rel, &format!("---\n{key}: {value}\n---\n\n{text}"));
    };
    let end = rest.find("\n---").map_or(0, |i| i + 1);
    let (front, body) = rest.split_at(end);
    let mut lines: Vec<String> = Vec::new();
    let mut skipping = false;
    for line in front.lines() {
        if skipping && (line.starts_with(' ') || line.starts_with('-')) {
            continue;
        }
        skipping = line.starts_with(&format!("{key}:"));
        if !skipping {
            lines.push(line.to_string());
        }
    }
    lines.push(format!("{key}: {value}"));
    write(root, rel, &format!("---\n{}\n{body}", lines.join("\n")));
}

fn field_of(root: &Path, rel: &str, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(root.join(rel)).ok()?;
    let front = text.strip_prefix("---\n")?.split("\n---").next()?;
    front.lines().find_map(|l| l.strip_prefix(&format!("{key}:")).map(|v| v.trim().to_string()))
}

/// Applies `edit` to the site at `root`; returns the trigger a watcher would
/// send for it.
fn apply_edit(root: &Path, step: usize, edit: &SequenceEdit) -> moss_build::build::BuildTrigger {
    use moss_build::build::BuildTrigger;
    let all = pages(root);
    let pick = |i: usize| all[i % all.len()].clone();
    let modified = |rel: &str| BuildTrigger::ContentOnly(vec![root.join(rel)]);
    // Three in four deletes and renames take a page other pages list, link
    // or show on a card; the rest take any page.
    let named = |i: usize| {
        let pool: Vec<&str> =
            ["work/b.md", "work/other.md", "writings/alpha.md"].into_iter().filter(|rel| root.join(rel).exists()).collect();
        if i % 4 != 0 && !pool.is_empty() { pool[i / 4 % pool.len()].to_string() } else { pick(i) }
    };
    match *edit {
        SequenceEdit::Body(i) => {
            let rel = pick(i);
            let text = std::fs::read_to_string(root.join(&rel)).unwrap();
            write(root, &rel, &format!("{text}\nA paragraph added at step {step}.\n"));
            modified(&rel)
        }
        SequenceEdit::Title(i) => {
            let rel = pick(i);
            set_field(root, &rel, "title", &format!("Retitled {step}"));
            modified(&rel)
        }
        SequenceEdit::Date(i) => {
            let rel = pick(i);
            set_field(root, &rel, "date", &format!("2026-0{}-1{}", 1 + step % 9, i % 10));
            modified(&rel)
        }
        SequenceEdit::Tags(i, t) => {
            let rel = pick(i);
            set_field(root, &rel, "tags", ["[craft]", "[river, craft]", "[]"][t]);
            modified(&rel)
        }
        SequenceEdit::Place(i) => {
            let rel = pick(i);
            let place = if field_of(root, &rel, "location").is_some_and(|v| !v.is_empty()) { "[]" } else { "[Riverside]" };
            set_field(root, &rel, "location", place);
            modified(&rel)
        }
        SequenceEdit::Nav(i) => {
            let rel = pick(i);
            set_field(root, &rel, "nav", "true");
            set_field(root, &rel, "order", &format!("{}", 5 + step));
            modified(&rel)
        }
        SequenceEdit::Footnote(i) => {
            let rel = pick(i);
            let text = std::fs::read_to_string(root.join(&rel)).unwrap();
            write(root, &rel, &format!("{text}\nA claim.[^s{step}]\n\n[^s{step}]: Its source.\n"));
            modified(&rel)
        }
        SequenceEdit::Sidebar(i) => {
            let rel = pick(i);
            set_field(root, &rel, "sidebar", "writings");
            modified(&rel)
        }
        SequenceEdit::Retarget(i) => {
            // Each card reader toggles between the two `work/` pages.
            let (rel, from, to) = if i % 2 == 0 {
                ("grid-reader.md", "/work/b/", "/work/other/")
            } else {
                ("next-reader.md", "[[alpha]]", "[[beta]]")
            };
            let Ok(text) = std::fs::read_to_string(root.join(rel)) else { return apply_edit(root, step, &SequenceEdit::Body(i)) };
            let edited = if text.contains(from) { text.replacen(from, to, 1) } else { text.replacen(to, from, 1) };
            write(root, rel, &edited);
            modified(rel)
        }
        SequenceEdit::Add(i) => {
            // Arrival satisfies a dangling link and a waiting grid cell; `aa`
            // takes `work/`'s first-by-name election; the others enter a
            // dated listing, a series and the other language.
            let pool = ["work/arrival.md", "work/aa.md", "writings/epsilon.md", "series/part-4.md", "zh-hans/contact.md"];
            let mut rel = pool[i % pool.len()].to_string();
            while root.join(&rel).exists() {
                rel = rel.replace(".md", "-x.md");
            }
            // Some carry what every page's shell reads: a sidebar, or a
            // footnote (never both, so neither hides the other).
            let (field, note) = match i % 3 {
                0 => ("sidebar: writings\n", ""),
                1 => ("", "[^1]\n\n[^1]: A note."),
                _ => ("", ""),
            };
            write(root, &rel, &format!("---\ntitle: Added {step}\ndate: 2026-03-0{}\n{field}---\n\nAn added page.{note}\n", 1 + step % 9));
            BuildTrigger::Structural(vec![root.join(&rel)])
        }
        SequenceEdit::Delete(i) => {
            let rel = named(i);
            std::fs::remove_file(root.join(&rel)).unwrap();
            BuildTrigger::Structural(vec![root.join(&rel)])
        }
        SequenceEdit::Rename(i) => {
            let rel = named(i);
            let to = rel.replace(".md", &format!("-r{step}.md"));
            std::fs::rename(root.join(&rel), root.join(&to)).unwrap();
            BuildTrigger::Structural(vec![root.join(&rel), root.join(&to)])
        }
    }
}

/// Copies the site's sources (every file outside `.moss/`, and `.moss/`'s own
/// top-level settings) with their mtimes, so a from-scratch build sees exactly
/// what the incremental one did.
fn copy_sources(from: &Path, to: &Path) {
    let mut stack = vec![from.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(from).unwrap();
            let in_moss = rel.starts_with(".moss");
            if path.is_dir() {
                if !in_moss {
                    stack.push(path);
                } else if rel == Path::new(".moss") {
                    for setting in std::fs::read_dir(&path).unwrap() {
                        let setting = setting.unwrap().path();
                        if setting.is_file() {
                            copy_with_mtime(&setting, &to.join(setting.strip_prefix(from).unwrap()));
                        }
                    }
                }
            } else {
                copy_with_mtime(&path, &to.join(rel));
            }
        }
    }
}

fn copy_with_mtime(from: &Path, to: &Path) {
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::copy(from, to).unwrap();
    let mtime = std::fs::metadata(from).unwrap().modified().unwrap();
    std::fs::File::options().write(true).open(to).unwrap().set_modified(mtime).unwrap();
}

fn run_sequence(edits: &[SequenceEdit]) {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let tmp = tempfile::tempdir().unwrap();
    // Both sites sit in a folder of the same name: a site whose home page
    // was renamed away takes its folder's name.
    let root = tmp.path().join("incremental").join("site");
    write_sequence_vault(&root);
    let baseline = build(&root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(baseline.is_ok(), "baseline: {baseline:?}");
    for (step, edit) in edits.iter().enumerate() {
        let trigger = apply_edit(&root, step, edit);
        let result = build(&root.to_string_lossy(), trigger);
        assert!(result.is_ok(), "step {step} {edit:?}: {result:?}");
        let full_root = tmp.path().join(format!("full-{step}")).join("site");
        copy_sources(&root, &full_root);
        let full = build(&full_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
        assert!(full.is_ok(), "step {step} full: {full:?}");
        assert_trees_byte_identical(&format!("step {step} of {edits:?}"), &root, &full_root);
    }
}

proptest::proptest! {
    // Each case is a handful of whole-site builds, so the default case count
    // is small; `PROPTEST_CASES` raises it for a longer search.
    #![proptest_config(proptest::test_runner::Config {
        cases: std::env::var("PROPTEST_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(12),
        max_shrink_iters: 32,
        failure_persistence: None,
        ..proptest::test_runner::Config::default()
    })]
    #[test]
    fn any_sequence_of_edits_serves_what_a_full_build_serves(edits in proptest::collection::vec(sequence_edit(), 1..=4)) {
        run_sequence(&edits);
    }
}

/// A date breaks an `order` tie in the nav bar, so dating one nav page must
/// reorder the bar on every other page.
#[test]
fn a_date_on_a_nav_page_reorders_the_bar_everywhere() {
    run_sequence(&[SequenceEdit::Date(43), SequenceEdit::Add(32)]);
}


// ---- threads: a page drawing the pages joined to it by in_reply_to ----------
//
// Only the later page names the earlier one, yet every page of a thread draws
// all of it, so adding, removing or re-pointing a continuation must re-render
// pages that no source edit touched.

/// `notes/a` ← `notes/b` (b continues a), an essay `writing/essay` that no
/// note continues yet, and an unrelated note.
fn write_thread_vault(root: &Path) {
    write(root, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
    write(root, "index.md", "---\ntitle: Home\n---\n\nThe homepage.\n");
    write(root, "notes/index.md", "---\ntitle: Notes\nchildren_style: stream\n---\n");
    write(root, "notes/a.md", "---\ndate: 2026-01-01\n---\n\nThe first word of the thread.\n");
    write(root, "notes/b.md", "---\ndate: 2026-01-02\nin_reply_to: \"[[a]]\"\n---\n\nThe second word.\n");
    write(root, "notes/lone.md", "---\ndate: 2026-01-03\n---\n\nA note in no thread.\n");
    write(root, "writing/essay.md", "---\ntitle: An Essay\ndate: 2025-12-01\n---\n\nThe essay's body.\n");
}

fn assert_draws(root: &Path, page: &str, words: &str, yes: bool) {
    let html = std::fs::read_to_string(staging_dir(root).join(page)).unwrap();
    let thread: String = html.split("<section class=\"moss-thread\"").skip(1).map(|s| s.split("</section>").next().unwrap_or("")).collect();
    assert_eq!(thread.contains(words), yes, "{page} {} {words:?} in its thread", if yes { "must draw" } else { "must not draw" });
}

#[test]
fn a_new_continuation_is_drawn_on_every_earlier_page_of_its_thread() {
    membership_scenario(
        "thread: add",
        write_thread_vault,
        |root| write(root, "notes/c.md", "---\ndate: 2026-01-04\nin_reply_to: \"[[b]]\"\n---\n\nThe third word.\n"),
        &["notes/c.md"], true, true,
    );
}

#[test]
fn a_deleted_continuation_leaves_every_page_of_its_thread() {
    membership_scenario(
        "thread: delete",
        |root| {
            write_thread_vault(root);
            write(root, "notes/c.md", "---\ndate: 2026-01-04\nin_reply_to: \"[[b]]\"\n---\n\nThe third word.\n");
        },
        |root| std::fs::remove_file(root.join("notes/c.md")).unwrap(),
        &["notes/c.md"], true, true,
    );
}

#[test]
fn a_note_continuing_a_page_in_another_folder_is_drawn_under_it() {
    membership_scenario(
        "thread: across folders",
        write_thread_vault,
        |root| write(root, "notes/after.md", "---\ndate: 2026-01-05\nin_reply_to: \"[[essay]]\"\n---\n\nA note after the essay.\n"),
        &["notes/after.md"], true, true,
    );
}

/// `notes/b` stops continuing `a` and continues the essay: both threads change
/// though only b's source did.
#[test]
fn re_pointing_in_reply_to_moves_the_page_between_threads() {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let logger = capture();
    let tmp = tempfile::tempdir().unwrap();
    let incremental_root = tmp.path().join("incremental");
    let full_root = tmp.path().join("full");
    write_thread_vault(&incremental_root);
    let baseline = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(baseline.is_ok(), "{baseline:?}");
    assert_draws(&incremental_root, "notes/a/index.html", "The second word.", true);
    assert_draws(&incremental_root, "notes/b/index.html", "The first word of the thread.", true);
    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();

    for root in [&incremental_root, &full_root] {
        if root == &full_root {
            write_thread_vault(root);
        }
        edit_frontmatter(root, "notes/b.md", "in_reply_to: \"[[a]]\"", "in_reply_to: \"[[essay]]\"");
    }
    let changed = incremental_root.join("notes/b.md");
    let result = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::ContentOnly(vec![changed]));
    assert!(result.is_ok(), "{result:?}");
    let lines = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    assert!(lines.iter().any(|l| l.contains("tracked pages") && !l.contains("skipping 0")), "the edit must take the incremental path, got: {lines:?}");
    assert_draws(&incremental_root, "notes/a/index.html", "The second word.", false);
    assert_draws(&incremental_root, "writing/essay/index.html", "The second word.", true);

    let full = build(&full_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(full.is_ok(), "{full:?}");
    assert_trees_byte_identical("thread: re-point", &incremental_root, &full_root);
}

/// Only `notes/b`'s body changes; `notes/a` draws b whole, so it re-renders.
#[test]
fn a_continuations_edit_is_redrawn_on_the_page_it_continues() {
    let _guard = SEQUENTIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let logger = capture();
    let tmp = tempfile::tempdir().unwrap();
    let incremental_root = tmp.path().join("incremental");
    let full_root = tmp.path().join("full");
    write_thread_vault(&incremental_root);
    let baseline = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(baseline.is_ok(), "{baseline:?}");
    logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();

    write_thread_vault(&full_root);
    for root in [&incremental_root, &full_root] {
        edit_frontmatter(root, "notes/b.md", "The second word.", "The second word, revised.");
    }
    let changed = incremental_root.join("notes/b.md");
    let result = build(&incremental_root.to_string_lossy(), moss_build::build::BuildTrigger::ContentOnly(vec![changed]));
    assert!(result.is_ok(), "{result:?}");
    let lines = logger.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    assert!(lines.iter().any(|l| l.contains("tracked pages") && !l.contains("skipping 0")), "the edit must take the incremental path, got: {lines:?}");
    assert_draws(&incremental_root, "notes/a/index.html", "The second word, revised.", true);

    let full = build(&full_root.to_string_lossy(), moss_build::build::BuildTrigger::Full);
    assert!(full.is_ok(), "{full:?}");
    assert_trees_byte_identical("thread: member body", &incremental_root, &full_root);
}
