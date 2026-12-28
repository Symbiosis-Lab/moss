use super::*;

#[test]
fn test_parse_with_frontmatter() {
    let input = "---\ntitle: Hello World\ndate: 2024-01-15\n---\nBody content here.";
    let doc = parse(input);

    assert_eq!(doc.frontmatter.len(), 2);
    assert_eq!(
        doc.frontmatter.get("title").and_then(|v| v.as_str()),
        Some("Hello World")
    );
    assert_eq!(
        doc.frontmatter.get("date").and_then(|v| v.as_str()),
        Some("2024-01-15")
    );
    assert_eq!(doc.body, "Body content here.");
    assert!(doc.frontmatter_range.is_some());
    assert!(
        doc.frontmatter_error.is_none(),
        "valid YAML reports no error"
    );
}

#[test]
fn test_parse_no_frontmatter() {
    let input = "Just body content.";
    let doc = parse(input);

    assert!(doc.frontmatter.is_empty());
    assert_eq!(doc.body, "Just body content.");
    assert!(doc.frontmatter_range.is_none());
    assert!(doc.frontmatter_error.is_none(), "no block → no YAML error");
}

#[test]
fn a_byte_order_mark_is_not_part_of_the_body() {
    let result = parse("\u{feff}# A heading\n\nText.\n");
    assert_eq!(result.body, "# A heading\n\nText.\n");
    assert!(result.frontmatter_range.is_none());
}

#[test]
fn body_drops_frontmatter_in_either_dialect_and_a_bare_bom() {
    for (content, expected) in [
        ("---\ntitle: Test\n---\nBody content.", "Body content."),
        ("nav\ntitle: Hi\n---\nBody\n", "Body\n"),
        ("\u{feff}---\ntitle: T\n---\nBody\n", "Body\n"),
        ("\u{feff}# A heading\n", "# A heading\n"),
        ("Just text, no frontmatter.", "Just text, no frontmatter."),
        // No closing `---`: no frontmatter at all.
        ("---\ntitle: Test\nNo closing delimiter.", "---\ntitle: Test\nNo closing delimiter."),
    ] {
        assert_eq!(body(content), expected, "{content:?}");
    }
}

#[test]
fn test_parse_empty_frontmatter() {
    let input = "---\n---\nBody after empty frontmatter.";
    let doc = parse(input);

    // serde_yaml::from_str("") returns Err for empty input, so this
    // should be treated as no-frontmatter (invalid YAML).
    // Actually, empty string can produce Null rather than a map.
    // Either way the behavior is graceful.
    assert_eq!(doc.body, "Body after empty frontmatter.");
}

#[test]
fn test_parse_no_closing_delimiter() {
    let input = "---\ntitle: Hello\nno closing";
    let doc = parse(input);

    assert!(doc.frontmatter.is_empty());
    assert_eq!(doc.body, input);
    assert!(doc.frontmatter_range.is_none());
    assert!(
        doc.frontmatter_error.is_none(),
        "unterminated block is not a YAML parse error; body stays whole"
    );
}

#[test]
fn test_parse_yaml_arrays() {
    let input = "---\ntags:\n  - rust\n  - wasm\n---\nBody.";
    let doc = parse(input);

    let tags = doc.frontmatter.get("tags").expect("tags field");
    let seq = tags.as_sequence().expect("should be sequence");
    assert_eq!(seq.len(), 2);
    assert_eq!(seq[0].as_str(), Some("rust"));
    assert_eq!(seq[1].as_str(), Some("wasm"));
}

#[test]
fn test_parse_boolean_values() {
    let input = "---\ndraft: true\n---\nContent.";
    let doc = parse(input);

    assert_eq!(
        doc.frontmatter.get("draft").and_then(|v| v.as_bool()),
        Some(true)
    );
}

#[test]
fn test_parse_numeric_values() {
    let input = "---\nweight: 42\nrating: 3.5\n---\nContent.";
    let doc = parse(input);

    assert_eq!(
        doc.frontmatter.get("weight").and_then(|v| v.as_u64()),
        Some(42)
    );
    assert_eq!(
        doc.frontmatter.get("rating").and_then(|v| v.as_f64()),
        Some(3.5)
    );
}

#[test]
fn test_parse_preserves_body_exactly() {
    let body = "Line 1\n\nLine 3 with **bold**\n\n- list item\n";
    let input = format!("---\ntitle: Test\n---\n{}", body);
    let doc = parse(&input);

    assert_eq!(doc.body, body);
}

#[test]
fn test_frontmatter_range_byte_offsets() {
    let input = "---\ntitle: Hi\n---\nBody.";
    let doc = parse(input);

    let (start, end) = doc.frontmatter_range.expect("range");
    assert_eq!(start, 0);
    // "---\ntitle: Hi\n---\n" = 18 bytes. The slices below assert the
    // byte-offset contract of `frontmatter_range`: each offset lands on a
    // line boundary (after `\n`), which is ASCII and therefore char-aligned.
    #[allow(clippy::string_slice)] // char-aligned: range returns line-boundary byte offsets
    {
        assert_eq!(&input[start..end], "---\ntitle: Hi\n---\n");
        assert_eq!(&input[end..], "Body.");
    }
}

