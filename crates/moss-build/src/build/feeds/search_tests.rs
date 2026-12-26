use super::*;
use std::path::Path;

fn segment(html: &str) -> String {
    segment_html(words().expect("the segmenter pack loads"), html).expect("rewrite should succeed").unwrap_or_else(|| html.to_string())
}

/// The segmenter pack splits Han text exactly where ICU's compiled-in data
/// did (offsets recorded from it), so moving the data into a pack changes no
/// site's search index.
#[test]
fn the_pack_breaks_han_text_where_the_compiled_in_data_did() {
    let cases: [(&str, &[usize]); 4] = [
        ("這是一段用繁體中文寫成的文字", &[0, 6, 12, 15, 21, 27, 33, 36, 42]),
        ("我们在花园里种了很多植物", &[0, 6, 9, 15, 18, 21, 24, 30, 36]),
        ("東京都立図書館", &[0, 6, 12, 21]),
        ("青苔讓網站回到資料夾裡", &[0, 6, 9, 15, 21, 27, 30, 33]),
    ];
    let words = words().expect("the segmenter pack loads");
    for (run, expected) in cases {
        assert_eq!(words.segment_str(run).collect::<Vec<_>>(), expected, "{run}");
    }
}

/// The byte check turns away every Latin page without decoding it, and lets
/// through both ends of every Han range.
#[test]
fn latin_text_is_turned_away_by_its_bytes_and_no_han_is() {
    assert!(!may_hold_han("Plain “quoted” words — café, naïve… €5 ™ → ✓".repeat(500).as_bytes()));
    for c in ['\u{3400}', '\u{4DBF}', '\u{4E00}', '\u{9FFF}', '\u{F900}', '\u{FAFF}', '\u{20000}', '\u{2A6DF}', '\u{2A700}', '\u{2EBEF}', '\u{2F800}', '\u{2FA1F}'] {
        assert!(is_han(c) && holds_han(&format!("{}{c}", "a".repeat(5000))), "{c:?}");
    }
    assert!(!holds_han("かな 한국어 🙂"));
}

/// Latin text must survive byte-for-byte: the segmentation pass is a no-op
/// for every language Pagefind already handles.
#[test]
fn latin_html_is_unchanged() {
    let html = "<html lang=\"en\"><body><h1 class=\"t\">Hello</h1>\
                    <p>The quick brown fox &amp; the lazy dog.</p>\
                    <a href=\"/posts/a-b/\">link</a></body></html>";
    assert_eq!(segment(html), html);
}

/// Han runs become space-joined words; the source has no spaces at all.
#[test]
fn chinese_prose_is_split_into_words() {
    let out = segment("<p>这是一段简单的测试文本</p>");
    assert!(
        out.starts_with("<p>") && out.ends_with("</p>"),
        "markup changed: {}",
        out
    );
    let text = out.trim_start_matches("<p>").trim_end_matches("</p>");
    let words: Vec<&str> = text.split(' ').collect();
    assert!(words.len() > 3, "expected several words, got {:?}", words);
    assert_eq!(
        words.concat(),
        "这是一段简单的测试文本",
        "characters were lost"
    );
}

/// Attributes are not text nodes and must never be segmented — a slug or a
/// query string with Han in it has to survive intact.
#[test]
fn attributes_are_never_segmented() {
    let out = segment("<a href=\"/文章/标题/\" data-id=\"文章\">文章</a>");
    assert!(
        out.contains("href=\"/文章/标题/\""),
        "href was rewritten: {}",
        out
    );
    assert!(
        out.contains("data-id=\"文章\""),
        "data attr was rewritten: {}",
        out
    );
}

