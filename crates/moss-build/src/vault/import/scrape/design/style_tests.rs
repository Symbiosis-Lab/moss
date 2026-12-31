//! The reader against Ghost's Casper and Source stylesheets, unmodified, on
//! home pages written from each theme's own templates. Every expected value
//! here is what Chromium computes for the same page.

use super::*;

const CASPER_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design-import/casper/screen.css"));
const CASPER_HOME: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design-import/casper/home.html"));
const CASPER_POST: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design-import/casper/post.html"));
const SOURCE_POST: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design-import/source/post.html"));
const SOURCE_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design-import/source/screen.css"));
const SOURCE_HOME: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/design-import/source/home.html"));

const SITE: &str = "https://notes.example/";

/// The page's `<style>` elements and its one stylesheet link, in document
/// order, as the import fetches them.
fn sheets(home: &str, linked: &str) -> Vec<Sheet> {
    let doc = Html::parse_document(home);
    let base = Url::parse(SITE).unwrap();
    doc.select(&sel("style, link[rel=stylesheet]"))
        .map(|e| match e.value().name() {
            "style" => Sheet { css: e.text().collect(), base: base.clone() },
            _ => Sheet { css: linked.to_string(), base: base.join("/assets/built/screen.css").unwrap() },
        })
        .collect()
}

fn fill(page: &str, values: &[(&str, &str)]) -> String {
    let filled = [("title", "First light on the ridge"), ("date", "2026-11-02"), ("text", "The path climbs through birch."), ("lang", "en")];
    values.iter().chain(&filled).fold(page.to_string(), |p, (k, v)| p.replace(&format!("{{{{{k}}}}}"), v))
}

/// `html_attr` is spliced into `<html>` (` class="auto-color"`); `body_class`
/// is appended to `<body>`'s classes, where Casper writes its font settings.
fn casper_with(html_attr: &str, body_class: &str, post: bool) -> StyleFacts {
    let values = [("html_class", html_attr), ("body_class", body_class)];
    let home = fill(CASPER_HOME, &values);
    let post = post.then(|| fill(CASPER_POST, &values));
    read(&home, post.as_deref(), &sheets(&home, CASPER_CSS), None)
}

fn casper(html_attr: &str) -> StyleFacts {
    casper_with(html_attr, "", false)
}

fn source(title_font: &str) -> StyleFacts {
    let home = fill(SOURCE_HOME, &[("title_font", title_font), ("serif_fonts", "")]);
    read(&home, None, &sheets(&home, SOURCE_CSS), None)
}

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

fn c(s: &str) -> Option<crate::build::components::color_extract::Rgba> {
    crate::build::components::color_extract::colour(s)
}

fn name(f: &Option<Family>) -> Option<String> {
    f.as_ref().map(|f| f.name.clone())
}

#[test]
fn casper_reads_as_chromium_renders_it() {
    let facts = casper("");
    assert_eq!(name(&facts.body_family), some("-apple-system"));
    assert_eq!(facts.heading_family, Some(Family { name: "-apple-system".to_string(), generic: some("sans-serif") }));
    assert_eq!(facts.mono_family, None, "no code on either page: nothing to read, not the browser's monospace");
    assert_eq!(facts.base_size_px, Some(16.0), "1.6rem against html's 62.5%");
    assert_eq!(facts.line_height, Some(1.6), "1.6em on the body");
    assert_eq!(facts.heading_weight, Some(800), "the site title's own weight");
    assert_eq!(facts.content_width_px, Some(1200.0));
    let light = Colours { text: c("#15171a"), background: c("#ffffff"), link: c("#15171a"), accent: c("#ff1a75"), muted: c("#979797") };
    assert_eq!(facts.light, light);
    assert_eq!(facts.dark, None, "the dark rules need html.auto-color or html.dark-mode");
}