#[test]
fn test_serialize_with_frontmatter() {
    let mut fm = HashMap::new();
    fm.insert(
        "title".to_string(),
        serde_yaml::Value::String("Hello".to_string()),
    );

    let result = serialize(&fm, "Body content.").expect("serialize");

    assert!(result.starts_with("---\n"));
    assert!(result.contains("title: Hello"));
    assert!(result.contains("---\nBody content."));
}

#[test]
fn test_serialize_empty_frontmatter() {
    let fm = HashMap::new();
    let result = serialize(&fm, "Just body.").expect("serialize");
    assert_eq!(result, "Just body.");
}

#[test]
fn test_parse_invalid_yaml() {
    let input = "---\n: invalid: yaml: [unclosed\n---\nBody.";
    let doc = parse(input);

    // Invalid YAML should fall back to no-frontmatter, but now the block is
    // recorded, the error surfaced, and the body kept whole (no data loss).
    assert!(doc.frontmatter.is_empty());
    assert_eq!(doc.body, input, "body preserved whole on YAML error");
    assert!(doc.frontmatter_error.is_some());
    assert!(doc.frontmatter_range.is_some());
    assert_eq!(
        doc.render_body(),
        "Body.",
        "render view excludes the bad block"
    );
}

#[test]
fn test_parse_frontmatter_with_trailing_whitespace_on_delimiter() {
    let input = "---\ntitle: Test\n---  \nBody.";
    let doc = parse(input);

    // The closing delimiter has trailing spaces — `line.trim() == "---"` should match.
    assert_eq!(
        doc.frontmatter.get("title").and_then(|v| v.as_str()),
        Some("Test")
    );
    assert_eq!(doc.body, "Body.");
}

#[test]
fn test_parse_content_starts_with_dashes_but_not_frontmatter() {
    let input = "---- Not frontmatter\nJust text.";
    let doc = parse(input);

    // Starts with "----" (4 dashes), which starts_with("---") is true.
    // But after the first line, there's no closing `---`.
    assert!(doc.frontmatter.is_empty());
    assert_eq!(doc.body, input);
}

#[test]
fn test_roundtrip() {
    let input = "---\ntitle: Round Trip\n---\nBody stays the same.";
    let doc = parse(input);

    let output = serialize(&doc.frontmatter, &doc.body).expect("serialize");

    // Re-parse and verify
    let doc2 = parse(&output);
    assert_eq!(doc.frontmatter.get("title"), doc2.frontmatter.get("title"));
    assert_eq!(doc.body, doc2.body);
}

#[test]
fn test_parse_multiline_body() {
    let input = "---\ntitle: Test\n---\nParagraph 1.\n\nParagraph 2.\n\n> Quote\n";
    let doc = parse(input);

    assert_eq!(doc.body, "Paragraph 1.\n\nParagraph 2.\n\n> Quote\n");
}

#[test]
fn test_parse_only_dashes() {
    let input = "---";
    let doc = parse(input);

    assert!(doc.frontmatter.is_empty());
    assert_eq!(doc.body, "---");
}

#[test]
fn test_parse_crlf_content() {
    let input = "---\r\ntitle: Hello World\r\ndate: 2024-01-15\r\n---\r\nBody content here.";
    let doc = parse(input);

    assert_eq!(doc.frontmatter.len(), 2);
    assert_eq!(
        doc.frontmatter.get("title").and_then(|v| v.as_str()),
        Some("Hello World")
    );
    assert_eq!(
        doc.frontmatter.get("date").and_then(|v| v.as_str()),
        Some("2024-01-15")
    );
    assert_eq!(doc.body, "Body content here.");
    assert!(doc.frontmatter_range.is_some());
}

#[test]
fn test_parse_crlf_byte_offsets() {
    let input = "---\r\ntitle: Hi\r\n---\r\nBody.";
    let doc = parse(input);

    let (start, end) = doc.frontmatter_range.expect("range");
    assert_eq!(start, 0);
    // After CRLF normalization, offsets are relative to the normalized string.
    // "---\ntitle: Hi\n---\n" = 18 bytes
    assert_eq!(end, 18);
}

#[test]
fn test_parse_crlf_preserves_body() {
    let body = "Line 1\nLine 2\n";
    let input = format!(
        "---\r\ntitle: Test\r\n---\r\n{}",
        body.replace('\n', "\r\n")
    );
    let doc = parse(&input);

    assert_eq!(
        doc.frontmatter.get("title").and_then(|v| v.as_str()),
        Some("Test")
    );
    // Body CRLF is also normalized to LF.
    assert_eq!(doc.body, body);
}

