use super::*;

/// Pages for the footnote gate: a lead that cites nothing with notes further
/// down, a lead that cites, a lead that is only a marker, an undefined
/// bracket token, notes in a list and a quote, a definition before its
/// reference, a repeated label, and no footnotes at all.
const FOOTNOTE_GATE_PAGES: [&str; 8] = [
    "An opening line with no notes.\n\n## Part\n\nLater prose[^a] cites it.\n\n[^a]: the note\n",
    "The claim[^1] holds under load.\n\n[^1]: the aside\n",
    "[^a]\n\nThe prose after a bare marker.\n\n[^a]: the note\n",
    "Use [^0-9] to strip digits, then[^b] stop.\n\n[^b]: the note\n",
    "- A listed point[^l] here.\n\n  [^l]: in the list\n\n> A quote[^q].\n>\n> [^q]: in the quote\n",
    "[^early]: defined first\n\nThe text that cites it[^early] comes after.\n",
    "Twice defined[^a] once cited.\n\n[^a]: first\n\n[^a]: second\n",
    "Plain prose with nothing to note.\n\nMore of it.\n",
];

/// A bare `<` is the less-than sign, not the start of a tag.
///
/// The tag stripper used to pair any `<` with the next `>` and delete
/// everything between, so an inequality swallowed the prose between two
/// comparisons. This is the page description, so the loss showed up in
/// <meta name="description">, og:/twitter: description, JSON-LD, and
/// hover/folder-embed excerpts at once.
#[test]
fn strip_markdown_inline_keeps_prose_between_two_comparisons() {
    assert_eq!(
        strip_markdown_inline("Given $a < b$ and $c > d$ we conclude."),
        "Given $a < b$ and $c > d$ we conclude.",
    );
    // A lone `>` with no preceding `<` was always safe; pin it anyway.
    assert_eq!(
        strip_markdown_inline("Let $S = \\{x : x > 0\\}$ be the set."),
        "Let $S = \\{x : x > 0\\}$ be the set.",
    );

    // UNSPACED is the case the single-byte lookahead got wrong, and it
    // is the ordinary way TeX is written: `<b` looked like a tag opener,
    // so everything up to the next `>` was deleted. These are the
    // regression vectors — without the tag-shape check the first became
    // "Given $a d$ we conclude." and the second "If $x0$ holds.".
    assert_eq!(
        strip_markdown_inline("Given $a <b$ and $c >d$ we conclude."),
        "Given $a <b$ and $c >d$ we conclude.",
    );
    assert_eq!(
        strip_markdown_inline("If $x<y$ then the map is monotone and $y>0$ holds."),
        "If $x<y$ then the map is monotone and $y>0$ holds.",
    );
    // No `>` downstream to pair with — safe on shape alone.
    assert_eq!(strip_markdown_inline("if a <b then"), "if a <b then");
    // Punctuation cannot follow a tag NAME, so these are prose too.
    // These are the vectors that witness the tag-shape check itself:
    // they contain no `$`, so the math guard does not cover them.
    assert_eq!(
        strip_markdown_inline("Suppose a <b, and c >d holds."),
        "Suppose a <b, and c >d holds.",
    );
    assert_eq!(
        strip_markdown_inline("for all a <b: c >d"),
        "for all a <b: c >d"
    );
    assert_eq!(
        strip_markdown_inline("x <y. Then z >w."),
        "x <y. Then z >w."
    );
    // A digit cannot start a tag name.
    assert_eq!(
        strip_markdown_inline("Compare 1 <2 and 3 >4 end."),
        "Compare 1 <2 and 3 >4 end.",
    );
}

/// The residual, stated honestly so nobody re-derives it as a bug.
///
/// `<b then c >` is syntactically a real tag — element `b` with two
/// bare attributes — so a text-level stripper cannot tell it from
/// prose, and this one strips it. What saves the math case is that TeX
/// puts a non-space character straight after the variable (`$a <b$`,
/// `$x<y$`), and punctuation cannot follow a tag name. Prose that
/// happens to write `<word ` with a space and a later `>` stays
/// ambiguous; resolving it would need a real HTML parser, which is not
/// warranted for excerpt extraction.
#[test]
fn strip_markdown_inline_residual_ambiguity_is_documented() {
    // Ambiguous, and we strip: indistinguishable from `<b attr attr>`.
    assert_eq!(strip_markdown_inline("if a <b then c >d"), "if a d");
    // The same shape with the TeX spacing is safe.
    assert_eq!(
        strip_markdown_inline("if $a <b$ then $c >d$"),
        "if $a <b$ then $c >d$",
    );
}

/// Narrowing the stripper must not stop it stripping actual HTML — that
/// is the job it exists for.
#[test]
fn strip_markdown_inline_still_strips_real_html_tags() {
    // (the function collapses runs of spaces, so the gap the removed tag
    // leaves behind reads as a single space)
    assert_eq!(
        strip_markdown_inline("Before <iframe src=\"x\"></iframe> after"),
        "Before after",
    );
    assert_eq!(strip_markdown_inline("<div class=\"a\">text</div>"), "text");
    assert_eq!(strip_markdown_inline("a <!-- note --> b"), "a b");
    // Mixed: the tag goes, the inequality stays.
    assert_eq!(
        strip_markdown_inline("<span>x</span> where 1 < 2 holds"),
        "x where 1 < 2 holds",
    );
}

#[test]
fn test_extract_description_strips_markdown() {
    let content = r#"# Heading

This is **bold** and *italic* text.

Here's a [link](https://example.com) and `code`.

```rust
fn main() {}
```

More content here."#;

    let desc = extract_description(content, true);

    assert!(!desc.contains('#'));
    assert!(!desc.contains("**"));
    assert!(!desc.contains('['));
    assert!(!desc.contains("```"));
    assert!(desc.contains("This is bold and italic text"));
}

// --- render_description_html / plain-text pairing (the moss-card-description
// / meta-description bug: an auto-derived or explicit description used to
// leak `_..._`/`**...**` as literal characters everywhere, since the only
// existing reduction (`strip_markdown_inline`) deletes markup for a
// plain-text surface and nothing rendered it as real markup for an HTML one.

#[test]
fn auto_derived_description_renders_em_on_a_card_and_plain_text_in_meta() {
    let content = "_The Common Reader, 1925._\n\nMore text follows this opening line.";

    // Card/listing surface: the resolved markdown, rendered safely inline.
    let markdown = extract_description_markdown(content, true);
    assert_eq!(render_description_html(&markdown), "<em>The Common Reader, 1925.</em>");

    // Meta/OG/Twitter surface: plain text, markers gone.
    let plain = extract_description(content, true);
    assert_eq!(plain, "The Common Reader, 1925.");
}

#[test]
fn explicit_description_renders_em_on_a_card_and_plain_text_in_meta() {
    // `resolve_page_description` is the HTML-card path (child lists, grid
    // cards): it returns the description's MARKDOWN now, for a caller to
    // render with `render_description_html` — not pre-stripped plain text.
    let markdown = resolve_page_description(Some("_The Common Reader, 1925._"), "", true)
        .expect("explicit description resolves");
    assert_eq!(render_description_html(&markdown), "<em>The Common Reader, 1925.</em>");

    // `resolve_page_description_with_fallbacks` is the meta/OG/Twitter path:
    // plain text, same underlying `strip_markdown_inline` reduction.
    let inputs = DescriptionChainInputs {
        page_description: Some("_The Common Reader, 1925._"),
        page_hero_overlay_text: None,
        page_content: "",
        homepage_description: None,
        homepage_hero_overlay_text: None,
        homepage_content: None,
        math: true,
    };
    let plain = resolve_page_description_with_fallbacks(&inputs).expect("resolves");
    assert_eq!(plain, "The Common Reader, 1925.");
}

