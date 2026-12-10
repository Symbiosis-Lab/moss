//! Headings a page draws with font size alone, through the crawl's own extraction.

use super::*;
use crate::vault::import::scrape::converter::extract_article;

const PAGE: &str = "https://guild.example/principles/";

const SHEET: &str = "body{margin:0;font-family:Sans}
h1{font-size:53px;font-weight:500}h2{font-size:28px}h3{font-size:20px}
.header{font-size:42px;font-weight:500;line-height:1.14}
@media (min-width:992px){.header{font-size:53px}}
.faq-section__header{font-size:14px}
@media (min-width:992px){.faq-section__header{font-size:28px}}
.faq-pair__question{font-size:20px}
.faq-pair__answer{font-size:14px}";

const ANSWER: &str = "We rotate the chair every season so that no single voice sets the agenda for the whole guild, and the notes of each meeting are shared with every member within the week.";

fn pair(question: &str) -> String {
    format!(r##"<div class="faq-pair"><a class="faq-pair__question">{question}</a><div class="faq-pair__answer"><p>{ANSWER}</p><p>{ANSWER}</p></div></div>"##)
}

/// A page whose headings are styled divs and links, in a footer that keeps its own `<h3>`.
fn guild_page(sheet: &str, extra_head: &str, main: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><title>Principles</title>{extra_head}<style data-identity="gatsby-global-css">{sheet}</style></head>
<body><div id="___gatsby"><div class="layout"><main>{main}</main>
<footer><h3>Powered by</h3><p>Lantern Guild</p></footer></div></div></body></html>"#
    )
}

fn principles() -> String {
    let main = format!(
        r#"<div class="header">What we hold to</div><div class="faq-section__header">Meeting</div>{}{}"#,
        pair("01. Why do we rotate the chair?"),
        pair("02. Who reads the notes?")
    );
    guild_page(SHEET, "", &main)
}

fn lines(md: &str) -> Vec<&str> {
    md.lines().collect()
}

#[test]
fn a_page_of_styled_blocks_reads_its_title_and_questions_as_headings() {
    let md = extract_article(&principles(), PAGE).markdown;
    let l = lines(&md);
    assert!(l.contains(&"# What we hold to"), "{md}");
    assert!(l.contains(&"### 01. Why do we rotate the chair?"), "{md}");
    assert!(l.contains(&"### 02. Who reads the notes?"), "{md}");
}

#[test]
fn a_block_whose_size_differs_across_widths_stays_a_paragraph() {
    let md = extract_article(&principles(), PAGE).markdown;
    assert!(lines(&md).contains(&"Meeting"), "{md}");
}

fn scale_of(page: &str) -> HeadingScale {
    HeadingScale::of_page(page).expect("a page that sizes its own text")
}

#[test]
fn the_reading_size_is_the_font_size_holding_the_most_text_not_the_bodys() {
    let scale = scale_of(&principles());
    assert_eq!([scale.at[0].reading, scale.at[1].reading], [14.0, 14.0]);
    assert_eq!(scale.at[0].levels[..3], [53.0, 28.0, 20.0]);
    assert_eq!(scale.at[0].levels[3..], DEFAULT_PX[3..]);
}

#[test]
fn the_report_lists_each_block_read_by_size_and_each_left_as_text() {
    let (_, read) = promote_sized_blocks(&principles(), &scale_of(&principles()));
    let shown: Vec<String> = read.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        [
            "h1: What we hold to",
            "left as text, its size differs by width: Meeting",
            "h3: 01. Why do we rotate the chair?",
            "h3: 02. Who reads the notes?"
        ]
    );
}

const BODY_TEXT: &str = "Plain running text that fills most of the page with the browser's own size, long enough to be the size most of the page's characters are set in.";

/// Blocks promoted from `main` under `sheet`, as `h<level>: text`.
fn promoted(sheet: &str, main: &str) -> Vec<String> {
    let page = guild_page(sheet, "", &format!("{main}<p>{BODY_TEXT}</p><p>{BODY_TEXT}</p>"));
    let Some(scale) = HeadingScale::of_page(&page) else { return Vec::new() };
    promote_sized_blocks(&page, &scale).1.iter().map(ToString::to_string).collect()
}