#[test]
fn test_parse_crlf_yaml_arrays() {
    let input = "---\r\ntags:\r\n  - rust\r\n  - wasm\r\n---\r\nBody.";
    let doc = parse(input);

    let tags = doc.frontmatter.get("tags").expect("tags field");
    let seq = tags.as_sequence().expect("should be sequence");
    assert_eq!(seq.len(), 2);
    assert_eq!(seq[0].as_str(), Some("rust"));
    assert_eq!(seq[1].as_str(), Some("wasm"));
}

#[test]
fn test_uid_scientific_notation_roundtrip() {
    // Regression test: UIDs like "753659e7" look like YAML scientific
    // notation and get parsed as floats. The serialize path must quote them.
    let input = "---\ntitle: Test\nuid: \"753659e7\"\n---\nBody.";
    let doc = parse(input);

    // When properly quoted, uid is parsed as a string
    let uid_val = doc.frontmatter.get("uid").expect("uid field");
    assert_eq!(uid_val.as_str(), Some("753659e7"));

    // Round-trip: serialize and re-parse
    let output = serialize(&doc.frontmatter, &doc.body).expect("serialize");
    let doc2 = parse(&output);
    let uid2 = doc2
        .frontmatter
        .get("uid")
        .expect("uid field after roundtrip");
    assert_eq!(uid2.as_str(), Some("753659e7"));
}

#[test]
fn test_value_as_string_handles_numbers() {
    // If a uid was already corrupted to a number by YAML parsing,
    // value_as_string should still extract a usable string.
    let num_val = serde_yaml::Value::Number(serde_yaml::Number::from(75365900));
    assert!(value_as_string(&num_val).is_some());

    let str_val = serde_yaml::Value::String("753659e7".to_string());
    assert_eq!(value_as_string(&str_val), Some("753659e7".to_string()));
}

#[test]
fn test_unquoted_uid_parsed_as_number() {
    // Demonstrates the bug: unquoted hex-like UIDs are parsed as numbers
    let input = "---\ntitle: Test\nuid: 753659e7\n---\nBody.";
    let doc = parse(input);

    let uid_val = doc.frontmatter.get("uid").expect("uid field");
    // serde_yaml parses this as a number, not a string
    assert!(
        uid_val.as_str().is_none(),
        "Unquoted 753659e7 should NOT parse as string (it's a YAML number)"
    );

    // But value_as_string can still extract it
    assert!(value_as_string(uid_val).is_some());
}

#[test]
fn test_serialize_strips_stray_control_chars() {
    // Regression test for the macOS Tauri multiwebview arrow-key bug
    // (tauri-apps/tauri#10194): a child webview's beforeinput/keyDown
    // path can insert the arrow key's legacy control code (Right =
    // U+001D GROUP SEPARATOR) into a plain input instead of just moving
    // the caret. The frontend guards this at `beforeinput`
    // (the control-char guard); this write-boundary strip
    // is the defense-in-depth backstop so a corrupted value can never
    // reach disk even if it slips past the DOM guard.
    let corrupted = format!("websites.{}", "\u{1D}".repeat(8));

    let mut fm = HashMap::new();
    fm.insert(
        "description".to_string(),
        serde_yaml::Value::String(corrupted),
    );

    let output = serialize(&fm, "Body.").expect("serialize");
    let doc = parse(&output);

    assert_eq!(
        doc.frontmatter.get("description").and_then(|v| v.as_str()),
        Some("websites."),
        "control chars must be stripped from the written value"
    );
}

/// THE anti-regression test for the "malformed frontmatter leaks verbatim"
/// bug (a vault's "Europe - A Prophecy.md"). Two YAML keys collapsed onto
/// one line (`uid: blk-europecover: "006.jpg"`) make serde_yaml fail. The
/// parser must (a) report the error, (b) keep the WHOLE document as `body`
/// (no data loss — the editor must still see and be able to repair the block),
/// and (c) record the block's byte range.
#[test]
fn test_parse_invalid_yaml_preserves_body_no_data_loss() {
    let input =
            "---\nchildren_style: grid\nseries: true\nweight: 10\nuid: blk-europecover: \"006.jpg\"\n---\n\n\ngh\n![[x.jpg]]\n";
    let doc = parse(input);

    assert!(
        doc.frontmatter.is_empty(),
        "malformed YAML yields no fields"
    );
    assert!(
        doc.frontmatter_error.is_some(),
        "the serde_yaml error must be surfaced, not swallowed"
    );
    // Range covers the delimited block; body is the WHOLE document (block NOT
    // trimmed) so the editor can still show/repair it and a re-serialize save
    // preserves the file.
    let (start, fm_end) = doc.frontmatter_range.expect("range on malformed block");
    assert_eq!(start, 0);
    assert_eq!(
        doc.body, input,
        "body must be the whole document — no data loss"
    );
    #[allow(clippy::string_slice)] // line-boundary offsets, char-aligned
    {
        assert!(
            input[0..fm_end].starts_with("---\n") && input[0..fm_end].ends_with("---\n"),
            "frontmatter_range must bound the `---...---\\n` block"
        );
    }
}

