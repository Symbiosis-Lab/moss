use super::*;

#[test]
fn no_shortcodes_round_trips_input() {
    let md = "# Heading\n\npara with [link](u).\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.markdown_with_placeholders, md);
    assert!(result.extracted.is_empty());
}

#[test]
fn extracts_subscribe_block_with_placeholder_and_button_attrs() {
    let md = r#":::subscribe {placeholder="you@domain.com" button="Sign me up"}
:::
"#;
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Form(args) => {
            assert_eq!(args.placeholder(), Some("you@domain.com"));
            assert_eq!(args.button.as_deref(), Some("Sign me up"));
        }
        other => panic!("expected Subscribe, got {other:?}"),
    }
    assert!(result
        .markdown_with_placeholders
        .contains(&placeholder_for(&result.nonce, 0)));
    assert!(!result.markdown_with_placeholders.contains(":::subscribe"));
}

#[test]
fn extracts_subscribe_block_with_only_placeholder_attr() {
    let md = r#":::subscribe {placeholder="hi@example.com"}
:::
"#;
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Form(args) => {
            assert_eq!(args.placeholder(), Some("hi@example.com"));
            assert!(args.button.is_none());
        }
        other => panic!("expected Subscribe, got {other:?}"),
    }
}

#[test]
fn extracts_subscribe_block_with_no_args() {
    let md = ":::subscribe\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Form(args) => {
            assert!(args.placeholder().is_none());
            assert!(args.button.is_none());
        }
        other => panic!("expected Subscribe, got {other:?}"),
    }
}

#[test]
fn extracts_subscribe_block_with_multi_line_attrs() {
    let md = r#":::subscribe {
  placeholder="you@domain.com"
  button="Request access"
}
:::
"#;
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Form(args) => {
            assert_eq!(args.placeholder(), Some("you@domain.com"));
            assert_eq!(args.button.as_deref(), Some("Request access"));
        }
        other => panic!("expected Subscribe, got {other:?}"),
    }
}

#[test]
fn subscribe_legacy_body_keys_no_longer_parsed() {
    // The pre-grammar form `description: ...` / `button: ...` body
    // lines are no longer recognized. moss-releases content is
    // rewritten in Step 3; this test pins the post-cut behavior.
    let md = ":::subscribe\ndescription: Get updates\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Form(args) => {
            assert!(
                args.placeholder().is_none(),
                "old description body must not populate placeholder"
            );
            assert!(args.button.is_none());
        }
        other => panic!("expected Subscribe, got {other:?}"),
    }
}

#[test]
fn subscribe_takes_questions_in_the_form_grammar() {
    let md = ":::subscribe {button=\"訂閱\"}\n- 如何稱呼您 *\n- 電子郵件 * {type=email}\n- 從何處得知 *\n  - [ ] 朋友\n  - [ ] 其他\n    - 從哪裡\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Form(args) => {
            let names: Vec<_> = args.fields.iter().map(|f| f.name.as_str()).collect();
            assert_eq!(names, ["如何稱呼您", "電子郵件", "從何處得知"]);
            assert_eq!(args.button.as_deref(), Some("訂閱"));
        }
        other => panic!("expected Subscribe, got {other:?}"),
    }
}

#[test]
fn subscribe_inside_code_fence_is_not_extracted() {
    // Adversarial: `:::subscribe` inside a fenced code block is just
    // documentation text. The extractor must not treat it as a
    // shortcode.
    let md = "```\n:::subscribe\ndescription: doc\n:::\n```\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty());
    assert!(result.markdown_with_placeholders.contains(":::subscribe"));
}

#[test]
fn subscribe_inside_tilde_fence_is_not_extracted() {
    let md = "~~~\n:::subscribe\n:::\n~~~\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty());
}

#[test]
fn unclosed_subscribe_block_emits_verbatim() {
    // Unclosed: emit source verbatim so the author sees the typo.
    let md = ":::subscribe\nbutton: Go\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty());
    assert!(result.markdown_with_placeholders.contains(":::subscribe"));
}

#[test]
fn extracts_hero_block_with_body_image_typed() {
    // Step 2: :::hero is now a typed variant. The extractor consumes
    // it and produces Shortcode::Hero with the body-image fallback
    // populating args.image when no `image=` attribute is present.
    let md = ":::hero\n![[bg.jpg]]\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => match &args.image {
            Some(Url::Unresolved(s)) => assert_eq!(s, "bg.jpg"),
            _ => panic!("expected Unresolved bg.jpg"),
        },
        _ => panic!("expected Hero"),
    }
    // The literal `:::hero` should be replaced by a sentinel.
    assert!(!result.markdown_with_placeholders.contains(":::hero"));
}

#[test]
fn extracts_multiple_subscribes_with_increasing_indices() {
    let md = ":::subscribe\ndescription: a\n:::\n\nsome text\n\n:::subscribe\nbutton: b\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 2);
    assert_eq!(result.extracted[0].index, 0);
    assert_eq!(result.extracted[1].index, 1);
    assert!(result
        .markdown_with_placeholders
        .contains(&placeholder_for(&result.nonce, 0)));
    assert!(result
        .markdown_with_placeholders
        .contains(&placeholder_for(&result.nonce, 1)));
}

#[test]
fn extract_uses_content_derived_nonce() {
    // The nonce is deterministic per input — calling extract_shortcodes
    // twice on the same input produces the same nonce.
    let md = ":::subscribe\n:::\n";
    let r1 = extract_shortcodes(md);
    let r2 = extract_shortcodes(md);
    assert_eq!(r1.nonce, r2.nonce);
    // Different inputs produce different nonces (with overwhelming
    // probability — collision impossible to exhibit here).
    let r3 = extract_shortcodes(":::subscribe\ndescription: x\n:::\n");
    assert_ne!(r1.nonce, r3.nonce);
}

#[test]
fn nonce_makes_authored_collision_inert() {
    // If an author writes a literal placeholder-shape comment, my
    // nonce will differ from theirs, so the substitution leaves
    // their text alone.
    let md = ":::subscribe\n:::\n\nLook: <!--MOSS_SC_00000000_0-->\n";
    let result = extract_shortcodes(md);
    // The author's comment survives because the embedded nonce
    // differs from the computed one (probability of collision = 1/2^32).
    assert_ne!(result.nonce, "00000000");
    assert!(result
        .markdown_with_placeholders
        .contains("MOSS_SC_00000000_0"));
}

#[test]
fn parse_shortcode_opener_recognizes_simple_name() {
    assert_eq!(
        parse_shortcode_opener(":::subscribe"),
        Some(("subscribe", ""))
    );
}

#[test]
fn parse_shortcode_opener_extracts_args() {
    assert_eq!(
        parse_shortcode_opener(":::grid 3 1:2:1"),
        Some(("grid", "3 1:2:1"))
    );
}

#[test]
fn parse_shortcode_opener_recognizes_quadruple_colon() {
    // ::::buttons is the standard way to nest a shortcode inside
    // a :::grid cell.
    assert_eq!(
        parse_shortcode_opener("::::buttons"),
        Some(("buttons", ""))
    );
}

#[test]
fn parse_shortcode_opener_rejects_two_colons() {
    // Two colons is not a fence.
    assert!(parse_shortcode_opener("::name").is_none());
}

#[test]
fn extracts_quadruple_colon_buttons() {
    // ::::buttons inside hypothetical grid context. We just test the
    // extractor in isolation; grid integration lands in Task 11.
    let md = "::::buttons\n[Tickets](go/)\n::::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert_eq!(args.items.len(), 1);
            assert_eq!(args.items[0].text, "Tickets");
        }
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn extracts_grid_with_nested_buttons_via_arity() {
    // A common site pattern: `::::buttons` (4-colon) nested inside `:::grid`
    // (3-colon). The inner `::::buttons` extracts into a typed
    // `Block::Shortcode(Buttons)` inside the cell at parse time (via the recursive `super::parser::parse` call
    // in `parse_cell_to_blocks`), not at render time.
    let md = ":::grid 2\n::::buttons\n[Tickets](go/)\n::::\n+++\nfooter cell\n:::\n";
    let result = extract_shortcodes(md);
    // A HIGHER-arity inner is supported nesting — the warning
    // must stay silent here.
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.columns, 2);
            assert_eq!(grid.cells.len(), 2);
            // First cell now carries a typed Shortcode::Buttons block.
            let has_typed_buttons = grid.cells[0].iter().any(|b| {
                matches!(
                    b,
                    Block::Shortcode(Shortcode::Buttons(args)) if args.items.len() == 1
                        && args.items[0].text == "Tickets"
                )
            });
            assert!(
                has_typed_buttons,
                "expected typed Buttons in cell[0]; got {:?}",
                grid.cells[0]
            );
            // Second cell is the footer paragraph.
            let has_footer_para = grid.cells[1].iter().any(|b| {
                matches!(
                    b,
                    Block::Paragraph(inlines) if inlines.iter().any(|i| matches!(
                        i,
                        super::super::node::Inline::Text(t) if t.contains("footer cell")
                    ))
                )
            });
            assert!(
                has_footer_para,
                "expected footer paragraph in cell[1]; got {:?}",
                grid.cells[1]
            );
        }
        other => panic!("expected Grid, got {other:?}"),
    }
    // The literal ::: markers don't survive verbatim — they're in the
    // typed Grid's body now.
    assert!(!result.markdown_with_placeholders.contains(":::grid 2"));
}

#[test]
fn a_closer_of_another_length_still_closes_the_block() {
    // Colon count is decoration: the first `:::` ends `::::buttons`, and the
    // `::::` after it has nothing left to close.
    let md = "::::buttons\n[t](u)\n:::\n[t2](u2)\n::::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => assert_eq!(args.items.len(), 1),
        _ => panic!("expected Buttons"),
    }
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].contains("line 5"), "{:?}", result.warnings);
}

// ---- Buttons (Phase B Task 8) ----

#[test]
fn extracts_buttons_block_with_one_link() {
    let md = ":::buttons\n[Documentation](docs/)\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert!(args.classes.is_empty());
            assert_eq!(args.items.len(), 1);
            assert_eq!(args.items[0].text, "Documentation");
            match &args.items[0].url {
                Url::Unresolved(s) => assert_eq!(s, "docs/"),
                _ => panic!("expected Unresolved"),
            }
        }
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn extracts_buttons_block_with_multiple_links() {
    let md = ":::buttons\n[Docs](docs/)\n[GitHub](https://github.com)\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert_eq!(args.items.len(), 2);
            assert_eq!(args.items[0].text, "Docs");
            assert_eq!(args.items[1].text, "GitHub");
        }
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn extracts_buttons_block_with_class_attrs() {
    let md = ":::buttons {.primary .large}\n[Go](go/)\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert_eq!(args.classes, "primary large");
            assert_eq!(args.items.len(), 1);
        }
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn extracts_buttons_with_moss_resolved_url_intact() {
    // The upstream resolve pipeline rewrites internal links to
    // moss-resolved:foo.md before the AST sees them. The extractor
    // must preserve the prefix verbatim — visit_urls_mut classifies it.
    let md = ":::buttons\n[Docs](moss-resolved:docs/index.md)\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => match &args.items[0].url {
            Url::Unresolved(s) => assert_eq!(s, "moss-resolved:docs/index.md"),
            _ => panic!("expected Unresolved"),
        },
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn buttons_skips_non_link_lines() {
    // Non-link lines (commentary, blank lines) are silently skipped
    // — matches the legacy rewriter behavior.
    let md = ":::buttons\nNot a link, just text.\n[Real](real/)\n\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert_eq!(args.items.len(), 1);
            assert_eq!(args.items[0].text, "Real");
        }
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn buttons_inside_code_fence_is_not_extracted() {
    let md = "```\n:::buttons\n[t](u)\n:::\n```\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty());
}

#[test]
fn extract_markdown_link_rejects_text_with_close_bracket() {
    // Pinning test (code-review P2): the parser uses find(']') for the
    // first close-bracket. A link text containing ']' silently fails
    // to parse and the line is skipped (silently — matches legacy
    // shortcode.rs::extract_markdown_link). If/when this is relaxed,
    // this test fails and the change is deliberate.
    let md = ":::buttons\n[a]b](u)\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => assert!(args.items.is_empty()),
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn extract_markdown_link_requires_trailing_paren() {
    // Pinning test: trailing content after `)` causes the link to be
    // rejected (matches legacy behavior).
    let md = ":::buttons\n[t](u) <!-- trailing -->\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => assert!(args.items.is_empty()),
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn close_fence_with_trailing_whitespace_is_recognized() {
    // Whitespace after the colons is allowed (matches legacy
    // parse_fence_close at shortcode.rs:857).
    let md = ":::subscribe\nbutton: x\n:::   \n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
}

#[test]
fn is_close_fence_handles_multibyte_utf8_lines() {
    // Regression test for the moss-releases panic at byte index 3
    // (inside `申`) of `[申请测试版](#青苔正在封闭测试)`. The buggy
    // `split_at(arity)` was byte-indexed; this line happens to be
    // longer than 3 bytes but the first 3 bytes land mid-character
    // because `[` (1 byte) + `申` (3 bytes, bytes 1..4). Char-based
    // iteration sidesteps the issue.
    assert!(!is_close_fence("[申请测试版](#青苔正在封闭测试)"));
    // CJK lines that would have panicked the old split_at variant.
    assert!(!is_close_fence("中文内容"));
    assert!(!is_close_fence("日本語"));
    // Truly closing lines still match.
    assert!(is_close_fence(":::"));
    assert!(is_close_fence("::::::"));
    assert!(!is_close_fence("::"));
    assert!(!is_close_fence("::: extra"));
}

#[test]
fn extract_shortcodes_handles_buttons_with_cjk_link_text() {
    // End-to-end regression for the moss-releases site bug: a
    // :::buttons block containing a markdown link with CJK text
    // and a CJK URL anchor. The extractor must not panic, must
    // extract the buttons block, and must capture both items.
    let md = ":::buttons\n[申请测试版](#青苔正在封闭测试)\n[文档](docs/)\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert_eq!(args.items.len(), 2);
            assert_eq!(args.items[0].text, "申请测试版");
            match &args.items[0].url {
                Url::Unresolved(s) => assert_eq!(s, "#青苔正在封闭测试"),
                _ => panic!("expected Unresolved"),
            }
            assert_eq!(args.items[1].text, "文档");
        }
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn extract_shortcodes_does_not_panic_on_arbitrary_cjk_content() {
    // Smoke test against the shape that triggered the moss-releases
    // panic: a document with mixed CJK content INCLUDING lines that
    // start with multi-byte characters but happen to have byte
    // length ≥ arity. None of these are close-fence candidates;
    // the extractor must scan past them without panic.
    let md = "# 标题\n\n中文段落，混合 English 单词。\n\n:::buttons\n[申请测试版](#锚点)\n:::\n\n## 二级标题\n\n更多内容。\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
}

#[test]
fn close_fence_with_trailing_text_is_not_recognized() {
    // P1 #2 fix: `::: more text` does NOT close the block. Without
    // this match against legacy semantics, an author who pasted text
    // after the closer would see different behavior between the
    // typed-AST path and the legacy grid parser. Using buttons here
    // because subscribe under the unified grammar reads attrs only.
    let md = ":::buttons\n[a](u)\n::: more text\n[b](v)\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    // Both links should be in the buttons body — the first `:::` is
    // body content; the second `:::` is the closer.
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert_eq!(args.items.len(), 2);
            assert_eq!(args.items[0].text, "a");
            assert_eq!(args.items[1].text, "b");
        }
        _ => panic!("expected Buttons"),
    }
}

// ---- Gallery (Phase B Task 9) ----

