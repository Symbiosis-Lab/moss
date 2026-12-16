use std::collections::HashMap;

use super::{site_pages, PageFacts};
use crate::page::SiteBundle;
use crate::resolve::embeds::derived::{DerivedFacts, DerivedRecord};

fn pages(texts: &[(&str, &str)], other_files: &[&str], bundle: SiteBundle) -> Vec<PageFacts> {
    let texts: HashMap<String, String> = texts.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
    let mut files: Vec<String> = texts.keys().cloned().chain(other_files.iter().map(|f| f.to_string())).collect();
    files.sort();
    site_pages(&texts, &SiteBundle { files, lang: "en".into(), ..bundle }, "site").pages
}

fn label_of<'a>(pages: &'a [PageFacts], url: &str) -> &'a str {
    &pages.iter().find(|p| p.url_path == url).unwrap_or_else(|| panic!("no page at {url}")).label
}

fn report_bundle(fragments: &[&str]) -> SiteBundle {
    SiteBundle {
        derivable: [("pdf".to_string(), vec!["text".to_string(), "summary".to_string()])].into(),
        derived: [("report.pdf".to_string(), DerivedRecord {
            fragments: fragments.iter().map(|f| f.to_string()).collect(),
            facts: DerivedFacts { title: Some("Annual report".into()), date: Some("2020-06-09".into()), ..Default::default() },
        })].into(),
        ..Default::default()
    }
}

#[test]
fn inferred_title_and_date_come_from_an_embed_the_page_still_has() {
    let page = "---\ninferred: [title, date]\n---\n\n![[report.pdf#text]]\n";
    let got = pages(&[("notes.md", page)], &["report.pdf"], report_bundle(&["text"]));
    assert_eq!(label_of(&got, "notes/index.html"), "Annual report");
    assert_eq!(got[0].date.as_deref(), Some("2020-06-09"));

    let removed = pages(&[("notes.md", "---\ninferred: [title, date]\n---\n\nNo embed.\n")], &["report.pdf"], report_bundle(&["text"]));
    assert_ne!(label_of(&removed, "notes/index.html"), "Annual report");
    assert_eq!(removed[0].date, None);
}

#[test]
fn a_fragment_the_derivation_did_not_produce_gives_no_facts() {
    let page = "---\ninferred: [title]\n---\n\n![[report.pdf#summary]]\n";
    let got = pages(&[("notes.md", page)], &["report.pdf"], report_bundle(&["text"]));
    assert_ne!(label_of(&got, "notes/index.html"), "Annual report");
}

#[test]
fn a_page_s_own_title_wins_over_an_inferred_one() {
    let page = "---\ntitle: Mine\ninferred: [title]\n---\n\n![[report.pdf#text]]\n";
    let got = pages(&[("notes.md", page)], &["report.pdf"], report_bundle(&["text"]));
    assert_eq!(label_of(&got, "notes/index.html"), "Mine");
}

#[test]
fn an_untitled_post_is_labelled_from_its_cleaned_body() {
    let got = pages(&[("2024-01-02.md", "%%draft note%% Walked {++to the++} river today.\n")], &[], SiteBundle::default());
    assert_eq!(got.len(), 1);
    assert!(!got[0].label.contains("draft note"), "{}", got[0].label);
    assert!(got[0].label.contains("to the river"), "{}", got[0].label);
}

#[test]
fn card_and_label_use_the_projected_access_instead_of_raw_page_facts() {
    let got = pages(&[
        ("notes/index.md", "---\ncascade: {access: paid}\n---\nA public folder home."),
        ("notes/2024-01-02.md", "Public excerpt.\n<!--members-only-->\nExample members text."),
        ("notes/denied.md", "---\ntitle: Example private title\ndescription: Example private description\ncover: illustration.jpg\naccess: null\n---\nExample denied preview."),
        ("notes/open.md", "---\nmembers: public\n---\nAn explicit public override."),
    ], &["notes/illustration.jpg"], SiteBundle::default());
    let page = |url| got.iter().find(|page| page.url_path == url).unwrap();
    let inherited = page("notes/2024-01-02/index.html");
    assert!(inherited.label.contains("Public excerpt"), "{}", inherited.label);
    assert!(!inherited.label.contains("members text"));
    assert!(!inherited.card.text.as_deref().unwrap_or_default().contains("members text"));
    let denied = page("notes/denied/index.html");
    assert!(!denied.label.contains("Example"));
    assert!(!denied.card.text.as_deref().unwrap_or_default().contains("Example"));
    assert!(denied.card.cover.is_none());
    assert!(page("notes/open/index.html").card.text.as_deref().unwrap_or_default().contains("explicit public override"));
}

