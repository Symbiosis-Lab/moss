use super::*;

// Subscriber CSV tests live in `email::storage::tests`.

/// Both email walkers must SURVIVE math, not swallow it.
///
/// This is the anti-regression test for the failure the whole feature
/// exists to prevent: enabling `ENABLE_MATH` on a walker whose match
/// ends in `_ => {}` deletes every equation, silently, in an email
/// that has already been delivered. Asserting "the TeX is present" is
/// not enough on its own — it would pass with math disabled too, since
/// the dollars would then survive as literal text.
///
/// The discriminator is therefore the presentation WRAPPER (the
/// hosted-PNG `<img>` in HTML / backticks in plain text), which literal
/// prose never acquires, plus an explicit math=false control. `!body.contains('$')`
/// reads as the same idea but is satisfied by DELETING the author's
/// delimiters, the content loss these arms exist to prevent. Assert the emitted bytes, not
/// the absence of a character the author may have typed.
///
/// Mutation check: delete either arm and the corresponding half goes
/// red with the equation missing entirely; pass bare TeX as the `body`
/// argument and the delimiter assertions go red.
#[test]
fn math_survives_both_email_walkers() {
    let markdown = "Energy $E = mc^2$ and $$a^2 + b^2 = c^2$$ done.\n";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );

    // Assert the exact emitted shape, delimiters INCLUDED. Typeset-
    // eligible math ships as the hosted-PNG `<img>`:
    // the proof that parsing happened is the `<img>` whose `alt` carries
    // the delimited source and whose `src` is the ABSOLUTE content-
    // addressed URL the build wrote the PNG under — NOT the absence of
    // `$`, which would be satisfied by deleting the author's delimiters,
    // the very content loss these arms exist to prevent.
    let inline_img = crate::build::emit::math_png::email_math_img("E = mc^2", false).unwrap();
    assert!(
        html.contains(&format!(
            "https://example.com/_moss/math/{}.png",
            inline_img.hash
        )),
        "html walker must reference the build's content-addressed PNG: {html}"
    );
    assert!(
        html.contains(r#"alt="$E = mc^2$""#),
        "the inline img's alt must carry the delimited source: {html}"
    );
    assert!(
        html.contains(&format!(r#"width="{}""#, inline_img.width_1x))
            && html.contains(&format!(r#"height="{}""#, inline_img.height_1x)),
        "the inline img must carry its 1x dims as attributes: {html}"
    );
    assert!(
        html.contains(r#"alt="$$a^2 + b^2 = c^2$$""#) && html.contains("display:block"),
        "the display equation must be a block img with `$$` in alt: {html}"
    );
    assert!(
        !html.contains("<svg"),
        "email must never carry inline svg (Gmail strips it): {html}"
    );
    assert!(
        plain.contains("`$E = mc^2$`"),
        "plain walker must keep the inline equation's `$`: {plain}"
    );
    assert!(
        plain.contains("`$$a^2 + b^2 = c^2$$`"),
        "plain walker must keep the display equation's `$$`: {plain}"
    );

    // The math=false counterpart: no `<code>` wrapper anywhere, because
    // nothing was parsed as math — the discriminator the `$`-absence
    // assertion was reaching for, stated directly.
    let (html_off, plain_off) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        false,
            false,
        "",
        None,
    );
    assert!(
        !html_off.contains("<code") && !html_off.contains("<img"),
        "math=false must not wrap anything as code or img: {html_off}"
    );
    assert!(
        html_off.contains("$E = mc^2$"),
        "math=false must leave the source untouched: {html_off}"
    );
    assert!(
        plain_off.contains("$E = mc^2$") && !plain_off.contains('`'),
        "math=false plain text must stay literal: {plain_off}"
    );
}

/// The email twin of moss-core's
/// `a_false_positive_math_span_loses_no_characters`.
///
/// `[site].math` defaults ON, so prose that merely *looks* like math
/// reaches every default newsletter. Both of these parse as math — a
/// `$` followed by anything but whitespace or an ASCII digit closes the
/// span, so `$5-$` and `一个$a，两个$` are spans — and neither may LOSE
/// characters. An
/// email cannot be corrected after sending, which is why this case is
/// pinned here and not only on the web path.
///
/// The two spans diverge deliberately: `5-` is
/// typeset-eligible, so it upgrades to the hosted-PNG `<img>` whose
/// `alt` carries the full `$5-$` source (email parity with the web,
/// which typesets the same false positive); `a，两个` carries CJK, is
/// REFUSED, and must keep the escaped-source `<code>` form byte-exact.
/// The plain-text walker keeps the source for both.
///
/// Mutation check: pass the bare inner TeX as `push_email_code_span`'s
/// `body` (or drop `math_source` from the plaintext arm) and the CJK
/// half goes red with the `$` missing; drop the `email_math_html` arm
/// and the eligible half loses its img.
#[test]
fn currency_prose_survives_both_email_walkers_byte_exact() {
    const CODE_OPEN: &str = r#"<code style="background: #f0f0f0; padding: 2px 4px; border-radius: 3px; font-family: monospace; font-size: 14px;">"#;

    // Typeset-eligible span: `$5-$` becomes an <img>; the author's exact
    // bytes survive in alt, and the surrounding prose is untouched.
    let (html, plain) = render_email_html(
        "Prices range $5-$x today.\n",
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    assert!(
        html.contains(r#"alt="$5-$""#),
        "eligible span's img alt must carry the author's exact bytes: {html}"
    );
    assert!(
        html.contains("Prices range <img") && html.contains("x today."),
        "prose around the span must be untouched: {html}"
    );
    assert!(
        plain.contains("Prices range `$5-$`x today."),
        "plain walker lost characters: {plain}"
    );

    // CJK-refused span: stays the escaped-source <code> form byte-exact.
    let (html, plain) = render_email_html(
        "一个$a，两个$b。\n",
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    let want_html = format!("一个{CODE_OPEN}$a，两个$</code>b。");
    assert!(
        html.contains(&want_html),
        "refused span must keep the code form.\n  want: {want_html}\n  got:  {html}"
    );
    assert!(
        !html.contains("<img"),
        "refused math must never reference a PNG that was not emitted: {html}"
    );
    assert!(
        plain.contains("一个`$a，两个$`b。"),
        "plain walker lost characters: {plain}"
    );

    // Byte-identity, stated directly: dropping the presentation wrapper
    // must give back exactly what the author typed.
    assert!(
        want_html
            .replace(CODE_OPEN, "")
            .replace("</code>", "")
            .contains("一个$a，两个$b。"),
        "the expected html is not byte-identical to the author's text"
    );
}

/// Footnote text is never dropped — end to end, through `render_email_html`.
///
/// The invariant is old; the mechanism behind it is not. This used to assert
/// that `email_parser_options` REMOVED `ENABLE_FOOTNOTES`, on the reasoning
/// that walkers without footnote arms would route definition text into
/// `_ => {}` and delete it. Turning the bit off is not the safe side of that
/// trade: with footnotes disabled, `[^label]: <url>` is a well-formed
/// CommonMark link reference definition, so pulldown consumes the line and
/// emits nothing whatsoever — a strictly worse deletion, invisible because it
/// happens in the parser rather than in a match arm. Both walkers now have
/// arms; see `a_url_bodied_footnote_is_not_eaten_as_a_link_reference_definition`
/// for the shape that regressed.
///
/// Kept as the end-to-end check: the walker-level tests below call
/// `markdown_to_email_body` directly, and this is the one that proves the
/// footnote survives the full `render_email_html` assembly.
#[test]
fn footnote_text_is_never_dropped_from_a_delivered_email() {
    assert!(
        moss_core::ast::parser_options(true).contains(pulldown_cmark::Options::ENABLE_FOOTNOTES),
        "email must parse footnotes — disabling them hands `[^x]: <url>` to \
         CommonMark's link-reference-definition rule, which deletes it silently"
    );

    let markdown = "Claim.[^1]\n\n[^1]: The supporting detail.\n";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );

    for (label, body) in [("html", &html), ("plain", &plain)] {
        assert!(
            body.contains("The supporting detail"),
            "{label} walker dropped the footnote text: {body}"
        );
    }
}

#[test]
fn email_defaults_resolve_from_source_path_with_translated_dirs() {
    // The email path receives the SOURCE file already resolved by
    // navigation — including CJK / translated directory names (dir_overrides)
    // that the old url→filesystem heuristic could never reach. Verify both an
    // absolute source (the form resolve_page_source broadcasts) and a
    // project-relative one resolve to the right file + identity.
    let tmp_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .join("target/test-tmp");
    std::fs::create_dir_all(&tmp_root).unwrap();
    let dir = tempfile::Builder::new().tempdir_in(&tmp_root).unwrap();
    let folder = dir.path();
    let rel = "文字/旅行/海岸公园.md";
    let abs = folder.join(rel);
    std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
    std::fs::write(
        &abs,
        "---\ntitle: 海岸公园\n---\n\n这片海岸风很大。",
    )
    .unwrap();

    // Absolute source path (as broadcast on PREVIEW_URL_CHANGED.sourcePath).
    let got = article_email_defaults_from_source(&folder.to_string_lossy(), &abs.to_string_lossy())
        .expect("absolute source should resolve");
    assert_eq!(got.title, "海岸公园");
    assert_eq!(
        got.article_path, rel,
        "identity is the project-relative source path"
    );
    assert!(!got.preview.is_empty());

    // A project-relative source resolves identically.
    let got_rel = article_email_defaults_from_source(&folder.to_string_lossy(), rel)
        .expect("relative source should resolve");
    assert_eq!(got_rel.article_path, rel);
    assert_eq!(got_rel.title, "海岸公园");

    // A missing source surfaces a read error (not a silent skip).
    assert!(
        article_email_defaults_from_source(&folder.to_string_lossy(), "文字/missing.md").is_err()
    );

    // A readable source OUTSIDE the project folder is rejected, never
    // promoted to an absolute-path identity.
    let outside = tempfile::Builder::new().tempdir_in(&tmp_root).unwrap();
    let outside_file = outside.path().join("post.md");
    std::fs::write(&outside_file, "---\ntitle: X\n---\nbody").unwrap();
    assert!(
        article_email_defaults_from_source(
            &folder.to_string_lossy(),
            &outside_file.to_string_lossy(),
        )
        .is_err(),
        "source outside the project folder must error, not emit an absolute identity"
    );
}

#[test]
fn email_defaults_site_email_local_part_from_state_toml() {
    // Verify that article_email_defaults_from_source populates
    // `site_email_local_part` from `.moss/state.toml [deployment].site_id`.
    // "Chao Xi" → slug rule → "chao-xi".
    let tmp_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .join("target/test-tmp");
    std::fs::create_dir_all(&tmp_root).unwrap();
    let dir = tempfile::Builder::new().tempdir_in(&tmp_root).unwrap();
    let folder = dir.path();

    // Write .moss/state.toml with site_id = "Chao Xi".
    let moss_dir = folder.join(".moss");
    std::fs::create_dir_all(&moss_dir).unwrap();
    std::fs::write(
        moss_dir.join("state.toml"),
        "[deployment]\nsite_id = \"Chao Xi\"\n",
    )
    .unwrap();

    // Write a minimal article.
    let article = folder.join("post.md");
    std::fs::write(&article, "---\ntitle: Hello\n---\n\nBody text.").unwrap();

    let got =
        article_email_defaults_from_source(&folder.to_string_lossy(), &article.to_string_lossy())
            .expect("should resolve");
    assert_eq!(
        got.site_email_local_part, "chao-xi",
        "site_id 'Chao Xi' should slug to 'chao-xi'"
    );
}

#[test]
fn email_defaults_site_email_local_part_falls_back_when_no_state_toml() {
    // When no .moss/state.toml exists, site_email_local_part falls back to
    // "newsletter" without making the entire defaults call fail.
    let tmp_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .join("target/test-tmp");
    std::fs::create_dir_all(&tmp_root).unwrap();
    let dir = tempfile::Builder::new().tempdir_in(&tmp_root).unwrap();
    let folder = dir.path();

    // No .moss/ at all — site_id_for_folder will error.
    let article = folder.join("post.md");
    std::fs::write(&article, "---\ntitle: Hello\n---\n\nBody.").unwrap();

    let got =
        article_email_defaults_from_source(&folder.to_string_lossy(), &article.to_string_lossy())
            .expect("defaults call must succeed even without deployment");
    assert_eq!(
        got.site_email_local_part, "newsletter",
        "no state.toml → should fall back to 'newsletter'"
    );
}

#[test]
fn test_renders_heading_with_inline_style() {
    let (html, _plain) = render_email_html(
        "# Hello World",
        "https://example.mosspub.com",
        "Test Site",
        "",
        "https://example.mosspub.com/unsubscribe",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    // Must have inline font-size style, NOT a bare <h1>
    assert!(
        html.contains("font-size"),
        "Expected inline font-size style in heading output"
    );
    assert!(
        !html.contains("<h1>") && !html.contains("<h1 "),
        "Expected no bare <h1> tag — should use styled <div>"
    );
    assert!(html.contains("Hello World"), "Expected heading text");
}

#[test]
fn test_renders_paragraph() {
    let (html, _plain) = render_email_html(
        "This is a paragraph of text.",
        "https://example.mosspub.com",
        "Test Site",
        "",
        "https://example.mosspub.com/unsubscribe",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    assert!(
        html.contains("line-height"),
        "Expected line-height style in paragraph"
    );
    assert!(
        html.contains("This is a paragraph of text."),
        "Expected paragraph text"
    );
}

#[test]
fn a_highlight_is_marked_in_the_email() {
    let (html, plain) = render_email_html(
        "Read the ==key line== first.",
        "https://example.mosspub.com",
        "Test Site",
        "",
        "https://example.mosspub.com/unsubscribe",
        None,
        "",
        true,
        false,
        "",
        None,
    );
    assert!(html.contains("<mark>key line</mark>"), "{html}");
    assert!(plain.contains("==key line=="), "plain text keeps the markers, as for ~~: {plain}");
}

#[test]
fn test_plain_text_fallback() {
    let markdown = "# My Article\n\nCheck out [this link](https://example.com) for more.\n";
    let (_html, plain) = render_email_html(
        markdown,
        "https://example.mosspub.com",
        "My Site",
        "",
        "https://example.mosspub.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    assert!(plain.contains("My Article"), "Expected title in plain text");
    assert!(
        plain.contains("this link"),
        "Expected link text in plain text"
    );
    assert!(
        plain.contains("(https://example.com)"),
        "Expected URL in parens after link text"
    );
    assert!(
        plain.contains("Unsubscribe"),
        "Expected Unsubscribe in plain text"
    );
}

#[test]
fn test_includes_preview_text() {
    let (html, _plain) = render_email_html(
        "Some content",
        "https://example.mosspub.com",
        "Test Site",
        "This is the preview text",
        "https://example.mosspub.com/unsubscribe",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    assert!(
        html.contains("display:none"),
        "Expected hidden preview text span"
    );
    assert!(
        html.contains("This is the preview text"),
        "Expected preview text content"
    );
}

#[test]
fn test_includes_unsubscribe_footer() {
    let (html, _plain) = render_email_html(
        "Content",
        "https://example.mosspub.com",
        "Test Site",
        "",
        "https://example.mosspub.com/unsubscribe?token=abc",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    assert!(
        html.contains("https://example.mosspub.com/unsubscribe?token=abc"),
        "Expected unsubscribe URL in footer"
    );
    assert!(
        html.contains("Unsubscribe"),
        "Expected Unsubscribe text in footer"
    );
}

#[test]
fn test_skips_shortcode_blocks() {
    let markdown = "Before\n\n:::note\nThis is a note shortcode\n:::\n\nAfter\n";
    let (html, _plain) = render_email_html(
        markdown,
        "https://example.mosspub.com",
        "Test Site",
        "",
        "https://example.mosspub.com/unsubscribe",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    assert!(html.contains("Before"), "Expected 'Before' text");
    assert!(html.contains("After"), "Expected 'After' text");
    assert!(
        !html.contains("This is a note shortcode"),
        "Expected shortcode block to be stripped"
    );
}

// ── :::recent expansion in email bodies ─────────────────────

#[test]
fn recent_block_expands_to_post_list_in_email_html() {
    use crate::build::types::ParsedDocument;
    let mut d1 = ParsedDocument::default();
    d1.url_path = "posts/a.html".into();
    d1.title = "Post A".into();
    d1.date = Some("2026-05-20".into());
    d1.description = Some("First post".into());
    let mut d2 = ParsedDocument::default();
    d2.url_path = "posts/b.html".into();
    d2.title = "Post B".into();
    d2.date = Some("2026-05-15".into());
    d2.description = Some("Second post".into());
    let posts = vec![d1, d2];

    let markdown = "Welcome.\n\n:::recent count=\"5\"\n_no posts yet_\n:::\n\nThanks for reading.";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        Some(&posts),
        "",
        true,
            false,
        "",
        None,
    );
    // HTML email body includes both post titles.
    assert!(html.contains("Post A"), "html missing Post A: {html}");
    assert!(html.contains("Post B"), "html missing Post B: {html}");
    // Plain-text email body includes both titles (rendered through the
    // markdown-list walker).
    assert!(plain.contains("Post A"), "plain missing Post A: {plain}");
    assert!(plain.contains("Post B"), "plain missing Post B: {plain}");
    // The fallback text should NOT appear when posts matched.
    assert!(
        !html.contains("no posts yet"),
        "html should not include fallback when posts matched: {html}"
    );
}

#[test]
fn recent_block_with_no_posts_falls_back_to_inline_text() {
    let markdown = ":::recent\n_no posts yet_\n:::\n";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "",
        Some(&[]),
        "",
        true,
            false,
        "",
        None,
    );
    // Fallback markdown is rendered: HTML emits italic (em); plain
    // emits the literal text.
    assert!(
        html.contains("no posts yet"),
        "html should render fallback when posts is empty: {html}"
    );
    assert!(
        plain.contains("no posts yet"),
        "plain should render fallback when posts is empty: {plain}"
    );
}

#[test]
fn recent_block_is_stripped_when_posts_is_none() {
    // Callers that pass posts=None (welcome/confirmation email path)
    // should still see the fallback (or nothing) — :::recent never
    // leaks markup into the body.
    let markdown = "Hello.\n\n:::recent\nfallback text\n:::\n\nBye.";
    let (html, _) = render_email_html(
        markdown,
        "https://example.com",
        "Test",
        "",
        "",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    assert!(html.contains("Hello"));
    assert!(html.contains("Bye"));
    assert!(
        html.contains("fallback text"),
        "html should include fallback body: {html}"
    );
    // Marker for the shortcode itself must not leak.
    assert!(!html.contains(":::recent"));
}

#[test]
fn other_shortcodes_still_stripped_from_email() {
    // :::subscribe is not text-bearing in an email context — should be stripped.
    let markdown = "Welcome.\n\n:::subscribe\n:::\n\nBody.";
    let (html, _) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    assert!(
        !html.contains(":::subscribe"),
        "html should not contain :::subscribe markup: {html}"
    );
    assert!(html.contains("Welcome"));
    assert!(html.contains("Body"));
}

#[test]
fn recent_block_respects_page_scope() {
    use crate::build::types::ParsedDocument;
    let mut en1 = ParsedDocument::default();
    en1.url_path = "en/posts/a.html".into();
    en1.title = "EN Post A".into();
    en1.date = Some("2026-05-20".into());
    let mut zh1 = ParsedDocument::default();
    zh1.url_path = "zh/posts/b.html".into();
    zh1.title = "ZH Post B".into();
    zh1.date = Some("2026-05-15".into());
    let posts = vec![en1, zh1];

    let markdown = ":::recent\nfallback\n:::\n";
    let (html, _) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "",
        Some(&posts),
        "en",
        true,
            false,
        "",
        None,
    );
    assert!(html.contains("EN Post A"));
    assert!(
        !html.contains("ZH Post B"),
        "scope='en' should not surface zh/* posts: {html}"
    );
}

// ── parse_article_for_email ──────────────────────────────

#[test]
fn test_extract_default_subject_from_frontmatter() {
    let content = "---\ntitle: My Great Post\ndate: 2026-04-13\n---\n\nBody text here.";
    let parsed = parse_article_for_email(content);
    assert_eq!(parsed.title, "My Great Post");
    assert!(parsed.body.contains("Body text here."));
    assert!(!parsed.body.contains("title:"));
    assert_eq!(parsed.description, None);
}

#[test]
fn test_parse_article_no_frontmatter() {
    let content = "Just plain markdown.\n\nNo frontmatter here.";
    let parsed = parse_article_for_email(content);
    assert_eq!(parsed.title, "");
    assert!(parsed.body.contains("Just plain markdown."));
}

#[test]
fn test_parse_article_missing_title_field() {
    let content = "---\ndate: 2026-01-01\n---\n\nContent without title.";
    let parsed = parse_article_for_email(content);
    assert_eq!(parsed.title, "");
    assert!(parsed.body.contains("Content without title."));
}

#[test]
fn test_parse_article_with_description_field() {
    let content = "---\ntitle: My Post\ndescription: Author summary here.\n---\n\nBody text.";
    let parsed = parse_article_for_email(content);
    assert_eq!(parsed.title, "My Post");
    assert_eq!(parsed.description.as_deref(), Some("Author summary here."));
    assert!(parsed.body.contains("Body text."));
}

// ── tagged opening delimiter rejected by both helpers ─────────────

#[test]
fn parse_article_rejects_tagged_opening_delimiter() {
    // `---yaml\ntitle: Foo\n---\nBody` has a tagged opening line. The
    // canonical guard in `frontmatter_span` requires the opening line to
    // be exactly `---`; a tagged variant must be treated as no-frontmatter.
    // Both `parse_article_for_email` and `strip_frontmatter` must agree.
    let input = "---yaml\ntitle: Foo\n---\nBody";

    // parse_article_for_email: no frontmatter parsed → defaults.
    let parsed = parse_article_for_email(input);
    assert_eq!(
        parsed.title, "",
        "tagged opening must not be parsed as frontmatter; expected empty title"
    );
    assert_eq!(
        parsed.description, None,
        "tagged opening must yield no description"
    );
    assert_eq!(
        parsed.body, input,
        "body must equal the whole input when opening is tagged"
    );

    // strip_frontmatter must agree: returns None (no well-formed block).
    assert_eq!(
        strip_frontmatter(input),
        None,
        "strip_frontmatter must return None for a tagged opening delimiter"
    );
}

// Subscriber store tests live in `email::storage::tests`.

// ── preview defaults: frontmatter description + extract_description fallback ──

#[test]
fn preview_prefers_frontmatter_description() {
    // When a `description:` key is present in frontmatter, the email preview
    // must use it verbatim — the author's hand-written summary wins over any
    // auto-extracted text.
    let tmp_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .join("target/test-tmp");
    std::fs::create_dir_all(&tmp_root).unwrap();
    let dir = tempfile::Builder::new().tempdir_in(&tmp_root).unwrap();
    let folder = dir.path();
    let file = folder.join("post.md");
    std::fs::write(
            &file,
            "---\ntitle: My Post\ndescription: Hand-written summary.\n---\n\nBody text that should not appear in the preview.",
        )
        .unwrap();

    let got =
        article_email_defaults_from_source(&folder.to_string_lossy(), &file.to_string_lossy())
            .expect("should resolve");
    assert_eq!(
        got.preview, "Hand-written summary.",
        "preview must equal the frontmatter description when present"
    );
}

#[test]
fn email_body_strips_frontmatter() {
    // Build markdown with a YAML frontmatter block that includes fields
    // (uid, title) which must NOT appear in the rendered email body.
    let markdown = "---\ntitle: T\nuid: abc\n---\n\nReal body.";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    // The rendered HTML must not include frontmatter field values.
    assert!(
        !html.contains("uid:"),
        "html must not contain 'uid:' from frontmatter; got:\n{html}"
    );
    assert!(
        !html.contains("title: T"),
        "html must not contain 'title: T' from frontmatter; got:\n{html}"
    );
    // The real article body must be present.
    assert!(
        html.contains("Real body"),
        "html must contain 'Real body'; got:\n{html}"
    );
    // Plain-text variant likewise must not leak frontmatter.
    assert!(
        !plain.contains("uid:"),
        "plain must not contain 'uid:' from frontmatter; got:\n{plain}"
    );
}

// ── `[site].math` parity between email and the website build ──

/// A math-OFF site must get its `$` delivered verbatim.
///
/// `math` was hardcoded `true` here, on the theory that the fallback
/// arms only ever emit the author's own escaped source and so cost an
/// opted-out site nothing. Pulldown consumes the delimiters, so the cost
/// was real: two characters deleted and ordinary prose restyled as an
/// equation, in the one surface that cannot be rebuilt after sending.
#[test]
fn math_off_site_gets_dollar_prose_delivered_verbatim() {
    let (html, plain) = render_email_html(
        "Prices range $5-$x today.\n",
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        false,
            false,
        "",
        None,
    );
    assert!(
        html.contains("Prices range $5-$x today."),
        "math=false must leave `$` alone in email, as it does on the web: {html}"
    );
    assert!(
        !html.contains("moss-math"),
        "no equation should be emitted: {html}"
    );
    assert!(
        plain.contains("Prices range $5-$x today."),
        "plain-text part, same expectation: {plain}"
    );
}

/// The other end of the same wire: a math-ON site still renders the
/// equation, so the fix above is not a silent disable.
#[test]
fn math_on_site_still_renders_equations_in_email() {
    let (html, plain) = render_email_html(
        "Energy $E = mc^2$ here.\n",
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    // Typeset-eligible math ships as the hosted-PNG <img> whose alt is
    // the SOURCE — delimiters included — the same equation the web
    // typesets. The plain-text part keeps the source.
    assert!(
        html.contains(r#"alt="$E = mc^2$""#) && html.contains("/_moss/math/"),
        "math=true renders the hosted-PNG img with the delimited source as alt: {html}"
    );
    assert!(plain.contains("`$E = mc^2$`"), "plain-text part: {plain}");
}

/// Math inside an image's alt text must land in the `alt` attribute, not
/// in the body — the walker keeps alt in an `in_image` accumulator and
/// every leaf arm has to respect it.
///
/// The regression this pins: the math arms wrote straight to `out`,
/// ignoring `in_image`, so a math=ON site turned
/// `![Diagram of $E=mc^2$ shown](/img.png)` into a stray `<code>` span
/// emitted BEFORE the image plus an alt attribute with a hole in it.
/// math=OFF was unaffected, so the branch's own math tests all passed.
///
/// Alt is a plain-text context, so it gets the LaTeX *source* with its
/// delimiters restored, exactly like every other plain-text collector.
#[test]
fn math_in_image_alt_stays_in_the_alt_attribute() {
    for math in [false, true] {
        let (html, _plain) = render_email_html(
            "![Diagram of $E=mc^2$ shown](/img.png)\n",
            "https://example.com",
            "My Site",
            "",
            "https://example.com/unsub",
            None,
            "",
            math,
                    false,
            "",
            None,
        );
        assert!(
            html.contains(r#"alt="Diagram of $E=mc^2$ shown""#),
            "math={math}: the equation must survive inside alt: {html}"
        );
        assert!(
            !html.contains("<code"),
            "math={math}: no code span may leak into the body from alt: {html}"
        );
    }
}

/// A mail cannot switch themes: a picture that names a dark twin is sent as
/// the light picture alone, with the twin's name nowhere in the mail.
#[test]
fn a_dark_twin_is_not_sent_in_the_mail() {
    for source in ["![[window.png|dark:window-dark.png]]\n", "![[window.png|dark:window-dark.png|The window]]\n"] {
        let (html, plain) = render_email_html(source, "https://example.com", "My Site", "", "https://example.com/unsub", None, "", false, false, "", None);
        assert_eq!(html.matches("<img").count(), 1, "{html}");
        assert!(!html.contains("dark") && !plain.contains("dark"), "{html}\n{plain}");
    }
}

/// Same walker-state defect, same arm shape, pre-existing: inline code
/// inside alt text leaked a styled `<code>` into the body and vanished
/// from the attribute. Alt is plain text — backticks carry no markup
/// there, so the code span's TEXT is what belongs in the attribute.
#[test]
fn inline_code_in_image_alt_stays_in_the_alt_attribute() {
    let (html, _plain) = render_email_html(
        "![The `--force` flag](/img.png)\n",
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        false,
            false,
        "",
        None,
    );
    assert!(
        html.contains(r#"alt="The --force flag""#),
        "inline code must survive inside alt as its text: {html}"
    );
    assert!(
        !html.contains("<code"),
        "no code span may leak into the body: {html}"
    );
}

// ── CriticMarkup stripping in email render (parity with website build) ──

#[test]
fn render_email_html_strips_criticmarkup_comments_and_deletions() {
    // A body with a span comment {==…==}{>>…<<} and a bare point comment
    // {>>…<<}: the rendered HTML must contain the highlighted text ("brown fox")
    // and surrounding prose, but must NOT contain the comment text, the
    // deletion text, or any raw CriticMarkup delimiters.
    let markdown = "The quick {==brown fox==}{>>too vague<<} jumps.\n\n{>>secret<<}\n";
    let (html, _plain) = render_email_html(
        markdown,
        "https://example.com",
        "Test Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    // Highlighted content is kept.
    assert!(
        html.contains("brown fox"),
        "html must contain the highlighted span text: {html}"
    );
    // Surrounding prose is kept.
    assert!(
        html.contains("quick"),
        "html must contain surrounding prose 'quick': {html}"
    );
    assert!(
        html.contains("jumps"),
        "html must contain surrounding prose 'jumps': {html}"
    );
    // Comment text is removed.
    assert!(
        !html.contains("too vague"),
        "html must not contain comment text 'too vague': {html}"
    );
    assert!(
        !html.contains("secret"),
        "html must not contain point comment 'secret': {html}"
    );
    // No raw CriticMarkup delimiters leak.
    assert!(
        !html.contains("{>>"),
        "html must not contain '{{>>': {html}"
    );
    assert!(
        !html.contains("<<}"),
        "html must not contain '<<}}': {html}"
    );
    assert!(
        !html.contains("{=="),
        "html must not contain '{{==': {html}"
    );
    assert!(
        !html.contains("==}"),
        "html must not contain '==}}': {html}"
    );
}

#[test]
fn render_email_html_strips_criticmarkup_from_preheader_preview_text() {
    // CriticMarkup in the preview_text (preheader span) must be stripped
    // before the text is HTML-escaped and embedded — otherwise authoring
    // annotations (e.g. {>>private note<<}) leak into the inbox preview
    // visible to all recipients.
    let preview_with_comments =
        "This is {>>private note<<} good and {==phrase==}{>>fix this<<} text.";
    let (html, _plain) = render_email_html(
        "Body content.",
        "https://example.com",
        "Test Site",
        preview_with_comments,
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );
    // Private comment content must NOT appear in the preheader.
    assert!(
        !html.contains("private note"),
        "preheader must not contain comment 'private note': {html}"
    );
    assert!(
        !html.contains("fix this"),
        "preheader must not contain comment 'fix this': {html}"
    );
    // No raw CriticMarkup delimiters must leak.
    assert!(
        !html.contains("{>>"),
        "preheader must not contain '{{>>': {html}"
    );
    assert!(
        !html.contains("<<}"),
        "preheader must not contain '<<}}': {html}"
    );
    assert!(
        !html.contains("{=="),
        "preheader must not contain '{{==': {html}"
    );
    assert!(
        !html.contains("==}"),
        "preheader must not contain '==}}': {html}"
    );
    // The kept (highlighted) text must appear in the preheader.
    assert!(
        html.contains("phrase"),
        "preheader must contain kept text 'phrase': {html}"
    );
}

#[test]
fn preview_falls_back_to_extract_description_when_no_description() {
    // When no `description:` key is present, the email preview must equal
    // `extract_description` applied to the body — same algorithm as site cards.
    let tmp_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent().and_then(std::path::Path::parent)
        .unwrap()
        .join("target/test-tmp");
    std::fs::create_dir_all(&tmp_root).unwrap();
    let dir = tempfile::Builder::new().tempdir_in(&tmp_root).unwrap();
    let folder = dir.path();
    let file = folder.join("post.md");
    // Use a body with a heading followed by a paragraph.
    // `extract_description` skips heading lines entirely and returns the real first paragraph
    // (not the heading text). This distinguishes it from the old `default_preview_text`.
    let body = "## Section Heading\n\nThe real first paragraph of the article.";
    std::fs::write(&file, format!("---\ntitle: My Post\n---\n\n{body}")).unwrap();

    let got =
        article_email_defaults_from_source(&folder.to_string_lossy(), &file.to_string_lossy())
            .expect("should resolve");
    let expected = crate::build::page::meta::extract_description(body, true);
    assert_eq!(
        got.preview, expected,
        "preview must equal extract_description(body, true) when no frontmatter description"
    );
}

/// Task-list checkbox state must SURVIVE both email walkers.
///
/// The typed-AST parser enables `ENABLE_TASKLISTS`, and
/// `email_parser_options` derives from it — so both walkers now receive `Event::TaskListMarker` instead of literal `[x]` text.
/// Without arms for it, the catch-all `_ => {}` deletes the state from
/// delivered mail: "- [x] book flights" arrives as "- book flights", and an
/// email cannot be rebuilt after sending. Same class as the math arms above.
///
/// HTML carries the state as literal `[x]&nbsp;` / `[ ]&nbsp;` markers, NOT
/// `<input type="checkbox">` — most email clients strip form controls, which
/// would recreate the exact silent deletion this test pins.
#[test]
fn task_list_state_survives_both_email_walkers() {
    let markdown = "- [x] book flights\n- [ ] call the venue\n";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
            false,
        "",
        None,
    );

    assert!(
        html.contains("[x]&nbsp;book flights"),
        "html walker must keep the checked state: {html}"
    );
    assert!(
        html.contains("[ ]&nbsp;call the venue"),
        "html walker must keep the unchecked state: {html}"
    );
    assert!(
        !html.contains("<input"),
        "email must never carry form controls (clients strip them): {html}"
    );
    assert!(
        plain.contains("- [x] book flights"),
        "plain walker must keep the checked state: {plain}"
    );
    assert!(
        plain.contains("- [ ] call the venue"),
        "plain walker must keep the unchecked state: {plain}"
    );
}

/// `[site].hard_line_breaks` must reach the HTML email walker.
///
/// On the web it is a post-parse AST transform (`ast::line_breaks`), not a
/// pulldown `Options` bit, so `email_parser_options` structurally cannot
/// carry it — it is threaded as an explicit parameter. Default-on sites
/// render a mid-paragraph newline as a visible break on the published page;
/// the delivered HTML must not be the one surface that runs the lines
/// together (a bare `\n` is collapsible whitespace inside the paragraph
/// div). The plain-text part needs no flag: its `\n` is already visible.
#[test]
fn soft_break_becomes_br_in_html_email_when_hard_line_breaks_on() {
    let markdown = "two roads diverged\nin a yellow wood\n";

    let (html_on, plain_on) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
        true,
        "",
        None,
    );
    assert!(
        html_on.contains("two roads diverged<br>\nin a yellow wood"),
        "hard_line_breaks=true must render the soft break as <br>: {html_on}"
    );
    assert!(
        plain_on.contains("two roads diverged\nin a yellow wood"),
        "plain text keeps the visible newline: {plain_on}"
    );

    let (html_off, _plain_off) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
        false,
        "",
        None,
    );
    assert!(
        !html_off.contains("<br>"),
        "hard_line_breaks=false must stay CommonMark (no <br>): {html_off}"
    );
    assert!(
        html_off.contains("two roads diverged\nin a yellow wood"),
        "the soft break stays collapsible whitespace when off: {html_off}"
    );
}

/// A soft break inside an image's alt text must not leak a `<br>` into the
/// email body, and must not run the alt's two lines together.
///
/// Between `Start(Image)` and `End(Image)` the walker accumulates ALT TEXT,
/// which is attribute text and cannot hold markup. This is the same rule
/// `push_email_code_span` already documents for `Event::Code`; the break
/// arms grew a `<br>` when `[site].hard_line_breaks` landed and did not
/// honor `in_image`, so a soft-wrapped alt emitted a stray visible break
/// ahead of the `<img>`.
///
/// Mutation check: drop the `in_image` guard from the `SoftBreak` arm and
/// the first assertion goes red with a `<br>` before the `<img>`.
#[test]
fn soft_break_inside_image_alt_does_not_leak_a_br() {
    let markdown = "![first line\nsecond line](photo.jpg)\n";
    let (html, _plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        false,
        true, // hard_line_breaks ON — the setting that introduced the leak
        "",
        None,
    );

    let img_at = html.find("<img").expect("an <img> should be emitted");
    let before_img = &html[..img_at];
    assert!(
        !before_img.contains("<br>"),
        "a break inside alt leaked into the body ahead of the image: {html}"
    );
    assert!(
        html.contains("first line second line"),
        "alt lines ran together — the break should flatten to a space: {html}"
    );
}

/// The web and the email must flatten a break inside alt the SAME way.
///
/// Two independent walkers produce alt text — `newsletter.rs`'s event walker
/// for mail, `moss_core::ast::parser`'s `Tag::Image` collector for the site —
/// and they drifted: the email arms learned the browser/Obsidian rule (a
/// break inside alt is a space) while the web collector's `_ => {}` still
/// swallowed the break, so one Obsidian note published `first line second
/// line` by mail and `first linesecond line` on the page. Nothing in either
/// crate makes them agree by construction, so this asserts it across the
/// seam. On the web the alt doubles as the visible `<figcaption>`, which is
/// why the corruption is legible rather than merely an attribute detail.
///
/// Mutation check: drop the `SoftBreak | HardBreak` arm from
/// `moss-core`'s image-alt collector and the web half goes red with `ab`.
#[test]
fn image_alt_line_break_flattens_to_a_space_on_both_surfaces() {
    let markdown = "![first line\nsecond line](photo.jpg)\n";

    let (email, _plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        false,
        true,
        "",
        None,
    );

    let mut doc = moss_core::ast::parse(markdown);
    moss_core::ast::classify_remaining_urls(&mut doc);
    let web = moss_core::ast::render_document(&doc, &moss_core::ast::DefaultHooks::new());

    for (surface, html) in [("email", &email), ("web", &web)] {
        assert!(
            html.contains("first line second line"),
            "{surface} ran the alt's two lines together: {html}"
        );
        assert!(
            !html.contains("first linesecond line"),
            "{surface} dropped the break with no separator: {html}"
        );
    }
}

// ---------------------------------------------------------------
// Footnotes across the web/email seam
// ---------------------------------------------------------------

/// The regression: with `ENABLE_FOOTNOTES` removed, `[^label]: <url>` is a
/// valid CommonMark **link reference definition**, so pulldown consumed the
/// whole line and emitted nothing at all. Not "rendered plainly" — gone.
///
/// The discriminator has to be the URL text, not the marker: a walker that
/// merely stopped eating the line would leave `[^src]:` behind as prose, which
/// is also wrong but for a different reason. Asserting the destination survives
/// is what separates "the note shipped" from "the syntax leaked".
#[test]
fn a_url_bodied_footnote_is_not_eaten_as_a_link_reference_definition() {
    let markdown = "The claim stands on its own.\n\n[^src]: https://example.com/source\n";

    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);
    assert!(
        html.contains("https://example.com/source"),
        "the note's URL never reached the email — the shape that vanishes \
         entirely: {html}"
    );

    let text = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
    assert!(
        text.contains("https://example.com/source"),
        "plain-text variant dropped it: {text}"
    );
}

/// The referenced form of the same bug. It did not vanish — it turned into a
/// link labelled `^src`, because the marker became a shortcut reference to the
/// definition pulldown had read as a link label.
#[test]
fn a_referenced_url_footnote_is_a_superscript_not_a_caret_labelled_link() {
    let markdown = "The claim stands[^src].\n\n[^src]: https://example.com/source\n";
    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);

    assert!(
        !html.contains(">^src<"),
        "the marker still renders as a link labelled with the raw label: {html}"
    );
    assert!(
        html.contains("<sup"),
        "no superscript marker in the body: {html}"
    );
    assert!(
        html.contains("https://example.com/source"),
        "the note body is missing: {html}"
    );
}

/// Definitions are hoisted, like the page. The ordinary Obsidian habit is to
/// write `[^a]: …` directly under the paragraph that cites it; rendered in
/// place that drops the note into the middle of the article.
#[test]
fn a_mid_document_footnote_is_hoisted_to_the_end() {
    let markdown = "Intro[^a].\n\n[^a]: the note body\n\nA later paragraph.\n";
    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);

    let note = html.find("the note body").expect("note missing");
    let later = html.find("A later paragraph").expect("body missing");
    assert!(
        note > later,
        "the note rendered in place instead of after the article: {html}"
    );
}

/// Numbering follows FIRST REFERENCE, not the order definitions appear —
/// That order is a contract, and a reader comparing the email against
/// the published page has to see the same number against the same note. The
/// definitions here are deliberately written in the reverse of the citation
/// order, which is the only arrangement where a stream-order counter and the
/// shared index disagree.
#[test]
fn footnote_numbering_follows_first_reference_like_the_page() {
    let markdown = "First[^one] then second[^two].\n\n[^two]: note TWO\n\n[^one]: note ONE\n";

    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);
    let one = html.find("note ONE").expect("note ONE missing");
    let two = html.find("note TWO").expect("note TWO missing");
    assert!(
        one < two,
        "endnotes are in definition order, not citation order: {html}"
    );

    let text = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
    assert!(
        text.contains("[1] note ONE"),
        "plain text numbered the first-cited note wrong: {text}"
    );
    assert!(
        text.contains("[2] note TWO"),
        "plain text numbered the second-cited note wrong: {text}"
    );
}

/// A note the body never cites still ships. GFM drops these; moss numbers them
/// after the referenced ones so the author's text is never silently deleted,
/// and the email must not reintroduce the drop.
#[test]
fn an_uncited_footnote_definition_still_reaches_the_email() {
    let markdown = "Cited[^a].\n\n[^a]: cited note\n\n[^b]: orphan note\n";
    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);

    assert!(html.contains("cited note"), "cited note missing: {html}");
    assert!(html.contains("orphan note"), "uncited note dropped: {html}");
}

/// Footnote definitions NEST. An inner `[^b]:` inside a blockquote that is
/// itself indented continuation of `[^a]:` emits `Start(FootnoteDefinition(b))`
/// while `a` is still open — measured against the repo's pinned pulldown fork.
///
/// With a single `Option` holding the note offset, the inner `End` consumed the
/// outer's slot, so the outer note was never cut out of the body (it stayed
/// mid-article with no `<p>` wrapper) and never reached the endnote section,
/// while the body still carried its `<sup>1</sup>`. The page renders both notes
/// correctly, so this was an email-only loss.
#[test]
fn a_nested_footnote_definition_does_not_swallow_the_outer_note() {
    let markdown = "T[^a][^b].\n\n[^a]: OUTERBODY\n\n    > quoted line\n    >\n    > [^b]: INNERBODY\n";

    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);
    let hr = html.find("<hr").expect("no endnote section: {html}");
    assert!(
        html[hr..].contains("OUTERBODY"),
        "the outer note never reached the endnote section: {html}"
    );
    assert!(
        html[hr..].contains("INNERBODY"),
        "the inner note never reached the endnote section: {html}"
    );
    assert!(
        !html[..hr].contains("OUTERBODY"),
        "the outer note was left behind in the article body: {html}"
    );

    let text = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
    assert!(
        text.contains("[1] OUTERBODY"),
        "plain text lost the outer note: {text}"
    );
    assert!(
        text.contains("[2] INNERBODY"),
        "plain text lost the inner note: {text}"
    );
}

/// Hoisting a note out of a container must not leave the container behind as an
/// empty landmark — the same rule the published page follows. The opening tag
/// is already in the buffer when the note's offset is recorded, so cutting the
/// note out leaves `<blockquote></blockquote>` / `<ul><li></li></ul>` unless the
/// container is erased with it.
#[test]
fn hoisting_a_note_out_of_a_container_leaves_no_empty_container() {
    for (name, markdown) in [
        ("blockquote", "Body[^a].\n\n> [^a]: quoted note\n"),
        ("list item", "Body[^a].\n\n- [^a]: listed note\n"),
    ] {
        let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);
        let hr = html.find("<hr").expect("no endnote section");
        let body = &html[..hr];
        assert!(
            !body.contains("<blockquote") && !body.contains("<ul") && !body.contains("<li"),
            "{name}: the emptied container is still published: {html}"
        );
        assert!(
            html[hr..].contains("note"),
            "{name}: the note itself was lost: {html}"
        );
    }
}

/// ...but a container the AUTHOR left empty still renders. This is about the
/// note moving out, not about tidying markup — the same distinction the web
/// side draws.
#[test]
fn an_author_emptied_list_item_still_renders() {
    let html = markdown_to_email_body("- one\n-\n- two\n", "https://site.test", false, false, "", None);
    assert_eq!(
        html.matches("<li>").count(),
        3,
        "an item the author left empty was erased as if a hoist emptied it: {html}"
    );
}

/// Numbering must agree with the published page, and the page parses with the
/// site's `[site].math`. Indexing with `ast::parse` (whose `ParseConfig`
/// default is math OFF) while the walker parses with math ON lets a `$…$` span
/// swallow a marker in one parse and not the other, which changes
/// first-reference order — so the delivered mail numbers a note differently
/// from the page it links to.
#[test]
fn footnote_numbering_honors_the_sites_math_setting() {
    // With math ON, `$x[^a]$` is one math span: its `[^a]` is not a reference,
    // so `[^b]` is the document's FIRST reference and must be note 1.
    let markdown = "Prices $x[^a]$ vary[^b].\n\n[^a]: note A\n\n[^b]: note B\n";
    let html = markdown_to_email_body(markdown, "https://site.test", true, false, "", None);

    let doc = moss_core::ast::parse_with_config(
        markdown,
        &moss_core::ast::ParseConfig {
            math: true,
            ..Default::default()
        },
    );
    let page = moss_core::ast::footnotes::FootnoteIndex::build(&doc.blocks);
    let b = page.number("b").expect("the page never numbered [^b]");

    assert!(
        html.contains(&format!(
            r#"<sup style="font-size: 12px; line-height: 0;">{b}</sup>"#
        )),
        "email numbered [^b] differently from the page (page says {b}): {html}"
    );
}

/// Only the FIRST definition of a label is hoisted. `render.rs` guards its arm
/// with `footnotes::is_hoisted` (true only for the doc-order-first
/// definition), so the page emits ONE endnote per label and renders the
/// repeat where the author wrote it —
/// The rule is "the first definition wins the endnote; the repeat renders in place
/// in the body — wrong but visible, which beats GFM's silent drop."
///
/// Hoisting every definition gave the endnote section two entries both numbered
/// 1 and deleted the repeat's text from the article body — the repeat became
/// neither visible nor correctly numbered.
#[test]
fn a_repeated_label_hoists_once_and_leaves_the_repeat_in_the_body() {
    let markdown =
        "One[^1].\n\n[^1]: first def\n\nTwo[^1].\n\n[^1]: second def\n";

    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);
    let hr = html.find("<hr").expect("no endnote section");
    let (body, section) = html.split_at(hr);

    assert!(
        body.contains("second def"),
        "the repeat must render in the body, as the page renders it: {html}"
    );
    assert!(
        !section.contains("second def"),
        "the repeat was hoisted into the endnotes as a second entry: {html}"
    );
    assert_eq!(
        section.matches("&nbsp;").count(),
        1,
        "the endnote section must carry exactly one note for the label: {html}"
    );

    let text = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
    assert_eq!(
        text.matches("[1] ").count(),
        1,
        "plain text listed the label twice under the same number: {text}"
    );
}

/// The plain-text walker must clean up a hoisted note's container too. Its
/// blockquote and list markers must not be written outside the container
/// discipline, or mail arrives with a bare `> ` or `- ` line where the note had
/// been — the HTML surface for the same input was already clean, which is why
/// asserting only on `html` missed it.
#[test]
fn the_plain_text_walker_leaves_no_container_marker_after_a_hoist() {
    for (name, markdown) in [
        ("blockquote", "Body[^a].\n\n> [^a]: quoted note\n"),
        ("nested list", "Body[^a].\n\n-   - [^a]: nested note\n"),
    ] {
        let text = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
        let article = text.split("--\n").next().unwrap_or(&text);
        for stray in ["> ", "- "] {
            assert!(
                !article.lines().any(|l| l.trim_end() == stray.trim_end() && !l.is_empty()),
                "{name}: a bare {stray:?} marker survived the hoist: {text:?}"
            );
        }
        assert!(text.contains("note"), "{name}: the note itself was lost: {text:?}");
    }
}

/// A container that opens inside a hoisted note must not begin with the
/// note's paragraph separator. "The note already has content" (`out.len() >
/// start`) is not "a break belongs here": a blockquote that just opened has
/// written its tag, so the guard fired on the quote's FIRST paragraph and
/// the delivered endnote opened its quote box with a blank line the page
/// does not render.
#[test]
fn a_container_inside_a_note_opens_without_a_leading_paragraph_break() {
    let html = markdown_to_email_body(
        "One[^1].\n\n[^1]: NOTETEXT\n\n    > QUOTEDTEXT\n",
        "https://site.test",
        false,
        false,
        "",
        None,
    );
    assert!(
        html.contains("QUOTEDTEXT"),
        "the quoted text was lost: {html}"
    );
    assert!(
        !html.contains("<br><br>QUOTEDTEXT"),
        "a container's first paragraph carried the note's break separator: {html}"
    );

    // The separator between real paragraph SIBLINGS in a note still fires.
    let two_paras = markdown_to_email_body(
        "One[^1].\n\n[^1]: para one\n\n    para two\n",
        "https://site.test",
        false,
        false,
        "",
        None,
    );
    assert!(
        two_paras.contains("<br><br>para two"),
        "a note's second paragraph lost its separator: {two_paras}"
    );
}

/// The endnote wrapper is a `<div>`, because a note's body may carry the
/// block elements the walker buffers (`<blockquote>`, `<ul>`). HTML forbids
/// block content inside `<p>`; the client's parser auto-closed the styled
/// paragraph at the first block element, so note text after a list rendered
/// outside the 14px/#666 endnote styling and the written `</p>` dangled.
#[test]
fn an_endnote_with_block_content_is_wrapped_in_a_div_not_a_p() {
    let html = markdown_to_email_body(
        "Body[^a].\n\n[^a]: NOTETEXT\n\n    - ITEMONE\n    - ITEMTWO\n\n    tail text\n",
        "https://site.test",
        false,
        false,
        "",
        None,
    );
    let hr = html.find("<hr").expect("no endnote section");
    let section = &html[hr..];
    assert!(
        section.contains("ITEMONE") && section.contains("tail text"),
        "the note's list or tail was lost: {html}"
    );
    assert!(
        section.contains(r#"<div style="margin: 0 0 8px;"#),
        "the endnote must be wrapped in a block-capable <div>: {html}"
    );
    assert!(
        !section.contains(r#"<p style="margin: 0 0 8px;"#),
        "an endnote wrapped in <p> auto-closes at its first block child: {html}"
    );
}

/// A tight parent item emits no paragraph break, so a nested list needs its
/// own separator or its first `- ` glues onto the parent's text. The
/// separator rides inside the nested list's container span — part of its
/// markup, erased with it — never in the parent's span, where it would block
/// the parent's own hoist-erasure.
#[test]
fn plain_text_separates_a_nested_list_from_its_parent_item() {
    let text = markdown_to_plain_text("- outer\n  - inner\n\nafter\n", "https://site.test", "", "", false, "", None);
    assert!(
        !text.contains("outer- inner"),
        "the nested list glued onto its parent item's line: {text:?}"
    );
    assert!(
        text.contains("- outer\n  - inner"),
        "the nested item must start on its own, indented line: {text:?}"
    );
}

/// A list that is a quote's first child continues the `> ` line the quote
/// just wrote. Treating "does not end with newline" as mid-line put a
/// newline right after the still-empty `> ` tag, orphaning the marker on a
/// bare line while every item left the quote.
#[test]
fn plain_text_keeps_a_quotes_first_list_on_the_prefix_line() {
    let text = markdown_to_plain_text("> - item a\n> - item b\n", "https://site.test", "", "", false, "", None);
    assert!(
        !text.lines().any(|l| !l.is_empty() && l.trim_end() == ">"),
        "an orphaned bare quote marker line survived: {text:?}"
    );
    assert!(
        text.contains("> - item a\n> - item b"),
        "the quote's list items lost their prefix: {text:?}"
    );
}

/// Every BLOCK inside a quote gets the prefix, not just the first: the
/// second paragraph of a multi-paragraph quote used to arrive as ordinary
/// unquoted body text while the page renders it inside the quote.
#[test]
fn plain_text_quotes_every_block_of_a_multi_block_quote() {
    let paras = markdown_to_plain_text("> para one\n>\n> para two\n", "https://site.test", "", "", false, "", None);
    assert!(
        paras.contains("> para one") && paras.contains("> para two"),
        "a continuation block lost its quote prefix: {paras:?}"
    );

    let heading = markdown_to_plain_text("> # Head\n> body line\n", "https://site.test", "", "", false, "", None);
    assert!(
        heading.contains("> Head") && heading.contains("> body line"),
        "a quoted heading or its body lost the prefix: {heading:?}"
    );
}

/// Rules and fenced code blocks are blocks too: every line they emit inside
/// a quote carries the prefix — the opening fence, each code line, the
/// closing fence, and the `---` — or the delivered plain text reads as two
/// separate quotes with unquoted material between them while the page and
/// the HTML email keep everything inside the blockquote.
#[test]
fn plain_text_quotes_rules_and_code_blocks_inside_a_quote() {
    let rule = markdown_to_plain_text(
        "> before\n>\n> ---\n>\n> after\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        rule.contains("> before") && rule.contains("> ---") && rule.contains("> after"),
        "a rule inside a quote lost its prefix: {rule:?}"
    );

    let code = markdown_to_plain_text(
        "> intro\n>\n> ```\n> let x = 1;\n> let y = 2;\n> ```\n>\n> outro\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    for needle in ["> intro", "> let x = 1;", "> let y = 2;", "> outro"] {
        assert!(code.contains(needle), "{needle} lost its prefix: {code:?}");
    }
    assert_eq!(
        code.matches("> ```").count(),
        2,
        "both fence lines must carry the prefix: {code:?}"
    );
}

/// A quote's `> ` is written once at Start; continuation lines used to lose
/// it. The prefix is replayed per open quote after every soft/hard break —
/// except into a hoisted note's buffer, whose body leaves the quote for the
/// endnote section and must not carry the quote's marker with it.
#[test]
fn plain_text_keeps_the_quote_prefix_on_continuation_lines() {
    let text = markdown_to_plain_text("> line one\n> line two\n\nafter\n", "https://site.test", "", "", false, "", None);
    assert!(
        text.contains("> line one\n> line two"),
        "a quote continuation line lost its prefix: {text:?}"
    );

    // The counter-case: a note hoisted OUT of a quote takes no prefix along.
    let hoisted = markdown_to_plain_text(
        "Body[^a].\n\n> [^a]: note line one\n> note line two\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    let notes = hoisted.split("--\n").nth(1).unwrap_or("");
    assert!(
        notes.contains("note line one") && !notes.contains("> "),
        "the hoisted note carried the quote's prefix into the endnotes: {hoisted:?}"
    );
}

/// A tight list item's second block (no blank line before it, so pulldown
/// emits no Paragraph event) arrives mid-line in `out` — the fence must not
/// glue onto the item's own text.
#[test]
fn plain_text_separates_a_tight_items_code_fence_from_its_own_text() {
    let quoted = markdown_to_plain_text(
        "> - item\n>   ```\n>   code a\n>   code b\n>   ```\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        !quoted.contains("item```"),
        "the opening fence glued onto the item's text: {quoted:?}"
    );
    for needle in ["> - item", "> code a", "> code b"] {
        assert!(quoted.contains(needle), "{needle} missing or unprefixed: {quoted:?}");
    }

    let unquoted =
        markdown_to_plain_text("- item\n  ```\n  code\n  ```\n", "https://site.test", "", "", false, "", None);
    assert!(
        !unquoted.contains("item```"),
        "the opening fence glued onto the item's text: {unquoted:?}"
    );
}

/// A thematic break as the first block of a tight (quoted) list item leaves
/// no Paragraph in front of the item's continuation text — the quote prefix
/// must still apply to that text, not just to blocks with their own arm.
#[test]
fn plain_text_keeps_the_quote_prefix_on_text_after_a_rule() {
    let text = markdown_to_plain_text("> - ***\n>   after rule\n", "https://site.test", "", "", false, "", None);
    assert!(
        text.contains("> after rule"),
        "text after a rule inside a quote lost its prefix: {text:?}"
    );
}

/// An unclosed fence at EOF leaves the last code line with no trailing
/// newline; the closing fence must still land on its own line.
#[test]
fn plain_text_gives_an_unclosed_fence_its_own_closing_line() {
    let quoted = markdown_to_plain_text("> ```\n> dangling", "https://site.test", "", "", false, "", None);
    assert!(
        !quoted.contains("dangling```"),
        "the closing fence glued onto the last code line: {quoted:?}"
    );

    let unquoted = markdown_to_plain_text("```\ndangling", "https://site.test", "", "", false, "", None);
    assert!(
        !unquoted.contains("dangling```"),
        "the closing fence glued onto the last code line: {unquoted:?}"
    );
}

/// A fence as a tight list item's or quote's FIRST block (no
/// preceding text) must continue the marker's own line, not orphan it —
/// the mirror image of the second-block case above. Guards against treating a
/// just-opened, still-empty container tag as "mid-line".
#[test]
fn plain_text_keeps_a_tight_items_opening_fence_on_the_markers_own_line() {
    let quoted = markdown_to_plain_text(
        "> ```\n> code\n> ```\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        quoted.starts_with("> ```\n"),
        "the fence orphaned the quote marker on a bare line: {quoted:?}"
    );

    let item = markdown_to_plain_text(
        "- ```\n  code\n  ```\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        item.starts_with("- ```\n"),
        "the fence orphaned the list marker on a bare line: {item:?}"
    );

    let quoted_item = markdown_to_plain_text(
        "> - ```\n>   code\n>   ```\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        quoted_item.starts_with("> - ```\n"),
        "the fence orphaned the quoted list marker on a bare line: {quoted_item:?}"
    );
}

/// An unclosed fence at EOF whose last code line legitimately
/// ends in the same characters as the quote prefix ("> ") must still get
/// its closing fence on a fresh line — the freshness check must key off a
/// preceding newline, not merely off matching trailing bytes.
#[test]
fn plain_text_unclosed_fence_freshness_check_is_not_fooled_by_prefix_like_content() {
    let quoted = markdown_to_plain_text("> ```\n> foo> ", "https://site.test", "", "", false, "", None);
    assert!(
        !quoted.contains("foo> ```"),
        "the closing fence glued onto code content that merely ends in the prefix bytes: {quoted:?}"
    );

    // Control: a closed fence with the same trailing bytes is unaffected.
    let closed = markdown_to_plain_text("> ```\n> foo> \n> ```\n", "https://site.test", "", "", false, "", None);
    assert!(
        !closed.contains("foo> ```"),
        "control regressed: {closed:?}"
    );
}

/// A heading as a tight list item's second block must not glue
/// onto the item's own text, and must carry the quote prefix when quoted.
#[test]
fn plain_text_separates_a_tight_items_heading_from_its_own_text() {
    let unquoted = markdown_to_plain_text(
        "- item text\n  # head\n- second item\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        !unquoted.contains("item texthead"),
        "the heading glued onto the item's text: {unquoted:?}"
    );

    let quoted = markdown_to_plain_text(
        "> - item text\n>   # head\n> - second item\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        !quoted.contains("item texthead"),
        "the heading glued onto the item's text: {quoted:?}"
    );
    assert!(
        quoted.contains("> head"),
        "the heading lost its quote prefix: {quoted:?}"
    );
}

/// A thematic break as a tight list item's second block must not
/// glue "---" onto the item's own text, and must carry the quote prefix.
#[test]
fn plain_text_separates_a_tight_items_rule_from_its_own_text() {
    let unquoted = markdown_to_plain_text(
        "- item text\n  ***\n- second item\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        !unquoted.contains("item text---"),
        "the rule glued onto the item's text: {unquoted:?}"
    );

    let quoted = markdown_to_plain_text(
        "> - item text\n>   ***\n> - second item\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        !quoted.contains("item text---"),
        "the rule glued onto the item's text: {quoted:?}"
    );
    assert!(
        quoted.contains("> ---"),
        "the rule lost its quote prefix: {quoted:?}"
    );
}

/// A nested blockquote as a tight list item's second block must
/// not glue its "> " marker onto the item's own text.
#[test]
fn plain_text_separates_a_tight_items_nested_quote_from_its_own_text() {
    let text = markdown_to_plain_text(
        "- item text\n  > quoted words\n- second item\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        !text.contains("item text> quoted"),
        "the nested quote glued onto the item's text: {text:?}"
    );
    assert!(
        text.contains("> quoted words"),
        "the nested quote's own text is missing or unprefixed: {text:?}"
    );
}

/// The HTML email walker must not add a spurious `<br><br>`
/// between a preceding BLOCK sibling (a rule, in this case) and the next
/// paragraph inside a hoisted footnote body — the block already ends its
/// own line, so the extra break renders as an unwanted blank line the
/// published page never shows.
#[test]
fn html_hoisted_note_has_no_spurious_break_after_a_rule() {
    let html = markdown_to_email_body(
        "Body[^a].\n\n[^a]: ***\n    tail text\n",
        "https://site.test",
        false,
        false,
        "",
        None,
    );
    assert!(
        !html.contains("<br><br>tail text"),
        "a rule-then-paragraph note grew a spurious break: {html:?}"
    );
    assert!(
        html.contains("tail text"),
        "the note's own text went missing: {html:?}"
    );
}

/// The BlockQuote fix (`ensure_fresh_prefixed_line`
/// called BEFORE `open_container`) pushed the fresh-line prefix to `out`
/// OUTSIDE the new quote's own container span. When a NESTED quote's only
/// content is a hoisted footnote definition, `close_container` erases just
/// the nested quote's own `> ` tag and leaves that outer prefix behind as a
/// stray bare `> ` line — a regression the existing
/// `the_plain_text_walker_leaves_no_container_marker_after_a_hoist` test
/// cannot catch because it only covers a TOP-LEVEL quote, where the pushed
/// prefix is empty.
#[test]
fn plain_text_leaves_no_stray_quote_marker_after_hoisting_a_nested_quote() {
    for (name, markdown) in [
        ("quote nested in a quote", "> para\n>\n> > [^a]: the note\n\nBody[^a].\n"),
        (
            "quote nested in a tight item",
            "> - item text\n>   > [^a]: the note\n\nBody[^a].\n",
        ),
    ] {
        let text = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
        let article = text.split("--\n").next().unwrap_or(&text);
        assert!(
            !article.lines().any(|l| l.trim_end() == ">"),
            "{name}: a bare '> ' marker survived hoisting the nested quote's only content: {text:?}"
        );
        assert!(text.contains("the note"), "{name}: the note itself was lost: {text:?}");
    }
}

/// `markdown_to_plain_text` had no arms for GFM tables at all —
/// the catch-all `_ => {}` swallowed every cell/row event, so cells
/// concatenated with no separator and the table's missing closing newline
/// glued the NEXT block onto the last cell. `markdown_to_email_body` has
/// always rendered a full `<table>` for the same input, so the two email
/// surfaces disagreed on every table.
#[test]
fn plain_text_renders_a_tables_rows_and_cells_separated() {
    let text = markdown_to_plain_text(
        "| a | b |\n|---|---|\n| c | d |\n\nafter\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        text.contains("a | b") && text.contains("c | d"),
        "table cells were not separated: {text:?}"
    );
    assert!(!text.contains("dafter"), "the table glued onto the next paragraph: {text:?}");
    assert!(text.contains("after"), "the paragraph after the table was lost: {text:?}");

    let quoted = markdown_to_plain_text(
        "> | a | b |\n> |---|---|\n> | c | d |\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        quoted.lines().filter(|l| l.starts_with('>')).count() >= 2,
        "a quoted table's rows lost their '> ' prefix: {quoted:?}"
    );
}

/// `Start(Tag::Image)`, `Event::Code`, `Event::InlineMath`,
/// `Event::DisplayMath`, and `Event::FootnoteReference` pushed their content
/// straight to `out` with none of the fresh-line quote-prefix guard the
/// `Text` arm has. This only shows up when one of them is the first INLINE
/// of a tight item's SECOND BLOCK — a heading (or other block-level
/// element) as the item's first block, immediately followed by a paragraph
/// pulldown delivers with no `Start(Paragraph)` in front of it. A plain
/// text line before the leaf (e.g. "item text\n![alt](a.png)") does NOT
/// reproduce the gap: that's a single paragraph joined by `SoftBreak`,
/// which already re-establishes the prefix on its own — the leaf's own
/// guard never gets exercised.
///
/// This test had only ever covered four of the five `quote_prefix_if_fresh`
/// call sites: the `DisplayMath` case below was missing, so that call site had
/// no regression coverage. The test now has five cases, one per call site.
#[test]
fn plain_text_reestablishes_the_quote_prefix_for_every_inline_leaf_kind() {
    let image = markdown_to_plain_text(
        "> - # head\n>   ![alt](a.png)\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(image.contains("> [image:"), "the image lost its quote prefix: {image:?}");

    let code = markdown_to_plain_text("> - # head\n>   `code` tail\n", "https://site.test", "", "", false, "", None);
    assert!(code.contains("> `code` tail"), "the code span lost its quote prefix: {code:?}");

    let math = markdown_to_plain_text(
        "> - # head\n>   $x+1$ tail\n",
        "https://site.test",
        "",
        "",
        true,
        "",
        None,
    );
    assert!(math.contains("> `$x+1$` tail"), "the inline math lost its quote prefix: {math:?}");

    let display_math = markdown_to_plain_text(
        "> - # head\n>   $$E=mc^2$$ tail\n",
        "https://site.test",
        "",
        "",
        true,
        "",
        None,
    );
    assert!(
        display_math.contains("> `$$E=mc^2$$` tail"),
        "the display math lost its quote prefix: {display_math:?}"
    );

    let footnote = markdown_to_plain_text(
        "> - # head\n>   [^a] tail\n\n[^a]: note\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        footnote.contains("> [1] tail"),
        "the footnote reference lost its quote prefix: {footnote:?}"
    );
}

/// `markdown_to_plain_text` had no Start/End(Tag::Strikethrough)
/// arms — both events fell into the catch-all `_ => {}` while the inner
/// Text still emitted, so struck-out text arrived as ordinary asserted
/// prose with the `~~` markers silently gone. Unlike Emphasis/Strong (a
/// deliberate, meaning-preserving plain-text convention), dropping the
/// strike inverts the author's meaning: "we will ~~not~~ attend" delivered
/// as "we will not attend".
#[test]
fn plain_text_keeps_the_strikethrough_markers_instead_of_deleting_them() {
    let text = markdown_to_plain_text("Now ~~$50~~ $30!\n", "https://site.test", "", "", false, "", None);
    assert!(
        text.contains("~~$50~~"),
        "strikethrough markers were dropped, inverting meaning: {text:?}"
    );

    // Also inside a quoted tight item, where the fresh-line guard applies
    // (mirrors the inline-leaf-kind test above).
    let quoted = markdown_to_plain_text(
        "> - # head\n>   ~~gone~~ tail\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        quoted.contains("> ~~gone~~ tail"),
        "strikethrough lost its quote prefix or its markers: {quoted:?}"
    );
}

/// Pulldown delivers a table's header as `Table > TableHead >
/// TableCell*` with NO `TableRow` event (only body rows get one) — the
/// HTML walker's only `<tr>` source was `Start(Tag::TableRow)`, so every
/// delivered table's header cells landed directly inside `<thead>` with no
/// row wrapper at all: spec-invalid HTML that only rendered via HTML5
/// parse-error recovery.
#[test]
fn html_table_header_cells_are_wrapped_in_a_row() {
    let html = markdown_to_email_body(
        "| a | b |\n|---|---|\n| c | d |\n",
        "https://site.test",
        false,
        false,
        "",
        None,
    );
    assert!(
        html.contains("<thead><tr><th"),
        "header cells were not wrapped in a <tr>: {html:?}"
    );
    assert!(html.contains("</th><th"), "header cells did not use <th>: {html:?}");
    assert!(html.contains("<td"), "body cells regressed off <td>: {html:?}");
}

/// The HTML email walker carried NO column-alignment state, so an
/// author's `:--`/`--:`/`:-:` GFM alignment markers were silently dropped —
/// every cell rendered with the same bare `padding`/`border` style regardless
/// of what the author wrote, while the published page (moss-core's
/// render.rs) honors the same markers.
#[test]
fn html_table_cells_carry_the_authors_column_alignment() {
    let html = markdown_to_email_body(
        "| left | center | right |\n|:---|:---:|---:|\n| a | b | c |\n",
        "https://site.test",
        false,
        false,
        "",
        None,
    );
    assert!(
        html.contains(r#"<th style="text-align: left; padding"#),
        "left-aligned header lost its style: {html:?}"
    );
    assert!(
        html.contains(r#"<th style="text-align: center; padding"#),
        "center-aligned header lost its style: {html:?}"
    );
    assert!(
        html.contains(r#"<th style="text-align: right; padding"#),
        "right-aligned header lost its style: {html:?}"
    );
    assert!(
        html.contains(r#"<td style="text-align: left; padding"#),
        "left-aligned body cell lost its style: {html:?}"
    );
    assert!(
        html.contains(r#"<td style="text-align: center; padding"#),
        "center-aligned body cell lost its style: {html:?}"
    );
    assert!(
        html.contains(r#"<td style="text-align: right; padding"#),
        "right-aligned body cell lost its style: {html:?}"
    );

    // An unaligned column still renders with no `text-align` at all.
    let unaligned = markdown_to_email_body(
        "| a | b |\n|---|---|\n| 1 | 2 |\n",
        "https://site.test",
        false,
        false,
        "",
        None,
    );
    assert!(
        unaligned.contains(r#"<th style="padding"#) && unaligned.contains(r#"<td style="padding"#),
        "unaligned column should not gain a text-align: {unaligned:?}"
    );
}

/// `Start(Tag::List(_))` discarded whether the list was ordered,
/// and `Start(Tag::Item)` always wrote "- ", so every ordered list arrived
/// in the plain-text email as unnumbered dashes — a reader following "see
/// step 3" had no numbers to compare against.
#[test]
fn plain_text_numbers_an_ordered_lists_items() {
    let text = markdown_to_plain_text(
        "1. first\n2. second\n3. third\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        text.contains("1. first") && text.contains("2. second") && text.contains("3. third"),
        "ordered list lost its numbering: {text:?}"
    );

    // An explicit non-default start number is honored too.
    let started = markdown_to_plain_text("5. five\n6. six\n", "https://site.test", "", "", false, "", None);
    assert!(
        started.contains("5. five") && started.contains("6. six"),
        "ordered list did not honor its explicit start number: {started:?}"
    );

    // Unordered lists are unaffected.
    let bullets = markdown_to_plain_text("- a\n- b\n", "https://site.test", "", "", false, "", None);
    assert!(
        bullets.contains("- a") && bullets.contains("- b"),
        "unordered list regressed: {bullets:?}"
    );
}

/// `Start(Tag::List(Some(first)))` ignored `first`, always
/// emitting a bare `<ol>` — an author's `5. five` displayed as `1.` in the
/// delivered HTML email while the published page (moss-core's render.rs)
/// shows `5.` for the same source.
#[test]
fn html_ordered_list_keeps_its_explicit_start_number() {
    let html = markdown_to_email_body("5. five\n6. six\n", "https://site.test", false, false, "", None);
    assert!(
        html.contains(r#"<ol start="5""#),
        "the explicit start number was dropped: {html:?}"
    );

    // The common default-start-1 case keeps the attribute-free shape.
    let default_start = markdown_to_email_body("1. first\n2. second\n", "https://site.test", false, false, "", None);
    assert!(
        !default_start.contains("start=\""),
        "a default-start-1 list grew a needless start attr: {default_start:?}"
    );
}

/// `markdown_to_plain_text` had no `in_image` state (unlike the
/// HTML walker's), so an image's alt Text flowed through the ordinary Text
/// arm with no separator — gluing "]" onto the alt's first character and
/// leaving the alt indistinguishable from trailing prose on the same line.
#[test]
fn plain_text_separates_an_images_alt_from_its_marker_and_trailing_prose() {
    let text = markdown_to_plain_text(
        "![A photo of a cat](cat.png)\n\nnext para\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        !text.contains("]A photo"),
        "the alt text glued directly onto the marker's ']': {text:?}"
    );
    assert!(text.contains("A photo of a cat"), "the alt text itself was lost: {text:?}");
    assert!(text.contains("next para"), "the following paragraph was lost: {text:?}");

    let trailing = markdown_to_plain_text(
        "![alt text](cat.png) trailing prose\n",
        "https://site.test",
        "",
        "",
        false,
        "",
        None,
    );
    assert!(
        trailing.contains("alt text") && trailing.contains("trailing prose"),
        "content was lost: {trailing:?}"
    );
}

/// A link written inside an image's alt must not emit an empty, unclickable
/// `<a href=...></a>` into the body ahead of the `<img>`.
///
/// The alt comes from the shared parser's `Inline::Image.alt` builder
/// (`ast::parser`'s `Tag::Image` loop): it captures a nested link's inner text
/// but never its href, since `Tag::Link`/`TagEnd::Link` fall to the loop's
/// `_ => {}` arm. The href is dropped, with no `(url)` suffix in the alt.
#[test]
fn html_walker_does_not_emit_an_empty_anchor_for_a_link_inside_image_alt() {
    let html = markdown_to_email_body("![a [b](/u) c](img.png)\n", "https://site.test", false, false, "", None);
    assert!(
        !html.contains("<a "),
        "a stray anchor was emitted for a link inside image alt: {html:?}"
    );
    assert!(
        html.contains(r#"alt="a b c""#),
        "the link's inner text must still reach the alt attribute: {html:?}"
    );
    assert!(html.contains("<img"), "the image itself went missing: {html:?}");
}

/// Every arm `in_image` gates (Code, InlineMath, DisplayMath, SoftBreak/
/// HardBreak, a nested link's text) lands INSIDE the `[image: … — …]` marker
/// rather than leaking into `out` ahead of it (an ungated arm writes straight
/// to `out`, which at that point holds only what preceded the image — before
/// the marker text exists at all).
///
/// `FootnoteReference` is deliberately absent: pulldown-cmark never emits it
/// while `in_image` would be `Some` — a footnote reference that actually
/// resolves prevents the enclosing `![…]` from being recognized as an image
/// at all, so that arm's `in_image` gate is inert defensive code, not a
/// reachable path a test can exercise.
///
/// A link's href is not among the pieces expected inside alt:
/// `Inline::Image.alt` is built once, by the shared parser's `Tag::Image`
/// alt-collection loop (`ast::parser`), which captures a nested link's inner
/// TEXT but never its href.
#[test]
fn plain_text_routes_every_gated_inline_leaf_kind_into_an_images_alt_buffer() {
    let text = markdown_to_plain_text(
        "before ![a `code` b $x+1$ c $$y+2$$ d [link](/u) e break  \nend](img.png) after\n",
        "https://site.test",
        "",
        "",
        true,
        "",
        None,
    );

    let marker = text.find("[image:").expect("the image marker itself went missing");
    let before_marker = &text[..marker];
    let from_marker = &text[marker..];

    for piece in ["code", "x+1", "y+2", "link", "break end"] {
        assert!(
            !before_marker.contains(piece),
            "leaked ahead of the image marker instead of routing to alt: {piece:?} in {text:?}"
        );
        assert!(
            from_marker.contains(piece),
            "missing from the image's alt content: {piece:?} in {text:?}"
        );
    }
    assert!(
        !text.contains("(https://site.test/u)"),
        "a link's href reached plain-text output for a link nested inside image alt: {text:?}"
    );
    assert!(before_marker.contains("before "), "text preceding the image was lost: {text:?}");
    assert!(from_marker.contains("] after"), "text following the image was lost: {text:?}");
}

/// `list_stack`'s counter incremented at `Start(Tag::Item)`,
/// before `close_container` at `End(Tag::Item)` could know the item's
/// entire content was a hoisted footnote definition and erase it — so the
/// erased item's number was already consumed, and the next surviving item
/// skipped one (plain: "1. one" / "3. three", no "2." anywhere) while the
/// HTML walker and the published page, which drop the hoist-emptied `<li>`
/// outright, both number the two surviving items 1 and 2. Both walkers must
/// agree on list numbering per the branch's own invariant.
#[test]
fn plain_text_does_not_burn_a_number_on_an_item_hoisted_away_entirely() {
    let markdown = "1. one\n2. [^a]: note body\n3. three\n\nref[^a]\n";

    let plain = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
    assert!(
        plain.contains("1. one") && plain.contains("2. three"),
        "the surviving items did not renumber past the hoisted-away item: {plain:?}"
    );
    assert!(!plain.contains("3. three"), "a number was burned on the erased item: {plain:?}");

    // The HTML walker (and the published page, per crates/moss-core/src/ast/
    // render.rs dropping a hoist-emptied <li> outright) numbers the same two
    // surviving items 1 and 2 by default <ol> numbering — no third <li>
    // exists to consume a number in the first place.
    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);
    assert_eq!(html.matches("<li>").count(), 2, "expected exactly two surviving <li>s: {html:?}");
}

/// Both walkers' `Start(Tag::Image)` overwrote `in_image` outright
/// on every occurrence, so a nested image (`![outer ![inner](inner.png)
/// more](outer.png)`, valid CommonMark — an image's description may contain
/// another image) let the inner `Start`/`End(Image)` clobber the outer's
/// `(src, alt)` mid-flight: the outer's `src` was lost, and `End(Image)`
/// fired once per nesting level, so the outer image either never emitted or
/// emitted with the wrong (inner) src. Fixed: `image_depth: u32` in both
/// walkers — only the outermost `Start(Image)` opens `in_image`, only the
/// matching `End(Image)` (depth back to 0) finalizes it; a nested image's
/// own Start/End are no-ops beyond the counter, and its inner Text still
/// flows into the outer alt buffer (flattening the nested image to text,
/// same as the published page).
#[test]
fn nested_image_does_not_clobber_the_outer_images_src_or_double_emit() {
    let markdown = "before ![outer text ![inner](inner.png) more](outer.png) after\n";

    let html = markdown_to_email_body(markdown, "https://site.test", false, false, "", None);
    assert_eq!(html.matches("<img").count(), 1, "expected exactly one <img>: {html:?}");
    assert!(
        html.contains(r#"src="https://site.test/outer.png""#),
        "the outer image's own src was lost: {html:?}"
    );
    assert!(!html.contains("inner.png"), "the inner image's src leaked into the output: {html:?}");
    assert!(
        html.contains(r#"alt="outer text inner more""#),
        "the inner image's text did not flatten into the outer alt: {html:?}"
    );

    let plain = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
    assert_eq!(
        plain.matches("[image:").count(),
        1,
        "expected exactly one image marker: {plain:?}"
    );
    assert!(
        plain.contains("outer.png — outer text inner more"),
        "the outer src or the flattened inner text was lost: {plain:?}"
    );
    assert!(!plain.contains("inner.png"), "the inner image's src leaked into the output: {plain:?}");
}

/// A `**`/`*`/`~~` span inside an image's alt (an attribute; it cannot hold a
/// tag) must not write an empty `<strong></strong>`/`<em></em>`/`<del></del>`
/// into the BODY immediately before the `<img>`.
///
/// The alt comes from the shared parser's `Inline::Image.alt` builder, whose
/// loop only special-cases Text/Code/InlineMath/DisplayMath/SoftBreak/HardBreak
/// (see `ast::parser`'s `Tag::Image` arm): Strong/Emphasis/Strikethrough fall
/// to `_ => {}` and contribute only their inner `Text` events, with no markers
/// restored for any of the three.
#[test]
fn html_walker_suppresses_strong_emphasis_and_strikethrough_tags_inside_image_alt() {
    let html = markdown_to_email_body(
        "![a **bold** b *em* c ~~strike~~ d](img.png)\n",
        "https://site.test",
        false,
        false,
        "",
        None,
    );
    // Check both the opening AND closing tag for each -- "</strong>" does
    // NOT contain the substring "<strong" (the '/' breaks the match), so a
    // check against only the opening spelling passes even if the End arm's
    // in_image gate regresses and pushes a stray closing tag.
    assert!(
        !html.contains("<strong") && !html.contains("</strong>"),
        "a stray <strong>/</strong> leaked into the body: {html:?}"
    );
    assert!(
        !html.contains("<em>") && !html.contains("</em>"),
        "a stray <em>/</em> leaked into the body: {html:?}"
    );
    assert!(
        !html.contains("<del>") && !html.contains("</del>"),
        "a stray <del>/</del> leaked into the body: {html:?}"
    );
    assert!(
        html.contains(r#"alt="a bold b em c strike d""#),
        "the alt did not fold in all three spans' text, markers dropped symmetrically: {html:?}"
    );
}


/// A same-page `#fragment` link must point at THIS article, not the homepage.
///
/// `resolve_url` used to see `#my-section` as a relative path and glue it
/// onto the site base, so every "see [above](#section)" in a delivered
/// newsletter sent the reader to `https://example.com/#my-section` — the
/// site homepage, where that section does not exist. Email is the one
/// surface that cannot be corrected after the fact, so the wrong link
/// ships forever. The page-side resolver never had the bug: it keeps a
/// leading-`#` destination raw (`UrlKind::Anchor`) and the browser
/// resolves it against the current page. Email has no "current page"
/// unless one is passed in, which is what `article_url` is for.
///
/// `site_url` and `article_url` differ on purpose — with equal values the
/// test cannot tell the correct resolution from the broken one.
///
/// Mutation check: delete the `url.starts_with('#')` branch in
/// `resolve_url` and both walkers go red, emitting the site base
/// (`https://example.com/#my-section`) in place of the article URL.
#[test]
fn a_same_page_fragment_link_resolves_to_the_article_not_the_site_root() {
    let markdown = "See [above](#my-section) for details.\n";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "",
        None,
        "",
        false,
        false,
        "https://example.com/posts/example/",
        None,
    );

    assert!(
        html.contains(r#"href="https://example.com/posts/example/#my-section""#),
        "the html walker must anchor the fragment to the article: {html}"
    );
    // Closing quote included: without it this would also match the correct
    // URL, which contains the homepage form as a prefix.
    assert!(
        !html.contains(r#"https://example.com/#my-section""#),
        "the html walker sent the reader to the site homepage: {html}"
    );
    assert!(
        plain.contains("(https://example.com/posts/example/#my-section)"),
        "the plain-text walker must anchor the fragment to the article: {plain}"
    );
    assert!(
        !plain.contains("(https://example.com/#my-section)"),
        "the plain-text walker sent the reader to the site homepage: {plain}"
    );
}

/// `tel:` and `data:` destinations pass through both walkers untouched.
///
/// `resolve_url`'s scheme list knew `http://`, `https://`, `//` and
/// `mailto:` only, so every other scheme fell through to the
/// relative-path branch and got the site base prefixed onto it: a phone
/// number in a delivered email became the dead link
/// `https://example.com/tel:+15551234567` instead of a number the reader
/// can tap. The page-side `classify_unresolved_kind` already treats both
/// as pass-through, so this is also a web/email parity fix.
///
/// Mutation check: drop `tel:`/`data:` from the scheme check in
/// `resolve_url` and all four assertions go red with
/// `https://example.com/` prefixed onto each destination.
#[test]
fn tel_and_data_urls_pass_through_both_email_walkers_unchanged() {
    let markdown =
        "Call [us](tel:+15551234567) or see [img](data:image/png;base64,iVBORw0KGgo=).\n";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "",
        None,
        "",
        false,
        false,
        "https://example.com/posts/example/",
        None,
    );

    assert!(
        html.contains(r#"href="tel:+15551234567""#),
        "the html walker rewrote the tel: link: {html}"
    );
    assert!(
        html.contains(r#"href="data:image/png;base64,iVBORw0KGgo=""#),
        "the html walker rewrote the data: link: {html}"
    );
    assert!(
        plain.contains("(tel:+15551234567)"),
        "the plain-text walker rewrote the tel: link: {plain}"
    );
    assert!(
        plain.contains("(data:image/png;base64,iVBORw0KGgo=)"),
        "the plain-text walker rewrote the data: link: {plain}"
    );
}

/// `resolve_url` resolves a bare `#fragment` destination
/// against the article's OWN url rather than the site homepage — but it
/// treated every `#fragment` alike. A WIKILINK fragment (`[[#My Heading]]`)
/// names a HEADING, and the page renders headings with a slugged id
/// (`obsidian_heading_anchor`, mirrored from
/// `resolve_urls.rs::wikilink_same_page_fragment_is_slugged`), so the email
/// must slug it too or the link 404s against the real page. A MARKDOWN
/// link fragment (`[x](#already-slugged)`) is already the literal id the
/// author typed — mirroring
/// `resolve_urls.rs::markdown_link_fragment_stays_raw_not_slugged` — and
/// must stay untouched.
///
/// Mutation check: pass `false` for `is_wikilink` unconditionally in
/// `resolve_url`'s call sites and the first two assertions go red with
/// `#My Heading` (raw, unslugged, spaces intact) in place of `#my-heading`.
#[test]
fn wikilink_fragment_is_slugged_but_markdown_link_fragment_stays_raw() {
    let markdown = "See [[#My Heading]] and [also](#already-slugged).\n";
    let (html, plain) = render_email_html(
        markdown,
        "https://example.com",
        "My Site",
        "",
        "",
        None,
        "",
        false,
        false,
        "https://example.com/posts/example/",
        None,
    );

    assert!(
        html.contains(r#"href="https://example.com/posts/example/#my-heading""#),
        "the html walker must slug a wikilink fragment: {html}"
    );
    assert!(
        plain.contains("(https://example.com/posts/example/#my-heading)"),
        "the plain-text walker must slug a wikilink fragment: {plain}"
    );
    assert!(
        html.contains(r#"href="https://example.com/posts/example/#already-slugged""#),
        "the html walker must leave a markdown-link fragment raw: {html}"
    );
    assert!(
        plain.contains("(https://example.com/posts/example/#already-slugged)"),
        "the plain-text walker must leave a markdown-link fragment raw: {plain}"
    );
}

/// The plain-text walker's fenced code arm discarded the fence's info
/// string entirely, always emitting a bare ` ``` ` — indistinguishable from
/// an INDENTED code block with no language at all. The walker already
/// preserves every other source-shaped marker verbatim (`~~`, `$`,
/// `[x]`); the language tag on a fence is the same kind of marker.
///
/// Mutation check: hardcode `lang` to `""` regardless of `kind` and the
/// first assertion goes red (a bare ` ``` ` where the source had ` ```rust `).
#[test]
fn plain_text_preserves_a_fenced_code_blocks_language_tag() {
    let markdown = "```rust\nfn main() {}\n```\n";
    let plain = markdown_to_plain_text(markdown, "https://site.test", "", "", false, "", None);
    assert!(
        plain.contains("```rust\n"),
        "the fence's language tag must survive: {plain:?}"
    );

    // An indented code block (no fence, no info string) still opens with a
    // bare fence — there is no language to preserve.
    let indented = markdown_to_plain_text("    fn main() {}\n", "https://site.test", "", "", false, "", None);
    assert!(
        indented.starts_with("```\n"),
        "an indented block's bare fence must not gain a spurious language tag: {indented:?}"
    );
}

#[test]
fn html_definition_list_renders_term_and_definition_in_email() {
    let html = markdown_to_email_body("Set Design\n: Sam Rivera\n", "https://site.test", false, false, "", None);
    assert!(html.contains("<dl style="), "{html}");
    assert!(
        html.contains("Set Design</dt>") && html.contains("Sam Rivera</dd>"),
        "the term and its definition must both survive into the email: {html}"
    );
}

/// A diagram reaches an inbox as the picture the site hosts, since mail
/// clients strip inline SVG; one that does not draw stays its source as code.
#[test]
fn a_diagram_reaches_email_as_its_hosted_picture() {
    const DRAWN: &str = "```mermaid\nflowchart LR\n  A --> B\n```\n";
    let markdown = format!("{DRAWN}\n```mermaid\nflowchart TD\n  A -->\n```\n");
    let (html, _plain) = render_email_html(
        &markdown,
        "https://example.com",
        "My Site",
        "",
        "https://example.com/unsub",
        None,
        "",
        true,
        false,
        "",
        None,
    );
    let hash = &crate::build::emit::diagram_png::diagram_png_hashes(DRAWN)[0];
    assert!(html.contains(&format!("https://example.com/_moss/diagrams/{hash}.png")), "{html}");
    assert!(html.contains("alt=\"Flowchart\""), "{html}");
    assert!(html.contains("flowchart TD") && !html.contains("<svg"), "{html}");
}

#[test]
fn email_defaults_say_when_the_page_is_a_draft() {
    let tmp_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(std::path::Path::parent).unwrap().join("target/test-tmp");
    std::fs::create_dir_all(&tmp_root).unwrap();
    let dir = tempfile::Builder::new().tempdir_in(&tmp_root).unwrap();
    let folder = dir.path().to_string_lossy().to_string();
    let defaults = |front: &str| {
        std::fs::write(dir.path().join("post.md"), format!("---\ntitle: A\n{front}---\nBody.\n")).unwrap();
        article_email_defaults_from_source(&folder, "post.md").unwrap().draft
    };
    assert_eq!([defaults("draft: true\n"), defaults("draft: false\n"), defaults("")], [true, false, false]);
}

/// The server fills `{{UNSUBSCRIBE_URL}}` per reader in both parts; without the
/// placeholder in the text part a reader saw an empty "Unsubscribe:" line.
#[test]
fn plain_text_carries_the_unsubscribe_placeholder() {
    let (_, plain) = render_email_html("Hi.\n", "https://site.test", "Site", "", "", None, "", true, true, "", None);
    assert!(plain.ends_with("Unsubscribe: {{UNSUBSCRIBE_URL}}\n"), "got: {plain}");
}

/// The link to the post sits inside the document's card, not ahead of its doctype.
#[test]
fn read_on_the_web_is_inside_the_card() {
    let url = "https://site.test/notes/a/";
    let (html, plain) = render_email_html("Hi.\n", "https://site.test", "Site", "", "", None, "", true, true, url, None);
    assert!(html.starts_with("<!DOCTYPE html>"), "got: {html}");
    let card = html.find("padding: 40px;\">").expect("card");
    let link = html.find(&format!(r#"<a href="{url}" style="color:#888;font-size:.9em;">Read on the web</a>"#)).expect("link");
    assert!(link > card && link < html.find("Hi.").unwrap(), "got: {html}");
    assert!(plain.starts_with(&format!("Read on the web: {url}\n\n")), "got: {plain}");
}

/// With no `description:` the preview is the post's opening, which on a gated
/// post may be members' text.
#[test]
fn the_default_preview_of_a_gated_post_is_not_its_members_text() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("post.md"), "---\ntitle: Notes\naccess: paid\n---\nFor paying readers.\n").unwrap();
    let got = article_email_defaults_from_source(&tmp.path().to_string_lossy(), "post.md").unwrap();
    assert_eq!(got.title, "Notes");
    assert!(!got.preview.contains("paying readers"), "{}", got.preview);
}