#[test]
fn extracts_gallery_with_bare_paths() {
    let md = ":::gallery\nphoto1.jpg\nphoto2.png\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => {
            assert!(args.columns.is_none());
            assert_eq!(args.items.len(), 2);
            assert_eq!(args.items[0].alt, "");
            match &args.items[0].src {
                Url::Unresolved(s) => assert_eq!(s, "photo1.jpg"),
                _ => panic!("expected Unresolved"),
            }
        }
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn extracts_gallery_with_columns_arg() {
    let md = ":::gallery 4\na.jpg\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => assert_eq!(args.columns, Some(4)),
        _ => panic!("expected Gallery"),
    }
    assert!(result.warnings.is_empty(), "positional form should not warn: {:?}", result.warnings);
}

// ---- Gallery `rows` ----

#[test]
fn gallery_rows_positional_sets_rows_without_columns() {
    let md = ":::gallery rows\na.jpg\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(g) => {
            assert!(g.rows);
            assert_eq!(g.columns, None);
        }
        other => panic!("expected Gallery, got {other:?}"),
    }
    assert!(result.warnings.is_empty(), "rows alone should not warn: {:?}", result.warnings);
}

#[test]
fn gallery_rows_with_a_count_warns_and_ignores_the_count() {
    let md = ":::gallery rows 3\na.jpg\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(g) => {
            assert!(g.rows);
            assert_eq!(g.columns, None, "the count is ignored with rows");
        }
        other => panic!("expected Gallery, got {other:?}"),
    }
    assert!(
        result.warnings.iter().any(|w| w.contains("rows") && w.contains("column count")),
        "expected a rows/count warning, got {:?}",
        result.warnings
    );
}

// ---- Gallery `per-line` (renamed from `cols`) ----

#[test]
fn gallery_per_line_attr_sets_columns() {
    let md = ":::gallery {per-line=3}\na.jpg\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(g) => assert_eq!(g.columns, Some(3)),
        other => panic!("expected Gallery, got {other:?}"),
    }
    assert!(result.warnings.is_empty(), "per-line= should not warn: {:?}", result.warnings);
}

#[test]
fn gallery_cols_alias_still_sets_columns_and_warns() {
    let md = ":::gallery {cols=3}\na.jpg\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(g) => assert_eq!(g.columns, Some(3)),
        other => panic!("expected Gallery, got {other:?}"),
    }
    assert!(
        result.advisories.iter().any(|w| w.contains("cols=") && w.contains("per-line=")),
        "expected a cols= deprecation warning, got {:?}",
        result.advisories
    );
    assert!(!result.warnings.iter().any(|w| w.contains("cols=")), "a working alias is not a problem: {:?}", result.warnings);
}

#[test]
fn gallery_per_line_wins_over_cols_but_cols_still_warns() {
    let md = ":::gallery {cols=2 per-line=5}\na.jpg\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(g) => assert_eq!(g.columns, Some(5), "per-line wins"),
        other => panic!("expected Gallery, got {other:?}"),
    }
    assert!(
        result.advisories.iter().any(|w| w.contains("cols=") && w.contains("per-line=")),
        "cols= was still written, so it should still warn: {:?}",
        result.advisories
    );
    assert!(!result.warnings.iter().any(|w| w.contains("cols=")), "a working alias is not a problem: {:?}", result.warnings);
}

#[test]
fn extracts_gallery_with_classes() {
    let md = ":::gallery 3 {.showcase}\na.jpg\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => {
            assert_eq!(args.columns, Some(3));
            assert_eq!(args.classes, "showcase");
        }
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn extracts_gallery_with_markdown_image_syntax() {
    let md = ":::gallery\n![A photo](photo.jpg)\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => {
            assert_eq!(args.items[0].alt, "A photo");
            match &args.items[0].src {
                Url::Unresolved(s) => assert_eq!(s, "photo.jpg"),
                _ => panic!("expected Unresolved"),
            }
        }
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn gallery_alt_only_pipe_is_stripped_from_the_alt_text() {
    let md = ":::gallery\n![A lake at dusk|](p.jpg)\n![A plain alt](q.jpg)\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => {
            assert_eq!(args.items[0].alt, "A lake at dusk");
            assert!(args.items[0].alt_only);
            assert_eq!(args.items[1].alt, "A plain alt");
            assert!(!args.items[1].alt_only);
        }
        _ => panic!("expected Gallery"),
    }
}

fn gallery_items(md: &str) -> Vec<GalleryItem> {
    match extract_shortcodes(md).extracted.remove(0).shortcode {
        Shortcode::Gallery(args) => args.items,
        other => panic!("expected Gallery, got {other:?}"),
    }
}

fn caption_text(item: &GalleryItem) -> String {
    crate::ast::inlines_to_plain_text(&item.caption)
}

#[test]
fn a_gallery_item_takes_the_italic_line_under_it_as_its_caption() {
    let items = gallery_items(":::gallery
![Harbour](a.jpg)
*Dusk, 14 May*
b.jpg
*Second*
![[c.jpg]]
:::
");
    assert_eq!(items.len(), 3, "a caption line is not an item");
    assert_eq!(caption_text(&items[0]), "Dusk, 14 May");
    assert_eq!(items[0].alt, "Harbour");
    assert_eq!(caption_text(&items[1]), "Second");
    assert!(items[2].caption.is_empty());
}

#[test]
fn a_gallery_caption_may_contain_a_link() {
    let items = gallery_items(":::gallery
a.jpg
*Dusk · [Quay Project](projects/quay.md) · 1931*
:::
");
    assert_eq!(caption_text(&items[0]), "Dusk · Quay Project · 1931");
    assert!(
        items[0].caption.iter().any(|i| matches!(i, Inline::Link { .. })),
        "the link must stay a link: {:?}",
        items[0].caption
    );
}

#[test]
fn only_an_italic_line_directly_under_an_item_is_a_caption() {
    // Bold is not italic; a blank line separates; the first line has nothing above it.
    let items = gallery_items(":::gallery
*Opening*
a.jpg
**Bold**
b.jpg

*After a blank line*
:::
");
    assert!(items.iter().all(|i| i.caption.is_empty()), "{items:?}");
    assert_eq!(items.len(), 5);
}

#[test]
fn gallery_placement_before_a_pipe_stays_a_media_attribute() {
    let md = ":::gallery\n![55%|](p.jpg)\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => assert!(!args.items[0].alt_only),
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn extracts_gallery_with_pipe_attrs() {
    let md = ":::gallery\nphoto.jpg|cover top\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => {
            assert_eq!(args.items[0].attrs, "cover top");
            match &args.items[0].src {
                Url::Unresolved(s) => assert_eq!(s, "photo.jpg"),
                _ => panic!("expected Unresolved"),
            }
        }
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn extracts_gallery_with_wikilink_embed_syntax() {
    // The insert-bar's picker-driven gallery builder emits `![[name]]` (the
    // same wikilink form the hero shortcode already accepts) — the gallery
    // parser must accept it too, or a picker-inserted gallery renders a
    // literal "![[name]]" as its image src.
    let md = ":::gallery\n![[photo1.jpg]]\n![[photo2.png]]\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => {
            assert_eq!(args.items.len(), 2);
            for (item, expected) in args.items.iter().zip(["photo1.jpg", "photo2.png"]) {
                match &item.src {
                    Url::Unresolved(s) => assert_eq!(s, expected),
                    _ => panic!("expected Unresolved"),
                }
            }
        }
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn extracts_gallery_wikilink_with_attrs() {
    let md = ":::gallery\n![[photo.jpg|cover top]]\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => {
            assert_eq!(args.items[0].attrs, "cover top");
            match &args.items[0].src {
                Url::Unresolved(s) => assert_eq!(s, "photo.jpg"),
                _ => panic!("expected Unresolved"),
            }
        }
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn extracts_gallery_wikilink_with_parens_and_space_in_filename() {
    // A name like "photo (1).jpg" (common duplicate-file naming) reads the
    // same through the wiki form and through both standard spellings.
    let md = ":::gallery\n![[photo (1).jpg]]\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => match &args.items[0].src {
            Url::Unresolved(s) => assert_eq!(s, "photo (1).jpg"),
            _ => panic!("expected Unresolved"),
        },
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn extracts_gallery_standard_image_with_parens_in_the_destination() {
    for line in [
        "![](photo%20(1).jpg)",
        "![](<photo (1).jpg>)",
        "![a caption](photo%20(1).jpg)",
        "![a|b](photo%20(1).jpg)|cover",
    ] {
        let md = format!(":::gallery\n{line}\n:::\n");
        let result = extract_shortcodes(&md);
        match &result.extracted[0].shortcode {
            Shortcode::Gallery(args) => {
                assert_eq!(args.items.len(), 1, "{line}");
                match &args.items[0].src {
                    Url::Unresolved(s) => assert!(s == "photo%20(1).jpg" || s == "photo (1).jpg", "{line}: {s}"),
                    _ => panic!("expected Unresolved"),
                }
            }
            _ => panic!("expected Gallery"),
        }
    }
}

#[test]
fn gallery_skips_blank_lines() {
    let md = ":::gallery\n\na.jpg\n\nb.jpg\n\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => assert_eq!(args.items.len(), 2),
        _ => panic!("expected Gallery"),
    }
}

// ---- Multi-line attribute blocks (Step 1 Task B) ----
// Low-level brace_depth and gather_multi_line_attrs unit tests live
// in `attrs.rs` next to those helpers. The tests below pin the
// extractor's end-to-end behavior on multi-line attribute blocks.

#[test]
fn extracts_buttons_with_multi_line_attrs() {
    // The attribute block spans three source lines; the body starts
    // after the closing brace's line.
    let md = ":::buttons {\n  .primary\n}\n[Go](go/)\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert_eq!(args.classes, "primary");
            assert_eq!(args.items.len(), 1);
            assert_eq!(args.items[0].text, "Go");
        }
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn extracts_gallery_with_multi_line_attrs() {
    let md = ":::gallery {\n  .showcase\n}\nphoto.jpg\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Gallery(args) => {
            assert_eq!(args.classes, "showcase");
            assert_eq!(args.items.len(), 1);
        }
        _ => panic!("expected Gallery"),
    }
}

#[test]
fn multi_line_attrs_with_quoted_brace_inside() {
    // The `}` inside a quoted value must NOT close the attr block.
    // The block legitimately closes on the third line.
    let md = ":::buttons {\n  .a\n  .b\n}\n[Go](go/)\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            // Multi-line splits both classes — same as space-separated form.
            assert_eq!(args.classes, "a b");
        }
        _ => panic!("expected Buttons"),
    }
}

// ---- Pure-CSS regions (Step 1 Task D) ----

#[test]
fn css_region_unnamed_emits_div_wrapper() {
    let md = ":::{.tagline}\nA new way to publish.\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty());
    assert!(result
        .markdown_with_placeholders
        .contains("<div class=\"tagline\">"));
    assert!(result
        .markdown_with_placeholders
        .contains("A new way to publish."));
    assert!(result.markdown_with_placeholders.contains("</div>"));
}

#[test]
fn css_region_emits_the_width_word_it_parsed() {
    for (word, want) in [("wide", "wide"), ("page", "page"), ("screen", "screen"), ("full", "screen")] {
        let md = format!(":::{{.band {word}}}\nText.\n:::\n");
        let out = extract_shortcodes(&md).markdown_with_placeholders;
        assert!(
            out.contains(&format!("<div class=\"band\" data-width=\"{want}\">")),
            "{word}: {out}"
        );
    }
    for md in [":::{.band}\nText.\n:::\n", ":::{.band body}\nText.\n:::\n"] {
        let out = extract_shortcodes(md).markdown_with_placeholders;
        assert!(out.contains("<div class=\"band\">"), "{out}");
        assert!(!out.contains("data-width"), "{out}");
    }
}

#[test]
fn css_region_width_word_does_not_disturb_class_order_or_id_only_fences() {
    let doc = crate::ast::parser::parse(":::grid 2 {.x}\nA\n+++\nB\n:::\n");
    let html = crate::ast::render::render_document(&doc, &crate::ast::hooks::DefaultHooks::new());
    assert!(html.contains("class=\"moss-grid x\""), "{html}");
    let out = extract_shortcodes(":::{#x screen}\nText.\n:::\n").markdown_with_placeholders;
    assert!(out.contains("<div id=\"x\" data-width=\"screen\">"), "{out}");
    assert!(!out.contains("class="), "{out}");
}

#[test]
fn css_region_with_unreadable_attributes_says_so() {
    let result = extract_shortcodes(":::{.band sreen}\nText.\n:::\n");
    assert!(
        result.advisories.iter().any(|a| a.contains("sreen") && a.contains("could not be read")),
        "{:?}",
        result.advisories
    );
}

#[test]
fn css_region_with_id_only() {
    let md = ":::{#intro}\nIntro prose.\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result
        .markdown_with_placeholders
        .contains("<div id=\"intro\">"));
}

#[test]
fn css_region_with_classes_and_id() {
    let md = ":::{.callout #important}\nWatch out.\n:::\n";
    let result = extract_shortcodes(md);
    let out = &result.markdown_with_placeholders;
    assert!(out.contains("<div"));
    assert!(out.contains("class=\"callout\""));
    assert!(out.contains("id=\"important\""));
}

#[test]
fn css_region_key_values_follow_pandocs_html5_attribute_rule() {
    // A key in pandoc's HTML5 list, `aria-*` or `data-*` is kept as
    // written; any other key becomes `data-<key>`. `fig=teapot` used to be
    // parsed and then dropped without a word.
    let md = "::: {.figure #f1 fig=teapot title=Tea aria-label=Legend data-intensity=\"0.6\" note=\"a \\\"b\\\" <c>\"}\nBody.\n:::\n";
    let out = extract_shortcodes(md).markdown_with_placeholders;
    assert!(
        out.contains(
            "<div class=\"figure\" id=\"f1\" data-fig=\"teapot\" title=\"Tea\" aria-label=\"Legend\" data-intensity=\"0.6\" data-note=\"a &quot;b&quot; &lt;c&gt;\">"
        ),
        "{out}"
    );
}

#[test]
fn css_region_contents_end_is_a_flag_attribute_beside_the_width() {
    let out = extract_shortcodes("::: {.band screen contents=end}\nBody.\n:::\n").markdown_with_placeholders;
    assert!(out.contains("<div class=\"band\" data-width=\"screen\" data-contents-end>"), "{out}");
    // Only the value `end` is the marker; anything else is an ordinary key.
    let other = extract_shortcodes("::: {.band contents=open}\nBody.\n:::\n").markdown_with_placeholders;
    assert!(other.contains("data-contents=\"open\"") && !other.contains("data-contents-end"), "{other}");
}

#[test]
fn css_region_emits_blank_lines_around_body_for_markdown_processing() {
    // Pulldown-cmark needs a blank line between the `<div>` and the
    // body to treat the body as markdown rather than raw HTML.
    let md = ":::{.foo}\n# Heading\n:::\n";
    let out = extract_shortcodes(md).markdown_with_placeholders;
    // The `<div>` line is followed by a blank line.
    assert!(out.contains(">\n\n# Heading"));
    // The closing `</div>` is preceded by a blank line.
    assert!(out.contains("# Heading\n\n</div>"));
}

#[test]
fn css_region_no_warning_emitted() {
    let md = ":::{.foo}\nbody\n:::\n";
    assert!(extract_shortcodes(md).warnings.is_empty());
}

// ---- Unknown-name fallback (Step 1 Task E) ----

