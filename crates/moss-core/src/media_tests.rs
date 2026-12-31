use super::*;

// -- Fit ----------------------------------------------------------------

#[test]
fn test_fit_to_css_value() {
    assert_eq!(Fit::Cover.to_css_value(), "cover");
    assert_eq!(Fit::Contain.to_css_value(), "contain");
    assert_eq!(Fit::Fill.to_css_value(), "fill");
    assert_eq!(Fit::None.to_css_value(), "none");
    assert_eq!(Fit::ScaleDown.to_css_value(), "scale-down");
}

#[test]
fn test_fit_from_keyword() {
    assert_eq!(Fit::from_keyword("cover"), Some(Fit::Cover));
    assert_eq!(Fit::from_keyword("contain"), Some(Fit::Contain));
    assert_eq!(Fit::from_keyword("fill"), Some(Fit::Fill));
    assert_eq!(Fit::from_keyword("none"), Some(Fit::None));
    assert_eq!(Fit::from_keyword("scale-down"), Some(Fit::ScaleDown));
    assert_eq!(Fit::from_keyword("scaledown"), Some(Fit::ScaleDown));
}

#[test]
fn test_fit_from_keyword_case_insensitive() {
    assert_eq!(Fit::from_keyword("COVER"), Some(Fit::Cover));
    assert_eq!(Fit::from_keyword("Contain"), Some(Fit::Contain));
    assert_eq!(Fit::from_keyword("Scale-Down"), Some(Fit::ScaleDown));
    assert_eq!(Fit::from_keyword("SCALEDOWN"), Some(Fit::ScaleDown));
}

#[test]
fn test_fit_from_keyword_unknown() {
    assert_eq!(Fit::from_keyword("zoom"), None);
    assert_eq!(Fit::from_keyword(""), None);
    assert_eq!(Fit::from_keyword("cover "), None); // trailing space — not trimmed
}

// -- AlignSide ----------------------------------------------------------

#[test]
fn test_align_side_from_keyword() {
    assert_eq!(AlignSide::from_keyword("align-left"), Some(AlignSide::Left));
    assert_eq!(
        AlignSide::from_keyword("align-right"),
        Some(AlignSide::Right)
    );
    // WordPress-style unhyphenated alias.
    assert_eq!(AlignSide::from_keyword("alignleft"), Some(AlignSide::Left));
    assert_eq!(
        AlignSide::from_keyword("alignright"),
        Some(AlignSide::Right)
    );
    // Case-insensitive.
    assert_eq!(AlignSide::from_keyword("ALIGN-LEFT"), Some(AlignSide::Left));
    assert_eq!(
        AlignSide::from_keyword("AlignRight"),
        Some(AlignSide::Right)
    );
    // Empty input never matches.
    assert_eq!(AlignSide::from_keyword(""), None);
}

#[test]
fn test_align_side_from_keyword_bare_directional() {
    // Bare `left` / `right` are accepted as the value of an explicit
    // `align=` key (TitleParams), where the
    // key disambiguates from Position context. The existing pipe-
    // keyword space-separated parser (`parse_media_attrs`) still tries
    // Position::from_keyword first and never reaches AlignSide for
    // bare directionals — see test_parse_attrs_bare_left_is_position.
    assert_eq!(AlignSide::from_keyword("left"), Some(AlignSide::Left));
    assert_eq!(AlignSide::from_keyword("right"), Some(AlignSide::Right));
    assert_eq!(AlignSide::from_keyword("LEFT"), Some(AlignSide::Left));
    assert_eq!(AlignSide::from_keyword("Right"), Some(AlignSide::Right));
}

#[test]
fn test_parse_attrs_bare_left_is_position() {
    // In the pipe-keyword (`![[img|cover left]]`) parser, bare `left`
    // / `right` resolve as Position (object-position keyword), NOT as
    // AlignSide. Position::from_keyword is tried first in
    // `parse_media_attrs`; this test pins that ordering invariant so
    // a future refactor that re-orders the matchers will fail loudly.
    let attrs = parse_media_attrs("left");
    assert_eq!(attrs.position, Some(Position::Left));
    assert_eq!(attrs.align, None);

    let attrs = parse_media_attrs("right");
    assert_eq!(attrs.position, Some(Position::Right));
    assert_eq!(attrs.align, None);
}

#[test]
fn test_align_side_css_class() {
    assert_eq!(AlignSide::Left.css_class(), "moss-align-left");
    assert_eq!(AlignSide::Right.css_class(), "moss-align-right");
}

// -- Position -----------------------------------------------------------

#[test]
fn test_position_to_css_value() {
    assert_eq!(Position::Center.to_css_value(), "center");
    assert_eq!(Position::Left.to_css_value(), "left");
    assert_eq!(Position::Right.to_css_value(), "right");
    assert_eq!(Position::Top.to_css_value(), "top");
    assert_eq!(Position::Bottom.to_css_value(), "bottom");
    assert_eq!(Position::TopLeft.to_css_value(), "top left");
    assert_eq!(Position::TopRight.to_css_value(), "top right");
    assert_eq!(Position::BottomLeft.to_css_value(), "bottom left");
    assert_eq!(Position::BottomRight.to_css_value(), "bottom right");
}