#[test]
fn render_description_html_neutralises_script_and_raw_html() {
    let html = render_description_html("before <script>alert(1)</script> after");
    assert!(!html.contains("<script>"), "raw <script> must not survive: {html}");
    assert!(html.contains("&lt;script&gt;"), "neutralised as inert text: {html}");

    let html2 = render_description_html(r#"<img src=x onerror="alert(1)">text"#);
    assert!(!html2.contains("<img"), "raw <img> must not survive: {html2}");
}

#[test]
fn render_description_html_keeps_strong_code_and_links() {
    let html = render_description_html("**bold** and `code` and [a link](https://example.com)");
    assert_eq!(
        html,
        r#"<strong>bold</strong> and <code>code</code> and <a href="https://example.com">a link</a>"#
    );
}

#[test]
fn render_description_html_in_link_renders_inline_markdown_but_drops_the_anchor() {
    assert_eq!(render_description_html_in_link("*em* and **strong**"), "<em>em</em> and <strong>strong</strong>");
    assert_eq!(render_description_html_in_link("use `code` here"), "use <code>code</code> here");
    assert_eq!(render_description_html_in_link("see [a link](https://example.com) now"), "see a link now");
    assert_eq!(render_description_html_in_link("plain text, 1 < 2"), "plain text, 1 &lt; 2");
    let raw = render_description_html_in_link("<script>alert(1)</script> [x](u)");
    assert!(!raw.contains("<script>") && !raw.contains("<a "), "{raw}");
}

#[test]
fn a_backslash_escape_in_a_card_shows_its_character_and_no_backslash() {
    assert_eq!(render_description_html_in_link(r"**\* readers in mainland China**"), "<strong>* readers in mainland China</strong>");
    assert_eq!(render_description_html_in_link(r"\_not italic\_ and \[not a link\](u)"), "_not italic_ and [not a link](u)");
    assert_eq!(render_description_html_in_link(r"1 \< 2 \& done"), "1 &lt; 2 &amp; done");
    assert_eq!(render_description_html_in_link(r"C:\Users stays"), r"C:\Users stays");
    assert_eq!(render_description_html_in_link(r"run `\*` as written"), r"run <code>\*</code> as written");
}

#[test]
fn a_character_reference_in_a_card_shows_its_character() {
    assert_eq!(render_description_html_in_link("Projekt&#58; T-Shirt &#x2A;30&#42; &amp; mehr"), "Projekt: T-Shirt *30* &amp; mehr");
    assert_eq!(render_description_html_in_link("1 &#60;b&#62; 2 &lt; caf&#233;"), "1 &lt;b&gt; 2 &lt; café");
    assert_eq!(strip_markdown_inline("Projekt&#58; &#91;x&#93;(u) &quot;q&quot;"), "Projekt: [x](u) \"q\"");
    assert_eq!(render_description_html_in_link("&#58 and &bogus; and `&#58;`"), "&amp;#58 and &amp;bogus; and <code>&amp;#58;</code>");
}

#[test]
fn strip_markdown_inline_handles_underscore_emphasis_without_corrupting_snake_case() {
    assert_eq!(strip_markdown_inline("_italic_ and __bold__ text"), "italic and bold text");
    // The bug's exact reported case.
    assert_eq!(strip_markdown_inline("_The Common Reader, 1925._"), "The Common Reader, 1925.");
    // Intraword underscores (identifiers, filenames) are prose, not emphasis:
    // each underscore here sits directly against a letter on BOTH sides, so
    // there is no space/punctuation edge for a delimiter run to open or
    // close on.
    assert_eq!(strip_markdown_inline("see my_file_name.py"), "see my_file_name.py");
    assert_eq!(strip_markdown_inline("prefix__glued__suffix"), "prefix__glued__suffix");
    // `__init__` flanked by SPACES on its true outer edges is not intraword
    // by CommonMark's own rule (the rule looks at the space/punctuation
    // immediately outside the delimiter run, not at what the wrapped word
    // looks like) — real Markdown renderers bold this too, which is why
    // prose about Python dunders is conventionally written in backticks.
    assert_eq!(strip_markdown_inline("call __init__ once"), "call init once");
}

#[test]
fn test_extract_description_truncates() {
    // The first sentence alone (148 chars) fits the 160-char budget; the
    // second does not. The result is the first sentence VERBATIM, with no
    // added ellipsis — it is a complete sentence, not a cut one. Before
    // sentence-boundary truncation, this content was hard-cut at char 160,
    // landing mid-word in the second sentence and always ending "...".
    let content = "This is a very long description that should be truncated at a word boundary to ensure it fits within the maximum length limit for meta descriptions. Adding more text here to exceed the limit.";

    let desc = extract_description(content, true);

    assert_eq!(
        desc,
        "This is a very long description that should be truncated at a word boundary to ensure it fits within the maximum length limit for meta descriptions."
    );
    assert!(!desc.contains('…'), "a whole sentence needs no ellipsis: {}", desc);
}

#[test]
fn test_extract_description_keeps_two_sentences_when_both_fit() {
    let content = "Short one. Also short.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Short one. Also short.");
}

#[test]
fn test_extract_description_single_sentence_longer_than_budget_gets_one_ellipsis() {
    // One sentence, no period until the very end, well over 160 chars: the
    // "whole sentence" rung never has anything to offer, so this falls back
    // to a hard cut at the last word boundary within budget plus a single
    // "…" — never the old three-dot "...".
    let content = "This is a very long first paragraph that goes on and on with many words to ensure it exceeds the one hundred and sixty character limit that we impose for meta descriptions in summary cards.";
    let desc = extract_description(content, true);
    assert!(desc.ends_with('…'), "should end with a single ellipsis: {}", desc);
    assert!(!desc.ends_with("...."), "never the old three-dot form: {}", desc);
    assert!(desc.chars().count() <= 161, "too long: {} chars", desc.chars().count());
}

#[test]
fn test_extract_description_chinese_sentence_boundary() {
    // No spaces at all; the first 。-terminated sentence is short and must
    // come back whole, with the second sentence dropped rather than the
    // pair being hard-cut mid-character. The second sentence is padded well
    // past the 160-char budget so the pair as a whole genuinely needs
    // truncating (a too-short fixture here would make this test pass for
    // the wrong reason: nothing to truncate at all).
    let first = "這是第一句話。";
    let filler = "用來確保如果兩句都放進去會超過一百六十個字的上限";
    let second = format!("這是第二句比較長的話，{}。", filler.repeat(6));
    let content = format!("{first}{second}");
    assert!(content.chars().count() > 160, "fixture must exceed the budget");

    let desc = extract_description(&content, true);
    assert_eq!(desc, first);
}

#[test]
fn test_extract_description_short_content() {
    let content = "Short content.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Short content.");
}

#[test]
fn a_salutation_lead_reads_on_into_the_letter() {
    // A letter's opening line is a paragraph by the blank-line rule, so the
    // description used to be the salutation alone — true to the source and
    // useless as a summary in a folder listing.
    let content = "Dear Friends & Family,\n\n\
         I am writing to you from the TCU, where Michael has been since Tuesday.";

    assert_eq!(
        extract_description(content, true),
        "Dear Friends & Family, I am writing to you from the TCU, where Michael has \
         been since Tuesday.",
        "salutation should be joined to the sentence after it"
    );
}

#[test]
fn a_complete_short_lead_is_left_alone() {
    // The widening applies only where the narrow excerpt said nothing. A
    // short opening that ends like a sentence is a summary already.
    let content = "He died at home.\n\nThe rest of the letter follows here.";

    assert_eq!(extract_description(content, true), "He died at home.");
}

#[test]
fn a_lead_in_colon_reads_on_into_what_it_introduces() {
    let content = "Yesterday I found this on his workbench:\n\n\
         A list of everything he still meant to fix.";

    assert_eq!(
        extract_description(content, true),
        "Yesterday I found this on his workbench: A list of everything he still meant to fix.",
        "a colon lead-in introduces the paragraph after it"
    );
}

#[test]
fn a_long_unpunctuated_lead_does_not_swallow_the_next_paragraph() {
    // Length bounds the reach: past FRAGMENT_LEAD_CHARS there is enough text
    // to summarise with, whatever the punctuation.
    let content = "An opening line long enough to carry its own meaning even with no full stop\n\n\
         A second paragraph that must stay out of the description.";

    assert_eq!(
        extract_description(content, true),
        "An opening line long enough to carry its own meaning even with no full stop",
        "a long lead should stand alone"
    );
}

#[test]
fn a_fragment_reads_on_into_one_paragraph_and_no_further() {
    // A stanza-per-paragraph poem is all fragments; without a hard stop the
    // walk would space-join the whole thing into one run-on line.
    let content = "Roses are red\n\nViolets are blue\n\nSugar is sweet\n\nAnd so are you";

    assert_eq!(
        extract_description(content, true),
        "Roses are red Violets are blue",
        "the read-on reaches exactly one paragraph"
    );
}

#[test]
fn a_fragment_does_not_read_on_across_a_heading() {
    // A recipe's ingredient list is a fragment, but the paragraph under the
    // next heading does not continue it — gluing them makes a run-on that
    // belongs to neither section.
    let content = "## Ingredients\n\n- 400g spaghetti\n- 2 cloves garlic\n\n\
         ## Method\n\nBoil water first.";

    assert_eq!(
        extract_description(content, true),
        "400g spaghetti · 2 cloves garlic",
        "a heading between two paragraphs ends the read-on"
    );
}

#[test]
fn a_name_a_date_and_a_labelled_link_give_way_to_the_lede() {
    let content = "Mara Lind\n\nJuly 10, 2021\n\nRecording: https://video.example/abc\n\n\
         What does fieldwork teach us? This talk follows one study from start to end.";
    assert_eq!(
        extract_description(content, true),
        "What does fieldwork teach us? This talk follows one study from start to end."
    );
}

#[test]
fn headings_a_label_and_link_lines_give_way_to_the_lede() {
    let content = "## Series one\n\nRecording:\n\n\
         Video: [https://video.example/abc](https://video.example/abc)\n\n\
         Notes: [https://notes.example/a_b.html](https://notes.example/a_b.html) (full text)\n\n\
         The first evening asked how a city decides what its police are for.";
    assert_eq!(
        extract_description(content, true),
        "The first evening asked how a city decides what its police are for."
    );
}

#[test]
fn a_label_and_its_link_are_not_joined_to_the_sentence_after() {
    let content = "Recording: https://video.example/abc\n\nThe talk opens with a question.";
    assert_eq!(extract_description(content, true), "The talk opens with a question.");
}

#[test]
fn a_citation_line_is_not_passed_over_for_an_author_list() {
    let content = "[*Journal of Examples*](https://journal.example/doi/123) 1(1), 1-19\n\n\
         w/Alice Example, Bob Example, Carol Example, Dana Example, and Eve Example";
    assert_eq!(extract_description(content, true), "Journal of Examples 1(1), 1-19");
}

#[test]
fn an_opening_is_not_passed_over_for_a_sentence_in_a_later_section() {
    let content = ":::grid 2 {.hero}\n![A singer on stage|](hero.jpg)\n+++\n# Ada Example\n\n\
         From opera to musicals.\n:::\n\n- Lead in a touring comedy\n- Guest lecturer\n\n\
         ## Work\n\n![[/work/|style:grid]]\n\n## Training\n\nTrained at a conservatory. Ten years on stage.";
    assert_eq!(extract_description(content, true), "Lead in a touring comedy · Guest lecturer");
}

#[test]
fn a_page_with_no_sentence_keeps_its_opening() {
    let content = "Series one\n\nRecording:\n\nVideo: [https://video.example/abc](https://video.example/abc)";
    assert_eq!(extract_description(content, true), "Series one Recording:");
}

