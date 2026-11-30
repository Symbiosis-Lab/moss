//! Every page needs exactly one top-level heading. A home or folder page whose
//! body has no heading gets its title as a visually hidden `<h1>` when an
//! opening hero stands in for the masthead, and a visible one otherwise; a
//! page that opens with `# Title` already has one and adds none.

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

fn home_html(home_body: &str) -> String {
    let tmp = std::env::temp_dir().join(format!("moss_home_h1_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let _cleanup = Cleanup(tmp.clone());
    write(&tmp, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
    write(&tmp, "index.md", &format!("---\ntitle: Harbor Notes\n---\n\n{home_body}\n"));
    write(&tmp, "posts/first.md", "---\ntitle: First Post\n---\n\nHello.\n");
    let result = crate::site::build_full(&tmp.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    fs::read_to_string(MossPaths::new(&tmp).staging_dir().join("index.html")).unwrap()
}

fn h1s(html: &str) -> Vec<String> {
    let doc = scraper::Html::parse_document(html);
    let sel = scraper::Selector::parse("h1").unwrap();
    doc.select(&sel)
        .map(|e| format!("{}|{}", e.value().attr("class").unwrap_or(""), e.text().collect::<String>()))
        .collect()
}

#[test]
fn home_without_a_body_heading_gets_a_visually_hidden_h1() {
    let html = home_html("Welcome to the harbor.");
    assert_eq!(h1s(&html), vec!["moss-folder-title visually-hidden|Harbor Notes"], "{html}");
}

#[test]
fn home_opening_with_its_own_h1_adds_none() {
    let html = home_html("# Welcome\n\nHello.");
    assert_eq!(h1s(&html), vec!["|Welcome"], "{html}");
}

#[test]
fn home_whose_hero_draws_a_heading_adds_none() {
    let html = home_html(":::hero\n# Overlay Title\n:::\n\nHello.");
    assert!(!html.contains("moss-folder-title"), "{html}");
    assert_eq!(h1s(&html).len(), 1, "{html}");
}

#[test]
fn home_opening_with_an_image_then_its_own_h1_adds_none() {
    let html = home_html("![cover](cover.jpg)\n\n# Welcome\n\nHello.");
    assert_eq!(h1s(&html), vec!["|Welcome"], "{html}");
}

#[test]
fn home_whose_first_heading_is_an_h2_still_gets_the_hidden_h1() {
    let html = home_html("## Latest\n\nHello.");
    assert_eq!(h1s(&html), vec!["moss-folder-title visually-hidden|Harbor Notes"], "{html}");
}

#[test]
fn home_whose_hero_holds_only_an_image_and_a_link_gets_a_visually_hidden_h1() {
    let html = home_html(":::hero\n![cover](cover.jpg)\n\n[Read the posts](/posts/first/)\n:::\n\nHello.");
    assert_eq!(h1s(&html), vec!["moss-folder-title visually-hidden|Harbor Notes"], "{html}");
}

#[test]
fn page_saved_with_a_byte_order_mark_keeps_its_own_h1() {
    let tmp = std::env::temp_dir().join(format!("moss_bom_h1_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let _cleanup = Cleanup(tmp.clone());
    write(&tmp, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
    write(&tmp, "index.md", "---\ntitle: Harbor Notes\n---\n\nWelcome.\n");
    write(&tmp, "posts/note.md", "\u{feff}# A heading\n\nSaved by a Windows tool.\n");
    write(&tmp, "posts/host.md", "---\ntitle: Host\n---\n\n![[note]]\n\n![[note#A heading]]\n");
    let result = crate::site::build_full(&tmp.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    let staging = MossPaths::new(&tmp).staging_dir().join("posts");
    let html = fs::read_to_string(staging.join("note/index.html")).unwrap();
    assert!(!html.contains('\u{feff}'), "{html}");
    assert_eq!(h1s(&html).iter().filter(|h| h.ends_with("|A heading")).count(), 1, "{html}");
    let host = fs::read_to_string(staging.join("host/index.html")).unwrap();
    assert!(!host.contains('\u{feff}'), "an embed carried the mark: {host}");
    // Both embeds, the whole note and its `#A heading` section, find the text.
    let main = &host[host.find("<main").unwrap()..host.find("</main>").unwrap()];
    assert_eq!(main.matches("Saved by a Windows tool.").count(), 2, "{main}");
}

fn folder_page_html(folder_note_body: &str) -> String {
    let tmp = std::env::temp_dir().join(format!("moss_folder_h1_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let _cleanup = Cleanup(tmp.clone());
    write(&tmp, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
    write(&tmp, "index.md", "---\ntitle: Harbor Notes\n---\n\nWelcome.\n");
    write(&tmp, "notes/Notes.md", &format!("---\ntitle: Field Notes\n---\n\n{folder_note_body}\n"));
    write(&tmp, "notes/first.md", "---\ntitle: First\n---\n\nHello.\n");
    let result = crate::site::build_full(&tmp.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    fs::read_to_string(MossPaths::new(&tmp).staging_dir().join("notes/index.html")).unwrap()
}

#[test]
fn folder_page_whose_hero_holds_only_a_link_gets_a_visually_hidden_h1() {
    let html = folder_page_html(":::hero {image=cover.jpg}\nA link\n:::");
    assert_eq!(h1s(&html), vec!["moss-folder-title visually-hidden|Field Notes"], "{html}");
}

#[test]
fn plain_folder_page_without_a_heading_keeps_its_visible_title() {
    let html = folder_page_html("Some notes about the harbor.");
    assert_eq!(h1s(&html), vec!["moss-folder-title|Field Notes"], "{html}");
}

fn article_html(article_body: &str, nav: bool) -> String {
    let tmp = std::env::temp_dir().join(format!("moss_article_h1_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let _cleanup = Cleanup(tmp.clone());
    write(&tmp, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
    write(&tmp, "index.md", "---\ntitle: Harbor Notes\n---\n\nWelcome.\n");
    let nav_line = if nav { "nav: true\n" } else { "" };
    write(&tmp, "posts/story.md", &format!("---\ntitle: The Story\n{nav_line}---\n\n{article_body}\n"));
    write(&tmp, "posts/other.md", "---\ntitle: Other\n---\n\nHello.\n");
    let result = crate::site::build_full(&tmp.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    fs::read_to_string(MossPaths::new(&tmp).staging_dir().join("posts/story/index.html")).unwrap()
}

#[test]
fn article_whose_hero_holds_only_an_image_and_a_link_gets_a_visually_hidden_h1() {
    let html = article_html(":::hero {image=cover.jpg}\n[A link](/posts/other/)\n:::\n\nHello.", false);
    assert_eq!(h1s(&html), vec!["moss-article-title visually-hidden|The Story"], "{html}");
}

#[test]
fn plain_article_keeps_its_visible_title() {
    let html = article_html("Hello.", false);
    assert_eq!(h1s(&html), vec!["moss-article-title|The Story"], "{html}");
}

#[test]
fn article_whose_hero_draws_a_heading_adds_none() {
    let html = article_html(":::hero\n# Overlay\n:::\n\nHello.", false);
    assert!(!html.contains("moss-article-title"), "{html}");
    assert_eq!(h1s(&html).len(), 1, "{html}");
}

#[test]
fn nav_article_whose_hero_holds_only_a_link_gets_a_visually_hidden_h1() {
    let html = article_html(":::hero {image=cover.jpg}\n[A link](/posts/other/)\n:::\n\nHello.", true);
    assert_eq!(h1s(&html), vec!["moss-article-title visually-hidden|The Story"], "{html}");
}

/// Every built page's h1s when `colophon.md` is both a page and the footer.
fn h1s_with_a_footer_page(colophon: &str) -> Vec<(&'static str, Vec<String>)> {
    let tmp = std::env::temp_dir().join(format!("moss_footer_h1_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&tmp).unwrap();
    let _cleanup = Cleanup(tmp.clone());
    write(&tmp, ".moss/config.toml", "schema_version = 6\n\n[site]\nlang = \"en\"\n");
    write(&tmp, "index.md", "---\ntitle: Harbor Notes\n---\n\nWelcome.\n");
    write(&tmp, "posts/first.md", "---\ntitle: First Post\n---\n\nHello.\n");
    write(&tmp, "colophon.md", colophon);
    let result = crate::site::build_full(&tmp.to_string_lossy());
    assert!(result.is_ok(), "build failed: {result:?}");
    let staging = MossPaths::new(&tmp).staging_dir();
    ["index.html", "posts/first/index.html", "colophon/index.html"]
        .into_iter()
        .map(|page| (page, h1s(&fs::read_to_string(staging.join(page)).unwrap())))
        .collect()
}

#[test]
fn a_footer_page_adds_no_h1_to_any_page() {
    let fill = "Kept by the harbor office.\n\n## Visit\n\nThe quay.\n";
    for colophon in [
        format!("---\ntitle: Colophon\nslot: footer-left\n---\n\n{fill}"),
        format!("---\nslot: footer-left\n---\n\n# Colophon\n\n{fill}"),
    ] {
        for (page, h1s) in h1s_with_a_footer_page(&colophon) {
            assert_eq!(h1s.len(), 1, "{page} from {colophon:?}: {h1s:?}");
        }
    }
}
