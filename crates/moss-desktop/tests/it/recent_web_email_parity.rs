//! Integration: `:::recent` smoke test for a multi-lang site
//!
//! Exercises the web and email code paths in-process so the contract is
//! reproducible and CI-gated. Two invariants:
//!
//! 1. **Web HTML path renders the FALLBACK markdown** (the per-page processor
//!    in `process_markdown_file` does not carry the build's post slice).
//! 2. **Email body renders the POST LIST** (`render_email_html` takes `posts` +
//!    `page_scope` and expands `:::recent` against the same `ParsedDocument`
//!    slice the web pipeline produces).
//!
//! Why an integration test in `tests/` and not a unit in `newsletter.rs`:
//! the unit tests in `infra/newsletter.rs` cover the email expansion with
//! a hand-built `Vec<ParsedDocument>`, and the pipeline tests in
//! `markdown/pipeline.rs` cover the web fallback. Neither file covers the
//! **parity** assertion — same digest markdown source, same multi-lang
//! post slice — routed through both code paths. That's what makes this an
//! integration smoke test, not a unit retread.

use std::collections::HashMap;

use moss::build::markdown::{process_markdown_file, PageContext, SiteMarkdown};
use moss::build::types::ParsedDocument;
use moss::i18n::Language;
use moss::newsletter::render_email_html;

/// Build a `ParsedDocument` that looks enough like a real post for both
/// `recent::query_posts` (the web side) and `expand_recent_then_strip`
/// (the email side) to filter and render it. URL prefix carries the
/// language scope per `recent::query_posts`.
///
/// Uses `Default::default()` + field assignment rather than a struct
/// literal — `ParsedDocument` carries a `pub(crate)` field
/// (`direct_children_sort`) that the integration test cannot name, so
/// `..Default::default()` won't compile from outside the crate.
fn make_post(url_path: &str, title: &str, date: &str, description: &str) -> ParsedDocument {
    let mut p = ParsedDocument::default();
    p.url_path = url_path.to_string();
    p.title = title.to_string();
    p.date = Some(date.to_string());
    p.description = Some(description.to_string());
    p
}

/// The digest source the writer would put at `en/digest.md` — the same
/// markdown is exercised by both the web pipeline (which renders the
/// fallback) and the email pipeline (which renders the actual post list).
///
/// Args use the canonical attribute-block syntax `{key="value"}` documented
/// in `parse_recent_args` (moss-core/src/ast/shortcode_extract.rs L112).
/// A bare `count="2"` is rejected by `parse_attrs` (it requires a leading
/// `{`); the count then falls back to the renderer's `DEFAULT_COUNT` (10),
/// defeating the "expect 2 most recent" assertion.
const DIGEST_SOURCE: &str = "---\n\
title: Newsletter Digest\n\
---\n\
\n\
Welcome to the weekly digest.\n\
\n\
:::recent {count=\"2\"}\n\
_no posts yet — visit the [news](news/) page._\n\
:::\n\
\n\
Thanks for reading.\n";

/// Three English posts (one outside the cutoff window — count=2 caps the
/// list anyway), two Chinese posts. The integration test asserts language
/// scoping cleanly partitions the two sets.
fn multi_lang_post_set() -> Vec<ParsedDocument> {
    vec![
        // EN posts (newest first by date, but order in slice is arbitrary —
        // recent::query_posts sorts internally).
        make_post(
            "en/posts/post-1.html",
            "EN Post One",
            "2026-04-15",
            "First English post",
        ),
        make_post(
            "en/posts/post-2.html",
            "EN Post Two",
            "2026-05-01",
            "Second English post",
        ),
        make_post(
            "en/posts/post-3.html",
            "EN Post Three",
            "2026-05-20",
            "Third English post — newest",
        ),
        // ZH posts.
        make_post(
            "zh/posts/post-1.html",
            "中文文章一",
            "2026-04-20",
            "First Chinese post",
        ),
        make_post(
            "zh/posts/post-2.html",
            "中文文章二",
            "2026-05-10",
            "Second Chinese post",
        ),
    ]
}

#[test]
fn recent_web_path_renders_fallback_on_digest_page() {
    // Invariant: the per-page web pipeline has no post slice in
    // scope, so a `:::recent` block in `en/digest.md` falls back to its
    // body markdown. The fallback should reach the rendered HTML, and no
    // raw `:::recent` fence should leak.
    let page_map: HashMap<String, String> = HashMap::new();
    let doc = process_markdown_file(
        "en/digest.md",
        DIGEST_SOURCE,
        "test-recent",
        &page_map,
        false,
        Language::En,
        Some("test-recent-site"),
        SiteMarkdown::default(),
        None,
        None,
        None,
        // Nested digest page, not a nav page; production seta URL; no folder language.
        PageContext::default(),
    )
    .expect("digest page must build without panic");

    let html = &doc.html_content;
    // Fallback markdown rendered as ordinary content.
    assert!(
        html.contains("no posts yet"),
        "web fallback text must render, got: {html}"
    );
    // The fallback link target survives the pipeline (relative link
    // resolution / wikilink rewriting can move the href, but the
    // anchor text 'news' must still appear).
    assert!(
        html.contains("news"),
        "web fallback link text must survive, got: {html}"
    );
    // Surrounding paragraphs ride through too.
    assert!(html.contains("Welcome to the weekly digest"), "got: {html}");
    assert!(html.contains("Thanks for reading"), "got: {html}");
    // No raw shortcode markers leak.
    assert!(
        !html.contains(":::recent"),
        "raw `:::recent` fence must not leak into web HTML, got: {html}"
    );
    assert!(
        !html.contains(":::"),
        "no shortcode fence (open OR close) must leak, got: {html}"
    );
}

