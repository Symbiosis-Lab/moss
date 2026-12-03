use super::*;

#[test]
fn empty_produces_no_content() {
    let slots = ResolvedSlots::empty();
    assert!(slots.get_html("head-end", "/index.html").is_none());
    assert!(slots.get_html("body-end", "/about.html").is_none());
    assert!(slots.get_html("nonexistent", "/").is_none());
}

#[test]
fn static_slot_injected_for_any_page() {
    let mut slots = ResolvedSlots::empty();
    let result = EnhanceResult {
        success: true,
        slots: HashMap::from([(
            "head-end".to_string(),
            EnhanceContent::Static {
                html: "<style>body{}</style>".to_string(),
            },
        )]),
    };
    slots.merge(&result, 10, "test-plugin");

    assert_eq!(
        slots.get_html("head-end", "/index.html").unwrap(),
        "<style>body{}</style>"
    );
    assert_eq!(
        slots.get_html("head-end", "/about.html").unwrap(),
        "<style>body{}</style>"
    );
}

#[test]
fn per_page_slot_matches_only_correct_page() {
    let mut slots = ResolvedSlots::empty();
    let result = EnhanceResult {
        success: true,
        slots: HashMap::from([(
            "after-title".to_string(),
            EnhanceContent::PerPage {
                pages: HashMap::from([(
                    "/post/hello.html".to_string(),
                    "<div>rating</div>".to_string(),
                )]),
            },
        )]),
    };
    slots.merge(&result, 10, "test-plugin");

    assert_eq!(
        slots.get_html("after-title", "/post/hello.html").unwrap(),
        "<div>rating</div>"
    );
    assert!(slots.get_html("after-title", "/other.html").is_none());
}

#[test]
fn merge_multiple_plugins_by_priority() {
    let mut slots = ResolvedSlots::empty();

    let result_low = EnhanceResult {
        success: true,
        slots: HashMap::from([(
            "head-end".to_string(),
            EnhanceContent::Static {
                html: "<meta name=\"a\">".to_string(),
            },
        )]),
    };
    let result_high = EnhanceResult {
        success: true,
        slots: HashMap::from([(
            "head-end".to_string(),
            EnhanceContent::Static {
                html: "<meta name=\"b\">".to_string(),
            },
        )]),
    };

    // Merge higher priority (20) first, then lower (5)
    slots.merge(&result_high, 20, "plugin-b");
    slots.merge(&result_low, 5, "plugin-a");

    let html = slots.get_html("head-end", "/").unwrap();
    // Lower priority number comes first
    assert_eq!(html, "<meta name=\"a\">\n<meta name=\"b\">");
}

#[test]
fn failed_result_not_merged() {
    let mut slots = ResolvedSlots::empty();
    let result = EnhanceResult {
        success: false,
        slots: HashMap::from([(
            "head-end".to_string(),
            EnhanceContent::Static {
                html: "should not appear".to_string(),
            },
        )]),
    };
    slots.merge(&result, 10, "test-plugin");
    assert!(slots.get_html("head-end", "/").is_none());
}

#[test]
fn inject_slots_replaces_markers() {
    let mut slots = ResolvedSlots::empty();
    let result = EnhanceResult {
        success: true,
        slots: HashMap::from([
            (
                "head-end".to_string(),
                EnhanceContent::Static {
                    html: "<style>h1{}</style>".to_string(),
                },
            ),
            (
                "body-end".to_string(),
                EnhanceContent::Static {
                    html: "<script>alert(1)</script>".to_string(),
                },
            ),
        ]),
    };
    slots.merge(&result, 10, "test-plugin");

    let html =
        "<html><head><!-- slot:head-end --></head><body><!-- slot:body-end --></body></html>";
    let out = inject_slots(html, &slots, "/");
    assert_eq!(
        out,
        "<html><head><style>h1{}</style></head><body><script>alert(1)</script></body></html>"
    );
}

#[test]
fn inject_slots_removes_markers_when_no_content() {
    let slots = ResolvedSlots::empty();
    let html = "<head><!-- slot:head-end --></head><body><!-- slot:body-end --></body>";
    let out = inject_slots(html, &slots, "/");
    assert_eq!(out, "<head></head><body></body>");
}

#[test]
fn inject_slots_leaves_unknown_markers() {
    let slots = ResolvedSlots::empty();
    let html = "<div><!-- slot:custom-thing --></div>";
    let out = inject_slots(html, &slots, "/");
    assert_eq!(out, "<div><!-- slot:custom-thing --></div>");
}

#[test]
fn per_language_slot_resolves_by_page_path_language() {
    // A PerLanguage footer injects the page's language footer, keyed by the
    // output path's language-tree prefix, and falls back to `default` for
    // root pages and languages without their own footer.
    let mut slots = ResolvedSlots::empty();
    slots.merge(
        &EnhanceResult {
            success: true,
            slots: HashMap::from([(
                "footer-left".to_string(),
                EnhanceContent::PerLanguage {
                    default: Some("EN".to_string()),
                    by_lang: HashMap::from([("zh-hans".to_string(), "ZH".to_string())]),
                },
            )]),
        },
        6,
        "native",
    );
    let html = r#"<footer><!-- slot:footer-left --></footer>"#;

    // Root page → default.
    assert!(inject_slots(html, &slots, "index.html").contains("<footer>EN</footer>"));
    // zh-hans page → its language footer.
    assert!(inject_slots(html, &slots, "zh-hans/index.html").contains("<footer>ZH</footer>"));
    // Deeper zh-hans page → still its language footer.
    assert!(inject_slots(html, &slots, "zh-hans/docs/index.html").contains("<footer>ZH</footer>"));
    // A language without its own footer → falls back to default.
    assert!(inject_slots(html, &slots, "zh-hant/index.html").contains("<footer>EN</footer>"));
}

#[test]
fn per_language_slot_without_default_strips_marker_for_other_languages() {
    // No default footer: only the matching language gets content; other
    // pages have the marker stripped (no content leaks, no stray marker).
    let mut slots = ResolvedSlots::empty();
    slots.merge(
        &EnhanceResult {
            success: true,
            slots: HashMap::from([(
                "footer-left".to_string(),
                EnhanceContent::PerLanguage {
                    default: None,
                    by_lang: HashMap::from([("zh-hans".to_string(), "ZH".to_string())]),
                },
            )]),
        },
        6,
        "native",
    );
    // Real (sentinel-bounded) shape: without it, `strip_empty_footer` has no
    // way to know this `<footer>` is the chrome one, so the emptiness check
    // below would be a no-op — see `an_authored_footer_tag_in_the_body_is_never_mistaken_for_the_chrome_footer`.
    let html = r#"<!-- moss:footer --><footer><!-- slot:footer-left --></footer><!-- /moss:footer -->"#;
    assert!(inject_slots(html, &slots, "zh-hans/index.html").contains("<footer>ZH</footer>"));
    // Root page: no default → marker stripped, and the now-empty `<footer>`
    // element itself is dropped (see `strip_empty_footer`), not just its marker.
    assert_eq!(inject_slots(html, &slots, "index.html"), "");
}