#[test]
fn casper_set_to_follow_the_system_has_a_dark_scheme() {
    let dark = casper(" class=\"auto-color\"").dark.expect("auto-color reads prefers-color-scheme");
    assert_eq!(dark.text, c("rgba(255, 255, 255, 0.75)"));
    assert_eq!(dark.background, c("#151719"));
    assert_eq!(dark.muted, c("#979797"));
}

#[test]
fn source_reads_inter_and_its_self_served_face() {
    let facts = source("sans");
    assert_eq!(facts.body_family, Some(Family { name: "Inter".to_string(), generic: some("sans-serif") }));
    assert_eq!(name(&facts.heading_family), some("Inter"));
    assert_eq!(facts.heading_weight, Some(725), "an entry title, the page having no h1");
    assert_eq!(facts.light.muted, c("rgba(0, 0, 0, 0.55)"));
    assert_eq!(facts.light.background, c("#ffffff"), "--background-color from the inline style after the stylesheet");
    let face = &facts.font_faces[0];
    assert_eq!((face.family.as_str(), face.source.as_str(), face.format.as_deref()), ("Inter", "https://notes.example/assets/fonts/inter-roman-latin.woff2", Some("woff2")));
}

#[test]
fn source_s_serif_title_setting_reaches_the_entry_titles() {
    let serif = source("serif");
    assert_eq!(serif.heading_family, Some(Family { name: "EB Garamond".to_string(), generic: some("serif") }));
    assert_eq!(serif.heading_weight, Some(550));
    assert_eq!(name(&source("serif").body_family), some("Inter"));
}

fn one(html_body: &str, css: &str) -> StyleFacts {
    let html = format!("<html><head></head><body>{html_body}</body></html>");
    read(&html, None, &[Sheet { css: css.to_string(), base: Url::parse(SITE).unwrap() }], None)
}

#[test]
fn the_reading_face_is_read_only_when_it_is_not_the_body_s() {
    let text = r#"<p>Read <a href="/principles">the principles</a> first.</p>"#;
    let mono = one(text, "body { font-family: Poppins, sans-serif } p { font-family: 'Lab Mono', monospace }");
    assert_eq!(mono.reading_family, Some(Family { name: "Lab Mono".to_string(), generic: some("monospace") }));
    assert_eq!(one(text, "body { font-family: Poppins, sans-serif } p { font-family: poppins, serif }").reading_family, None);
    assert_eq!(one("<p>No link here.</p>", "p { font-family: 'Lab Mono' }").reading_family, None, "no reading paragraph");
    assert_eq!(name(&casper_with("", "", true).reading_family), some("Georgia"), "Casper's post text is its serif");
    assert_eq!(casper_with("", " has-sans-body", true).reading_family, None, "Casper's sans-body setting");
}

#[test]
fn document_order_decides_and_other_conditions_are_skipped() {
    let css = "body.x { color: #111111 } body { color: #222222 }\n\
               @media (min-width: 40em) { body { color: #333333 } }\n\
               @media (scripting: none) { body { color: #444444 } }";
    assert_eq!(one("", css).light.text, c("#222222"), "the later rule wins over the more specific one");
}

#[test]
fn the_accent_is_the_accent_property_the_rules_use_most() {
    let css = ":root { --accent-bg: #eeeeee; --site-accent: #b0302a } a { color: var(--site-accent) } .button { background: var(--site-accent) }";
    assert_eq!(one("", css).light.accent, c("#b0302a"), "not the alphabetically first one");
}

#[test]
fn a_size_the_reader_cannot_resolve_is_no_fact() {
    let css = "body { font-size: clamp(1rem, 2vw, 1.25rem); line-height: 1.5em } main { max-width: 40em }";
    let facts = one("<main><h2><a href=\"/x\">Entry</a></h2></main>", css);
    assert_eq!((facts.base_size_px, facts.line_height, facts.content_width_px), (None, None, None), "not the browser's 16px, and nothing relative to it");
    let written = super::super::mapping::map(&facts, &moss_core::contract::tokens::load_tokens().unwrap()).light;
    assert!(!written.iter().any(|(t, _)| ["--moss-reading-size-base", "--moss-read-leading", "--moss-content-width"].contains(&t.as_str())), "{written:?}");
}