/// Code and script bodies are markup-adjacent: spaces inserted there would
/// corrupt what the reader copies out.
#[test]
fn code_script_style_and_pre_are_left_alone() {
    let html = "<pre><code>let 变量 = 值;</code></pre>\
                    <script>var 名字 = \"值\";</script>\
                    <style>.类名{color:red}/* 注释 */</style>\
                    <p>这是文本</p>";
    let out = segment(html);
    assert!(
        out.contains("let 变量 = 值;"),
        "code was segmented: {}",
        out
    );
    assert!(
        out.contains("var 名字 = \"值\";"),
        "script was segmented: {}",
        out
    );
    assert!(out.contains("/* 注释 */"), "style was segmented: {}", out);
    assert!(
        !out.contains("<p>这是文本</p>"),
        "prose was not segmented: {}",
        out
    );
}

/// Text after a skipped element must be segmented again — the skip is
/// scoped to the element, not sticky.
#[test]
fn skipping_is_scoped_to_the_element() {
    let out = segment("<p><code>代码</code>这是一段文本</p>");
    assert!(
        out.contains("<code>代码</code>"),
        "code was segmented: {}",
        out
    );
    assert!(
        out.contains(' '),
        "prose after </code> was not segmented: {}",
        out
    );
}

/// Han glued to Latin has to be split at the boundary too, or Pagefind
/// indexes "moss是" as a single token that no query reaches.
#[test]
fn latin_han_boundaries_get_a_space() {
    let out = segment("<p>moss是一个工具v2</p>");
    assert!(out.contains("moss "), "no space after latin: {}", out);
    assert!(out.contains(" v2"), "no space before latin: {}", out);
}

/// Kana and Hangul are out of scope and must pass through
/// untouched rather than be mis-split by a Chinese dictionary.
#[test]
fn kana_and_hangul_pass_through() {
    let html = "<p>ひらがな カタカナ 한국어</p>";
    assert_eq!(segment(html), html);
}

/// A small bilingual site: Chinese pages (two scripts, nested, one with a code
/// sample), English pages, a page with no `lang`, and a non-HTML file. Each
/// language also has a directory of several sibling pages, written in name
/// order, so a walk that followed directory order rather than name order would
/// almost surely hand them over in a different order.
const SITE_PAGES: usize = 14;

fn write_bilingual_site(root: &Path) {
    let mut pages = vec![
        ("index.html".to_string(), "<html lang=\"zh-Hant\"><head><title>首頁</title></head><body><h1>步道</h1><p>這是一段關於山區步道的文字，moss是一個工具。</p></body></html>".to_string()),
        ("posts/hello/index.html".into(), "<html lang=\"zh-Hant\"><body><h1 id=\"t\">春季筆記</h1><p>春天的步道已經重新開放。</p><pre><code>let 變量 = 值;</code></pre></body></html>".into()),
        ("posts/second/index.html".into(), "<html lang=\"zh-Hant\"><body><h1>路线说明</h1><p>这是一段简单的测试文本，包含简体字。</p><a href=\"/文章/\">文章</a></body></html>".into()),
        ("en/index.html".into(), "<html lang=\"en\"><head><title>Home</title></head><body><h1>Trail guide</h1><p>The quick brown fox &amp; the lazy dog.</p></body></html>".into()),
        ("en/posts/notes/index.html".into(), "<html lang=\"en\"><body><h1>Spring notes</h1><p>The trail reopens in spring, running and jumping.</p></body></html>".into()),
        ("about.html".into(), "<html><body><h1>About</h1><p>No language attribute on this page.</p></body></html>".into()),
    ];
    for (i, name) in ["a", "b", "c", "d"].iter().enumerate() {
        pages.push((
            format!("notes/{name}.html"),
            format!("<html lang=\"zh-Hant\"><body><h1>筆記{i}</h1><p>第{i}段步道在山谷裡。</p></body></html>"),
        ));
        pages.push((
            format!("en/notes/{name}.html"),
            format!("<html lang=\"en\"><body><h1>Note {i}</h1><p>Trail section {i} follows the valley.</p></body></html>"),
        ));
    }
    assert_eq!(pages.len(), SITE_PAGES);
    for (rel, html) in pages {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, html).unwrap();
    }
    std::fs::write(root.join("style.css"), "body{color:red}").unwrap();
}