#[test]
fn strip_empty_footer_removes_a_footer_with_nothing_to_show() {
    // The exact shape `NavigationBuilder::generate_footer` emits when a page
    // has no footer.md, no `footer: true` pages, no feed link and no
    // subscribe form: two unresolved slot markers, sentinel-bounded, and
    // nothing else.
    let slots = ResolvedSlots::empty();
    let html = "<body><!-- moss:footer --><footer class=\"container\">\n        <!-- slot:footer-left -->\n        <!-- slot:footer-end -->\n</footer><!-- /moss:footer -->\n\n    <!-- moss:colophon --><div class=\"moss-colophon\">mark</div><!-- /moss:colophon --></body>";
    let out = inject_slots(html, &slots, "index.html");
    assert!(!out.contains("<footer"), "an empty footer must not render at all: {out}");
    assert!(
        out.contains("<div class=\"moss-colophon\">mark</div>") && !out.contains("moss:colophon"),
        "with no footer the colophon stays where the template put it, bounds erased: {out}"
    );
}

#[test]
fn colophon_moves_into_a_kept_footer_as_its_last_child() {
    // `data-source-none` is added to the colophon's opening tag in preview
    // mode before slot injection; the move must carry it along.
    let html = "<main>x</main>\n\n    <!-- moss:footer --><!-- footer:has-content --><footer class=\"container\">\n        <!-- slot:footer-left --><p class=\"footer-default\">links</p>\n        <!-- slot:footer-end -->\n</footer><!-- /moss:footer -->\n\n    <!-- moss:colophon --><div class=\"moss-colophon\" data-source-none>mark</div><!-- /moss:colophon -->\n\n    <script></script>";
    let out = inject_slots(html, &ResolvedSlots::empty(), "index.html");
    let footer_end = out.find("</footer>").expect("footer kept");
    let colophon = out.find("<div class=\"moss-colophon\" data-source-none>mark</div>").expect("colophon survives with its attribute");
    assert!(out.find("<footer").unwrap() < colophon && colophon < footer_end, "colophon inside footer: {out}");
    assert!(out[colophon..footer_end].trim_end().ends_with("</div>"), "colophon is the last child: {out}");
    assert_eq!(out.matches("moss-colophon").count(), 1, "moved, not copied: {out}");
    assert!(!out.contains("moss:colophon") && !out.contains("moss:footer"), "bounds never ship: {out}");
    assert!(out.ends_with("</footer>\n\n    <script></script>"), "the gap the colophon left is closed: {out}");
}

#[test]
fn strip_empty_footer_keeps_a_footer_with_a_feed_link() {
    // The default link list (here, just the RSS link) is baked in at render
    // time, before slot injection ever runs — it is already in `html`,
    // announced by `<!-- footer:has-content -->`, not behind either marker.
    let slots = ResolvedSlots::empty();
    let html = "<!-- moss:footer --><!-- footer:has-content --><footer class=\"container\">\n        <!-- slot:footer-left --><p class=\"footer-default\"><a href=\"/rss.xml\" class=\"footer-link\" data-external>RSS</a></p>\n        <!-- slot:footer-end -->\n</footer><!-- /moss:footer -->";
    let out = inject_slots(html, &slots, "index.html");
    assert!(out.contains("<footer"), "a footer with a real link must still render: {out}");
    assert!(out.contains("rss.xml"), "got: {out}");
    assert!(!out.contains("moss:footer") && !out.contains("footer:has-content"), "sentinels must never reach shipped HTML: {out}");
}

#[test]
fn strip_empty_footer_keeps_a_footer_with_footer_md_content() {
    let mut slots = ResolvedSlots::empty();
    slots.merge(
        &EnhanceResult {
            success: true,
            slots: HashMap::from([(
                "footer-left".to_string(),
                EnhanceContent::Static { html: "<p>© 2026</p>".to_string() },
            )]),
        },
        0,
        "native",
    );
    let html = "<!-- moss:footer --><footer class=\"container\">\n        <!-- slot:footer-left -->\n        <!-- slot:footer-end -->\n</footer><!-- /moss:footer -->";
    let out = inject_slots(html, &slots, "index.html");
    assert!(out.contains("<footer"), "footer.md content must keep the footer: {out}");
    assert!(out.contains("© 2026"), "got: {out}");
}

#[test]
fn footer_md_replaces_the_footer_true_page_links_but_keeps_the_feed_link() {
    let mut slots = ResolvedSlots::empty();
    slots.merge(
        &EnhanceResult {
            success: true,
            slots: HashMap::from([(
                "footer-left".to_string(),
                EnhanceContent::Static { html: "<p>Example Lab</p>".to_string() },
            )]),
        },
        0,
        "native",
    );
    let with_feed = "<!-- moss:footer --><!-- footer:has-content --><footer class=\"container\">\n        <!-- slot:footer-left --><p class=\"footer-default\"><!-- footer:pages --><a href=\"/about/\" class=\"footer-link\">About</a> · <!-- /footer:pages --><a href=\"/rss.xml\" class=\"footer-link\" data-external>RSS</a></p>\n        <!-- slot:footer-end -->\n</footer><!-- /moss:footer -->";
    let out = inject_slots(with_feed, &slots, "index.html");
    assert!(!out.contains("/about/"), "footer.md replaces the footer: true links: {out}");
    assert!(out.contains("<p class=\"footer-default\"><a href=\"/rss.xml\""), "the feed link stays, with no stray separator: {out}");
    assert!(!out.contains("footer:pages"), "sentinels never ship: {out}");

    let pages_only = "<!-- moss:footer --><!-- footer:has-content --><footer class=\"container\">\n        <!-- slot:footer-left --><p class=\"footer-default\"><!-- footer:pages --><a href=\"/about/\" class=\"footer-link\">About</a><!-- /footer:pages --></p>\n        <!-- slot:footer-end -->\n</footer><!-- /moss:footer -->";
    let out = inject_slots(pages_only, &slots, "index.html");
    assert!(!out.contains("footer-default") && !out.contains("/about/"), "no empty link row is left behind: {out}");
    assert!(out.contains("Example Lab"), "{out}");

    let out = inject_slots(pages_only, &ResolvedSlots::empty(), "index.html");
    assert!(out.contains("<p class=\"footer-default\"><a href=\"/about/\" class=\"footer-link\">About</a></p>"), "without footer.md the links ship as before: {out}");
    assert!(!out.contains("footer:pages"), "sentinels never ship: {out}");
}