#[test]
fn a_page_with_no_text_falls_back_to_the_home_page() {
    let inputs = DescriptionChainInputs {
        page_description: None,
        page_hero_overlay_text: None,
        page_content: "![Poster](poster.jpg)\n",
        homepage_description: None,
        homepage_hero_overlay_text: None,
        homepage_content: Some("A salon for curious people."),
        math: true,
    };
    assert_eq!(resolve_page_description_with_fallbacks(&inputs).as_deref(), Some("A salon for curious people."));
}

#[test]
fn a_bare_lead_in_does_not_read_on_into_its_list() {
    // `Contents:` carries no sentence, so it IS a fragment — the list rule is
    // the only thing keeping a page's navigation out of its description.
    let content = "Contents:\n\n- Getting Started\n- FAQ\n- Contact";

    assert_eq!(
        extract_description(content, true),
        "Contents:",
        "a list is introduced by its lead-in, not a continuation of it"
    );
}

#[test]
fn a_chinese_salutation_reads_on_and_keeps_the_letter() {
    // Chinese prose carries no spaces, so the join is the only one in the
    // string: truncating back to the "last word boundary" would drop
    // everything the read-on just added and leave the salutation plus an
    // ellipsis that promises a sentence never shown.
    let body = "在场的各位朋友，这一年里我们经历了太多难以言说的变化，".repeat(8);
    let content = format!("亲爱的朋友们，\n\n{body}");

    let desc = extract_description(&content, true);

    assert!(
        desc.starts_with("亲爱的朋友们， 在场的各位朋友"),
        "the letter itself must survive truncation, got: {desc}"
    );
    assert!(desc.chars().count() > 100, "got a stub: {desc}");
}

#[test]
fn an_abbreviation_in_the_lead_reads_as_a_sentence() {
    // A known and deliberate limit: the full stop in `Dr.` looks like a
    // finished sentence, so this salutation gets no widening. Under-detecting
    // leaves the old, stubby description rather than a wrong one.
    let content = "Dear Dr. Smith,\n\nThank you for seeing Michael on Tuesday.";

    assert_eq!(extract_description(content, true), "Dear Dr. Smith,");
}

#[test]
fn the_preview_path_widens_past_a_stubby_lead_too() {
    // Both public excerpts share `first_paragraph_excerpt`, but only
    // `extract_description` strips callout markers — pin the other path.
    let content = "> Dear Friends,\n\n\
         The service will be held on Saturday at eleven.";

    assert_eq!(
        extract_preview(content, 300, true),
        "Dear Friends, The service will be held on Saturday at eleven."
    );
}

#[test]
fn a_callout_marker_reads_as_a_sentence_in_the_preview_path() {
    // `extract_preview` deliberately leaves `[!type]` markers in place, and
    // the `!` inside one counts as a finished sentence — so a callout
    // salutation keeps the old, narrow behaviour on this path. Same
    // under-detecting trade as `an_abbreviation_in_the_lead_reads_as_a_sentence`;
    // pinned so the coupling is visible if the marker rule ever moves.
    let content = "> [!note] Dear Friends,\n\n\
         The service will be held on Saturday at eleven.";

    assert_eq!(extract_preview(content, 300, true), "[!note] Dear Friends,");
}

#[test]
fn a_lead_closing_on_a_quote_mark_counts_as_a_sentence() {
    // The sentence ended inside the quotes; the closing mark is not proof of
    // a fragment.
    let content = "He wrote, \"Come home.\"\n\nShe read it twice.";

    assert_eq!(
        extract_description(content, true),
        "He wrote, \"Come home.\"",
        "a quoted sentence should stand alone"
    );
}

#[test]
fn a_lead_that_has_said_something_does_not_read_on_past_its_colon() {
    // Trailing punctuation alone does not make a fragment: this opening has
    // already delivered a sentence, and reading on would append the whole
    // list it introduces.
    let content = "Welcome to my vault! Check out:\n\n- Getting Started\n- Pasta Recipe";

    assert_eq!(
        extract_description(content, true),
        "Welcome to my vault! Check out:",
        "an opening carrying a finished sentence should stand alone"
    );
}

#[test]
fn test_extract_description_chinese_text() {
    // Chinese text longer than 160 characters - tests UTF-8 boundary handling
    // This text has ~80 Chinese characters, ensuring truncation occurs
    let content = "上个月，北岸港务局重新点亮了停用多年的灯塔，并确认当地渔民对 Harbor Light 的改建不反对。至此，Harbor Light 工程算是告了一个段落。虽然围绕 Harbor Light 的讨论远未结束，现在是时候回顾这座灯塔的来龙去脉了。";

    // Should not panic - the bug causes panic on multi-byte UTF-8 boundaries
    let desc = extract_description(content, true);

    // Verify result is valid UTF-8 and truncation works
    assert!(!desc.is_empty(), "Description should not be empty");
    // Character count should be <= 163 (160 + "...")
    let char_count: usize = desc.chars().count();
    assert!(
        char_count <= 163,
        "Should truncate to ~160 chars, got {}",
        char_count
    );
}

#[test]
fn test_extract_description_strips_image_syntax() {
    let content = "![image alt](photo.jpg) Some text after.";
    let desc = extract_description(content, true);
    assert!(
        !desc.starts_with('!'),
        "Description should not start with '!', got: {}",
        desc
    );
    assert_eq!(desc, "Some text after.");
}

#[test]
fn test_extract_description_stops_at_paragraph_break() {
    let content = "First paragraph is short.\n\nSecond paragraph continues here.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "First paragraph is short.");
}

#[test]
fn test_extract_description_truncates_long_first_paragraph() {
    let long_para = "This is a very long first paragraph that goes on and on with many words to ensure it exceeds the one hundred and sixty character limit that we impose for meta descriptions in summary cards.";
    let content = format!("{}\n\nSecond paragraph.", long_para);
    let desc = extract_description(&content, true);
    assert!(desc.ends_with('…'), "Should end with a single ellipsis: {}", desc);
    assert!(
        desc.chars().count() <= 161,
        "Too long: {} chars",
        desc.chars().count()
    );
    assert!(!desc.contains("Second paragraph"));
}

#[test]
fn test_extract_description_skips_heading_paragraph() {
    let content = "# Just a Heading\n\nThe actual content starts here.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "The actual content starts here.");
}

#[test]
fn test_extract_description_multiple_blank_lines() {
    let content = "First paragraph.\n\n\n\nSecond paragraph.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "First paragraph.");
}

#[test]
fn test_extract_description_single_paragraph_no_break() {
    let content = "Line one.\nLine two.\nLine three.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Line one. Line two. Line three.");
}

#[test]
fn test_extract_description_skips_code_block_paragraph() {
    // Code block separated from description by blank lines
    let content = "```rust\nfn main() {}\n```\n\nActual description here.";
    let desc = extract_description(content, true);
    // The ``` lines are filtered, but interior lines (fn main) form their own paragraph.
    // The description text is in the second paragraph after the code block interior.
    // This is a known limitation — code block interiors aren't tracked.
    // With a blank line after the code block, the description is a separate paragraph.
    assert!(!desc.contains("```"));

    // When code block is self-contained and followed by real content:
    let content2 = "Some intro.\n\n```rust\nfn main() {}\n```\n\nMore text.";
    let desc2 = extract_description(content2, true);
    assert_eq!(desc2, "Some intro.");
}

#[test]
fn test_extract_description_strips_blockquote_prefix() {
    let content = "> 译自 Harbor Lindqvist 1980年诗集 *Salt Roads, Salt Songs*。";
    let desc = extract_description(content, true);
    assert!(!desc.contains('>'));
    assert!(desc.starts_with("译自"));

    // Multi-line blockquote
    let content2 = "> First line of quote.\n> Second line of quote.\n\nNormal paragraph.";
    let desc2 = extract_description(content2, true);
    assert!(!desc2.contains('>'));
    assert_eq!(desc2, "First line of quote. Second line of quote.");

    // No space after >
    let content3 = ">Tight blockquote.";
    let desc3 = extract_description(content3, true);
    assert_eq!(desc3, "Tight blockquote.");
}

// ── Shortcode-fence exclusion (issue: grid/callout syntax leaking
// into auto-extracted child-summary descriptions) ──────────────────
//
// Real repro: a folder note whose ONLY body content is a `:::grid
// N ... :::` shortcode block (wikilinks to sibling pages, `+++`
// cell dividers) had no `description:` frontmatter. The summary/list
// children listing fell back to `extract_description(&doc.content, true)`,
// which filtered out the `:::` fence-marker LINES but not the body
// BETWEEN them — so wikilink display text, `+++` dividers, and the
// closing `:::` all leaked into `.moss-card-description` verbatim.

#[test]
fn test_extract_description_skips_grid_shortcode_body_entirely() {
    // Mirrors the real "Songs of Experience.md" repro: a grid block
    // with wikilink cells, no other prose in the file at all.
    let content = "\
:::grid 2
[[The Tyger]]
+++
[[London]]
+++
[[The Sick Rose]]
+++
[[A Poison Tree]]
+++
[[The Garden of Love]]
+++
[[The Clod & the Pebble]]
:::";
    let desc = extract_description(content, true);
    assert!(
        !desc.contains("+++"),
        "cell divider must not leak, got: {:?}",
        desc
    );
    assert!(
        !desc.contains(":::"),
        "fence markers must not leak, got: {:?}",
        desc
    );
    assert!(
        !desc.contains("Tyger"),
        "cell content must not leak, got: {:?}",
        desc
    );
    // No prose anywhere else in the file — per the "no description,
    // no summary" contract, the excerpt is empty rather than a
    // mangled fallback.
    assert_eq!(
        desc, "",
        "no prose outside the shortcode => empty excerpt, got: {:?}",
        desc
    );
}

