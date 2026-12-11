use super::*;

#[test]
fn typed_page_preserves_each_readers_order_escaping_and_body_bytes() {
    let page = ImportedPage {
        frontmatter: FrontMatter {
            title: Some("  A\"B\n---\nC\u{001c}  ".into()),
            date: Some("2024-02-03".into()),
            origin: Some("https://example.test/post/".into()),
            tags: Some(vec![" space ".into(), "a\\b".into()]),
            rating: Some(4),
            ..Default::default()
        },
        body: "\n Body  \n".into(),
    };
    let prefix = "---\ntitle: \"A\\\"B\\n---\\nC\"\ndate: \"2024-02-03\"\n";
    let html = page.render(PageStyle::Html);
    assert_eq!(html, format!("{prefix}tags: [\" space \", \"a\\\\b\"]\norigin: \"https://example.test/post/\"\nrating: 4\n---\n\n\n Body  \n"));
    let backup = page.render(PageStyle::Backup);
    assert_eq!(backup, format!("{prefix}origin: \"https://example.test/post/\"\nrating: 4\ntags: [\" space \", \"a\\\\b\"]\n---\n\nBody\n"));
}

#[test]
fn typed_title_replacement_consumes_multiline_value_without_leaving_old_text() {
    let source = "---\norigin: 'https://example.test/'\ntitle: |\n  Old title\n  stale continuation\ndescription: 'keep: this'\n---\n\nbody\n";
    let updated = with_title(source, "New\n---\ntitle").unwrap();
    assert_eq!(updated, "---\norigin: 'https://example.test/'\ntitle: \"New\\n---\\ntitle\"\ndescription: 'keep: this'\n---\n\nbody\n");
    let fields = moss_core::frontmatter::frontmatter_map(&updated);
    assert_eq!(fields["title"].as_str(), Some("New\n---\ntitle"));
    assert_eq!(fields["description"].as_str(), Some("keep: this"));
}

#[test]
fn typed_additions_preserve_existing_fields_and_body() {
    let source = "---\ntitle: 'as written'\nnav: false\n---\n\nBody  \n";
    let updated = with_fields_absent(source, &FrontMatter {
        nav: Some(true), children: Some(false), ..Default::default()
    }).unwrap();
    assert_eq!(updated, "---\ntitle: 'as written'\nnav: false\nchildren: false\n---\n\nBody  \n");
}

#[tokio::test]
async fn pictures_keep_readable_names_claimed_in_document_order() {
    let mut server = crate::vault::import::scrape::fetch::test_server().await;
    let mut mocks = Vec::new();
    for path in ["/one/sunset.jpg", "/two/sunset.jpg", "/0f3a9c2be41d.png"] {
        mocks.push(server.mock("GET", path).with_header("content-type", if path.ends_with("png") { "image/png" } else { "image/jpeg" }).with_body(path).create_async().await);
    }
    let base = server.url();
    let mut page = ImportedPage {
        frontmatter: FrontMatter { title: Some("Pictures".into()), ..Default::default() },
        body: format!("![first]({base}/one/sunset.jpg)\n\n![second]({base}/two/sunset.jpg)\n\n![A red door]({base}/0f3a9c2be41d.png)\n"),
    };
    let tmp = tempfile::tempdir().unwrap();
    let client = crate::vault::import::scrape::fetch::Client::no_own_site();

    media::write_bundle_page(&mut page, tmp.path(), "posts", "pictures", &client).await.unwrap();

    let second = format!("sunset-{}.jpg", &crate::vault::import::scrape::fetch::hash_url(&format!("{base}/two/sunset.jpg"))[..8]);
    let dir = tmp.path().join("posts/pictures");
    // allow:raw_read the test's own temporary import output, not a vault input
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    assert_eq!(read("sunset.jpg"), "/one/sunset.jpg");
    assert_eq!(read(&second), "/two/sunset.jpg");
    assert_eq!(read("A red door.png"), "/0f3a9c2be41d.png");
    let body = read("index.md");
    assert!(body.contains("![first](./sunset.jpg)") && body.contains(&format!("![second](./{second})")), "{body}");
    assert!(body.contains("![A red door](./A%20red%20door.png)") || body.contains("![A red door](<./A red door.png>)"), "{body}");
}

#[tokio::test]
async fn a_picture_and_a_linked_file_sharing_a_name_land_as_two_files() {
    use crate::vault::import::scrape::{crawl_state::{AssetMap, HostPacer}, fetch::{hash_url, test_server, Client, Downloaded}};
    let mut server = test_server().await;
    let mut mocks = Vec::new();
    for (path, kind) in [("/a/sunset.jpg", "image/jpeg"), ("/b/sunset.jpg", "image/jpeg"), ("/m/sunset.jpg", "image/jpeg"), ("/p/0f3a9c2be41d", "image/png")] {
        mocks.push(server.mock("GET", path).match_query(mockito::Matcher::Any).with_header("content-type", kind).with_body(path).create_async().await);
    }
    let base = server.url();
    let tmp = tempfile::tempdir().unwrap();
    let client = Client::no_own_site();
    let writer = media::MediaWriter { directory: tmp.path(), prefix: "./", client: &client, referer: None };
    let mut assets = AssetMap::default();
    let pictures = [
        media::Picture::at(&format!("{base}/a/sunset.jpg")),
        media::Picture::at(&format!("{base}/m/sunset.jpg?w=800")),
        media::Picture { alt: "A red door".into(), ..media::Picture::at(&format!("{base}/p/0f3a9c2be41d")) },
    ];
    let report = writer.download(&pictures, &mut assets, None).await;
    assert_eq!(report.media_downloaded, 3);
    let mut pacer = HostPacer::default();
    for linked in ["/b/sunset.jpg", "/m/sunset.jpg"] {
        let url = format!("{base}{linked}");
        assert!(matches!(writer.linked(&url, &mut assets, &mut pacer, u64::MAX).await, Ok(Downloaded::Saved(_))));
    }

    let local = assets.local_map();
    // allow:raw_read the test's own temporary import output, not a vault input
    let read = |url: String| std::fs::read_to_string(tmp.path().join(local[&url].trim_start_matches("./"))).unwrap();
    assert_eq!(read(format!("{base}/a/sunset.jpg")), "/a/sunset.jpg");
    assert_eq!(read(format!("{base}/b/sunset.jpg")), "/b/sunset.jpg");
    assert_eq!(read(format!("{base}/m/sunset.jpg?w=800")), "/m/sunset.jpg");
    assert_eq!(read(format!("{base}/m/sunset.jpg")), "/m/sunset.jpg");
    assert_eq!(local[&format!("{base}/a/sunset.jpg")], "./sunset.jpg");
    assert_eq!(local[&format!("{base}/b/sunset.jpg")], format!("./sunset-{}.jpg", &hash_url(&format!("{base}/b/sunset.jpg"))[..8]));
    assert_eq!(local[&format!("{base}/p/0f3a9c2be41d")], "./A red door.png");
    let names: std::collections::HashSet<_> = local.values().collect();
    assert_eq!(names.len(), local.len(), "every address has its own file: {local:?}");
}
