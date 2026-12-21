use super::*;

fn cleaned(content: &str) -> String {
    clean(content, false, &|path| matches!(path, "foto.jpg" | "Bilder/Ein Bild.png" | "a%b.png"))
}

fn guest_cleaned(content: &str) -> String {
    clean(content, true, &|_| true)
}

/// The page as a reader sees it: its text with nothing but what a parser makes of it.
fn read(markdown: &str) -> String {
    let mut out = String::new();
    for event in crate::ast::pulldown(body(markdown), crate::ast::parser::parser_options(true)) {
        match event {
            Event::Text(t) | Event::Code(t) => out.push_str(&t),
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            Event::End(tag) if is_block_end(&tag) => out.push('\n'),
            Event::Html(h) | Event::InlineHtml(h) => panic!("html {h:?} in {markdown}"),
            _ => {}
        }
    }
    out
}

const PAGES: &[&str] = &[
    "Eine Gabe: 12:30 Uhr, 3.5 km - für alle!\nUnd weiter.",
    "# Titel {#id .class onclick=x}\n\nEin *schöner* und **fetter** ~~alter~~ Text.",
    "- eins\n- zwei\n  - tief\n\n1. a\n2. b\n\n7) c\n",
    "- loose\n\n  zweiter Absatz\n\n- noch\n",
    "- a\n\n+ b\n\n- c\n\n<!-- x -->\n\n- d\n  - * * *\n",
    "> [!note]- Achtung\n> Text",
    "> Zitat\n> weiter\n\n---\n\nEnde  \nneue Zeile",
    "`code $x$ %%` und ``a`b``\n\n```mermaid\ngraph {{x}}\n  :::\n```\n\n    indent <script>\n",
    "[[about]] ![[about]] {{title}} %%weg%% ==mark== $x^2$ #tag @wer ^block [^1] :smile: <b>fett</b>",
    ":::form\nname\n:::\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nBegriff\n: Bedeutung",
    "1986\\. Ein Jahr\n\n\\- kein Punkt\n\n\\# kein Titel -- --- ---",
    "[Laden](https://example.org/a_b?x=1&y==2%%z) und https://example.org/c_d_e. Ende (https://example.org/f)",
    "![Ein Foto|wide](foto.jpg) ![](Bilder/Ein%20Bild.png) ![p](a%25b.png)",
    "key: value\nzwei: drei\n\ntext\n\n- [ ] offen\n- [x] fertig",
    "1. a\n\n<https://example.org/%zz?a=1&b=[2]>\n\n7. c",
    "- <https://example.org/x>\n\n> https://example.org/x",
    "![](https://example.org/p.jpg)",
    "Ja!\\\nhttps://example.org/x\\\nUnd mehr",
];

#[test]
fn cleaning_twice_changes_nothing() {
    for page in PAGES {
        let once = cleaned(page);
        assert_eq!(cleaned(&once), once, "{page}");
    }
}

/// Signs that mean something to moss are shown as they were typed.
#[test]
fn a_reader_sees_the_text_as_typed() {
    for (typed, seen) in [
        ("[[about]] {{title}} {onclick=x} ==m== $x^2$ #tag @wer ^b :smile:", "[[about]] {{title}} {onclick=x} ==m== $x^2$ #tag @wer ^b :smile:"),
        ("%%weg%%", "%%weg%%"),
        (":::form\nname\n:::", ":::form\nname\n:::"),
        ("12:30 Uhr, 3.5 km - für alle!", "12:30 Uhr, 3.5 km - für alle!"),
        ("1986\\. Ein Jahr", "1986. Ein Jahr"),
        ("\\- kein Punkt -- --- *** ende", "- kein Punkt -- --- *** ende"),
        ("a <b onclick=x>fett</b> b", "a <b onclick=x>fett</b> b"),
        ("<div class=x>\nim Kasten &amp; mehr\n</div>", "<div class=x>\nim Kasten &amp; mehr\n</div>"),
        ("<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>", "<script>alert(1)</script>\n<img src=x onerror=alert(1)>"),
        ("<!-- weg -->", "<!-- weg -->"),
        ("| a | b |\n|---|---|", "| a | b |\n|---|---|"),
        ("AT&amp;T &lt;script&gt;", "AT&T <script>"),
    ] {
        assert_eq!(read(&cleaned(typed)).trim(), seen, "{}", cleaned(typed));
    }
}