/// The build-facing render view excludes a failed block so malformed YAML
/// never leaks verbatim into published HTML.
#[test]
fn test_render_body_excludes_failed_block() {
    let input =
            "---\nchildren_style: grid\nseries: true\nweight: 10\nuid: blk-europecover: \"006.jpg\"\n---\n\n\ngh\n![[x.jpg]]\n";
    let doc = parse(input);

    let rendered = doc.render_body();
    assert!(
        !rendered.contains("---"),
        "delimiters must not leak: {rendered:?}"
    );
    assert!(
        !rendered.contains("uid:"),
        "raw YAML must not leak: {rendered:?}"
    );
    assert_eq!(
        rendered, "\n\ngh\n![[x.jpg]]\n",
        "render_body is exactly the content after the closing delimiter"
    );
}

/// On success (and no-frontmatter), render_body is a no-op equal to body.
#[test]
fn test_render_body_equals_body_on_success() {
    let ok = parse("---\ntitle: Hi\n---\nBody.");
    assert!(ok.frontmatter_error.is_none());
    assert_eq!(ok.render_body(), ok.body);
    assert_eq!(ok.render_body(), "Body.");

    let none = parse("No frontmatter here.");
    assert!(none.frontmatter_error.is_none());
    assert_eq!(none.render_body(), none.body);
}

#[test]
fn test_strip_control_chars_str_keeps_tab_lf_cr() {
    // TAB/LF/CR are legitimate whitespace and must survive the strip —
    // mirrors the frontend guard's CONTROL_RANGES exclusions.
    let input = "a\tb\nc\rd\u{00}\u{7f}\u{85}e";
    assert_eq!(strip_control_chars_str(input), "a\tb\nc\rde");
}

// ── Structural asset spans in frontmatter (2026-08-03) ───────────────────

use crate::resolve::md_extract::PathContainer;

fn fm_spans(src: &str) -> Vec<crate::resolve::md_extract::AssetPathSpan> {
    frontmatter_asset_spans(src)
}

#[test]
fn frontmatter_cover_bare() {
    let src = "---\ntitle: Hi\ncover: 關於/x.png\n---\n\nBody\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "關於/x.png");
    assert_eq!(s[0].path, "關於/x.png");
    assert_eq!(s[0].quote, None);
    assert_eq!(
        s[0].container,
        PathContainer::FrontmatterField { key: "cover".into() }
    );
    assert_eq!(&src[s[0].outer.clone()], "cover: 關於/x.png\n");
}

#[test]
fn frontmatter_cover_double_quoted() {
    let src = "---\ncover: \"my photo.png\"\n---\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "\"my photo.png\"");
    assert_eq!(s[0].path, "my photo.png");
    assert_eq!(s[0].quote, Some('"'));
}

#[test]
fn frontmatter_cover_single_quoted() {
    let src = "---\ncover: 'x.png'\n---\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "'x.png'");
    assert_eq!(s[0].path, "x.png");
    assert_eq!(s[0].quote, Some('\''));
}

#[test]
fn frontmatter_cover_with_pipe_attrs() {
    let src = "---\ncover: x.png|cover top\n---\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].path, "x.png");
    assert_eq!(s[0].attrs, "cover top");
}

#[test]
fn frontmatter_cover_with_trailing_comment() {
    let src = "---\ncover: x.png  # keep this\n---\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(
        &src[s[0].value.clone()],
        "x.png",
        "the span must stop before the ` #` comment"
    );
}

#[test]
fn frontmatter_wikilink_cover_path_matches_generic() {
    // `cover: '[[DSCF.jpeg]]'` must yield the same path the generic token
    // scanner yields for the same bytes, or the rename/delete edit ordering
    // in ref_scan resolves them differently.
    let src = "---\ncover: '[[DSCF.jpeg]]'\n---\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].path, "DSCF.jpeg");
    let generic = crate::resolve::md_extract::extract_md_references(src);
    assert_eq!(generic.len(), 1);
    assert_eq!(generic[0].text, "DSCF.jpeg");
}

#[test]
fn frontmatter_block_scalar_body_is_not_scanned() {
    let src = "---\ndescription: |\n  cover: not-a-field.png\n  more text\ncover: real.png\n---\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].path, "real.png");
}

#[test]
fn nested_cover_after_blank_line_is_found() {
    // Why frontmatter is scanned on the RAW source: this 4-space-indented
    // key after a blank line reads as an indented code block to
    // `inert_regions` and would be silently dropped.
    let src = "---\ncascade:\n\n    cover: nested.png\n---\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].path, "nested.png");
}

#[test]
fn frontmatter_logo_uses_schema_derived_field_set() {
    let src = "---\nlogo: brand.svg\nunrelated: other.png\n---\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "only schema FilePicker fields: {s:?}");
    assert_eq!(s[0].path, "brand.svg");
}

#[test]
fn frontmatter_flow_collection_is_skipped() {
    let src = "---\ncover: [a.png, b.png]\n---\n";
    assert!(fm_spans(src).is_empty());
}

