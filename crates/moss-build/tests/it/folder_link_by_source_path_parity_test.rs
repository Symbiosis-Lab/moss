//! A link to a folder whose home sets `url:` resolves the same way in the
//! built page and in the editor, whichever way the author names the folder.
//! The build is run for real and its output read, so the editor's verdict is
//! held against what the page actually links to.

use crate::site::Site;
use moss_build::editor::resolve::reference_resolver::{resolve_references_batch, RefTarget};
use moss_build::editor::resolve::asset_resolver::EditorScope;
use moss_core::resolve::reference::ReferenceKind;

#[test]
fn editor_and_build_agree_on_a_link_to_a_url_override_folder() {
    let page = |title: &str, url: Option<&str>| match url {
        Some(u) => format!("---\ntitle: {title}\nurl: {u}\n---\n\nText.\n"),
        None => format!("---\ntitle: {title}\n---\n\nText.\n"),
    };
    let site = Site::new(&[
        ("index.md", "---\ntitle: Home\n---\n\n\
            [a](/年鑑/) [b](年鑑/) [c](年鑑) [[年鑑]]\n\n\
            [d](/awards-src/film-src/) [e](awards-src/film-src/) [f](awards-src/film-src) [[awards-src/film-src]]\n\n\
            [g](/annals/) [h](/awards-src/film/) [i](/nope/) [[nope]]\n"),
        ("年鑑/年鑑.md", &page("Annals", Some("annals"))),
        ("年鑑/b.md", &page("B", None)),
        ("awards-src/film-src/film-src.md", &page("Film", Some("film"))),
        ("awards-src/film-src/a.md", &page("A", None)),
    ]);
    let html = site.html("index.html");
    let served = site.served();
    assert!(served.contains("annals/index.html") && served.contains("awards-src/film/index.html"), "{served:?}");
    assert!(!served.contains("年鑑/index.html") && !served.contains("awards-src/film-src/index.html"));

    // (how the author wrote it, link text the build gets, the build links a served page)
    let rows: &[(&str, &str, bool)] = &[
        ("/年鑑/", "a", false), ("年鑑/", "b", true), ("年鑑", "c", true), ("年鑑", "年鑑", true),
        ("/awards-src/film-src/", "d", false), ("awards-src/film-src/", "e", true), ("awards-src/film-src", "f", true),
        ("awards-src/film-src", "awards-src/film-src", true),
        ("/annals/", "g", true), ("/awards-src/film/", "h", true), ("/nope/", "i", false), ("nope", "nope", false),
    ];
    let root = std::fs::canonicalize(&site.root).unwrap();
    for (target, label, linked) in rows {
        let anchor = format!(">{label}</a>");
        let is_wiki = target == label;
        let out = resolve_references_batch(&[RefTarget { is_wiki, text: target.to_string(), is_embed: false }], "index.md", &root, EditorScope::Site);
        if is_wiki && !linked {
            assert!(html.contains(&format!(" {label}</p>")) && !html.contains(&anchor), "missing note must remain plain text");
            assert_eq!(out[0].kind, ReferenceKind::NotFound);
            continue;
        }
        let at = html.find(&anchor).unwrap_or_else(|| panic!("no link {label}: {html}"));
        let href = html[..at].rsplit("href=\"").next().unwrap().split('"').next().unwrap();
        // The page is the site root, so a relative href reads like a root one.
        let dead = !served.contains(&format!("{}/index.html", href.trim_matches('/')));
        let is_link = matches!(out[0].kind, ReferenceKind::Link { .. });
        assert_eq!(!dead, *linked, "build, `{target}` -> {href}");
        assert_eq!(is_link, *linked, "editor, `{target}`: {:?}", out[0].kind);
    }
}
