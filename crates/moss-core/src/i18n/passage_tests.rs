use super::*;

/// Stands in for moss-build's detector: sure of a text with an English article
/// in it, and of Chinese by one pair of characters.
fn detect(text: &str) -> Option<Language> {
    if text.contains('學') {
        Some(Language::ZhHant)
    } else if text.contains('学') {
        Some(Language::ZhHans)
    } else {
        text.split_whitespace().any(|w| w == "the").then_some(Language::En)
    }
}

fn on(page: &str, text: &str) -> String {
    PassageMarks::new(page, detect).classify(text).attrs
}

#[test]
fn a_chinese_page_marks_a_passage_in_another_script() {
    assert_eq!(on("zh-Hant", "Harbor Press opens the autumn issue of the journal."), r#" lang="en""#);
    assert_eq!(on("zh-Hant", "Nguyễn Trãi, Đặng Trần Côn"), r#" lang="""#);
    assert_eq!(on("zh-Hant", "Read the book 《海灣》 today"), r#" lang="en""#);
    assert_eq!(on("zh-Hant", "海灣書訊由 North Dock 與 Harbor Press 合辦，開放投稿。"), "");
    assert_eq!(on("zh-Hant", "2024–2025"), "");
}

#[test]
fn words_are_counted_and_not_letters() {
    assert_eq!(on("zh-Hant", "海灣讀書會 Harbor Press"), "");
    assert_eq!(on("zh-Hant", "海灣 it's well-known"), "");
    assert_eq!(on("zh-Hant", "海 it's the well-known"), r#" lang="en""#);
}

#[test]
fn an_address_is_not_counted_and_marks_a_chinese_passage() {
    for address in ["https://example.org/a-b/c", "www.example.net", "hello@example.com"] {
        assert_eq!(on("zh-Hant", &format!("來信{address}。")), " data-address", "{address}");
        assert_eq!(on("en", &format!("Write to {address}.")), "", "{address}");
        assert_eq!(on("zh-Hant", &format!("Write to the team, {address}")), r#" lang="en""#, "{address}");
    }
    for word in ["@harbor", "a@b", "3.5", "and/or"] {
        assert_eq!(on("zh-Hant", &format!("來信給我們{word}。")), "", "{word}");
    }
}

#[test]
fn a_page_in_another_script_marks_chinese_and_japanese() {
    assert_eq!(on("en", "海洋學"), r#" lang="zh-Hant""#);
    assert_eq!(on("de-AT", "海洋学"), r#" lang="zh-Hans""#);
    assert_eq!(on("en", "山水"), "");
    assert_eq!(on("fr", "これは日本の歌です"), r#" lang="ja""#);
    assert_eq!(on("en", "Deutsche Wörter"), "");
}

#[test]
fn a_japanese_or_korean_page_marks_nothing() {
    for page in ["ja", "ko-KR"] {
        assert_eq!(on(page, "Read the book https://example.org"), "");
        assert_eq!(on(page, "海洋學"), "");
    }
}

#[test]
fn inside_an_element_with_a_lang_nothing_is_marked() {
    let marks = PassageMarks::new("zh-Hant", detect);
    let marked = || !marks.classify("Read the book").attrs.is_empty();
    for (open, close) in [
        (r#"<div lang="de">"#, "</div>"),
        ("<SECTION class='a > b' LANG=de>", "</section>"),
    ] {
        marks.raw_html(open);
        assert!(!marked(), "{open}");
        marks.raw_html("<div><section><br><!-- </div></section> -->");
        marks.raw_html("</section></div>");
        assert!(!marked(), "{open}: an inner element closed it");
        marks.raw_html(close);
        assert!(marked(), "{close}");
    }
    marks.raw_html(r#"<div data-lang="de" title="a lang=de b" hreflang="de">"#);
    assert!(marked(), "no lang of its own");
}

#[test]
fn a_scope_ends_what_was_opened_in_it() {
    let marks = PassageMarks::new("zh-Hant", detect);
    let marked = || !marks.classify("Read the book").attrs.is_empty();
    {
        let _cell = marks.inside();
        marks.raw_html("<div lang=de>");
        assert!(!marked());
    }
    assert!(marked());
    marks.raw_html("<div lang=de>");
    {
        let _cell = marks.inside();
        marks.raw_html("</div>");
    }
    assert!(!marked(), "a stray close inside a cell doesn't end the element around it");
    {
        let _note = marks.apart();
        assert!(marked());
    }
    assert!(!marked());
}