#[test]
fn no_frontmatter_delimiters_yields_no_frontmatter_refs() {
    assert!(fm_spans("cover: x.png\n\nBody\n").is_empty());
    assert!(fm_spans("---\ncover: x.png\n").is_empty(), "unclosed block");
}

#[test]
fn crlf_frontmatter_spans_are_exact() {
    let src = "---\r\ncover: x.png\r\n---\r\n";
    let s = fm_spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "x.png");
    assert_eq!(&src[s[0].outer.clone()], "cover: x.png\r\n");
}

// ---------------------------------------------------------------------------
// frontmatter_span — the one splitter, both dialects
// ---------------------------------------------------------------------------

/// `(label, content, expected)` where `expected` is
/// `Some((kind, fields_text, body_text))` read straight off the span. Asserting
/// the TEXT rather than the offsets is what makes this readable and what makes
/// a CRLF byte-count slip visible.
#[test]
fn frontmatter_span_splits_both_dialects() {
    type Case = (&'static str, &'static str, Option<(FrontmatterKind, &'static str, &'static str)>);
    let cases: &[Case] = &[
        (
            "yaml",
            "---\ntitle: Hello\n---\nBody.\n",
            Some((FrontmatterKind::Yaml, "title: Hello\n", "Body.\n")),
        ),
        (
            "yaml, CRLF — offsets must include the \\r",
            "---\r\ntitle: Hello\r\n---\r\nBody.\r\n",
            Some((FrontmatterKind::Yaml, "title: Hello\r\n", "Body.\r\n")),
        ),
        (
            "yaml, empty block",
            "---\n---\nBody.\n",
            Some((FrontmatterKind::Yaml, "", "Body.\n")),
        ),
        (
            "yaml, closing delimiter ends the file",
            "---\ntitle: T\n---",
            Some((FrontmatterKind::Yaml, "title: T\n", "")),
        ),
        (
            "yaml, BOM before the opening delimiter",
            "\u{feff}---\ntitle: T\n---\nBody.\n",
            Some((FrontmatterKind::Yaml, "title: T\n", "Body.\n")),
        ),
        (
            "simplified",
            "nav\ntitle: Hi\n---\n\n# Body\n",
            Some((FrontmatterKind::Simplified, "nav\ntitle: Hi\n", "\n# Body\n")),
        ),
        (
            "simplified, CRLF",
            "nav\r\ntitle: Hi\r\n---\r\n\r\n# Body\r\n",
            Some((FrontmatterKind::Simplified, "nav\r\ntitle: Hi\r\n", "\r\n# Body\r\n")),
        ),
        (
            // A BOM used to fail `is_frontmatter_field_line` outright (it is not
            // a lowercase initial), so a BOM'd simplified file had no frontmatter.
            "simplified, BOM before the first field",
            "\u{feff}nav\ntitle: Hi\n---\nBody\n",
            Some((FrontmatterKind::Simplified, "nav\ntitle: Hi\n", "Body\n")),
        ),
        (
            "simplified, blank lines inside the prefix",
            "nav\n\ntitle: Hi\n---\nBody\n",
            Some((FrontmatterKind::Simplified, "nav\n\ntitle: Hi\n", "Body\n")),
        ),
        // --- the bail-outs, each of which is the SAFE answer ---
        // `----` is a thematic break. `parse` used to read this as a block,
        // fail to deserialize `prose` as a mapping, and `render_body()` then
        // dropped everything above the `---`.
        ("four dashes are a thematic break", "----\nprose\n---\nmore\n", None),
        ("`---yaml` is not an opening delimiter", "---yaml\ntitle: T\n---\nBody\n", None),
        // Three spaces is a legal CommonMark thematic break. Accepting it would
        // re-open that earlier bug one notch over: uid stamping writes its answer back
        // to the author's file, so this would splice `uid:` into their prose.
        ("an indented opening delimiter is a thematic break", "   ---\nprose\n---\nmore\n", None),
        ("a leading blank line matches neither dialect", "\n---\ntitle: T\n---\nBody\n", None),
        ("unclosed yaml block", "---\ntitle: T\nBody\n", None),
        ("setext heading", "Introduction\n---\n\nText.\n", None),
        ("a sentence with a colon", "Note: this matters\n\n---\n", None),
        ("a bare URL above a setext underline", "https://example.com/x\n---\n\nText.\n", None),
        ("a thematic break after a closed fence", "# Notes\n\n```sh\nmoss build\n```\n\n---\n\n## 0.1\n", None),
        ("no frontmatter at all", "# Just content\n\nNo frontmatter here.\n", None),
    ];

    for (label, content, expected) in cases {
        let got = frontmatter_span(content).map(|span| {
            (span.kind, &content[span.fields.clone()], &content[span.body..])
        });
        assert_eq!(got, *expected, "{label}");
    }
}

