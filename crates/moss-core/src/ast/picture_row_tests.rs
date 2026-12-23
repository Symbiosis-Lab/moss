use crate::ast::{parse, Block};

/// The blocks, less where each picture's line is: the fenced form counts from its fence.
fn blocks(md: &str) -> Vec<Block> {
    fn forget_lines(blocks: &mut [Block]) {
        for block in blocks {
            match block {
                Block::Shortcode(crate::ast::Shortcode::Gallery(g)) => g.items.iter_mut().for_each(|i| i.line_offset = 0),
                Block::Shortcode(crate::ast::Shortcode::Grid(g)) => g.cells.iter_mut().for_each(|c| forget_lines(c)),
                _ => {}
            }
        }
    }
    let mut blocks = parse(md).blocks;
    forget_lines(&mut blocks);
    blocks
}

/// The plain form and the fenced form must build the same block.
fn same_as_fenced(plain: &str, fenced_body: &str) {
    let fenced = blocks(&format!(":::gallery rows\n{fenced_body}\n:::"));
    assert_eq!(blocks(plain), fenced, "plain: {plain:?}");
}

#[test]
fn two_pictures_on_lines_match_the_fenced_gallery() {
    same_as_fenced(
        "![The entrance door](door.jpg)\n![The room](room.jpg)",
        "![The entrance door](door.jpg)\n![The room](room.jpg)",
    );
}

#[test]
fn wiki_embed_pipe_text_is_the_alt_in_both_forms() {
    same_as_fenced("![[a.jpg|Dusk]]\n![[b.jpg|Dawn]]", "![[a.jpg|Dusk]]\n![[b.jpg|Dawn]]");
    same_as_fenced("![[a.jpg|Dusk|cover top]]\n![[b.jpg]]", "![[a.jpg|Dusk|cover top]]\n![[b.jpg]]");
}

#[test]
fn pictures_on_one_line_match() {
    same_as_fenced("![A](a.jpg) ![B](b.jpg)", "![A](a.jpg)\n![B](b.jpg)");
}

#[test]
fn wiki_embeds_match() {
    same_as_fenced("![[a.jpg]]\n![[b.png]]", "![[a.jpg]]\n![[b.png]]");
}

#[test]
fn italic_line_under_a_picture_is_its_caption() {
    same_as_fenced(
        "![A](a.jpg)\n*Dusk, [quay](q.md)*\n![B](b.jpg)\n*Dawn*",
        "![A](a.jpg)\n*Dusk, [quay](q.md)*\n![B](b.jpg)\n*Dawn*",
    );
}

#[test]
fn italic_line_under_several_pictures_on_one_line_captions_the_row() {
    match &blocks("![A](a.jpg) ![B](b.jpg) ![C](c.jpg)\n*Three covers*")[..] {
        [Block::Shortcode(crate::ast::Shortcode::Gallery(g))] => {
            assert_eq!(g.items.len(), 3);
            assert!(g.items.iter().all(|i| i.caption.is_empty()), "no picture owns it: {g:?}");
            assert!(!g.caption.is_empty(), "the row owns it: {g:?}");
        }
        other => panic!("expected one gallery, got {other:?}"),
    }
}

#[test]
fn bare_pipe_keeps_alt_only() {
    same_as_fenced("![A door|](a.jpg)\n![B](b.jpg)", "![A door|](a.jpg)\n![B](b.jpg)");
}

#[test]
fn a_gallery_is_made_of_rows() {
    match &blocks("![A](a.jpg)\n![B](b.jpg)")[..] {
        [Block::Shortcode(crate::ast::Shortcode::Gallery(g))] => {
            assert!(g.rows);
            assert_eq!(g.items.len(), 2);
        }
        other => panic!("expected one gallery, got {other:?}"),
    }
}

#[test]
fn what_stays_a_paragraph() {
    for md in [
        "![A](a.jpg)",                                  // one picture is a figure already
        "![A](a.jpg) and ![B](b.jpg)",                  // prose between
        "Look: ![A](a.jpg)\n![B](b.jpg)",               // prose before
        "[![A](a.jpg)](p/)\n![B](b.jpg)",               // linked picture
        "![A](a.jpg)\n![B](clip.mp4)",                  // video
        "![A|55%](a.jpg)\n![B](b.jpg)",                 // asks for a width
        "![A](a.jpg) *beta*\n![B](b.jpg)",              // italic on the picture's own line
        "![A](a.jpg)\n*one*\n*two*\n![B](b.jpg)",       // two captions
    ] {
        assert!(
            blocks(md).iter().all(|b| !matches!(b, Block::Shortcode(_))),
            "should stay a paragraph: {md:?}"
        );
    }
}