#[test]
fn an_authored_footer_tag_in_the_body_is_never_mistaken_for_the_chrome_footer() {
    // moss passes raw HTML through markdown verbatim, so a page can
    // legitimately contain its own `<footer>` — a byline, a credits block —
    // inside `<article>`. Locating the chrome footer by its own sentinels
    // (rather than by searching the whole page for a `<footer` tag) is what
    // keeps that content untouched while the genuinely empty chrome footer,
    // elsewhere on the same page, still gets removed.
    let slots = ResolvedSlots::empty();
    let html = "<article><footer>— the author</footer></article><!-- moss:footer --><footer class=\"container\">\n        <!-- slot:footer-left -->\n        <!-- slot:footer-end -->\n</footer><!-- /moss:footer -->";
    let out = inject_slots(html, &slots, "index.html");
    assert!(
        out.contains("<footer>— the author</footer>"),
        "the author's own <footer> in the body must survive untouched: {out}"
    );
    assert!(
        !out.contains("class=\"container\""),
        "the empty chrome footer must still be removed: {out}"
    );
}

#[test]
fn residual_known_slot_markers_flags_unresolved_known_markers() {
    // An unresolved known marker in shipped HTML = slot injection didn't
    // cover this file. Must be detectable so it can be WARN'd.
    let html = r#"<footer class="container"><!-- slot:footer-end --></footer>"#;
    assert_eq!(residual_known_slot_markers(html), vec!["footer-end"]);
}

#[test]
fn residual_known_slot_markers_reports_multiple() {
    let html = "<head><!-- slot:head-end --></head><footer><!-- slot:footer-left --></footer>";
    let mut found = residual_known_slot_markers(html);
    found.sort_unstable();
    assert_eq!(found, vec!["footer-left", "head-end"]);
}

#[test]
fn residual_known_slot_markers_ignores_resolved_and_unknown() {
    // Fully-resolved chrome: nothing flagged.
    assert!(residual_known_slot_markers(r#"<footer class="container"></footer>"#).is_empty());
    // Unknown (non-moss) slot comment is not a moss-owned marker.
    assert!(residual_known_slot_markers("<div><!-- slot:custom-thing --></div>").is_empty());
}

#[test]
fn priority_tie_broken_by_plugin_name() {
    let mut slots = ResolvedSlots::empty();
    let result_z = EnhanceResult {
        success: true,
        slots: HashMap::from([(
            "head-end".to_string(),
            EnhanceContent::Static {
                html: "Z".to_string(),
            },
        )]),
    };
    let result_a = EnhanceResult {
        success: true,
        slots: HashMap::from([(
            "head-end".to_string(),
            EnhanceContent::Static {
                html: "A".to_string(),
            },
        )]),
    };
    // Same priority, different names — alphabetical wins
    slots.merge(&result_z, 10, "zebra");
    slots.merge(&result_a, 10, "alpha");
    let html = slots.get_html("head-end", "/").unwrap();
    assert_eq!(html, "A\nZ");
}

#[test]
fn serde_roundtrip_static() {
    let content = EnhanceContent::Static {
        html: "<p>hi</p>".to_string(),
    };
    let json = serde_json::to_string(&content).unwrap();
    let parsed: EnhanceContent = serde_json::from_str(&json).unwrap();
    match parsed {
        EnhanceContent::Static { html } => assert_eq!(html, "<p>hi</p>"),
        _ => panic!("expected Static"),
    }
}

#[test]
fn serde_roundtrip_per_page() {
    let content = EnhanceContent::PerPage {
        pages: HashMap::from([("/a.html".to_string(), "<b>a</b>".to_string())]),
    };
    let json = serde_json::to_string(&content).unwrap();
    let parsed: EnhanceContent = serde_json::from_str(&json).unwrap();
    match parsed {
        EnhanceContent::PerPage { pages } => assert_eq!(pages.get("/a.html").unwrap(), "<b>a</b>"),
        _ => panic!("expected PerPage"),
    }
}

// --- inject_slots_into_directory_cached tests ---

/// Every file a test put in the stage `dir`, as the manifest would name it.
fn stage_pages(dir: &std::path::Path) -> Vec<String> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| moss_core::slug::normalize_separators(&e.path().strip_prefix(dir).unwrap().to_string_lossy()))
        .filter(|page| takes_slots(page))
        .collect()
}

/// The pass over pages a test already put in the stage `dir`, with nothing
/// rendered in memory and no record of earlier links, as a new process runs
/// it: records come from the transform cache, not this process's memo.
fn inject_staged(
    dir: &std::path::Path,
    slots: &ResolvedSlots,
    objects: &crate::build::cache::ObjectStore,
    transforms: &crate::build::cache::TransformCache,
) -> Result<Vec<SlotInjectionReceipt>, BuildStopped> {
    forget_slot_memo(dir);
    inject_in_this_process(dir, slots, objects, transforms)
}

/// [`inject_staged`] in a process that ran the previous pass.
fn inject_in_this_process(
    dir: &std::path::Path,
    slots: &ResolvedSlots,
    objects: &crate::build::cache::ObjectStore,
    transforms: &crate::build::cache::TransformCache,
) -> Result<Vec<SlotInjectionReceipt>, BuildStopped> {
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss"));
    let mut staged = StagedLinks::load(&paths, "pages", dir);
    let pass = inject_slots_into_directory_cached(
        dir, dir, slots, &resolved_slots_hash(slots), &Default::default(), objects, transforms, Default::default(), stage_pages(dir), &Default::default(), Vec::new(), &mut staged,
    )?;
    staged.save();
    Ok(settle(dir, pass, objects, transforms))
}

/// The after-paint batch, run now: each deferred page's blob, record and
/// staged link, then every receipt the manifest would get.
fn settle(
    dir: &std::path::Path,
    pass: SlotPass,
    objects: &crate::build::cache::ObjectStore,
    transforms: &crate::build::cache::TransformCache,
) -> Vec<SlotInjectionReceipt> {
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.join(".moss"));
    let (mut receipts, mut pages) = (pass.receipts, pass.deferred);
    settle_pages(&mut pages, dir, &paths, objects, transforms, || false);
    receipts.extend(pages.into_iter().map(|page| page.receipt));
    receipts
}

/// The batch vouches only for the stage file the pass wrote. Here the blob is
/// already stored (an identical page), so nothing re-hashes the stage: a page
/// rewritten between the pass and the batch must not be recorded as that blob,
/// or the next pass would ship its bytes unread under the old oid.
#[test]
fn the_batch_does_not_vouch_for_a_stage_page_replaced_after_the_pass() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let marked = "<html><head><!-- slot:head-end --></head><body></body></html>";
    let rendered = std::collections::BTreeMap::from([("a.html".to_string(), marked.to_string()), ("b.html".to_string(), marked.to_string())]);
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.path().join(".moss"));
    let mut staged = StagedLinks::load(&paths, "pages", dir.path());
    let slots = head_end_slots("<style>h1{}</style>");
    let pass = inject_slots_into_directory_cached(
        dir.path(), dir.path(), &slots, &resolved_slots_hash(&slots), &Default::default(), &objects, &transforms, rendered, Vec::new(), &Default::default(), Vec::new(), &mut staged,
    )
    .unwrap();
    staged.save();
    let (a, b) = (&pass.deferred[0], &pass.deferred[1]);
    let mut links = crate::build::cache::HashIndex::new();
    let mut failures = StoreFailures::default();
    assert!(a.settle(dir.path(), &objects, &transforms, &mut links, &mut failures));
    let oid = a.oid().to_string();

    // A newer pass's bytes: a new inode, as every stage write is.
    std::fs::remove_file(dir.path().join("b.html")).unwrap();
    std::fs::write(dir.path().join("b.html"), "<html>newer</html>").unwrap();
    assert!(b.settle(dir.path(), &objects, &transforms, &mut links, &mut failures));
    assert_eq!(b.oid(), oid, "the blob holds the pass's bytes");
    links.save_merging(&paths.staged_links("pages")).unwrap();

    let mut staged = StagedLinks::load(&paths, "pages", dir.path());
    assert_eq!(staged.vouched_oid("a.html"), Some(oid));
    assert_eq!(staged.vouched_oid("b.html"), None, "a replaced stage page was vouched for as the pass's blob");
}