/// The span PARTITIONS the document: everything outside `fields` and `body` is
/// delimiter bytes, and concatenating the three pieces reproduces the input
/// byte-for-byte. This is what lets every caller splice rather than re-emit.
#[test]
fn frontmatter_span_partitions_the_document_byte_for_byte() {
    let corpus = [
        "---\n# comment\ntitle: 'Ada'   # note\ntags:\n  - a\n---\nBody **here**.\n",
        "---\r\ntitle: T\r\n---\r\nBody\r\n",
        "nav\ntitle: Hi\n---\n\n# Body\n",
        "nav\r\ntitle: Hi\r\n---\r\n\r\n# Body\r\n",
        "---\n---\n",
        "\u{feff}---\ntitle: T\n---\nBody\n",
    ];
    for content in corpus {
        let span = frontmatter_span(content).expect("frontmatter");
        let rebuilt = format!(
            "{}{}{}{}",
            &content[..span.fields.start],
            &content[span.fields.clone()],
            &content[span.fields.end..span.body],
            &content[span.body..],
        );
        assert_eq!(rebuilt, content, "span must partition {content:?}");
        // The delimiter slice really is delimiters, not stray content.
        assert!(
            content[span.fields.end..span.body].trim() == "---",
            "closing slice must be the delimiter line: {:?}",
            &content[span.fields.end..span.body]
        );
    }
}

/// `parse` no longer swallows the top of a document that merely opens with a
/// thematic break. It used to: `----` passed `starts_with("---")`, `prose`
/// failed to deserialize as a mapping, and `render_body()` returned everything
/// after the `---`.
#[test]
fn parse_does_not_claim_a_thematic_break_as_frontmatter() {
    let doc = "----\nA real opening paragraph.\n\n---\n\nMore prose.\n";
    let parsed = parse(doc);
    assert!(parsed.frontmatter_range.is_none());
    assert!(parsed.frontmatter_error.is_none());
    assert_eq!(parsed.body, doc);
    assert_eq!(parsed.render_body(), doc);
}

/// `frontmatter_map` is the untyped read for EITHER dialect; `parse` answers
/// the YAML one only. A simplified block used to come back empty from every
/// caller that reached for `parse` — the file tree's date and `home:` probe
/// among them.
#[test]
fn frontmatter_map_reads_both_dialects() {
    let yaml = frontmatter_map("---\ndate: 2025-11-15\nhome: true\n---\nbody\n");
    let simplified = frontmatter_map("date: 2025-11-15\nhome\ntitle: Hi\n---\nbody\n");
    for (label, fm) in [("yaml", &yaml), ("simplified", &simplified)] {
        assert_eq!(fm.get("date").and_then(|v| v.as_str()), Some("2025-11-15"), "{label}");
        assert_eq!(fm.get("home").and_then(|v| v.as_bool()), Some(true), "{label}");
    }
    assert_eq!(simplified.get("title").and_then(|v| v.as_str()), Some("Hi"));
    assert!(parse("date: 2025-11-15\nhome\n---\nbody\n").frontmatter.is_empty());
}

mod edit_fields_tests {
    use super::super::*;
    use serde_yaml::Value;

    fn set(key: &str, value: &str) -> FieldEdit {
        FieldEdit::Set { key: key.into(), value: Value::String(value.into()) }
    }
    fn remove(key: &str) -> FieldEdit {
        FieldEdit::Remove { key: key.into() }
    }

    /// Comments, mixed quoting, a list, a block scalar and an order no
    /// serializer would choose.
    const PAGE: &str = "---\n# about this photo\ntitle: \"Harbour: Dusk\"\nweight: 22\ntags:\n  - road\n  - mountain\nplace: 'Port Ellen, Islay'  # town\nnote: |\n  first\n  second\npier_no: \"4 of 9\"\n---\n\n::: {.eyebrow}\nPier 4\n:::\n";

    fn set_child(value: Option<&[&str]>) -> FieldEdit {
        FieldEdit::SetChild {
            parent: "cascade".into(),
            key: "syndicate".into(),
            value: value.map(|v| Value::Sequence(v.iter().map(|s| Value::String(s.to_string())).collect())),
        }
    }

    #[test]
    fn a_child_is_added_and_its_siblings_and_comments_stay_as_written() {
        let page = "---\ntitle: A\ncascade:\n  # the zone\n  timezone: \"Asia/Tokyo\"  # kept\n  nav: false\n---\nBody\n";
        assert_eq!(
            edit_fields(page, &[set_child(Some(&["bluesky"]))]).unwrap(),
            "---\ntitle: A\ncascade:\n  # the zone\n  timezone: \"Asia/Tokyo\"  # kept\n  nav: false\n  syndicate:\n    - bluesky\n---\nBody\n"
        );
    }

    #[test]
    fn a_child_is_replaced_at_the_mappings_own_indent() {
        let page = "---\ncascade:\n    syndicate:\n      - email\n    nav: false\ntitle: A\n---\n";
        assert_eq!(
            edit_fields(page, &[set_child(Some(&["email", "bluesky"]))]).unwrap(),
            "---\ncascade:\n    syndicate:\n      - email\n      - bluesky\n    nav: false\ntitle: A\n---\n"
        );
    }

