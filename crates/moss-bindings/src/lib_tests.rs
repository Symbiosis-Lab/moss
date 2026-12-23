use super::*;
use moss_core::schema::ContentSchema;
use moss_core::validation::Severity;
use serde_json::{json, Value};

fn site() -> Site {
    Site::from_json(r#"{"files":["a.md","notes/b.md"],"lang":"en"}"#).unwrap()
}

fn json_value(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn composes_optional_site_and_plugin_fields_once() {
    let mut site = Site::from_json(&json!({
        "files": [], "lang": "en",
        "declared_name_lists": ["performers"],
        "plugins": [
            {"name": "z-last", "fields": {"custom_flag": {"type": "string"}}},
            {"name": "example", "fields": {"custom_flag": {"type": "boolean"}}}
        ],
        "listing_styles": ["board"]
    }).to_string()).unwrap();
    let text = "---\ntitle: Example\nperformers: Example\ncustom_flag: true\nchildren_style: board\n---\nBody";
    assert_eq!(json_value(&site.check("a.md", text)), json!([]));
    assert_eq!(json_value(&site.schema_json())["frontmatter"]["fields"]["custom_flag"]["source"], "example");
    site.set_notes("{}").unwrap();
    assert_eq!(json_value(&site.check("a.md", text)), json!([]));
    let invalid = json_value(&site.check("a.md", "---\ntitle: Example\ncustom_flag: [bad]\n---"));
    assert_eq!(invalid[0]["severity"], 1);
    assert_eq!(invalid[0]["path"], "custom_flag");
}

#[test]
fn explicit_schema_takes_precedence_over_composition() {
    let site = Site::from_json(&json!({
        "files": [], "lang": "en",
        "schema": {
            "generator": "example", "version": "1",
            "frontmatter": {"fields": {"custom_flag": {"type": "boolean"}}}
        },
        "plugins": [{"name": "example", "fields": {"custom_flag": {"type": "string"}}}]
    }).to_string()).unwrap();
    assert_eq!(json_value(&site.check("a.md", "---\ncustom_flag: true\n---")), json!([]));
    let schema: ContentSchema = serde_json::from_str(&site.schema_json()).unwrap();
    assert_eq!(schema.generator, "example");
    assert!(!schema.frontmatter.fields.contains_key("title"));
}

#[test]
fn omitted_schema_uses_builtins() {
    assert_eq!(json_value(&site().check("a.md", "---\ntitle: Example\n---\nBody")), json!([]));
    let schema: ContentSchema = serde_json::from_str(&builtin_schema_json()).unwrap();
    assert!(schema.frontmatter.fields.contains_key("title"));
}

#[test]
fn a_note_without_frontmatter_is_not_told_its_title_is_missing() {
    assert_eq!(json_value(&site().check("2026-11-17.md", "First line of a plain note.\n")), json!([]));
}

#[test]
fn check_preserves_whole_file_lines_and_editor_shape() {
    let result = json_value(&site().check("a.md", "---\ntitle: Example\ndraft: [bad]\n---\n\n[[missing]]\n\n:::grid 2\nLeft\n---\nRight\n:::"));
    let items = result.as_array().unwrap();
    for (severity, line) in [(1, 3), (2, 6), (4, 10)] {
        assert!(items.iter().any(|d| d["severity"] == severity && d["line"] == line), "{result}");
    }
    let error = items.iter().find(|d| d["severity"] == 1).unwrap();
    assert_eq!(error["path"], "draft");
    assert!(error["message"].is_string());
    assert!(error["column"].is_null());
    assert_eq!(error.as_object().unwrap().len(), 5);
}

#[test]
fn all_severities_are_lsp_numbers_including_info() {
    let items = diagnostics([Severity::Error, Severity::Warning, Severity::Info, Severity::Hint]
        .into_iter().map(|severity| Diagnostic {
            severity, message: "example".into(), path: None, line: None, column: None,
        }).collect());
    let value = serde_json::to_value(items).unwrap();
    assert_eq!(value.as_array().unwrap().iter().map(|d| d["severity"].clone()).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
}

#[test]
fn preview_wraps_page_text_title_language_and_base_and_the_site_carries_the_stylesheet() {
    let themed = Site::from_json(r#"{"files":["a.md"],"lang":"en","theme_css":"body { color: red; }"}"#).unwrap();
    let result = json_value(&themed.preview("a.md", "---\ntitle: Example\n---\nVisible **words**", "https://example.com/site/"));
    let html = result["html"].as_str().unwrap();
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<html lang=\"en\">"));
    assert!(html.contains("<base href=\"https://example.com/site/\">"));
    assert!(!html.contains("<style") && !html.contains("@layer"), "the stylesheet is the site's, not each preview's");
    // moss's own stylesheet first, the site's theme after it so the theme wins.
    let css = themed.stylesheet();
    let (page, theme) = css.split_at(css.find("body { color: red; }").unwrap());
    assert!(page.contains(".moss-article-title"));
    assert_eq!(theme, "body { color: red; }");
    assert!(html.contains("Visible <strong>words</strong>"));
    assert!(html.ends_with("</html>"));
    assert_eq!(result["title"], "Example");
    // The engine's revision for these bytes, so a host can order local and engine renders.
    assert_eq!(result["revision"], moss_core::page::content_hash("---\ntitle: Example\n---\nVisible **words**".as_bytes()));
    assert_eq!(result["revision"].as_str().unwrap().len(), 64);
    assert_eq!(result["diagnostics"], json!([]));
    let warned = json_value(&site().preview("a.md", ":::unknown\nWords\n:::", "/"));
    assert!(warned["diagnostics"].as_array().unwrap().iter().any(|d| d["severity"] == 2));
}

#[test]
fn discovered_notes_render_after_atomic_replacement() {
    let mut site = site();
    let text = "![[notes/b]]";
    assert_eq!(json_value(&site.embedded_notes("a.md", text)), json!(["notes/b.md"]));
    site.set_notes(r#"{"notes/b.md":"Embedded **words**"}"#).unwrap();
    let preview = || json_value(&site.preview("a.md", text, "/"))["html"].as_str().unwrap().to_owned();
    assert!(preview().contains("Embedded <strong>words</strong>"));
    assert!(site.set_notes(r#"{"notes/b.md":42}"#).is_err());
    assert!(site.preview("a.md", text, "/").contains("Embedded"));
    site.set_notes("{}").unwrap();
    assert!(!site.preview("a.md", text, "/").contains("Embedded"));
}

#[test]
fn initial_notes_are_available_to_preview() {
    let site = Site::from_json(r#"{"files":["b.md"],"lang":"en","notes":{"b.md":"Initial note"}}"#).unwrap();
    assert!(site.preview("a.md", "![[b]]", "/").contains("Initial note"));
}

#[test]
fn malformed_json_and_wrong_types_are_errors_without_panics() {
    for text in ["", "{", "null", "[]", "{}", r#"{"files":42,"lang":"en"}"#, r#"{"files":[],"lang":"en","schema":{}}"#, r#"{"files":[],"lang":"en","plugins":[{"name":"x","fields":{"x":{"type":"wrong"}}}]}"#] {
        assert!(Site::from_json(text).is_err(), "{text}");
    }
    let mut site = site();
    for text in ["", "{", "null", "[]", r#"{"b.md":false}"#] {
        assert!(site.set_notes(text).is_err(), "{text}");
    }
}

#[test]
fn field_spans_cross_the_json_boundary_as_byte_offsets() {
    let text = "title: café\nnav\n---\nBody";
    assert_eq!(json_value(&field_spans(text)), json!([
        {"key": "title", "line": 1, "from": 0, "to": 5},
        {"key": "nav", "line": 2, "from": 13, "to": 16}
    ]));
}

#[test]
fn sources_json_round_trip_into_a_site() {
    let result = crate::site_bundle(r#"{
        "files":["post.md","index.md"],
        "texts":{"index.md":"---\nlang: fr\n---\nHome"},
        "config_toml":"[terms.people]\nfields = ['editor']",
        "plugins":[{"folder":"untrusted","manifest_json":"{}","entry_present":false,
            "admission":{"status":"refused","sentence":"host refused"}}],
        "future_field":true
    }"#).unwrap();
    let result: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(result["bundle"]["lang"], "fr");
    assert_eq!(result["bundle"]["declared_name_lists"], serde_json::json!(["author", "tags", "editor"]));
    assert!(result["warnings"][0].as_str().unwrap().contains("host refused"));
    let site = crate::Site::from_json(&result["bundle"].to_string()).unwrap();
    assert!(site.preview("post.md", "# Article", "").contains("lang=\\\"fr\\\""));
    assert_eq!(crate::home_file(r#"["post.md","index.md"]"#).unwrap(), r#""index.md""#);
    assert_eq!(crate::home_file("[]").unwrap(), "null");
    assert!(crate::site_bundle("{").is_err());
    assert!(crate::home_file("{}").is_err());
    assert_eq!(crate::site_text_paths(r#"["z.MD","child/index.md","index.md","photo.jpg"]"#).unwrap(), r#"["index.md","z.MD"]"#);
    assert!(crate::site_text_paths("{}").is_err());
}

#[test]
fn preview_draws_the_series_navigation_at_the_folder_s_own_address() {
    let texts = json!({
        "guide/index.md": "---\ntitle: Guide\nurl: handbook\nsort: order\nseries: true\n---\n",
        "guide/one.md": "---\nweight: 1\n---\n# One\n",
        "guide/two.md": "---\nweight: 2\n---\n# Two\n",
    });
    let files = json!(["guide/index.md", "guide/one.md", "guide/two.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    let html = |site: &Site| json_value(&site.preview("guide/two.md", texts["guide/two.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    assert!(!html(&site).contains(r#"rel="prev""#), "no pages known yet");

    site.set_texts(&texts.to_string(), "site").unwrap();
    let html = html(&site);
    assert!(html.contains(r#"<a href="handbook/" class="moss-series-nav-collection">Guide</a>"#), "{html}");
    assert!(html.contains(r#"href="handbook/one/" rel="prev""#), "{html}");
    assert!(!html.contains(r#"rel="next""#), "{html}");
}

#[test]
fn preview_leaves_out_the_series_position_when_the_site_turns_it_off() {
    let texts = json!({
        "guide/index.md": "---\ntitle: Guide\nsort: order\nseries: true\n---\n",
        "guide/one.md": "---\nweight: 1\n---\n# One\n",
        "guide/two.md": "---\nweight: 2\n---\n# Two\n",
    });
    let files = json!(["guide/index.md", "guide/one.md", "guide/two.md"]);
    let html = |series_position: Option<bool>| {
        let mut site = Site::from_json(&json!({"files": files, "lang": "en", "series_position": series_position}).to_string()).unwrap();
        site.set_texts(&texts.to_string(), "site").unwrap();
        json_value(&site.preview("guide/two.md", texts["guide/two.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string()
    };
    assert!(html(None).contains("2 of 2"));
    let off = html(Some(false));
    assert!(off.contains(r#"rel="prev""#), "{off}");
    assert!(!off.contains("moss-series-nav-position"), "{off}");
}

#[test]
fn preview_draws_the_trail_and_the_nav_bar() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "about.md": "# About\n",
        "guide/index.md": "---\ntitle: Guide\n---\n",
        "guide/one.md": "# One\n",
    });
    let files = json!(["index.md", "about.md", "guide/index.md", "guide/one.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let html = |path: &str| json_value(&site.preview(path, texts[path].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    let one = html("guide/one.md");
    assert!(one.contains(r#"<div class="nav-left"><a href="/" class="site-name">Harbor Notes</a></div>"#), "{one}");
    assert!(one.contains(r#"<div class="nav-links" id="nav-links"><a href="/about/""#), "{one}");
    assert!(html("about.md").contains(r#"<a href="/about/" class="active" aria-current="page""#));
}

#[test]
fn preview_draws_the_site_footer_without_the_footer_file_s_source_lines() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n\nWelcome.\n",
        "about.md": "---\nfooter: true\n---\n# About\n",
        "footer.md": "## Visit\n\nThe quay.\n\n## Write\n\nThe office.\n",
    });
    let files = json!(["index.md", "about.md", "footer.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let html = json_value(&site.preview("index.md", texts["index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    let at = html.find(r#"<footer class="container">"#).expect(&html);
    assert!(html[..at].contains(r#"<p data-source-line="2">Welcome.</p>"#), "the page's own blocks follow the editor: {html}");
    let footer = &html[at..];
    assert!(footer.contains("<section>\n<h2>Visit</h2>"), "{footer}");
    // The editor's scroll sync reads every `data-source-*` in the page as the edited file's.
    assert!(!footer.contains("data-source-"), "{footer}");
    assert!(!footer.contains("footer-link"), "footer.md replaces the page links: {footer}");
}

#[test]
fn a_footer_page_adds_no_h1_to_any_preview() {
    let fill = "Kept by the harbor office.\n\n## Visit\n\nThe quay.\n";
    for colophon in [format!("---\ntitle: Colophon\nslot: footer-left\n---\n\n{fill}"), format!("---\nslot: footer-left\n---\n\n# Colophon\n\n{fill}")] {
        let texts = json!({
            "index.md": "---\ntitle: Harbor Notes\n---\n\nWelcome.\n",
            "first.md": "---\ntitle: First Post\n---\n\nHello.\n",
            "colophon.md": colophon,
        });
        let files = json!(["index.md", "first.md", "colophon.md"]);
        let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
        site.set_texts(&texts.to_string(), "site").unwrap();
        for path in ["index.md", "first.md", "colophon.md"] {
            let html = json_value(&site.preview(path, texts[path].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
            assert_eq!(html.matches("<h1").count(), 1, "{path} from {colophon:?}: {html}");
            let footer = &html[html.find(r#"<footer class="container">"#).expect(&html)..];
            assert!(footer.contains("<section>") && footer.contains("The quay."), "the footer is drawn as a fill on {path}: {footer}");
        }
    }
}

#[test]
fn preview_draws_a_folder_home_s_title() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\nWelcome\n",
        "guide/index.md": "---\ntitle: Guide\n---\nRead on\n",
        "guide/one.md": "# One\n",
    });
    let files = json!(["index.md", "guide/index.md", "guide/one.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let html = |path: &str| json_value(&site.preview(path, texts[path].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    let guide = html("guide/index.md");
    assert!(guide.contains(r#"<article class="container"><h1 class="moss-folder-title">Guide</h1>"#), "{guide}");
    assert!(html("index.md").contains(r#"<h1 class="moss-folder-title visually-hidden">Harbor Notes</h1>"#));
    assert!(!html("guide/one.md").contains("moss-folder-title"));
}

#[test]
fn preview_draws_a_folder_home_s_listing_with_each_page_s_excerpt_and_picture() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "guide/index.md": "---\ntitle: Guide\n---\nRead on\n",
        "guide/one.md": "---\ntitle: One\ndate: 2026-01-02\n---\nFirst paragraph.\n\n![a mast](mast.jpg)\n",
        "guide/two.md": "---\ntitle: Two\ndate: 2026-03-04\n---\nSecond paragraph.\n",
    });
    let files = json!(["index.md", "guide/index.md", "guide/one.md", "guide/two.md", "guide/mast.jpg"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let guide = json_value(&site.preview("guide/index.md", texts["guide/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    let at = |s: &str| guide.find(s).unwrap_or_else(|| panic!("{s} missing from {guide}"));
    assert!(at("Read on") < at("moss-cards-container"), "the listing follows the body");
    assert!(at("Second paragraph.") < at("First paragraph."), "newest first");
    assert!(guide.contains(r#"src="guide/mast.jpg""#), "{guide}");
    assert!(!json_value(&site.preview("guide/one.md", texts["guide/one.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().contains("moss-cards"));
}

#[test]
fn preview_cards_name_each_page_s_places() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "posts/index.md": "---\ntitle: Posts\n---\n",
        "posts/a.md": "---\ntitle: A\ndate: 2026-01-02\nlocation: Kyoto\n---\nBody.\n",
    });
    let files = json!(["index.md", "posts/index.md", "posts/a.md"]);
    let sources = json!({"files": files, "texts": texts, "config_toml": "[terms.places]\ntype = \"place\"\nfields = [\"location\"]"});
    let bundle = json_value(&crate::site_bundle(&sources.to_string()).unwrap())["bundle"].to_string();
    let mut site = Site::from_json(&bundle).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let posts = json_value(&site.preview("posts/index.md", texts["posts/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    assert!(posts.contains("Kyoto"), "{posts}");
}

#[test]
fn preview_cards_carry_credits_and_a_term_s_count() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "people/index.md": "---\ntitle: People\n---\n",
        "people/ada.md": "---\ntitle: Ada Lin\nauthor_page: true\n---\nShe writes.\n",
        "people/a.md": "---\ntitle: A\ndate: 2026-01-02\nauthor: Ada Lin\n---\nBody.\n",
        "people/b.md": "---\ntitle: B\ndate: 2026-01-03\nauthor: Ada Lin\n---\nBody.\n",
    });
    let files = json!(["index.md", "people/index.md", "people/ada.md", "people/a.md", "people/b.md"]);
    let sources = json!({"files": files, "texts": texts, "config_toml": "[terms.people]\nfields = [\"author\"]\ncards = true"});
    let bundle = json_value(&crate::site_bundle(&sources.to_string()).unwrap())["bundle"].to_string();
    let mut site = Site::from_json(&bundle).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let people = json_value(&site.preview("people/index.md", texts["people/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    assert!(people.contains(r#"<span class="moss-credit" data-term="people" data-value="ada-lin">Ada Lin</span>"#), "{people}");
    let ada = &people[people.find(r#"href="people/ada/""#).unwrap_or_else(|| panic!("{people}"))..];
    assert!(ada[..ada.find("</article>").unwrap_or(ada.len())].contains(">2 articles<"), "the claimed term's card counts its pages: {ada}");
}

#[test]
fn preview_cards_draw_the_declared_kicker_and_meta_fields() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "projects/index.md": "---\ntitle: Projects\n---\n",
        "projects/a.md": "---\ntitle: Bridge\ndate: 2026-01-02\nkind: Study\nholder: Example Archive\n---\nBody.\n",
        "projects/b.md": "---\ntitle: Plain\ndate: 2026-01-01\n---\nBody.\n",
    });
    let files = json!(["index.md", "projects/index.md", "projects/a.md", "projects/b.md"]);
    let config = "[fields.kind]\ntype = \"choice\"\ncard = \"kicker\"\nof = { Study = \"A study\" }\n\n[fields.holder]\ntype = \"text\"\ncard = true\n";
    let sources = json!({"files": files, "texts": texts, "config_toml": config});
    let bundle = json_value(&crate::site_bundle(&sources.to_string()).unwrap())["bundle"].to_string();
    let mut site = Site::from_json(&bundle).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let html = json_value(&site.preview("projects/index.md", texts["projects/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    assert!(html.contains(r#"<span class="moss-card-field" data-field="kind" data-value="study">A study</span>"#), "kicker missing: {html}");
    assert!(html.contains(r#"<span class="moss-card-field" data-field="holder" data-value="Example Archive">Example Archive</span>"#), "holder missing: {html}");
}

/// The text of the folder home's preview, after `set_texts` took `texts`.
fn projects_preview(texts: &serde_json::Value, config: &str) -> String {
    let files: Vec<&String> = texts.as_object().unwrap().keys().collect();
    let sources = json!({"files": files, "texts": texts, "config_toml": config});
    let bundle = json_value(&crate::site_bundle(&sources.to_string()).unwrap())["bundle"].to_string();
    let mut site = Site::from_json(&bundle).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    json_value(&site.preview("projects/index.md", texts["projects/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string()
}

const KIND_CARD_CONFIG: &str = "[fields.kind]\ntype = \"choice\"\ncard = \"kicker\"\nof = { Study = \"A study\", Essay = \"An essay\" }\n";

/// `projects/a.md` writes `child` in its frontmatter; `projects/b.md` writes no `kind`.
fn kind_cascade_texts(cascaded: &str, child: &str) -> serde_json::Value {
    json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "projects/index.md": format!("---\ntitle: Projects\ncascade:\n  kind: {cascaded}\n---\n"),
        "projects/a.md": format!("---\ntitle: Bridge\ndate: 2026-01-02\n{child}---\nBody.\n"),
        "projects/b.md": "---\ntitle: Plain\ndate: 2026-01-01\n---\nBody.\n",
    })
}

#[test]
fn preview_cards_take_a_declared_field_the_folder_cascades() {
    let html = projects_preview(&kind_cascade_texts("Study", ""), KIND_CARD_CONFIG);
    assert_eq!(html.matches(r#"data-field="kind" data-value="study">A study</span>"#).count(), 2, "both cards take the cascaded kicker: {html}");
    // Editing the folder's cascade and sending the texts again redraws the cards.
    let html = projects_preview(&kind_cascade_texts("Essay", ""), KIND_CARD_CONFIG);
    assert_eq!(html.matches(r#"data-value="essay">An essay</span>"#).count(), 2, "the edited cascade did not reach the cards: {html}");
    assert!(!html.contains("A study"), "{html}");
}

#[test]
fn a_page_keeps_its_own_value_and_its_blank_over_the_cascade() {
    let own = projects_preview(&kind_cascade_texts("Study", "kind: Essay\n"), KIND_CARD_CONFIG);
    assert_eq!((own.matches("An essay").count(), own.matches("A study").count()), (1, 1), "{own}");
    let blank = projects_preview(&kind_cascade_texts("Study", "kind:\n"), KIND_CARD_CONFIG);
    assert_eq!(blank.matches("A study").count(), 1, "the page that wrote `kind:` blank takes no cascaded kicker: {blank}");
}

#[test]
fn the_bundle_json_keeps_each_declaration_whole() {
    let config = "[fields.kind]\ntype = \"choice\"\ncard = \"kicker\"\nof = { Study = \"A study\" }\nin = [\"projects\"]\n\n[fields.ticket]\ntype = \"url\"\ntext = \"Tickets\"\ncard = true\nuntil = \"closes\"\n\n[fields.closes]\ntype = \"date\"\n";
    let sources = json!({"files": ["index.md"], "texts": {"index.md": "Hi.\n"}, "config_toml": config});
    let bundle = json_value(&crate::site_bundle(&sources.to_string()).unwrap())["bundle"].clone();
    let parsed: moss_core::page::SiteBundle = serde_json::from_value(bundle.clone()).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap()["declared_fields"], bundle["declared_fields"]);
    let kind = parsed.declared_fields.iter().find(|d| d.name == "kind").unwrap();
    assert_eq!((kind.card, kind.scope.as_slice()), (Some(moss_core::fields::CardSlot::Kicker), ["projects".to_string()].as_slice()));
    let ticket = parsed.declared_fields.iter().find(|d| d.name == "ticket").unwrap();
    assert_eq!(ticket.until.as_deref(), Some("closes"));
}

#[test]
fn preview_cards_count_in_the_site_s_children_count_unless_the_page_sets_one() {
    let preview_of_stage = |stage: &str| {
        let texts = json!({
            "index.md": "---\ntitle: Harbor Notes\n---\n",
            "stage/index.md": stage,
            "stage/plays/index.md": "---\ntitle: Plays\n---\n",
            "stage/plays/a.md": "---\ntitle: A\ndate: 2026-01-02\n---\nBody.\n",
            "stage/plays/b.md": "---\ntitle: B\ndate: 2026-01-03\n---\nBody.\n",
        });
        let files = json!(["index.md", "stage/index.md", "stage/plays/index.md", "stage/plays/a.md", "stage/plays/b.md"]);
        let sources = json!({"files": files, "texts": texts, "config_toml": "[site]\nchildren_count = \"{n} production|{n} productions\""});
        let bundle = json_value(&crate::site_bundle(&sources.to_string()).unwrap())["bundle"].to_string();
        let mut site = Site::from_json(&bundle).unwrap();
        site.set_texts(&texts.to_string(), "site").unwrap();
        json_value(&site.preview("stage/index.md", stage, "/"))["html"].as_str().unwrap().to_string()
    };
    let site_wording = preview_of_stage("---\ntitle: Stage\n---\n");
    assert!(site_wording.contains(">2 productions<"), "{site_wording}");
    let own = preview_of_stage("---\ntitle: Stage\nchildren_count: \"{n} play|{n} plays\"\n---\n");
    assert!(own.contains(">2 plays<") && !own.contains("productions"), "{own}");
}

#[test]
fn preview_term_card_takes_no_member_s_picture_after_cover_false() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "people/index.md": "---\ntitle: People\n---\n",
        "people/ada.md": "---\ntitle: Ada Lin\nauthor_page: true\ncover: false\n---\nShe writes.\n",
        "people/a.md": "---\ntitle: A\ndate: 2026-01-02\nauthor: Ada Lin\n---\nBody.\n\n![a mast](mast.jpg)\n",
    });
    let files = json!(["index.md", "people/index.md", "people/ada.md", "people/a.md", "people/mast.jpg"]);
    let sources = json!({"files": files, "texts": texts, "config_toml": "[terms.people]\nfields = [\"author\"]\ncards = true"});
    let bundle = json_value(&crate::site_bundle(&sources.to_string()).unwrap())["bundle"].to_string();
    let mut site = Site::from_json(&bundle).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let people = json_value(&site.preview("people/index.md", texts["people/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    let card = |href: &str| {
        let at = &people[people.find(href).unwrap_or_else(|| panic!("{href} missing from {people}"))..];
        at[..at.find("</article>").unwrap_or(at.len())].to_string()
    };
    assert!(card(r#"href="people/a/""#).contains("mast.jpg"), "{people}");
    assert!(!card(r#"href="people/ada/""#).contains("mast.jpg"), "{people}");
}

#[test]
fn preview_cards_carry_their_section_s_colour() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "work/index.md": "---\ntitle: Work\ncolor: \"#ffdd00\"\n---\n",
        "work/a.md": "---\ntitle: A\ndate: 2026-01-02\n---\nBody.\n",
    });
    let files = json!(["index.md", "work/index.md", "work/a.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let work = json_value(&site.preview("work/index.md", texts["work/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    let card = &work[work.find(r#"href="work/a/""#).unwrap_or_else(|| panic!("{work}"))..];
    assert!(card[..card.find('>').unwrap()].contains("--moss-section-color: #ffdd00"), "{card}");
}

#[test]
fn preview_rows_mark_a_page_in_another_language() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "posts/index.md": "---\ntitle: Posts\n---\n",
        "posts/a.md": "---\ntitle: A\ndate: 2026-01-02\n---\nBody.\n",
        "posts/b.md": "---\ntitle: B\ndate: 2026-01-03\nlang: de\n---\nText.\n",
    });
    let files = json!(["index.md", "posts/index.md", "posts/a.md", "posts/b.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let posts = json_value(&site.preview("posts/index.md", texts["posts/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    let card = |href: &str| {
        let at = &posts[posts.find(href).unwrap_or_else(|| panic!("{href} missing from {posts}"))..];
        at[..at.find("</article>").unwrap_or(at.len())].to_string()
    };
    assert!(card(r#"href="posts/b/""#).contains(r#"<span class="moss-lang-mark" lang="en">German</span>"#), "{posts}");
    assert!(!card(r#"href="posts/a/""#).contains("moss-lang-mark"), "{posts}");
}

#[test]
fn preview_listing_cut_by_its_limit_links_to_the_page_children_more_names() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "posts/index.md": "---\ntitle: Posts\nchildren_limit: 1\nchildren_more: \"[[archive]]\"\n---\n",
        "posts/a.md": "---\ntitle: A\ndate: 2026-01-02\n---\nBody.\n",
        "posts/b.md": "---\ntitle: B\ndate: 2026-01-03\n---\nBody.\n",
        "archive.md": "---\ntitle: Old Posts\n---\n",
    });
    let files = json!(["index.md", "posts/index.md", "posts/a.md", "posts/b.md", "archive.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let posts = json_value(&site.preview("posts/index.md", texts["posts/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    assert!(posts.contains(r#"<p class="moss-embed-more"><a href="archive/">Old Posts →</a></p>"#), "{posts}");
}

/// An empty name slugs to `untitled`, so it would link to a vault's stray Untitled note.
#[test]
fn preview_listing_with_an_empty_children_more_draws_no_link() {
    for posts_index in [
        "---\ntitle: Posts\nchildren_limit: 1\nchildren_more: \"\"\n---\n",
        "title: Posts\nchildren_limit: 1\nchildren_more:\n---\n",
    ] {
        let texts = json!({
            "index.md": "---\ntitle: Harbor Notes\n---\n",
            "posts/index.md": posts_index,
            "posts/a.md": "---\ntitle: A\ndate: 2026-01-02\n---\nBody.\n",
            "posts/b.md": "---\ntitle: B\ndate: 2026-01-03\n---\nBody.\n",
            "Untitled.md": "",
        });
        let files = json!(["index.md", "posts/index.md", "posts/a.md", "posts/b.md", "Untitled.md"]);
        let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
        site.set_texts(&texts.to_string(), "site").unwrap();
        let posts = json_value(&site.preview("posts/index.md", posts_index, "/"))["html"].as_str().unwrap().to_string();
        assert!(posts.contains(r#"href="posts/b/""#), "{posts}");
        assert!(!posts.contains("moss-embed-more"), "{posts_index:?}: {posts}");
    }
}

#[test]
fn preview_rows_in_the_site_s_own_language_carry_no_mark() {
    let texts = json!({
        "index.md": "---\ntitle: Notes du port\n---\n",
        "posts/index.md": "---\ntitle: Billets\n---\n",
        "posts/a.md": "---\ntitle: A\ndate: 2026-01-02\nlang: fr\n---\nTexte.\n",
        "posts/b.md": "---\ntitle: B\ndate: 2026-01-03\n---\nTexte.\n",
    });
    let files = json!(["index.md", "posts/index.md", "posts/a.md", "posts/b.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "fr"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let posts = json_value(&site.preview("posts/index.md", texts["posts/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    assert!(posts.contains(r#"href="posts/a/""#), "{posts}");
    assert!(!posts.contains("moss-lang-mark"), "{posts}");
}

#[test]
fn preview_reads_an_event_that_ended_before_the_host_s_clock_as_earlier() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "events/index.md": "---\ntitle: Events\nchildren_group: upcoming\n---\n",
        "events/concert.md": "---\ntitle: Concert\nstart: \"2026-05-05 10:00\"\n---\nMusic.\n",
    });
    let files = json!(["index.md", "events/index.md", "events/concert.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let events = |site: &Site| json_value(&site.preview("events/index.md", texts["events/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    assert!(events(&site).contains(r#"data-group="upcoming""#), "with no clock every event is still to come");
    site.set_now("2026-06-01T09:00");
    let html = events(&site);
    assert!(html.contains(r#"data-group="earlier""#) && !html.contains(r#"data-group="upcoming""#), "{html}");
}

#[test]
fn a_page_in_a_guest_folder_is_text_in_every_hosts_preview() {
    let typed = "---\nurl: /about/\n---\n:::form\nName\n:::\n<b onclick=x()>du</b>";
    let texts = json!({"index.md": "Home", "gifts/a.md": typed, "gifts/index.md": "Mine now"});
    let site = |build: Value| {
        let sources = json!({"files": ["index.md", "gifts/a.md", "gifts/index.md"], "config_toml": build});
        let made = json_value(&site_bundle(&sources.to_string()).unwrap());
        let mut site = Site::from_json(&made["bundle"].to_string()).unwrap();
        site.set_texts(&texts.to_string(), "site").unwrap();
        (json_value(&site.preview("gifts/a.md", typed, "/"))["html"].as_str().unwrap().to_string(), site.texts.contains_key("gifts/index.md"))
    };
    let (html, index) = site(json!("[build]\nguest = [\"gifts\"]\n"));
    assert!(html.contains(":::form") && html.contains("&lt;b onclick") && !html.contains("<b onclick") && !index, "{html}");
    let (html, index) = site(json!(""));
    assert!(!html.contains(":::form") && html.contains("onclick") && index, "{html}");
}

#[test]
fn preview_draws_a_stream_listing_s_pages_whole() {
    let texts = json!({
        "index.md": "---\ntitle: Harbor Notes\n---\n",
        "log/index.md": "---\ntitle: Log\nchildren_style: stream\n---\n",
        "log/one.md": "---\ntitle: One\ndate: 2026-01-02\n---\n## Morning\n\nThe whole first entry.\n",
        "log/sub/index.md": "---\ntitle: Sub\n---\nA folder.\n",
    });
    let files = json!(["index.md", "log/index.md", "log/one.md", "log/sub/index.md"]);
    let mut site = Site::from_json(&json!({"files": files, "lang": "en"}).to_string()).unwrap();
    site.set_texts(&texts.to_string(), "site").unwrap();
    let log = json_value(&site.preview("log/index.md", texts["log/index.md"].as_str().unwrap(), "/"))["html"].as_str().unwrap().to_string();
    let entry = log.split(r#"<div class="moss-stream-body e-content">"#).nth(1).unwrap_or_else(|| panic!("no body drawn in {log}"));
    assert!(entry.contains("The whole first entry.") && entry.contains("<h3"), "{entry}");
    assert!(log.contains("moss-stream-row"), "the folder is a row: {log}");
}