#[test]
fn test_position_from_keyword_single() {
    assert_eq!(Position::from_keyword("center"), Some(Position::Center));
    assert_eq!(Position::from_keyword("left"), Some(Position::Left));
    assert_eq!(Position::from_keyword("right"), Some(Position::Right));
    assert_eq!(Position::from_keyword("top"), Some(Position::Top));
    assert_eq!(Position::from_keyword("bottom"), Some(Position::Bottom));
}

#[test]
fn test_position_from_keyword_compound() {
    // Hyphenated
    assert_eq!(Position::from_keyword("top-left"), Some(Position::TopLeft));
    assert_eq!(
        Position::from_keyword("top-right"),
        Some(Position::TopRight)
    );
    assert_eq!(
        Position::from_keyword("bottom-left"),
        Some(Position::BottomLeft)
    );
    assert_eq!(
        Position::from_keyword("bottom-right"),
        Some(Position::BottomRight)
    );

    // Concatenated
    assert_eq!(Position::from_keyword("topleft"), Some(Position::TopLeft));
    assert_eq!(
        Position::from_keyword("bottomright"),
        Some(Position::BottomRight)
    );

    // Space-separated (used when caller pre-joins tokens)
    assert_eq!(Position::from_keyword("top left"), Some(Position::TopLeft));
    assert_eq!(
        Position::from_keyword("bottom right"),
        Some(Position::BottomRight)
    );
}

#[test]
fn test_position_from_keyword_case_insensitive() {
    assert_eq!(Position::from_keyword("CENTER"), Some(Position::Center));
    assert_eq!(Position::from_keyword("Top-Left"), Some(Position::TopLeft));
    assert_eq!(
        Position::from_keyword("BOTTOMRIGHT"),
        Some(Position::BottomRight)
    );
}

#[test]
fn test_position_from_keyword_unknown() {
    assert_eq!(Position::from_keyword("middle"), None);
    assert_eq!(Position::from_keyword(""), None);
}

#[test]
fn test_position_from_focus() {
    let pos = Position::from_keyword("focus:20%,62%");
    assert_eq!(pos, Some(Position::Focus(20, 62)));
    assert_eq!(pos.unwrap().to_css_value(), "20% 62%");
    assert_eq!(
        Position::from_keyword("FOCUS:0%,100%"),
        Some(Position::Focus(0, 100))
    );
}

#[test]
fn test_position_from_focus_rejects_malformed() {
    assert_eq!(Position::from_keyword("focus:101%,0%"), None);
    assert_eq!(Position::from_keyword("focus:20%"), None);
    assert_eq!(Position::from_keyword("focus:a%,b%"), None);
    assert_eq!(Position::from_keyword("20%,62%"), None);
}

#[test]
fn test_parse_media_attrs_focus_with_fit() {
    let attrs = parse_media_attrs("cover focus:50%,42%");
    assert_eq!(attrs.fit, Some(Fit::Cover));
    assert_eq!(attrs.position, Some(Position::Focus(50, 42)));
}

#[test]
fn test_parse_media_attrs_bare_width_is_not_a_position() {
    let attrs = parse_media_attrs("40%");
    assert_eq!(attrs.position, None);
}

// -- MediaAttrs ---------------------------------------------------------

#[test]
fn test_media_attrs_is_empty() {
    let empty = MediaAttrs {
        fit: None,
        position: None,
        align: None,
        color: None,
        class_names: Vec::new(),
        extra_attrs: BTreeMap::new(),
    };
    assert!(empty.is_empty());

    let with_fit = MediaAttrs {
        fit: Some(Fit::Cover),
        position: None,
        align: None,
        color: None,
        class_names: Vec::new(),
        extra_attrs: BTreeMap::new(),
    };
    assert!(!with_fit.is_empty());

    let with_pos = MediaAttrs {
        fit: None,
        position: Some(Position::Center),
        align: None,
        color: None,
        class_names: Vec::new(),
        extra_attrs: BTreeMap::new(),
    };
    assert!(!with_pos.is_empty());
}

#[test]
fn test_to_inline_style_empty() {
    let attrs = MediaAttrs {
        fit: None,
        position: None,
        align: None,
        color: None,
        class_names: Vec::new(),
        extra_attrs: BTreeMap::new(),
    };
    assert_eq!(attrs.to_inline_style(), None);
}

#[test]
fn test_to_inline_style_fit_only() {
    let attrs = MediaAttrs {
        fit: Some(Fit::Contain),
        position: None,
        align: None,
        color: None,
        class_names: Vec::new(),
        extra_attrs: BTreeMap::new(),
    };
    assert_eq!(attrs.to_inline_style(), Some("object-fit:contain".into()));
}

#[test]
fn test_to_inline_style_position_only() {
    let attrs = MediaAttrs {
        fit: None,
        position: Some(Position::Left),
        align: None,
        color: None,
        class_names: Vec::new(),
        extra_attrs: BTreeMap::new(),
    };
    assert_eq!(attrs.to_inline_style(), Some("object-position:left".into()));
}

