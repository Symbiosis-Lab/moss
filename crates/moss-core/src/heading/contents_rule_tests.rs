use super::*;
use crate::ast::parse;

fn words(n: usize) -> String {
    vec!["word"; n].join(" ")
}

fn bar(md: &str) -> bool {
    wants_contents_list(&parse(md).blocks)
}

#[test]
fn cjk_characters_count_half_a_word() {
    let han = "字".repeat(160);
    assert!(bar(&format!("## A\n\n{han}\n\n## B\n\n{han}\n")));
    let short = "字".repeat(159);
    assert!(!bar(&format!("## A\n\n{han}\n\n## B\n\n{short}\n")));
    // Kana and Hangul count the same.
    assert_eq!(half_words("かたカナ한글"), 6);
    assert_eq!(half_words("one, two-three 4"), 8);
}

#[test]
fn tables_grids_pictures_and_code_hold_no_text_and_quotes_do() {
    let w = words(200);
    let not_text = [
        format!("| a | b |\n|---|---|\n| {w} | x |"),
        format!(":::grid\n{w}\n:::"),
        "![".to_string() + &w + "](x.png)",
        format!("```\n{w}\n```"),
    ];
    for block in not_text {
        assert!(!bar(&format!("## A\n\n{block}\n\n## B\n\n{block}\n")), "{block}");
    }
    for block in [format!("> {w}"), format!("[{w}](https://example.com)")] {
        assert!(bar(&format!("## A\n\n{block}\n\n## B\n\n{block}\n")), "{block}");
    }
}

#[test]
fn two_headings_over_cards_and_a_few_links_have_no_bar() {
    let cards = ":::grid 3\n![[a.png]]\n+++\n![[b.png]]\n+++\n![[c.png]]\n:::";
    let links = "- [One](/one)\n- [Two](/two)\n- [Three](/three)";
    assert!(!bar(&format!("{}\n\n## All\n\n{cards}\n\n## Elsewhere\n\n{links}\n", words(300))));
}

#[test]
fn two_long_sections_have_a_bar_and_one_does_not() {
    assert!(bar(&format!("## A\n\n{}\n\n## B\n\n{}\n", words(80), words(80))));
    assert!(!bar(&format!("## A\n\n{}\n\n## B\n\n{}\n", words(80), words(79))));
    assert!(!bar(&format!("{}\n", words(2000))));
}

#[test]
fn list_items_count_toward_the_bar() {
    let list = format!("1. {}\n2. {}\n   - {}", words(30), words(30), words(20));
    let md = format!("## A\n\n{list}\n\n## B\n\n{list}\n");
    assert!(bar(&md));
}

#[test]
fn a_bar_section_holds_its_subsections() {
    let md = format!("## A\n\n### a1\n\n{}\n\n### a2\n\n{}\n\n## B\n\n{}\n", words(40), words(40), words(80));
    assert!(bar(&md));
}

#[test]
fn the_bar_lists_the_shallowest_level_used() {
    assert!(bar(&format!("### A\n\n{}\n\n### B\n\n{}\n", words(80), words(80))));
    assert!(!bar(&format!("## Only\n\n{}\n\n### A\n\n{}\n\n### B\n\n{}\n", words(10), words(80), words(80))));
}

#[test]
fn a_page_title_ends_a_bar_section() {
    assert!(!bar(&format!("## A\n\n{}\n\n# Title\n\n{}\n\n## B\n\n{}\n", words(40), words(80), words(80))));
}
