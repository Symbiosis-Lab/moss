use super::*;
use std::collections::BTreeSet;

fn text(script: &SiteScript) -> &'static str {
    std::str::from_utf8(script.bytes().unwrap()).unwrap()
}

fn emit_into(scripts: &ScriptAssets, assets: &SiteAssets, dir: &std::path::Path) -> Result<(), String> {
    scripts.emit(assets, dir, &mut crate::build::manifest::PendingManifest::new(Default::default()))
}

fn all_page() -> PageFeatures {
    PageFeatures { scroll_rows: true, ..PageFeatures::default() }
}

fn all_on() -> SiteAssets {
    SiteAssets {
        callouts: true,
        forms: true,
        subscribe: true,
        link_preview: true,
        heading_anchors: true,
        selection_tools: true,
        header_row: true,
        selection_comments: true,
        math: true,
        media_pages: true,
        viewer: true,
        search: true,
        vertical: true,
        has_footnotes: true,
        scroll_rows: true,
        marquee: true,
        event_ends: true,
        video_ladder: true,
        theme_script: true,
        places_explorer: true,
        bars: true,
        map_layers: true,
        colophon_credit: false,
        field_places: true,
        diagrams: true,
        code: true,
        theme_takes: Default::default(),
        stream: true,
        country_map: true,
    }
}

/// Totality: every `assets/js/*.js` that a site could serve has a row.
///
/// A script with no row is never emitted, and the failure surfaces as a 404 in
/// a reader's console — not in any build. The exclusions are the bundles that
/// are inlined into HTML or injected by the preview server, which never become
/// files under `_moss/js/`.
#[test]
fn every_embedded_script_has_a_row() {
    // Embedded by this crate but inlined into HTML, or written by an emitter of
    // its own, rather than emitted through this table.
    const NOT_EMITTED: &[&str] = &[
        "beacon",          // written by emit::beacon with the site's endpoint
        "comments-artalk", // inlined by features::comment::render
        "subscribe-hint",  // inlined by features (email::SUBSCRIBE_HINT_JS)
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/assets/js");
    let in_table: BTreeSet<&str> = SITE_SCRIPTS.iter().map(|s| s.name).collect();
    let mut unregistered = Vec::new();
    let mut pending = vec![dir];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).expect("assets/js must exist") {
            let path = entry.expect("readable dir entry").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("js") {
                continue;
            }
            let stem = path.file_stem().unwrap().to_str().unwrap().to_string();
            if NOT_EMITTED.contains(&stem.as_str()) || in_table.contains(stem.as_str()) {
                continue;
            }
            unregistered.push(stem);
        }
    }
    assert!(
        unregistered.is_empty(),
        "scripts with no SITE_SCRIPTS row (they will never be emitted): {unregistered:?}. \
         If one is inlined or preview-only, add it to NOT_EMITTED with a reason."
    );
}

/// Every row must name a file that exists and is non-empty. An empty
/// `include_str!` compiles fine and ships a script that does nothing.
#[test]
fn every_row_embeds_real_bytes() {
    for script in SITE_SCRIPTS {
        assert!(
            !text(script).trim().is_empty(),
            "script '{}' embeds nothing — is dev_path/source pointing at the right file?",
            script.name
        );
        if let Source::Text { dev_path, .. } = script.source {
            assert!(
                dev_path.ends_with(&format!("{}.js", script.name)),
                "script '{}' dev_path {:?} does not name it — the dev-mode read would load a \
                 different file than the release-mode embed, so hashes would differ by build mode",
                script.name,
                dev_path
            );
        }
    }
}

/// Gates must actually gate. If every gate were `|_| true` this module would
/// be a rename of the old code with none of the point.
#[test]
fn gates_change_which_scripts_ship() {
    let none = SiteAssets::default();
    let shipped = |a: &SiteAssets| -> BTreeSet<&str> {
        SITE_SCRIPTS.iter().filter(|s| (s.gate)(a)).map(|s| s.name).collect()
    };
    let off = shipped(&none);
    let on = shipped(&all_on());
    assert!(off.len() < on.len(), "an all-false asset set must ship fewer scripts");
    // theme is the floor. (The blueprint placeholder ships on every previewed
    // page, but the preview server injects it — no row here, and nothing in a
    // published site.)
    assert!(off.contains("theme"), "'theme' must ship regardless of config");
    assert!(off.contains("nav-owned"), "every masthead's owner is read before the first paint");
    // And the gated ones are genuinely absent.
    for gated in ["preview", "heading-anchor", "math-copy", "code-copy", "search", "fullscreen", "share-card", "selection", "header-morph"] {
        assert!(!off.contains(gated), "'{gated}' must not ship when its gate is off");
    }
}