#[test]
fn test_to_inline_style_both() {
    let attrs = MediaAttrs {
        fit: Some(Fit::Cover),
        position: Some(Position::TopLeft),
        align: None,
        color: None,
        class_names: Vec::new(),
        extra_attrs: BTreeMap::new(),
    };
    assert_eq!(
        attrs.to_inline_style(),
        Some("object-fit:cover;object-position:top left".into())
    );
}

// -- strip_wikilink -----------------------------------------------------

#[test]
fn test_strip_wikilink_with_brackets() {
    assert_eq!(strip_wikilink("[[photo.jpg]]"), "photo.jpg");
    assert_eq!(strip_wikilink("[[path/to/image.png]]"), "path/to/image.png");
}

#[test]
fn test_strip_wikilink_without_brackets() {
    assert_eq!(strip_wikilink("photo.jpg"), "photo.jpg");
    assert_eq!(strip_wikilink("path/to/image.png"), "path/to/image.png");
}

#[test]
fn test_strip_wikilink_with_pipe() {
    assert_eq!(strip_wikilink("[[photo.jpg|cover]]"), "photo.jpg|cover");
}

#[test]
fn test_strip_wikilink_with_whitespace() {
    assert_eq!(strip_wikilink("  [[photo.jpg]]  "), "photo.jpg");
}

#[test]
fn test_strip_wikilink_partial_brackets() {
    // Only opening bracket — no stripping.
    assert_eq!(strip_wikilink("[[photo.jpg"), "[[photo.jpg");
    // Only closing bracket — no stripping.
    assert_eq!(strip_wikilink("photo.jpg]]"), "photo.jpg]]");
}

#[test]
fn test_strip_wikilink_empty() {
    assert_eq!(strip_wikilink("[[]]"), "");
    assert_eq!(strip_wikilink(""), "");
}

// -- split_pipe ---------------------------------------------------------

#[test]
fn test_split_pipe_with_pipe() {
    assert_eq!(split_pipe("photo.jpg|cover"), ("photo.jpg", "cover"));
    assert_eq!(
        split_pipe("path/to/img.png|contain center"),
        ("path/to/img.png", "contain center")
    );
}

#[test]
fn test_split_pipe_no_pipe() {
    assert_eq!(split_pipe("photo.jpg"), ("photo.jpg", ""));
    assert_eq!(split_pipe(""), ("", ""));
}

#[test]
fn test_split_pipe_multiple_pipes() {
    // Only split on the first pipe.
    assert_eq!(split_pipe("a|b|c"), ("a", "b|c"));
}

#[test]
fn test_split_pipe_pipe_at_edges() {
    assert_eq!(split_pipe("|cover"), ("", "cover"));
    assert_eq!(split_pipe("photo.jpg|"), ("photo.jpg", ""));
}

// -- parse_media_attrs --------------------------------------------------

#[test]
fn test_parse_attrs_fit_only() {
    let attrs = parse_media_attrs("cover");
    assert_eq!(attrs.fit, Some(Fit::Cover));
    assert_eq!(attrs.position, None);
}

#[test]
fn test_parse_attrs_position_only() {
    let attrs = parse_media_attrs("center");
    assert_eq!(attrs.fit, None);
    assert_eq!(attrs.position, Some(Position::Center));
}

#[test]
fn test_parse_attrs_fit_and_position() {
    let attrs = parse_media_attrs("contain left");
    assert_eq!(attrs.fit, Some(Fit::Contain));
    assert_eq!(attrs.position, Some(Position::Left));
}

#[test]
fn test_parse_attrs_two_word_position() {
    let attrs = parse_media_attrs("top left");
    assert_eq!(attrs.fit, None);
    assert_eq!(attrs.position, Some(Position::TopLeft));

    let attrs2 = parse_media_attrs("cover bottom right");
    assert_eq!(attrs2.fit, Some(Fit::Cover));
    assert_eq!(attrs2.position, Some(Position::BottomRight));
}

#[test]
fn test_parse_attrs_hyphenated_compound_position() {
    let attrs = parse_media_attrs("top-right");
    assert_eq!(attrs.fit, None);
    assert_eq!(attrs.position, Some(Position::TopRight));

    let attrs2 = parse_media_attrs("fill bottom-left");
    assert_eq!(attrs2.fit, Some(Fit::Fill));
    assert_eq!(attrs2.position, Some(Position::BottomLeft));
}

#[test]
fn test_parse_attrs_unknown_tokens_ignored() {
    let attrs = parse_media_attrs("cover unknown-token left");
    assert_eq!(attrs.fit, Some(Fit::Cover));
    assert_eq!(attrs.position, Some(Position::Left));
}

#[test]
fn test_parse_attrs_empty_string() {
    let attrs = parse_media_attrs("");
    assert!(attrs.is_empty());
}

#[test]
fn test_parse_attrs_only_whitespace() {
    let attrs = parse_media_attrs("   ");
    assert!(attrs.is_empty());
}

#[test]
fn test_parse_attrs_all_unknown() {
    let attrs = parse_media_attrs("foo bar baz");
    assert!(attrs.is_empty());
}

#[test]
fn test_parse_attrs_case_insensitive() {
    let attrs = parse_media_attrs("COVER CENTER");
    assert_eq!(attrs.fit, Some(Fit::Cover));
    assert_eq!(attrs.position, Some(Position::Center));
}

