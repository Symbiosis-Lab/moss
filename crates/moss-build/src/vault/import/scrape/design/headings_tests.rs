//! Headings a page draws with font size alone, through the crawl's own extraction.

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

fn pair(id: &str, question: &str) -> String {
    format!(r##"<div class="faq-pair"><a class="faq-pair__question" href="#{id}">{question}</a><div class="faq-pair__answer"><p>{ANSWER}</p><p>{ANSWER}</p></div></div>"##)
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
        pair("chair", "Why do we rotate the chair?"),
        pair("notes", "Who reads the notes?")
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
    assert!(l.contains(&"### [Why do we rotate the chair?](#chair)"), "{md}");
    assert!(l.contains(&"### [Who reads the notes?](#notes)"), "{md}");
}

#[test]
fn a_block_whose_size_differs_across_widths_stays_a_paragraph() {
    let md = extract_article(&principles(), PAGE).markdown;
    assert!(lines(&md).contains(&"Meeting"), "{md}");
}
