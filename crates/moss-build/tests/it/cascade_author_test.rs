//! A folder's `cascade: { author: … }` gives every page beneath it the author a
//! page would get from its own `author:`: a byline naming them links to their
//! author page, they are listed there, and a page's own `author:` still wins.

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

/// A fresh site in a temp folder, built once. Returns the guard and the staging directory.
fn build_site(name: &str, files: &[(&str, &str)]) -> (Cleanup, PathBuf) {
    let tmp = std::env::temp_dir().join(format!("moss_cascade_author_{name}_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let cleanup = Cleanup(tmp.clone());
    for (rel, body) in files {
        write(&tmp, rel, body);
    }
    let result = crate::site::build_full(&tmp.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    (cleanup, MossPaths::new(&tmp).staging_dir())
}

const CONFIG: &str = "schema_version = 6\n\n[site]\nlang = \"en\"\n";

const CASCADED: &[(&str, &str)] = &[
    (".moss/config.toml", CONFIG),
    ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
    ("prints/index.md", "---\ntitle: Prints\ncascade:\n  author: \"Ada Example\"\n---\n\nA series.\n"),
    ("prints/one.md", "---\ntitle: Print One\nbyline: \"Photographs by Ada Example\"\n---\n\nFirst.\n"),
    ("prints/two.md", "---\ntitle: Print Two\nauthor: \"Ben Sample\"\nbyline: \"Photographs by Ben Sample\"\n---\n\nSecond.\n"),
];

#[test]
fn a_cascaded_author_links_the_byline_and_lists_the_page_on_its_author_page() {
    let (_guard, out) = build_site("cascaded", CASCADED);

    let page = fs::read_to_string(out.join("prints/one/index.html")).expect("the child page is built");
    assert!(page.contains("href=\"/authors/ada-example/\""), "the byline names the cascaded author as a link:\n{page}");

    let term = fs::read_to_string(out.join("authors/ada-example/index.html")).expect("the cascaded author has a term page");
    assert!(term.contains("Print One"), "the term page lists the child:\n{term}");
    assert!(!term.contains("Print Two"), "a page with its own author is not listed under the cascade:\n{term}");
}

#[test]
fn a_page_with_its_own_author_keeps_it() {
    let (_guard, out) = build_site("own", CASCADED);

    let page = fs::read_to_string(out.join("prints/two/index.html")).expect("the child page is built");
    assert!(page.contains("href=\"/authors/ben-sample/\""), "{page}");
    assert!(!page.contains("/authors/ada-example/"), "the page's own author replaces the cascaded one:\n{page}");

    let ben = fs::read_to_string(out.join("authors/ben-sample/index.html")).expect("the own author has a term page");
    assert!(ben.contains("Print Two"), "{ben}");
}

#[test]
fn a_cascaded_author_renders_as_a_written_one_does() {
    let written = [
        (".moss/config.toml", CONFIG),
        ("index.md", "---\ntitle: Home\n---\n\nHi.\n"),
        ("prints/index.md", "---\ntitle: Prints\n---\n\nA series.\n"),
        ("prints/one.md", "---\ntitle: Print One\nauthor: \"Ada Example\"\nbyline: \"Photographs by Ada Example\"\n---\n\nFirst.\n"),
        ("prints/two.md", "---\ntitle: Print Two\nauthor: \"Ben Sample\"\nbyline: \"Photographs by Ben Sample\"\n---\n\nSecond.\n"),
    ];
    let (_g1, cascaded_out) = build_site("equiv_cascaded", CASCADED);
    let (_g2, written_out) = build_site("equiv_written", &written);
    let a = fs::read_to_string(cascaded_out.join("prints/one/index.html")).unwrap();
    let b = fs::read_to_string(written_out.join("prints/one/index.html")).unwrap();
    assert_eq!(a, b, "a cascaded author must produce the page a written one does");
}

#[test]
fn a_page_that_writes_a_blank_author_keeps_no_cascaded_author() {
    let mut files = CASCADED.to_vec();
    files.push(("prints/three.md", "---\ntitle: Print Three\nauthor: \"\"\nbyline: \"Photographs by Ada Example\"\n---\n\nThird.\n"));
    let (_guard, out) = build_site("blank", &files);

    let page = fs::read_to_string(out.join("prints/three/index.html")).expect("the child page is built");
    assert!(!page.contains("/authors/ada-example/"), "a blank author: written on the page takes no cascaded author:\n{page}");

    let term = fs::read_to_string(out.join("authors/ada-example/index.html")).expect("the cascaded author has a term page");
    assert!(!term.contains("Print Three"), "{term}");
}

#[test]
fn editing_the_author_claim_updates_an_unchanged_article_without_a_byline() {
    use crate::site::Site;
    use moss_build::build::BuildTrigger;

    let site = Site::new(&[
        ("index.md", "Home."),
        ("news/report.md", "---\ntitle: Report\ndate: 2026-01-02\nauthor: Ada Example\n---\n\nA report."),
        ("people/ada.md", "---\ntitle: Ada Example\nauthor_page: true\n---\n\nBio."),
    ]);

    let author = || {
        let html = site.html("news/report/index.html");
        html.split(r#"<script type="application/ld+json">"#).skip(1)
            .filter_map(|block| serde_json::from_str::<serde_json::Value>(block.split_once("</script>")?.0).ok())
            .find(|value| value["@type"] == "Article")
            .expect("missing Article JSON-LD")["author"].clone()
    };
    assert_eq!(author(), serde_json::json!({ "name": "Ada Example", "url": "/people/ada/" }));

    site.write("people/ada.md", "---\ntitle: Ada Example\n---\n\nBio.");
    crate::site::build_sync(&site.root.to_string_lossy(), BuildTrigger::ContentOnly(vec![site.root.join("people/ada.md")])).unwrap();

    assert!(site.output("authors/ada-example/index.html").is_file());
    assert_eq!(author(), serde_json::json!({ "name": "Ada Example", "url": "/authors/ada-example/" }));
}