#[test]
fn test_parse_attrs_last_wins_for_duplicates() {
    // If multiple fit keywords appear, the last one wins.
    let attrs = parse_media_attrs("cover contain");
    assert_eq!(attrs.fit, Some(Fit::Contain));
}

#[test]
fn test_parse_attrs_scale_down() {
    let attrs = parse_media_attrs("scale-down");
    assert_eq!(attrs.fit, Some(Fit::ScaleDown));
}

// -- html_escape --------------------------------------------------

#[test]
fn the_escapers_differ_only_in_quotes_and_the_apostrophe() {
    let s = r#"a & b < c > "d" 'e'"#;
    assert_eq!(html_escape(s), "a &amp; b &lt; c &gt; &quot;d&quot; &#39;e&#39;");
    assert_eq!(html_escape_attr(s), "a &amp; b &lt; c &gt; &quot;d&quot; 'e'");
    assert_eq!(html_escape_text(s), r#"a &amp; b &lt; c &gt; "d" 'e'"#);
    assert_eq!(xml_escape(s), "a &amp; b &lt; c &gt; &quot;d&quot; &apos;e&apos;");
}

#[test]
fn test_html_escape_basic() {
    assert_eq!(html_escape("hello"), "hello");
    assert_eq!(html_escape("a&b"), "a&amp;b");
    assert_eq!(html_escape("a\"b"), "a&quot;b");
    assert_eq!(html_escape("a'b"), "a&#39;b");
    assert_eq!(html_escape("a<b>c"), "a&lt;b&gt;c");
    assert_eq!(
        html_escape("<div class=\"x\">&'</div>"),
        "&lt;div class=&quot;x&quot;&gt;&amp;&#39;&lt;/div&gt;"
    );
}

#[test]
fn test_parse_media_attrs_align_alone() {
    let attrs = parse_media_attrs("align-left");
    assert_eq!(attrs.align, Some(AlignSide::Left));
    assert_eq!(attrs.fit, None);
    assert_eq!(attrs.position, None);
}

#[test]
fn test_parse_media_attrs_align_with_cover() {
    // Order-free composition with Fit.
    let a = parse_media_attrs("cover align-right");
    assert_eq!(a.fit, Some(Fit::Cover));
    assert_eq!(a.align, Some(AlignSide::Right));

    let b = parse_media_attrs("align-right cover");
    assert_eq!(b, a);
}

#[test]
fn test_parse_media_attrs_align_last_wins() {
    // Contradictory align keywords resolve last-wins (no error, no warning).
    // Locked here so a future refactor can't silently flip to first-wins or
    // None-on-conflict.
    let attrs = parse_media_attrs("align-left align-right");
    assert_eq!(attrs.align, Some(AlignSide::Right));

    let attrs = parse_media_attrs("align-right align-left");
    assert_eq!(attrs.align, Some(AlignSide::Left));
}


// -- Placement ---------------------------------------------------------

#[test]
fn placement_reads_each_vocabulary_on_its_own() {
    let (p, rest) = extract_placement_from_alias("wide");
    assert_eq!(p.width, Some("wide"));
    assert_eq!(rest, "");

    let (p, rest) = extract_placement_from_alias("full");
    assert_eq!(p.width, Some("screen"), "`full` canonicalises to `screen`");
    assert_eq!(rest, "");

    let (p, rest) = extract_placement_from_alias("align-right");
    assert_eq!(p.align, Some(AlignSide::Right));
    assert_eq!(rest, "");

    let (p, rest) = extract_placement_from_alias("40%");
    assert_eq!(p.size.as_deref(), Some("40%"));
    assert_eq!(rest, "");
}

#[test]
fn placement_accumulates_across_segments_instead_of_stopping_at_the_first() {
    let (p, rest) = extract_placement_from_alias("align-right|33%|A caption");
    assert_eq!(p.align, Some(AlignSide::Right));
    assert_eq!(p.size.as_deref(), Some("33%"));
    assert_eq!(rest, "A caption");
}

#[test]
fn placement_earlier_segment_wins_over_a_later_one() {
    let (p, _) = extract_placement_from_alias("wide|page");
    assert_eq!(p.width, Some("wide"));
    let (p, _) = extract_placement_from_alias("align-left|align-right");
    assert_eq!(p.align, Some(AlignSide::Left));
}

#[test]
fn placement_matches_the_whole_segment_before_its_tokens() {
    // "55 %" is one percent with a stray space, not the two tokens "55"
    // and "%" — `parse_image_width` tolerates it and so must this.
    let (p, rest) = extract_placement_from_alias("55 %|Caption");
    assert_eq!(p.size.as_deref(), Some("55%"));
    assert_eq!(rest, "Caption");
}

#[test]
fn placement_shares_a_segment_with_image_display_keywords() {
    // One segment, two vocabularies: the placement half is taken, the
    // object-fit half is handed back for the image to parse.
    let (p, rest) = extract_placement_from_alias("align-right cover");
    assert_eq!(p.align, Some(AlignSide::Right));
    assert_eq!(rest, "cover");

    let (p, rest) = extract_placement_from_alias("wide cover");
    assert_eq!(p.width, Some("wide"));
    assert_eq!(rest, "cover");

    // A two-word object-position stays whole in the remainder.
    let (p, rest) = extract_placement_from_alias("33% top left");
    assert_eq!(p.size.as_deref(), Some("33%"));
    assert_eq!(rest, "top left");
}

#[test]
fn placement_leaves_prose_alone() {
    // Every one of these contains a word that is placement vocabulary on
    // its own; none of them is placement.
    for prose in [
        "The page was left open",
        "Caption 55%",
        "A wide view of the bay",
    ] {
        let (p, rest) = extract_placement_from_alias(prose);
        assert!(p.is_empty(), "{prose:?} should carry no placement, got {p:?}");
        assert_eq!(rest, prose);
    }
}

#[test]
fn placement_leaves_bare_left_and_right_to_object_position() {
    // `![[hero.jpg|left]]` has positioned the crop since before alignment
    // existed; only the `align-` spellings float.
    for tok in ["left", "right", "top", "bottom", "center"] {
        let (p, rest) = extract_placement_from_alias(tok);
        assert!(p.is_empty(), "{tok:?} must not be read as alignment");
        assert_eq!(rest, tok);
    }
}

// -- match_width_token / extract_width_from_alias ---------------------

#[test]
fn test_match_width_token_recognized() {
    assert_eq!(match_width_token("body"), Some("body"));
    assert_eq!(match_width_token("wide"), Some("wide"));
    assert_eq!(match_width_token("page"), Some("page"));
    assert_eq!(match_width_token("screen"), Some("screen"));
    // `full` is the author-facing alias for `screen` (canonical value).
    assert_eq!(match_width_token("full"), Some("screen"));
}

#[test]
fn test_match_width_token_rejects_non_width() {
    assert_eq!(match_width_token(""), None);
    assert_eq!(match_width_token("BODY"), None);
    assert_eq!(match_width_token("widely"), None);
    // Multi-token strings are exact-match only — no caption shadowing.
    assert_eq!(match_width_token("wide angle"), None);
    // Display keywords aren't width tokens.
    assert_eq!(match_width_token("contain"), None);
    assert_eq!(match_width_token("left"), None);
}

#[test]
fn test_extract_width_from_alias_single_segment_width() {
    let (w, rest) = extract_width_from_alias("full");
    assert_eq!(w, Some("screen"));
    assert_eq!(rest, "");
}

#[test]
fn test_extract_width_from_alias_caption_only() {
    // No width token — alias passes through unchanged.
    let (w, rest) = extract_width_from_alias("A beautiful sunset");
    assert_eq!(w, None);
    assert_eq!(rest, "A beautiful sunset");
}

#[test]
fn test_extract_width_from_alias_caption_then_width() {
    // Multi-pipe alias `caption|full` (the wikilink parser hands us
    // the post-first-`|` slice intact).
    let (w, rest) = extract_width_from_alias("A nice photo|full");
    assert_eq!(w, Some("screen"));
    assert_eq!(rest, "A nice photo");
}

#[test]
fn test_extract_width_from_alias_width_then_caption() {
    let (w, rest) = extract_width_from_alias("wide|A nice photo");
    assert_eq!(w, Some("wide"));
    assert_eq!(rest, "A nice photo");
}

#[test]
fn test_extract_width_from_alias_caption_with_width_word_not_shadowed() {
    // The phrase "caption that says wide" must NOT trigger width
    // recognition — a width token only fires when an entire alias
    // segment is exactly the token.
    let (w, rest) = extract_width_from_alias("caption that says wide");
    assert_eq!(w, None);
    assert_eq!(rest, "caption that says wide");
}

#[test]
fn test_extract_width_from_alias_only_first_width_extracted() {
    // If two width tokens appear, only the first one is canonical-ised;
    // the second stays in the caption text. Authors writing two width
    // tokens is malformed input, and rather than silently merging we
    // preserve the surplus for diagnostic visibility downstream.
    let (w, rest) = extract_width_from_alias("full|wide");
    assert_eq!(w, Some("screen"));
    assert_eq!(rest, "wide");
}

#[test]
fn test_extract_width_from_alias_segment_whitespace_trimmed() {
    // Authors who write `caption | full` should still get width
    // recognition — leading/trailing whitespace on a segment is
    // ignored for the token check but preserved in the rejoined rest.
    let (w, rest) = extract_width_from_alias("caption | full");
    assert_eq!(w, Some("screen"));
    assert_eq!(rest, "caption ");
}

// -- MediaAttrs passthroughs: class_names + extra_attrs ----------------

#[test]
fn test_media_attrs_class_names_preserved() {
    // Author-provided class names (not in moss vocabulary) survive on
    // MediaAttrs; `class_attr()` composes the final class list.
    let attrs = MediaAttrs {
        fit: None,
        position: None,
        align: None,
        color: None,
        class_names: vec!["theme-rounded".to_string(), "shadow-lg".to_string()],
        extra_attrs: BTreeMap::new(),
    };
    assert!(!attrs.is_empty());
    assert_eq!(
        attrs.class_attr(),
        Some("theme-rounded shadow-lg".to_string())
    );
}

#[test]
fn test_media_attrs_class_names_compose_with_align() {
    // align (typed) and class_names (passthrough) compose into the same
    // class list. `class_attr()` recomposes them into the final
    // `class="moss-image moss-align-left theme-rounded"`.
    let attrs = MediaAttrs {
        fit: None,
        position: None,
        align: Some(AlignSide::Left),
        color: None,
        class_names: vec!["theme-rounded".to_string()],
        extra_attrs: BTreeMap::new(),
    };
    assert_eq!(
        attrs.class_attr(),
        Some("moss-align-left theme-rounded".to_string())
    );
}

#[test]
fn test_media_attrs_extra_attrs_non_empty() {
    // extra_attrs make MediaAttrs non-empty so callers know to round-trip
    // them through the wikilink title-params channel.
    let mut extras = BTreeMap::new();
    extras.insert("data-zoom".to_string(), "true".to_string());
    extras.insert("data-id".to_string(), "42".to_string());
    let attrs = MediaAttrs {
        fit: None,
        position: None,
        align: None,
        color: None,
        class_names: vec![],
        extra_attrs: extras,
    };
    assert!(!attrs.is_empty());
    // BTreeMap iteration is deterministic alphabetical (data-id < data-zoom).
    let keys: Vec<&str> = attrs.extra_attrs.keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["data-id", "data-zoom"]);
}