/// A bundle as a sorted list of `(path, bytes)`, so two bundles compare
/// regardless of the order Pagefind returned the files in.
fn sorted_files(index: &SearchIndex) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = index.files.iter().map(|f| (f.rel_path.clone(), f.bytes.clone())).collect();
    files.sort();
    files
}

/// Assert two bundles hold the same files with the same bytes.
fn assert_same_bundle(got: &SearchIndex, expected: &SearchIndex, reference: &str) {
    let (got, expected) = (sorted_files(got), sorted_files(expected));
    assert_eq!(
        got.iter().map(|(p, _)| p).collect::<Vec<_>>(),
        expected.iter().map(|(p, _)| p).collect::<Vec<_>>(),
        "bundle file set differs from the {reference}"
    );
    for ((path, got), (_, expected)) in got.iter().zip(&expected) {
        assert!(got == expected, "{path} differs from the {reference}");
    }
}

/// The bundle as it was built before pages were handed to Pagefind in memory:
/// a segmented copy of the tree in a scratch directory, read back from disk by
/// Pagefind's own `add_directory`. One difference is deliberate: that build
/// walked the copy in directory order, which is not reproducible, so here each
/// page is added by its own exact-path glob in name order. What remains to
/// differ is only how a page reaches Pagefind — its URL, its parsed content,
/// its page number.
fn bundle_via_scratch_copy(site_dir: &Path) -> SearchIndex {
    let scratch = tempfile::tempdir().unwrap();
    let mut rels = Vec::new();
    for entry in walkdir::WalkDir::new(site_dir).sort_by_file_name().into_iter().filter_map(Result::ok) {
        if !entry.file_type().is_file()
            || entry.path().extension().and_then(|x| x.to_str()) != Some("html")
        {
            continue;
        }
        let rel = entry.path().strip_prefix(site_dir).unwrap().to_string_lossy().replace('\\', "/");
        let html = std::fs::read_to_string(entry.path()).unwrap();
        let dest = scratch.path().join(&rel);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest, segment(&html)).unwrap();
        rels.push(rel);
    }

    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let files = rt.block_on(async {
        let mut index = pagefind::api::PagefindIndex::new(None).unwrap();
        for rel in &rels {
            let added = index
                .add_directory(scratch.path().to_string_lossy().into_owned(), Some(rel.clone()))
                .await
                .unwrap();
            assert_eq!(added, 1, "the glob {rel} selects exactly its own page");
        }
        index.get_files().await.unwrap()
    });
    SearchIndex {
        files: files.into_iter().map(bundle_file).collect::<Result<_, _>>().unwrap(),
        pages: rels.len(),
        ..Default::default()
    }
}

/// Handing Pagefind the pages in memory must not change the bundle: same
/// files, same bytes, same census as the scratch-copy build it replaced — for
/// Chinese and English pages alike. The byte comparison covers the page URLs
/// Pagefind derives, the segmented text in every fragment, and the page
/// numbering in the index files, which follows the order pages arrive in —
/// so it also fails if the walk stops being in name order.
#[test]
fn in_memory_bundle_matches_the_scratch_copy_bundle() {
    let dir = tempfile::tempdir().unwrap();
    write_bilingual_site(dir.path());
    let before = std::fs::read(dir.path().join("index.html")).unwrap();

    let _serialize = lock_index_counter();
    let expected = bundle_via_scratch_copy(dir.path());
    let got = build_search_index(dir.path()).expect("index should build");

    assert_eq!((got.pages, got.skipped), (expected.pages, expected.skipped));
    assert_eq!(got.pages, SITE_PAGES, "every page is indexed");
    assert_same_bundle(&got, &expected, "scratch-copy build");
    for lang in ["zh-hant_", "en_"] {
        assert!(
            got.files.iter().any(|f| f.rel_path.starts_with(&format!("fragment/{lang}"))),
            "no {lang} pages indexed"
        );
    }
    assert_eq!(
        std::fs::read(dir.path().join("index.html")).unwrap(),
        before,
        "the deployed build output must never be mutated"
    );
}