/// Each gate reads its OWN field. A copy-paste that pointed two rows at one
/// field would make a config flag silently control the wrong script.
#[test]
fn each_gate_reads_a_distinct_fact() {
    let fields: &[(&[&str], fn(&mut SiteAssets))] = &[
        (&["preview"], |a| a.link_preview = true),
        (&["heading-anchor"], |a| a.heading_anchors = true),
        (&["math-copy"], |a| a.math = true),
        (&["code-copy"], |a| a.code = true),
        (&["event-ends"], |a| a.event_ends = true),
        (&["search"], |a| a.search = true),
        (&["selection", "share-card"], |a| a.selection_tools = true),
        (&["header-morph"], |a| a.header_row = true),
        (&["selection"], |a| a.selection_comments = true),
        (&["fullscreen"], |a| a.media_pages = true),
        (&["fullscreen"], |a| a.viewer = true),
        (&["forms"], |a| a.forms = true),
        (&["forms"], |a| a.subscribe = true),
    ];
    for (name, set) in fields {
        let mut assets = SiteAssets::default();
        set(&mut assets);
        let on: BTreeSet<&str> = SITE_SCRIPTS
            .iter()
            .filter(|s| (s.gate)(&assets))
            .map(|s| s.name)
            .collect();
        let gated: BTreeSet<&str> = on
            .iter()
            .copied()
            .filter(|n| !["theme", "nav-owned"].contains(n))
            .collect();
        assert_eq!(
            gated,
            name.iter().copied().collect::<BTreeSet<&str>>(),
            "setting the fact for {name:?} turned on {gated:?}"
        );
    }
}

/// Names must be unique and URL-safe: they become the file stem.
#[test]
fn names_are_unique_and_valid_served_paths() {
    let mut seen = BTreeSet::new();
    for script in SITE_SCRIPTS {
        assert!(seen.insert(script.name), "duplicate script name '{}'", script.name);
        assert!(
            ServedPath::for_runtime_js_hashed(script.name, "0123456789abcdef").is_ok(),
            "'{}' is not a valid runtime JS name",
            script.name
        );
    }
}

/// Every lazy chunk must be an ES module — an `iife` build exports nothing, so
/// the `import()` that fetches it resolves to an empty namespace and whatever
/// it destructures is `undefined`. The symptoms are silent: a Share button that
/// does nothing, a video that never upgrades off the progressive MP4.
///
/// This asserted `lazy.len() == 1` until `hls` became the second chunk. The
/// count was a proxy for the real invariant and only ever fired on adding one.
#[test]
fn every_lazy_chunk_is_an_es_module() {
    let lazy: Vec<&SiteScript> = SITE_SCRIPTS.iter().filter(|s| s.load.is_imported()).collect();
    assert!(!lazy.is_empty(), "the lazy-chunk mechanism has no users left");
    for script in lazy {
        assert!(
            text(script).contains("export{") || text(script).contains("export {"),
            "{}.js must be built with format: \"esm\" in build-backend-scripts.mjs — an iife \
             bundle has no export for the dynamic import to destructure, and the feature \
             fails silently",
            script.name
        );
    }
}

/// Conversely, an eager bundle must NOT be an ES module: it is loaded with a
/// classic `<script src>`, where a bare `export` is a syntax error that kills
/// the whole file.
#[test]
fn eager_bundles_are_not_es_modules() {
    for script in SITE_SCRIPTS.iter().filter(|s| !s.load.is_imported()) {
        // A positive check on the last non-empty line, not a disjunction of
        // negatives: `!ends_with(…) || !contains(…)` passes vacuously the
        // moment esbuild emits `export {a};` with a space, which is exactly
        // when this guard would be needed.
        let last = text(script).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("");
        assert!(
            !last.trim_start().starts_with("export"),
            "'{}' ends with `{last}` — an ES module loaded by a classic <script src>, \
             where a bare `export` is a syntax error that kills the whole file",
            script.name
        );
    }
}

#[test]
fn header_morph_is_not_bundled_into_theme() {
    let theme = SITE_SCRIPTS.iter().find(|s| s.name == "theme").unwrap();
    assert!(
        !text(theme).contains("moss-row-morph-rule"),
        "theme.js contains the header morph — something re-linked it statically"
    );
}