    #[test]
    fn removing_a_child_keeps_the_others_and_removing_the_last_removes_the_parent() {
        let two = "---\ncascade:\n  nav: false\n  syndicate:\n    - email\ntitle: A\n---\n";
        assert_eq!(edit_fields(two, &[set_child(None)]).unwrap(), "---\ncascade:\n  nav: false\ntitle: A\n---\n");
        let one = "---\n# defaults\ncascade:\n  syndicate:\n    - email\ntitle: A\n---\n";
        assert_eq!(edit_fields(one, &[set_child(None)]).unwrap(), "---\ntitle: A\n---\n");
    }

    #[test]
    fn an_absent_parent_is_added_and_an_inline_one_becomes_a_block() {
        assert_eq!(
            edit_fields("---\ntitle: A\n---\n", &[set_child(Some(&["bluesky"]))]).unwrap(),
            "---\ntitle: A\ncascade:\n  syndicate:\n    - bluesky\n---\n"
        );
        assert_eq!(
            edit_fields("Body\n", &[set_child(Some(&["bluesky"]))]).unwrap(),
            "---\ncascade:\n  syndicate:\n    - bluesky\n---\nBody\n"
        );
        let out = edit_fields("---\ncascade: {nav: false}\ntitle: A\n---\n", &[set_child(Some(&["bluesky"]))]).unwrap();
        assert_eq!(out, "---\ncascade:\n  nav: false\n  syndicate:\n    - bluesky\ntitle: A\n---\n");
    }

    #[test]
    fn a_child_edit_on_a_field_that_holds_no_keys_is_refused_and_an_unchanged_one_writes_nothing() {
        assert!(edit_fields("---\ncascade: x\n---\n", &[set_child(Some(&["bluesky"]))]).is_err());
        let page = "---\ncascade:\n  syndicate: [bluesky]  # flow stays\n---\n";
        assert_eq!(edit_fields(page, &[set_child(Some(&["bluesky"]))]).unwrap(), page);
    }

    #[test]
    fn a_new_key_is_one_line_at_the_end_and_nothing_else_moves() {
        let out = edit_fields(PAGE, &[set("stage", "Pier 4")]).unwrap();
        assert_eq!(out, PAGE.replacen("pier_no: \"4 of 9\"\n", "pier_no: \"4 of 9\"\nstage: Pier 4\n", 1));
    }

    #[test]
    fn removing_a_key_takes_its_value_lines_and_leaves_its_neighbours() {
        let out = edit_fields(PAGE, &[remove("tags"), remove("note"), remove("absent")]).unwrap();
        assert_eq!(out, PAGE.replacen("tags:\n  - road\n  - mountain\n", "", 1).replacen("note: |\n  first\n  second\n", "", 1));
    }

    #[test]
    fn setting_a_one_line_value_keeps_its_comment_and_quotes() {
        let out = edit_fields(PAGE, &[set("place", "Port Ellen")]).unwrap();
        assert!(out.contains("\nplace: 'Port Ellen'  # town\n"), "{out}");
        assert_eq!(out.len(), PAGE.len() - ", Islay".len());
    }

    #[test]
    fn a_changed_value_keeps_the_quotes_it_had() {
        let cases = [
            ("\"2026-12-01\"", "2026-12-18", "\"2026-12-18\""),
            ("'2026-12-01'", "2026-12-18", "'2026-12-18'"),
            ("2026-12-01", "2026-12-18", "2026-12-18"),
            ("'a'", "it's", "'it''s'"),
            ("'a'", "two\nlines", "\"two\\nlines\""),
            ("'a'", "", "''"),
            ("''", "a", "a"),
            ("\"\"", "a", "a"),
        ];
        for (old, new, written) in cases {
            let out = edit_fields(&format!("---\n截止日期: {old}\n---\n"), &[set("截止日期", new)]).unwrap();
            assert_eq!(out, format!("---\n截止日期: {written}\n---\n"));
        }
        let number = FieldEdit::Set { key: "n".into(), value: serde_yaml::from_str("7").unwrap() };
        assert_eq!(edit_fields("---\nn: '6'\n---\n", &[number]).unwrap(), "---\nn: 7\n---\n");
    }

    #[test]
    fn an_unchanged_value_keeps_its_quoting() {
        assert_eq!(edit_fields(PAGE, &[set("pier_no", "4 of 9")]).unwrap(), PAGE);
    }

    #[test]
    fn text_yaml_would_read_as_something_else_is_quoted() {
        let out = edit_fields("---\ntitle: a\n---\n", &[set("year", "1927"), set("flag", "yes: no"), set("x", "true")]).unwrap();
        assert_eq!(out, "---\ntitle: a\nflag: \"yes: no\"\nx: \"true\"\nyear: \"1927\"\n---\n");
        let fm = parse(&out).frontmatter;
        assert_eq!(fm["year"], Value::String("1927".into()));
    }

    #[test]
    fn crlf_files_stay_crlf() {
        let out = edit_fields("---\r\ntitle: a\r\n---\r\nbody\r\n", &[set("stage", "b")]).unwrap();
        assert_eq!(out, "---\r\ntitle: a\r\nstage: b\r\n---\r\nbody\r\n");
    }