#[test]
fn test_extract_description_falls_through_to_prose_after_shortcode() {
    let content = "\
:::grid 2
[[A]]
+++
[[B]]
:::

Real prose paragraph here.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Real prose paragraph here.");
}

#[test]
fn test_extract_description_prose_before_shortcode_unaffected() {
    // Mirrors "Illuminated Books.md": real prose lede, THEN a grid
    // block. The plain-prose fallback must still work — this is the
    // already-relied-upon behavior the fix must not regress.
    let content = "\
I rest not from my great task!

:::grid 2
[[Songs of Innocence]]
+++
[[Songs of Experience]]
:::";
    let desc = extract_description(content, true);
    assert_eq!(desc, "I rest not from my great task!");
}

#[test]
fn test_extract_description_skips_non_grid_shortcode_types_too() {
    // The typed-shortcode-body exclusion is generic over shortcode NAME,
    // not grid-specific — any TYPED-KNOWN `:::name ... :::` fence (buttons
    // here, and likewise gallery / hero / recent / subscribe / apply) has
    // its body excluded, because a typed shortcode's body is internal
    // grammar (cell content, `+++` dividers), not excerpt-safe prose. The
    // renderer turns these into a sentinel, so the excerpt never sees them.
    //
    // NOTE on the two `:::` shapes whose body is NOT excluded — because the
    // renderer emits their body as genuine visible prose, so the excerpt
    // matches the page:
    //   * a pure-CSS region (`:::{.class}` — EMPTY name, a styling wrapper);
    //   * an UNKNOWN name (`:::typo` — a `moss-unknown-shortcode` fallback
    //     div, with a build warning).
    // Those are pinned by `test_extract_description_keeps_css_region_prose_*`
    // and `test_extract_description_keeps_unknown_shortcode_body`. An earlier
    // revision of this test asserted a `:::{.tagline}` region returned ""
    // (and its comment claimed unknown names were excluded too) — that
    // encoded the CSS-region-prose-drop regression and was corrected once
    // the excerpt walk was consolidated onto the real parser.
    let content = ":::buttons\n[Get started](/start)\n+++\n[Read the docs](/docs)\n:::";
    let desc = extract_description(content, true);
    assert_eq!(desc, "", "buttons body must not leak, got: {:?}", desc);
}

#[test]
fn test_extract_description_keeps_unknown_shortcode_body() {
    // Consolidating onto the real parser (moss-core `extract_shortcodes`)
    // means the excerpt sees exactly what the renderer emits. An UNKNOWN
    // shortcode name renders as a `<div class="moss-unknown-shortcode">`
    // fallback wrapper whose body IS visible on the page (the author also
    // gets a build warning to fix the typo). So the body is excerpt-eligible
    // prose here — the excerpt honestly reflects the rendered page rather
    // than hiding content the visitor can see. (Before the consolidation the
    // old blanket fence-skip dropped this body; that divergence from the
    // renderer is intentionally gone.)
    let content = ":::mysterybox\nReal prose inside an unknown shortcode.\n:::";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Real prose inside an unknown shortcode.");
}

// ── Pure-CSS region prose is REAL visible content ───────────────────
//
// A pure-CSS region (`:::{.class}` / `::::{.class}` — an EMPTY shortcode
// name, just a class wrapper) is NOT internal shortcode grammar the way
// grid/buttons cells are. The real parser (moss-core
// `shortcode_extract.rs`, the `name.is_empty()` branch) renders it as a
// plain `<div class="...">` wrapper and RECURSES into its body, so the
// surrounding prose stays visible on the page while any NESTED typed
// shortcode is still extracted. The excerpt walk must see that same view:
// keep the region's prose, drop only nested typed-shortcode cells.

#[test]
fn test_extract_description_keeps_css_region_prose_reviewer_repro() {
    // Real prose lives inside a `::::{.callout}` styling wrapper, with a
    // typed `:::buttons` shortcode nested in the middle. The buttons body
    // must be dropped, but BOTH surrounding real paragraphs must survive
    // as excerpt-eligible prose. The first one is what we return.
    let content = "\
::::{.callout}
Some real prose users should see.

:::buttons
[Go](/go)
:::

More real prose after the buttons.
::::

Trailing paragraph outside everything.";
    let desc = extract_description(content, true);
    assert_eq!(
        desc, "Some real prose users should see.",
        "CSS-region prose must survive; got: {:?}",
        desc
    );
    assert!(
        !desc.contains("Go"),
        "nested buttons cell must not leak, got: {:?}",
        desc
    );
}

#[test]
fn test_extract_description_keeps_css_region_prose_no_nested_shortcode() {
    // Simplest case: a pure-CSS region wrapping only prose, nothing
    // nested. The prose is genuinely visible content on the page.
    let content = ":::{.tagline}\nA new way to publish.\n:::";
    let desc = extract_description(content, true);
    assert_eq!(desc, "A new way to publish.");
}

#[test]
fn test_extract_description_css_region_wrapping_only_typed_shortcode_is_empty() {
    // A CSS region whose ONLY content is a nested typed shortcode (the
    // common `:::{.support-band}` around `::::buttons` pattern)
    // has no surrounding prose — the excerpt is empty, not the leaked
    // button text.
    let content = "\
:::{.support-band}
::::buttons
[Apply now](/apply)
::::
:::";
    let desc = extract_description(content, true);
    assert_eq!(
        desc, "",
        "no surrounding prose => empty excerpt, got: {:?}",
        desc
    );
}

#[test]
fn test_extract_description_nested_css_regions_keep_prose() {
    // CSS regions nested inside CSS regions: every level is a styling
    // wrapper, so the innermost prose is still real visible content.
    let content = "\
::::{.outer}
:::{.inner}
Deeply wrapped but real prose.
:::
::::";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Deeply wrapped but real prose.");
}

#[test]
fn test_extract_preview_keeps_css_region_prose() {
    // extract_preview shares first_paragraph_excerpt, so it gets the
    // same CSS-region-prose-preservation as extract_description.
    let content = "\
::::{.callout}
Some real prose users should see.

:::buttons
[Go](/go)
:::
::::";
    let preview = extract_preview(content, 300, true);
    assert_eq!(preview, "Some real prose users should see.");
    assert!(
        !preview.contains("Go"),
        "nested buttons cell must not leak, got: {:?}",
        preview
    );
}

#[test]
fn test_extract_description_one_line_empty_body_shortcode_does_not_swallow_rest() {
    // `:::subscribe {button="Go"} :::` opens and closes on the SAME
    // line (spec § "One-line, empty body" shape). If the fence
    // tracker mistook this for an opener with no closer, it would
    // swallow every subsequent line in the file as "still inside a
    // fence" — a much worse regression than the original leak.
    let content = ":::subscribe {button=\"Go\"} :::\n\nReal content after.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Real content after.");
}

#[test]
fn test_extract_description_nested_shortcode_arity_does_not_leak_or_truncate() {
    // Higher-arity outer fence wrapping a lower-arity inner fence
    // (a reserved shortcode-grammar case).
    // Nothing between the outer opener and closer should leak, and
    // prose after the outer closer must still be reachable.
    let content = "\
::::grid 2
:::buttons
[A](/a)
:::
more cell text
::::

Prose after everything.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Prose after everything.");
}

#[test]
fn test_extract_description_unclosed_shortcode_fence_does_not_swallow_rest_of_document() {
    // Safety property: moss auto-saves 2s after a keystroke (CM6
    // debounce), so a build can run while the author has typed only
    // an opening `:::name` and hasn't typed its closer yet. An
    // unclosed fence must NOT be treated as "open forever" — that
    // would blank the description for the whole rest of the file
    // every time a build fires mid-edit. Matches
    // shortcode_extract.rs's real-parser contract for unclosed
    // blocks (falls through to verbatim, not swallowed).
    let content = "# Title\n\n:::hero\n\nActual paragraph content here.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Actual paragraph content here.");
}

