use super::*;

fn footer_of(html: &str, primary_nav: &[&str]) -> Option<String> {
    let doc = Html::parse_document(html);
    let base = Url::parse("https://studio.example/").unwrap();
    let nav: HashSet<String> = primary_nav.iter().map(|s| s.to_string()).collect();
    read(&doc, &base, &nav, false)
}

#[test]
fn a_div_classed_footer_is_the_footer_when_the_page_has_no_footer_element() {
    let md = footer_of(
        r#"<body><main><article><div class="footer"><p>Article footnote</p></div></article></main>
        <div class="footer"><div class="footer__text">A network of builders.</div>
            <div class="footer__copyright">© Studio</div></div></body>"#,
        &[],
    )
    .unwrap();
    assert!(md.contains("A network of builders."), "{md}");
    assert!(md.contains("© Studio"), "{md}");
    assert!(!md.contains("Article footnote"), "{md}");

    let near_misses = r#"<body><div class="site-footer"><p>Theirs</p></div>
        <div class="footer__text"><p>Part</p></div>
        <article><div id="footer"><p>Inside</p></div></article></body>"#;
    assert_eq!(footer_of(near_misses, &[]), None);
}

#[test]
fn nested_classed_footers_give_the_outer_one() {
    let md = footer_of(
        r#"<body><div class="footer"><p>Outer note</p><div class="footer"><p>Inner</p></div></div></body>"#,
        &[],
    )
    .unwrap();
    assert!(md.contains("Outer note") && md.contains("Inner"), "{md}");
}

