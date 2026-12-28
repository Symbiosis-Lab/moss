//! A name only a draft gives (its tag, its author, its folder) is the
//! draft's: no published file carries it.

use crate::site;

use moss_build::build::manifest::change_set::PublishedSnapshot;
use moss_build::build::manifest::published_record;
use moss_build::build::scan::article_map::ArticleMap;
use moss_build::build::terms::list_vault_terms_in;
use moss_build::moss_paths::MossPaths;
use moss_build::system::build_records::records;
use site::Site;

const CONFIG: &str = "[site]\nname = \"Hall\"\nurl = \"https://hall.example\"\nsearch = true\npublish_source = true\n";

/// Every published file whose path or bytes carry `name`.
fn published_with(site: &Site, name: &str) -> Vec<String> {
    let sealed = site::build_sealed(&site.root);
    let out = MossPaths::new(&site.root).current_ptr();
    let mut hits: Vec<String> = sealed.files().keys()
        .filter(|path| {
            let bytes = std::fs::read(out.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
            let mut plain = Vec::new();
            let unpacked = std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut plain).is_ok();
            let text = if unpacked { plain } else { bytes };
            path.contains(name) || text.windows(name.len()).any(|w| w == name.as_bytes())
        })
        .cloned()
        .collect();
    hits.sort();
    hits
}

fn hall() -> Site {
    Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "# Home\n"),
        ("zh/index.md", "---\nlang: zh\n---\n\n# Home\n"),
        ("open.md", "---\ntags: [qzshared]\nauthor: Qzopen\n---\n\n# Open\n"),
        ("hidden.md", "---\ndraft: true\ntags: [qzshared, qzsecret]\nauthor: Qzghost\n---\n\n# Hidden\n"),
        ("zh/hidden.md", "---\ndraft: true\nlang: zh\ntags: [qzsecret]\n---\n\n# Hidden\n"),
    ])
}

#[test]
fn a_tag_or_author_only_drafts_name_is_in_no_published_file() {
    let site = hall();
    for name in ["qzsecret", "Qzghost", "qzghost"] {
        assert_eq!(published_with(&site, name), Vec::<String>::new(), "{name}");
    }
    for page in ["tags/qzshared/index.html", "authors/qzopen/index.html"] {
        assert!(site::build_sealed(&site.root).files().contains_key(page), "{page} has a published page and must stay");
    }
}

/// A site published while drafts still gave their names a page.
#[test]
fn the_page_of_a_name_only_a_draft_gives_leaves_a_published_site_without_a_refusal() {
    let site = Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "# Home\n"),
        ("open.md", "---\ntags: [qzshared, qzsecret]\n---\n\n# Open\n"),
    ]);
    let first = site::build_sealed(&site.root);
    assert!(first.files().contains_key("tags/qzsecret/index.html"));
    let last = PublishedSnapshot::from_sealed(&first, "moss:example-hall", "2026-11-01T00:00:00+00:00".into());
    published_record::save(&MossPaths::new(&site.root), &last).unwrap();
    site.write("open.md", "---\ntags: [qzshared]\n---\n\n# Open\n");
    site.write("hidden.md", "---\ndraft: true\ntags: [qzsecret]\n---\n\n# Hidden\n");
    site.rebuild();
    let refused: Vec<String> = records().pending_removals(&site.root.to_string_lossy()).into_iter().map(|r| format!("{r:?}")).collect();
    assert_eq!(refused, Vec::<String>::new());
    assert!(!site::build_sealed(&site.root).files().contains_key("tags/qzsecret/index.html"));
}

#[test]
fn a_draft_that_stands_for_a_tag_does_not_put_its_name_on_the_site() {
    let site = Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "# Home\n"),
        ("about-it.md", "---\ndraft: true\ntag_page: qzclaimed\n---\n\n# About\n"),
        ("about-open.md", "---\ndraft: true\ntag_page: qzused\n---\n\n# Used\n"),
        ("open.md", "---\ntags: [qzused]\n---\n\n# Open\n"),
    ]);
    assert_eq!(published_with(&site, "qzclaimed"), Vec::<String>::new());
    let page = std::fs::read_to_string(MossPaths::new(&site.root).current_ptr().join("tags/qzused/index.html")).unwrap();
    assert!(page.contains("/open/") && !page.contains("about-open"), "a tag a published page carries keeps its own page: {page}");
}

/// The editor completes tags and authors while a draft is being written.
#[test]
fn a_name_only_drafts_give_is_still_suggested_in_the_editor() {
    let site = hall();
    site::build_sealed(&site.root);
    let map = ArticleMap::load(&site.root.join(".moss")).expect("the build writes the article map");
    let terms = list_vault_terms_in(&map);
    assert_eq!(terms.kinds["tags"].names, ["qzsecret", "qzshared"]);
    assert_eq!(terms.kinds["authors"].names, ["Qzghost", "Qzopen"]);
}