#[test]
fn a_grid_cell_takes_the_rule_and_a_lone_picture_does_not() {
    let cells = |md: &str| match blocks(md).into_iter().next() {
        Some(Block::Shortcode(crate::ast::Shortcode::Grid(g))) => g.cells,
        other => panic!("expected a grid, got {other:?}"),
    };
    let plain = cells(":::grid 2\n![A](a.jpg)\n![B](b.jpg)\n+++\ntext\n:::");
    let fenced = cells(":::grid 2\n:::gallery rows\n![A](a.jpg)\n![B](b.jpg)\n:::\n+++\ntext\n:::");
    assert_eq!(plain[0], fenced[0]);
    let single = cells(":::grid 2\n![A](a.jpg)\n+++\ntext\n:::");
    assert!(matches!(single[0][0], Block::Figure { .. }), "{:?}", single[0]);
}

/// A picture alone on a line of a mixed paragraph.
mod lines {
    use crate::ast::node::{Block, Inline};
    use crate::ast::parser::{parse_fragment_with_config, parse_with_config, ParseConfig};

    fn breaks() -> ParseConfig<'static> {
        ParseConfig { hard_line_breaks: true, emit_source_lines: true, ..Default::default() }
    }

    fn blocks(md: &str) -> Vec<Block> {
        parse_with_config(md, &breaks()).blocks
    }

    /// One letter per block: `t` a text paragraph, `P` a picture paragraph,
    /// `F` a figure, `G` a gallery, `q` a quote, `?` anything else.
    fn shape(blocks: &[Block]) -> String {
        blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph(i) if i.iter().any(|x| matches!(x, Inline::Text(t) if !t.trim().is_empty())) => 't',
                Block::Paragraph(_) => 'P',
                Block::Figure { .. } => 'F',
                Block::Shortcode(_) => 'G',
                Block::BlockQuote(_) => 'q',
                _ => '?',
            })
            .collect()
    }

    #[test]
    fn a_picture_on_the_line_after_text_is_its_own_paragraph() {
        assert_eq!(shape(&blocks("Some words.\n![](a.jpg)")), "tP");
        assert_eq!(shape(&blocks("![](a.jpg)\nSome words.")), "Pt");
        assert_eq!(shape(&blocks("One.\n![](a.jpg)\nTwo.")), "tPt");
    }

    #[test]
    fn the_split_matches_a_blank_line() {
        let plain = ParseConfig { hard_line_breaks: true, ..Default::default() };
        for (split, blank) in [
            ("Some words.\n![](a.jpg)", "Some words.\n\n![](a.jpg)"),
            ("![](a.jpg)\nSome words.", "![](a.jpg)\n\nSome words."),
            ("One.\nTwo.\n![](a.jpg)\nThree.", "One.\nTwo.\n\n![](a.jpg)\n\nThree."),
            ("Some words.\n![[a.jpg]]", "Some words.\n\n![[a.jpg]]"),
            ("Some words.\n![[clip.mp4]]", "Some words.\n\n![[clip.mp4]]"),
            ("Some words.\n![](a.jpg)\n![](b.jpg)", "Some words.\n\n![](a.jpg)\n![](b.jpg)"),
            ("Intro.\n![A](a.jpg)\n*Dusk*", "Intro.\n\n![A](a.jpg)\n*Dusk*"),
            ("![A](a.jpg)\n*Dusk*\nAfter.", "![A](a.jpg)\n*Dusk*\n\nAfter."),
            ("Intro.\n[![A](a.jpg)](https://example.com)\n*Dusk*", "Intro.\n\n[![A](a.jpg)](https://example.com)\n*Dusk*"),
            ("Intro.\n![[a.jpg]]\n*Dusk*", "Intro.\n\n![[a.jpg]]\n*Dusk*"),
            ("Intro.\n![[clip.mp4]]\n*Dusk*", "Intro.\n\n![[clip.mp4]]\n*Dusk*"),
            ("Intro.\n![A](a.jpg)\n*Dusk*\n![B](b.jpg)\n*Dawn*", "Intro.\n\n![A](a.jpg)\n*Dusk*\n![B](b.jpg)\n*Dawn*"),
        ] {
            assert_eq!(parse_with_config(split, &plain).blocks, parse_with_config(blank, &plain).blocks, "{split:?}");
        }
    }

    #[test]
    fn a_split_captioned_picture_honours_implicit_figure_off() {
        let off = ParseConfig { hard_line_breaks: true, implicit_figure: false, ..Default::default() };
        let (split, blank) = ("Intro.\n![A](a.jpg)\n*Dusk*", "Intro.\n\n![A](a.jpg)\n*Dusk*");
        let doc = parse_with_config(split, &off);
        assert_eq!(shape(&doc.blocks), "tP");
        assert_eq!(doc.blocks, parse_with_config(blank, &off).blocks);
    }

    #[test]
    fn only_an_italic_line_directly_under_a_picture_is_its_caption() {
        assert_eq!(shape(&blocks("![A](a.jpg)\n*One*\n*Two*\nAfter.")), "Ft");
        // The italic line above stays a paragraph of its own, not a caption.
        assert_eq!(shape(&blocks("*Above*\n![A](a.jpg)\nAfter.")), "PPt");
    }

    #[test]
    fn text_lines_around_a_picture_keep_their_breaks() {
        let b = blocks("One.\nTwo.\n![](a.jpg)");
        assert_eq!(shape(&b), "tP");
        let Block::Paragraph(text) = &b[0] else { panic!("{b:?}") };
        assert_eq!(text.iter().filter(|i| matches!(i, Inline::LineBreak)).count(), 1);
    }

    #[test]
    fn a_split_picture_keeps_its_alt_and_gets_no_caption() {
        let b = blocks("Some words.\n![A heron](a.jpg)");
        assert_eq!(shape(&b), "tP");
        let Block::Paragraph(p) = &b[1] else { panic!("{b:?}") };
        assert!(matches!(&p[..], [Inline::Image { alt, .. }] if alt == "A heron"), "{p:?}");
    }

    #[test]
    fn linked_pictures_and_wiki_embeds_split_too() {
        assert_eq!(shape(&blocks("Some words.\n[![](a.jpg)](https://example.com)")), "tP");
        assert_eq!(shape(&blocks("Some words.\n![[a.jpg]]")), "tP");
        assert_eq!(shape(&blocks("Some words.\n![[clip.mp4]]")), "tP");
    }

    #[test]
    fn a_run_of_picture_lines_is_a_row() {
        assert_eq!(shape(&blocks("Some words.\n![](a.jpg)\n![](b.jpg)")), "tG");
    }

    #[test]
    fn a_picture_beside_text_on_its_line_stays() {
        assert_eq!(shape(&blocks("Some words ![](a.jpg) more.")), "t");
        assert_eq!(shape(&blocks("![](a.jpg) a caption on the same line\nNext line.")), "t");
    }

    #[test]
    fn a_soft_break_is_a_space_and_does_not_split() {
        let plain = ParseConfig::default();
        assert_eq!(shape(&parse_with_config("Some words.\n![](a.jpg)", &plain).blocks), "t");
    }

    #[test]
    fn a_picture_with_its_italic_caption_line_is_still_a_figure() {
        assert_eq!(shape(&blocks("![A heron](a.jpg)\n*At dusk*")), "F");
    }

    #[test]
    fn each_piece_carries_its_own_source_lines() {
        let doc = parse_with_config("Intro.\n\nOne.\n*across\nlines*\n![](a.jpg)\nThree.", &breaks());
        assert_eq!(shape(&doc.blocks), "ttPt");
        let lines: Vec<_> = doc.block_meta.iter().map(|m| (m.source_line, m.source_end_line)).collect();
        assert_eq!(lines, [(Some(1), Some(1)), (Some(3), Some(5)), (Some(6), Some(6)), (Some(7), Some(7))]);

        // CommonMark breaks: the soft break is a space, the backslash break splits.
        let plain = ParseConfig { emit_source_lines: true, ..Default::default() };
        let doc = parse_with_config("One.\nTwo.\\\n![](a.jpg)", &plain);
        assert_eq!(shape(&doc.blocks), "tP");
        let lines: Vec<_> = doc.block_meta.iter().map(|m| m.source_line).collect();
        assert_eq!(lines, [Some(1), Some(3)]);
    }

    #[test]
    fn only_top_level_paragraphs_split() {
        assert_eq!(shape(&blocks("> Some words.\n> ![](a.jpg)")), "q");
        assert_eq!(shape(&parse_fragment_with_config("Some words.\n![](a.jpg)", &breaks()).blocks), "t");
    }
}