// -- classify_alias_segment / read_image_words --------------------------

#[test]
fn each_segment_is_placement_display_or_caption() {
    assert!(matches!(classify_alias_segment("wide"), AliasSegment::Placement(p, rest) if p.width == Some("wide") && rest.is_empty()));
    assert!(matches!(classify_alias_segment("align-left 40%"), AliasSegment::Placement(p, _) if p.size.as_deref() == Some("40%")));
    assert!(matches!(classify_alias_segment("wide cover"), AliasSegment::Placement(_, rest) if rest == "cover"));
    for display in ["cover", "contain", "top left", "focus:20%,62%", "left", "contain bottom-right"] {
        assert_eq!(classify_alias_segment(display), AliasSegment::Display(display.to_string()), "{display}");
    }
    for caption in ["My nice photo", "left side", "contian", "", "focus:200%,1%"] {
        assert_eq!(classify_alias_segment(caption), AliasSegment::Caption(caption.to_string()), "{caption:?}");
    }
}

#[test]
fn a_dark_segment_names_the_twin_and_is_not_caption_text() {
    assert_eq!(classify_alias_segment("dark: window-dark.png"), AliasSegment::Dark("window-dark.png".to_string()));
    let words = read_image_words("wide|dark:window-dark.png|The settings window");
    assert_eq!(words.dark.as_deref(), Some("window-dark.png"));
    assert_eq!(words.caption, "The settings window");
    assert_eq!(words.placement.width, Some("wide"));
    // A caption that happens to open with the word is still a caption.
    let words = read_image_words("dark: the night shift");
    assert_eq!((words.dark, words.caption.as_str()), (None, "dark: the night shift"));
}