#[test]
fn unknown_name_renders_fallback_wrapper() {
    let md = ":::nope {.extra}\nbody text\n:::\n";
    let result = extract_shortcodes(md);
    let out = &result.markdown_with_placeholders;
    assert!(out.contains("class=\"moss-unknown-shortcode extra\""));
    assert!(out.contains(r#"data-name="nope""#));
    assert!(out.contains("body text"));
}

#[test]
fn unknown_name_emits_build_warning() {
    let md = ":::nope\n:::\n";
    let warnings = extract_shortcodes(md).warnings;
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("nope"));
}

#[test]
fn unknown_name_html_escapes_data_name() {
    // Defense: a maliciously crafted name (which the opener parser
    // wouldn't actually accept since names are [A-Za-z0-9_-]) shouldn't
    // be able to break out of the attribute. This test pins the
    // escape regardless.
    let md = ":::weird-name\nbody\n:::\n";
    let out = extract_shortcodes(md).markdown_with_placeholders;
    assert!(out.contains(r#"data-name="weird-name""#));
}

// Grid left LEGACY_PASSTHROUGH in Step 2b — it's now a typed variant.
// Coverage moved to the Grid section below (extracts_grid_*).

#[test]
fn extracts_grid_with_positional_columns() {
    // Legacy moss-releases form: `:::grid 2` (positional column count)
    // with `---` cell divider. Both the positional cols and the legacy
    // `---` divider are accepted during the migration window.
    //
    // Each "cell A" / "cell B" parses to a single Paragraph block.
    let md = ":::grid 2\ncell A\n---\ncell B\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.columns, 2);
            assert!(grid.ratio.is_none());
            assert_eq!(grid.cells.len(), 2);
            assert_paragraph_text(&grid.cells[0], "cell A");
            assert_paragraph_text(&grid.cells[1], "cell B");
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

/// Test helper: assert that `cell_blocks` is a single `Block::Paragraph`
/// whose inline text content (concatenated) equals `expected`.
///
/// Cells parse via pulldown-cmark; trivial cells like `"A"` yield
/// `[Block::Paragraph(vec![Inline::Text("A".into())])]`.
fn assert_paragraph_text(cell_blocks: &[Block], expected: &str) {
    if cell_blocks.is_empty() && expected.is_empty() {
        return;
    }
    let para = match cell_blocks {
        [Block::Paragraph(inlines)] => inlines,
        other => panic!("expected single Paragraph cell with text {expected:?}, got: {other:?}"),
    };
    let mut text = String::new();
    for inline in para {
        match inline {
            super::super::node::Inline::Text(t) => text.push_str(t),
            super::super::node::Inline::Code(c) => text.push_str(c),
            _ => {}
        }
    }
    assert_eq!(text, expected, "cell text mismatch");
}

#[test]
fn extracts_grid_with_positional_ratio() {
    let md = ":::grid 2 1:2\nleft\n---\nright\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.columns, 2);
            assert_eq!(grid.ratio.as_deref(), Some("1:2"));
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn extracts_grid_with_cols_attr_integer() {
    let md = ":::grid {cols=3}\nA\n+++\nB\n+++\nC\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.columns, 3);
            assert_eq!(grid.cells.len(), 3);
            assert_paragraph_text(&grid.cells[0], "A");
            assert_paragraph_text(&grid.cells[1], "B");
            assert_paragraph_text(&grid.cells[2], "C");
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn extracts_grid_with_cols_attr_ratio_implies_count() {
    let md = ":::grid {cols=1:1:2}\nA\n+++\nB\n+++\nC\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.columns, 3, "ratio length implies column count");
            assert_eq!(grid.ratio.as_deref(), Some("1:1:2"));
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn extracts_grid_accepts_plus_plus_plus_divider() {
    let md = ":::grid 2\nA\n+++\nB\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.cells.len(), 2);
            assert_paragraph_text(&grid.cells[0], "A");
            assert_paragraph_text(&grid.cells[1], "B");
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn extracts_grid_with_classes() {
    let md = ":::grid 3 {.work-cards .featured}\nA\n---\nB\n---\nC\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.columns, 3);
            assert_eq!(grid.classes, "work-cards featured");
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn grid_keeps_the_id_written_in_its_braces() {
    let result = extract_shortcodes(":::grid 2 {#rooms .x}\nA\n+++\nB\n:::\n");
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.id.as_deref(), Some("rooms"));
            assert_eq!(grid.classes, "x");
        }
        _ => panic!("expected Grid"),
    }
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn typed_blocks_that_cannot_carry_an_id_warn_instead_of_dropping_it() {
    let result = extract_shortcodes(":::buttons {#nav}\n[Go](/go/)\n:::\n");
    assert!(result.warnings.iter().any(|w| w.contains("`:::buttons`") && w.contains("#nav")), "{:?}", result.warnings);
}

#[test]
fn extracts_grid_single_cell_no_separator() {
    let md = ":::grid 1\nonly cell\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.columns, 1);
            assert_eq!(grid.cells.len(), 1);
            assert_paragraph_text(&grid.cells[0], "only cell");
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn extracts_grid_with_empty_middle_cell() {
    // Two consecutive `+++` dividers leave a middle cell empty.
    // Legacy behavior preserved this; verify the typed extractor
    // does too. Empty cells are `Vec<Block>::new()` (the
    // parser sees no content and emits zero blocks).
    let md = ":::grid 3\nA\n+++\n+++\nC\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.cells.len(), 3);
            assert_paragraph_text(&grid.cells[0], "A");
            assert!(grid.cells[1].is_empty(), "empty cell should have no blocks");
            assert_paragraph_text(&grid.cells[2], "C");
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn nested_grid_via_arity_keeps_the_inner_grids_cells_inside_it() {
    // `::::grid` (arity 4) wrapping `:::grid` (arity 3) is the nesting
    // form the grammar tells authors to use, and it now parses the way
    // it reads. The inner grid's `+++` belongs to the inner grid.
    //
    // It used to belong to the OUTER one: `split_grid_cells` split the
    // outer body on any `+++` it saw, so a one-cell outer grid came out
    // with two cells, each holding half of the inner block's source.
    // Nothing warned — the page built and looked plausible. Unlike the
    // same-arity case there is no ambiguity here about what the
    // author meant, so the fix is to parse it, not to warn about it.
    let md = "::::grid 1\nOuter cell content\n\n:::grid 2\ninner a\n+++\ninner b\n:::\n::::\n";
    let result = extract_shortcodes(md);

    // Only the outer grid is a top-level entry; the inner one is nested
    // inside the outer's single cell.
    assert_eq!(result.extracted.len(), 1);
    assert!(
        result.warnings.is_empty(),
        "correctly-nested arities must not warn: {:?}",
        result.warnings
    );
    match &result.extracted[0].shortcode {
        Shortcode::Grid(outer) => {
            assert_eq!(outer.columns, 1);
            assert_eq!(
                outer.cells.len(),
                1,
                "the inner grid's `+++` must not split the outer grid"
            );
            // The one outer cell holds the prose plus the whole inner grid.
            let inner = outer.cells[0]
                .iter()
                .find_map(|b| match b {
                    Block::Shortcode(Shortcode::Grid(g)) => Some(g),
                    _ => None,
                })
                .expect("inner grid should be parsed as a nested Grid block");
            assert_eq!(inner.columns, 2);
            assert_eq!(inner.cells.len(), 2);
            assert_paragraph_text(&inner.cells[0], "inner a");
            assert_paragraph_text(&inner.cells[1], "inner b");
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn nested_non_grid_block_keeps_its_own_dividers() {
    // `:::buttons` splits on `+++` too. Inside a wider grid, those
    // dividers are the buttons block's, not the grid's.
    //
    // Also covers that nesting shape end to end: a cell whose
    // content is a nested block comes back as a typed
    // `Block::Shortcode(Buttons)`, parsed by the recursive
    // `parse_cell_to_blocks` call, not left as literal text.
    let md = "::::grid 2\nleft\n+++\n:::buttons\n[Tickets](/a)\n+++\n[Info](/b)\n:::\n::::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(
                grid.cells.len(),
                2,
                "only the grid's own `+++` splits it, not the buttons block's"
            );
            assert_paragraph_text(&grid.cells[0], "left");
            let buttons = grid.cells[1]
                .iter()
                .find_map(|b| match b {
                    Block::Shortcode(Shortcode::Buttons(bt)) => Some(bt),
                    _ => None,
                })
                .expect("second cell should hold the nested buttons block");
            assert_eq!(
                buttons.items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(),
                vec!["Tickets", "Info"]
            );
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn divider_inside_a_code_fence_does_not_split_a_grid_cell() {
    // A `+++` an author is *showing* rather than *using*. The extractor
    // has always skipped inert lines when matching fences; the cell
    // splitter did not, so documenting the grammar inside a grid tore
    // the example in half.
    let md = ":::grid 1\n```\n+++\n```\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.cells.len(), 1, "a `+++` inside a code fence is text");
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn extracts_grid_with_compound_link_cell_typed_as_link_card() {
    // Poster-card pattern: a cell whose entire body is a single markdown
    // link wrapping multiple block children. The extractor detects this at
    // the cell-string level (before pulldown-cmark, which can't represent
    // `[heading](url)`) and emits a typed [`Block::LinkCard { url, children }`] with the
    // inner content parsed as blocks. The second cell is a plain
    // markdown link that fits the compound shape too (single line,
    // no block children) — also typed as `Block::LinkCard`.
    let md = ":::grid 2 {.work-cards}\n[![[poster.jpg]]\n#### Title\nbody](/url)\n+++\n[Card 2](/url2)\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.classes, "work-cards");
            assert_eq!(grid.cells.len(), 2);
            match &grid.cells[0][..] {
                [Block::LinkCard { url, children }] => {
                    match url {
                        Url::Unresolved(u) => assert_eq!(u, "/url"),
                        _ => panic!("expected Unresolved /url"),
                    }
                    // children should include a Paragraph (with image)
                    // and a Heading (#### Title) — non-empty proves
                    // the inner block-parse ran.
                    assert!(!children.is_empty(), "compound-link inner blocks empty");
                }
                other => panic!("expected single LinkCard cell, got {other:?}"),
            }
            match &grid.cells[1][..] {
                [Block::LinkCard { url, .. }] => match url {
                    Url::Unresolved(u) => assert_eq!(u, "/url2"),
                    _ => panic!("expected Unresolved /url2"),
                },
                other => panic!("expected LinkCard for cell[1], got {other:?}"),
            }
        }
        _ => panic!("expected Grid"),
    }
}

#[test]
fn compound_link_image_cell_with_caption_paragraphs_becomes_card_plus_siblings() {
    // Real-world shape from riverbend's "翻譯 · 選讀作品" grid: an
    // image wrapped in a link, followed (after a blank line) by caption
    // paragraphs. Before this fix, `detect_compound_link` required the
    // cell to literally END in `)`, so this cell fell through to the
    // plain block parser and lost its card chrome. (The corrupted-output
    // half of that failure — a literal `[` leaking as text, `src` set to
    // the link's own href — is now cured generally by
    // `crate::ast::linked_embed`; what this test pins is that the cell
    // still becomes a `LinkCard` plus caption siblings.)
    let md = ":::grid 2\n\
              [![[poster.png]]](/annals/one/)\n\n\
              **A Title**\n\n\
              Some caption text.\n\
              :::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.cells.len(), 1);
            let cell = &grid.cells[0];
            match &cell[0] {
                Block::LinkCard { url, children } => {
                    match url {
                        Url::Unresolved(u) => assert_eq!(u, "/annals/one/"),
                        _ => panic!("expected Unresolved /annals/one/"),
                    }
                    assert!(!children.is_empty(), "image-link card should have children");
                }
                other => panic!("expected LinkCard as first cell block, got {other:?}"),
            }
            // The caption paragraphs are appended as siblings AFTER the
            // card, in source order — not lost, not folded into
            // `children`, not reordered.
            assert_eq!(cell.len(), 3, "expected card + 2 caption paragraphs, got {cell:?}");
            assert!(
                matches!(&cell[1], Block::Paragraph(spans) if format!("{spans:?}").contains("A Title")),
                "expected the bold title as the first caption paragraph, got {:?}", cell[1]
            );
            assert!(
                matches!(&cell[2], Block::Paragraph(spans) if format!("{spans:?}").contains("Some caption text")),
                "expected the second caption paragraph after it, got {:?}", cell[2]
            );
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn compound_link_wikilink_image_cell_with_linked_caption_still_becomes_card_plus_siblings() {
    // A caption that itself contains a link (e.g. a translator credit)
    // must NOT fall back to the plain parser — the cell would render as an
    // ordinary paragraph and lose its card chrome (see the doc comment on
    // `detect_compound_link`).
    let md = ":::grid 1\n\
              [![[poster.png]]](/annals/one/)\n\n\
              Translated by [Ro-Lin Shaw](/people/ro-lin-shaw/).\n\
              :::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            let cell = &grid.cells[0];
            assert!(
                matches!(&cell[0], Block::LinkCard { .. }),
                "expected LinkCard as first cell block even with a linked caption, got {cell:?}"
            );
            assert_eq!(cell.len(), 2, "expected card + one caption paragraph, got {cell:?}");
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn compound_link_text_cell_followed_by_prose_stays_inline() {
    // `[Link](url) more text on the same line` is ordinary CommonMark —
    // a paragraph containing an inline link. It must NOT be hijacked
    // into a LinkCard, since that would change how a common, benign
    // grid-cell pattern renders.
    let md = ":::grid 1\n[Link](/url) and some more text.\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.cells.len(), 1);
            for block in &grid.cells[0] {
                assert!(
                    !matches!(block, Block::LinkCard { .. }),
                    "same-paragraph continuation must not become a LinkCard, got {block:?}"
                );
            }
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn compound_link_wikilink_image_cell_followed_by_prose_on_same_line_stays_inline() {
    // Load-bearing for the blank-line gate specifically (not just the
    // image-vs-text gate): an image-led inner with trailing content on
    // the SAME line, no blank line, must still be rejected.
    let md = ":::grid 1\n[![[poster.png]]](/url) trailing text\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            for block in &grid.cells[0] {
                assert!(
                    !matches!(block, Block::LinkCard { .. }),
                    "same-line trailing content must not become a LinkCard, got {block:?}"
                );
            }
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn compound_link_text_cell_with_trailing_caption_stays_uncarded() {
    // A blank-line-separated caption after a plain TEXT link (not an
    // image link) should not be swept into the new caption behavior —
    // that special case is scoped to image-link cells only.
    let md = ":::grid 1\n[Text link](/url)\n\nA following paragraph.\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            assert_eq!(grid.cells.len(), 1);
            for block in &grid.cells[0] {
                assert!(
                    !matches!(block, Block::LinkCard { .. }),
                    "text-only link with trailing caption must not become a LinkCard, got {block:?}"
                );
            }
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn compound_link_markdown_image_cell_with_caption_stays_uncarded() {
    // A related review finding: an ORDINARY markdown image link
    // (not a wikilink embed) followed by a caption must NOT become a
    // LinkCard — pulldown-cmark already parses `![alt](src)` fine on its
    // own, so this cell reaches the plain block parser as
    // `Paragraph([Link([Image])])` + `Paragraph([caption])`, which is
    // exactly the shape `grid_cells.rs`'s classifier needs to recognize
    // an external link preview. Widening the gate to any `!` would
    // silently swallow this into a LinkCard and drop the preview chrome.
    let md = ":::grid 1\n\
              [![Poster](poster.png)](https://example.com/show)\n\n\
              A short prose caption.\n\
              :::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => {
            for block in &grid.cells[0] {
                assert!(
                    !matches!(block, Block::LinkCard { .. }),
                    "ordinary markdown image link + caption must not become a LinkCard, got {block:?}"
                );
            }
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

// Hero left LEGACY_PASSTHROUGH in Step 2 — it's now a typed variant.
// The replacement test (`extracts_hero_block_with_no_image`) lives in
// the Hero section above.

#[test]
fn toc_now_renders_as_unknown_shortcode() {
    // Step 2c removed `:::toc` without replacement. Sites still using
    // it fall through to the moss-unknown-shortcode wrapper with a
    // build warning. moss-releases content rewrite (Step 3) deletes
    // its 3 :::toc blocks.
    let md = ":::toc\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty(), "toc is no longer typed");
    assert_eq!(result.warnings.len(), 1, "unknown-name fallback warning");
    assert!(result.warnings[0].contains("toc"));
    assert!(result
        .markdown_with_placeholders
        .contains(r#"data-name="toc""#));
}

// ---- Hero (Step 2) ----

#[test]
fn extracts_hero_block_with_no_image() {
    let md = ":::hero\n# A House of Paper\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1, "hero should be extracted");
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert!(args.image.is_none());
            assert_eq!(args.overlay_text, "# A House of Paper");
        }
        other => panic!("expected Hero, got {other:?}"),
    }
    // The literal `:::hero` should not survive in the output.
    assert!(!result.markdown_with_placeholders.contains(":::hero"));
}

#[test]
fn extracts_hero_block_with_wikilink_body_image() {
    let md = ":::hero\n![[panorama.jpg]]\n# Welcome\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            match &args.image {
                Some(Url::Unresolved(s)) => assert_eq!(s, "panorama.jpg"),
                other => panic!("expected Unresolved url, got {other:?}"),
            }
            assert_eq!(args.overlay_text, "# Welcome");
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn extracts_hero_block_with_image_attr() {
    let md = ":::hero {image=cover.jpg}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            match &args.image {
                Some(Url::Unresolved(s)) => assert_eq!(s, "cover.jpg"),
                other => panic!("expected Unresolved, got {other:?}"),
            }
            assert_eq!(args.overlay_text, "# Title");
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn extracts_hero_block_with_image_attr_and_pipe_attrs() {
    // The pipe character isn't in the bareword set, so values containing
    // `|` must be quoted under the unified grammar.
    let md = r#":::hero {image="cover.jpg|contain top"}
:::
"#;
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            match &args.image {
                Some(Url::Unresolved(s)) => assert_eq!(s, "cover.jpg"),
                _ => panic!("expected Unresolved"),
            }
            assert_eq!(args.attrs, "contain top");
        }
        _ => panic!("expected Hero"),
    }
}

#[test]
fn extracts_hero_block_with_classes() {
    let md = ":::hero {.full .center}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert_eq!(args.classes, "full center");
        }
        _ => panic!("expected Hero"),
    }
}

#[test]
fn extracts_hero_block_with_directive_line_path() {
    // Legacy syntax used by existing sites:
    // `:::hero ./path.jpg` (image path on the directive line, empty body).
    // Step 3 rewrites these blocks to `:::hero {image=./path.jpg}`,
    // but the typed extractor must keep producing the same Hero AST
    // node until then to avoid silently dropping the homepage hero.
    let md = ":::hero ./assets/header.png\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => match &args.image {
            Some(Url::Unresolved(s)) => assert_eq!(s, "./assets/header.png"),
            other => panic!("expected Unresolved ./assets/header.png, got {other:?}"),
        },
        _ => panic!("expected Hero"),
    }
}

#[test]
fn extracts_hero_block_with_directive_line_path_and_pipe_attrs() {
    let md = ":::hero ./bg.jpg|contain top\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            match &args.image {
                Some(Url::Unresolved(s)) => assert_eq!(s, "./bg.jpg"),
                _ => panic!("expected Unresolved"),
            }
            assert_eq!(args.attrs, "contain top");
        }
        _ => panic!("expected Hero"),
    }
}

#[test]
fn extracts_hero_block_with_directive_line_path_and_classes() {
    // `:::hero ./path.jpg {.landing}` — directive-line path AND
    // an attribute block (classes only, no `image=` to avoid conflict).
    let md = ":::hero ./bg.jpg {.landing}\n# Welcome\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            match &args.image {
                Some(Url::Unresolved(s)) => assert_eq!(s, "./bg.jpg"),
                _ => panic!("expected Unresolved"),
            }
            assert_eq!(args.classes, "landing");
            assert_eq!(args.overlay_text, "# Welcome");
        }
        _ => panic!("expected Hero"),
    }
}

// ---- Adversarial cases for Step 1 (D/E semantics) ----

#[test]
fn same_length_css_regions_nest() {
    let md = ":::{.outer}\n:::{.inner}\nbody\n:::\nafter inner\n:::\n";
    let result = extract_shortcodes(md);
    let out = &result.markdown_with_placeholders;
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let outer = out.find("<div class=\"outer\"").expect("outer div");
    let inner = out.find("<div class=\"inner\"").expect("inner div");
    let after = out.find("after inner").expect("tail text");
    let last_close = out.rfind("</div>").expect("closing div");
    // The tail of the outer block stays inside it.
    assert!(outer < inner && inner < after && after < last_close, "{out}");

    // A typed inner at the same length is extracted too.
    let typed = ":::{.wrapper}\n:::subscribe\n:::\n:::\n";
    let typed_result = extract_shortcodes(typed);
    assert_eq!(typed_result.extracted.len(), 1);
    assert!(typed_result.warnings.is_empty(), "{:?}", typed_result.warnings);
}

#[test]
fn nested_css_region_higher_arity_outer_recurses_into_inner() {
    // `::::{.outer}` (arity 4) survives past the inner `:::{.inner}`
    // close. The extractor recurses into the outer's body, so the
    // inner CssRegion gets its own `<div class="inner">` wrapper.
    // Both wrappers are present in the rendered output.
    let md = "::::{.outer}\n:::{.inner}\nbody\n:::\n::::\n";
    let result = extract_shortcodes(md);
    let out = &result.markdown_with_placeholders;
    assert!(out.contains("<div class=\"outer\""));
    assert!(out.contains("<div class=\"inner\""));
    // No literal `:::{.inner}` should leak into the body.
    assert!(!out.contains(":::{.inner}"));
}

#[test]
fn higher_arity_wrapper_recursively_extracts_typed_subscribe() {
    // `::::{.wrapper}` (arity 4) keeps the inner `:::subscribe`
    // intact in its body, and the extractor recurses into the body
    // so subscribe is parsed into a typed Shortcode and replaced
    // with a sentinel. Body markdown contains the sentinel, not the
    // literal source.
    let md = "::::{.wrapper}\n:::subscribe\n:::\n::::\n";
    let result = extract_shortcodes(md);
    assert!(result
        .markdown_with_placeholders
        .contains("<div class=\"wrapper\""));
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Form(_) => {}
        _ => panic!("expected Subscribe"),
    }
    // Source `:::subscribe` is replaced by a sentinel — must not
    // leak into the rendered body.
    assert!(!result.markdown_with_placeholders.contains(":::subscribe"));
}

#[test]
fn lower_arity_outer_wraps_higher_arity_typed_inner() {
    // A common site pattern: `:::{.support-band}` (arity 3) wraps
    // `::::buttons` (arity 4). The outer arity-3 closer at the end
    // closes the outer, so the inner arity-4 buttons block lives
    // intact inside the outer's body. Recursive extraction picks
    // it up and emits a sentinel.
    let md = ":::{.support-band}\n## Title\n\n::::buttons {.inverted}\n[Support Us](/support)\n::::\n*footnote*\n:::\n";
    let result = extract_shortcodes(md);
    let out = &result.markdown_with_placeholders;
    // Outer CssRegion wrapper.
    assert!(out.contains("<div class=\"support-band\""));
    // Inner buttons extracted as typed Shortcode.
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            assert_eq!(args.items.len(), 1);
        }
        _ => panic!("expected Buttons"),
    }
    // No literal `::::buttons` text should leak through.
    assert!(!out.contains("::::buttons"));
    assert!(!out.contains("::::"));
}

#[test]
fn lower_arity_outer_wraps_grid_with_buttons_in_cell() {
    // A home-page pattern: 3-colon `:::{.hero-split}` outer,
    // 4-colon `::::grid 2 {.no-cards}` middle, 5-colon
    // `:::::buttons {.inverted}` innermost. The middle grid block
    // is the recursive-extraction target — its body in turn
    // contains the buttons block, but buttons-inside-grid-cells is
    // resolved by the grid renderer, not the extractor.
    let md = "::: {.hero-split}\n::::grid 2 {.no-cards}\nleft\n+++\nright\n::::\n:::\n";
    let result = extract_shortcodes(md);
    let out = &result.markdown_with_placeholders;
    // Outer hero-split CssRegion wrapper.
    assert!(out.contains("<div class=\"hero-split\""));
    // Inner grid extracted as typed Grid.
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(_) => {}
        _ => panic!("expected Grid"),
    }
    // No literal `::::grid` text should leak through.
    assert!(!out.contains("::::grid"));
}

