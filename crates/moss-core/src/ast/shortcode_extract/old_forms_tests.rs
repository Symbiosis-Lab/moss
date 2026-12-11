use super::*;

fn clean(name: &str, args: &str) -> Option<(String, Vec<&'static str>)> {
    cleaner(name, args).map(|(args, rows)| (args, rows.iter().map(|r| r.name).collect()))
}

const GRIDS: &[(&str, &str)] = &[
    // the block on the home page that was written with the class
    ("{.summary}", "1"),
    ("3 {.summary}", "1"),
    ("2 1:2 {.summary .picks #best}", "1 {.picks #best}"),
    ("1:2 {.picks .summary}", "1 {.picks}"),
    ("{.summary#best}", "1 {#best}"),
    ("{.summary .picks label=\"Read } next\" mid=2 scroll collage rows=equal wide per-line=3}", "1 {.picks label=\"Read } next\"}"),
    ("3 {.no-cards .summary}", "3 {.no-cards}"),
    ("3 {\n  .summary\n  .picks\n}", "1 {\n  .picks\n}"),
    // the flag that spelled the class
    ("{summary}", "1"),
    ("2 {summary .picks scroll}", "1 {.picks}"),
    ("3 {.no-cards summary}", "3 {.no-cards}"),
    ("{.summary summary}", "1"),
    ("{cols=2}", "{per-line=2}"),
    ("{.a cols = 1:2 wide}", "{.a per-line = 1:2 wide}"),
    ("{cols=2 per-line=3}", "{per-line=3}"),
    ("3 {.no-cards .summary cols=2}", "3 {.no-cards per-line=2}"),
];

#[test]
fn an_old_form_becomes_the_new_one_and_everything_else_stays() {
    for (old, new) in GRIDS {
        assert_eq!(clean("grid", old).map(|c| c.0).as_deref(), Some(*new), "{old}");
        assert_eq!(clean("grid", new), None, "a second pass finds nothing in {new}");
    }
    assert_eq!(clean("gallery", "{cols=2}").map(|c| c.0).as_deref(), Some("{per-line=2}"));
    assert_eq!(clean("grid", "{.no-cards .summary cols=2}").unwrap().1, [".summary", "cols"]);
    assert_eq!(clean("grid", "{summary}").unwrap().1, ["summary"]);
}

#[test]
fn an_opener_without_an_old_form_or_that_cannot_be_read_stays() {
    for args in ["", "2", "1 {.rows}", "{.summary-cards}", "{label=\".summary cols=2\"}", "{.summary ?}", "{.summary", "{.summary cols=}"] {
        assert_eq!(clean("grid", args), None, "{args}");
    }
    assert_eq!(clean("gallery", "{.summary}"), None);
    assert_eq!(clean("gallery", "{summary}"), None);
    assert_eq!(clean("hero", "{cols=2}"), None);
}

/// What the build reads out of a page, without where it read it.
fn read(markdown: &str) -> String {
    let mut doc = crate::ast::parser::parse(markdown);
    crate::ast::visit_urls_mut(&mut doc, |url| {
        if let crate::ast::Url::Unresolved(s) = url {
            *url = crate::ast::Url::resolved(s.clone(), crate::ast::UrlKind::Internal);
        }
    });
    crate::ast::render_document(&doc, &crate::ast::hooks::DefaultHooks::new())
}

#[test]
fn a_migrated_page_reads_as_the_old_one_did_wherever_the_block_sits() {
    for (old, new) in GRIDS {
        for around in [
            "Intro.\n\n@grid$\n[A](a/)\n+++\n[B](b/)\n:::\n\nEnd.\n",
            "::::grid 2\n@grid$\n[A](a/)\n:::\n+++\nWords.\n::::\n",
            "::::{.band}\n@grid$\n[A](a/)\n:::\n::::\n",
        ] {
            for colons in [":::", "::::"] {
                // A four-colon block is closed by four, so its neighbours take five.
                let page = if colons == ":::" { around.to_string() } else { around.replace(":::", "::::") };
                let (before, after) = (page.replace("@grid$", &format!("{colons}grid {old}")), page.replace("@grid$", &format!("{colons}grid {new}")));
                assert_eq!(clean_openers(&before).as_deref(), Some(after.as_str()), "{before}");
                assert_eq!(clean_openers(&after), None, "{after}");
                assert_eq!(read(&before), read(&after), "{before}");
            }
        }
    }
}

#[test]
fn a_count_never_touches_the_name() {
    assert_eq!(clean_openers("---\n:::grid{.summary}\n:::\n").as_deref(), Some("---\n:::grid 1\n:::\n"));
    assert_eq!(clean_openers("  :::gallery{cols=2}\r\n:::\r\n").as_deref(), Some("  :::gallery{per-line=2}\r\n:::\r\n"));
}

#[test]
fn an_opener_in_code_or_a_comment_is_text() {
    for page in ["```\n:::grid {.summary}\n:::\n```\n", "<!--\n:::grid {cols=2}\n:::\n-->\n", "   :::gridiron {.summary}\n", "Prose about {.summary}.\n"] {
        assert_eq!(clean_openers(page), None, "{page}");
    }
}