#[test]
fn an_untitled_post_label_reads_math_as_the_site_sets_it() {
    let body = [("2024-01-02.md", "Costs $[^a]$ here.\n\n[^a]: Note.\n")];
    let on = pages(&body, &[], SiteBundle::default());
    let off = pages(&body, &[], SiteBundle { math: Some(false), ..Default::default() });
    assert_ne!(on[0].label, off[0].label);
}

#[test]
fn a_folder_with_a_verbatim_index_html_has_no_markdown_home() {
    let got = pages(&[("app/app.md", "# App notes\n")], &["app/index.html"], SiteBundle::default());
    assert!(got.iter().all(|p| p.url_path != "app/index.html"), "{:?}", got.iter().map(|p| &p.url_path).collect::<Vec<_>>());

    let open = pages(&[("app/app.md", "# App notes\n")], &[], SiteBundle::default());
    assert_eq!(open[0].url_path, "app/index.html");
}

fn langs_by_path(texts: &[(&str, &str)], detected: &[(&str, &str, usize)]) -> HashMap<String, crate::i18n::Language> {
    langs_with(texts, detected, false)
}

fn langs_with(texts: &[(&str, &str)], detected: &[(&str, &str, usize)], lang_declared: bool) -> HashMap<String, crate::i18n::Language> {
    let texts: HashMap<String, String> = texts.iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
    let mut files: Vec<String> = texts.keys().cloned().collect();
    files.sort();
    let detected = detected.iter()
        .map(|(p, code, weight)| (p.to_string(), crate::i18n::vote::Detected { lang: Some(code.to_string()), weight: *weight }))
        .collect();
    let site = site_pages(&texts, &SiteBundle { files, lang: "en".into(), lang_declared, detected, ..Default::default() }, "site");
    site.paths.into_iter().zip(site.pages.iter().map(|p| p.lang)).collect()
}

#[test]
fn a_folder_takes_the_language_its_pages_were_detected_in_unless_its_index_declares_one() {
    use crate::i18n::Language;
    let texts = [("notes/a.md", "# A\n"), ("notes/b.md", "# B\n"), ("essays/index.md", "---\nlang: en\n---\n"), ("essays/a.md", "# A\n")];
    let detected = [("notes/a.md", "zh-hant", 40), ("notes/b.md", "zh-hant", 40), ("essays/a.md", "zh-hant", 400)];
    let got = langs_by_path(&texts, &detected);
    assert_eq!(got["notes/a.md"], Language::ZhHant);
    assert_eq!(got["essays/a.md"], Language::En);
}

#[test]
fn a_host_with_no_detector_gets_the_site_language_for_an_undeclared_folder() {
    use crate::i18n::Language;
    let got = langs_by_path(&[("notes/a.md", "# A\n"), ("zh/b.md", "# B\n")], &[]);
    assert_eq!(got["notes/a.md"], Language::En);
    assert_eq!(got["zh/b.md"], Language::ZhHans);
}

#[test]
fn a_declared_site_language_holds_over_the_folder_vote() {
    let texts = [("notes/a.md", "# A\n")];
    let got = langs_with(&texts, &[("notes/a.md", "zh-hant", 400)], true);
    assert_eq!(got["notes/a.md"], crate::i18n::Language::En);
}

#[test]
fn a_markdown_file_named_in_passthrough_is_in_no_page() {
    let texts = [("index.md", "# Home\n"), ("start.md", "# Start\n"), ("notes.md", "# Notes\n")];
    let site = pages(&texts, &[], SiteBundle { passthrough: vec!["start.md".into()], ..Default::default() });
    let mut urls: Vec<&str> = site.iter().map(|p| p.url_path.as_str()).collect();
    urls.sort_unstable();
    assert_eq!(urls, ["index.html", "notes/index.html"]);
}

#[test]
fn a_home_in_any_recognized_language_gets_that_language_s_address() {
    let at: Vec<String> = pages(
        &[("index.md", "Home."), ("index.de.md", "Start."), ("index.fr.md", "Accueil."), ("index.ja.md", "Example.")],
        &[],
        SiteBundle::default(),
    )
    .into_iter()
    .map(|p| p.url_path)
    .collect();
    for url in ["index.html", "de/index.html", "fr/index.html", "ja/index.html"] {
        assert!(at.iter().any(|u| u == url), "{url} is missing from {at:?}");
    }
}

#[test]
fn an_unrecognized_lang_leaves_the_file_name_to_say_the_language() {
    let pages = pages(&[("index.md", "Home."), ("index.fr.md", "---\nlang: french\n---\nAccueil.")], &[], SiteBundle::default());
    let french = pages.iter().find(|p| p.source_path.as_deref() == Some("index.fr.md")).unwrap();
    assert_eq!((french.content_lang.as_str(), french.url_path.as_str()), ("fr", "fr/index.html"));
}
