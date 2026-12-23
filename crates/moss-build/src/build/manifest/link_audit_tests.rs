use super::*;

fn satisfied<'a>(keys: &[&'a str]) -> HashSet<&'a str> {
    keys.iter().copied().collect()
}

/// `stage_dir` for the pure cases: a path that exists nowhere, so the disk
/// fallback can never accidentally satisfy a candidate.
fn no_stage() -> &'static Path {
    Path::new("/nonexistent-moss-link-audit-stage")
}

/// [`super::dead_links_in_page`] over a page's HTML, read the way the seal's
/// scan reads it.
fn dead_links_in_page(page: &str, html: &str, satisfied: &HashSet<&str>, stage_dir: &Path) -> Vec<DeadLink> {
    super::dead_links_in_page(page, &root_relative_urls(html), satisfied, stage_dir)
}

fn hrefs(page_html: &str, keys: &[&str]) -> Vec<String> {
    dead_links_in_page("p/index.html", page_html, &satisfied(keys), no_stage())
        .into_iter()
        .map(|d| d.href)
        .collect()
}

// ── candidate_keys: what is and is not this module's business ───────────────

#[test]
fn a_directory_url_also_names_its_index_html() {
    assert_eq!(
        candidate_keys("/authors/ling/"),
        Some(vec!["authors/ling/".into(), "authors/ling/index.html".into()])
    );
    assert_eq!(
        candidate_keys("/authors/ling"),
        Some(vec!["authors/ling".into(), "authors/ling/index.html".into()])
    );
    assert_eq!(candidate_keys("/"), Some(vec!["index.html".into()]));
}

#[test]
fn query_and_fragment_are_not_part_of_the_path() {
    assert_eq!(
        candidate_keys("/search/?q=moss#top"),
        Some(vec!["search/".into(), "search/index.html".into()])
    );
    assert_eq!(candidate_keys("/rss.xml"), Some(vec!["rss.xml".into(), "rss.xml/index.html".into()]));
}

#[test]
fn everything_that_is_not_root_relative_is_left_alone() {
    for href in [
        "https://example.com/a",
        "http://example.com/a",
        "//cdn.example.com/a.js",
        "mailto:someone@example.com",
        "data:image/png;base64,AAAA",
        "moss-source://asset/x.png",
        "#footnote-1",
        "sibling/page/",
        "../up/",
        "",
    ] {
        assert_eq!(candidate_keys(href), None, "must ignore {href}");
    }
}

#[test]
fn a_path_escaping_the_site_root_is_ignored_rather_than_reported() {
    assert_eq!(candidate_keys("/../../etc/passwd"), None);
    assert_eq!(candidate_keys("/a/./b/"), None);
}

/// The CJK case this module exists to handle: moss emits the same file's URL percent-encoded
/// from one code path and literal from another. Decoding the href is what makes
/// the encoded form find the literal manifest key.
#[test]
fn a_percent_encoded_cjk_slug_matches_the_literal_key() {
    assert_eq!(
        candidate_keys("/authors/%E9%BB%83%E5%B1%B1/"),
        Some(vec!["authors/黃山/".into(), "authors/黃山/index.html".into()])
    );
    assert!(hrefs(
        r#"<a href="/authors/%E9%BB%83%E5%B1%B1/">x</a>"#,
        &["authors/黃山/index.html"]
    )
    .is_empty());
}

/// Decoding the href is enough, and only enough because the manifest side is
/// never encoded: a key comes from a source path through `ServedPath`, which
/// lowercases directory segments and touches nothing else. Pinned here so a
/// future encoding step in `ServedPath` shows up as this test failing rather
/// than as an advisory that fires on every CJK link.
#[test]
fn a_manifest_key_keeps_a_cjk_slug_literal() {
    let sp = ServedPath::from_source("Authors/黃山/index.html").unwrap();
    assert_eq!(sp.as_str(), "authors/黃山/index.html");
}

// ── url_attr_values: the scan ──────────────────────────────────────────────

#[test]
fn href_and_src_are_read_and_lookalike_attributes_are_not() {
    let html = r#"<a href="/a/">a</a><img src='/b.png'><img data-src="/c.png">
        <use xlink:href="/d.svg"><img srcset="/e.png 2x"><link href="/f.css">"#;
    let mut got = url_attr_values(html);
    got.sort();
    assert_eq!(got, vec!["/a/", "/b.png", "/f.css"]);
}