fn html(md: &str) -> String {
    let mut doc = parse(md);
    crate::ast::visit_urls_mut(&mut doc, |url| {
        if let crate::ast::Url::Unresolved(s) = url {
            *url = crate::ast::Url::resolved(s.clone(), crate::ast::UrlKind::Asset);
        }
    });
    crate::ast::render_document(&doc, &crate::ast::DefaultHooks::new())
}

#[test]
fn a_pixel_size_never_shows_as_alt_or_caption_text() {
    for md in [
        "![Org|120](a.png)",
        "Our partners ![Org|120](a.png) and more.",
        "[![Org|120](a.png)](https://example.org)",
        "![[a.png|Org|120]]",
        "![[a.png|120]]",
        ":::gallery\n![Org|120](a.png)\n![[b.png|Two|200x150]]\n:::",
    ] {
        let out = html(md);
        for token in ["|120", "|200x150", ">120<", "alt=\"120\"", "alt=\"Org|", "alt=\"Two|", "120</figcaption>"] {
            assert!(!out.contains(token), "{md:?} shows {token:?}: {out}");
        }
    }
}

#[test]
fn pictures_that_all_carry_a_pixel_size_stay_a_paragraph_at_those_sizes() {
    let out = html("![A|120](a.png)\n![B|200x150](b.png)");
    assert!(matches!(&blocks("![A|120](a.png)\n![B|200x150](b.png)")[..], [Block::Paragraph(_)]), "{out}");
    assert!(out.starts_with("<p data-pictures=\"sized\""), "{out}");
    assert!(out.contains("<img src=\"a.png\" width=\"120\" alt=\"A\" />"), "{out}");
    assert!(out.contains("<img src=\"b.png\" width=\"200\" height=\"150\" alt=\"B\" />"), "{out}");
    assert!(!out.contains("moss-gallery"), "{out}");
}

