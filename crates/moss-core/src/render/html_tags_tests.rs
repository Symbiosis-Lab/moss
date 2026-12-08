use super::*;

fn names(html: &str) -> Vec<String> {
    tags(html).map(|(_, t)| format!("{}{}", if t.closing { "/" } else { "" }, t.name)).collect()
}

#[test]
fn a_quoted_angle_bracket_stays_inside_its_attribute() {
    let html = r#"<a title="a > b" href='x>y'>t</a>"#;
    let (span, tag) = tags(html).next().unwrap();
    assert_eq!(&html[span], r#"<a title="a > b" href='x>y'>"#);
    assert_eq!(tag.attr("title"), Some("a > b"));
    assert_eq!(tag.attr("href"), Some("x>y"));
}

#[test]
fn text_comments_and_raw_text_hold_no_tags() {
    let html = r#"<p>1 < 2 and a="b"</p><!-- <b x="1"> --><script>if (a<b) "<i>"</script><style>a>b{}</style><!doctype html><em>"#;
    assert_eq!(names(html), ["p", "/p", "script", "/script", "style", "/style", "em"]);
}

#[test]
fn attributes_are_read_bare_quoted_and_unquoted() {
    let html = r#"<input disabled value=7 data-x = "y" class='c'/>"#;
    let (_, tag) = tags(html).next().unwrap();
    let attrs: Vec<(&str, &str)> = tag.attrs().map(|a| (a.name, a.value)).collect();
    assert_eq!(attrs, [("disabled", ""), ("value", "7"), ("data-x", "y"), ("class", "c")]);
    assert_eq!(tag.attr("value"), Some("7"));
}

#[test]
fn a_rewrite_keeps_every_untouched_byte() {
    let html = "<p>a</p><img  src='a.jpg'\talt=\"x\" loading=\"eager\" /><p>b</p>";
    let out = rewrite_tags(html, |tag| {
        (tag.name == "img").then(|| {
            tag.rewritten(tag.name, |a| match a.name {
                "loading" => Edit::Drop,
                "src" => Edit::Value("b.jpg".into()),
                _ => Edit::Keep,
            }, r#" decoding="async""#)
        })
    });
    assert_eq!(out, "<p>a</p><img  src='b.jpg'\talt=\"x\" decoding=\"async\"/><p>b</p>");
}

#[test]
fn nothing_to_rewrite_borrows() {
    assert!(matches!(rewrite_tags("<p>a</p>", |_| None), Cow::Borrowed(_)));
}

#[test]
fn text_in_any_script_is_read_and_rewritten_whole() {
    let html = "纽<p 法=値 title=\"约>\">é</p><!--法--><img 法 alt='纽'/><style>法{}</style><b>…</b>";
    assert_eq!(names(html), ["p", "/p", "img", "style", "/style", "b", "/b"]);
    let out = rewrite_tags(html, |t| Some(t.rewritten(t.name, |a| if a.name == "法" { Edit::Value("纽约".into()) } else { Edit::Keep }, " x")));
    assert_eq!(out, "纽<p 法=\"纽约\" title=\"约>\" x>é</p x><!--法--><img 法=\"纽约\" alt='纽' x/><style x>法{}</style x><b x>…</b x>");
}
