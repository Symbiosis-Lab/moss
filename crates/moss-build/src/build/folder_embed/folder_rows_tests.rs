use super::*;
use crate::build::feeds::sitemap::read_head;

fn head(og_image: &str, og_url: &str) -> HeadFacts {
    HeadFacts { og_image: Some(og_image.into()), og_url: Some(og_url.into()), ..HeadFacts::default() }
}

#[test]
fn a_picture_under_the_pages_own_address_is_read_inside_its_folder() {
    let moved = head("https://example.com/old/r1/media/p.png", "https://example.com/old/r1/");
    assert_eq!(cover(&moved).as_deref(), Some("media/p.png"));
    assert_eq!(cover(&head("media/p.png", "")).as_deref(), Some("media/p.png"));
    assert_eq!(cover(&head("https://cdn.example.net/p.png", "https://example.com/r1/")), None);
    assert_eq!(cover(&head("https://example.com/r10/p.png", "https://example.com/r1")), None);
    assert_eq!(cover(&head("https://cdn.example.net/p.png", "")), None);
}

#[test]
fn iframe_sources_are_decoded_without_their_query() {
    let html = r#"<p><iframe src="./my%20app/?x=1&amp;y=2"></iframe><img src="a.png"></p>"#;
    assert_eq!(iframe_srcs(html), vec!["./my app/".to_string()]);
}

#[test]
fn the_title_is_the_pages_first_with_or_without_a_head_tag() {
    let title = |html: &str| read_head(html.as_bytes()).title;
    assert_eq!(title("<!doctype html><title>Spring\n  &amp; summer</title><p>x</p><svg><title>Sun</title></svg>").as_deref(), Some("Spring & summer"));
    assert_eq!(title("<head></head><body><svg><title>Sun</title></svg></body>"), None);
}

#[test]
fn an_apostrophe_written_as_a_hex_reference_reads_as_one() {
    let head = read_head(&br#"<title>The firm&#x27;s rounds</title><meta name="description" content="The firm&#x27;s visual language. The only shape is the blue tilted square">"#[..]);
    assert_eq!(head.title.as_deref(), Some("The firm's rounds"));
    assert_eq!(head.description.as_deref(), Some("The firm's visual language. The only shape is the blue tilted square"));
}

#[test]
fn a_title_is_read_in_the_charset_the_page_declares() {
    let gbk = b"<meta charset=\"gbk\"><title>\xd6\xd0\xb9\xfa</title>";
    assert_eq!(read_head(&gbk[..]).title.as_deref(), Some("\u{4e2d}\u{56fd}"));
}

#[test]
fn a_page_that_cannot_be_opened_counts_as_noindex() {
    assert!(read_head_at(Path::new("/no/such/folder/index.html")).noindex);
}

#[test]
fn only_a_whole_segment_is_the_index_file() {
    assert_eq!(folder_of_index("a/index.html"), "a/");
    assert_eq!(folder_of_index("a/myindex.html"), "a/myindex.html");
}

#[test]
fn a_page_still_in_the_cloud_has_no_row_and_holds_a_publish() {
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join("reports/a/index.html");
    std::fs::create_dir_all(page.parent().unwrap()).unwrap();
    std::fs::write(&page, "<title>A</title>").unwrap();
    let html = [FileInfo { path: "reports/a/index.html".into(), file_type: "html".into(), size: 0, modified: None }];
    let rows = || {
        let (mut docs, evidence) = (Vec::new(), crate::build::cloud_ledger::InputEvidence::new(dir.path()));
        add(&mut docs, dir.path(), &html, &[], &HashMap::new(), &evidence, |_| crate::i18n::Language::default());
        (docs.len(), evidence.unresolved_structural())
    };
    assert_eq!(rows(), (1, vec![]));
    let _evicted = crate::build::icloud::pretend::evicted(&page);
    assert_eq!(rows(), (0, vec!["reports/a/index.html".to_string()]));
}