#[test]
fn lists_quotes_headings_and_emphasis_stay() {
    for (typed, kept) in [
        ("# Titel", "# Titel"), ("- eins\n- zwei", "- eins\n- zwei"), ("3. c\n4. d", "3. c\n4. d"),
        ("1. a\n\n7) c", "1. a\n\n7) c"), ("- a\n\n* b\n\n- c", "- a\n\n+ b\n\n- c"), ("> Zitat", "> Zitat"),
        ("*a* **b** ~~c~~ `d`", "*a* **b** ~~c~~ `d`"), ("a  \nb", "a\\\nb"), ("a\n\nb", "a\n\nb"),
        ("- eins\n  - tief", "- eins\n\n  - tief"), ("```rust\nx\n```", "```\nx\n```"),
    ] {
        assert_eq!(body(&cleaned(typed)).trim(), kept);
    }
}

/// The body of a page that says itself where its card leads.
fn with_outlet(typed: &str) -> String {
    body(&cleaned(&format!("---\nexternal_url: https://own.example/\n---\n{typed}"))).trim().to_string()
}

#[test]
fn a_link_leads_to_the_web_or_is_its_text() {
    for (typed, kept) in [
        ("[a](https://example.org)", "[a](<https://example.org>)"),
        ("[a](HTTP://example.org/ü?a=1&b=2)", "[a](<HTTP://example.org/ü?a=1&amp;b=2>)"),
        ("[a][r]\n\n[r]: https://example.org", "[a](<https://example.org>)"),
        ("<https://example.org/x>", "[https&#58;//example.org/x](<https://example.org/x>)"),
        ("Siehe https://example.org/x.", "Siehe [https&#58;//example.org/x](<https://example.org/x>)."),
        ("[https://b.example](https://a.example)", "[https&#58;//b.example](<https://a.example>)"),
    ] {
        assert_eq!(with_outlet(typed), kept);
    }
    for address in ["javascript:alert(1)", "JaVaScript:x", "data:text/html,x", "about.md", "/about", "//example.org", "#top", "file:///etc", "https://", "mailto:a@example.org"] {
        assert_eq!(body(&cleaned(&format!("[a](<{address}>)"))).trim(), "a", "{address}");
    }
}

/// The forms a cloud drive's editor saves, and the ones a person types.
#[test]
fn the_only_link_of_a_page_is_where_its_card_leads() {
    let link = "https://example.org/x?a=1&b=2";
    for (typed, kept) in [
        (format!("<{link}>\n\nEin Honigglas"), "Ein Honigglas"), (format!("Ein Honigglas.\n\n{link}"), "Ein Honigglas."),
        (format!("Ein Honigglas\n{link}\nvom Imker"), "Ein Honigglas\nvom Imker"), (format!("Toll! {link}"), "Toll&#33;"),
        (format!("Ein Honigglas\\\n<{link}>"), "Ein Honigglas"), (format!("Ein Honigglas\\\n[{link}]({link})\\\nvom Imker"), "Ein Honigglas\\\nvom Imker"),
        (format!("<{link}>"), ""), (format!("[Imker]({link})"), "[Imker](<https://example.org/x?a=1&amp;b=2>)"),
        (format!("Frag a@example.org [per Mail](mailto:a@example.org).\n\n{link}"), "Frag a&#64;example.org per Mail."),
        (format!("Mehr bei {link}."), "Mehr bei ."),
    ] {
        let page = cleaned(&typed);
        assert_eq!(frontmatter_map(&page).get("external_url").and_then(Value::as_str), Some(link), "{typed}");
        assert_eq!(body(&page).trim(), kept, "{typed}");
        assert_eq!(cleaned(&page), page);
    }
    for typed in ["https://a.example https://b.example", "Kein Link", "[a](mailto:a@example.org)", "`https://a.example`"] {
        assert!(!frontmatter_map(&cleaned(typed)).contains_key("external_url"), "{typed}");
    }
    let own = cleaned("---\nexternal_url: https://own.example/\n---\nhttps://example.org/x");
    assert!(own.contains("external_url: https://own.example/") && own.contains("(<https://example.org/x>)"), "{own}");
}