#[test]
fn unknown_name_body_recursively_extracts_typed_inner() {
    // Unknown-name fallback (e.g. typo'd `:::buttosn`) wraps in a
    // moss-unknown-shortcode div. If the body contains a higher-
    // arity typed block (e.g. nested `::::buttons`), recursion
    // picks it up so authors can debug their typo without losing
    // valid inner content.
    let md = ":::buttosn\n::::buttons\n[a](u)\n::::\n:::\n";
    let result = extract_shortcodes(md);
    let out = &result.markdown_with_placeholders;
    // Unknown wrapper.
    assert!(out.contains("data-name=\"buttosn\""));
    // Inner buttons extracted.
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(_) => {}
        _ => panic!("expected Buttons"),
    }
}

#[test]
fn unknown_name_with_plus_plus_plus_in_body_passes_through() {
    // The `+++` cell divider is a Buttons-and-Grid concern, not
    // generic shortcode body syntax. Unknown blocks should emit
    // their body verbatim including any `+++` lines. Authors who
    // misspell `:::buttons` as `:::buttosn` shouldn't see their
    // dividers eaten.
    let md = ":::buttosn\n[a](u)\n+++\n[b](v)\n:::\n";
    let result = extract_shortcodes(md);
    let out = &result.markdown_with_placeholders;
    assert!(out.contains(r#"data-name="buttosn""#));
    assert!(out.contains("[a](u)"));
    assert!(out.contains("+++"));
    assert!(out.contains("[b](v)"));
}

#[test]
fn parse_shortcode_opener_recognizes_empty_name_with_attrs() {
    assert_eq!(
        parse_shortcode_opener(":::{.tagline}"),
        Some(("", "{.tagline}"))
    );
}

#[test]
fn parse_shortcode_opener_rejects_just_colons() {
    assert!(parse_shortcode_opener(":::").is_none());
    assert!(parse_shortcode_opener(":::   ").is_none());
}

#[test]
fn unclosed_multi_line_attrs_block_emits_verbatim() {
    // A `{` that never closes within the doc should bubble up as
    // an unclosed block (verbatim emission).
    let md = ":::buttons {\n  .primary\n[Go](go/)\n:::\n";
    let result = extract_shortcodes(md);
    // The attribute parser surfaces an UnclosedBrace error inside
    // split_positional_and_classes' brace search. The block silently
    // falls through to the unrecognized-name path → verbatim.
    // (Step 1 Task E will tighten this into an explicit warning.)
    assert!(
        result.extracted.is_empty()
            || matches!(result.extracted[0].shortcode, Shortcode::Buttons(_))
    );
    // The opener is preserved either way.
}

// ---- Deprecated spellings: advisories, not problems ----

#[test]
fn grid_legacy_dash_emits_deprecation_warning() {
    let md = ":::grid 2\ncell A\n---\ncell B\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "a working alias is not a problem: {:?}", result.warnings);
    assert_eq!(result.advisories.len(), 1);
    assert!(result.advisories[0].contains("+++"));
}

#[test]
fn grid_legacy_dash_note_names_the_divider_line_in_the_file() {
    // Two frontmatter lines above the body; the `---` is body line 4.
    let config = ParseConfig { warning_line_offset: 2, ..Default::default() };
    let md = "intro

:::grid 2
cell A
---
cell B
:::
";
    let result = extract_shortcodes_with_config(md, &config);
    assert_eq!(result.advisories.len(), 1, "{:?}", result.advisories);
    assert!(result.advisories[0].contains("`---` on line 7"), "{:?}", result.advisories);
    assert!(result.advisories[0].contains("replaced with `+++`"), "{:?}", result.advisories);
}

#[test]
fn a_removed_shortcode_names_the_release_that_removed_it() {
    for (name, release) in [("apply", "0.15.13"), ("toc", "0.6.5")] {
        let result = extract_shortcodes(&format!(":::{name}\nJoin us\n:::\n"));
        assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
        assert!(result.warnings[0].contains(&format!("removed in moss {release}")), "{:?}", result.warnings);
    }
}

#[test]
fn grid_legacy_dash_note_line_survives_a_typed_shortcode_body() {
    let config = ParseConfig { warning_line_offset: 2, ..Default::default() };
    let md = ":::hero\n# T\n:::grid 2\na\n---\nb\n:::\n:::\n";
    let result = extract_shortcodes_with_config(md, &config);
    let w: Vec<_> = result.advisories.iter().filter(|w| w.contains("`---`")).collect();
    assert_eq!(w.len(), 1, "{:?}", result.advisories);
    assert!(w[0].contains("on line 7"), "{w:?}");
}

// ---- `per-line` (renamed from `cols`) ----

#[test]
fn grid_per_line_attr_sets_columns() {
    let md = ":::grid {per-line=3}\ncell A\n+++\ncell B\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(g) => assert_eq!(g.columns, 3),
        other => panic!("expected Grid, got {other:?}"),
    }
    assert!(result.warnings.is_empty(), "per-line= should not warn: {:?}", result.warnings);
}

#[test]
fn grid_ratio_still_works_through_per_line() {
    let md = ":::grid {per-line=1:2}\ncell A\n+++\ncell B\n:::\n";
    match first_extracted(md) {
        Shortcode::Grid(g) => {
            assert_eq!(g.columns, 2);
            assert_eq!(g.ratio.as_deref(), Some("1:2"));
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn grid_cols_alias_still_sets_columns_and_warns() {
    let md = ":::grid {cols=3}\ncell A\n+++\ncell B\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(g) => assert_eq!(g.columns, 3),
        other => panic!("expected Grid, got {other:?}"),
    }
    assert!(
        result.advisories.iter().any(|w| w.contains("cols=") && w.contains("per-line=")),
        "expected a cols= deprecation warning, got {:?}",
        result.advisories
    );
    assert!(!result.warnings.iter().any(|w| w.contains("cols=")), "a working alias is not a problem: {:?}", result.warnings);
}

#[test]
fn the_note_on_an_old_grid_spelling_names_moss_migrate() {
    let result = extract_shortcodes(":::grid {.summary}\n[A](a/)\n+++\n[B](b/)\n:::\n");
    assert!(
        result.advisories.iter().any(|w| w.contains(".summary") && w.contains("moss migrate")),
        "expected the note to name moss migrate, got {:?}",
        result.advisories
    );
}

#[test]
fn grid_per_line_wins_over_cols_but_cols_still_warns() {
    let md = ":::grid {cols=2 per-line=4}\ncell A\n+++\ncell B\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(g) => assert_eq!(g.columns, 4, "per-line wins"),
        other => panic!("expected Grid, got {other:?}"),
    }
    assert!(
        result.advisories.iter().any(|w| w.contains("cols=") && w.contains("per-line=")),
        "cols= was still written, so it should still warn: {:?}",
        result.advisories
    );
    assert!(!result.warnings.iter().any(|w| w.contains("cols=")), "a working alias is not a problem: {:?}", result.warnings);
}

// ---- One rule: a bare colon line closes the innermost open block ----
//
// Every test here pins a place where counting colons (the old rule) and
// counting nesting (this one) disagree, or a diagnostic that names a line.

#[test]
fn same_length_attribute_fences_nest_without_a_warning() {
    // The reproduction that motivated the rule. The old scan ended the outer
    // block at the inner block's closer and spilled "after fig" out of it.
    let md = "::: {.intro}\nhello\n\n::: {.figure}\nfig\n:::\n\nafter fig\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let out = &result.markdown_with_placeholders;
    let after = out.find("after fig").expect("tail text");
    assert!(out[..after].contains("<div class=\"intro\""), "{out}");
    assert!(out[after..].contains("</div>"), "{out}");
}

#[test]
fn an_inner_fence_with_more_colons_inside_an_attribute_fence_nests() {
    let md = ":::{.outer}\n::::{.inner}\nbody\n::::\nafter\n:::\n";
    let out = extract_shortcodes(md).markdown_with_placeholders;
    let after = out.find("after").expect("tail text");
    assert!(out[..after].contains("<div class=\"inner\""), "{out}");
    assert!(out[after..].contains("</div>"), "{out}");
}

#[test]
fn an_outer_with_more_colons_inside_a_named_shortcode_still_nests() {
    // `:::::hero` around `:::buttons`: the inner block closes with `:::`,
    // the outer with `:::::`, and nothing is stray.
    let md = ":::::{.band}\n:::buttons\n[a](b)\n:::\n:::::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(result.extracted.len(), 1);
}

#[test]
fn deep_nesting_closes_level_by_level_with_three_colons_throughout() {
    let md = ":::{.a}\n:::{.b}\n:::{.c}\ndeep\n:::\n:::\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let out = &result.markdown_with_placeholders;
    assert_eq!(out.matches("</div>").count(), 3, "{out}");
    let (a, b, c) = (
        out.find("class=\"a\"").unwrap(),
        out.find("class=\"b\"").unwrap(),
        out.find("class=\"c\"").unwrap(),
    );
    assert!(a < b && b < c);
    // Same structure when written with mixed lengths.
    let mixed = ":::::{.a}\n::::{.b}\n:::{.c}\ndeep\n:::\n::::\n:::::\n";
    assert_eq!(
        extract_shortcodes(mixed).markdown_with_placeholders,
        *out
    );
}

#[test]
fn grid_cells_ignore_dividers_inside_a_same_length_inner_fence() {
    // The inner `+++` belongs to the inner block, and the inner closer must
    // not end the grid: two cells, with the inner fence inside the first.
    let md = ":::grid 2\nA\n::: {.note}\nx\n+++\n:::\n+++\nB\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => assert_eq!(grid.cells.len(), 2),
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn an_unclosed_opener_warns_and_names_its_line() {
    let md = "intro\n\n:::grid 2\nA\n+++\nB\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty());
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    let w = &result.warnings[0];
    assert!(w.contains("`:::grid 2`") && w.contains("line 3") && w.contains("never closed"), "{w}");
}

#[test]
fn an_unclosed_inner_opener_names_the_outer_block_that_swallowed_its_closer() {
    // Two openers, one closer: the closer closes the inner block, so the
    // outer opener on line 1 is the unclosed one.
    let md = ":::{.outer}\n:::{.inner}\nbody\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].contains("`:::{.outer}`") && result.warnings[0].contains("line 1"));
}

#[test]
fn warning_lines_count_the_frontmatter_above_the_body() {
    let config = ParseConfig { warning_line_offset: 4, ..Default::default() };
    let result = extract_shortcodes_with_config(":::{.a}\ntext\n", &config);
    assert!(result.warnings[0].contains("line 5"), "{:?}", result.warnings);
}

#[test]
fn a_stray_closer_warns_and_names_its_line_and_the_block_before_it() {
    let md = ":::{.a}\ntext\n:::\n\nmore\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    let w = &result.warnings[0];
    assert!(w.contains("line 6") && w.contains("closes nothing"), "{w}");
    assert!(w.contains("closed on line 3") && w.contains("started on line 1"), "{w}");
    // Escaped, so it still shows as text.
    assert!(result.markdown_with_placeholders.contains("\n\\:::\n"));
    assert!(w.ends_with("`moss migrate --apply` deletes it."), "{w}");
}

#[test]
fn stray_closer_lines_name_the_warned_closers_only() {
    let md = "Para.\n:::\n\n:::grid 2\na\n+++\nb\n:::\n\n<div>\n:::\n</div>\n\nEnd.\n:::\n";
    assert_eq!(stray_closer_lines(md), vec![1, 14]);
}

#[test]
fn a_bare_closer_in_a_raw_html_block_or_display_math_stays_quiet() {
    for md in [
        "<div>\n:::\n</div>\n",
        "text\n\n<div class=\"x\">\nhello\n:::\n</div>\n",
        "$$\n:::\n$$\n",
        "$$\nx = 1\n:::\ny\n$$\n",
    ] {
        let result = extract_shortcodes(md);
        assert!(result.warnings.is_empty(), "{md:?}: {:?}", result.warnings);
    }
}

#[test]
fn a_bare_closer_after_the_html_block_or_math_ended_still_warns() {
    for md in ["<div>\nx\n</div>\n\n:::\n", "$$\nx\n$$\n\n:::\n", "$$x$$\n:::\n"] {
        let result = extract_shortcodes(md);
        assert_eq!(result.warnings.len(), 1, "{md:?}: {:?}", result.warnings);
    }
}

#[test]
fn a_bare_closer_continuing_a_list_item_warns_like_any_other() {
    // CommonMark reads it as paragraph text inside the item, but the
    // extractor trims indentation and reads it as a closer (an opener there
    // opens a block), so an author who typed it meant a closer.
    let result = extract_shortcodes("- item\n  :::\n");
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].contains("line 2"));
}

#[test]
fn fences_inside_code_and_comments_produce_neither_warning() {
    let md = "```\n:::{.a}\n```\n\n```\n:::\n```\n\n<!--\n:::\n-->\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn higher_arity_outer_grid_around_a_nested_fence_does_not_warn() {
    // Still fine: more colons outside than inside, for the eye.
    let md = "::::grid 2\nCell one\n\n::: {.some-class}\nquiet text\n:::\n+++\nCell two\n::::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn plain_grid_with_no_nesting_does_not_warn() {
    // The regression guard: a warning that fires on ordinary documents
    // teaches authors to ignore warnings. Also pins that `+++` cell
    // dividers carry no deprecation notice (only `---` does).
    let md = ":::grid 2\ncell A\n+++\ncell B\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn a_bare_closer_in_a_code_fence_does_not_warn() {
    // Inert lines carry no live `:::` syntax, so a fenced example of a
    // shortcode inside a grid cell must not look like nesting.
    let md = ":::grid 1\n```\n:::gallery 2\nx.png\n:::\n```\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn hero_body_media_lines_emit_no_deprecation_warning() {
    // Body media lines are the canonical multi-slide grammar since the
    // multi-image hero.
    let md = ":::hero\n![[bg.jpg]]\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.warnings.len(), 0, "{:?}", result.warnings);
}

#[test]
fn hero_explicit_image_attr_no_deprecation_warning() {
    let md = ":::hero {image=photo.jpg}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.warnings.is_empty());
}

// ── spec § P9 width-flag extraction ─────────────────────────────
//
// `:::hero {full}` / `:::gallery {wide}` / `:::grid {page}` set the
// `width` field on the typed shortcode. `full` aliases to `screen`.
// Absence of a width flag leaves `width = None`, which the emitter
// turns into "no `data-width` attribute on the wrapper".

fn first_extracted(md: &str) -> Shortcode {
    let result = extract_shortcodes(md);
    result
        .extracted
        .into_iter()
        .next()
        .expect("at least one shortcode")
        .shortcode
}

#[test]
fn hero_with_full_flag_sets_width_screen() {
    let md = ":::hero {image=photo.jpg full}\n# Title\n:::\n";
    match first_extracted(md) {
        Shortcode::Hero(h) => assert_eq!(h.width.as_deref(), Some("screen")),
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_with_screen_flag_sets_width_screen() {
    let md = ":::hero {image=photo.jpg screen}\n# Title\n:::\n";
    match first_extracted(md) {
        Shortcode::Hero(h) => assert_eq!(h.width.as_deref(), Some("screen")),
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_with_wide_flag_sets_width_wide() {
    let md = ":::hero {image=photo.jpg wide}\n# Title\n:::\n";
    match first_extracted(md) {
        Shortcode::Hero(h) => assert_eq!(h.width.as_deref(), Some("wide")),
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_without_width_flag_leaves_width_none() {
    let md = ":::hero {image=photo.jpg}\n# Title\n:::\n";
    match first_extracted(md) {
        Shortcode::Hero(h) => assert!(h.width.is_none(), "got {:?}", h.width),
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_consecutive_leading_media_lines_become_slides() {
    // Multi-image hero: first media line = primary, the rest =
    // extra_images; blank lines between media lines don't end the run;
    // the first non-media line starts the overlay.
    let md = ":::hero\n![[a.jpg]]\n\n![[b.jpg]]\n![](c.png)\n# Michael\nDates line\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert_eq!(args.image, Some(Url::unresolved("a.jpg".to_string())));
            assert_eq!(
                args.extra_images,
                vec![
                    Url::unresolved("b.jpg".to_string()),
                    Url::unresolved("c.png".to_string())
                ]
            );
            assert!(
                args.overlay_text.contains("# Michael"),
                "{}",
                args.overlay_text
            );
            assert!(
                !args.overlay_text.contains("b.jpg"),
                "{}",
                args.overlay_text
            );
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_prose_ending_in_media_extension_stays_overlay() {
    // "Photo: alpine-meadow.jpg" is prose, not a slide — a bare path
    // with whitespace on a continuation line ends the media run.
    let md = ":::hero\n![[a.jpg]]\nPhoto: alpine-meadow.jpg\nMore text\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert!(args.extra_images.is_empty(), "{:?}", args.extra_images);
            assert!(
                args.overlay_text.contains("Photo: alpine-meadow.jpg"),
                "{}",
                args.overlay_text
            );
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_media_after_overlay_text_stays_overlay_content() {
    // A media line AFTER prose is overlay content, exactly as before —
    // only the leading run becomes slides.
    let md = ":::hero\n![[a.jpg]]\n# Title\n![[inline.jpg]]\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert!(args.extra_images.is_empty(), "{:?}", args.extra_images);
            assert!(args.overlay_text.contains("inline.jpg"));
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_image_attribute_never_collects_slides() {
    let md = ":::hero {image=hero.jpg}\n![[b.jpg]]\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert!(args.extra_images.is_empty());
            // The body media line stays overlay content in attr mode.
            assert!(args.overlay_text.contains("b.jpg"));
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_mobile_overlay_attr_is_parsed() {
    let md = ":::hero {image=hero.jpg mobile=overlay}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert_eq!(args.mobile.as_deref(), Some("overlay"));
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_without_mobile_attr_has_none() {
    let md = ":::hero {image=hero.jpg}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert!(args.mobile.is_none());
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_mobile_overlay_with_body_image_fallback() {
    let md = ":::hero {mobile=overlay}\n![[bg.jpg]]\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert_eq!(args.mobile.as_deref(), Some("overlay"));
            assert!(args.image.is_some());
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_unknown_mobile_value_emits_warning() {
    let md = ":::hero {image=hero.jpg mobile=fullscreen}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("unrecognized") && w.contains("fullscreen")),
        "expected warning for unknown mobile value, got: {:?}",
        result.warnings,
    );
    // The shortcode is still extracted (not dropped).
    assert_eq!(result.extracted.len(), 1);
}

#[test]
fn hero_align_end_attr_is_parsed() {
    let md = ":::hero {image=hero.jpg align=end}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert_eq!(args.align.as_deref(), Some("end"));
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_without_align_attr_has_none() {
    let md = ":::hero {image=hero.jpg}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert!(args.align.is_none());
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_align_top_is_recognised_and_start_stays_silent() {
    for v in ["top", "start", "end", "center"] {
        let result = extract_shortcodes(&format!(":::hero {{image=hero.jpg align={v}}}\n# Title\n:::\n"));
        assert!(result.warnings.is_empty(), "align={v}: {:?}", result.warnings);
    }
}

#[test]
fn hero_dark_with_nothing_to_pair_emits_warning() {
    for md in [
        ":::hero {dark=night.jpg}\n# Title\n:::\n",
        ":::hero {image=clip.mp4 dark=night.jpg}\n# Title\n:::\n",
        ":::hero {dark=night.jpg}\na.jpg\nb.jpg\n# Title\n:::\n",
    ] {
        let result = extract_shortcodes(md);
        assert!(result.warnings.iter().any(|w| w.contains("`dark=`")), "{md:?}: {:?}", result.warnings);
    }
    let paired = extract_shortcodes(":::hero {image=day.jpg dark=night.jpg}\n# Title\n:::\n");
    assert!(paired.warnings.is_empty(), "{:?}", paired.warnings);
}

#[test]
fn hero_panel_needs_words_and_a_known_value() {
    let bare = extract_shortcodes(":::hero {image=hero.jpg panel=auto}\n:::\n");
    assert!(bare.warnings.iter().any(|w| w.contains("`panel=`") && w.contains("no words")), "{:?}", bare.warnings);
    let odd = extract_shortcodes(":::hero {image=hero.jpg panel=sometimes}\n# Title\n:::\n");
    assert!(odd.warnings.iter().any(|w| w.contains("unrecognized") && w.contains("sometimes")), "{:?}", odd.warnings);
    let fine = extract_shortcodes(":::hero {image=hero.jpg panel=none}\n# Title\n:::\n");
    assert!(fine.warnings.is_empty(), "{:?}", fine.warnings);
}

#[test]
fn hero_fade_takes_top_and_warns_on_anything_else() {
    use crate::ast::{Block, Shortcode};
    let doc = crate::ast::parser::parse(":::hero {image=hero.jpg fade=top}\n# Title\n:::\n");
    let fade = doc.blocks.iter().find_map(|b| match b {
        Block::Shortcode(Shortcode::Hero(h)) => Some(h.fade.clone()),
        _ => None,
    });
    assert_eq!(fade, Some(Some("top".to_string())));
    let fine = extract_shortcodes(":::hero {image=hero.jpg fade=top}\n# Title\n:::\n");
    assert!(fine.warnings.is_empty(), "{:?}", fine.warnings);
    let odd = extract_shortcodes(":::hero {image=hero.jpg fade=bottom}\n# Title\n:::\n");
    assert!(odd.warnings.iter().any(|w| w.contains("unrecognized") && w.contains("fade=bottom")), "{:?}", odd.warnings);
}

#[test]
fn hero_max_height_outside_its_grammar_is_a_problem() {
    for ok in [r#"max-height="clamp(420px, 50vw, 680px)""#, "max-height=30rem"] {
        let fine = extract_shortcodes(&format!(":::hero {{image=hero.jpg {ok}}}\n# Title\n:::\n"));
        assert!(fine.warnings.is_empty(), "{ok}: {:?}", fine.warnings);
    }
    for bad in ["\"calc(100vh - 2rem)\"", "60svh"] {
        let odd = extract_shortcodes(&format!(":::hero {{image=hero.jpg max-height={bad}}}\n# Title\n:::\n"));
        assert_eq!(odd.warnings.iter().filter(|w| w.contains("max-height=") && w.contains("not capped")).count(), 1, "{bad}: {:?}", odd.warnings);
    }
    let doc = crate::ast::parser::parse(":::hero {image=hero.jpg max-height=60svh}\n# Title\n:::\n");
    assert!(doc.blocks.iter().all(|b| !matches!(b, crate::ast::Block::Shortcode(crate::ast::Shortcode::Hero(h)) if h.max_height.is_some())));
}

#[test]
fn hero_unknown_align_value_emits_warning() {
    let md = ":::hero {image=hero.jpg align=middle}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("unrecognized") && w.contains("middle")),
        "expected warning for unknown align value, got: {:?}",
        result.warnings,
    );
    assert_eq!(result.extracted.len(), 1);
}

#[test]
fn hero_align_center_is_recognized() {
    let result = extract_shortcodes(":::hero {image=hero.jpg align=center}\n# Title\n:::\n");
    assert!(result.warnings.is_empty(), "got: {:?}", result.warnings);
}

#[test]
fn placeholder_preserves_block_line_count_for_source_line_accuracy() {
    // A multi-line shortcode must collapse to a placeholder occupying the
    // SAME number of lines, so the post-extraction LineLookup stays line-
    // accurate. Without padding, data-source-line drifts after the block →
    // broken editor↔preview scroll sync (the home-page grid bug).
    let md =
        "# Title\n\n:::grid 3\n[\n![](a.jpg)\n](/x)\n+++\n[\n![](b.jpg)\n](/y)\n:::\n\n## After\n";
    let input_lines = md.lines().count();
    let result = extract_shortcodes(md);
    assert_eq!(
        result.markdown_with_placeholders.lines().count(),
        input_lines,
        "placeholder must preserve the block's line count; got:\n{}",
        result.markdown_with_placeholders
    );
    // The heading after the grid must still be on its original line 13.
    let after_line = result
        .markdown_with_placeholders
        .lines()
        .position(|l| l.contains("## After"))
        .map(|p| p + 1);
    assert_eq!(after_line, Some(13), "## After should stay on line 13");
}

#[test]
fn gallery_with_page_flag_sets_width_page() {
    let md = ":::gallery 3 {page}\nphoto.jpg\n:::\n";
    match first_extracted(md) {
        Shortcode::Gallery(g) => assert_eq!(g.width.as_deref(), Some("page")),
        other => panic!("expected Gallery, got {other:?}"),
    }
}

#[test]
fn gallery_without_width_flag_leaves_width_none() {
    let md = ":::gallery 3\nphoto.jpg\n:::\n";
    match first_extracted(md) {
        Shortcode::Gallery(g) => assert!(g.width.is_none()),
        other => panic!("expected Gallery, got {other:?}"),
    }
}

#[test]
fn grid_with_wide_flag_sets_width_wide() {
    let md = ":::grid {cols=2 wide}\ncell A\n+++\ncell B\n:::\n";
    match first_extracted(md) {
        Shortcode::Grid(g) => assert_eq!(g.width.as_deref(), Some("wide")),
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn grid_with_full_flag_normalizes_to_screen() {
    let md = ":::grid {cols=2 full}\ncell A\n+++\ncell B\n:::\n";
    match first_extracted(md) {
        Shortcode::Grid(g) => assert_eq!(g.width.as_deref(), Some("screen")),
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn grid_without_width_flag_leaves_width_none() {
    let md = ":::grid 2\ncell A\n+++\ncell B\n:::\n";
    match first_extracted(md) {
        Shortcode::Grid(g) => assert!(g.width.is_none()),
        other => panic!("expected Grid, got {other:?}"),
    }
}

// ---- Grid `scroll` (horizontally scrolling row) ----

#[test]
fn grid_with_scroll_flag_sets_scroll_true() {
    let md = ":::grid 3 {scroll}\ncell A\n+++\ncell B\n:::\n";
    match first_extracted(md) {
        Shortcode::Grid(g) => assert!(g.scroll),
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn grid_without_scroll_flag_leaves_scroll_false() {
    let md = ":::grid 3\ncell A\n+++\ncell B\n:::\n";
    match first_extracted(md) {
        Shortcode::Grid(g) => assert!(!g.scroll),
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn grid_scroll_with_label_sets_both() {
    let md = ":::grid 3 {scroll label=\"Related articles\"}\ncell A\n:::\n";
    match first_extracted(md) {
        Shortcode::Grid(g) => {
            assert!(g.scroll);
            assert_eq!(g.label.as_deref(), Some("Related articles"));
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn grid_label_without_scroll_still_parses() {
    // `label` is an ordinary kv attr independent of `scroll`'s bare flag —
    // parsing sets it either way. It is emission (grid_parts.rs) that only
    // acts on it when `scroll` is also set.
    let md = ":::grid 3 {label=\"Ignored\"}\ncell A\n:::\n";
    match first_extracted(md) {
        Shortcode::Grid(g) => {
            assert!(!g.scroll);
            assert_eq!(g.label.as_deref(), Some("Ignored"));
        }
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn scroll_flag_on_gallery_is_recognized_but_inert() {
    // `scroll` is a generic bare flag (attrs.rs), not grid-specific — any
    // shortcode may write it without an `AttrError`. Gallery has no field
    // to read it into, so parsing succeeds and nothing else about the
    // parse changes.
    let md = ":::gallery 3 {scroll}\nphoto.jpg\n:::\n";
    match first_extracted(md) {
        Shortcode::Gallery(g) => {
            assert_eq!(g.columns, Some(3));
            assert!(g.classes.is_empty());
        }
        other => panic!("expected Gallery, got {other:?}"),
    }
}

// ---- Recent (Phase B / Task 4.2) ----

#[test]
fn parses_recent_with_since_and_count() {
    let (sc, warns) = parse_shortcode_block(
        "recent",
        r#"{since="2026-04-01" count="5"}"#,
        "",
        &ParseConfig::default(),
    );
    assert!(warns.warnings.is_empty());
    match sc.expect("expected Some(Shortcode)") {
        Shortcode::Recent(args) => {
            assert_eq!(args.since.as_deref(), Some("2026-04-01"));
            assert_eq!(args.count, Some(5));
            assert!(args.last.is_none());
            assert!(args.fallback_markdown.is_empty());
        }
        other => panic!("expected Recent, got {other:?}"),
    }
}

#[test]
fn parses_recent_with_last_window() {
    let (sc, _) = parse_shortcode_block("recent", r#"{last="month"}"#, "", &ParseConfig::default());
    match sc.expect("expected Some(Shortcode)") {
        Shortcode::Recent(args) => {
            assert_eq!(args.last.as_deref(), Some("month"));
            assert!(args.since.is_none());
            assert!(args.count.is_none());
        }
        other => panic!("expected Recent, got {other:?}"),
    }
}

#[test]
fn captures_recent_body_as_fallback_markdown() {
    let body = "No posts yet. [Follow along](/).";
    let (sc, _) = parse_shortcode_block("recent", "", body, &ParseConfig::default());
    match sc.expect("expected Some(Shortcode)") {
        Shortcode::Recent(args) => {
            assert_eq!(args.fallback_markdown, body);
        }
        other => panic!("expected Recent, got {other:?}"),
    }
}

#[test]
fn recent_with_no_args_yields_all_none() {
    let (sc, warns) = parse_shortcode_block("recent", "", "", &ParseConfig::default());
    assert!(warns.warnings.is_empty());
    match sc.expect("expected Some(Shortcode)") {
        Shortcode::Recent(args) => {
            assert!(args.since.is_none());
            assert!(args.last.is_none());
            assert!(args.count.is_none());
            assert!(args.fallback_markdown.is_empty());
        }
        other => panic!("expected Recent, got {other:?}"),
    }
}

#[test]
fn parses_recent_with_all_three_attrs() {
    let (sc, warns) = parse_shortcode_block(
        "recent",
        r#"{since="2026-01-01" last="month" count="3"}"#,
        "",
        &ParseConfig::default(),
    );
    assert!(warns.warnings.is_empty());
    match sc.expect("expected Some(Shortcode)") {
        Shortcode::Recent(args) => {
            assert_eq!(args.since.as_deref(), Some("2026-01-01"));
            assert_eq!(args.last.as_deref(), Some("month"));
            assert_eq!(args.count, Some(3));
        }
        other => panic!("expected Recent, got {other:?}"),
    }
}

#[test]
fn recent_with_malformed_count_yields_none_count() {
    // Tolerant parsing: a non-numeric count value drops to None
    // rather than failing the whole block. The renderer will fall
    // back to its default (10).
    let (sc, _) = parse_shortcode_block("recent", r#"{count="lots"}"#, "", &ParseConfig::default());
    match sc.expect("expected Some(Shortcode)") {
        Shortcode::Recent(args) => assert!(args.count.is_none()),
        other => panic!("expected Recent, got {other:?}"),
    }
}

#[test]
fn recent_body_is_trimmed() {
    // Surrounding whitespace and trailing newlines do not need to
    // travel as part of the fallback markdown.
    let (sc, _) = parse_shortcode_block(
        "recent",
        "",
        "\n  hello world  \n\n",
        &ParseConfig::default(),
    );
    match sc.expect("expected Some(Shortcode)") {
        Shortcode::Recent(args) => assert_eq!(args.fallback_markdown, "hello world"),
        other => panic!("expected Recent, got {other:?}"),
    }
}

#[test]
fn extracts_recent_end_to_end_with_sentinel() {
    // Full extraction path: `:::recent` opener is recognized as
    // typed-known, gets routed through parse_shortcode_block, and the
    // literal `:::recent` is replaced by a sentinel.
    let md = ":::recent {since=\"2026-04-01\" count=\"5\"}\nNo posts yet.\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Recent(args) => {
            assert_eq!(args.since.as_deref(), Some("2026-04-01"));
            assert_eq!(args.count, Some(5));
            assert_eq!(args.fallback_markdown, "No posts yet.");
        }
        other => panic!("expected Recent, got {other:?}"),
    }
    assert!(!result.markdown_with_placeholders.contains(":::recent"));
    assert!(result
        .markdown_with_placeholders
        .contains(&placeholder_for(&result.nonce, 0)));
}

// ── Inert regions: `:::` that is not live syntax ──────

/// Parse + render the way the build does, so these tests pin the OUTPUT,
/// not just the extraction bookkeeping.
fn render_markdown(md: &str) -> String {
    let doc = crate::ast::parse_with_config(md, &ParseConfig::default());
    super::super::render::render_document(&doc, &super::super::hooks::DefaultHooks::new())
}

#[test]
fn shortcode_inside_an_html_comment_is_not_extracted() {
    // Verbatim from a real regression report: a site
    // parked a gallery inside a TODO comment. The extractor knew about code
    // fences and nothing else, so it extracted the `:::gallery`, replaced
    // lines 2-4 of the comment with a sentinel, and left the comment's own
    // `-->` stranded — pulldown-cmark then read the following prose as part
    // of the unterminated HTML block and the rest of the page vanished.
    let md = "\
# Owner page

<!-- TODO owner assets:
     :::gallery 8
     some-image.jpg
     ::: -->

Real content after the comment.
";
    let result = extract_shortcodes(md);

    // Nothing extracted, and the source round-trips byte-for-byte: the
    // comment still carries its own opener and closer.
    assert!(
        result.extracted.is_empty(),
        "commented-out shortcode must not be extracted, got {:?}",
        result.extracted
    );
    assert_eq!(
        result.markdown_with_placeholders, md,
        "an all-inert `:::` block must round-trip the source unchanged"
    );

    let html = render_markdown(md);

    // (a) no gallery is emitted.
    assert!(
        !html.contains("moss-gallery"),
        "a commented-out `:::gallery` must not render a gallery:\n{html}"
    );
    // (b) the comment structure survives intact — opener, body and closer.
    assert!(
        html.contains("<!-- TODO owner assets:"),
        "comment opener must survive:\n{html}"
    );
    assert!(
        html.contains("::: -->"),
        "comment closer must survive — this is the byte the sentinel \
         splice destroyed:\n{html}"
    );
    // (c) the production symptom: content after the comment still renders.
    assert!(
        html.contains("Real content after the comment."),
        "content after the comment must still render:\n{html}"
    );
    assert!(
        html.contains("<h1"),
        "content before the comment must still render:\n{html}"
    );
}

#[test]
fn a_shortcode_between_the_lines_of_a_raw_html_block_is_rendered_in_place() {
    // No blank lines, so the tag, the sentinel and the closing tag are one
    // HTML block to the Markdown parser.
    let html = render_markdown("<div class=\"wrap\">\n:::grid 2\nLeft\n+++\nRight\n:::\n</div>\n\nAfter.\n");
    assert!(!html.contains("MOSS_SC"), "{html}");
    let (open, grid, close) = (html.find("<div class=\"wrap\">"), html.find("moss-grid"), html.find("</div>\n<p>After."));
    assert!(matches!((open, grid, close), (Some(o), Some(g), Some(c)) if o < g && g < c), "the grid sits inside the author's div: {html}");
    assert!(html.contains("Left") && html.contains("Right"), "{html}");

    // A sentinel an author typed, with a nonce that is not this page's, is text.
    let typed = render_markdown("<div>\n<!--MOSS_SC_00000000_0-->\n</div>\n\n:::grid 2\nLeft\n+++\nRight\n:::\n");
    assert!(typed.contains("<!--MOSS_SC_00000000_0-->"), "{typed}");
}

#[test]
fn commented_out_shortcode_does_not_corrupt_the_comment_it_lives_in() {
    // The same page, written with the closer on its own line — the variant
    // that actually corrupted output before this fix (with `::: -->` on one
    // line the extractor found no closer and bailed to verbatim; with the
    // closer alone it extracted, and the damage was visible in the page).
    //
    // Measured pre-fix output for this input:
    //
    //     <!-- TODO owner assets:
    //     <!--MOSS_SC_d12e59ff_0-->
    //     <p>--&gt;</p>
    //
    // Three separate failures in three lines: the sentinel's own `-->`
    // closed the author's comment early, so (1) the gallery sentinel was
    // swallowed as comment text and `substitute_shortcode_placeholders`
    // never saw it — the whole block silently disappeared; (2) the author's
    // real `-->` leaked into the page as visible text; (3) everything the
    // now-mispaired comment covers goes with it.
    let md = "\
# Owner page

<!-- TODO owner assets:
     :::gallery 8
     some-image.jpg
     :::
-->

Real content after the comment.
";
    let result = extract_shortcodes(md);
    assert!(
        result.extracted.is_empty(),
        "commented-out shortcode must not be extracted, got {:?}",
        result.extracted
    );
    assert_eq!(
        result.markdown_with_placeholders, md,
        "no sentinel may be spliced into an authored comment"
    );

    let html = render_markdown(md);
    assert!(!html.contains("moss-gallery"), "(a) no gallery:\n{html}");
    // (b) the comment round-trips whole, opener through closer.
    assert!(
        html.contains(
            "<!-- TODO owner assets:\n     :::gallery 8\n     some-image.jpg\n     :::\n-->"
        ),
        "(b) the comment must round-trip byte-for-byte:\n{html}"
    );
    assert!(
        !html.contains("MOSS_SC"),
        "(b) no extraction sentinel may leak into the page:\n{html}"
    );
    assert!(
        !html.contains("--&gt;"),
        "(b) the author's `-->` must stay part of the comment, not become \
         escaped body text:\n{html}"
    );
    // (c) the production symptom: content after the comment still renders.
    assert!(
        html.contains("<p>Real content after the comment.</p>"),
        "(c) content after the comment must still render:\n{html}"
    );
}

#[test]
fn shortcode_outside_a_comment_still_extracts_normally() {
    // The other half of the fix: inertness must be scoped to the comment.
    // A live `:::grid` on the same page as a commented-out one still works.
    let md = "\
<!-- TODO: :::gallery 4 -->

:::grid 2
A
+++
B
:::

after
";
    let result = extract_shortcodes(md);
    assert_eq!(
        result.extracted.len(),
        1,
        "exactly the live grid extracts, got {:?}",
        result.extracted
    );
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => assert_eq!(grid.cells.len(), 2),
        other => panic!("expected Grid, got {other:?}"),
    }
    let html = render_markdown(md);
    assert!(html.contains("moss-grid"), "live grid must render:\n{html}");
    assert!(
        !html.contains("moss-gallery"),
        "commented gallery must not render:\n{html}"
    );
    assert!(
        html.contains("after"),
        "trailing content must render:\n{html}"
    );
}

#[test]
fn shortcode_in_an_indented_code_block_is_not_extracted() {
    let md = "How to write a grid:\n\n    :::grid 2\n    A\n    :::\n\nafter\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty(), "indented code is not syntax");
    assert_eq!(result.markdown_with_placeholders, md);
}

#[test]
fn shortcode_in_an_inline_code_span_is_not_extracted() {
    let md = "Type `:::grid 2` to open a grid, then `:::` to close it.\n";
    let result = extract_shortcodes(md);
    assert!(result.extracted.is_empty(), "inline code is not syntax");
    assert_eq!(result.markdown_with_placeholders, md);
}

#[test]
fn indented_shortcode_under_a_list_item_still_extracts() {
    // The false positive that would have been worse than the bug: list-item
    // content is indented, and indenting a shortcode under a bullet must
    // not silently delete it.
    let md = "- intro\n\n    :::buttons\n    [a](/b/)\n    :::\n";
    let result = extract_shortcodes(md);
    assert_eq!(
        result.extracted.len(),
        1,
        "a shortcode indented under a list item is live, got {:?}",
        result.extracted
    );
}

#[test]
fn commented_close_fence_does_not_end_a_live_shortcode() {
    // The closer search consults the same inert map: a `:::` parked in a
    // comment inside the body used to close the block early, stranding the
    // rest of the shortcode as prose.
    let md = ":::grid 2\nA\n<!--\n:::\n-->\n+++\nB\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(result.extracted.len(), 1);
    match &result.extracted[0].shortcode {
        Shortcode::Grid(grid) => assert_eq!(
            grid.cells.len(),
            2,
            "both cells belong to the grid; the commented `:::` is not a closer"
        ),
        other => panic!("expected Grid, got {other:?}"),
    }
}

#[test]
fn everything_after_an_unterminated_html_comment_is_inert() {
    // The one input shape this series changes behavior for. Per CommonMark an
    // unclosed `<!--` runs to end-of-input, so the page tail is comment text —
    // where before, an extraction sentinel's own `-->` could accidentally
    // rescue it. Correct, but silent, so the host warns: see
    // `pipeline::unterminated_comment_warning`.
    let md = "intro\n\n<!-- TODO owner assets\n\n:::grid 2\nA\n:::\n";
    let result = extract_shortcodes(md);
    assert!(
        result.extracted.is_empty(),
        "everything after the unclosed comment is comment text"
    );
    assert_eq!(result.markdown_with_placeholders, md);
}

// ── Structural asset spans (2026-08-03) ──────────────────────────────────
//
// Every span assertion is written `&src[span]` against a literal: the only
// form that proves the offsets are ABSOLUTE in the source, which is the
// whole point of this scanner.

use crate::resolve::md_extract::PathContainer;

fn spans(src: &str) -> Vec<crate::resolve::md_extract::AssetPathSpan> {
    shortcode_asset_spans(src)
}

fn url_raw(u: &crate::ast::url::Url) -> &str {
    match u {
        crate::ast::url::Url::Unresolved(s) => s,
        crate::ast::url::Url::Resolved(r) => &r.href,
    }
}

#[test]
fn gallery_bare_paths_span_exactly() {
    // The riverbend shape: CJK directory-relative bare paths.
    let src = ":::gallery 8 {.profiles}\n關於/頭像-李知安.png\n關於/頭像-李河.png\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 2, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "關於/頭像-李知安.png");
    assert_eq!(&src[s[1].value.clone()], "關於/頭像-李河.png");
    assert_eq!(s[0].path, "關於/頭像-李知安.png");
    assert_eq!(s[0].container, PathContainer::GalleryBody);
    // `outer` is the whole physical line including its terminator.
    assert_eq!(&src[s[0].outer.clone()], "關於/頭像-李知安.png\n");
}

#[test]
fn gallery_bare_path_with_pipe_attrs() {
    let src = ":::gallery\nphoto.jpg|cover top\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "photo.jpg|cover top");
    assert_eq!(s[0].path, "photo.jpg");
    assert_eq!(s[0].attrs, "cover top");
}

#[test]
fn gallery_blank_and_indented_lines() {
    // The indent would read as an indented code block to `inert_regions`;
    // inside a gallery body it is just an indented item, as the parser sees
    // it.
    let src = ":::gallery\n\n    photo.jpg\n\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "photo.jpg", "span starts after the indent");
    assert_eq!(&src[s[0].outer.clone()], "    photo.jpg\n");
}

#[test]
fn gallery_prose_line_emits_no_span() {
    // The emission filter: `parse_gallery_body` still makes an item of a
    // prose line (that is its historical grammar), but prose must never
    // reach the delete-confirmation modal as a "reference".
    let src = ":::gallery\nJust some prose here\nphoto.jpg\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "only the media line, got {s:?}");
    assert_eq!(s[0].path, "photo.jpg");
    let (g, _) = parse_gallery_body("", "Just some prose here\nphoto.jpg", &ParseConfig::default());
    assert_eq!(g.items.len(), 2, "the parser still yields both items");
}

#[test]
fn gallery_wikilink_line_path_is_stripped() {
    let src = ":::gallery\n![[a.png]]\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].path, "a.png", "agrees with the generic token scanner");
    assert_eq!(&src[s[0].value.clone()], "a.png");
}

#[test]
fn gallery_markdown_image_line_spans_the_destination() {
    let src = ":::gallery\n![alt](a.png)\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "a.png");
    assert_eq!(&src[s[0].outer.clone()], "![alt](a.png)\n");
}

#[test]
fn gallery_inside_fence_emits_nothing() {
    let src = "```\n:::gallery\nphoto.jpg\n:::\n```\n";
    assert!(spans(src).is_empty());
}

#[test]
fn gallery_inside_html_comment_emits_nothing() {
    let src = "<!--\n:::gallery\nphoto.jpg\n:::\n-->\n";
    assert!(spans(src).is_empty());
}

#[test]
fn fence_inside_gallery_body_is_still_tracked() {
    // The mask gates OPENERS and CLOSERS, not body lines. Once the gallery
    // opener is live, `parse_gallery_body` makes an item of every non-blank
    // body line — including one inside a ``` fence, which really does render
    // as an image. Masking it would leave the silent rename break intact.
    let src = ":::gallery\n```\nphoto.jpg\n```\nreal.jpg\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 2, "{s:?}");
    assert_eq!(s[0].path, "photo.jpg");
    assert_eq!(s[1].path, "real.jpg");
}

#[test]
fn gallery_nested_in_css_region_is_found() {
    let src = ":::{.wrap}\n::::gallery\nphoto.jpg\n::::\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].path, "photo.jpg");
}

#[test]
fn gallery_nested_in_grid_cell_is_found() {
    // The deliberate SUPERSET over `extract_with_state`, which recurses only
    // into CssRegion and Unknown bodies.
    let src = "::::grid\n:::gallery\nphoto.jpg\n:::\n::::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].path, "photo.jpg");
}

#[test]
fn unclosed_gallery_emits_nothing() {
    let src = ":::gallery\nphoto.jpg\n";
    assert!(spans(src).is_empty());
}

#[test]
fn crlf_source_spans_are_exact() {
    let src = ":::gallery\r\nphoto.jpg\r\n:::\r\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "photo.jpg");
    assert_eq!(&src[s[0].outer.clone()], "photo.jpg\r\n");
}

#[test]
fn hero_image_attr_span() {
    let src = ":::hero {.big image=cover.jpg}\nOverlay copy\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "cover.jpg");
    assert_eq!(s[0].container, PathContainer::ShortcodeAttr { key: "image".into() });
    // `outer` is the whole item, plus a leading space so removing it does
    // not leave a double space inside the braces.
    assert_eq!(&src[s[0].outer.clone()], " image=cover.jpg");
}

#[test]
fn hero_image_attr_quoted_with_pipe_attrs() {
    let src = ":::hero {image=\"cover.jpg|contain top\"}\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "\"cover.jpg|contain top\"");
    assert_eq!(s[0].path, "cover.jpg");
    assert_eq!(s[0].attrs, "contain top");
    assert_eq!(s[0].quote, Some('"'));
}

#[test]
fn hero_multi_line_attr_block_span_is_exact() {
    // Proves `parse_attrs_spanned(&source[brace_start..])` terminates where
    // the gathered-args form would, so the multi-line ladder is not mirrored.
    let src = ":::hero {.big\n  mobile=overlay\n  image=cover.jpg\n}\nOverlay\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "cover.jpg");
}

#[test]
fn hero_malformed_attr_block_emits_no_span_and_parser_falls_back() {
    // `image=a.jpg|contain` is an InvalidKey (the bareword grammar has no
    // `|`), which `parse_hero` swallows via `unwrap_or_default()`.
    let src = ":::hero {image=a.jpg|contain}\n:::\n";
    assert!(spans(src).is_empty(), "{:?}", spans(src));
    assert!(crate::ast::attrs::parse_attrs("{image=a.jpg|contain}").is_err());
}

#[test]
fn hero_directive_line_path_span() {
    let src = ":::hero ./photo.jpg {.big}\nOverlay\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "./photo.jpg");
    assert_eq!(s[0].container, PathContainer::HeroDirective);
}

#[test]
fn hero_body_media_run_spans() {
    let src = ":::hero\nslide-a.jpg\nslide-b.png\nSome overlay prose\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 2, "{s:?}");
    assert_eq!(&src[s[0].value.clone()], "slide-a.jpg");
    assert_eq!(&src[s[1].value.clone()], "slide-b.png");
    assert_eq!(s[0].container, PathContainer::HeroBodyMedia);
}

#[test]
fn hero_prose_ending_in_media_extension_is_not_a_span() {
    // Mirrors `hero_prose_ending_in_media_extension_stays_overlay`.
    let src = ":::hero\nslide-a.jpg\nPhoto: alpine-meadow.jpg\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0].path, "slide-a.jpg");
}

#[test]
fn hero_with_image_attr_emits_no_body_spans() {
    let src = ":::hero {image=cover.jpg}\nslide-b.png\n:::\n";
    let s = spans(src);
    assert_eq!(s.len(), 1, "body lines are overlay when image= is set: {s:?}");
    assert_eq!(s[0].path, "cover.jpg");
}

#[test]
fn spans_agree_with_parsers() {
    // The parity invariant: whatever `shortcode_asset_spans` reports must be
    // what the parsers actually read. Cross-referenced from `parse_hero` and
    // `hero_media_run` — weakening this test is what lets the block-level
    // ladder drift from `extract_with_state`.
    let gallery_cases = [
        ":::gallery\nphoto.jpg\n:::\n",
        ":::gallery 3 {.p}\na.png\nb.png\nc.webm\n:::\n",
        ":::gallery\n![[a.png]]\n![alt](b.png)\nc.png|cover\n:::\n",
        ":::gallery\n\n  indented.png\n\n:::\n",
        ":::gallery\n關於/x.png\n:::\n",
        ":::gallery\na.png\n*Dusk · [Quay](projects/quay.md)*\nb.png\n:::\n",
    ];
    for src in gallery_cases {
        let body: Vec<&str> = src.lines().skip(1).take_while(|l| l.trim() != ":::").collect();
        let (parsed, _) = parse_gallery_body("", &body.join("\n"), &ParseConfig::default());
        let want: Vec<String> = parsed
            .items
            .iter()
            .filter(|it| {
                let raw = url_raw(&it.src);
                crate::ast::extract_hero::is_bare_hero_media(raw) || raw.contains('(')
            })
            .map(|it| crate::media::strip_wikilink(url_raw(&it.src)).to_string())
            .collect();
        let got: Vec<String> = shortcode_asset_spans(src).into_iter().map(|s| s.path).collect();
        assert_eq!(got, want, "gallery parity for {src:?}");
    }

    let hero_cases = [
        ":::hero {image=cover.jpg}\ncopy\n:::\n",
        ":::hero ./photo.jpg\ncopy\n:::\n",
        ":::hero\na.jpg\nb.jpg\ncopy\n:::\n",
        ":::hero\n![[a.png]]\ncopy\n:::\n",
        ":::hero\ncopy only\n:::\n",
        ":::hero {image=day.jpg dark=night.jpg}\ncopy\n:::\n",
        ":::hero\n![Two herons|focus:50%,72%](p.png)\ncopy\n:::\n",
        ":::hero\n![|cover top](a.png)\n![b|focus:10%,20%](b.png)\ncopy\n:::\n",
    ];
    for src in hero_cases {
        let opener = src.lines().next().unwrap();
        let args = opener.trim_start_matches(':').trim_start_matches("hero");
        let body: Vec<&str> = src.lines().skip(1).take_while(|l| l.trim() != ":::").collect();
        let (hero, _) = crate::ast::extract_hero::parse_hero(
            args,
            &body.join("\n"),
            &crate::ast::parser::ParseConfig::default(),
        );
        let mut want: Vec<String> = Vec::new();
        if let Some(u) = &hero.image {
            want.push(crate::media::strip_wikilink(url_raw(u)).to_string());
        }
        if let Some(u) = &hero.dark {
            want.push(crate::media::strip_wikilink(url_raw(u)).to_string());
        }
        want.extend(
            hero.extra_images
                .iter()
                .map(|u| crate::media::strip_wikilink(url_raw(u)).to_string()),
        );
        let got: Vec<String> = shortcode_asset_spans(src).into_iter().map(|s| s.path).collect();
        assert_eq!(got, want, "hero parity for {src:?}");
    }
}

#[test]
fn every_shortcode_kind_url_slot_is_accounted_for() {
    // Derived from `ast::visit::visit_urls_in_shortcode`, the existing SSOT
    // for "which shortcode fields hold a URL". EXHAUSTIVE match, NO wildcard
    // arm: a new `Shortcode` variant with a URL slot fails to COMPILE here
    // rather than going silently untracked by rename.
    use crate::ast::shortcode::Shortcode;

    /// How a variant's URL slots reach rename tracking.
    #[derive(Debug, PartialEq)]
    enum Tracking {
        /// Always written as a markdown token — `extract_md_references` sees it.
        GenericOnly,
        /// Can be written as a bare path — needs `shortcode_asset_spans`.
        Structural,
        /// No URL slots at all.
        None,
    }

    fn classify(sc: &Shortcode) -> Tracking {
        match sc {
            // `visit.rs`: no URLs.
            Shortcode::Recent(_) | Shortcode::Form(_) => Tracking::None,
            // `visit.rs`: item.url — buttons items are `[label](url)` lines.
            Shortcode::Buttons(_) => Tracking::GenericOnly,
            // `visit.rs`: cells are typed blocks; every URL in them came from
            // real markdown inline syntax.
            Shortcode::Grid(_) | Shortcode::Block(_) => Tracking::GenericOnly,
            // `visit.rs`: item.src — a gallery body line may be a bare path.
            Shortcode::Gallery(_) => Tracking::Structural,
            // `visit.rs`: args.image + args.extra_images — `image=` attr,
            // directive-line path, or bare body media lines. `mobile=` is a
            // layout mode, not a path, and is correctly excluded.
            Shortcode::Hero(_) => Tracking::Structural,
        }
    }

    let all = [
        Shortcode::Form(super::super::extract_form::FormShortcode::subscribe()),
        Shortcode::Buttons(Default::default()),
        Shortcode::Gallery(Default::default()),
        Shortcode::Hero(Default::default()),
        Shortcode::Grid(Default::default()),
        Shortcode::Recent(Default::default()),
    ];
    let structural = all
        .iter()
        .filter(|sc| classify(sc) == Tracking::Structural)
        .count();
    assert_eq!(structural, 2, "exactly Gallery and Hero need structural spans");
}

#[test]
fn a_gallery_rename_span_covers_exactly_the_destination() {
    // A span off by the `<`, or by an escape, would rewrite the wrong bytes
    // when the file is renamed.
    for (line, dest) in [
        ("![](photo.jpg)", "photo.jpg"),
        ("  ![a|b](photo%20(1).jpg) | cover", "photo%20(1).jpg"),
        ("![](<photo (1).jpg>)", "photo (1).jpg"),
        ("\t![alt](<photo (1).jpg>)|wide", "photo (1).jpg"),
        (r"![](photo\(1\).jpg)", r"photo\(1\).jpg"),
    ] {
        let span = super::gallery_item_span(line).unwrap_or_else(|| panic!("no span for {line:?}"));
        assert_eq!(&line[span.value.clone()], dest, "{line:?} -> {span:?}");
    }
}

#[test]
fn grid_column_count_is_capped_at_the_stylesheet_maximum_with_a_warning() {
    let at_max = extract_shortcodes(":::grid 6\nA\n+++\nB\n:::\n");
    assert!(at_max.warnings.is_empty(), "{:?}", at_max.warnings);
    match &at_max.extracted[0].shortcode {
        Shortcode::Grid(grid) => assert_eq!(grid.columns, MAX_GRID_COLUMNS),
        _ => panic!("expected a grid"),
    }

    let over = extract_shortcodes(":::grid 9\nA\n+++\nB\n:::\n");
    match &over.extracted[0].shortcode {
        Shortcode::Grid(grid) => assert_eq!(grid.columns, MAX_GRID_COLUMNS),
        _ => panic!("expected a grid"),
    }
    assert!(
        over.warnings.iter().any(|w| w.contains("9 columns")),
        "{:?}",
        over.warnings
    );
}

#[test]
fn hero_header_over_attr_is_parsed() {
    let md = ":::hero {image=hero.jpg header=over}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert_eq!(args.header.as_deref(), Some("over"));
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn hero_header_unknown_value_warns_and_is_ignored() {
    let md = ":::hero {image=hero.jpg header=under}\n# Title\n:::\n";
    let result = extract_shortcodes(md);
    assert!(
        result.warnings.iter().any(|w| w.contains("header=under")),
        "expected an unrecognized-header warning, got {:?}",
        result.warnings
    );
}

#[test]
fn hero_from_attribute_is_parsed() {
    let md = ":::hero {from=\"work/|when:upcoming\" image=a.jpg}\n# Example Show\n:::\n";
    let result = extract_shortcodes(md);
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => {
            assert_eq!(args.from.as_deref(), Some("work/|when:upcoming"));
            assert!(matches!(&args.image, Some(Url::Unresolved(u)) if u == "a.jpg"));
        }
        other => panic!("expected Hero, got {other:?}"),
    }
}

#[test]
fn empty_name_fenced_div_is_recorded_as_a_css_region_with_its_line() {
    let md = "::: {.eyebrow}\nStation 21\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(
        result.css_regions,
        vec![CssRegionSpan { classes: vec!["eyebrow".to_string()], line: 1 }]
    );
}

#[test]
fn css_region_nested_inside_another_region_is_recorded_too() {
    let md = "::: {.outer}\n::: {.inner}\ntext\n:::\n:::\n";
    let result = extract_shortcodes(md);
    assert_eq!(
        result.css_regions,
        vec![
            CssRegionSpan { classes: vec!["outer".to_string()], line: 1 },
            CssRegionSpan { classes: vec!["inner".to_string()], line: 2 },
        ]
    );
}

#[test]
fn css_region_inside_a_fenced_code_block_is_not_recorded() {
    let md = "```md\n::: {.x}\nbody\n:::\n```\n";
    let result = extract_shortcodes(md);
    assert!(result.css_regions.is_empty());
}

#[test]
fn typed_shortcode_with_a_class_is_not_a_css_region() {
    let md = ":::grid {.x}\n:::\n";
    let result = extract_shortcodes(md);
    assert!(result.css_regions.is_empty());
}

#[test]
fn warning_line_offset_shifts_css_region_lines() {
    let md = "intro\n\n::: {.eyebrow}\nbody\n:::\n";
    let config = ParseConfig { warning_line_offset: 10, ..ParseConfig::default() };
    let result = extract_shortcodes_with_config(md, &config);
    assert_eq!(result.css_regions[0].line, 13);
}

#[test]
fn a_button_with_an_attribute_block_is_kept_and_warned_about() {
    let result = extract_shortcodes("::::buttons\n[Alone](/c/){role=secondary}\n::::\n");
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => assert_eq!(args.items.len(), 1),
        other => panic!("expected Buttons, got {other:?}"),
    }
    assert!(
        result.warnings.iter().any(|w| w.contains("[Alone](/c/){role=secondary}") && w.contains("ignores")),
        "{:?}",
        result.warnings
    );
}

#[test]
fn a_buttons_line_that_is_not_a_link_is_named_in_a_warning() {
    let result = extract_shortcodes("::::buttons\n[One](/a/)\nTwo (/b/)\n::::\n");
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => assert_eq!(args.items.len(), 1),
        other => panic!("expected Buttons, got {other:?}"),
    }
    assert!(result.warnings.iter().any(|w| w.contains("Two (/b/)")), "{:?}", result.warnings);
}

#[test]
fn two_links_on_one_buttons_line_are_named_in_a_warning() {
    let result = extract_shortcodes("::::buttons\n[a](/a/) [b](/b/)\n::::\n");
    assert!(result.warnings.iter().any(|w| w.contains("[a](/a/) [b](/b/)") && w.contains("one link per line")), "{:?}", result.warnings);
}

#[test]
fn a_wikilink_buttons_line_is_a_button_with_its_alias_and_slugged_fragment() {
    let result = extract_shortcodes(":::buttons\n[[訂閱|訂閱]]\n[[about#Our Team]]\n[[a]] [[b]]\n:::\n");
    match &result.extracted[0].shortcode {
        Shortcode::Buttons(args) => {
            let items: Vec<_> = args.items.iter().map(|i| (i.text.as_str(), i.url.clone())).collect();
            assert_eq!(items, [("訂閱", Url::unresolved("訂閱")), ("about#Our Team", Url::unresolved("about#our-team"))]);
        }
        other => panic!("expected Buttons, got {other:?}"),
    }
    assert!(result.warnings.iter().any(|w| w.contains("[[a]] [[b]]")), "{:?}", result.warnings);
}

mod plugin_blocks {
    use crate::ast::{parse_with_config, Block, ParseConfig, Shortcode};
    use crate::page::block_names::BlockNames;

    fn parse(markdown: &str, names: &BlockNames) -> crate::ast::Document {
        parse_with_config(markdown, &ParseConfig { blocks: Some(names), ..Default::default() })
    }

    #[test]
    fn a_declared_fence_becomes_a_block_with_its_body_and_line() {
        let names = BlockNames::from_contributions([("catalog", "card")]);
        let doc = parse("# Title\n\n:::card {label=hi}\n**Body**\n:::\n", &names);
        let Block::Shortcode(Shortcode::Block(block)) = &doc.blocks[1] else { panic!("{:?}", doc.blocks) };
        assert_eq!(block.name, "catalog--card");
        assert_eq!(block.attrs, vec![("label".to_string(), "hi".to_string())]);
        assert_eq!(block.line, 3);
        assert!(matches!(block.body[0], Block::Paragraph(_)));
        assert!(doc.warnings.is_empty(), "{:?}", doc.warnings);
    }

    #[test]
    fn unreadable_attributes_are_reported_once_with_their_line() {
        let names = BlockNames::from_contributions([("catalog", "card")]);
        let doc = parse("One.\n\n:::card {to=a@b.example}\nBody.\n:::\n", &names);
        assert_eq!(doc.warnings.len(), 1, "{:?}", doc.warnings);
        assert!(doc.warnings[0].contains("on line 3") && doc.warnings[0].contains("must be quoted"), "{:?}", doc.warnings);
    }

    #[test]
    fn a_nested_block_and_what_the_grammar_cannot_carry_are_reported_at_their_lines() {
        let names = BlockNames::from_contributions([("catalog", "card")]);
        let doc = parse("::::card {.wide-one #x}\n:::card\n:::\n::::\n", &names);
        let Block::Shortcode(Shortcode::Block(outer)) = &doc.blocks[0] else { panic!("{:?}", doc.blocks) };
        assert!(matches!(outer.body[0], Block::Shortcode(Shortcode::Block(_))), "{:?}", outer.body);
        assert!(doc.warnings.iter().any(|w| w.contains("classes, id and width") && w.contains("line 1")), "{:?}", doc.warnings);
        assert!(doc.warnings.iter().any(|w| w.contains("has no content") && w.contains("line 2")), "{:?}", doc.warnings);
    }

    #[test]
    fn a_shared_short_name_keeps_the_body_and_names_the_full_names() {
        let names = BlockNames::from_contributions([("catalog", "card"), ("zeta", "card")]);
        let doc = parse(":::card\nBody.\n:::\n", &names);
        assert!(doc.warnings.iter().any(|w| w.contains("`:::catalog--card` or `:::zeta--card`")), "{:?}", doc.warnings);
        assert!(!matches!(doc.blocks.first(), Some(Block::Shortcode(_))), "{:?}", doc.blocks);
    }

    #[test]
    fn a_block_body_is_walked_like_any_other_container() {
        let names = BlockNames::from_contributions([("catalog", "card")]);
        let doc = parse("::::card\n:::buttons\n[Go](/x)\n:::\n::::\n", &names);
        assert!(crate::ast::has_shortcode_recursive(&doc, crate::ast::ShortcodeKind::Buttons));
    }

    #[test]
    fn an_unknown_fence_says_its_line() {
        let doc = parse("\n\n:::nope\nBody.\n:::\n", &BlockNames::default());
        assert_eq!(doc.warnings, vec!["unknown shortcode `:::nope` on line 3".to_string()]);
    }
}

#[test]
fn block_syntax_goes_and_the_writing_stays() {
    let md = "Intro.\n\n:::hero {image=a.jpg align=bottom\n  dark=auto}\n# Welcome\nA line.\n:::\n\n::::{.band}\n:::grid 2\nOne.\n+++\nTwo.\n:::\n---\nAfter the rule.\n::::\n\n```md\n:::hero {image=b.jpg}\n:::\n```\n\n:::form {#ask}\n- Name *\n:::\n\n:::grid\nunclosed\n";
    let out = without_block_syntax(md);
    assert_eq!(
        out,
        "Intro.\n\n# Welcome\nA line.\n\nOne.\nTwo.\n---\nAfter the rule.\n\n```md\n:::hero {image=b.jpg}\n:::\n```\n\n\n:::grid\nunclosed\n"
    );
}

#[test]
fn a_rule_inside_a_hero_is_the_page_s_own() {
    let md = ":::hero {image=a.jpg}\nTitle\n---\nA line.\n\n---\n\nMore.\n:::\n";
    assert_eq!(without_block_syntax(md), "Title\n---\nA line.\n\n---\n\nMore.\n");
}

#[test]
fn a_word_outside_the_braces_that_a_grid_or_gallery_does_not_read_is_warned_about() {
    let grid = extract_shortcodes(":::grid 2 wide\nA\n+++\nB\n:::\n");
    match &grid.extracted[0].shortcode {
        Shortcode::Grid(g) => assert_eq!((g.columns, g.width.as_deref()), (2, None)),
        other => panic!("expected Grid, got {other:?}"),
    }
    assert!(grid.warnings.iter().any(|w| w.contains("`wide` outside its braces") && w.contains("`:::grid 3 {wide}`")), "{:?}", grid.warnings);

    let unknown = extract_shortcodes(":::grid 2 1:2 roomy\nA\n+++\nB\n:::\n");
    assert_eq!(unknown.warnings.len(), 1, "{:?}", unknown.warnings);
    assert!(unknown.warnings[0].contains("`roomy` outside its braces"), "{:?}", unknown.warnings);

    for (after, word) in [(":::grid {wide} 2\nA\n+++\nB\n:::\n", "`2`"), (":::gallery {wide} 3\na.jpg\n:::\n", "`3`"), (":::gallery 3 {per-line=4}\na.jpg\n:::\n", "`3`"), (":::grid 3 {per-line=2}\nA\n+++\nB\n:::\n", "`3`")] {
        let result = extract_shortcodes(after);
        assert_eq!(result.warnings.len(), 1, "{after}: {:?}", result.warnings);
        assert!(result.warnings[0].contains(word), "{after}: {:?}", result.warnings);
    }

    let gallery = extract_shortcodes(":::gallery 3 wide\na.jpg\n:::\n");
    match &gallery.extracted[0].shortcode {
        Shortcode::Gallery(g) => assert_eq!(g.columns, Some(3)),
        other => panic!("expected Gallery, got {other:?}"),
    }
    assert!(gallery.warnings.iter().any(|w| w.contains("`wide` outside its braces")), "{:?}", gallery.warnings);

    for read in [":::grid 2 1:2 {wide}\nA\n+++\nB\n:::\n", ":::grid 1:2\nA\n+++\nB\n:::\n", ":::gallery rows\na.jpg\n:::\n", ":::gallery 3\na.jpg\n:::\n"] {
        let result = extract_shortcodes(read);
        assert!(result.warnings.is_empty(), "{read}: {:?}", result.warnings);
    }
}

/// An external text cell stays a plain link, title included, for the host's
/// preview card.
#[test]
fn an_external_text_cell_keeps_its_link_title() {
    let md = "::::grid 2\n[Harbour notes](https://example.com/harbour \"Field notes\")\n+++\nright\n::::\n";
    let result = extract_shortcodes(md);
    let Shortcode::Grid(grid) = &result.extracted[0].shortcode else { panic!("{:?}", result.extracted) };
    match grid.cells[0].as_slice() {
        [Block::Paragraph(inlines)] => match inlines.as_slice() {
            [Inline::Link { url, title, .. }] => {
                assert_eq!(url.href(), "https://example.com/harbour");
                assert_eq!(title.as_deref(), Some("Field notes"));
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_center_fence_centres_its_words_and_sets_no_width() {
    let sponsors = "::: {center}\n## Sponsors\n\nDWeb is made possible by our sponsors.\n:::\n";
    let out = extract_shortcodes(sponsors).markdown_with_placeholders;
    assert!(out.contains("<div data-text-align=\"center\">"), "{out}");
    assert!(!out.contains("data-width"), "{out}");
    let wide = extract_shortcodes("::: {wide center}\nText.\n:::\n").markdown_with_placeholders;
    assert!(wide.contains("data-width=\"wide\""), "{wide}");
    assert!(wide.contains("data-text-align=\"center\""), "{wide}");
}

#[test]
fn center_on_a_hero_leaves_its_align_alone() {
    let result = extract_shortcodes(":::hero {image=hero.jpg align=end center}\n# Title\n:::\n");
    match &result.extracted[0].shortcode {
        Shortcode::Hero(args) => assert_eq!(args.align.as_deref(), Some("end")),
        other => panic!("expected Hero, got {other:?}"),
    }
    assert!(!result.markdown_with_placeholders.contains("data-text-align"), "{}", result.markdown_with_placeholders);
}