const BIG: &str = ".big{font-size:40px}.small{font-size:14px}";

#[test]
fn a_big_inline_block_is_a_heading_and_what_shapes_a_paragraph_is_not() {
    assert_eq!(promoted(BIG, r#"<div class="big">Tidy title</div>"#), ["h1: Tidy title"]);
    for (why, main) in [
        ("a lead ends in a full stop", r#"<div class="big">A short lead.</div>"#),
        ("a stat is digits", r#"<div class="big">1,200</div>"#),
        ("a block child makes it a container", r#"<div class="big"><p class="small">Inner</p>Caption</div>"#),
        ("a link among other words is a sentence", r#"<div class="big"><a href="/x">Read</a> more things</div>"#),
        ("a quote is not the page's", r#"<blockquote><div class="big">Quoted</div></blockquote>"#),
        ("a figure is not the page's", r#"<figure><div class="big">Captioned</div></figure>"#),
        ("a button is not the page's", r#"<button><span class="big">Press</span></button>"#),
        ("nav is chrome", r#"<nav><div class="big">Menu</div></nav>"#),
        ("a header is chrome", r#"<header><div class="big">Masthead</div></header>"#),
        ("a word inside a line is no block", r#"<p>Some <span class="big">big</span> words</p>"#),
    ] {
        assert!(promoted(BIG, main).is_empty(), "{why}");
    }
    assert_eq!(promoted(BIG, r#"<div class="big"><a href="/x">Read more</a></div>"#), ["h1: Read more"]);
}

#[test]
fn a_page_with_a_heading_of_its_own_is_left_alone() {
    assert!(promoted(BIG, r#"<h2>Real</h2><div class="big">Tidy title</div>"#).is_empty());
}

#[test]
fn the_browsers_heading_sizes_stand_where_the_page_sets_none() {
    assert_eq!(promoted(".big{font-size:32px}", r#"<div class="big">Tidy title</div>"#), ["h1: Tidy title"]);
    assert_eq!(promoted(".big{font-size:24px}", r#"<div class="big">Tidy title</div>"#), ["h2: Tidy title"]);
    assert!(promoted(".big{font-size:17px}", r#"<div class="big">Tidy title</div>"#).is_empty(), "under 1.25 times the reading size");
}

#[test]
fn a_rule_under_a_condition_the_reader_skips_leaves_the_size_unknown() {
    let main = r#"<div class="big">Tidy title</div>"#;
    assert_eq!(promoted(".big{font-size:24px}", main), ["h2: Tidy title"]);
    assert!(promoted(".big{font-size:24px}@media (min-width:62em){.big{font-size:40px}}", main).is_empty());
    assert!(promoted(".big{font-size:24px}@supports (display:grid){.big{font-size:40px}}", main).is_empty());
    assert_eq!(promoted(".big{font-size:24px}@media print{.big{font-size:10px}}", main), ["h2: Tidy title"]);
    assert_eq!(promoted(".big{font-size:24px}@media screen and (min-width:100px) and (max-width:2000px){.big{font-size:24px}}", main), ["h2: Tidy title"]);
}

#[test]
fn a_stylesheet_outside_the_page_leaves_the_page_unread() {
    let sheet = r#"<link rel="stylesheet" href="/site.css">"#;
    assert!(HeadingScale::of_page(&guild_page(BIG, sheet, "<p>x</p>")).is_none());
    assert!(HeadingScale::of_page(&guild_page(BIG, r#"<link rel="stylesheet" href="/p.css" media="print">"#, "<p>x</p>")).is_some());
    assert!(HeadingScale::of_page(&guild_page("p{margin:0}", "", "<p>x</p>")).is_none(), "no font size is stated");
}

#[test]
fn a_size_in_a_style_attribute_counts() {
    let page = guild_page("p{margin:0}", "", &format!(r#"<div style="font-size:40px">Tidy title</div><p>{BODY_TEXT}</p>"#));
    assert_eq!(promote_sized_blocks(&page, &scale_of(&page)).1[0].to_string(), "h1: Tidy title");
}