/// A sign doubled in an address could pair with another across the page's code.
#[test]
fn an_address_holds_no_sign_of_moss() {
    let page = cleaned("[a](<https://example.org/%%a==b$c[[d]]{e}`f|g%20h>)");
    assert!(page.contains("(<https://example.org/%25%25a=%3Db%24c%5B%5Bd%5D%5D%7Be%7D%60f%7Cg%20h>)"), "{page}");
}

#[test]
fn a_picture_is_one_the_site_has() {
    for (typed, kept) in [
        ("![Foto](foto.jpg)", "![Foto](<foto.jpg>)"), ("![x|wide](foto.jpg)", "![x wide](<foto.jpg>)"),
        ("![](Bilder/Ein%20Bild.png)", "![](<Bilder/Ein%20Bild.png>)"),
        ("![Foto](https://example.org/p.jpg)", "[Foto](<https://example.org/p.jpg>)"),
        ("![](https://example.org/p.jpg)", "[https&#58;//example.org/p.jpg](<https://example.org/p.jpg>)"),
        ("[![Foto](foto.jpg)](https://example.org)", "[![Foto](<foto.jpg>)](<https://example.org>)"),
        ("x ![weg](fehlt.jpg)", "x"), ("x ![weg](../foto.jpg)", "x"), ("x ![weg](/foto.jpg)", "x"), ("x ![weg](./foto.jpg)", "x"),
    ] {
        assert_eq!(with_outlet(typed), kept);
    }
}

#[test]
fn the_header_holds_the_few_fields_a_plain_page_has() {
    let page = cleaned("---\ntitle: \"Ein [[about]] <b>{x}</b>\"\ncover: foto.jpg\nexternal_url: https://example.org/a b\norder: 3\nweight: 4\ndraft: true\n\
        url: /\nhome: true\nslot: footer\nmembers: paid\ncascade: {members: paid}\naliases: [/]\ntags: [x]\nuid: abc\nlang: ar\npartial: true\nnav: true\nscripts: [x]\n---\nText");
    let fields = frontmatter_map(&page);
    let mut names: Vec<_> = fields.keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(names, ["cover", "draft", "external_url", "order", "title", "weight"]);
    assert_eq!(fields["title"].as_str(), Some("Ein [ [about] ] <b>{x}</b>"));
    assert_eq!(fields["external_url"].as_str(), Some("https://example.org/a%20b"));
    for (field, value) in [("cover", "https://example.org/p.jpg"), ("cover", "../foto.jpg"), ("cover", "film.mp4"), ("cover", "[[foto.jpg]]"),
        ("external_url", "javascript:alert(1)"), ("external_url", "/about"), ("order", "\"1\""), ("draft", "maybe")] {
        assert!(frontmatter_map(&cleaned(&format!("---\n{field}: {value}\n---\nText"))).is_empty(), "{field}: {value}");
    }
}

/// Text that reads as front matter, in either dialect, is text.
#[test]
fn a_second_header_in_the_body_is_text() {
    for typed in ["---\n---\nhome: true\n---\nText", "---\ntitle: a\n---\n---\nhome: true\n---\nText", "\n\nhome: true\n---\nText"] {
        let page = cleaned(typed);
        assert!(!frontmatter_map(&page).contains_key("home"), "{page}");
        assert_eq!(cleaned(&page), page);
    }
}