/// Two builds of the same pages ship the same bytes, entry file included, so
/// an unchanged site keeps its generation id when search reindexes. Pagefind
/// orders the entry's languages with a freshly seeded hash map on every build;
/// with five languages, an unsorted entry would pass both checks below by luck
/// about once in 14,000 runs.
#[test]
fn identical_pages_build_an_identical_bundle() {
    let dir = tempfile::tempdir().unwrap();
    write_bilingual_site(dir.path());
    for lang in ["ja", "fr", "de"] {
        std::fs::write(
            dir.path().join(format!("{lang}.html")),
            format!("<html lang=\"{lang}\"><body><h1>{lang}</h1><p>Trail notes.</p></body></html>"),
        )
        .unwrap();
    }

    let _serialize = lock_index_counter();
    let first = build_search_index(dir.path()).expect("index should build");
    let second = build_search_index(dir.path()).expect("index should build");
    assert_same_bundle(&second, &first, "first build");

    let entry = &first.files.iter().find(|f| f.rel_path == ENTRY_FILE).expect("entry file").bytes;
    let entry = std::str::from_utf8(entry).unwrap();
    let at = |lang: &str| entry.find(&format!("\"{lang}\":{{")).unwrap_or_else(|| panic!("{lang} missing: {entry}"));
    let order = ["de", "en", "fr", "ja", "zh-hant"].map(at);
    assert!(order.is_sorted(), "languages not in sorted order: {entry}");
}

/// The canonical entry differs from Pagefind's only in language order: same
/// compact form, same field order, every value intact.
#[test]
fn entry_canonicalizes_to_one_byte_order() {
    let en = r#""en":{"hash":"en_1a2b3c4","wasm":"en","page_count":3}"#;
    let zh = r#""zh-hant":{"hash":"zh-hant_5d6e7f8","wasm":null,"page_count":9}"#;
    let entry = |a: &str, b: &str| format!(r#"{{"version":"1.5.2","languages":{{{a},{b}}},"include_characters":["_","é"]}}"#);
    let sorted = entry(en, zh);
    assert_eq!(canonical_entry(entry(zh, en).as_bytes()).unwrap(), sorted.as_bytes());
    assert_eq!(canonical_entry(sorted.as_bytes()).unwrap(), sorted.as_bytes());
}

/// An entry moss cannot reorder fails the bundle instead of shipping in
/// Pagefind's run-to-run order; every other file passes through untouched.
#[test]
fn an_entry_of_unknown_shape_fails_the_bundle() {
    let file = |name: &str, contents: &str| pagefind::api::SyntheticFile { filename: name.into(), contents: contents.as_bytes().to_vec() };
    let unknown = r#"{"version":"1.6.0","languages":{},"include_characters":[],"new_field":1}"#;
    assert!(bundle_file(file(ENTRY_FILE, unknown)).is_err());
    assert_eq!(bundle_file(file("fragment/en_1.pf_fragment", unknown)).unwrap().bytes, unknown.as_bytes());
}

/// An edit re-segments only the page it touched; every other page replays its
/// segmentation from the previous build, and the bundle is exactly what a
/// cold build of the edited tree produces.
#[test]
fn an_edit_resegments_only_the_page_that_changed() {
    let dir = tempfile::tempdir().unwrap();
    write_bilingual_site(dir.path());
    let _serialize = lock_index_counter();
    clear_segment_cache();
    build_search_index(dir.path()).expect("index should build");
    assert_eq!(last_index_timing().unwrap().resegmented, SITE_PAGES, "a cold build segments every page");

    let edited = dir.path().join("posts/hello/index.html");
    let html = std::fs::read_to_string(&edited).unwrap();
    std::fs::write(&edited, html.replace("</p>", "這是新增的一句話。</p>")).unwrap();
    let warm = build_search_index(dir.path()).expect("index should build");
    assert_eq!(last_index_timing().unwrap().resegmented, 1, "only the edited page is segmented again");

    clear_segment_cache();
    let cold = build_search_index(dir.path()).expect("index should build");
    assert_eq!(warm.pages, SITE_PAGES);
    assert_same_bundle(&warm, &cold, "cold build of the edited tree");
}

/// End-to-end proof that the pre-pass reaches Pagefind: a Chinese page
/// with no spaces in its source must come out of the indexer as several
/// words, not one. The fragment Pagefind writes is gzipped JSON carrying
/// the indexed text and Pagefind's own `word_count`, so it can be read
/// back without depending on the binary index format.
#[test]
fn chinese_page_is_indexed_as_multiple_words() {
    use std::io::Read;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("index.html"),
        "<html lang=\"zh\"><body><h1>测试</h1>\
             <p>这是一段简单的测试文本</p></body></html>",
    )
    .unwrap();

    let _serialize = lock_index_counter();
    let index = build_search_index(dir.path()).expect("index should build");
    let fragment = index
        .files
        .iter()
        .find(|f| f.rel_path.ends_with(".pf_fragment"))
        .expect("expected a page fragment");

    let mut json = String::new();
    flate2::read::GzDecoder::new(&fragment.bytes[..])
        .read_to_string(&mut json)
        .expect("fragments are gzipped");

    assert!(
        json.contains("这 是 一段 简单 的 测试 文本"),
        "fragment text is not segmented: {}",
        json
    );

    // Without segmentation Pagefind counts the whole run as one word.
    let word_count: usize = json
        .split("\"word_count\":")
        .nth(1)
        .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no word_count in fragment: {}", json));
    assert!(
        word_count >= 5,
        "expected several indexed words, got {}",
        word_count
    );
}