#[test]
fn linked_sized_pictures_stay_a_paragraph_at_their_sizes() {
    let out = html("[![A|120](a.png)](https://example.org/a)\n[![B|120](b.png)](https://example.org/b)\n[![C|120](c.png)](https://example.org/c)");
    assert!(out.starts_with("<p data-pictures=\"sized\""), "{out}");
    assert_eq!(out.matches("width=\"120\"").count(), 3, "{out}");
    assert!(out.contains("width=\"120\" alt=\"C\""), "{out}");
}

#[test]
fn pictures_without_a_size_are_still_a_gallery() {
    assert!(matches!(&blocks("![A](a.png)\n![B](b.png)")[..], [Block::Shortcode(crate::ast::Shortcode::Gallery(_))]));
    assert!(!html("![A](a.png)\n![B](b.png)").contains("data-pictures"));
}

#[test]
fn a_paragraph_where_only_some_pictures_are_sized_is_an_ordinary_paragraph() {
    let out = html("![A|120](a.png)\n![B](b.png)");
    assert!(matches!(&blocks("![A|120](a.png)\n![B](b.png)")[..], [Block::Paragraph(_)]), "{out}");
    assert!(out.starts_with("<p>"), "{out}");
    assert!(!out.contains("data-pictures"), "{out}");
}

#[test]
fn percent_sizes_on_pictures_sharing_a_paragraph_are_kept() {
    let out = html("![A|30%](a.png)\n![B|30%](b.png)");
    assert!(out.starts_with("<p data-pictures=\"sized\""), "{out}");
    assert_eq!(out.matches("style=\"width:30%\"").count(), 2, "{out}");
}

#[test]
fn a_lone_pixel_sized_picture_with_no_caption_line_stays_in_its_paragraph() {
    for (md, alt) in [("![Org|120](a.png)", "Org"), ("![[a.png|Org|120]]", "Org"), ("![[a.png|120]]", "")] {
        let out = html(md);
        assert!(out.starts_with("<p data-pictures=\"sized\""), "{md}: {out}");
        assert!(out.contains(&format!("width=\"120\" alt=\"{alt}\"")), "{md}: {out}");
        assert!(!out.contains("<figure"), "{md}: {out}");
    }
}

#[test]
fn a_lone_pixel_sized_picture_with_a_caption_line_is_a_figure_that_wide() {
    for md in ["![Org logo|120](a.png)\n*The partner*", "![[a.png|120]]\n*The partner*"] {
        let out = html(md);
        assert!(out.starts_with("<figure class=\"moss-image\" style=\"width:120px\""), "{md}: {out}");
        assert!(out.contains("<img src=\"a.png\" width=\"120\""), "{md}: {out}");
        assert!(out.contains("<figcaption>The partner</figcaption>"), "{md}: {out}");
    }
}

#[test]
fn a_lone_percent_picture_is_still_a_figure() {
    let out = html("![A dock|40%](a.png)");
    assert!(out.starts_with("<figure class=\"moss-image\" style=\"width:40%\""), "{out}");
}