/// 64 KB of one opening sign is the most one file can nest.
#[test]
fn deep_nesting_neither_overflows_nor_stalls() {
    let started = std::time::Instant::now();
    for page in [">".repeat(60_000) + "x", "- ".repeat(30_000) + "x", "*a ".repeat(10_000) + &"a* ".repeat(10_000), "[".repeat(60_000),
        "**a _b ".repeat(8_000), "![".repeat(30_000), ".".repeat(60_000), "1".repeat(60_000), "<a ".repeat(20_000), "`".repeat(60_000), "http://".repeat(9_000)] {
        let once = cleaned(&page);
        assert!(once.len() < 2_000_000, "{}", page.get(..4).unwrap_or(""));
    }
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

/// A guest keeps no header and no picture: its title is its file's name, shown as text where it is typed.
#[test]
fn a_guest_page_keeps_no_field_and_no_picture() {
    let typed = "---\ntitle: Evil\ncover: foto.jpg\nweight: 3\nexternal_url: https://own.example/\n---\nEin ![Foto](foto.jpg) und [![x](foto.jpg)](https://a.example)";
    let page = guest_cleaned(typed);
    assert_eq!(frontmatter_map(&page).keys().map(String::as_str).collect::<Vec<_>>(), ["external_url"], "{page}");
    assert!(!page.contains("](<foto.jpg>)") && !page.contains("Evil"), "{page}");
    assert_eq!(read(&page).trim(), "Ein ![Foto](foto.jpg) und ![x](foto.jpg)", "{page}");
    assert!(cleaned(typed).contains("title: Evil"));
}

/// A guest's link that leads off the web is shown whole, as typed, so a reader sees where it would go.
#[test]
fn a_guests_link_off_the_web_is_its_text_as_typed() {
    for typed in ["[click](javascript:alert(1))", "[mir](mailto:a@example.org)", "[a](about.md)"] {
        let page = guest_cleaned(typed);
        assert_eq!(read(&page).trim(), typed, "{page}");
        assert_eq!(guest_cleaned(&page), page);
    }
}

/// The only link of a page leads from its card, and goes from the text when it says no more than its address.
#[test]
fn the_only_link_goes_from_the_text_where_it_stands_and_an_empty_one_goes_to_its_address() {
    let link = "https://example.org/x";
    for (typed, kept) in [(format!("Vorher <{link}> nachher"), "Vorher  nachher"), (format!("[]({link}) Text"), "Text"), (format!("[{link}]({link})"), "")] {
        let page = cleaned(&typed);
        assert_eq!(frontmatter_map(&page).get("external_url").and_then(Value::as_str), Some(link), "{typed}");
        assert_eq!(body(&page).trim(), kept, "{typed}");
    }
    assert_eq!(body(&cleaned(&format!("[]({link}) und [b](https://b.example)"))).trim(), format!("[https&#58;//example.org/x](<{link}>) und [b](<https://b.example>)"));
}

/// A line of dashes or equals signs under a line of text would make it a heading.
#[test]
fn a_line_of_dashes_or_equals_signs_is_dropped_and_makes_no_heading() {
    for typed in ["Titel\n---\nText", "Titel\n===\nText", "Titel\n  --  \nText", "Titel\n\n-----\n\nText"] {
        let page = cleaned(typed);
        assert!(crate::ast::pulldown(body(&page), Options::empty()).all(|e| !matches!(e, Event::Start(Tag::Heading { .. }) | Event::Rule)), "{typed}: {page}");
        assert!(body(&page).contains("Titel") && body(&page).contains("Text"), "{page}");
    }
    assert_eq!(body(&cleaned("a - b -- c")).trim(), "a - b -&#45; c");
}