#[test]
fn var_fallbacks_shorthands_and_relative_sizes_resolve() {
    let css = ":root { --ink: #101010 } html { font-size: 50% }\n\
               body { font: 600 2rem/1.5 'Field Sans', serif; color: var(--missing, var(--ink)); background: #fafafa }\n\
               main { font-size: 150%; max-width: 40em } main h2 { line-height: 2em }";
    let facts = one("<main><h2><a href=\"/x\">Entry</a></h2></main>", css);
    assert_eq!(name(&facts.body_family), some("Field Sans"));
    assert_eq!(facts.base_size_px, Some(16.0));
    assert_eq!(facts.line_height, Some(1.5));
    assert_eq!(facts.heading_weight, Some(700), "the browser's bold for a heading the sheet leaves alone");
    assert_eq!(facts.light.text, c("#101010"));
    assert_eq!(facts.light.background, c("#fafafa"));
    assert_eq!(facts.content_width_px, Some(960.0), "40em of main's 24px");
}

#[test]
fn the_reading_track_and_the_titles_two_sizes_reach_the_theme() {
    let css = "main { display:grid; --gap:20px; --measure:41rem; max-width:1200px;
        grid-template-columns:[edge] var(--gap) [text-start] min(100%,var(--measure)) [text-end] 1fr }
        main > p { grid-column:text } h1 {font-size: 3rem} @media (max-width:600px) {h1 {font-size: 2rem}}";
    let post = r#"<main><h1>Wind</h1><p><a href="/sky">Sky</a></p></main>"#;
    let read_post = |css: &str| read("<body></body>", Some(post), &[Sheet {css: css.into(), base: Url::parse(SITE).unwrap()}], None);
    let mapped = |facts| super::super::mapping::map(&facts, &moss_core::contract::tokens::load_tokens().unwrap());
    let facts = read_post(css);
    assert_eq!(facts.content_width_px, Some(656.0));
    let written = mapped(facts).css();
    assert!(written.contains("--moss-title-size: 3rem;") && written.contains("@media (max-width: 48rem)") && written.contains("--moss-title-size: 2rem;"), "{written}");
    let missed = read_post(&css.replace("grid-column:text", "grid-column:other"));
    assert_eq!(missed.content_width_px, None);
    assert!(mapped(missed).residuals.iter().any(|line| line.contains("grid track")));
}

#[test]
fn a_post_gives_the_reading_styles_the_home_page_lacks() {
    let facts = casper_with("", "", true);
    assert_eq!(facts.light.link, c("#ff1a75"), "Casper draws links in a post's text in the accent");
    assert_eq!((facts.base_size_px, facts.line_height), (Some(20.0), Some(1.6)), "a post paragraph's size, not the body's 16px");
    assert_eq!(facts.light.muted, c("#979797"), "the post's date");
    assert_eq!(facts.content_width_px, Some(720.0));
    assert_eq!(facts.title.map(|t| t.size), [Some(32.0), Some(52.0)]);
    assert_eq!(name(&facts.body_family), some("-apple-system"), "the body is still the home page's");
    let home = Html::parse_document(&fill(SOURCE_HOME, &[("title_font", "serif"), ("serif_fonts", "")]));
    let post = fill(SOURCE_POST, &[("title_font", "serif"), ("serif_fonts", "")]);
    let facts = read(&home.html(), Some(&post), &sheets(&home.html(), SOURCE_CSS), None);
    assert_eq!((name(&facts.heading_family), facts.heading_weight), (some("EB Garamond"), Some(550)));
    assert_eq!(facts.light.link, c("#ff1a75"));
    assert_eq!((facts.base_size_px, facts.line_height), (Some(17.0), Some(1.6)));
}