    #[test]
    fn a_page_without_frontmatter_gets_a_block() {
        assert_eq!(edit_fields("# Hi\n", &[set("stage", "b")]).unwrap(), "---\nstage: b\n---\n# Hi\n");
        assert_eq!(edit_fields("# Hi\n", &[remove("stage")]).unwrap(), "# Hi\n");
    }

    #[test]
    fn setting_a_multi_line_entry_rewrites_only_its_lines() {
        let out = edit_fields(PAGE, &[set("note", "one line")]).unwrap();
        assert_eq!(out, PAGE.replacen("note: |\n  first\n  second\n", "note: one line\n", 1));
    }

    #[test]
    fn a_list_is_written_as_a_block_list() {
        let tags = Value::Sequence(vec![Value::String("road".into()), Value::String("2024".into())]);
        let out = edit_fields(PAGE, &[FieldEdit::Set { key: "tags".into(), value: tags }]).unwrap();
        assert_eq!(out, PAGE.replacen("  - mountain\n", "  - \"2024\"\n", 1));
    }

    #[test]
    fn a_map_value_is_refused() {
        let map = serde_yaml::from_str::<Value>("a: 1").unwrap();
        assert!(edit_fields(PAGE, &[FieldEdit::Set { key: "x".into(), value: map }]).is_err());
    }

    #[test]
    fn removing_a_key_takes_the_comment_right_above_it() {
        let page = "---\n# kept: it is above a blank line\n\n# about weight\nweight: 22\ntitle: x\n---\n";
        assert_eq!(edit_fields(page, &[remove("weight")]).unwrap(), "---\n# kept: it is above a blank line\n\ntitle: x\n---\n");
    }

    #[test]
    fn new_keys_are_appended_in_key_order() {
        let out = edit_fields("---\nt: 1\n---\n", &[set("b", "2"), set("a", "1")]).unwrap();
        assert_eq!(out, "---\nt: 1\na: \"1\"\nb: \"2\"\n---\n");
    }

    #[test]
    fn a_number_written_as_a_float_is_the_same_whole_number() {
        let fields = HashMap::from([("ratio".to_string(), Value::Number(1.into()))]);
        assert_eq!(set_fields("---\nratio: 1.0\n---\n", &fields, &[]).unwrap(), "---\nratio: 1.0\n---\n");
    }

    #[test]
    fn a_key_with_only_a_comment_after_it_is_set_on_its_own_line() {
        let out = edit_fields("---\nkey: # note\nt: 1\n---\n", &[set("key", "v")]).unwrap();
        assert_eq!(out, "---\nkey: v\nt: 1\n---\n");
    }

    #[test]
    fn set_fields_removes_what_the_new_fields_lack() {
        let fields = HashMap::from([("title".to_string(), Value::String("Harbour: Dusk".into()))]);
        assert_eq!(set_fields("---\ntitle: \"Harbour: Dusk\"\nold: 1\n---\nbody\n", &fields, &[]).unwrap(), "---\ntitle: \"Harbour: Dusk\"\n---\nbody\n");
    }

    #[test]
    fn a_key_written_twice_is_refused() {
        assert!(edit_fields("---\na: 1\na: 2\n---\n", &[set("b", "x")]).is_err());
    }

    #[test]
    fn simplified_frontmatter_is_refused() {
        assert!(edit_fields("title: a\n---\nbody\n", &[set("b", "x")]).is_err());
    }

    #[test]
    fn removing_an_anchor_an_alias_still_uses_is_refused() {
        let page = "---\nbase: &b hello\nother: *b\n---\n";
        assert!(edit_fields(page, &[remove("base")]).is_err());
    }
}

#[test]
fn get_present_treats_blank_as_absent() {
    let fm = frontmatter_map("---\nfilled: x\nnull_val:\nempty: \"\"\nspaces: \"  \"\nzero: 0\n---\n");
    assert!(get_present(&fm, "filled").is_some());
    assert!(get_present(&fm, "zero").is_some());
    for key in ["null_val", "empty", "spaces", "missing"] {
        assert!(get_present(&fm, key).is_none(), "{key}");
    }
}

#[test]
fn edit_fields_finds_a_quoted_key_that_holds_colon_space() {
    let content = "---\nfoo: 1\n\"foo: bar\": x\n---\nBody";
    let out = edit_fields(content, &[FieldEdit::Set { key: "foo: bar".into(), value: "y".into() }]).unwrap();
    assert_eq!(out, "---\nfoo: 1\n\"foo: bar\": y\n---\nBody");
}

#[test]
fn edit_fields_decodes_a_quoted_key_as_yaml_does() {
    let content = "---\nu0066oo: 1\n\"\\u0066oo\": 2\n---\n";
    let out = edit_fields(content, &[FieldEdit::Set { key: "foo".into(), value: 3.into() }]).unwrap();
    assert_eq!(out, "---\nu0066oo: 1\n\"\\u0066oo\": 3\n---\n");
}
