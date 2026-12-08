use super::*;

#[test]
fn a_tag_subject_is_the_last_compound_s_type() {
    for css in ["hr { margin: 0 }", "HR::before { content: none }", "article > hr:has(+ h2 + figure[data-width]) { color: red }",
        "@media (min-width: 40rem) { .note hr { border: 0 } }", "p, hr { margin: 0 }"] {
        assert!(styles_subject(css, "hr"), "{css}");
    }
    for css in [".hr { margin: 0 }", "hrx { margin: 0 }", "hr + p { margin: 0 }", "/* hr { } */ p { margin: 0 }", ":is(p, hr) { margin: 0 }"] {
        assert!(!styles_subject(css, "hr"), "{css}");
    }
}

#[test]
fn a_class_subject_is_a_class_of_the_last_compound() {
    for css in [".moss-card { padding: 0 }", ".moss-cards[data-layout=list] .moss-card:hover { color: red }",
        "a.moss-card[data-shape=grid]:has(.moss-card-cover) { gap: 0 }", "main > .moss-card.featured::after { content: '' }"] {
        assert!(styles_subject(css, ".moss-card"), "{css}");
    }
    for css in [".moss-card-title { color: red }", ".moss-card .moss-card-body { color: red }", ".x:has(.moss-card) { color: red }",
        ".moss-cards { gap: 0 }", "[title='.moss-card'] { color: red }"] {
        assert!(!styles_subject(css, ".moss-card"), "{css}");
    }
}

#[test]
fn a_decoration_ships_until_the_theme_styles_its_subject() {
    let takes = ThemeTakes::of(Some(".moss-card-title { color: red }\nhr { border: 0 }"));
    assert!(!takes.keeps(&DIVIDER) && takes.keeps(&CARD_DECORATION));
    let takes = ThemeTakes::of(Some(".moss-card { border: 0 }"));
    assert!(takes.keeps(&DIVIDER) && !takes.keeps(&CARD_DECORATION));
    assert!(DECORATIONS.iter().all(|d| ThemeTakes::of(None).keeps(d) && !ThemeTakes::ALL.keeps(d)));
}

#[test]
fn the_preview_stylesheet_carries_what_the_theme_left_to_moss() {
    let card = DECORATIONS.iter().find(|d| d.name == "card-decoration").unwrap().source;
    let divider = DECORATIONS.iter().find(|d| d.name == "divider").unwrap().source;
    let css = page_css("CORE", ".moss-card { border: 0 }");
    assert!(css.starts_with("CORE") && css.contains(divider) && !css.contains(card) && css.ends_with(".moss-card { border: 0 }"));
}