#[test]
fn recent_email_path_renders_post_list_for_en_scope() {
    // Invariant: when the email renderer has the post slice and a
    // page scope, `:::recent` expands to the actual post list — both in
    // the HTML body and the plain-text body.
    let posts = multi_lang_post_set();
    let (html, plain) = render_email_html(
        DIGEST_SOURCE,
        "https://test-recent.mosspub.com",
        "Test Recent",
        "weekly digest",
        "https://test-recent.mosspub.com/unsubscribe",
        Some(&posts),
        "en",
        true, // math: [site].math default (absent key => true)
        true, // hard_line_breaks: [site] default (Obsidian parity) — must match
              // the web side above, since this file asserts web/email parity
        "",
        None,
    );

    // count="2" caps the list at the two newest EN posts (post-3 + post-2).
    assert!(html.contains("EN Post Three"), "email html missing EN Post Three: {html}");
    assert!(html.contains("EN Post Two"), "email html missing EN Post Two: {html}");
    assert!(plain.contains("EN Post Three"), "email plain missing EN Post Three: {plain}");
    assert!(plain.contains("EN Post Two"), "email plain missing EN Post Two: {plain}");

    // count=2 → post-1 is dropped.
    assert!(
        !html.contains("EN Post One"),
        "count=2 must cap the list — EN Post One should not appear: {html}"
    );

    // Scope filtering: zh/* posts must not surface in an en-scoped digest.
    assert!(
        !html.contains("中文文章"),
        "page_scope='en' must not surface zh/* posts in HTML: {html}"
    );
    assert!(
        !plain.contains("中文文章"),
        "page_scope='en' must not surface zh/* posts in plain text: {plain}"
    );

    // Fallback text must NOT appear once real posts replaced the block.
    assert!(
        !html.contains("no posts yet"),
        "fallback text should not survive when posts matched: {html}"
    );

    // Surrounding paragraphs ride through the email walker.
    assert!(html.contains("Welcome to the weekly digest"), "got: {html}");
    assert!(html.contains("Thanks for reading"), "got: {html}");

    // No raw fence markers leak into the email.
    assert!(
        !html.contains(":::recent"),
        "raw `:::recent` fence must not leak into email HTML, got: {html}"
    );
}

#[test]
fn recent_email_path_renders_post_list_for_zh_scope() {
    // Mirror-side of the en-scope test: a zh-scoped digest surfaces only
    // zh/* posts, never en/*. Pinning both directions catches a scope-comparison bug
    // that would only leak in one direction (e.g., a starts_with that
    // matched empty prefixes).
    let posts = multi_lang_post_set();
    let (html, plain) = render_email_html(
        DIGEST_SOURCE,
        "https://test-recent.mosspub.com",
        "Test Recent",
        "weekly digest",
        "https://test-recent.mosspub.com/unsubscribe",
        Some(&posts),
        "zh",

        true, // math: [site].math default (absent key => true)
        true, // hard_line_breaks: [site] default (Obsidian parity) — must match
              // the web side above, since this file asserts web/email parity
        "",
        None,
    );

    // Both zh posts surface (count=2 = exactly the set).
    assert!(html.contains("中文文章一"), "email html missing zh post 1: {html}");
    assert!(html.contains("中文文章二"), "email html missing zh post 2: {html}");
    assert!(plain.contains("中文文章一"), "email plain missing zh post 1: {plain}");
    assert!(plain.contains("中文文章二"), "email plain missing zh post 2: {plain}");

    // No en posts in zh digest.
    assert!(
        !html.contains("EN Post"),
        "page_scope='zh' must not surface en/* posts: {html}"
    );
}

#[test]
fn recent_email_and_web_agree_on_fence_strip() {
    // Cross-path invariant: the closing `:::` fence must be stripped on
    // BOTH paths. If either path is left with a raw fence, the parity
    // assertion (same source, two emitters) breaks at the
    // surface level. This test is the cheap canary that catches a
    // regression in either emitter without re-running the full content
    // assertions above.
    let page_map: HashMap<String, String> = HashMap::new();
    let doc = process_markdown_file(
        "en/digest.md",
        DIGEST_SOURCE,
        "test-recent",
        &page_map,
        false,
        Language::En,
        Some("test-recent-site"),
        SiteMarkdown::default(),
        None,
        None,
        None,
        // Nested digest page, not a nav page; production seta URL; no folder language.
        PageContext::default(),
    )
    .expect("digest page must build");
    let web_html = &doc.html_content;

    let posts = multi_lang_post_set();
    let (email_html, email_plain) = render_email_html(
        DIGEST_SOURCE,
        "https://test-recent.mosspub.com",
        "Test Recent",
        "",
        "",
        Some(&posts),
        "en",
        true, // math: [site].math default (absent key => true)
        true, // hard_line_breaks: [site] default (Obsidian parity) — must match
              // the web side above, since this file asserts web/email parity
        "",
        None,
    );

    for (label, body) in [
        ("web html", web_html.as_str()),
        ("email html", email_html.as_str()),
        ("email plain", email_plain.as_str()),
    ] {
        assert!(
            !body.contains(":::recent"),
            "{label}: raw opening fence leaked, got: {body}"
        );
        // The closing fence is just `:::` on its own line — search for it
        // in a way that won't false-match on, say, an emoji or a
        // URL-encoded sequence (which moss never emits in body text).
        assert!(
            !body.contains("\n:::\n") && !body.ends_with("\n:::"),
            "{label}: raw closing fence leaked, got: {body}"
        );
    }
}
