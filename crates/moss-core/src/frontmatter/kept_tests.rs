use super::*;

fn kept(content: &str) -> Option<String> {
    kept_fields(content, |key| !matches!(key, "fee" | "syndicate"))
}

#[test]
fn fields_left_out_and_comments_between_fields_go() {
    let page = "---\n# who to bill\ntitle: Harbor at dusk\nfee: 450\n\n# the channels\nsyndicate:\n  - bluesky\ndate: 2026-05-02\n---\nBody # stays\n";
    assert_eq!(kept(page).unwrap(), "---\ntitle: Harbor at dusk\ndate: 2026-05-02\n---\nBody # stays\n");
}

#[test]
fn a_file_with_nothing_to_take_out_is_byte_for_byte_the_authors() {
    let page = "---\ntitle: \"Harbor: at dusk\"\ntags:\n  - sea\n---\nText\n";
    assert_eq!(kept(page).unwrap(), page);
    assert_eq!(kept("No header\n").unwrap(), "No header\n");
}

#[test]
fn a_block_text_holding_a_heading_is_copied_whole() {
    let page = "---\nsections:\n  - text: |\n      # Heading\n      Words # not a comment\n    # a note\n    layout: wide\n---\n";
    assert_eq!(kept(page).unwrap(), "---\nsections:\n  - text: |\n      # Heading\n      Words # not a comment\n    layout: wide\n---\n");
}

#[test]
fn a_quoted_continuation_line_starting_with_a_hash_is_whole() {
    let page = "---\ndescription: \"Two lines,\n  # and this is text\" # a note\ntitle: Don't # a note\n---\n";
    assert_eq!(kept(page).unwrap(), "---\ndescription: \"Two lines,\n  # and this is text\"\ntitle: Don't\n---\n");
}

#[test]
fn a_nested_trailing_comment_goes() {
    let page = "---\ntags:\n  - sea # for Ana\n  - [a, b] # flow\n---\n";
    assert_eq!(kept(page).unwrap(), "---\ntags:\n  - sea\n  - [a, b]\n---\n");
}

#[test]
fn a_nested_comment_line_goes_at_any_indent() {
    let page = "---\ntags:\n  # waiting for Ana\n  - sea\n# at the margin\n  - land\n---\n";
    assert_eq!(kept(page).unwrap(), "---\ntags:\n  - sea\n  - land\n---\n");
}

#[test]
fn a_bar_at_the_end_of_a_value_opens_no_block() {
    let page = "---\ntags:\n  - x # note |\n    # private\ntitle: a -> b |\n  # private too\n---\n";
    assert_eq!(kept(page).unwrap(), "---\ntags:\n  - x\ntitle: a -> b |\n---\n");
}

#[test]
fn front_matter_that_cant_be_read_leaves_the_file_out() {
    assert_eq!(kept("---\ntitle: [unclosed\n---\n"), None);
}

#[test]
fn a_block_opened_before_a_comment_keeps_its_text() {
    let page = "---\nbody: | # note\n  # Heading\n---\n";
    assert_eq!(kept(page).unwrap(), "---\nbody: |\n  # Heading\n---\n");
}
