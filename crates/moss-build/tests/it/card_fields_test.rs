//! A declared field with `card = true` is drawn on every listing card and
//! row of a page that has a value for it: never a link, and a text value with
//! only inline emphasis.

use moss_build::moss_paths::MossPaths;
use std::fs;
use std::path::{Path, PathBuf};

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A fresh site in a temp folder, built once. Returns the guard and the
/// build's staging directory.
fn build_site(name: &str, files: &[(&str, &str)]) -> (Cleanup, PathBuf) {
    let tmp =
        std::env::temp_dir().join(format!("moss_card_fields_{name}_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let cleanup = Cleanup(tmp.clone());
    for (rel, body) in files {
        write(&tmp, rel, body);
    }
    let result = crate::site::build_full(&tmp.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    (cleanup, MossPaths::new(&tmp).staging_dir())
}

const CONFIG: &str = r#"schema_version = 6

[site]
lang = "en"

[fields.holder]
type = "text"
card = true

[fields.stage]
type = "choice"
card = true
of = { Wanted = "Wanted, in print", Held = "Held" }

[fields.note]
type = "text"
place = "facts"
"#;

fn site(config: &str) -> (Cleanup, PathBuf) {
    build_site("fields", &[
        (".moss/config.toml", config),
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("described/index.md", "---\ntitle: Described\n---\n\nDescribed.\n"),
        ("described/a.md", "---\ntitle: Record A\ndate: 2026-10-01\ndescription: A rich card.\nholder: Example Archive\nstage: Wanted\nnote: Private\n---\n\nA.\n"),
        ("described/b.md", "---\ntitle: Record B\ndate: 2026-10-02\ndescription: Another.\nholder: \"R & <D>\"\n---\n\nB.\n"),
        ("described/c.md", "---\ntitle: Record C\ndate: 2026-10-03\ndescription: Third.\nnote: Private\n---\n\nC.\n"),
        ("dated/index.md", "---\ntitle: Dated\n---\n\nDated.\n"),
        ("dated/a.md", "---\ntitle: Record A\ndate: 2026-10-01\nholder: Example Archive\nstage: Wanted\nnote: Private\n---\n\nA.\n"),
        ("dated/b.md", "---\ntitle: Record B\ndate: 2026-10-02\nholder: \"R & <D>\"\n---\n\nB.\n"),
        ("dated/c.md", "---\ntitle: Record C\ndate: 2026-10-03\nnote: Private\n---\n\nC.\n"),
        ("bare/index.md", "---\ntitle: Bare\n---\n\nBare.\n"),
        ("bare/a.md", "---\ntitle: Record A\nholder: Example Archive\nstage: Wanted\nnote: Private\n---\n"),
        ("bare/b.md", "---\ntitle: Record B\nholder: \"R & <D>\"\n---\n"),
        ("bare/c.md", "---\ntitle: Record C\nnote: Private\n---\n"),
    ])
}

const HOLDER_A: &str = r#"<span class="moss-card-field" data-field="holder" data-value="Example Archive">Example Archive</span>"#;
const STAGE_A: &str = r#"<span class="moss-card-field" data-field="stage" data-value="wanted">Wanted, in print</span>"#;

#[test]
fn a_card_field_is_drawn_on_summary_and_grid_cards_in_declaration_order() {
    let (_guard, out) = site(CONFIG);
    for folder in ["described", "dated", "bare"] {
        let page = fs::read_to_string(out.join(folder).join("index.html")).unwrap();
        let holder = page
            .find(HOLDER_A)
            .unwrap_or_else(|| panic!("{folder} draws the holder:\n{page}"));
        let stage = page.find(STAGE_A).unwrap_or_else(|| {
            panic!("{folder} draws the choice by its config value and label:\n{page}")
        });
        assert!(
            holder < stage,
            "declaration order, holder before stage:\n{page}"
        );
    }
}

#[test]
fn a_card_field_value_is_escaped_and_a_field_without_card_is_absent() {
    let (_guard, out) = site(CONFIG);
    for folder in ["described", "dated", "bare"] {
        let page = fs::read_to_string(out.join(folder).join("index.html")).unwrap();
        assert!(
            page.contains(r#"data-value="R &amp; &lt;D&gt;">R &amp; &lt;D&gt;</span>"#),
            "{folder}:\n{page}"
        );
        assert!(
            !page.contains(r#"data-field="note""#),
            "{folder} draws no field without card:\n{page}"
        );
        assert!(
            !page.contains("Private"),
            "{folder} draws no field without card:\n{page}"
        );
    }
}

#[test]
fn a_page_without_a_value_draws_no_card_field_element() {
    let (_guard, out) = site(CONFIG);
    let page = fs::read_to_string(out.join("bare/index.html")).unwrap();
    // A, B carry holder; only A carries stage; C carries neither.
    assert_eq!(page.matches(r#"data-field="holder""#).count(), 2, "{page}");
    assert_eq!(page.matches(r#"data-field="stage""#).count(), 1, "{page}");
    assert_eq!(page.matches("moss-card-field").count(), 3, "{page}");
}

#[test]
fn card_fields_keep_the_field_place_on_the_page_itself() {
    let (_guard, out) =
        site(&CONFIG.replace("card = true\nof", "card = true\nplace = \"eyebrow\"\nof"));
    let page = fs::read_to_string(out.join("bare/a/index.html")).unwrap();
    assert!(
        page.contains(r#"moss-eyebrow"#) && page.contains(r#"data-field="stage""#),
        "{page}"
    );
    assert!(
        !page.contains("moss-card-field"),
        "the page itself carries no card field:\n{page}"
    );
}

#[test]
fn without_card_no_field_is_drawn_on_cards() {
    let (_guard, out) = site(&CONFIG.replace("card = true\n", ""));
    let page = fs::read_to_string(out.join("bare/index.html")).unwrap();
    assert!(!page.contains("moss-card-field"), "{page}");
}

#[test]
fn card_takes_a_boolean_or_kicker() {
    let (decls, problems) = moss_build::config::ConfigFile::parse(
        &CONFIG.replace("card = true\nof", "card = \"yes\"\nof"),
    )
    .unwrap()
    .field_decls();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("[fields.stage]") && p.contains("`card` must be true, false or \"kicker\"")),
        "{problems:?}"
    );
    assert_eq!(decls.iter().find(|d| d.name == "stage").unwrap().card, None);
}

fn span(field: &str, value: &str) -> String {
    format!(
        r#"<span class="moss-card-field" data-field="{field}" data-value="{value}">{value}</span>"#
    )
}

#[test]
fn list_rows_draw_card_fields_for_dated_dateless_and_event_pages() {
    let (_guard, out) = build_site(
        "rows",
        &[
            (".moss/config.toml", CONFIG),
            ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
            (
                "rows/index.md",
                "---\ntitle: Rows\nchildren_style: list\nchildren_group: none\n---\n\nRows.\n",
            ),
            (
                "rows/dated.md",
                "---\ntitle: Dated Row\ndate: 2026-10-01\nholder: HDated\n---\n\nA.\n",
            ),
            (
                "rows/dateless.md",
                "---\ntitle: Dateless Row\nholder: HDateless\n---\n\nB.\n",
            ),
            (
                "rows/event.md",
                "---\ntitle: Event Row\nstart: 2099-03-01 19:30\nholder: HEvent\n---\n\nC.\n",
            ),
            ("rows/empty.md", "---\ntitle: Empty Row\n---\n\nD.\n"),
        ],
    );
    let page = fs::read_to_string(out.join("rows/index.html")).unwrap();
    for holder in ["HDated", "HDateless", "HEvent"] {
        assert!(
            page.contains(&span("holder", holder)),
            "{holder} row draws its field:\n{page}"
        );
    }
    assert_eq!(
        page.matches("moss-card-field").count(),
        3,
        "a row without a value draws none:\n{page}"
    );
}

/// A `card = true` field stays on a list row embedded with `dates:none` under year headings.
#[test]
fn list_rows_without_dates_draw_card_fields() {
    let (_guard, out) = build_site(
        "rows_no_dates",
        &[
            (".moss/config.toml", CONFIG),
            ("index.md", "---\ntitle: Home\nchildren: false\n---\n\n![[rows/|style:list,group:year,dates:none]]\n"),
            ("rows/index.md", "---\ntitle: Rows\nchildren: false\n---\n"),
            ("rows/a.md", "---\ntitle: Row A\ndate: 2026-10-01\nholder: HFirst\n---\n\nA.\n"),
            ("rows/b.md", "---\ntitle: Row B\ndate: 2025-10-01\nholder: HSecond\n---\n\nB.\n"),
        ],
    );
    let page = fs::read_to_string(out.join("index.html")).unwrap();
    for holder in ["HFirst", "HSecond"] {
        assert!(page.contains(&span("holder", holder)), "{holder} is drawn:\n{page}");
    }
}

#[test]
fn a_card_field_follows_the_term_credits_with_one_separator() {
    let config = format!("{CONFIG}\n[terms.performers]\nfields = [\"conductor\"]\ntitle = \"Performers\"\ncards = true\n");
    let (_guard, out) = build_site(
        "joined",
        &[
            (".moss/config.toml", &config),
            ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
            ("bare/index.md", "---\ntitle: Bare\n---\n\nBare.\n"),
            (
                "bare/gala.md",
                "---\ntitle: Gala\nconductor: Ada Example\nholder: HGala\n---\n",
            ),
        ],
    );
    let page = fs::read_to_string(out.join("bare/index.html")).unwrap();
    let joined = format!(
        r#"</span></span><span class="moss-event-sep"> · </span>{}"#,
        span("holder", "HGala")
    );
    assert!(
        page.contains(&joined),
        "credits, one separator, then the field:\n{page}"
    );
    assert_eq!(page.matches("moss-event-sep").count(), 1, "{page}");
}

#[test]
fn card_on_a_group_warns_and_draws_nothing() {
    let config = format!("{CONFIG}\n[fields.line]\ntype = \"group\"\nof = [\"holder\"]\nplace = \"eyebrow\"\ncard = true\n");
    let (decls, problems) = moss_build::config::ConfigFile::parse(&config)
        .unwrap()
        .field_decls();
    assert!(
        problems
            .iter()
            .any(|p| p.contains("[fields.line]") && p.contains("group")),
        "{problems:?}"
    );
    assert_eq!(decls.iter().find(|d| d.name == "line").unwrap().card, None);
    let (_guard, out) = build_site(
        "group",
        &[
            (
                ".moss/config.toml",
                &config.replace(
                    "[fields.holder]\ntype = \"text\"\ncard = true",
                    "[fields.holder]\ntype = \"text\"",
                ),
            ),
            ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
            ("bare/index.md", "---\ntitle: Bare\n---\n\nBare.\n"),
            ("bare/a.md", "---\ntitle: A\nholder: HA\n---\n"),
        ],
    );
    let page = fs::read_to_string(out.join("bare/index.html")).unwrap();
    assert!(!page.contains("moss-card-field"), "{page}");
}

const JOURNAL_CONFIG: &str = r#"schema_version = 6

[site]
lang = "en"

[fields.journal]
type = "text"
card = true
place = "facts"
"#;

fn journal_site() -> (Cleanup, PathBuf) {
    build_site(
        "journal",
        &[
            (".moss/config.toml", JOURNAL_CONFIG),
            ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
            ("papers/index.md", "---\ntitle: Papers\nchildren_style: list\nchildren_group: none\n---\n\nPapers.\n"),
            ("papers/a.md", "---\ntitle: Paper A\njournal: \"*Example Journal of Gardens,* 4(35): 1-7\"\n---\n\nA.\n"),
            ("papers/b.md", "---\ntitle: Paper B\njournal: \"**Bold** and `code` in [Example Press](https://example.test/press)\"\n---\n\nB.\n"),
            ("papers/d.md", "---\ntitle: Paper D\njournal: a_b_c\n---\n\nD.\n"),
            ("papers/e.md", "---\ntitle: Paper E\njournal: \"2* and 3*\"\n---\n\nE.\n"),
            ("papers/c.md", "---\ntitle: Paper C\njournal: \"<script>alert(1)</script> _Quiet_\"\n---\n\nC.\n"),
        ],
    )
}

fn card_field(page: &str, source: &str) -> String {
    let start = page.find(&format!(r#"data-source-file="{source}""#)).unwrap_or_else(|| panic!("{source}:\n{page}"));
    let rest = &page[start..];
    let open = rest.find(r#"<span class="moss-card-field""#).unwrap_or_else(|| panic!("no card field after {source}:\n{page}"));
    let rest = &rest[open..];
    rest[..rest.find("</span>").unwrap() + 7].to_string()
}

#[test]
fn a_text_card_field_keeps_inline_emphasis_and_a_plain_data_value() {
    let (_guard, out) = journal_site();
    let page = fs::read_to_string(out.join("papers/index.html")).unwrap();
    assert_eq!(
        card_field(&page, "papers/a.md"),
        r#"<span class="moss-card-field" data-field="journal" data-value="Example Journal of Gardens, 4(35): 1-7"><em>Example Journal of Gardens,</em> 4(35): 1-7</span>"#,
        "{page}"
    );
}

#[test]
fn a_card_field_link_keeps_its_words_and_drops_its_target() {
    let (_guard, out) = journal_site();
    let page = fs::read_to_string(out.join("papers/index.html")).unwrap();
    assert_eq!(
        card_field(&page, "papers/b.md"),
        r#"<span class="moss-card-field" data-field="journal" data-value="Bold and code in Example Press"><strong>Bold</strong> and <code>code</code> in Example Press</span>"#,
        "{page}"
    );
    assert!(!page.contains("example.test/press"), "{page}");
}

#[test]
fn a_card_field_script_stays_escaped_text() {
    let (_guard, out) = journal_site();
    let page = fs::read_to_string(out.join("papers/index.html")).unwrap();
    assert_eq!(
        card_field(&page, "papers/c.md"),
        r#"<span class="moss-card-field" data-field="journal" data-value="&lt;script&gt;alert(1)&lt;/script&gt; Quiet">&lt;script&gt;alert(1)&lt;/script&gt; <em>Quiet</em></span>"#,
        "{page}"
    );
    assert!(!page.contains("<script>alert"), "{page}");
}

#[test]
fn a_placed_text_field_reads_the_same_emphasis_on_its_page() {
    let (_guard, out) = journal_site();
    let page = fs::read_to_string(out.join("papers/a/index.html")).unwrap();
    assert!(
        page.contains("<dd><em>Example Journal of Gardens,</em> 4(35): 1-7</dd>"),
        "{page}"
    );
}

#[test]
fn text_that_is_not_emphasis_stays_as_written() {
    let (_guard, out) = journal_site();
    let page = fs::read_to_string(out.join("papers/index.html")).unwrap();
    assert_eq!(
        card_field(&page, "papers/d.md"),
        r#"<span class="moss-card-field" data-field="journal" data-value="a_b_c">a_b_c</span>"#,
        "{page}"
    );
    assert_eq!(
        card_field(&page, "papers/e.md"),
        r#"<span class="moss-card-field" data-field="journal" data-value="2* and 3*">2* and 3*</span>"#,
        "{page}"
    );
}

/// A summary row on an order- or title-sorted listing shows no date, but still
/// draws its card fields.
#[test]
fn summary_rows_sorted_by_weight_still_draw_card_fields() {
    let (_guard, out) = build_site("order", &[
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Home\nchildren: false\n---\n\n![[work/|style:summary,sort:order]]\n"),
        ("work/index.md", "---\ntitle: Work\nchildren: false\n---\n"),
        ("work/a.md", "---\ntitle: Record A\nweight: 1\nholder: Example Archive\n---\n\nA.\n"),
        ("work/b.md", "---\ntitle: Record B\nweight: 2\nholder: Other Archive\n---\n\nB.\n"),
    ]);
    let page = fs::read_to_string(out.join("index.html")).unwrap();
    for holder in ["Example Archive", "Other Archive"] {
        assert!(page.contains(&span("holder", holder)), "{holder} is drawn:\n{page}");
    }
}

const ACTION_CONFIG: &str = r#"schema_version = 6

[site]
lang = "zh-Hant"

[fields."報名連結"]
type = "url"
card = true
text = "前往報名系統註冊"
until = "截止日期"

[fields."截止日期"]
type = "date"

[fields."網站"]
type = "url"
card = true
"#;

const SIGNUP: &str = r#"<a class="moss-card-action" href="https://example.org/signup">前往報名系統註冊<span class="visually-hidden">：漫畫獎第三季</span></a>"#;

fn anchor_depth(html: &str) -> usize {
    let (mut depth, mut max) = (0usize, 0usize);
    for (i, _) in html.match_indices('<') {
        let rest = html.get(i..).unwrap_or_default();
        if rest.starts_with("<a ") {
            depth += 1;
            max = max.max(depth);
        } else if rest.starts_with("</a>") {
            depth = depth.saturating_sub(1);
        }
    }
    max
}

/// An open call's signup address, declared once as a url field with `text`
/// and `until`, is its card's own link on every card kind; past its deadline
/// it is gone, and a url field without `text` stays plain meta.
#[test]
fn a_url_card_field_with_text_is_the_cards_own_action_until_its_deadline() {
    for style in ["summary", "grid", "list"] {
        let (_guard, out) = build_site("actions", &[
            (".moss/config.toml", ACTION_CONFIG),
            ("index.md", "---\ntitle: 首頁\n---\n\n首頁。\n"),
            ("獎項/index.md", &format!("---\ntitle: 獎項\nchildren_style: {style}\nchildren_group: none\n---\n\n獎項。\n")),
            ("獎項/漫畫獎第三季.md", "---\ntitle: 漫畫獎第三季\ndate: 2026-11-01\n報名連結: https://example.org/signup\n截止日期: 2999-12-31\n---\n\n徵件中。\n"),
            ("獎項/漫畫獎第二季.md", "---\ntitle: 漫畫獎第二季\ndate: 2025-11-01\n報名連結: https://example.org/closed\n截止日期: 2000-01-01\n---\n\n已截止。\n"),
            ("獎項/講座.md", "---\ntitle: 講座\ndate: 2026-10-01\n網站: https://example.org/site\n---\n\n講座。\n"),
        ]);
        let page = fs::read_to_string(out.join("獎項/index.html")).unwrap();
        assert!(page.contains(SIGNUP), "{style}: the signup link is the card's own action:\n{page}");
        assert!(page.contains(r#"class="moss-card-link""#), "{style}: the title is the page link:\n{page}");
        assert_eq!(anchor_depth(&page), 1, "{style}: no anchor inside another:\n{page}");
        assert!(!page.contains("https://example.org/closed"), "{style}: a past deadline draws no action:\n{page}");
        assert!(!page.contains("前往報名系統註冊</span>"), "{style}: an action is not also meta text:\n{page}");
        assert!(
            page.contains(r#"<span class="moss-card-field" data-field="網站" data-value="https://example.org/site">https://example.org/site</span>"#),
            "{style}: a url field without text stays plain meta:\n{page}"
        );
    }
}

#[test]
fn until_on_a_field_that_is_not_a_card_action_or_naming_no_date_warns() {
    let cfg = format!("{ACTION_CONFIG}\n[fields.\"其他\"]\ntype = \"text\"\nuntil = \"截止日期\"\n\n[fields.\"錯\"]\ntype = \"url\"\ncard = true\ntext = \"Go\"\nuntil = \"網站\"\n");
    let (decls, problems) = moss_build::config::ConfigFile::parse(&cfg).unwrap().field_decls();
    let until = |n: &str| decls.iter().find(|d| d.name == n).unwrap().until.clone();
    assert_eq!(until("報名連結").as_deref(), Some("截止日期"));
    assert_eq!(until("其他"), None);
    assert_eq!(until("錯"), None);
    assert!(problems.iter().any(|p| p.contains("[fields.其他] has `until`")), "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("[fields.錯] `until` names \"網站\"")), "{problems:?}");
}

const KICKER_CONFIG: &str = r#"schema_version = 6

[site]
lang = "en"

[fields.kind]
type = "choice"
card = "kicker"
of = { Essay = "Essay", Review = "Review" }

[fields.holder]
type = "text"
card = true
"#;

const KIND_ESSAY: &str = r#"<span class="moss-card-kicker"><span class="moss-card-field" data-field="kind" data-value="essay">Essay</span></span>"#;

fn kicker_site(style: &str) -> String {
    let (_guard, out) = build_site(
        "kicker",
        &[
            (".moss/config.toml", KICKER_CONFIG),
            ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
            ("notes/index.md", &format!("---\ntitle: Notes\nchildren_style: {style}\nchildren_group: none\n---\n\nNotes.\n")),
            ("notes/a.md", "---\ntitle: Record A\ndate: 2026-10-01\nkind: Essay\nholder: Example Archive\n---\n\nA.\n"),
            ("notes/b.md", "---\ntitle: Record B\ndate: 2026-10-02\nholder: Other Archive\n---\n\nB.\n"),
        ],
    );
    fs::read_to_string(out.join("notes/index.html")).unwrap()
}

/// A `card = "kicker"` field is the first child of the card's title, not part of its meta, on a grid and a summary card; a page without a value draws none.
#[test]
fn a_kicker_field_is_the_first_child_of_the_card_title() {
    for (style, open) in [("grid", r#"<span class="moss-card-title">"#), ("summary", r#"<h3 class="moss-card-title">"#)] {
        let page = kicker_site(style);
        assert!(page.contains(&format!("{open}{KIND_ESSAY}Record A")), "{style}: the kicker leads the title:\n{page}");
        assert_eq!(page.matches(r#"data-field="kind""#).count(), 1, "{style}: drawn once, not also in the meta:\n{page}");
        assert_eq!(page.matches("moss-card-kicker").count(), 1, "{style}: a page without a value draws no kicker:\n{page}");
        assert!(page.contains(&span("holder", "Example Archive")), "{style}: card = true stays in the meta:\n{page}");
    }
}

/// A card with its own action links draws the kicker before the title link, never inside it.
#[test]
fn the_kicker_sits_before_the_title_link_on_a_card_with_actions() {
    let config = format!("{KICKER_CONFIG}\n[fields.signup]\ntype = \"url\"\ncard = true\ntext = \"Sign up\"\n");
    for style in ["grid", "summary"] {
        let (_guard, out) = build_site("kicker_links", &[
            (".moss/config.toml", &config),
            ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
            ("notes/index.md", &format!("---\ntitle: Notes\nchildren_style: {style}\nchildren_group: none\n---\n\nNotes.\n")),
            ("notes/a.md", "---\ntitle: Record A\ndate: 2026-10-01\nkind: Essay\nsignup: https://example.org/signup\n---\n\nA.\n"),
        ]);
        let page = fs::read_to_string(out.join("notes/index.html")).unwrap();
        assert!(page.contains(&format!(r#"{KIND_ESSAY}<a class="moss-card-link" href="/notes/a/">Record A</a>"#)), "{style}:\n{page}");
        assert_eq!(anchor_depth(&page), 1, "{style}: the kicker is not inside the link:\n{page}");
    }
}

#[test]
fn a_kicker_on_a_url_field_with_text_is_refused() {
    let config = format!("{KICKER_CONFIG}\n[fields.signup]\ntype = \"url\"\ncard = \"kicker\"\ntext = \"Sign up\"\n");
    let (decls, problems) = moss_build::config::ConfigFile::parse(&config).unwrap().field_decls();
    assert!(problems.iter().any(|p| p.contains("[fields.signup]") && p.contains("kicker") && p.contains("card action")), "{problems:?}");
    assert_eq!(decls.iter().find(|d| d.name == "signup").unwrap().card, None);
    assert_eq!(decls.iter().find(|d| d.name == "kind").unwrap().card, Some(moss_core::fields::CardSlot::Kicker));
}

/// A page's `publisher:` keeps its own kicker above the meta; the declared field's kicker leads the title. Both draw.
#[test]
fn a_publisher_kicker_and_a_field_kicker_each_draw_in_their_own_slot() {
    let (_guard, out) = build_site("kicker_both", &[
        (".moss/config.toml", KICKER_CONFIG),
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("notes/index.md", "---\ntitle: Notes\nchildren_style: grid\nchildren_group: none\n---\n\nNotes.\n"),
        ("notes/a.md", "---\ntitle: Record A\ndate: 2026-10-01\nkind: Essay\npublisher: Example Press\n---\n\nA.\n"),
    ]);
    let page = fs::read_to_string(out.join("notes/index.html")).unwrap();
    assert!(page.contains(&format!(r#"<span class="moss-card-title">{KIND_ESSAY}Record A"#)), "{page}");
    assert!(page.contains(r#"<span class="moss-card-kicker">Example Press</span>"#), "{page}");
    assert_eq!(page.matches("moss-card-kicker").count(), 2, "{page}");
}

/// With two kicker fields, the first one the page has a value for is drawn.
#[test]
fn of_two_kicker_fields_the_one_with_a_value_draws() {
    let config = format!("{KICKER_CONFIG}\n[fields.section]\ntype = \"text\"\ncard = \"kicker\"\n");
    let (_guard, out) = build_site("kicker_two", &[
        (".moss/config.toml", &config),
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("notes/index.md", "---\ntitle: Notes\nchildren_style: grid\nchildren_group: none\n---\n\nNotes.\n"),
        ("notes/a.md", "---\ntitle: Record A\ndate: 2026-10-01\nsection: Reports\n---\n\nA.\n"),
    ]);
    let page = fs::read_to_string(out.join("notes/index.html")).unwrap();
    assert!(page.contains(r#"<span class="moss-card-kicker"><span class="moss-card-field" data-field="section" data-value="Reports">Reports</span></span>Record A"#), "{page}");
    assert_eq!(page.matches("moss-card-kicker").count(), 1, "{page}");
}

#[test]
fn an_unknown_card_value_is_a_problem_and_draws_nothing() {
    let config = KICKER_CONFIG.replace("card = \"kicker\"", "card = \"meta\"");
    let (decls, problems) = moss_build::config::ConfigFile::parse(&config).unwrap().field_decls();
    assert!(problems.iter().any(|p| p.contains("[fields.kind]") && p.contains("`card` must be true, false or \"kicker\"")), "{problems:?}");
    assert_eq!(decls.iter().find(|d| d.name == "kind").unwrap().card, None);
    let (_guard, out) = build_site("kicker_meta", &[
        (".moss/config.toml", &config),
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("notes/index.md", "---\ntitle: Notes\nchildren_style: grid\nchildren_group: none\n---\n\nNotes.\n"),
        ("notes/a.md", "---\ntitle: Record A\ndate: 2026-10-01\nkind: Essay\n---\n\nA.\n"),
    ]);
    let page = fs::read_to_string(out.join("notes/index.html")).unwrap();
    assert!(!page.contains(r#"data-field="kind""#), "{page}");
}

#[test]
fn property_groups_share_labels_and_keep_the_unassigned_pages_last() {
    let (guard, out) = build_site("property-groups", &[
        (".moss/config.toml", &CONFIG.replace("card = true", "card = false").replace("[fields.", "[properties.")),
        ("index.md", "---\ntitle: Home\nchildren: false\n---\n\n![[rows/|style:grid,group:stage,limit:2,sort:date]]\n"),
        ("rows/index.md", "---\ntitle: Rows\nchildren_style: list\nchildren_group: tags\n---\n\nRows.\n"),
        ("rows/a.md", "---\ntitle: Missing row\ndate: 2026-05-03\n---\n\nA.\n"),
        ("rows/b.md", "---\ntitle: Shared row\ndate: 2026-05-02\nstage: Wanted\ntags: [B, b, 'A & <D>']\n---\n\nB.\n"),
        ("rows/c.md", "---\ntitle: Older row\ndate: 2026-05-01\nstage: Held\ntags: [B]\n---\n\nC.\n"),
    ]);
    let grid = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(grid.contains("<h2>Wanted, in print</h2>"), "{grid}");
    assert!(!grid.contains("<h2>Held</h2>"));
    let list = fs::read_to_string(out.join("rows/index.html")).unwrap();
    let first = list.split_once("<h2>B</h2>").unwrap().1;
    let (b, a) = first.split_once("<h2>A &amp; &lt;D&gt;</h2>").unwrap();
    assert_eq!(b.matches("Shared row").count(), 1);
    assert!(b.contains("Older row"));
    assert!(a.find("Shared row").unwrap() < a.find("Missing row").unwrap());

    let path = guard.0.join("rows/b.md");
    let changed = fs::read_to_string(&path).unwrap().replace("stage: Wanted", "stage: Held");
    fs::write(&path, changed).unwrap();
    crate::site::build_sync(&guard.0.to_string_lossy(), moss_build::build::BuildTrigger::ContentOnly(vec![path])).unwrap();
    let grid = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(grid.contains("<h2>Held</h2>") && !grid.contains("Wanted, in print"), "{grid}");
}