#[test]
fn read_image_words_sorts_every_segment() {
    let words = read_image_words("focus:20%,62%|A caption");
    assert_eq!((words.display.as_str(), words.caption.as_str()), ("focus:20%,62%", "A caption"));
    assert_eq!(words.image_display().to_inline_style().as_deref(), Some("object-position:20% 62%"));

    let words = read_image_words("Title page|contain|wide");
    assert_eq!(words.placement.width, Some("wide"));
    assert_eq!((words.display.as_str(), words.caption.as_str()), ("contain", "Title page"));

    // Unknown words stay caption, and an all-caption pipe is unchanged.
    assert_eq!(read_image_words("contain color=black").caption, "contain color=black");
    assert_eq!(read_image_words("A|B").caption, "A|B");
    assert_eq!(read_image_words("").caption, "");
}

// -- parse_image_width -------------------------------------------------

#[test]
fn parse_image_width_named_tokens() {
    assert_eq!(parse_image_width("wide").as_deref(), Some("wide"));
    assert_eq!(parse_image_width("full").as_deref(), Some("screen")); // alias
    assert_eq!(parse_image_width("body").as_deref(), Some("body"));
}

#[test]
fn parse_image_width_percent() {
    assert_eq!(parse_image_width("55%").as_deref(), Some("55%"));
    assert_eq!(parse_image_width("100%").as_deref(), Some("100%"));
    assert_eq!(parse_image_width(" 40% ").as_deref(), Some("40%")); // trimmed
}

#[test]
fn parse_image_width_clamps_and_rejects() {
    assert_eq!(parse_image_width("150%").as_deref(), Some("100%")); // clamp > 100
    assert_eq!(parse_image_width("0%"), None); // reject <= 0
    assert_eq!(parse_image_width("-5%"), None); // reject negative
    assert_eq!(parse_image_width("50.5%").as_deref(), Some("50.5%")); // f32 ok
}

#[test]
fn parse_image_width_rejects_non_width() {
    assert_eq!(parse_image_width("wide angle photo"), None); // multi-word caption
    assert_eq!(parse_image_width("200x150"), None); // box sizing not a figure width
    assert_eq!(parse_image_width("hello"), None);
    assert_eq!(parse_image_width(""), None);
}