fn slot_test_cache(
    tmp: &std::path::Path,
) -> (
    crate::build::cache::ObjectStore,
    crate::build::cache::TransformCache,
) {
    let objects = crate::build::cache::ObjectStore::new(tmp.join("objects"));
    let transforms = crate::build::cache::TransformCache::new(
        tmp.join("transforms"),
        crate::build::cache::ObjectStore::new(tmp.join("objects")),
    );
    (objects, transforms)
}

fn head_end_slots(html: &str) -> ResolvedSlots {
    let mut slots = ResolvedSlots::empty();
    let result = EnhanceResult {
        success: true,
        slots: HashMap::from([(
            "head-end".to_string(),
            EnhanceContent::Static {
                html: html.to_string(),
            },
        )]),
    };
    slots.merge(&result, 10, "test");
    slots
}

/// The two values the pass files a page's record under: the hash of the raw
/// bytes the render left in the stage, and the params a hit is compared on.
fn slot_cache_key(html: &str, page_path: &str, slots: &ResolvedSlots) -> (String, serde_json::Value) {
    let source_oid = format!("xxh3:{}", crate::build::assets::paths::compute_binary_hash(html.as_bytes()));
    let params = serde_json::json!({
        "page_path": page_path,
        "slots_hash": resolved_slots_hash(slots),
        "ship_rev": crate::build::ship::SHIP_TRANSFORM_REV,
    });
    (source_oid, params)
}

/// The record a pass left in the cache for one page, found and read back the way
/// the next pass finds it. `html` is the page as the render wrote it, before the
/// pass touched it.
fn cached_slot_record(
    transforms: &crate::build::cache::TransformCache,
    html: &str,
    page_path: &str,
    slots: &ResolvedSlots,
) -> Option<SlotInjectRecord> {
    let (source_oid, params) = slot_cache_key(html, page_path, slots);
    slot_record(transforms, &source_oid, &params)
}

/// `jupyter/` in the stage is JupyterLite's own third-party HTML, which the pass
/// must not rewrite. A page moss rendered from the author's markdown is not that,
/// wherever it lives, so it gets its slots under `jupyter/` like anywhere else.
#[test]
fn jupyterlite_html_is_left_alone_while_a_rendered_page_under_jupyter_is_filled() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let marked = "<html><head><!-- slot:head-end --></head><body></body></html>";
    let lab = dir.path().join("jupyter/lab/index.html");
    std::fs::create_dir_all(lab.parent().unwrap()).unwrap();
    std::fs::write(&lab, marked).unwrap();
    let rendered = std::collections::BTreeMap::from([("jupyter/note/index.html".to_string(), marked.to_string())]);
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.path().join(".moss"));
    let mut staged = StagedLinks::load(&paths, "pages", dir.path());
    let slots = head_end_slots("<style>h1{}</style>");

    let pass = inject_slots_into_directory_cached(
        dir.path(), dir.path(), &slots, &resolved_slots_hash(&slots), &Default::default(), &objects, &transforms, rendered, stage_pages(dir.path()), &Default::default(), Vec::new(), &mut staged,
    )
    .unwrap();
    let receipts = settle(dir.path(), pass, &objects, &transforms);

    assert_eq!(std::fs::read_to_string(&lab).unwrap(), marked, "JupyterLite's page was rewritten");
    let note = std::fs::read_to_string(dir.path().join("jupyter/note/index.html")).unwrap();
    assert!(note.contains("<style>h1{}</style>") && !note.contains("<!-- slot:"), "the rendered page was not filled: {note}");
    let pages: Vec<&str> = receipts.iter().map(|r| r.page_path.as_str()).collect();
    assert_eq!(pages, ["jupyter/note/index.html"]);
}

#[test]
fn inject_slots_into_directory_cached_hit_matches_miss_output_byte_for_byte() {
    let src_dir_a = tempfile::tempdir().unwrap();
    let src_dir_b = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let html = "<html><head><!-- slot:head-end --></head><body></body></html>";
    std::fs::write(src_dir_a.path().join("index.html"), html).unwrap();
    std::fs::write(src_dir_b.path().join("index.html"), html).unwrap();
    let slots = head_end_slots("<style>h1{}</style>");

    // Miss: dir A, empty cache.
    let changed_a =
        inject_staged(src_dir_a.path(), &slots, &objects, &transforms)
            .unwrap();
    // Hit: dir B, same slots, same relative page path, warm cache.
    let changed_b =
        inject_staged(src_dir_b.path(), &slots, &objects, &transforms)
            .unwrap();

    assert_eq!(changed_a, changed_b);
    assert!(changed_a[0].content_oid.is_some(), "an injected page reports the blob it minted");
    let out_a = std::fs::read_to_string(src_dir_a.path().join("index.html")).unwrap();
    let out_b = std::fs::read_to_string(src_dir_b.path().join("index.html")).unwrap();
    assert_eq!(out_a, out_b);
    assert!(out_b.contains("<style>h1{}</style>"));
    assert!(!out_b.contains("<!-- slot:head-end -->"));
}

/// The receipt's hash describes the bytes the SITE will serve, not the bytes
/// left in the stage. The stage keeps the preview annotations on purpose; the
/// ship transform strips them. Nothing downstream can recover that hash — the
/// stage holds the wrong bytes and the cache blob is keyed by SHA-256 of the
/// unstripped ones — so the injector computes it while it still holds them, and
/// the registration site never opens the file it is registering.
#[test]
fn inject_slots_receipt_hashes_the_stripped_bytes_not_the_staged_ones() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let html = r#"<html><head><!-- slot:head-end --></head><body><p data-source-line="3">x</p></body></html>"#;
    std::fs::write(dir.path().join("index.html"), html).unwrap();
    let slots = head_end_slots("<style>h1{}</style>");

    let changed =
        inject_staged(dir.path(), &slots, &objects, &transforms)
            .unwrap();

    let staged = std::fs::read(dir.path().join("index.html")).unwrap();
    assert!(
        String::from_utf8_lossy(&staged).contains("data-source-line"),
        "the stage keeps its annotations — that is what makes this test meaningful"
    );
    let expected = crate::build::assets::paths::compute_binary_hash(
        &crate::build::ship::apply_transform(
            crate::build::ship::transform_for("index.html"), &Default::default(),
            &staged,
        ),
    );
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].page_path, "index.html");
    assert_eq!(changed[0].manifest_hash, expected);
    assert_ne!(
        expected,
        crate::build::assets::paths::compute_binary_hash(&staged),
        "a hash taken by reading the stage back would have been this one"
    );
}