#[test]
fn an_svg_icon_link_is_labelled_by_its_title_or_host_never_its_styles() {
    let md = footer_of(
        r#"<footer><p>Join us</p>
        <a href="https://discord.com/invite/x"><svg><defs><style>.cls-1{fill:#fff;}</style></defs><path class="cls-1"/></svg></a>
        <a href="https://matrix.to/#/#room:example.org"><svg><title>matrix</title><path/></svg></a>
        <a href="https://discord.com/invite/x"><svg><style>.cls-1{fill:white;}</style></svg></a></footer>"#,
        &[],
    )
    .unwrap();
    assert!(!md.contains("cls-1"), "{md}");
    assert!(md.contains("[discord.com](https://discord.com/invite/x) · [matrix](https://matrix.to/#/#room:example.org)"), "{md}");
    assert_eq!(md.matches("discord.com/invite/x").count(), 1, "{md}");
}

#[test]
fn text_links_and_a_line_of_social_links_labelled_by_text_or_host() {
    let md = footer_of(
        r#"<body><footer>
            <p>12 Example Street,<br>Testville</p>
            <p>Questions? <a href="/contact">Write to us</a></p>
            <a href="https://instagram.com/studio" aria-label="Instagram"><svg></svg></a>
            <a href="https://www.facebook.com/studio"><i class="fa"></i></a>
            <a href="https://github.com/studio">Our code</a>
            <a href="https://instagram.com/studio" aria-label="Instagram again"></a>
        </footer></body>"#,
        &[],
    )
    .unwrap();
    assert!(md.contains("12 Example Street,"), "{md}");
    assert!(md.contains("[Write to us](https://studio.example/contact)"), "{md}");
    let line = "[Instagram](https://instagram.com/studio) · [facebook.com](https://www.facebook.com/studio) · [Our code](https://github.com/studio)";
    assert!(md.contains(line), "{md}");
    assert_eq!(md.matches("instagram.com").count(), 1, "one entry per URL: {md}");
}

#[test]
fn forms_scripts_and_a_nested_nav_that_repeats_the_primary_nav_are_dropped() {
    let md = footer_of(
        r#"<body><footer>
            <form><label>Email</label><input name="e"><button>Join</button></form>
            <script>track()</script><style>.x{}</style>
            <nav><a href="/about">About</a> <a href="/press">Press kit</a></nav>
            <p>(c) Studio Example</p>
        </footer></body>"#,
        &["https://studio.example/about"],
    )
    .unwrap();
    assert!(!md.contains("Email") && !md.contains("Join") && !md.contains("track"), "{md}");
    assert!(!md.contains("About"), "a primary nav link is not repeated: {md}");
    assert!(md.contains("[Press kit](https://studio.example/press)"), "{md}");
    assert!(md.contains("(c) Studio Example"), "{md}");
}

#[test]
fn the_last_footer_wins_and_an_empty_one_is_no_footer() {
    let md = footer_of(
        r#"<body><footer><p>First</p></footer><div role="contentinfo"><p>Last</p></div></body>"#,
        &[],
    )
    .unwrap();
    assert!(md.contains("Last") && !md.contains("First"), "{md}");

    assert_eq!(
        footer_of(r##"<body><footer><form><input></form><a href="#top"></a></footer></body>"##, &[]),
        None
    );
    assert_eq!(footer_of("<body><p>No footer</p></body>", &[]), None);
}

#[test]
fn lines_with_only_whitespace_or_zero_width_characters_are_dropped() {
    let md = footer_of(
        "<body><footer><p>First</p><p>\u{200B}</p><p>\u{FEFF} </p><p>Second</p></footer></body>",
        &[],
    )
    .unwrap();
    assert_eq!(md, "First\n\nSecond\n");
}

#[test]
fn the_old_platforms_credit_is_dropped_and_the_owners_line_kept() {
    let md = footer_of(
        r#"<body><footer><div>Studio Example © 2026. <span>Published with <a href="https://builder.example/">Builder</a> &amp; <a href="https://themes.example/plain/">Plain</a></span></div>
            <p>Made with care in Testville by <a href="/team">our team</a></p></footer></body>"#,
        &[],
    )
    .unwrap();
    assert!(md.contains("Studio Example © 2026."), "{md}");
    assert!(!md.contains("Published with") && !md.contains("builder.example"), "{md}");
    assert!(md.contains("[our team](https://studio.example/team)"), "a credit to the site's own page stays: {md}");
}

#[test]
fn a_line_with_words_besides_the_links_is_a_persons_and_stays() {
    let md = footer_of(
        r#"<body><footer><p>Made with support from <a href="https://council.example/">the Arts Council</a></p>
            <p>Made with ♥ by <a href="https://jane.example/">Jane</a></p>
            <p>Powered by <a href="https://builder.example/">Builder</a>, <a href="https://host.example/">Host</a> and <a href="https://themes.example/">Plain</a></p></footer></body>"#,
        &[],
    )
    .unwrap();
    assert!(md.contains("[the Arts Council](https://council.example/)"), "{md}");
    assert!(md.contains("[Jane](https://jane.example/)"), "{md}");
    assert!(!md.contains("Powered by"), "joiners alone keep it a credit: {md}");
}

const GHOST_FOOTER: &str = r##"<body><footer><div>
  <section><h2>Studio Journal</h2><p>Small notes.</p>
    <form data-members-form><input type="email" data-members-email><button>Subscribe</button></form></section>
  <div><a href="https://x.com/studio" aria-label="X"><svg></svg></a>
    <a href="https://facebook.com/studio" aria-label="Facebook"><svg></svg></a></div>
  <div><nav><ul><li><a href="/guide/">Guide</a></li><li><a href="#/portal/signup">Subscribe</a></li></ul></nav>
    <div>Powered by <a href="https://ghost.org/">Ghost</a></div></div>
</div></footer></body>"##;

const LINKS_LINE: &str = "[Guide](https://studio.example/guide/) · [X](https://x.com/studio) · [Facebook](https://facebook.com/studio)";

#[test]
fn a_taken_over_newsletter_keeps_its_sign_up_centred_above_a_line_of_links() {
    let doc = Html::parse_document(GHOST_FOOTER);
    let base = Url::parse("https://studio.example/").unwrap();
    let md = read(&doc, &base, &HashSet::new(), true).unwrap();
    assert_eq!(
        md,
        format!("::: {{center}}\n## Studio Journal\n\nSmall notes.\n\n:::subscribe\n:::\n:::\n\n---\n\n{LINKS_LINE}\n")
    );
}

#[test]
fn a_menu_and_social_links_are_one_line_and_a_sign_up_left_behind_adds_no_form() {
    let md = footer_of(GHOST_FOOTER, &[]).unwrap();
    assert_eq!(md, format!("## Studio Journal\n\nSmall notes.\n\n{LINKS_LINE}\n"));
}

#[test]
fn a_persons_line_that_opens_with_a_link_is_not_a_line_of_links() {
    const LINE: &str = "[Jane](https://jane.example/) runs the shop (since 2020)";
    let footer = r#"<footer><p><a href="https://jane.example/">Jane</a> runs the shop (since 2020)</p>"#;
    let social = r#"<a href="https://x.com/studio" aria-label="X"></a></footer>"#;
    let md = footer_of(&format!("{footer}{social}"), &[]).unwrap();
    assert_eq!(md, format!("{LINE}\n\n[X](https://x.com/studio)\n"));

    let form = r#"<form data-members-form></form></footer>"#;
    let doc = Html::parse_document(&format!("{footer}{form}"));
    let base = Url::parse("https://studio.example/").unwrap();
    let md = read(&doc, &base, &HashSet::new(), true).unwrap();
    assert!(!md.contains("---"), "{md}");
}

#[test]
fn a_members_sign_in_form_is_not_a_sign_up() {
    let doc = Html::parse_document(r#"<footer><p>Members</p><form data-members-form="signin"></form></footer>"#);
    let base = Url::parse("https://studio.example/").unwrap();
    assert_eq!(read(&doc, &base, &HashSet::new(), true).unwrap(), "Members\n");
}