/// An output directory with no indexable HTML must not be an error — a
/// brand-new empty folder is a legitimate build.
#[test]
fn empty_directory_yields_no_files_without_erroring() {
    let dir = tempfile::tempdir().unwrap();
    let _serialize = lock_index_counter();
    let index = build_search_index(dir.path()).expect("empty dir must not error");
    assert!(index.files.is_empty());
    assert_eq!((index.pages, index.skipped), (0, 0));
}

/// The not-found page, at both of its addresses, stays out of the index: a
/// search for a word on it must not lead a reader to a "page not found".
#[test]
fn the_not_found_page_is_not_indexed() {
    let dir = tempfile::tempdir().unwrap();
    write_bilingual_site(dir.path());
    let page = "<html lang=\"en\"><body><h1>Nothing here</h1><p>Nothing past this gate.</p></body></html>";
    std::fs::write(dir.path().join(crate::build::served_path::NOT_FOUND_FILE), page).unwrap();
    std::fs::create_dir_all(dir.path().join("404")).unwrap();
    std::fs::write(dir.path().join(crate::build::served_path::NOT_FOUND_PAGE), page).unwrap();
    let _serialize = lock_index_counter();
    clear_segment_cache();
    let index = build_search_index(dir.path()).expect("index should build");
    assert_eq!(index.pages, SITE_PAGES);
    assert_eq!(index.skipped, 0, "leaving the page out is not a skip");
}

/// A redirect stub is an old address that sends the reader on, so a search
/// must lead to the page it names, never to "Redirecting…".
#[test]
fn a_redirect_stub_is_not_indexed() {
    let dir = tempfile::tempdir().unwrap();
    write_bilingual_site(dir.path());
    std::fs::create_dir_all(dir.path().join("old-name")).unwrap();
    let stub = crate::build::feeds::redirects::generate_redirect_html("/new-name/", crate::i18n::Language::En);
    std::fs::write(dir.path().join("old-name/index.html"), stub).unwrap();
    let _serialize = lock_index_counter();
    clear_segment_cache();
    let index = build_search_index(dir.path()).expect("index should build");
    assert_eq!(index.pages, SITE_PAGES);
    assert_eq!(index.skipped, 0, "leaving the stub out is not a skip");
}