/// The receipt of a page with no slot marker, like a redirect stub: the blob holds
/// its bytes and the hash is that of the SHIPPED bytes. Such a page is injected
/// live every pass: it keeps no record, and a record planted under its key is
/// never read, so the warm run reports the real hash, not the sentinel.
#[test]
fn a_page_with_no_marker_is_injected_live_and_keeps_no_record() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    // No markers at all, and an annotation the shipped bytes lose.
    let html = r#"<html><head></head><body><p data-source-line="2">no markers</p></body></html>"#;
    std::fs::write(dir.path().join("index.html"), html).unwrap();
    let slots = ResolvedSlots::empty();
    let run = || {
        inject_staged(dir.path(), &slots, &objects, &transforms).unwrap()
    };

    let cold = run();
    assert_eq!(cold.len(), 1);
    let oid = cold[0].content_oid.clone().expect("a no-op page still gets a blob");
    assert_eq!(
        std::fs::read(objects.get_path(&oid).unwrap()).unwrap(),
        html.as_bytes(),
        "the blob holds the page exactly as staged"
    );
    assert_eq!(
        cold[0].manifest_hash,
        crate::build::assets::paths::compute_binary_hash(&crate::build::ship::apply_transform(
            crate::build::ship::transform_for("index.html"), &Default::default(),
            html.as_bytes(),
        )),
        "the hash is of what the site serves, annotations stripped"
    );
    assert_eq!(std::fs::read_to_string(dir.path().join("index.html")).unwrap(), html, "and the page is untouched");
    assert!(cached_slot_record(&transforms, html, "index.html", &slots).is_none(), "a page with no marker keeps no record");

    let (source_oid, params) = slot_cache_key(html, "index.html", &slots);
    transforms.put_with_page(
        SLOT_PAGE_TRANSFORM,
        &source_oid,
        html.len() as u64,
        &params,
        &SlotInjectRecord {
            content_oid: oid.clone(),
            manifest_hash: "SENTINEL".to_string(),
            rewritten: false,
            residual: vec![],
        },
        (&oid, html.len() as u64),
    );

    let warm = run();
    assert_eq!(warm.len(), 1);
    assert_eq!(warm[0].manifest_hash, cold[0].manifest_hash, "the page is injected live, not answered from a record");
    assert_eq!(warm[0].content_oid.as_deref(), Some(oid.as_str()));
}

/// What a cold pass caches is what the next pass may answer from, so it has to
/// say the same thing the pass just returned. Nothing else reads the record the
/// pass itself wrote: the sentinel tests overwrite it before their warm run, and
/// the byte-for-byte test gets the same output from a hit as from a miss. A pass
/// that never wrote a record, or wrote its fields into the wrong slots (so every
/// later hit is refused and the page silently re-injects), left them all green.
///
/// One page injection rewrites and one it leaves alone, since `rewritten` is the
/// field that tells the arms apart. The second carries a marker no slot claims,
/// since a page with no marker at all keeps no record.
#[test]
fn a_cold_pass_caches_a_record_that_matches_the_receipt_it_returned() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let marked = "<html><head><!-- slot:head-end --></head><body></body></html>";
    let plain = r#"<html><head><!-- slot:not-a-slot --></head><body><p data-source-line="2">unclaimed marker</p></body></html>"#;
    std::fs::write(dir.path().join("marked.html"), marked).unwrap();
    std::fs::write(dir.path().join("plain.html"), plain).unwrap();
    let slots = head_end_slots("<style>h1{}</style>");

    let receipts =
        inject_staged(dir.path(), &slots, &objects, &transforms).unwrap();

    assert_eq!(receipts.len(), 2);
    for (page, raw, injected) in [("marked.html", marked, true), ("plain.html", plain, false)] {
        let receipt = receipts.iter().find(|r| r.page_path == page).expect("a receipt per page");
        let record = cached_slot_record(&transforms, raw, page, &slots)
            .unwrap_or_else(|| panic!("{page}: the pass returned a receipt but cached nothing to answer from"));
        assert_eq!(
            Some(&record.content_oid),
            receipt.content_oid.as_ref(),
            "{page}: the record must name the blob the receipt names"
        );
        assert_eq!(record.manifest_hash, receipt.manifest_hash, "{page}: and carry the hash the receipt carries");
        assert_eq!(record.rewritten, injected, "{page}: `rewritten` says whether injection changed the bytes");
        assert!(record.residual.is_empty(), "{page}: nothing was left unresolved");
    }
}

/// The record the cold pass wrote is one the next pass actually answers from.
/// Reading it back (the test above) shows its fields are right; this shows the
/// next pass takes them. A record filed where the lookup does not look, or whose
/// blob and hash sit in each other's field, is refused as a miss, the page is
/// injected again, and the output is byte-identical to a hit's — so nothing about
/// the result can tell the two apart.
///
/// The blob the record names is overwritten with a marker, which a hit links into
/// the stage and a miss (re-injecting from the render) never would. The record
/// itself stays the pass's own, unlike the sentinel tests.
#[test]
fn a_corrupt_injected_blob_is_regenerated_from_the_render() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let render = "<html><head><!-- slot:head-end --></head><body></body></html>";
    let page = dir.path().join("index.html");
    std::fs::write(&page, render).unwrap();
    let slots = head_end_slots("<style>h1{}</style>");
    let run = || {
        inject_staged(dir.path(), &slots, &objects, &transforms).unwrap()
    };

    let cold = run();
    let oid = cold[0].content_oid.clone().expect("an injected page gets a blob");
    // The next build renders the page afresh: markers back in the stage.
    std::fs::write(&page, render).unwrap();
    std::fs::write(objects.get_path(&oid).unwrap(), "PLANTED IN THE BLOB").unwrap();

    let warm = run();

    assert_eq!(
        std::fs::read_to_string(&page).unwrap(),
        "<html><head><style>h1{}</style></head><body></body></html>",
        "a corrupt cache hit must regenerate from the render"
    );
    assert_eq!(warm, cold, "and reports the receipt the cold pass returned");
}

/// A page injection leaves alone stays alone: the warm pass answers from the
/// cache without writing the stage file. A watch rebuild carries most pages
/// through this arm, so a hit that relinked every one of them from its blob would
/// hand the file the same bytes under a new mtime on every build, and everything
/// downstream that watches the stage would see a change that is not one.
///
/// The file's mtime is pinned to the distant past before the warm pass, so a
/// rewrite of any kind moves it and no timing has to be waited out.
#[test]
fn a_warm_no_op_page_is_left_untouched_in_the_stage() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let page = dir.path().join("index.html");
    std::fs::write(&page, "<html><head></head><body>no markers</body></html>").unwrap();
    let slots = ResolvedSlots::empty();
    let run = || {
        inject_staged(dir.path(), &slots, &objects, &transforms).unwrap()
    };

    let cold = run();
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    std::fs::OpenOptions::new().write(true).open(&page).unwrap().set_modified(long_ago).unwrap();

    let warm = run();

    assert_eq!(warm, cold, "the warm pass reports the same receipt");
    assert_eq!(
        std::fs::metadata(&page).unwrap().modified().unwrap(),
        long_ago,
        "the warm pass rewrote a page that injection had not changed"
    );
}