#[test]
fn share_card_is_not_bundled_into_theme() {
    let theme = SITE_SCRIPTS.iter().find(|s| s.name == "theme").unwrap();
    assert!(
        !text(theme).contains("drawJustifiedWrappedLine"),
        "theme.js contains the share-card text engine — something re-linked it statically"
    );
}

/// theme.js ships on every page. A ratchet: lower it whenever theme.js shrinks,
/// and raise it only in a commit that says what the bytes bought.
const THEME_BYTES: usize = 55_800;

#[test]
fn theme_stays_inside_its_byte_budget() {
    let theme = SITE_SCRIPTS.iter().find(|s| s.name == "theme").unwrap();
    assert!(text(theme).len() <= THEME_BYTES, "theme.js is {} bytes against its budget of {THEME_BYTES}", text(theme).len());
}

/// `all_hashes` must cover the table. It is the input to
/// `FacadeCache::asset_versions`, and a script missing from it is a script
/// whose filename can move without invalidating carried-forward pages.
#[test]
fn all_hashes_covers_every_row() {
    let resolved = ScriptAssets::resolve();
    assert_eq!(resolved.all_hashes().len(), SITE_SCRIPTS.len());
    for script in SITE_SCRIPTS {
        let h = resolved.hash(script.name);
        assert_eq!(h.len(), 16, "'{}' hash is not 16 hex chars", script.name);
    }
}

/// Distinct scripts must hash distinctly — otherwise two would collide on one
/// filename and one would overwrite the other.
#[test]
fn every_script_hashes_distinctly() {
    let resolved = ScriptAssets::resolve();
    let hashes: BTreeSet<&str> = resolved.all_hashes().into_iter().collect();
    assert_eq!(hashes.len(), SITE_SCRIPTS.len(), "two scripts share a content hash");
}

#[test]
#[should_panic(expected = "no script named")]
fn asking_for_an_unregistered_script_panics() {
    let _ = ScriptAssets::resolve().hash("not-a-real-script");
}

/// The shell block is the table, in order, with the table's `defer`.
///
/// These are classic `<script src>` tags, so they execute in the order the
/// block emits them, and that order is now the table's — moving a row moves
/// the tag. This is what notices such a move; the golden fixtures under
/// `tests/fixtures/*/expected/` pin the bytes for the configurations they
/// happen to cover, which is not every row.
#[test]
fn shell_tags_follow_the_table_in_order() {
    let resolver = crate::build::assets::paths::PathResolver::new();
    let block = ScriptAssets::resolve().shell_tags(&all_on(), Some(&all_page()), &resolver);
    let names: Vec<&str> = block
        .lines()
        .filter(|l| l.contains("<script"))
        .map(|l| l.split("/_moss/js/").nth(1).unwrap().split('.').next().unwrap())
        .collect();
    let expected: Vec<&str> = SITE_SCRIPTS
        .iter()
        .filter(|s| matches!(s.load, Load::Shell { .. }))
        .map(|s| s.name)
        .collect();
    assert_eq!(names, expected, "the shell block must be SITE_SCRIPTS order");
    // `theme` is eager but placed by its own template, and the lazy chunk has
    // no tag at all — neither may leak here.
    for placed in ["theme", "share-card", "header-morph"] {
        assert!(!names.contains(&placed), "'{placed}' is not placed by the shell block");
    }
    assert!(
        block.contains("js/search.") && block.lines().filter(|l| l.contains(" defer")).count() == 1,
        "search is the one row carrying defer, and it must reach the tag"
    );
}

/// A gate that is off contributes NO tag — not an empty one. With the markup
/// it acts on suppressed, the bundle is not emitted either, so a tag would
/// 404 on every page load.
#[test]
fn shell_tags_omit_what_the_gates_turn_off() {
    let resolver = crate::build::assets::paths::PathResolver::new();
    let scripts = ScriptAssets::resolve();
    assert_eq!(
        scripts.shell_tags(&SiteAssets::default(), None, &resolver),
        "",
        "an all-false asset set must produce an empty block, not empty tags"
    );
    let one = SiteAssets { math: true, ..SiteAssets::default() };
    let block = scripts.shell_tags(&one, None, &resolver);
    assert_eq!(block.matches("<script").count(), 1, "one fact on, one tag: {block}");
    assert!(block.contains("/_moss/js/math-copy."), "and it must be math-copy: {block}");
}

/// A theme's chunk is named on the `mossTheme` tag only, and only when the
/// theme has a script to call it.
#[test]
fn the_bot_check_is_named_for_themes_with_a_script() {
    let scripts = ScriptAssets::resolve();
    let themed = SiteAssets { theme_script: true, ..SiteAssets::default() };
    assert!(scripts.theme_api_attrs(&themed).starts_with(" data-bot-check=\"/_moss/js/bot-check."));
    assert_eq!(scripts.theme_api_attrs(&SiteAssets::default()), "");
    assert_eq!(scripts.lazy_chunk_attrs(&themed), "");
}