// -- set_image_width ---------------------------------------------------

#[test]
fn set_image_width_standard_markdown() {
    // add to a bare image
    assert_eq!(
        set_image_width("![alt](pic.jpg)", Some("55%")),
        "![alt|55%](pic.jpg)"
    );
    // replace an existing percent
    assert_eq!(
        set_image_width("![alt|30%](pic.jpg)", Some("55%")),
        "![alt|55%](pic.jpg)"
    );
    // replace an existing named token
    assert_eq!(
        set_image_width("![alt|wide](pic.jpg)", Some("55%")),
        "![alt|55%](pic.jpg)"
    );
    // remove (double-click reset)
    assert_eq!(
        set_image_width("![alt|55%](pic.jpg)", None),
        "![alt](pic.jpg)"
    );
    // add to empty-alt image
    assert_eq!(
        set_image_width("![](pic.jpg)", Some("55%")),
        "![|55%](pic.jpg)"
    );
    // preserve a caption segment
    assert_eq!(
        set_image_width("![My cap|30%](pic.jpg)", Some("55%")),
        "![My cap|55%](pic.jpg)"
    );
}

#[test]
fn set_image_width_wikilink() {
    assert_eq!(
        set_image_width("![[pic.jpg]]", Some("55%")),
        "![[pic.jpg|55%]]"
    );
    assert_eq!(
        set_image_width("![[pic.jpg|30%]]", Some("55%")),
        "![[pic.jpg|55%]]"
    );
    assert_eq!(
        set_image_width("![[pic.jpg|wide]]", Some("55%")),
        "![[pic.jpg|55%]]"
    );
    assert_eq!(set_image_width("![[pic.jpg|55%]]", None), "![[pic.jpg]]");
    // preserve a caption pothole segment
    assert_eq!(
        set_image_width("![[pic.jpg|My cap|30%]]", Some("55%")),
        "![[pic.jpg|My cap|55%]]"
    );
    assert_eq!(
        set_image_width("![[pic.jpg|My cap]]", Some("55%")),
        "![[pic.jpg|My cap|55%]]"
    );
}

#[test]
fn set_image_width_strips_a_combined_align_and_size_segment() {
    // `align-right 33%` is one segment mixing a float with a size. The
    // editor's drag-resize write path has to strip the OLD size out of it
    // while keeping the float — a segment-shaped-as-a-whole-width check
    // (the old `split_alt_width`) never matches this, so the 33% survived
    // untouched and the resize silently did nothing.
    let out = set_image_width("![[x.jpg|align-right 33%|Cap]]", Some("50%"));
    let (placement, rest) = extract_placement_from_alias(
        out.strip_prefix("![[x.jpg|")
            .and_then(|s| s.strip_suffix("]]"))
            .expect("still a wikilink pothole"),
    );
    assert_eq!(placement.align, Some(AlignSide::Right), "align must survive: {out}");
    assert_eq!(placement.size.as_deref(), Some("50%"), "must resize to 50%: {out}");
    assert_eq!(rest, "Cap", "caption must survive: {out}");
}

#[test]
fn set_image_width_validates() {
    // out-of-range width is clamped/rejected by parse_image_width
    assert_eq!(
        set_image_width("![a](p.jpg)", Some("150%")),
        "![a|100%](p.jpg)"
    );
    // an unrecognized width string is ignored → treated as removal-or-noop
    assert_eq!(
        set_image_width("![a|30%](p.jpg)", Some("garbage")),
        "![a](p.jpg)"
    );
}

#[test]
fn set_image_width_passthrough_non_image() {
    // Not an image syntax → returned unchanged (defensive).
    assert_eq!(set_image_width("plain text", Some("55%")), "plain text");
}

// -- color= pipe attr ---------------------------------------------------

#[test]
fn parse_color_attr() {
    let attrs = parse_media_attrs("color=black");
    assert_eq!(attrs.color.as_deref(), Some("black"));

    let attrs = parse_media_attrs("color=#0a0a0a");
    assert_eq!(attrs.color.as_deref(), Some("#0a0a0a"));
}

#[test]
fn parse_color_attr_alongside_keywords() {
    let attrs = parse_media_attrs("contain color=rgb(10,10,10) top left");
    assert_eq!(attrs.color.as_deref(), Some("rgb(10,10,10)"));
    assert!(attrs.fit.is_some(), "fit keyword must still parse");
    assert!(
        attrs.position.is_some(),
        "position keywords must still parse"
    );
}

#[test]
fn parse_empty_color_attr_is_none() {
    let attrs = parse_media_attrs("color=");
    assert_eq!(attrs.color, None);
    assert!(attrs.is_empty());
}

#[test]
fn color_attr_alone_is_not_empty() {
    let attrs = parse_media_attrs("color=black");
    assert!(!attrs.is_empty());
}

#[test]
fn color_attr_does_not_leak_into_style_or_class() {
    let attrs = parse_media_attrs("color=black");
    assert_eq!(attrs.to_inline_style(), None);
    assert_eq!(attrs.class_attr(), None);
}