/// Slot content with 8 keys in every map, nested ones included. `ResolvedSlots`
/// is rebuilt from scratch each build and its `HashMap`s iterate in a per-instance
/// random order; with 8 keys (40320 orderings) two constructions differ in order
/// almost every time, so a hash that leaks the order fails on the first pair
/// rather than on an unlucky run. `edit` is appended to one slot's HTML.
fn slots_with_eight_keys_per_map(edit: &str) -> ResolvedSlots {
    let mut content: HashMap<String, EnhanceContent> = (0..8)
        .map(|i| (format!("slot-{i}"), EnhanceContent::Static { html: format!("<p>{i}{edit}</p>") }))
        .collect();
    content.insert(
        "per-page".to_string(),
        EnhanceContent::PerPage { pages: (0..8).map(|i| (format!("/p{i}/"), format!("<b>{i}</b>"))).collect() },
    );
    content.insert(
        "per-language".to_string(),
        EnhanceContent::PerLanguage {
            default: Some("<i>default</i>".to_string()),
            by_lang: (0..8).map(|i| (format!("lang-{i}"), format!("<i>{i}</i>"))).collect(),
        },
    );
    let mut slots = ResolvedSlots::empty();
    slots.merge(&EnhanceResult { success: true, slots: content }, 10, "test");
    slots
}

/// The hash keys the slot-injection cache, so identical slot content must hash
/// identically however its maps happen to iterate. Fifty independent
/// constructions: a hash that leaks iteration order gives ~50 distinct values.
/// The second assertion keeps a degenerate "canonical" hash honest — a constant
/// would also pass the first.
#[test]
fn slots_hash_does_not_depend_on_map_iteration_order() {
    let distinct: std::collections::HashSet<String> =
        (0..50).map(|_| resolved_slots_hash(&slots_with_eight_keys_per_map(""))).collect();
    assert_eq!(
        distinct.len(),
        1,
        "the same slot content hashed to {} different values across 50 constructions",
        distinct.len()
    );
    assert_ne!(
        resolved_slots_hash(&slots_with_eight_keys_per_map("")),
        resolved_slots_hash(&slots_with_eight_keys_per_map("-edited")),
        "the hash must still tell different slot content apart"
    );
}

/// What that buys: a build that reconstructs identical slots must hit the
/// injection cache, not miss on every page. Pins the call site, which the test
/// above cannot see — a pass that stopped keying on `resolved_slots_hash` would
/// leave that one green.
///
/// The record is overwritten with a sentinel before each run, as in the no-op
/// receipt test above, because a miss writes the real hash back over it.
#[test]
fn rebuilt_identical_slots_hit_the_injection_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    // A marker no slot claims: the page is keyed, and injection leaves the stage as it was.
    let html = "<html><head><!-- slot:not-a-slot --></head><body></body></html>";
    std::fs::write(dir.path().join("index.html"), html).unwrap();

    let first = slots_with_eight_keys_per_map("");
    let cold =
        inject_staged(dir.path(), &first, &objects, &transforms).unwrap();
    let oid = cold[0].content_oid.clone().expect("a no-op page still gets a blob");
    let (source_oid, params) = slot_cache_key(html, "index.html", &first);

    for build in 1..=10 {
        transforms.put_with_page(
            SLOT_PAGE_TRANSFORM,
            &source_oid,
            html.len() as u64,
            &params,
            &SlotInjectRecord {
                content_oid: oid.clone(),
                manifest_hash: "SENTINEL".to_string(),
                rewritten: false,
                residual: vec![],
            },
            (&oid, html.len() as u64),
        );
        let rebuilt = slots_with_eight_keys_per_map("");
        let warm =
            inject_staged(dir.path(), &rebuilt, &objects, &transforms).unwrap();
        assert_eq!(
            warm[0].manifest_hash, "SENTINEL",
            "build {build}: identical slot content, rebuilt from scratch, missed the cache"
        );
    }
}

/// A miss files one record whose entry is the page itself, with the summary
/// carried in it: no summary blob beside the page's.
#[test]
fn a_slot_record_is_the_page_with_its_summary_and_no_blob_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let html = "<html><head><!-- slot:head-end --></head><body></body></html>";
    std::fs::write(dir.path().join("index.html"), html).unwrap();
    let slots = head_end_slots("<meta name=\"probe\">");

    let receipts = inject_staged(dir.path(), &slots, &objects, &transforms).unwrap();

    let (source_oid, _) = slot_cache_key(html, "index.html", &slots);
    let record = transforms.get_with(&source_oid, crate::build::cache::RecordMode::Request).expect("a record");
    assert_eq!(record.transforms.keys().collect::<Vec<_>>(), vec![SLOT_PAGE_TRANSFORM]);
    assert_eq!(Some(&record.transforms[SLOT_PAGE_TRANSFORM].oid), receipts[0].content_oid.as_ref());
    let blobs = walkdir::WalkDir::new(cache_dir.path().join("objects")).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()).count();
    assert_eq!(blobs, 1, "only the page's blob");
}

/// A record an older build filed, summary in a blob of its own, still hits, and
/// the pass leaves it as it is: an upgrade rewrites no unchanged page's record.
#[test]
fn a_slot_record_from_an_older_build_hits_and_is_not_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let html = "<html><head><!-- slot:not-a-slot --></head><body></body></html>";
    std::fs::write(dir.path().join("index.html"), html).unwrap();
    let slots = head_end_slots("");
    let cold = inject_staged(dir.path(), &slots, &objects, &transforms).unwrap();
    let oid = cold[0].content_oid.clone().unwrap();
    std::fs::remove_dir_all(cache_dir.path().join("transforms")).unwrap();
    let (source_oid, params) = slot_cache_key(html, "index.html", &slots);
    let legacy = SlotInjectRecord { content_oid: oid.clone(), manifest_hash: "SENTINEL".to_string(), rewritten: false, residual: vec![] };
    transforms.put_summary(SLOT_INJECT_TRANSFORM, &source_oid, html.len() as u64, &params, &legacy, Some((&oid, html.len() as u64)));
    let path = transforms.record_path(&source_oid);
    let before = std::fs::read(&path).unwrap();

    let warm = inject_staged(dir.path(), &head_end_slots(""), &objects, &transforms).unwrap();

    assert_eq!(warm[0].manifest_hash, "SENTINEL", "the older record missed");
    assert_eq!(std::fs::read(&path).unwrap(), before, "the older record was rewritten");
}

