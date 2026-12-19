//! Where the language of a passage is written in rendered HTML.

use super::{parse, render_document, visit_urls_mut, DefaultHooks, Document, Url, UrlKind};
use crate::i18n::{passage::PassageMarks, Language};

fn detect(text: &str) -> Option<Language> {
    if text.contains('學') { Some(Language::ZhHant) } else { text.contains("the ").then_some(Language::En) }
}

fn doc(md: &str) -> Document {
    let mut doc = parse(md);
    visit_urls_mut(&mut doc, |url| {
        if let Url::Unresolved(raw) = url {
            *url = Url::resolved(raw.clone(), UrlKind::External);
        }
    });
    doc
}

fn html(page: &str, md: &str) -> String {
    let marks = PassageMarks::new(page, detect);
    render_document(&doc(md), &DefaultHooks::new().with_passages(Some(&marks)))
}

const EN: &str = "Harbor Press opens the autumn issue.";
const ZH: &str = "海灣文學誌由 North Dock 主辦。";

#[test]
fn a_paragraph_an_item_and_a_quote_are_marked() {
    let out = html("zh-Hant", &format!("{EN}\n\n{ZH}\n\n- {EN}\n- {ZH}\n\n> {EN}\n"));
    assert_eq!(out.matches(&format!(r#"<p lang="en">{EN}</p>"#)).count(), 2, "{out}");
    assert!(out.contains(&format!(r#"<li lang="en">{EN}</li>"#)), "{out}");
    assert!(out.contains(&format!("<p>{ZH}</p>")) && out.contains(&format!("<li>{ZH}</li>")), "{out}");
    let out = html("en", &format!("{ZH}\n\n{EN}\n"));
    assert!(out.contains(&format!("<p lang=\"zh-Hant\">{ZH}</p>\n<p>{EN}</p>")), "{out}");
}

#[test]
fn a_chinese_passage_with_an_address_is_marked() {
    let out = html("zh-Hant", "網站：<https://example.org/b>\n\n- 來信 `hi@example.org`\n- 用 `npm install` 安裝\n");
    assert!(out.contains("<p data-address>") && out.contains("<li data-address>"), "{out}");
    assert!(out.contains("<li>用"), "{out}");
}

#[test]
fn a_note_is_marked() {
    let out = html("zh-Hant", &format!("{ZH}[^a][^b]\n\n[^a]: {EN}\n\n[^b]: {ZH}\n"));
    assert!(out.contains(&format!(r#"<p lang="en">{EN}"#)) && out.contains(&format!("<p>{ZH}")), "{out}");
}

#[test]
fn han_in_a_foreign_passage_keeps_its_page_language() {
    let sentence = "Read the book *《海邊書信》* to see how the sailors lived.";
    let source = format!("{sentence}\n\n- {sentence}\n\nRead the note.[^a]\n\n[^a]: {sentence}\n");
    let out = html("zh-Hant", &source);
    let body = r#"Read the book <em><span lang="zh-Hant">《海邊書信》</span></em> to see how the sailors lived."#;
    assert_eq!(out.matches(&format!(r#"<p lang="en">{body}"#)).count(), 2, "{out}");
    assert!(out.contains(&format!(r#"<li lang="en">{body}</li>"#)), "{out}");
    let out = html("zh", sentence);
    assert!(out.contains(r#"<span lang="zh">《海邊書信》</span>"#), "{out}");
}

#[test]
fn preserving_han_does_not_replace_authored_inline_language() {
    let out = html("zh-Hant", "Read the book <span lang=\"ja\">海辺</span> or the code `檔名` first.\n\n海邊本來就這樣寫。\n");
    assert!(out.contains(r#"<p lang="en">Read the book <span lang="ja">海辺</span> or the code <code><span lang="zh-Hant">檔名</span></code> first.</p>"#), "{out}");
    assert!(out.contains("<p>海邊本來就這樣寫。</p>"), "{out}");
}

#[test]
fn preservation_keeps_a_link_target_and_ideographic_variation_selector() {
    let out = html("zh-Hant", "Read the book [邊\u{e0100}](https://example.com/) to see how the sailors lived.");
    assert!(out.contains(r#"href="https://example.com/""#), "{out}");
    assert!(out.contains("<span lang=\"zh-Hant\">邊\u{e0100}</span></a>"), "{out}");
}

#[test]
fn supplementary_han_counts_as_han_and_keeps_the_page_tag() {
    let title = "《\u{2A700}\u{2F800}\u{31350}》";
    let long = format!("Read the book {title} to see how the sailors lived.");
    let short = format!("Read the {title}");
    let out = html("zh-Hant-TW", &format!("{long}\n\n{short}\n"));
    assert!(out.contains(&format!(r#"<p lang="en">Read the book <span lang="zh-Hant-TW">{title}</span>"#)), "{out}");
    assert!(out.contains(&format!("<p>{short}</p>")), "{out}");
}

/// An item with a list in it writes its own text in a `<p>`, so a mark never
/// sits on the `<li>` that holds the other items.
#[test]
fn an_item_does_not_hand_its_language_to_the_items_in_it() {
    let out = html("zh-Hant", &format!("- {EN}\n  - {ZH}\n- {ZH}\n  - {EN}\n"));
    assert!(out.contains(&format!("<li>\n<p lang=\"en\">{EN}</p>\n<ul>\n<li>{ZH}</li>")), "{out}");
    assert!(out.contains(&format!("<li>\n<p>{ZH}</p>\n<ul>\n<li lang=\"en\">{EN}</li>")), "{out}");
}

#[test]
fn a_picture_alone_is_not_marked() {
    let out = html("zh-Hant", "![The winner reads the book](a.png) ![The jury](b.png)\n");
    assert!(out.contains("<img") && !out.contains(" lang="), "{out}");
}

#[test]
fn a_language_set_by_hand_wins() {
    let out = html("zh-Hant", &format!("::: {{lang=de}}\n\n{EN}\n\n:::grid 2\n{EN}\n+++\n- {EN}\n:::\n\n:::\n\n{EN}\n"));
    assert_eq!(out.matches(r#" lang="en""#).count(), 1, "{out}");
    assert!(out.trim_end().ends_with(&format!(r#"<p lang="en">{EN}</p>"#)), "{out}");
    let out = html("zh-Hant", &format!("<div lang=\"de\">\n\n{EN}\n\n</div>\n\n{EN}\n"));
    assert_eq!(out.matches(r#" lang="en""#).count(), 1, "{out}");
}

#[test]
fn an_element_left_open_in_a_cell_ends_with_the_cell() {
    let out = html("zh-Hant", &format!(":::grid 2\n<div lang=\"de\">\n\n{EN}\n+++\n{EN}\n:::\n\n{EN}\n"));
    assert_eq!(out.matches(r#" lang="en""#).count(), 2, "{out}");
}

#[test]
fn a_note_starts_from_the_language_of_the_page() {
    let out = html("zh-Hant", &format!("{ZH}[^a]\n\n<div lang=\"de\">\n\n{EN}\n\n[^a]: {EN}\n"));
    let (body, notes) = out.split_once("<section class=\"moss-footnotes\"").expect("notes");
    assert!(!body.contains(r#" lang="en""#) && notes.contains(r#"<p lang="en">"#), "{out}");
}

#[test]
fn a_japanese_quote_keeps_its_one_mark() {
    let out = html("en", ":::grid 2\n> これは日本の歌です\n\n*Source*\n+++\nb\n:::\n");
    assert_eq!(out.matches(r#"lang="ja""#).count(), 1, "{out}");
}

#[test]
fn a_render_without_a_page_marks_nothing() {
    let out = render_document(&doc(&format!("{EN}\n\n{ZH} <https://example.org>\n")), &DefaultHooks::new());
    assert!(!out.contains(" lang=") && !out.contains("data-address"), "{out}");
}