#[test]
fn test_extract_description_colons_inside_code_fence_are_inert() {
    // A `:::` shown as a code EXAMPLE (not real shortcode syntax)
    // must not start fence-tracking state that then swallows
    // whatever prose follows.
    let content = "\
```markdown
:::grid 2
:::
```

Real description after the code sample.";
    let desc = extract_description(content, true);
    assert_eq!(desc, "Real description after the code sample.");
}

#[test]
fn test_extract_preview_longer_than_description() {
    let content = "A paragraph that is long enough to test truncation behavior with the preview function which allows more characters than the description.";
    let desc = extract_description(content, true);
    let preview = extract_preview(content, 300, true);
    // Preview should be at least as long as description (same content, higher limit)
    assert!(preview.len() >= desc.len());
}

#[test]
fn test_extract_preview_cjk_content() {
    let content = "文件夹里的每个 `.md` 文件都会变成一个页面，每个子文件夹变成一个栏目。不需要任何配置——在 moss 中打开文件夹，网站结构已经成型。";
    let preview = extract_preview(content, 300, true);
    assert!(preview.contains("文件夹"));
    assert!(!preview.is_empty());
}

#[test]
fn test_extract_preview_skips_headings_and_shortcodes() {
    let content = "# Title\n\n:::hero\n\nActual paragraph content here.";
    let preview = extract_preview(content, 300, true);
    assert!(preview.contains("Actual paragraph"));
}

#[test]
fn test_extract_preview_skips_grid_shortcode_body_entirely() {
    // extract_preview shares first_paragraph_excerpt with
    // extract_description, so it must get the same fix: an article
    // whose body is entirely a `:::grid:::` block (linked from
    // elsewhere, previewed in `.moss-preview-popup`) must not leak
    // `+++`/`:::`/cell text into the preview excerpt.
    let content = ":::grid 2\n[[The Tyger]]\n+++\n[[London]]\n:::";
    let preview = extract_preview(content, 300, true);
    assert!(!preview.contains("+++"), "got: {:?}", preview);
    assert!(!preview.contains(":::"), "got: {:?}", preview);
    assert!(!preview.contains("Tyger"), "got: {:?}", preview);
    assert_eq!(preview, "");
}

#[test]
fn test_extract_preview_empty_content() {
    let content = "";
    let preview = extract_preview(content, 300, true);
    assert!(preview.is_empty());
}

// ---- description chain tests (homepage-hero OG fallback) ----

fn desc_inputs<'a>(
    page_description: Option<&'a str>,
    page_hero_overlay_text: Option<&'a str>,
    page_content: &'a str,
    homepage_description: Option<&'a str>,
    homepage_hero_overlay_text: Option<&'a str>,
    homepage_content: Option<&'a str>,
) -> DescriptionChainInputs<'a> {
    DescriptionChainInputs {
        page_description,
        page_hero_overlay_text,
        page_content,
        homepage_description,
        homepage_hero_overlay_text,
        homepage_content,
        math: true,
    }
}

#[test]
fn page_description_wins_over_all_other_rungs() {
    let inputs = desc_inputs(
        Some("Explicit page description."),
        Some("Page hero overlay"),
        "Page body lede.",
        Some("Homepage description"),
        Some("Homepage hero overlay"),
        Some("Homepage body lede."),
    );
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("Explicit page description."),
    );
}

#[test]
fn page_hero_overlay_beats_page_body() {
    let inputs = desc_inputs(
        None,
        Some("Hero overlay rules."),
        "Body paragraph that loses.",
        None,
        None,
        None,
    );
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("Hero overlay rules."),
    );
}

#[test]
fn page_body_used_when_no_page_hero() {
    let inputs = desc_inputs(None, None, "Body paragraph used as lede.", None, None, None);
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("Body paragraph used as lede."),
    );
}

#[test]
fn homepage_description_when_page_empty() {
    let inputs = desc_inputs(
        None,
        None,
        "",
        Some("The site tagline."),
        Some("Home hero"),
        Some("Home body"),
    );
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("The site tagline."),
    );
}

#[test]
fn homepage_hero_overlay_when_no_homepage_description() {
    let inputs = desc_inputs(
        None,
        None,
        "",
        None,
        Some("Home hero overlay lede."),
        Some("Home body content."),
    );
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("Home hero overlay lede."),
    );
}

#[test]
fn homepage_body_when_no_homepage_hero() {
    // Mirrors a real site's case: home page has no `description:`, hero
    // overlay is empty, but the body has a usable first paragraph.
    let inputs = desc_inputs(
        None,
        None,
        "",
        None,
        None,
        Some("We study interactions between terrestrial ecosystems and the climate."),
    );
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("We study interactions between terrestrial ecosystems and the climate."),
    );
}

#[test]
fn all_empty_returns_none() {
    let inputs = desc_inputs(None, None, "", None, None, None);
    assert_eq!(resolve_page_description_with_fallbacks(&inputs), None);
}

#[test]
fn page_body_beats_homepage_description() {
    // The asymmetry from covers: for descriptions, the page's own lede
    // outranks the site tagline because body text is meaningful per-page.
    let inputs = desc_inputs(
        None,
        None,
        "Specific lede for this article.",
        Some("Generic site tagline."),
        None,
        None,
    );
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("Specific lede for this article."),
    );
}

#[test]
fn whitespace_only_rungs_fall_through() {
    let inputs = desc_inputs(
        Some("   \n   "), // whitespace-only frontmatter
        Some(""),         // empty hero overlay
        "",               // empty body
        None,
        None,
        Some("Real homepage body lede."),
    );
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("Real homepage body lede."),
    );
}

#[test]
fn frontmatter_description_strips_inline_markdown() {
    let inputs = desc_inputs(
        Some("A **bold** claim about [stuff](https://example.com)"),
        None,
        "",
        None,
        None,
        None,
    );
    assert_eq!(
        resolve_page_description_with_fallbacks(&inputs).as_deref(),
        Some("A bold claim about stuff"),
    );
}

/// A footnote marker is a pointer, not prose — it must not leak into a
/// description (the same invariant the typed render paths declare in
/// `gather_text_inline`/`inlines_to_text`).
///
/// Two shapes, in escalating order of damage:
/// - alone, `[^1]` has no `](` pair, so the link loop ignored it and the
///   marker survived verbatim into <meta name="description">, og:/twitter:
///   description, and JSON-LD;
/// - with a real link later in the paragraph, the marker's `[` paired with
///   the LINK's `](` and the stripper deleted the wrong span, mangling the
///   description ("The claim^1] holds; see [the docs for details.").
/// Ordering is therefore load-bearing: markers must be removed BEFORE the
/// link loop runs.
#[test]
fn footnote_markers_are_stripped_from_descriptions() {
    assert_eq!(
        extract_description("The claim[^1] holds under load.\n\n[^1]: the aside\n", true),
        "The claim holds under load.",
    );
    // CASE 2: the marker must not corrupt link parsing.
    assert_eq!(
        extract_description(
            "The claim[^1] holds; see [the docs](https://example.com) for details.\n\n[^1]: aside\n",
            true,
        ),
        "The claim holds; see the docs for details.",
    );
    // Non-marker lookalikes stay: a whitespace label is not a footnote ref.
    assert_eq!(
        strip_markdown_inline("A regex class [^a b] stays prose."),
        "A regex class [^a b] stays prose.",
    );
    // An empty label is not a footnote ref either.
    assert_eq!(strip_markdown_inline("Empty [^] stays."), "Empty [^] stays.");
}

/// The description strips exactly what the body drops, no more. A `[^…]`
/// token is only a reference when the document DEFINES that label — that is
/// the parser's rule (`ctx.index.number(label)`), so it has to be the
/// stripper's rule too. Otherwise a page reads `Use [^0-9] to strip digits.`
/// while its own <meta name="description"> reads `Use to strip digits.`
#[test]
fn undefined_bracket_caret_tokens_stay_in_the_description() {
    // Regex character classes are the common shape, and none of them is a
    // footnote: the page renders every one of these verbatim.
    assert_eq!(
        extract_description("Use [^0-9] to strip non-digits.", true),
        "Use [^0-9] to strip non-digits.",
    );
    assert_eq!(
        extract_description("The path regex [^/]+/[^/]+ has two segments.", true),
        "The path regex [^/]+/[^/]+ has two segments.",
    );
    assert_eq!(
        extract_description("sed 's/[^[:digit:]]//g' cleans it.", true),
        "sed 's/[^[:digit:]]//g' cleans it.",
    );
    // Left in place, an undefined marker must still not pair its `[` with a
    // later link's `](` — the mangling the marker loop was ordered ahead of
    // the link loop to prevent.
    assert_eq!(
        extract_description("Match [^/]+ first; see [the docs](https://example.com) after.", true),
        "Match [^/]+ first; see the docs after.",
    );
    // Frontmatter can never carry a footnote definition, so an explicit
    // `description:` keeps every bracket it was written with.
    assert_eq!(
        strip_markdown_inline("Match [^/]+ in the path."),
        "Match [^/]+ in the path.",
    );
    assert_eq!(
        strip_markdown_inline("The claim[^1] holds under load."),
        "The claim[^1] holds under load.",
    );
}

/// A `[` opens a link only when its MATCHING `]` is followed by `(`. Prose
/// brackets are common (regex classes, kaomoji, footnote markers the document
/// never defines), and pairing one with the next `](` downstream deleted the
/// span between them.
#[test]
fn a_bracket_in_prose_does_not_swallow_the_link_after_it() {
    assert_eq!(
        strip_markdown_inline("A class [a-z] then [the docs](https://example.com) after."),
        "A class [a-z] then the docs after.",
    );
    // Bracket depth, not the first `]`, so link text may hold brackets.
    assert_eq!(
        strip_markdown_inline("See [note [1]](https://example.com) there."),
        "See note [1] there.",
    );
    // An unmatched `[` is prose and must not stop the scan either.
    assert_eq!(
        strip_markdown_inline("Open [ bracket, then [docs](https://example.com)."),
        "Open [ bracket, then docs.",
    );
    // Images still drop whole, and a following link still resolves.
    assert_eq!(
        strip_markdown_inline("![alt](img.png) then [docs](https://example.com)."),
        "then docs.",
    );
}

/// Inside a code span the renderer emits the token verbatim (`Inline::Code`),
/// and no markdown parser looks for a reference there — so a defined label in
/// backticks is documentation ABOUT the marker, not a marker.
#[test]
fn bracket_caret_inside_a_code_span_is_never_a_marker() {
    assert_eq!(
        extract_description("Write `[^1]` where the note belongs.\n\n[^1]: the aside\n", true),
        "Write [^1] where the note belongs.",
    );
    // A defined marker outside the span still goes, in the same paragraph.
    assert_eq!(
        extract_description("Write `[^1]` here[^1] though.\n\n[^1]: the aside\n", true),
        "Write [^1] here though.",
    );
    assert_eq!(
        extract_description("Use `[^0-9]` to strip non-digits.", true),
        "Use [^0-9] to strip non-digits.",
    );
}

/// A `[^label]:` definition line is endnote matter, not lead prose — the
/// renderer hoists it out of the body, so the excerpt must skip it too.
#[test]
fn footnote_definition_lines_are_skipped_by_the_excerpt() {
    // Definition first: the excerpt is the first REAL paragraph.
    assert_eq!(
        extract_description("[^note]: the aside text\n\nThe real lead paragraph.", true),
        "The real lead paragraph.",
    );
    // Marker in the lead + definition below — both must vanish.
    assert_eq!(
        extract_description("The claim[^1] holds.\n\n[^1]: the aside\n", true),
        "The claim holds.",
    );
}

/// The stripper's defined-label set comes from the PARSER, not a line walk.
///
/// A line walk cannot see block context, and every place it guessed
/// differently from the renderer was a bug in one direction or the other:
/// it counted definitions the renderer ignores (inside code), and missed
/// definitions the renderer hoists (inside containers). Both produced a
/// `<meta name="description">` that disagreed with the rendered page about
/// the same characters.
///
/// Mutation check: re-derive `defined_footnotes` from
/// `footnote_definition_label` over `processed.lines()` and the fenced and
/// blockquote cases go red in opposite directions.
#[test]
fn description_footnote_gate_matches_the_renderer_not_the_line_walk() {
    // A definition inside a fenced code block is NOT a definition. The page
    // renders `[^1]` in the prose verbatim, so the description must keep it.
    let fenced = extract_description(
        "Use [^1] to negate a class.\n\n```\n[^1]: not a definition\n```\n",
        true,
    );
    assert!(
        fenced.contains("[^1]"),
        "a fenced `[^1]:` is not a definition — the token must survive: {fenced:?}"
    );

    // Same for an indented (4-space) code block.
    let indented = extract_description("Use [^1] to negate.\n\n    [^1]: not a definition\n", true);
    assert!(
        indented.contains("[^1]"),
        "an indented `[^1]:` is not a definition: {indented:?}"
    );

    // A definition nested in a blockquote IS a definition — the renderer
    // hoists it — so its marker must be stripped from the description.
    let quoted = extract_description("Prose with a note[^a] inside.\n\n> [^a]: the note\n", true);
    assert!(
        !quoted.contains("[^a]"),
        "a blockquote-nested definition is real; its marker must go: {quoted:?}"
    );
    assert!(
        quoted.contains("Prose with a note"),
        "surrounding prose lost: {quoted:?}"
    );

    // And nested in a list item.
    let listed = extract_description("Prose with a note[^b] inside.\n\n- [^b]: the note\n", true);
    assert!(
        !listed.contains("[^b]"),
        "a list-nested definition is real; its marker must go: {listed:?}"
    );
}

/// A code span closes on a run of the SAME length it opened with
/// (CommonMark). Searching for a single backtick closed ``[^1]`` at its own
/// second tick, putting the marker outside the span so a defined label was
/// stripped from a description that renders it as literal code.
#[test]
fn a_double_backtick_span_protects_a_defined_marker() {
    let d = extract_description("Write ``[^1]`` to show the marker.\n\n[^1]: the note\n", true);
    assert!(
        d.contains("[^1]"),
        "a marker inside a double-backtick span renders as code and must survive: {d:?}"
    );
}

/// A footnote definition is a BLOCK, not a line. The excerpt used to skip only
/// the `[^a]:` line, so a note that wrapped onto a second source line handed
/// that line to the description — and because the renderer hoists the whole
/// note into the endnotes, the description quoted text the reader never meets
/// at the top of the page.
///
/// Mutation check: revert to the original single-line `continue` skip and
/// `wrapped` / `multi_para` go red with citation text in the description
/// (`ends` and `below` pass under any of the three implementations — they
/// pin the boundary where a definition's block STOPS). The false-positive /
/// false-negative cases for the parser-derived line set live in
/// `the_excerpt_asks_the_parser_which_lines_are_a_footnote_definition`.
#[test]
fn the_excerpt_skips_a_whole_footnote_definition_not_just_its_first_line() {
    // Lazy continuation: the second line is flush left, still part of the note.
    let wrapped = extract_description(
        "[^a]: The full citation continues\nhere on the next line.\n\nThe article's real opening.\n",
        true,
    );
    assert_eq!(
        wrapped, "The article's real opening.",
        "the note's second line became the description"
    );

    // Indented second paragraph after a blank line — still the note.
    let multi_para = extract_description(
        "[^a]: First paragraph of the note.\n\n    Second paragraph of the note.\n\nThe real opening.\n",
        true,
    );
    assert_eq!(
        multi_para, "The real opening.",
        "the note's second paragraph became the description"
    );

    // The block genuinely ends: an unindented paragraph after the blank line is
    // body prose and must still be reachable.
    let ends = extract_description("[^a]: The note.\n\nThe real opening.\n", true);
    assert_eq!(ends, "The real opening.");

    // A note BELOW the lead paragraph must not swallow the lead.
    let below = extract_description("The real opening.\n\n[^a]: The note\ncontinues here.\n", true);
    assert_eq!(below, "The real opening.");
}

/// The excerpt asks the parser which lines are a footnote definition, because a
/// line test is wrong in BOTH directions and the two earlier versions of this
/// skip each shipped one of them.
///
/// FALSE POSITIVE: a `[^x]:`-shaped line inside a code block is not a
/// definition. Treating it as one latched a skip that ate real prose to end of
/// file, so the page's only paragraph vanished and the description fell through
/// to the site-wide rung — the page then shipped another page's tagline as its
/// social card.
///
/// FALSE NEGATIVE: `> [^a]: note` IS a definition, and the renderer hoists it.
/// A line test that misses it collected the note as prose; because the marker
/// was correctly stripped, the description shipped the citation body with a
/// stray `:` where the marker had been.
#[test]
fn the_excerpt_asks_the_parser_which_lines_are_a_footnote_definition() {
    // False positives — the fenced/indented `[^1]:` is a code sample.
    let fenced = extract_description(
        "```\n[^1]: the definition goes here\n```\nEvery footnote needs a definition like the one above.\n",
        true,
    );
    assert_eq!(
        fenced, "Every footnote needs a definition like the one above.",
        "a fenced code sample of footnote syntax swallowed the article"
    );

    let indented = extract_description(
        "    [^1]: this is a code sample\n    second code line\nReal opening paragraph of the article.\n",
        true,
    );
    assert!(
        indented.contains("Real opening paragraph of the article."),
        "an indented code block swallowed the article: {indented}"
    );

    // A real definition followed by a SIBLING block — not a continuation of it.
    for (name, markdown, want) in [
        (
            "blockquote",
            "[^a]: The citation.\n> A pull quote that opens the article.\n",
            "A pull quote that opens the article.",
        ),
        (
            "heading",
            "[^a]: The citation.\n# Article Title\nOpening paragraph of the article.\n",
            "Opening paragraph of the article.",
        ),
    ] {
        let got = extract_description(markdown, true);
        assert_eq!(got, want, "{name} after a definition was swallowed");
    }

    // False negatives — a definition nested in a container is still a
    // definition, and its body must not become the description.
    for (name, markdown) in [
        ("blockquote", "> [^a]: the note\n\nThe real lead paragraph.\n"),
        ("list item", "- [^b]: the note\n\nThe real lead paragraph.\n"),
    ] {
        let got = extract_description(markdown, true);
        assert_eq!(
            got, "The real lead paragraph.",
            "a {name}-nested definition supplied the description"
        );
    }
}

/// Only the doc-order-FIRST definition of a label is hoisted; a repeat
/// renders its body in place (`footnotes::is_hoisted`), so the
/// repeat's text is the page's visible prose and must stay in the
/// description — marker-less, exactly as the page shows it. Skipping every
/// definition deleted the page's real lead; when the repeat was the ONLY
/// prose, the description fell to the site-wide rung and the page shipped
/// someone else's tagline as its social-card text.
#[test]
fn a_repeated_definitions_body_stays_in_the_description() {
    let lead = extract_description(
        "[^a]: first note\n\n[^a]: The visible opening line of the page.\n\nSecond paragraph.\n",
        true,
    );
    assert_eq!(
        lead, "The visible opening line of the page.",
        "the repeat renders in place, so its body is the page's lead"
    );

    // Same rule inside a container: the repeat's body keeps its quote text.
    let quoted = extract_description(
        "[^a]: first note\n\n> [^a]: A quoted repeat that opens the page.\n\nAfter.\n",
        true,
    );
    assert_eq!(
        quoted, "A quoted repeat that opens the page.",
        "a container-nested repeat still renders in place"
    );
}

/// DELIBERATE deviation from excerpt-mirrors-page, pinned so a reviewer
/// reads intent instead of an accident: a footnote marker inside an image's
/// alt text breaks the image at parse time, so the page renders the whole
/// token as literal prose (`![alt <sup>1</sup> text](x.png)`). The
/// description still skips it — after marker redaction the token is
/// image-shaped again and `strip_markdown_inline`'s shape-based image drop
/// removes it, falling through to the next real paragraph. Quoting garbled
/// syntax in a social card serves the reader worse than the next paragraph
/// does, so the shape-based drop is the chosen behavior, not a gap.
#[test]
fn a_broken_image_paragraph_is_deliberately_not_the_description() {
    let d = extract_description("![alt [^a] text](x.png)\n\nProse para.\n\n[^a]: note\n", true);
    assert_eq!(d, "Prose para.");
}

/// A paragraph that is only links and separators is a row of section links,
/// not something to say about the page.
#[test]
fn a_paragraph_of_only_links_is_not_the_description() {
    let nav = "[About](#about) · [Cast](#cast) | [[Tickets]] - [Visit](https://example.test)";
    let d = extract_description(&format!("{nav}\n\nExample Show runs at Example Hall.\n"), true);
    assert_eq!(d, "Example Show runs at Example Hall.");
    assert_eq!(extract_description(&format!("{nav}\n"), true), "");
    let prose = extract_description("[Example Show](a.md) runs at Example Hall.\n", true);
    assert_eq!(prose, "Example Show runs at Example Hall.");
}

/// A row of reference-style links is navigation too, with or without a
/// definition in the same paragraph.
#[test]
fn a_row_of_reference_links_is_not_the_description() {
    let nav = "[About][a] · [Cast][cast] | [Visit]";
    let input = format!("{nav}\n\nExample Show runs at Example Hall.\n\n[a]: #about\n[cast]: #cast\n");
    assert_eq!(extract_description(&input, true), "Example Show runs at Example Hall.");
    assert_eq!(extract_description(&format!("{nav}\n"), true), "");
}

/// A reference with no definition anywhere still counts as a link, beside a
/// wikilink.
#[test]
fn a_row_with_an_undefined_reference_is_not_the_description() {
    let input = "[About][nowhere] · [[Tickets]]\n\nExample Show runs at Example Hall.\n";
    assert_eq!(extract_description(input, true), "Example Show runs at Example Hall.");
}

/// A link row that also holds an equation is content, not navigation.
#[test]
fn a_link_row_with_an_equation_is_still_the_description() {
    assert_eq!(extract_description("[About](#about) · $x^2$\n", true), "[About](#about) · $x^2$".replace("[About](#about)", "About"));
}

/// The excerpt parses with the SITE's math setting — the same value the page
/// renders with. On a math-ON site (the default) `$[^a]$` is an equation:
/// pulldown emits no reference event and the page displays the characters,
/// so the description must keep them. A math-blind parse read the token as a
/// marker and deleted characters the published page shows.
///
/// Mutation check: hardcode the excerpt's parses to `math: false` and the
/// first assertion goes red (`$$` where the page shows `$[^a]$`).
#[test]
fn a_marker_inside_math_survives_on_a_math_on_site() {
    let input = "Compare $[^a]$ with the note[^a].\n\n[^a]: the note\n";

    let math_on = extract_description(input, true);
    assert_eq!(
        math_on, "Compare $[^a]$ with the note.",
        "math-ON: `$[^a]$` is an equation the page displays; only the real marker leaves"
    );

    // With math OFF both tokens are markers on the page, and both leave.
    let math_off = extract_description(input, false);
    assert_eq!(
        math_off, "Compare $$ with the note.",
        "math-OFF: both tokens are markers and are dropped"
    );
}

/// The callout-marker heuristic used to fire on ANY line starting with
/// `[!`, not just an actual blockquote line. A paragraph-leading linked
/// image (`[![alt](src)](url)` — the classic README-badge shape, and a
/// real, CommonMark-legal, non-callout construct) also starts with those
/// two bytes: the alt's closing `]` was misread as the callout marker's
/// close, and the mangled remainder (raw image path + link URL syntax)
/// shipped as the published description, blocking fallback to the real
/// next paragraph. Obsidian callout syntax is ALWAYS a blockquote
/// (`> [!note]`), so gating on `is_blockquote_line` is the correct fix,
/// not a special case for images specifically.
#[test]
fn linked_image_opening_paragraph_is_not_mistaken_for_a_callout_marker() {
    let d = extract_description(
        "[![build status](badge.svg)](https://ci.example.com)\n\nThe real first paragraph.\n",
        true,
    );
    assert_eq!(d, "The real first paragraph.");

    let d2 = extract_description(
        "[![alt](img.png)](https://x.dev) rest of para.\n",
        true,
    );
    assert_eq!(d2, "rest of para.");
}

/// A real callout still strips its marker — the gate gained above
/// (`is_blockquote_line`) must not break the feature it protects.
#[test]
fn real_callout_marker_still_strips_inside_a_blockquote() {
    let d = extract_description("> [!note] Custom Title\n> Body text here.\n", true);
    assert_eq!(d, "Custom Title Body text here.");
}

/// `strip_markdown_inline`'s link/image destination scan used to take the
/// FIRST `)` after `](` with no depth counter, while the bracket side
/// already depth-tracked nested `[` (both are `matching_delim` now).
/// CommonMark allows
/// a bare destination to contain balanced parentheses — the canonical case
/// being a Wikipedia disambiguation URL — so an unescaped nested `(...)`
/// truncated the destination early and left the URL tail as residue in the
/// published description / hover excerpt instead of the link cleanly
/// reducing to its link text (or the image cleanly disappearing).
#[test]
fn balanced_parens_in_a_link_or_image_destination_do_not_leak_residue() {
    assert_eq!(
        strip_markdown_inline(
            "Read [the article](https://en.wikipedia.org/wiki/Rust_(programming_language)) for context."
        ),
        "Read the article for context.",
    );
    assert_eq!(
        strip_markdown_inline("See ![diagram](assets/fig_(1).png) here."),
        "See here.",
    );
    assert_eq!(
        strip_markdown_inline("A [link](https://x.dev/a_(b)) mid."),
        "A link mid.",
    );
}

/// `matching_delim` returns `None` when a destination opens a `(` that
/// never closes (the nesting count never returns to zero before the text
/// ends) — e.g. a URL with a stray unescaped `(` and no matching `)`. The
/// stripper used to treat that as "not a link after all" and fall through,
/// leaving the raw `[text](url` syntax in the published description. Same
/// contract as the balanced case above: garbled markdown is not description
/// material even when the page displays it, so the garbled span (which by
/// construction runs to the end of the text — nothing after an unclosed
/// `(` can be a well-formed continuation) is dropped instead of kept.
#[test]
fn an_unbalanced_paren_in_a_link_destination_is_dropped_not_left_raw() {
    assert_eq!(
        strip_markdown_inline("See [doc](https://x.dev/f(x) for details."),
        "See",
    );
    assert_eq!(
        strip_markdown_inline("Before text. ![alt](assets/f(x).png"),
        "Before text.",
    );
}

/// Obsidian callouts are typed blockquotes, and both extra whitespace after
/// the `>` and indentation/nesting of the blockquote itself are legal
/// CommonMark shapes the AST parser promotes to `Block::Callout` all the
/// same. The line-walk callout-marker gate used to only recognize a single
/// `> ` or `>` at column 0, so any of these variants leaked raw `[!type]`
/// marker text (or a stray `>`) into the published description instead of
/// stripping it like the plain `"> [!note]"` case already covered by
/// `real_callout_marker_still_strips_inside_a_blockquote`.
#[test]
fn callout_marker_strips_across_whitespace_indentation_and_nesting_variants() {
    assert_eq!(
        extract_description(">  [!note] Extra space after the marker.\n", true),
        "Extra space after the marker.",
        "two spaces between `>` and `[!note]` must still strip"
    );
    assert_eq!(
        extract_description("  > [!note] Indented blockquote.\n", true),
        "Indented blockquote.",
        "a blockquote indented by leading spaces must still strip"
    );
    assert_eq!(
        extract_description("> > [!note] Nested blockquote.\n", true),
        "Nested blockquote.",
        "a nested blockquote (`> >`) must still strip"
    );
}

#[test]
fn a_derived_text_placeholder_is_not_description_material() {
    for block in [
        "<div class=\"moss-derived moss-derived--skipped\" role=\"note\">The text of this file couldn't be read.</div>",
        "<div class=\"moss-derived moss-derived--pending\" role=\"status\"><span class=\"moss-derived__label\">Reading\u{2026}</span></div>",
    ] {
        let page = format!("{block}\n\nThe real opening paragraph.\n");
        assert_eq!(extract_description(&page, true), "The real opening paragraph.");
        let only = format!("{block}\n");
        assert_eq!(extract_description(&only, true), "");
    }
}

#[test]
fn a_sentence_boundary_is_not_read_after_an_abbreviation_or_an_initial() {
    // Each text overruns the 160-char budget, so only a boundary inside the
    // budget can be chosen; the abbreviation must not be one.
    let tail = " and the discussion that followed ran on for a very long time because nobody wanted to leave the room before every last question had been answered fully";
    for lead in [
        "We thanked Dr.", "We thanked Mr.", "We thanked Mrs.", "We thanked Ms.", "We thanked Prof.", "We thanked Rev.",
        "We met on St.", "It was us vs.", "Bring paper, pens, etc.", "Some tools, e.g.", "Some tools, i.e.",
        "See No.", "We thanked Ada B.",
    ] {
        let content = format!("{lead} Lovelace{tail}.");
        let desc = extract_description(&content, true);
        assert!(!desc.ends_with('.') && desc.ends_with('…'), "cut after `{lead}`: {desc}");
        assert!(desc.contains("Lovelace"), "cut after `{lead}`: {desc}");
    }
    // A real sentence end still counts, including after "I".
    let content = format!("So did I. Then{tail}.");
    assert_eq!(extract_description(&content, true), "So did I.");
}

#[test]
fn a_card_description_shows_the_plain_excerpts_words_and_no_markdown() {
    // Each lead overruns the budget with its cut inside a span.
    let tail = " and the discussion that followed ran on for a long while.";
    for lead in [
        "Our group hosted its first public lecture by **Dr. Ada Lovelace** of the Analytical Society on **March 3, 2026 at 4:00 pm** in **Room 12, East Hall of the Old Library Building**",
        "Our group hosted its first public lecture on engines in the old hall, and the talk ran long, so *everyone who stayed past the end of the evening was given a copy of the notes*",
        "Our group hosted its first public lecture on engines in the old hall, and the talk ran long, so _everyone who stayed past the end of the evening was given a copy of the notes_",
        "Our group hosted its first public lecture on engines in the old hall, and the talk ran long, so run `moss build --watch the notes folder and every page under it, then open the preview`",
        "Our group hosted its first public lecture on engines in the old hall, and the talk ran long, so read [the full notes from the first public lecture on engines and the rest](https://example.com/notes)",
        "Our group hosted its first public lecture on engines in the old hall, and the talk ran long, so read [[notes/first-lecture|the full notes from the first public lecture on engines and more]]",
        "Our group hosted its first ![a photograph of the lecture hall, taken from the back row](hall.jpg) public lecture on engines in the old hall, and the talk ran long, so *everyone who stayed past the end was given notes*",
        "Our group hosted its first public lecture on engines in the old hall, and the talk ran long, see **the notes, [kept here](https://example.com/n), for everyone who came along**",
    ] {
        let content = format!("{lead}{tail}");
        let markdown = extract_description_markdown(&content, true);
        let html = render_description_html_in_link(&markdown);
        assert_eq!(
            strip_markdown_inline(&markdown),
            extract_description(&content, true),
            "the card shows different words than the plain excerpt: {markdown}"
        );
        for syntax in ["*", "_", "`", "[", "]("] {
            assert!(!html.contains(syntax), "`{syntax}` leaked into the card: {html}");
        }
    }
    // A lead bold throughout keeps its bold, closed before the ellipsis.
    let content = format!("Our group hosted its first public lecture by **Dr. Ada Lovelace** of the Analytical Society on **March 3, 2026 at 4:00 pm** in **Room 12, East Hall of the Old Library Building**{tail}");
    assert!(extract_description_markdown(&content, true).ends_with("**…"));
}

fn excerpt_parses_during(f: impl FnOnce()) -> usize {
    super::EXCERPT_PARSES.with(|n| n.set(0));
    f();
    super::EXCERPT_PARSES.with(|n| n.get())
}

/// Skipping the footnote parse must never change the excerpt: each page
/// gives the same text as a selection that always asks the parser.
#[test]
fn the_footnote_gate_gives_the_excerpt_an_index_parse_would() {
    for page in FOOTNOTE_GATE_PAGES {
        for strip_callout_marker in [true, false] {
            let content = crate::resolve::embeds::derived::without_derived_markup(page);
            let processed = crate::ast::shortcode_extract::extract_shortcodes(&content)
                .markdown_with_placeholders;
            let view = super::non_prose_view(&processed, true);
            let indexed = super::indexed_footnote_labels(&processed, true);
            let (always_parsed, _) = super::select_excerpt(
                &view.redact(&processed, |label| indexed.contains(label)),
                &view,
                strip_callout_marker,
                true,
            );
            let gated = super::first_paragraph_excerpt(page, strip_callout_marker, true);
            assert_eq!(
                (gated.plain.as_str(), gated.markdown.as_str()),
                (always_parsed.plain.as_str(), always_parsed.markdown.as_str()),
                "{page:?}"
            );
        }
    }
    assert_eq!(extract_description(FOOTNOTE_GATE_PAGES[1], true), "The claim holds under load.");
    assert_eq!(extract_description(FOOTNOTE_GATE_PAGES[2], true), "The prose after a bare marker.");
}

/// The page is parsed a second time only when a footnote marker sits in the
/// prose the excerpt reads.
#[test]
fn the_excerpt_parses_the_page_again_only_when_its_lead_cites_a_note() {
    let parses: Vec<usize> = FOOTNOTE_GATE_PAGES
        .iter()
        .map(|page| excerpt_parses_during(|| {
            extract_description(page, true);
        }))
        .collect();
    assert_eq!(parses, [0, 1, 1, 1, 1, 1, 1, 0]);
}

/// A first paragraph whose lines end in a markdown hard break (`**Name**\`)
/// reads as one run of words, with no backslash left in it.
#[test]
fn a_hard_break_backslash_does_not_reach_the_description() {
    let content = "**Ada Example**\\\nCurator of the garden archive.\n";
    assert_eq!(extract_description(content, true), "Ada Example Curator of the garden archive.");
    assert_eq!(
        extract_description_markdown(content, true),
        "**Ada Example** Curator of the garden archive.",
    );
    assert_eq!(extract_description("A path ends in \\\\\nthen text.\n", true), "A path ends in \\ then text.");
}

#[test]
fn a_backslash_escape_reads_as_its_character_outside_code() {
    assert_eq!(
        extract_description("Video: [https://v.example/watch?v=ab\\_C](https://v.example/watch?v=ab_C) and 3\\*4.", true),
        "Video: https://v.example/watch?v=ab_C and 3*4.",
    );
    assert_eq!(strip_markdown_inline("a\\\\_b then `c\\_d` and $\\{x\\}$"), "a\\_b then c\\_d and $\\{x\\}$");
}

#[test]
fn a_card_opening_drops_a_block_id_in_either_form() {
    assert_eq!(opening("Boil water first. ^cook-tip\n\nThen salt.", true).map(|o| o.text).as_deref(), Some("Boil water first."));
    assert_eq!(opening("^cook-tip\n\nThen salt.", true).map(|o| o.text).as_deref(), Some("Then salt."));
}

#[test]
fn a_card_opening_keeps_a_marker_the_page_shows() {
    // Mid-paragraph, the parser takes no id, so the page shows the text.
    assert_eq!(opening("Boil water ^first\nthen salt.", true).map(|o| o.text).as_deref(), Some("Boil water ^first then salt."));
    let fenced = crate::resolve::block_ids::without_block_end_markers("```\ncode ^x\n\n```\n");
    assert!(fenced.contains("code ^x"), "{fenced}");
}

#[test]
fn a_card_opening_says_when_it_was_cut() {
    // A gift's one long sentence, past what a card shows.
    let long = "This book tells the story of a small town in the east where neighbours rebuilt the old cinema together, one weekend at a time, and it ends with the first screening in thirty years.";
    assert!(opening(long, true).unwrap().cut);
    assert!(!opening("Tickets for the live show.", true).unwrap().cut);
}

#[test]
fn a_page_opening_with_a_heading_or_a_list_gives_text_or_nothing() {
    assert_eq!(opening("# Pasta\n\nBoil water first.", true).map(|o| o.text).as_deref(), Some("Boil water first."));
    assert_eq!(opening("## Steps\n", true), None);
    assert_eq!(opening("- flour\n- eggs\n", true).map(|o| o.text).as_deref(), Some("flour · eggs"));
    assert_eq!(opening("-\n", true), None);
}

#[test]
fn a_page_opening_with_a_list_gives_its_items_without_their_markers() {
    for (content, expected) in [
        ("- flour\n- eggs\n", "flour · eggs"),
        ("* flour\n+ eggs\n", "flour · eggs"),
        ("- flour\n  - sifted\n- eggs, from\n  the farm\n", "flour · sifted · eggs, from the farm"),
        ("- - flour\n  - eggs\n", "flour · eggs"),
        ("> - flour\n> - eggs\n", "flour · eggs"),
        ("- [ ] flour\n- [x] eggs\n", "flour · eggs"),
        ("- [ ] flour\n\n- [x] eggs\n", "flour"),
        ("- Boil water.\n- **Salt it.**\n- Wait\n", "Boil water. Salt it. Wait"),
        ("- 歌剧演员\n- 客座讲师，\n- 编剧\n", "歌剧演员 · 客座讲师， 编剧"),
        ("Buy:\n- flour\n- eggs\n", "Buy: flour · eggs"),
        ("-\n- eggs\n", "eggs"),
        ("- #music practice\n- scales\n", "#music practice · scales"),
        ("- ---flag turns it on\n- flour\n", "---flag turns it on · flour"),
        ("-\n\nFresh eggs\n", "Fresh eggs"),
        ("- flour\n  1. sift\n", "flour 1. sift"),
        // Not bullets: a number the page shows, a dash and a sum in prose.
        ("1986. A great year.\n", "1986. A great year."),
        ("1. flour\n2. eggs\n", "1. flour 2. eggs"),
        ("It rained - hard.\n", "It rained - hard."),
        ("\\- flour is not a bullet.\n", "- flour is not a bullet."),
    ] {
        assert_eq!(extract_description(content, true), expected, "{content:?}");
    }
}

#[test]
fn a_list_cut_for_length_does_not_end_on_a_separator() {
    let content = format!("- {}\n- {}\n", "word ".repeat(31).trim(), "longer".repeat(5));
    assert_eq!(extract_description(&content, true), format!("{}…", "word ".repeat(31).trim()));
    assert_eq!(extract_description_markdown(&content, true), format!("{}…", "word ".repeat(31).trim()));
}

#[test]
fn a_cut_trims_any_whitespace_before_the_ellipsis() {
    let words = "字".repeat(159);
    assert_eq!(extract_description(&format!("{words}\u{3000}{words}"), true), format!("{words}…"));
}

/// A comment the page never shows stays off the cards too, the members-only
/// marker included, with or without a blank line before it.
#[test]
fn an_html_comment_never_shows_in_either_form_of_the_excerpt() {
    for (content, words) in [
        ("Public words.\n<!--members-only-->\nSign in to read.\n", "Public words. Sign in to read."),
        ("Public words. <!--members-only-->\n", "Public words."),
        ("Plain words <!-- check\nthis --> go on.\n", "Plain words go on."),
    ] {
        assert_eq!(extract_description(content, true), words, "plain: {content:?}");
        assert_eq!(render_description_html(&extract_description_markdown(content, true)), words, "markdown: {content:?}");
    }
}

#[test]
fn comment_removal_keeps_what_the_page_shows() {
    for (text, kept) in [
        ("Write `<!-- note -->` first. <!-- x -->", "Write `<!-- note -->` first. "),
        ("Use ``a ` <!-- b -->`` here", "Use ``a ` <!-- b -->`` here"),
        ("A lone ` then <!-- x -->end", "A lone ` then end"),
        (r"An escaped \<!-- note --> stays", r"An escaped \<!-- note --> stays"),
        ("An open <!-- note and 1 < 2", "An open <!-- note and 1 < 2"),
        ("申请人<!-- 注 -->名单", "申请人名单"),
    ] {
        assert_eq!(without_comments(text), kept, "{text:?}");
    }
}