/// A later pass in the same process reads no record for a page whose bytes
/// before injection are unchanged: with every record gone, it still answers
/// and writes none back.
#[test]
fn a_rebuild_in_the_same_process_reads_no_slot_record() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    // A marker no slot claims: the page is keyed, and injection leaves the stage as it was.
    let html = "<html><head><!-- slot:not-a-slot --></head><body></body></html>";
    std::fs::write(dir.path().join("index.html"), html).unwrap();
    let slots = head_end_slots("<meta name=\"probe\">");

    let cold = inject_staged(dir.path(), &slots, &objects, &transforms).unwrap();
    std::fs::remove_dir_all(cache_dir.path().join("transforms")).unwrap();
    let warm = inject_in_this_process(dir.path(), &slots, &objects, &transforms).unwrap();

    assert_eq!(warm[0].manifest_hash, cold[0].manifest_hash);
    assert_eq!(warm[0].content_oid, cold[0].content_oid);
    assert!(!cache_dir.path().join("transforms").exists(), "the second pass looked its record up again and rewrote it");
}

#[test]
fn a_pass_in_a_new_process_reads_no_blob_an_earlier_pass_checked() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let paths = crate::moss_paths::MossPaths::from_moss_dir(cache_dir.path().join(".moss"));
    // No marker, so the page is never re-linked: a link moves the blob's change time,
    // and this helper keeps no staged-link record to say the page is already in place.
    std::fs::write(dir.path().join("index.html"), "<html><head></head><body>no markers</body></html>").unwrap();
    let slots = ResolvedSlots::empty();
    let stores = || {
        let objects = crate::build::cache::ObjectStore::for_slot_pass(&paths);
        let transforms = crate::build::cache::TransformCache::for_slot_pass(&paths, &objects);
        (objects, transforms)
    };
    // The cold pass stores its blobs without checking them, so the second is the one
    // that reads and verifies them.
    for _ in 0..2 {
        let (objects, transforms) = stores();
        inject_staged(dir.path(), &slots, &objects, &transforms).unwrap();
        objects.save_verified_keeping_unchecked().unwrap();
    }

    let (objects, transforms) = stores();
    crate::build::cache::blob_residency::HASH_READS.with(|count| count.set(0));
    inject_staged(dir.path(), &slots, &objects, &transforms).unwrap();

    assert_eq!(crate::build::cache::blob_residency::HASH_READS.with(|count| count.get()), 0, "the second pass re-read a blob the first one verified");
}

/// A sweep of the cache marks what transform records name, and the page a slot
/// record points at is named only inside the record's own JSON blob. Collecting
/// it makes the next build inject and store every page again, which grows the
/// store past the sweep's threshold, which collects them again.
#[test]
fn a_cache_sweep_keeps_the_page_a_slot_record_names() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let paths = crate::moss_paths::MossPaths::from_moss_dir(cache_dir.path().join(".moss"));
    let objects = crate::build::cache::ObjectStore::new(paths.cache_local_objects());
    let transforms = crate::build::cache::TransformCache::new(
        paths.cache_local_transforms(),
        crate::build::cache::ObjectStore::new(paths.cache_local_objects()),
    );
    let html = "<html><head><!-- slot:head-end --></head><body></body></html>";
    std::fs::write(dir.path().join("index.html"), html).unwrap();
    let slots = head_end_slots("<meta name=\"x\">");

    let oid = inject_staged(dir.path(), &slots, &objects, &transforms).unwrap()[0].content_oid.clone().unwrap();
    crate::build::cache::gc(&paths, &crate::build::lifecycle::gc_token_for_test()).unwrap();

    assert!(objects.get_path(&oid).is_some(), "the sweep collected the page a live record names");
}

/// A record can outlive its blob (GC). A receipt naming a missing blob would
/// hand `ship_phase` nothing to read, so the hit is refused and the page takes
/// the miss path, which stores the bytes again.
///
/// The record is the one the pass wrote, and the test checks it is there and
/// still readable once the blob is gone. Without a record the next pass misses
/// and re-stores the blob whether or not the hit is refused, so the final
/// assertions would hold for a pass that never cached anything.
///
/// It runs over the slot pass's own stores too: those live on this computer,
/// which may purge a blob, and nothing in the synced cache backs it up.
#[test]
fn a_record_naming_a_collected_blob_is_a_miss_that_stores_it_again() {
    let cache_dir = tempfile::tempdir().unwrap();
    let paths = crate::moss_paths::MossPaths::from_moss_dir(cache_dir.path().join("site/.moss"));
    let slot_pass = crate::build::cache::ObjectStore::for_slot_pass(&paths);
    let slot_pass_transforms = crate::build::cache::TransformCache::for_slot_pass(&paths, &slot_pass);
    for (objects, transforms) in [slot_test_cache(cache_dir.path()), (slot_pass, slot_pass_transforms)] {
        a_record_naming_a_collected_blob_is_a_miss_over(&objects, &transforms);
    }
}

fn a_record_naming_a_collected_blob_is_a_miss_over(
    objects: &crate::build::cache::ObjectStore,
    transforms: &crate::build::cache::TransformCache,
) {
    let dir = tempfile::tempdir().unwrap();
    // A marker no slot claims: the page is keyed, and injection leaves the stage as it was.
    let html = "<html><head><!-- slot:not-a-slot --></head><body></body></html>";
    std::fs::write(dir.path().join("index.html"), html).unwrap();
    let slots = ResolvedSlots::empty();

    let cold =
        inject_staged(dir.path(), &slots, &objects, &transforms).unwrap();
    let oid = cold[0].content_oid.clone().unwrap();
    let cached = cached_slot_record(&transforms, html, "index.html", &slots)
        .expect("fixture: the cold pass cached its page");
    assert_eq!(cached.content_oid, oid, "fixture: the record names the blob about to be collected");
    std::fs::remove_file(objects.get_path(&oid).unwrap()).unwrap();
    assert!(objects.get_path(&oid).is_none(), "fixture: the blob is gone");
    assert!(
        cached_slot_record(&transforms, html, "index.html", &slots).is_some(),
        "fixture: the record outlived it, so only the blob's absence can make the next pass miss"
    );

    let warm =
        inject_staged(dir.path(), &slots, &objects, &transforms).unwrap();

    assert_eq!(warm[0].content_oid.as_deref(), Some(oid.as_str()));
    assert!(objects.get_path(&oid).is_some(), "the miss path must put the blob back");
}

