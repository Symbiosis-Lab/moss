//! A home page named `index.<language>.md` is that language's home, for every
//! language moss recognizes and not only those it has an interface in.

use crate::site::{LoggedSite, Site};
use moss_build::build::manifest::change_set::{LiveEntry, PublishedSnapshot};

/// The address each home is served at, by the description it gives itself:
/// the root's listing quotes the other homes' text.
fn homes(lang: &str, names: &[&str]) -> Vec<String> {
    let bodies: Vec<String> = names.iter().map(|name| format!("---\ntitle: Example\ndescription: home {name}\n---\n\nText.\n")).collect();
    let files: Vec<(&str, &str)> = names.iter().copied().zip(bodies.iter().map(String::as_str)).collect();
    let site = LoggedSite::in_language(lang, "", &files);
    assert!(!site.logged.iter().any(|line| line.contains("both publish to") || line.contains("claim the home slot")), "{:?}", site.logged);
    let pages: Vec<String> = site.served().into_iter().filter(|p| p.ends_with("index.html")).collect();
    names
        .iter()
        .map(|name| {
            let marker = format!(r#"<meta name="description" content="home {name}">"#);
            let at: Vec<&String> = pages.iter().filter(|p| site.html(p).contains(&marker)).collect();
            assert_eq!(at.len(), 1, "{name} is served at {at:?} of {pages:?}");
            at[0].clone()
        })
        .collect()
}

#[test]
fn every_language_home_is_published_under_its_code() {
    assert_eq!(
        homes("en", &["index.md", "index.de.md", "index.fr.md", "index.zh-hans.md", "index.ja.md", "index.pt-br.md"]),
        ["index.html", "de/index.html", "fr/index.html", "zh-hans/index.html", "ja/index.html", "pt-br/index.html"],
    );
}

#[test]
fn an_english_home_on_a_site_in_a_language_without_an_interface_is_its_own_edition() {
    assert_eq!(homes("fr", &["index.md", "index.en.md"]), ["index.html", "en/index.html"]);
}

#[test]
fn a_home_in_another_spelling_of_the_site_language_is_no_edition_of_its_own() {
    let site = Site::in_language("en-US", "", &[("index.md", "Text.\n"), ("index.en.md", "Text.\n")]);
    assert!(!site.served().contains("en/index.html"), "{:?}", site.served());
}

#[test]
fn the_site_language_home_is_named_by_its_own_code_when_the_root_is_in_another() {
    let site = Site::in_language("en-US", "", &[("index.md", "---\nlang: fr\n---\n\nText.\n"), ("index.en.md", "Text.\n")]);
    let served = site.served();
    assert!(served.contains("en/index.html") && !served.contains("en-us/index.html"), "{served:?}");
}

/// A site published while these pages were numbered: their old addresses
/// forward to the language's own.
#[test]
fn a_page_published_at_a_numbered_address_forwards_to_its_language_address() {
    let site = Site::in_language("en", "domain = \"example.org\"\n", &[
        ("index.md", "Text.\n"),
        ("index.fr.md", "---\nuid: home-fr\n---\n\nText.\n"),
        ("about.md", "Text.\n"),
        ("apropos.md", "---\nuid: about-fr\nlang: fr\nurl: /about/\n---\n\nText.\n"),
    ]);
    let was = [("home-fr", "index-2/", "index.fr.md"), ("about-fr", "about-2/", "apropos.md")];
    let snapshot = PublishedSnapshot {
        target: "moss:test".into(),
        published_at: "2026-11-01T00:00:00Z".into(),
        files: was.iter().map(|(_, url, _)| (format!("{url}index.html"), "h".to_string())).collect(),
        source_to_output: was.iter().map(|(_, url, source)| (source.to_string(), format!("{url}index.html"))).collect(),
        triples: Some(was.iter().map(|(uid, url, source)| LiveEntry { uid: uid.to_string(), url: url.to_string(), source_path: source.to_string(), title: "Example".into() }).collect()),
        ..Default::default()
    };
    moss_build::build::manifest::published_record::save(&moss_build::moss_paths::MossPaths::new(&site.root), &snapshot).unwrap();
    site.rebuild();
    for (old, new) in [("index-2/index.html", "/fr/"), ("about-2/index.html", "/fr/about/")] {
        let html = site.html(old);
        assert!(html.contains("http-equiv=\"refresh\"") && html.contains(&format!("url={new}\"")), "{old}: {html}");
    }
    moss_build::deploy::refuse_publish(&site.root.to_string_lossy()).expect("no address is lost");
}