#[test]
fn a_pixel_size_of_four_digits_is_named_once_in_the_build_notes() {
    let note = "'a.png': read 1931 as a width in pixels; a caption goes on the next line in italics";
    for md in ["![Org|1931](a.png)", "Text ![Org|1931](a.png)", "![Org|1931](a.png)\n*Cap*", "![[a.png|1931]]\n*Cap*"] {
        let notes = crate::ast::image_word_warnings(&parse(md));
        assert_eq!(notes.iter().filter(|n| *n == note).count(), 1, "{md}: {notes:?}");
    }
    assert!(crate::ast::image_word_warnings(&parse("![Org|999](a.png)")).is_empty());
}

#[test]
fn sized_pictures_on_their_own_lines_sit_in_one_row_under_hard_line_breaks() {
    let breaks = crate::ast::parser::ParseConfig { hard_line_breaks: true, ..Default::default() };
    let mut doc = crate::ast::parser::parse_with_config("[![A|120](a.png)](https://example.org/a)\n[![B|120](b.png)](https://example.org/b)", &breaks);
    crate::ast::visit_urls_mut(&mut doc, |url| {
        if let crate::ast::Url::Unresolved(s) = url {
            *url = crate::ast::Url::resolved(s.clone(), crate::ast::UrlKind::Asset);
        }
    });
    let out = crate::ast::render_document(&doc, &crate::ast::DefaultHooks::new());
    assert!(out.starts_with("<p data-pictures=\"sized\""), "{out}");
    assert!(!out.contains("<br"), "{out}");
}

#[test]
fn a_percent_in_running_text_or_beside_an_unsized_picture_is_not_applied() {
    for md in ["Text ![A|30%](a.png) more.", "![A|30%](a.png)\n![B](b.png)"] {
        let out = html(md);
        assert!(!out.contains("width:30%") && !out.contains("data-pictures"), "{md}: {out}");
    }
}

#[test]
fn a_row_can_mix_pixel_and_percent_sizes_in_both_image_forms() {
    let out = html("![A|120](a.png) ![[b.png|30%]] [![[c.png|80]]](https://example.org)");
    assert!(out.starts_with("<p data-pictures=\"sized\""), "{out}");
    assert!(out.contains("<img src=\"a.png\" width=\"120\" alt=\"A\" />"), "{out}");
    assert!(out.contains("<img src=\"b.png\" alt=\"\" style=\"width:30%\" />"), "{out}");
    assert!(out.contains("<img src=\"c.png\" width=\"80\""), "{out}");
}

#[test]
fn a_sized_picture_with_a_display_word_or_a_placement_is_an_uncaptioned_figure() {
    for md in ["![Org|cover|200x150](a.png)", "![Org|cover|align-left|200x150](a.png)"] {
        let out = html(md);
        assert!(out.starts_with("<figure class=\"moss-image"), "{md}: {out}");
        assert!(out.contains("width=\"200\" height=\"150\" alt=\"Org\" style=\"object-fit:cover\""), "{md}: {out}");
        assert!(!out.contains("<figcaption"), "{md}: {out}");
    }
}

#[test]
fn a_figure_with_a_percent_and_a_pixel_size_keeps_both() {
    let out = html("![Org|40%|120](a.png)\n*The partner*");
    assert!(out.starts_with("<figure class=\"moss-image\" style=\"width:40%\""), "{out}");
    assert!(out.contains("<img src=\"a.png\" width=\"120\""), "{out}");
}

#[test]
fn percent_pictures_on_the_lines_under_a_sentence_are_a_sized_row() {
    let breaks = crate::ast::parser::ParseConfig { hard_line_breaks: true, ..Default::default() };
    let mut doc = crate::ast::parser::parse_with_config("Our partners:\n[![A|30%](a.png)](https://example.org/a)\n![B|30%](b.png)", &breaks);
    crate::ast::visit_urls_mut(&mut doc, |url| {
        if let crate::ast::Url::Unresolved(s) = url {
            *url = crate::ast::Url::resolved(s.clone(), crate::ast::UrlKind::Asset);
        }
    });
    let out = crate::ast::render_document(&doc, &crate::ast::DefaultHooks::new());
    assert!(out.contains("<p data-pictures=\"sized\""), "{out}");
    assert_eq!(out.matches("style=\"width:30%\"").count(), 2, "{out}");
}

#[test]
fn a_percent_that_is_a_pictures_whole_bracket_text_is_its_size_not_its_alt() {
    let out = html("![40%](a.png) ![30%](b.png)");
    assert!(out.starts_with("<p data-pictures=\"sized\""), "{out}");
    assert!(out.contains("style=\"width:40%\"") && !out.contains("alt=\"40%\""), "{out}");
}