#[test]
fn search_read_batches_preserve_page_numbers_and_shortfalls() {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path();
    let write = |i| std::fs::write(site.join(format!("p{i:04}.html")), format!("<p>{i}</p>")).unwrap();
    for i in 0..473 {
        write(i);
    }
    let sizes = || page_batches(site).map(|b| b.pages.len() + b.unreadable + b.left_out).collect::<Vec<_>>();
    assert_eq!(sizes(), [473]);
    for i in 473..READ_BATCH - 1 {
        write(i);
    }
    std::fs::create_dir(site.join("_gated")).unwrap();
    std::fs::write(site.join("_gated/private.html"), "secret").unwrap();
    std::fs::write(site.join("quiet.html"), r#"<html><head><meta name="robots" content="noindex"></head></html>"#).unwrap();
    std::fs::write(site.join("r.html"), [0xff]).unwrap();
    std::fs::write(site.join("éclair.html"), "fruit").unwrap();
    std::fs::write(site.join("z.html"), "last ASCII").unwrap();
    assert_eq!(sizes(), [READ_BATCH, 3]);
    let read = read_pages(site);
    assert_eq!((read.pages.len(), read.unreadable, read.left_out), (READ_BATCH + 1, 1, 1));
    assert_eq!(read.pages[READ_BATCH - 1].rel_path, "z.html");
    assert_eq!(read.pages[READ_BATCH].source, "fruit");
    let serial: Vec<_> = walkdir::WalkDir::new(site).sort_by(crate::build::scan::path_collision::nfc_name_order)
        .into_iter().map(Result::unwrap).filter(|e| e.depth() == 1 && e.file_type().is_file()).collect();
    assert_eq!(corpus_key(&read.pages), corpus_key(&read_batch(site, &serial).pages));
}

/// Pages reach Pagefind in composed name order, so an accented name spelled
/// decomposed on one disk and composed on another gets the same page number.
#[test]
fn pages_reach_the_index_in_composed_name_order() {
    use unicode_normalization::UnicodeNormalization;
    let dir = tempfile::tempdir().unwrap();
    for name in ["e\u{301}clair.html", "f.html", "\u{e9}t\u{e9}.html"] {
        std::fs::write(dir.path().join(name), format!("<html><body><p>{name}</p></body></html>")).unwrap();
    }
    let pages = read_pages(dir.path()).pages;
    let order: Vec<String> = pages.iter().map(|p| p.rel_path.nfc().collect()).collect();
    assert_eq!(order, ["f.html", "\u{e9}clair.html", "\u{e9}t\u{e9}.html"]);
}

/// A page that asks to stay out of search is left out of the site's own
/// search too: a moss page by the body marker its own `noindex` comes with, a
/// raw page by its `noindex`. A moss page whose `noindex` is the site-wide
/// switch alone stays searchable.
#[test]
fn pages_that_ask_to_stay_out_of_search_are_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let moss = |robots: &str, body: &str| format!(
        "<!DOCTYPE html>\n<html data-moss-html-version=\"1\" lang=\"en\">\n<head>{robots}</head>\n<body{body} data-path=\"/\"><p>text</p></body></html>"
    );
    let noindex = r#"<meta name="robots" content="noindex">"#;
    let pages = [
        ("site-switch.html", moss(noindex, "")),
        ("by-link.html", moss(noindex, r#" data-pagefind-ignore="all""#)),
        ("raw-hidden.html", format!("<html><head>{noindex}</head><body>raw</body></html>")),
        ("raw.html", "<html><head></head><body>raw</body></html>".to_string()),
    ];
    for (name, html) in &pages {
        std::fs::write(dir.path().join(name), html).unwrap();
    }
    let read = read_pages(dir.path());
    let names: Vec<&str> = read.pages.iter().map(|p| p.rel_path.as_str()).collect();
    assert_eq!(names, ["raw.html", "site-switch.html"]);
    assert_eq!(read.left_out, 2);
}

/// Runs Pagefind's own search script from a bundle on disk under Node, which
/// segments the query with `Intl.Segmenter` as a browser does. Prints the URL
/// of every hit as JSON.
const PAGEFIND_SEARCH: &str = r#"
import fs from "node:fs"; import path from "node:path"; import { pathToFileURL } from "node:url";
const [bundle, query] = process.argv.slice(2);
globalThis.fetch = async (url) =>
  new Response(fs.readFileSync(path.join(bundle, new URL(url, "http://local").pathname.replace(/^\/pagefind\//, ""))));
const pagefind = await import(pathToFileURL(path.join(bundle, "pagefind.js")));
await pagefind.options({ basePath: "/pagefind/" });
const found = await pagefind.search(query);
console.log(JSON.stringify(await Promise.all(found.results.map(async (r) => (await r.data()).url))));
"#;

/// The index splits Han words as the reader's query is split. A search for
/// 酷兒 finds the page whose only 兒 is inside 酷兒性, though another page
/// has a word that starts with 兒 (a dictionary that keeps 酷兒性 whole
/// leaves the query's 兒 matching only that other page).
#[test]
fn a_chinese_query_finds_its_page_through_pagefinds_own_search() {
    let site = tempfile::tempdir().unwrap();
    let page = |body: &str| format!("<html lang=\"zh-Hant\"><body><p>{body}</p></body></html>");
    std::fs::write(site.path().join("queer.html"), page("這部紀錄片談酷兒性與身體。")).unwrap();
    std::fs::write(site.path().join("children.html"), page("兒童節的活動在公園舉行。")).unwrap();

    let _serialize = lock_index_counter();
    let index = build_search_index(site.path()).expect("index should build");
    let bundle = tempfile::tempdir().unwrap();
    for file in &index.files {
        let path = bundle.path().join(&file.rel_path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, &file.bytes).unwrap();
    }
    let script = bundle.path().join("search.mjs");
    std::fs::write(&script, PAGEFIND_SEARCH).unwrap();

    let out = std::process::Command::new("node")
        .arg(&script)
        .arg(bundle.path())
        .arg("酷兒")
        .output()
        .expect("node runs Pagefind's search script; install Node to run this test");
    assert!(out.status.success(), "search failed: {}", String::from_utf8_lossy(&out.stderr));
    let urls: Vec<String> = serde_json::from_slice(&out.stdout).expect("a JSON list of hits");
    assert!(urls.iter().any(|u| u.contains("queer")), "酷兒 did not find the page with 酷兒性: {urls:?}");
}

/// A damaged segmenter pack fails an index that has Han text to segment, and
/// a Latin-only site never opens the pack. The pack is kept per process, so
/// this runs in a child with `MOSS_PACK_DIR` holding the damaged file.
#[test]
fn a_damaged_segmenter_pack_fails_only_an_index_with_han_text() {
    let name = "build::feeds::search::tests::a_damaged_segmenter_pack_fails_only_an_index_with_han_text";
    let Some(dir) = std::env::var_os("MOSS_PACK_DIR") else {
        let packs = tempfile::tempdir().unwrap();
        std::fs::write(packs.path().join(Pack::IcuSegmenter.file_name()), b"not the pack").unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--nocapture", "--test-threads=1"])
            .env("MOSS_PACK_DIR", packs.path())
            .output()
            .unwrap();
        let out = format!("{}{}", String::from_utf8_lossy(&child.stdout), String::from_utf8_lossy(&child.stderr));
        assert!(child.status.success() && out.contains("1 passed"), "{out}");
        return;
    };
    assert!(Path::new(&dir).join(Pack::IcuSegmenter.file_name()).exists());
    let site = |text: &str| {
        let site = tempfile::tempdir().unwrap();
        std::fs::write(site.path().join("index.html"), format!("<html lang=\"en\"><body><main><p>{text}</p></main></body></html>")).unwrap();
        site
    };
    build_search_index(site("Moss builds a website from a folder.").path()).expect("a Latin-only site indexes");
    let error = build_search_index(site("青苔讓網站回到資料夾裡").path()).expect_err("a damaged segmenter pack fails a site with Han text");
    assert!(error.contains("word breaks for Chinese and Japanese search need") && error.contains("damaged"), "{error}");
}