/// The lazy chunk has no `<script src>` to ask for. `tag` refusing is what
/// keeps that true from the OTHER direction than `shell_tags`' filter: a
/// template placing its own tag reaches `tag` by name, where a typo or a
/// later `Load` change would otherwise emit a classic tag for an ES module
/// and take the page down with a syntax error.
#[test]
#[should_panic(expected = "lazy chunk")]
fn asking_for_a_tag_on_the_lazy_chunk_panics() {
    let resolver = crate::build::assets::paths::PathResolver::new();
    let _ = ScriptAssets::resolve().tag("share-card", &all_on(), &resolver);
}

/// `isInProse` treats a link inside any listed container as chrome, so every
/// class a renderer wraps links in must be listed, or a card opens over it.
#[test]
fn link_preview_not_prose_lists_each_component_class() {
    let src = include_str!("../../js-src/site/link-preview.ts");
    let start = src.find("const NOT_PROSE").expect("NOT_PROSE is declared");
    let body = &src[start..];
    let body = &body[..body.find(';').expect("NOT_PROSE ends")];
    let selectors: BTreeSet<&str> = body
        .split(|c: char| matches!(c, '"' | ',' | ' ' | '\n' | '+'))
        .filter(|s| !s.is_empty())
        .collect();
    for class in [
        "moss-hero", "moss-embed-figure", "moss-cards", "moss-card", "moss-card-grid",
        "moss-card-list", "moss-card-row", "moss-grid", "moss-credit", "moss-series-nav", "moss-byline",
    ] {
        let selector = format!(".{class}");
        assert!(selectors.contains(selector.as_str()), "{selector} is missing from NOT_PROSE");
    }
}

/// An inline row reaches the page as one `<script>` with its bytes, and never
/// as a file or a `<script src>`: nothing would serve the file.
#[test]
fn inline_scripts_are_written_into_the_page_not_emitted() {
    let scripts = ScriptAssets::resolve();
    let inline = scripts.inline_tags(&SiteAssets::default());
    assert!(inline.starts_with("<script>") && inline.contains("data-nav-owned"), "{inline}");
    assert_eq!(inline.matches("</script").count(), 1, "the bytes must not close the tag early: {inline}");
    assert!(!inline.contains("<!--"), "a comment opener changes how the tag's end is parsed: {inline}");
    let dir = tempfile::tempdir().unwrap();
    emit_into(&scripts, &SiteAssets::default(), dir.path()).unwrap();
    let names: Vec<String> = walkdir::WalkDir::new(dir.path())
        .into_iter()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!names.iter().any(|n| n.starts_with("nav-owned")), "{names:?}");
    assert!(names.iter().any(|n| n.starts_with("theme.")), "the emit ran: {names:?}");
}

/// A damaged hls pack stops a build that writes the video player, and a site
/// with no video never opens the pack. The pack is kept per process, so this
/// runs in a child with `MOSS_PACK_DIR` holding the damaged file.
#[test]
fn a_damaged_hls_pack_stops_only_a_site_with_video() {
    let name = "build::emit::scripts::tests::a_damaged_hls_pack_stops_only_a_site_with_video";
    let Some(dir) = std::env::var_os("MOSS_PACK_DIR") else {
        let packs = tempfile::tempdir().unwrap();
        std::fs::write(packs.path().join(Pack::Hls.file_name()), b"not the pack").unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--nocapture", "--test-threads=1"])
            .env("MOSS_PACK_DIR", packs.path())
            .output()
            .unwrap();
        let out = format!("{}{}", String::from_utf8_lossy(&child.stdout), String::from_utf8_lossy(&child.stderr));
        assert!(child.status.success() && out.contains("1 passed"), "{out}");
        return;
    };
    assert!(std::path::Path::new(&dir).join(Pack::Hls.file_name()).exists());
    let scripts = ScriptAssets::resolve();
    let emit = |assets: &SiteAssets| emit_into(&scripts, assets, tempfile::tempdir().unwrap().path());
    emit(&SiteAssets { video_ladder: false, ..all_on() }).expect("a site with no video builds");
    let error = emit(&all_on()).expect_err("a damaged hls pack stops a site with video");
    assert!(error.contains("streaming videos need") && error.contains("damaged"), "{error}");
}