#[test]
fn one_track_keeps_its_containers_measure() {
    let post = "<article><p>Reading <a href='/go'>here</a>.</p></article>";
    for tracks in ["1fr", "minmax(0, 1fr)", "repeat(1, 1fr)"] {
        let css = format!("article {{display:grid;max-width:700px;grid-template-columns:{tracks}}}");
        let facts = read("<body></body>", Some(post), &[Sheet { css, base: Url::parse(SITE).unwrap() }], None);
        assert_eq!(facts.content_width_px, Some(700.0), "{tracks}");
        assert!(!facts.unknown_track);
    }
}

#[test]
fn a_large_opening_card_does_not_hide_the_grid_below_it() {
    let home = fill(CASPER_HOME, &[("html_class", ""), ("body_class", "")]);
    let links = HashSet::from([format!("{SITE}first-light/"), format!("{SITE}river-count/")]);
    let grid = |html: &str| read(html, None, &sheets(html, CASPER_CSS), Some((SITE, &links))).grid_feed;
    assert!(grid(&home));
    assert!(grid(&home.replace("post dynamic", "post")));
    assert!(!grid(&home.replace("post dynamic", "post post-card-large")));
}

#[test]
fn post_title_typesetting_follows_the_heading_at_each_width() {
    let post = "<article><h1>Two lines of wind</h1></article>";
    let css = "article {text-align:center} h1 {font-size:50px; letter-spacing:-1px; line-height:55px}
        @media (max-width:600px) { h1 {text-align:left; font-size:30px; letter-spacing:0em; line-height:1.25} }";
    let sheets = [Sheet { css: css.into(), base: Url::parse(SITE).unwrap() }];
    let written = |facts: StyleFacts| {
        super::super::mapping::map(&facts, &moss_core::contract::tokens::load_tokens().unwrap()).css()
    };
    let css = written(read("", Some(post), &sheets, None));
    let (wide, phone) = css.split_once("@media").unwrap();
    for (rules, settings) in [
        (wide, ["letter-spacing: -0.02em", "line-height: 1.1", "text-align: center"]),
        (phone, ["letter-spacing: 0em", "line-height: 1.25", "text-align: left"]),
    ] {
        assert!(rules.contains(".moss-article-title {") && settings.iter().all(|s| rules.contains(s)), "{css}");
    }
    let home = read(post, None, &sheets, None);
    assert!(!written(home).contains(".moss-article-title {"));
    let casper = written(casper_with("", "", true));
    assert!(casper.contains("line-height: 1.05;") && casper.contains("letter-spacing: -0.015em;"), "{casper}");
}

#[test]
fn a_reading_sample_without_a_title_keeps_the_home_heading_face() {
    let home = r#"<main><smp-section data-layout="fluid"><smp-content>
        <h1 data-font-size-xl="5rem" data-font-size-xs="3rem">Design practice</h1>
        </smp-content></smp-section></main>"#;
    let css = "main h1 {font-family: Display, sans-serif; font-weight:400} article h1 {font-family: Story, serif; font-weight:600}";
    let sheets = [Sheet { css: css.into(), base: Url::parse(SITE).unwrap() }];
    for (title, face, weight) in [("", "Display", 400), ("<h1>Post</h1>", "Story", 600)] {
        let post = format!("<article>{title}<p>One <a href='/link'>link</a></p></article>");
        let facts = read(home, Some(&post), &sheets, None);
        assert_eq!(name(&facts.heading_family), some(face));
        assert_eq!(facts.heading_weight, Some(weight));
        if title.is_empty() { assert_eq!(facts.title, [Title::default(); 2]); }
    }
}