/// `poster=` joined `href=`/`src=` 2026-09-16 so a video's still-frame gets
/// the same dead-link coverage as its `src` — see the module docs.
#[test]
fn poster_is_read_like_href_and_src() {
    let html = r#"<video src="/videos/clip.mp4" poster="/videos/clip.thumb.jpg" data-thumb-src="/videos/clip.thumb.jpg"></video>"#;
    let mut got = url_attr_values(html);
    got.sort();
    assert_eq!(got, vec!["/videos/clip.mp4", "/videos/clip.thumb.jpg"]);
}

#[test]
fn a_theme_imported_into_its_layer_is_a_reference() {
    let html = r#"<head><style>@import url("/_moss/theme/style.ab12.css") layer(themes);</style>
        <style>body { background: url("/not-an-import.png") }</style><a href="/a/">a</a></head>
        <body><p>@import url(&quot;/prose.css&quot;);</p></body>"#;
    let mut got = root_relative_urls(html);
    got.sort();
    assert_eq!(got, vec!["/_moss/theme/style.ab12.css", "/a/"]);
}

#[test]
fn an_unterminated_attribute_ends_the_scan_without_hanging() {
    assert_eq!(url_attr_values(r#"<a href="/never-closed"#), Vec::<String>::new());
}

// ── the comparison ─────────────────────────────────────────────────────────

/// The namespace-rename shape itself: the namespace the links were written against no
/// longer exists, and the one that replaced it does.
#[test]
fn a_link_into_a_renamed_namespace_is_reported() {
    let html = r#"<a href="/author/ling/">Ling</a> <a href="/authors/ling/">Ling</a>"#;
    assert_eq!(hrefs(html, &["authors/ling/index.html"]), vec!["/author/ling/"]);
}

#[test]
fn a_page_repeating_one_broken_link_reports_it_once() {
    let html = r#"<a href="/author/ling/">1</a><a href="/author/ling/">2</a><a href="/author/ling/">3</a>"#;
    assert_eq!(hrefs(html, &[]), vec!["/author/ling/"]);
}

#[test]
fn an_emitted_asset_and_the_site_root_are_satisfied() {
    let html = r#"<a href="/">home</a><link href="/assets/style-ab12.css"><img src="/img/x.webp">"#;
    assert!(hrefs(html, &["index.html", "assets/style-ab12.css", "img/x.webp"]).is_empty());
}

/// A redirect stub is an ordinary emitted file, which is the whole reason this
/// module never reads `.moss/redirects.json`: a link to a renamed page's
/// old URL finds the stub in the manifest like any other page.
#[test]
fn a_link_to_a_redirect_stub_is_not_dead() {
    let html = r#"<a href="/old/slug/">still linked</a>"#;
    assert!(hrefs(html, &["old/slug/index.html", "new/slug/index.html"]).is_empty());
}

/// Passthrough: a directory moss copies rather than renders can reach the stage
/// without a manifest entry, and an advisory that cries wolf gets muted.
#[test]
fn a_file_present_in_the_stage_but_absent_from_the_manifest_is_not_dead() {
    let stage = std::env::temp_dir().join(format!("moss_link_audit_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(stage.join("app")).unwrap();
    std::fs::write(stage.join("app/index.html"), b"<html></html>").unwrap();

    let dead = dead_links_in_page(
        "p/index.html",
        r#"<a href="/app/">the passthrough SPA</a><a href="/nope/">gone</a>"#,
        &satisfied(&[]),
        &stage,
    );
    assert_eq!(dead.iter().map(|d| d.href.as_str()).collect::<Vec<_>>(), vec!["/nope/"]);

    let _ = std::fs::remove_dir_all(&stage);
}

// ── dead_links_among_promises: the publish-refusing subset ──────────────────

fn promised(keys: &[&str]) -> HashSet<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

/// The adjacent race this exists for: a video's page seals before
/// its encode lands, so the mp4 and the poster both read as dead links, and
/// both are keys this build itself promised (`AssetRegistry::pending_keys()`
/// for the mp4, its derived poster key for the other).
#[test]
fn a_video_and_its_poster_still_mid_encode_are_both_promised() {
    let dead = dead_links_in_page(
        "clip/index.html",
        r#"<video src="/videos/clip.mp4" poster="/videos/clip.thumb.jpg"></video>"#,
        &satisfied(&[]),
        no_stage(),
    );
    assert_eq!(dead.len(), 2);

    let promises = promised(&["videos/clip.mp4", "videos/clip.thumb.jpg"]);
    let gated = dead_links_among_promises(&dead, &promises);
    assert_eq!(gated.len(), 2, "both the mp4 and its poster must gate publish");
}

/// An external URL never even reaches `dead_links_in_page` (it is not a
/// root-relative candidate at all), so it cannot gate a publish either —
/// pinned here at the layer the publish gate actually reads.
#[test]
fn an_external_url_is_not_promised_because_it_was_never_a_candidate() {
    let dead = dead_links_in_page(
        "clip/index.html",
        r#"<video poster="https://cdn.example.com/clip.thumb.jpg"></video>"#,
        &satisfied(&[]),
        no_stage(),
    );
    assert!(dead.is_empty(), "an external URL must not be scanned as a candidate");
}

/// A deliberately unbuilt draft: the page it links to was never sealed and
/// was never promised by any in-flight encode either. Advisory, not a
/// refusal — the author left it out on purpose.
#[test]
fn a_link_to_an_unbuilt_draft_is_not_promised() {
    let dead = dead_links_in_page(
        "clip/index.html",
        r#"<a href="/drafts/unfinished/">still a draft</a>"#,
        &satisfied(&[]),
        no_stage(),
    );
    assert_eq!(dead.len(), 1);
    let promises = promised(&["videos/clip.mp4"]);
    assert!(dead_links_among_promises(&dead, &promises).is_empty());
}

/// An optional variant the site never dispatched (no `set_pending` ever ran
/// for it) is not this build's promise, however dead the link reads.
#[test]
fn an_optional_variant_never_dispatched_is_not_promised() {
    let dead = dead_links_in_page(
        "clip/index.html",
        r#"<source src="/img/hero.avif">"#,
        &satisfied(&[]),
        no_stage(),
    );
    assert_eq!(dead.len(), 1);
    let promises = promised(&["videos/clip.mp4"]);
    assert!(dead_links_among_promises(&dead, &promises).is_empty());
}

/// A permanently failed encode must never gate publish forever — there is no
/// override, so a stuck refusal would have no way out. The caller is
/// responsible for this by construction: a failed key drops out of
/// `AssetRegistry::pending_keys()` (see `assets.rs`'s own test), so it never
/// reaches `promised` in the first place. Pinned here at the filter itself so
/// the property holds even if a caller passes a stale promise set by mistake
/// — i.e. NOT promised is the only thing that keeps this safe, and that is
/// exactly what this test fixes in place.
#[test]
fn a_key_absent_from_promised_never_gates_however_dead_the_link() {
    let dead = dead_links_in_page(
        "clip/index.html",
        r#"<video src="/videos/clip.mp4" poster="/videos/clip.thumb.jpg"></video>"#,
        &satisfied(&[]),
        no_stage(),
    );
    assert_eq!(dead.len(), 2);
    // The failed video's keys are simply not in the promised set — exactly
    // what a caller sees after `set_failed` has run.
    assert!(dead_links_among_promises(&dead, &promised(&[])).is_empty());
}

// ── the WARN summary (2026-09-16) ───────────────────────────────────────────
//
// audit_and_report used to `log::warn!` once PER dead link — a site with one
// stale namespace repeated across 100+ pages flooded a Send Logs bundle's
// "RECENT ERRORS" (its 100 most-recent warn/error signatures) with nothing
// but this module. The fix is one WARN per build naming a few examples, with
// the full per-link list moved to DEBUG.

fn dead_links(pairs: &[(&str, &str)]) -> Vec<DeadLink> {
    pairs
        .iter()
        .map(|(page, href)| DeadLink { page: page.to_string(), href: href.to_string() })
        .collect()
}

#[test]
fn no_dead_links_produces_no_summary() {
    assert_eq!(summary_line(&dead_links(&[])), None);
}

#[test]
fn a_summary_names_every_link_up_to_the_example_cap() {
    let links = dead_links(&[("a.html", "/x"), ("b.html", "/y")]);
    let line = summary_line(&links).unwrap();
    assert!(line.contains("2 root-relative reference"), "{line}");
    assert!(line.contains("'/x' in 'a.html'"), "{line}");
    assert!(line.contains("'/y' in 'b.html'"), "{line}");
    assert!(!line.contains("more"), "{line}");
}

/// The regression case: 100+ occurrences of one dead link must cost the
/// bundle ONE warn-level line, not one per occurrence.
#[test]
fn a_summary_past_the_example_cap_names_a_few_and_counts_the_rest() {
    let links = dead_links(&[
        ("a.html", "/x"),
        ("b.html", "/x"),
        ("c.html", "/x"),
        ("d.html", "/x"),
        ("e.html", "/x"),
    ]);
    let line = summary_line(&links).unwrap();
    assert!(line.contains("5 root-relative reference"), "{line}");
    assert!(line.contains("and 2 more"), "{line}");
    // Exactly SUMMARY_EXAMPLES (3) occurrences named, not all 5.
    assert_eq!(line.matches("'/x' in").count(), 3, "{line}");
}

/// A redirect stub for a hand-made `.html` address, and the feed's alias copy,
/// are manifest keys like any other file: a link to either resolves.
#[test]
fn a_link_to_a_redirected_html_address_or_the_feed_alias_is_not_dead() {
    let html = r#"<a href="/scale-compare.html">old</a><a href="/feed.xml">feed</a>"#;
    assert!(hrefs(html, &["scale-compare.html", "feed.xml", "rss.xml"]).is_empty());
}

// ── entity-encoded attribute values ─────────────────────────────────────────

/// The renderer escapes an apostrophe in a file name as `&#39;`. The file is
/// on disk under its real name, so the reference is satisfied.
#[test]
fn an_entity_encoded_apostrophe_matches_the_real_file_name() {
    let html = r#"<img src="/media/A_Carpenter&#39;s_Workshop.jpg">"#;
    assert!(hrefs(html, &["media/A_Carpenter's_Workshop.jpg"]).is_empty());
    // And a truly missing file is still reported, with the href as written.
    assert_eq!(hrefs(html, &[]), vec!["/media/A_Carpenter&#39;s_Workshop.jpg"]);
}

#[test]
fn an_encoded_ampersand_in_a_file_name_matches_too() {
    let html = r#"<a href="/files/Q&amp;A.pdf">"#;
    assert!(hrefs(html, &["files/Q&A.pdf"]).is_empty());
}

#[test]
fn an_entity_hash_is_not_mistaken_for_a_fragment() {
    // `&#39;` contains a `#`; splitting on it before decoding would cut the
    // path at "/media/A_Carpenter&".
    let keys = candidate_keys("/media/it&#39;s.jpg").unwrap();
    assert_eq!(keys[0], "media/it's.jpg");
}

// ── the printed list ────────────────────────────────────────────────────────

#[test]
fn the_summary_no_longer_points_at_debug_logs() {
    let line = summary_line(&dead_links(&[("a.html", "/x")])).unwrap();
    assert!(!line.contains("debug"), "{line}");
}

#[test]
fn the_list_names_every_link_with_its_page() {
    let lines = list_lines(&dead_links(&[("a.html", "/x"), ("b.html", "/y")]));
    assert_eq!(lines, vec!["  '/x' in 'a.html'", "  '/y' in 'b.html'"]);
}

#[test]
fn a_long_list_is_capped_and_counts_the_rest() {
    let pairs: Vec<(String, String)> =
        (0..23).map(|i| (format!("p{i}.html"), format!("/gone{i}"))).collect();
    let refs: Vec<(&str, &str)> = pairs.iter().map(|(p, h)| (p.as_str(), h.as_str())).collect();
    let lines = list_lines(&dead_links(&refs));
    assert_eq!(lines.len(), LIST_CAP + 1, "{lines:?}");
    assert_eq!(lines[LIST_CAP - 1], "  '/gone19' in 'p19.html'");
    assert_eq!(lines[LIST_CAP], "  and 3 more");
}

#[test]
fn no_dead_links_print_no_list() {
    assert!(list_lines(&[]).is_empty());
}

/// The list goes through the uncounted output path, so it cannot raise the
/// `--strict` problem count however many links it names.
#[test]
fn printing_the_list_does_not_count_as_a_problem() {
    let _ = crate::build::cli_output::take_cli_problems();
    print_list(&dead_links(&[("a.html", "/x"), ("b.html", "/y")]));
    assert_eq!(crate::build::cli_output::take_cli_problems(), 0);
}

#[test]
fn printed_links_show_the_decoded_href_not_the_entity_text() {
    let links = dead_links(&[("a.html", "/media/it&#39;s.jpg")]);
    assert_eq!(list_lines(&links), vec!["  '/media/it's.jpg' in 'a.html'"]);
    assert!(summary_line(&links).unwrap().contains("'/media/it's.jpg' in 'a.html'"));
}

mod drafts {
    use crate::build::manifest::link_audit::drafts::drafts_linked;
    use crate::build::types::ParsedDocument;

    fn page(source: &str, url_path: &str, html: &str, draft: bool) -> ParsedDocument {
        ParsedDocument {
            source_path: Some(source.into()),
            url_path: url_path.into(),
            html_content: html.into(),
            draft: draft.then_some(true),
            ..Default::default()
        }
    }

    fn no_source(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn relative_and_root_links_into_a_draft_are_found_with_their_source_line() {
        let docs = vec![
            page("notes/about.md", "notes/about/index.html", r#"<a href="../../wip/">w</a> <a href="/wip/">x</a> <a href="/other/">o</a>"#, false),
            page("wip.md", "wip/index.html", "<p>draft</p>", true),
        ];
        let found = drafts_linked(&docs, |src| (src == "notes/about.md").then(|| "intro\n\nSee [[wip]] now.\n".to_string()));
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].draft_source, "wip.md");
        assert_eq!(found[0].line, Some(3));
    }

    #[test]
    fn a_folder_note_draft_is_found_by_its_folder_name() {
        let docs = vec![
            page("about.md", "about/index.html", r#"<a href="/wip/">w</a>"#, false),
            page("wip/index.md", "wip/index.html", "<p>draft</p>", true),
        ];
        let found = drafts_linked(&docs, |_| Some("intro\n\nSee [[wip]] now.\n".to_string()));
        assert_eq!(found[0].line, Some(3));
    }

    #[test]
    fn a_link_to_an_empty_page_is_refused_without_calling_it_a_draft() {
        let mut empty = page("later.md", "later/index.html", "", true);
        empty.mark_empty_source();
        let docs = vec![page("about.md", "about/index.html", r#"<a href="/later/">l</a>"#, false), empty];
        let found = drafts_linked(&docs, no_source);
        assert!(found[0].empty, "{found:?}");
        let text = crate::deploy::drafts_linked_refusal_text(&found);
        assert!(text.contains("an empty page") && text.contains("`later.md` has nothing in it yet"), "{text}");
        assert!(!text.contains("draft"), "{text}");
    }

    #[test]
    fn a_draft_linking_to_a_draft_is_not_reported() {
        let docs = vec![
            page("a.md", "a/index.html", r#"<a href="/b/">b</a>"#, true),
            page("b.md", "b/index.html", "<p>b</p>", true),
        ];
        assert!(drafts_linked(&docs, no_source).is_empty());
    }

    #[test]
    fn external_anchor_and_published_links_are_not_reported() {
        let docs = vec![
            page("a.md", "a/index.html", r##"<a href="https://x.test/b/">e</a> <a href="#b">f</a> <a href="/c/">c</a>"##, false),
            page("b.md", "b/index.html", "<p>b</p>", true),
            page("c.md", "c/index.html", "<p>c</p>", false),
        ];
        assert!(drafts_linked(&docs, no_source).is_empty());
    }
}

#[test]
fn a_dead_href_inside_a_template_is_not_reported_but_the_same_one_outside_is() {
    let template = r#"<template data-slug="x"><a href="/ask/?to=Japan">Ask</a></template>"#;
    assert!(hrefs(template, &[]).is_empty(), "a template's content is inert, never a link");
    assert_eq!(hrefs(&format!(r#"{template}<a href="/ask/?to=Japan">Ask</a>"#), &[]), ["/ask/?to=Japan"]);
}

#[test]
fn a_page_missing_from_the_scan_memo_is_still_audited() {
    use crate::build::manifest::{HashBucket, PendingManifest, SiteHashes};
    let stage = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(stage.path().join("old")).unwrap();
    std::fs::write(stage.path().join("old/index.html"), r#"<a href="/gone/">x</a>"#).unwrap();
    let mut m = PendingManifest::new(SiteHashes::default());
    m.apply_message("old/index.html".to_string(), "aaaaaaaaaaaaaaaa", HashBucket::Files, None);
    let sealed = m.seal();

    let dead = audit(stage.path(), &sealed, &PageLinks::new());
    assert_eq!(dead, vec![DeadLink { page: "old/index.html".into(), href: "/gone/".into() }]);
}