#[test]
fn repeated_color_attr_last_wins() {
    // Consistent with fit/position: later tokens overwrite earlier ones.
    let attrs = parse_media_attrs("color=red color=blue");
    assert_eq!(attrs.color.as_deref(), Some("blue"));
}

// -- display_word_warning -----------------------------------------------

#[test]
fn display_word_warning_flags_a_transposed_or_one_letter_off_display_word() {
    let w = display_word_warning("contian").expect("transposed contain");
    assert!(w.contains("'contian'") && w.contains("'contain'") && w.contains("cover"), "{w}");
    assert!(display_word_warning("cvoer").expect("transposed cover").contains("'cover'"));
    assert!(display_word_warning("scale-dwon").expect("scale-down").contains("'scale-down'"));
    assert!(display_word_warning("centre").is_some());
}

#[test]
fn display_word_warning_flags_a_focus_point_that_does_not_parse() {
    assert!(display_word_warning("focus:50%").expect("no comma").contains("focus:50%"));
    assert!(display_word_warning("focus:150%,20%").is_some());
    assert!(display_word_warning("focus:50,20").is_some());
    assert!(display_word_warning("focus:50%,20%").is_none());
}

#[test]
fn display_word_warning_leaves_ordinary_captions_alone() {
    for caption in ["lake", "bright", "tops", "right", "top", "contains", "enter", "renter", "centers", "bottoms", "Harbour at dusk", "focus: the lake", "cover story"] {
        assert!(display_word_warning(caption).is_none(), "{caption} should not warn");
    }
}

#[test]
fn every_display_word_parses_and_every_parsed_keyword_is_listed() {
    for word in display_words() {
        assert!(
            Fit::from_keyword(word).is_some() || Position::from_keyword(word).is_some(),
            "{word} is listed but does not parse"
        );
    }
    for (word, _) in Fit::KEYWORDS {
        assert_eq!(Fit::from_keyword(word).is_some(), true);
        if !word.contains(' ') {
            assert!(display_words().contains(word), "{word} is read but not listed");
        }
    }
    for (word, _) in Position::KEYWORDS {
        assert!(Position::from_keyword(word).is_some());
        if !word.contains(' ') {
            assert!(display_words().contains(word), "{word} is read but not listed");
        }
    }
}

// -- Pixel size ---------------------------------------------------------

#[test]
fn a_pixel_size_is_a_whole_segment_of_digits_or_digits_x_digits() {
    let px = |w, h| Some(Pixels { width: w, height: h });
    assert_eq!(parse_pixel_size("120"), px(120, None));
    assert_eq!(parse_pixel_size("200x150"), px(200, Some(150)));
    assert_eq!(parse_pixel_size(" 64 "), px(64, None));
    for not_a_size in ["0", "200x0", "x64", "64x", "120px", "12.5", "1e3", "+5", "２４", "", "120 wide", "99999999999"] {
        assert_eq!(parse_pixel_size(not_a_size), None, "{not_a_size:?}");
    }
}

#[test]
fn only_the_last_text_segment_is_read_as_a_pixel_size() {
    let words = read_image_words("120|A caption");
    assert_eq!((words.pixels, words.caption.as_str()), (None, "120|A caption"));

    let words = read_image_words("Org|120");
    assert_eq!((words.pixels, words.caption.as_str()), (parse_pixel_size("120"), "Org"));

    let words = read_image_words("A dock|cover|200x150");
    assert_eq!(words.pixels, parse_pixel_size("200x150"));
    assert_eq!((words.caption.as_str(), words.display.as_str()), ("A dock", "cover"));
}

#[test]
fn a_number_followed_by_a_placement_or_display_segment_stays_text() {
    let words = read_image_words("120|wide");
    assert_eq!((words.pixels, words.placement.width, words.caption.as_str()), (None, Some("wide"), "120"));
    let words = read_image_words("A dock|200x150|cover");
    assert_eq!((words.pixels, words.caption.as_str()), (None, "A dock|200x150"));
}

#[test]
fn a_trailing_empty_segment_keeps_the_number_in_the_text() {
    let words = read_image_words("Org|120|");
    assert_eq!((words.pixels, words.caption.as_str()), (None, "Org|120|"));
}

#[test]
fn split_pixel_size_takes_only_a_last_segment_that_is_a_size() {
    assert_eq!(split_pixel_size("Org|120").0, "Org");
    assert_eq!(split_pixel_size("120").0, "");
    assert_eq!(split_pixel_size("Org|cover|200x150").0, "Org|cover");
    assert_eq!(split_pixel_size("Org|200x150|cover").0, "Org|200x150|cover");
    assert_eq!(split_pixel_size("120|A caption").0, "120|A caption");
}

#[test]
fn writing_a_width_drops_a_pixel_size() {
    assert_eq!(set_image_width("![Org|120](x.png)", Some("55%")), "![Org|55%](x.png)");
    assert_eq!(set_image_width("![|120](x.png)", Some("55%")), "![|55%](x.png)");
    assert_eq!(set_image_width("![[x.png|Org|200x150]]", Some("55%")), "![[x.png|Org|55%]]");
    assert_eq!(set_image_width("![120](x.png)", Some("55%")), "![120|55%](x.png)");
}