#[test]
fn the_first_legacy_font_does_not_hide_a_web_font() {
    for (options, expected) in [
        ("url(display.woff) format('woff'), url(display.ttf) format('truetype')", "display.woff"),
        ("url(display.woff?v=2), url(display.woff2?v=3)", "display.woff2?v=3"),
        ("url(display.woff?v=2)", "display.woff?v=2"),
        ("url(face) format('opentype')", "face"),
    ] {
        let css = format!("body {{font-family: Display}} @font-face {{font-family: Display; src:url(old.eot); src:url(old.eot?#iefix) format('embedded-opentype'), {options}}}");
        assert_eq!(one("", &css).font_faces[0].source, format!("{SITE}{expected}"));
    }
}

#[test]
fn the_title_multiplier_applies_after_the_viewport_size_is_clamped() {
    let css = "html {font-size:62.5%} h1 {--factor:1.25; font-size:calc(clamp(3.2rem,1.59vw + 2.56rem,4.6rem) * var(--factor,1))}";
    let sheets = [Sheet { css: css.into(), base: Url::parse(SITE).unwrap() }];
    let facts = read("", Some("<article><h1>Long title</h1></article>"), &sheets, None);
    assert_eq!(facts.title.map(|t| t.size.map(|px| (px * 100.0).round() as i32)), [Some(4000), Some(5744)]);
    assert_eq!(fluid_size("calc(clamp(4rem,2.86vw + 2.63rem,7.2rem))", Some(10.0), 2000.0), Some(72.0));
    assert_eq!(fluid_size("calc(clamp(4rem,2vw + 1em,7rem) * 2)", Some(10.0), 390.0), None);
    assert_eq!(fluid_size("calc(clamp(4rem,2vw + 1rem,7rem) * 2px)", Some(10.0), 390.0), None);
}

#[test]
fn important_phone_sizes_survive_later_defaults_but_yield_to_important_inline_styles() {
    let css = "@media(max-width:767px){:root{--size:32px !important}}
        :root {--size:48px} h1 {font-size:var(--size) !important; text-align:left !important}
        h1 {font-size:60px; text-align:center !important}";
    let sheets = [Sheet { css: css.into(), base: Url::parse(SITE).unwrap() }];
    let post = |style| read("", Some(&format!("<h1 style='{style}'>An article</h1>")), &sheets, None);
    let facts = post("font-size:24px");
    assert_eq!(facts.title.map(|t| t.size), [Some(32.0), Some(48.0)]);
    assert_eq!(facts.title[0].align, Some("center"));
    assert_eq!(post("font-size:24px !important").title[0].size, Some(24.0));
}

#[test]
fn only_groups_alone_in_the_cells_of_a_grid_are_beside_each_other() {
    let topic = |name: &str| format!(r#"<div class="topic"><h2>{name}</h2><article class="post"><h3><a href="/{name}/">{name}</a></h3></article></div>"#);
    let topics = ["tin", "brass", "lead"].map(topic).concat();
    let grid = ".row { display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)) }";
    for (css, cells, expected) in [
        (grid.to_string(), topics.clone(), Some((3, 3))),
        (grid.replace("repeat(auto-fit, minmax(280px, 1fr))", "1fr 1fr"), topics.clone(), Some((3, 2))),
        (grid.replace("repeat(auto-fit, minmax(280px, 1fr))", "1fr"), topics.clone(), None),
        (format!("{grid} .topic {{ grid-column: 1 }}"), topics.clone(), None),
        (".row { display: flex }".into(), topics.clone(), None),
        (format!("@media (max-width: 600px) {{ {grid} }}"), topics.clone(), None),
        (grid.to_string(), format!("{topics}<p>Something else.</p>"), None),
    ] {
        let sheet = Sheet { css: css.clone(), base: Url::parse("https://example.org/").unwrap() };
        let rows = group_rows(&format!(r#"<main><div class="row">{cells}</div></main>"#), "https://example.org/", &[sheet]);
        assert_eq!(rows.first().map(|row| (row.groups.len(), row.columns)), expected, "{css}");
        assert!(rows.len() < 2, "{css}");
    }
}