/// A full or unwritable object store must not fail the pass: it costs each page
/// its `content_oid`, and the page — injected or not — still gets its hash and its
/// place in the stage. Both arms, because they store through the same call.
#[test]
fn an_unwritable_object_store_costs_a_page_its_oid_not_the_pass() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    // A file where the store's directory should be: every write beneath it fails.
    let blocker = cache_dir.path().join("not-a-dir");
    std::fs::write(&blocker, "x").unwrap();
    let objects = crate::build::cache::ObjectStore::new(blocker.join("objects"));
    let transforms = crate::build::cache::TransformCache::new(
        cache_dir.path().join("transforms"),
        crate::build::cache::ObjectStore::new(blocker.join("objects")),
    );
    std::fs::write(
        dir.path().join("marked.html"),
        "<html><head><!-- slot:head-end --></head><body></body></html>",
    )
    .unwrap();
    std::fs::write(dir.path().join("plain.html"), "<html><body>no markers</body></html>").unwrap();

    let mut receipts = inject_staged(
        dir.path(),
        &head_end_slots("<style>h1{}</style>"),
        &objects,
        &transforms,
    )
    .expect("a store that cannot take blobs must not fail the pass");
    receipts.sort_by(|a, b| a.page_path.cmp(&b.page_path));

    assert_eq!(receipts.len(), 2);
    for receipt in &receipts {
        assert_eq!(receipt.content_oid, None, "{}: nothing to name", receipt.page_path);
        let staged = std::fs::read(dir.path().join(&receipt.page_path)).unwrap();
        assert_eq!(
            receipt.manifest_hash,
            crate::build::assets::paths::compute_binary_hash(&crate::build::ship::apply_transform(
                crate::build::ship::transform_for(&receipt.page_path), &Default::default(),
                &staged,
            )),
            "{}: the hash still describes the staged bytes",
            receipt.page_path
        );
    }
    assert!(std::fs::read_to_string(dir.path().join("marked.html")).unwrap().contains("<style>h1{}</style>"));
}

#[test]
fn slot_inject_record_residual_round_trips_through_the_cache() {
    // `inject_slots` always resolves (replaces or strips) every known
    // marker, so a residual marker can never survive a REAL injection
    // call — `residual_known_slot_markers` guards a coverage bug (some
    // file skipping injection entirely), not ordinary no-content
    // markers. That means the only way to exercise the cache-hit
    // residual path is to write a record with a non-empty `residual`
    // directly (as a miss legitimately would if that bug occurred) and
    // confirm it reads back intact — which is exactly the plumbing
    // `inject_slots_into_directory_cached`'s hit branch depends on to
    // still call `log_residual_slot_markers` on a hit (a
    // prior-art requirement from `4dca6d3fc`).
    let cache_dir = tempfile::tempdir().unwrap();
    let (_, transforms) = slot_test_cache(cache_dir.path());
    let params = serde_json::json!({ "page_path": "index.html", "slots_hash": "test" });
    let record = SlotInjectRecord {
        content_oid: "0".repeat(64),
        manifest_hash: "0".repeat(16),
        rewritten: false,
        residual: vec!["footer-end".to_string()],
    };
    transforms.put_with_page(SLOT_PAGE_TRANSFORM, "xxh3:deadbeef", 4, &params, &record, (&record.content_oid, 4));

    let read_back = slot_record(&transforms, "xxh3:deadbeef", &params).expect("record readable");
    assert_eq!(read_back.residual, vec!["footer-end".to_string()]);
}

#[test]
fn a_site_without_archival_hashes_the_slots_it_hashed_before_the_edition_field() {
    let expected = crate::build::assets::paths::compute_binary_hash(br#"{"entries":{},"feature_styles":[],"listings":{}}"#);
    assert_eq!(resolved_slots_hash(&ResolvedSlots::empty()), expected);
}

/// A batch cancelled mid-run stores and links the pages it reached and leaves
/// the rest owed, with no blob and no staged link to vouch for them.
#[test]
fn a_batch_cancelled_mid_run_leaves_the_pages_it_did_not_reach_owed() {
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = tempfile::tempdir().unwrap();
    let (objects, transforms) = slot_test_cache(cache_dir.path());
    let rendered: std::collections::BTreeMap<String, String> = (0..4)
        .map(|i| (format!("p{i}.html"), format!("<html><head><!-- slot:head-end --></head><body>{i}</body></html>")))
        .collect();
    let paths = crate::moss_paths::MossPaths::from_moss_dir(dir.path().join(".moss"));
    let mut staged = StagedLinks::load(&paths, "pages", dir.path());
    let slots = head_end_slots("<style>h1{}</style>");
    let pass = inject_slots_into_directory_cached(
        dir.path(), dir.path(), &slots, &resolved_slots_hash(&slots), &Default::default(), &objects, &transforms, rendered, Vec::new(), &Default::default(), Vec::new(), &mut staged,
    )
    .unwrap();
    staged.save();
    let reached = std::sync::atomic::AtomicUsize::new(0);
    let mut pages = pass.deferred;
    let settled = settle_pages(&mut pages, dir.path(), &paths, &objects, &transforms, || {
        reached.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0
    });

    assert_eq!(settled.iter().filter(|s| **s == Settled::Stored).count(), 1, "{settled:?}");
    assert_eq!(settled.iter().filter(|s| **s == Settled::Cancelled).count(), 3, "{settled:?}");
    let mut staged = StagedLinks::load(&paths, "pages", dir.path());
    for (page, settled) in pages.iter().zip(&settled) {
        let stored = *settled == Settled::Stored;
        assert_eq!(objects.holds(page.oid()), stored, "{} blob", page.receipt.page_path);
        assert_eq!(page.receipt.content_oid.as_deref(), stored.then(|| page.oid()), "{} receipt", page.receipt.page_path);
        assert_eq!(staged.vouched_oid(&page.receipt.page_path).is_some(), stored, "{} link", page.receipt.page_path);
    }
}

fn footer_with_end_slot(form: &str) -> ResolvedSlots {
    let mut slots = ResolvedSlots::empty();
    slots.merge(
        &EnhanceResult {
            success: true,
            slots: HashMap::from([("footer-end".to_string(), EnhanceContent::Static { html: form.to_string() })]),
        },
        0,
        "native",
    );
    slots
}

const FOOTER_SHELL: &str = "<!-- moss:footer --><footer class=\"container\">\n        <!-- slot:footer-left -->\n        <!-- slot:footer-end -->\n</footer><!-- /moss:footer -->";

#[test]
fn the_footer_subscribe_form_answers_to_the_subscribe_anchor() {
    let slots = footer_with_end_slot("<div class=\"moss-subscribe\" data-state=\"idle\"><form></form></div>");
    let body = "<main><div class=\"moss-subscribe\" data-state=\"idle\"><form></form></div></main>";
    let out = inject_slots(&format!("{body}{FOOTER_SHELL}"), &slots, "index.html");
    let footer = &out[out.find("<footer").unwrap()..];
    assert!(footer.contains(r#"<div class="moss-subscribe" id="subscribe" data-state="idle">"#), "got: {out}");
    assert_eq!(out.matches(r#"id="subscribe""#).count(), 1, "only the footer's form takes the anchor: {out}");
}

#[test]
fn an_authored_subscribe_id_keeps_the_anchor() {
    let slots = footer_with_end_slot("<div class=\"moss-subscribe\" data-state=\"idle\"><form></form></div>");
    let out = inject_slots(&format!("<h2 id=\"subscribe\">Join</h2>{FOOTER_SHELL}"), &slots, "index.html");
    assert_eq!(out.matches(r#"id="subscribe""#).count(), 1, "got: {out}");
}