#[test]
fn a_folder_holding_only_drafts_is_in_no_published_file() {
    let site = Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "# Home\n"),
        ("open.md", "# Open\n"),
        ("qzplans/deep/one.md", "---\ndraft: true\n---\n\n# One\n"),
        ("moved.md", "---\ndraft: true\nurl: /qzaddress/moved/\n---\n\n# Moved\n"),
        ("qzmixed/draft.md", "---\ndraft: true\n---\n\n# Draft\n"),
        ("qzmixed/quiet.md", "---\nsearch_engines: false\n---\n\n# Quiet\n"),
    ]);
    for name in ["qzplans", "qzaddress"] {
        assert_eq!(published_with(&site, name), Vec::<String>::new(), "{name}");
    }
    assert!(!site::build_sealed(&site.root).files().contains_key("qzmixed/index.html"), "a draft gives a folder of unlisted pages no page");
    let preview = MossPaths::new(&site.root).current_ptr();
    for draft in ["qzplans/deep/one/index.html", "qzaddress/moved/index.html"] {
        let page = std::fs::read_to_string(preview.join(draft)).unwrap();
        for folder in ["/qzplans/\"", "/qzplans/deep/\"", "/qzaddress/\""] {
            assert!(!page.contains(folder), "{draft} links to a folder with no page: {page}");
        }
    }
}

#[test]
fn a_folder_of_drafts_keeps_its_page_when_it_has_something_published_to_list() {
    let site = Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "# Home\n"),
        ("open.md", "---\nalso_in: [crossed/inner]\n---\n\n# Open\n"),
        ("crossed/inner/draft.md", "---\ndraft: true\n---\n\n# Qzone\n"),
        ("deeper/draft.md", "---\ndraft: true\n---\n\n# Qztwo\n"),
        ("deeper/below/page.md", "# Page\n"),
        ("rows/draft.md", "---\ndraft: true\n---\n\n# Qzthree\n"),
        ("rows/link.md", "---\ntitle: Link\npartial: true\nlisted: true\nexternal_url: https://example.org/link\n---\n"),
    ]);
    let sealed = site::build_sealed(&site.root);
    for page in ["crossed/index.html", "crossed/inner/index.html", "deeper/index.html", "rows/index.html"] {
        assert!(sealed.files().contains_key(page), "{page}");
    }
    let page = std::fs::read_to_string(MossPaths::new(&site.root).current_ptr().join("crossed/inner/index.html")).unwrap();
    assert!(page.contains("/open/"), "{page}");
}

/// A site published while a folder of drafts still had a page.
#[test]
fn the_page_of_a_folder_left_with_only_drafts_goes_without_a_refusal() {
    let site = Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "# Home\n"),
        ("qzplans/one.md", "# One\n"),
        ("qzplans/two.md", "---\ndraft: true\n---\n\n# Two\n"),
    ]);
    let first = site::build_sealed(&site.root);
    assert!(first.files().contains_key("qzplans/index.html"));
    let last = PublishedSnapshot::from_sealed(&first, "moss:example-hall", "2026-11-01T00:00:00+00:00".into());
    published_record::save(&MossPaths::new(&site.root), &last).unwrap();
    std::fs::remove_file(site.root.join("qzplans/one.md")).unwrap();
    site.rebuild();
    let refused: Vec<String> = records().pending_removals(&site.root.to_string_lossy()).into_iter().map(|r| format!("{r:?}")).collect();
    assert!(!refused.iter().any(|r| r.contains("qzplans/index.html") || r.contains("\"qzplans/\"")), "{refused:?}");
    assert_eq!(published_with(&site, "qzplans"), Vec::<String>::new());
}

/// The preview's answer at each address, from the folder's last build.
fn previewed(site: &Site, addresses: &[&str]) -> Vec<String> {
    let _turn = site::turn();
    use moss_build::ops::serve::{start_server, ServeConfig};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cell = moss_build::moss_paths::Served::initial(&MossPaths::new(&site.root)).into_cell();
    let (port, _, stop) = rt.block_on(start_server(ServeConfig::new(cell, 61500))).unwrap();
    let pages = addresses.iter().map(|address| {
        match ureq::get(&format!("http://localhost:{port}{address}")).call() {
            Err(ureq::Error::Status(404, page)) => page.into_string().unwrap(),
            other => panic!("{address} should be a 404: {other:?}"),
        }
    }).collect();
    let _ = stop.send(());
    pages
}

#[test]
fn the_preview_says_a_folder_has_no_published_page_instead_of_404() {
    let site = Site::new(&[
        (".moss/config.toml", CONFIG),
        ("index.md", "# Home\n"),
        ("Field Plans/Deep/one.md", "---\ndraft: true\n---\n\n# One\n"),
        ("moved.md", "---\ndraft: true\nurl: /elsewhere/moved/\n---\n\n# Moved\n"),
        ("mixed/draft.md", "---\ndraft: true\n---\n\n# Draft\n"),
        ("mixed/quiet.md", "---\nsearch_engines: false\n---\n\n# Quiet\n"),
    ]);
    std::fs::create_dir_all(site.root.join("Empty")).unwrap();
    site::build_sealed(&site.root);

    let folders = [("/field-plans/", "Field Plans"), ("/field-plans/deep/", "Deep"), ("/empty/", "Empty")];
    for ((address, name), page) in folders.iter().zip(previewed(&site, &folders.map(|(address, _)| address))) {
        assert!(page.contains(&format!("<p>No page in “{name}” is published.</p>")), "{address}: {page}");
        assert!(!page.contains("<h1>404</h1>"), "{address}: {page}");
        assert!(page.contains(r#"<meta name="moss-not-found" content="1">"#), "{address}: a rename retries on this");
    }
    // No such folder, an address only a draft's `url:` gives, a folder with a published page.
    let others = ["/nowhere/", "/elsewhere/", "/mixed/"];
    for (address, page) in others.iter().zip(previewed(&site, &others)) {
        assert!(page.contains(&format!("<h1>404</h1><p>{address}</p>")), "{address}: {page}");
    }
}
