use crate::moss_paths::MossPaths;
use super::*;
use std::fs;
use tempfile::TempDir;

#[test]
fn test_article_map_is_article() {
    let mut map = ArticleMap::new();
    map.articles.insert(
        "posts/test-article.html".to_string(),
        ArticleInfo {
            source_path: "posts/test-article.md".to_string(),
            title: "Test Article".to_string(),
            body: None,
            frontmatter: HashMap::new(),
            url_path: "posts/test-article.html".to_string(),
            date: None,
            tags: vec![],
            uid: None,
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        },
    );

    // Should find article with exact match
    assert!(map.is_article("posts/test-article.html"));

    // Should find article with leading slash (normalized)
    assert!(map.is_article("/posts/test-article.html"));

    // Should not find non-existent article
    assert!(!map.is_article("about.html"));
    assert!(!map.is_article("index.html"));
}

#[test]
fn test_article_map_save_and_load() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = &temp_dir.path().join(".moss");
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir()).unwrap();

    let mut map = ArticleMap::new();
    map.articles.insert(
        "posts/test.html".to_string(),
        ArticleInfo {
            source_path: "posts/test.md".to_string(),
            title: "Test".to_string(),
            body: None,
            frontmatter: HashMap::new(),
            url_path: "posts/test.html".to_string(),
            date: None,
            tags: vec![],
            uid: None,
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        },
    );

    // Save
    map.save_linked(moss_dir).unwrap();
    assert!(MossPaths::from_moss_dir(moss_dir.to_path_buf()).article_map().exists());

    // Load
    let loaded = ArticleMap::load(moss_dir).unwrap();
    assert!(loaded.is_article("posts/test.html"));
    assert_eq!(
        loaded.articles.get("posts/test.html").unwrap().title,
        "Test"
    );
}

#[test]
fn test_article_map_load_nonexistent() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = &temp_dir.path().join(".moss");

    // Should return empty map when file doesn't exist
    let map = ArticleMap::load(moss_dir).unwrap();
    assert!(map.articles.is_empty());
}

#[test]
fn test_article_map_save_is_atomic_no_temp_leftover() {
    // save writes via a temp file + atomic rename so concurrent readers
    // never catch a half-written file. Assert the rename consumed the temp
    // (no `.json.tmp` sibling left behind) and the final file is complete.
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = &temp_dir.path().join(".moss");
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir()).unwrap();

    let map = ArticleMap::new();
    map.save_linked(moss_dir).unwrap();

    let build = MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir();
    let leftovers: Vec<_> = fs::read_dir(&build)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.contains(".tmp") || n.ends_with('~'))
        .collect();
    assert!(
        leftovers.is_empty(),
        "atomic save must leave no temp file behind, found: {:?}",
        leftovers,
    );
    // Final file parses cleanly (round-trip).
    ArticleMap::load(moss_dir).unwrap();
}

/// The second name a render keeps still holds that render's map after the
/// next render replaces `article-map.json`, so its generation's record is the
/// map that built it, written once.
#[test]
fn a_renders_linked_map_outlives_the_next_save() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = &temp_dir.path().join(".moss");
    let paths = MossPaths::from_moss_dir(moss_dir.to_path_buf());
    fs::create_dir_all(paths.build_dir()).unwrap();

    let mut first = ArticleMap::new();
    first.page_site_names.insert("a".into(), "First".into());
    let link = first.save_linked(moss_dir).unwrap().expect("a linked save keeps a second name");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(fs::metadata(&link).unwrap().ino(), fs::metadata(paths.article_map()).unwrap().ino(), "one file, two names");
    }

    let mut second = ArticleMap::new();
    second.page_site_names.insert("a".into(), "Second".into());
    second.save_linked(moss_dir).unwrap();

    let kept: ArticleMap = serde_json::from_slice(&fs::read(&link).unwrap()).unwrap();
    assert_eq!(kept.page_site_names["a"], "First");
    assert_eq!(ArticleMap::load(moss_dir).unwrap().page_site_names["a"], "Second");
}

// ===== Tests for to_pretty_url() =====
// These must match frontend extractDisplayPath() behavior exactly

#[test]
fn test_to_pretty_url_directory_style() {
    // "foo/bar/index.html" -> "foo/bar/" (WITH trailing slash)
    assert_eq!(to_pretty_url("news/article/index.html"), "news/article/");
    assert_eq!(to_pretty_url("posts/my-post/index.html"), "posts/my-post/");
    assert_eq!(to_pretty_url("a/b/c/index.html"), "a/b/c/");
}

#[test]
fn test_to_pretty_url_file_style() {
    // "foo/bar.html" -> "foo/bar" (NO trailing slash - matches frontend!)
    assert_eq!(to_pretty_url("posts/hello.html"), "posts/hello");
    assert_eq!(to_pretty_url("news/update.html"), "news/update");
}

#[test]
fn test_to_pretty_url_strips_leading_slash() {
    assert_eq!(to_pretty_url("/news/article/index.html"), "news/article/");
    assert_eq!(to_pretty_url("/posts/hello.html"), "posts/hello");
}

#[test]
fn test_to_pretty_url_preserves_non_html() {
    // Non-HTML paths should be returned as-is (minus leading slash)
    assert_eq!(to_pretty_url("rss.xml"), "rss.xml");
    assert_eq!(to_pretty_url("/rss.xml"), "rss.xml");
}

#[test]
fn test_to_pretty_url_cjk_paths() {
    // CJK characters should be preserved
    assert_eq!(
        to_pretty_url("posts/中文文章/index.html"),
        "posts/中文文章/"
    );
    assert_eq!(to_pretty_url("posts/日本語.html"), "posts/日本語");
}

#[test]
fn test_to_pretty_url_root_homepage() {
    // Root homepage should become empty string (nav prepends / to make /)
    assert_eq!(to_pretty_url("index.html"), "");
    assert_eq!(to_pretty_url("/index.html"), "");
}

#[test]
fn test_to_pretty_url_lang_prefix_homepage() {
    // Language-prefixed homepage: zh-hans/index.html -> zh-hans/
    assert_eq!(to_pretty_url("zh-hans/index.html"), "zh-hans/");
}

// ===== Tests for is_article() with pretty URL keys =====

#[test]
fn test_is_article_matches_pretty_url_directory_style() {
    let mut map = ArticleMap::new();
    map.articles.insert(
        "news/2023-05/".to_string(), // Pretty URL key (directory-style)
        ArticleInfo {
            source_path: "news/2023-05.md".to_string(),
            title: "May 2023".to_string(),
            body: None,
            frontmatter: HashMap::new(),
            url_path: "news/2023-05/".to_string(),
            date: None,
            tags: vec![],
            uid: None,
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        },
    );

    // Should match with and without leading slash
    assert!(map.is_article("news/2023-05/"));
    assert!(map.is_article("/news/2023-05/"));
}

#[test]
fn test_is_article_matches_pretty_url_file_style() {
    let mut map = ArticleMap::new();
    map.articles.insert(
        "posts/hello".to_string(), // Pretty URL key (file-style, no trailing slash)
        ArticleInfo {
            source_path: "posts/hello.md".to_string(),
            title: "Hello".to_string(),
            body: None,
            frontmatter: HashMap::new(),
            url_path: "posts/hello".to_string(),
            date: None,
            tags: vec![],
            uid: None,
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        },
    );

    // Should match with and without leading slash
    assert!(map.is_article("posts/hello"));
    assert!(map.is_article("/posts/hello"));
}

#[test]
fn test_build_article_map_filters_correctly() {
    let temp_dir = TempDir::new().unwrap();
    let source_path = temp_dir.path();

    // Create test markdown files
    let posts_dir = source_path.join("posts");
    fs::create_dir_all(&posts_dir).unwrap();

    // Article in posts folder
    fs::write(
        posts_dir.join("my-article.md"),
        r#"---
title: "My Article"
date: "2024-01-15"
tags:
  - test
---

# Hello World"#,
    )
    .unwrap();

    // Index page (should be excluded)
    fs::write(
        source_path.join("index.md"),
        r#"---
title: "Home"
---

Welcome"#,
    )
    .unwrap();

    // About page (should be excluded)
    fs::write(
        source_path.join("about.md"),
        r#"---
title: "About"
---

About me"#,
    )
    .unwrap();

    // Collection index (should be excluded)
    fs::write(
        posts_dir.join("index.md"),
        r#"---
title: "Posts"
---

All posts"#,
    )
    .unwrap();

    // Mock parsed documents using the helper
    let documents = vec![
        make_doc("My Article", "posts/my-article/index.html", false),
        make_doc("Home", "index.html", true), // homepage (is_index=true)
        make_doc("About", "about/index.html", false), // regular page (not a folder note)
        make_doc("Posts", "posts/index.html", true), // folder index (is_index=true)
    ];

    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());

    // Should include article with PRETTY URL key (not file path!)
    // "posts/my-article/index.html" -> key is "posts/my-article/"
    assert!(map.is_article("posts/my-article/"));

    // Should also match when frontend sends with leading slash
    assert!(map.is_article("/posts/my-article/"));

    // About page (not a folder note) is now included — users can disable
    // comments per-page via frontmatter `comments: false` if needed
    assert!(map.is_article("about/"));

    // Should exclude index/section pages
    assert!(!map.is_article("index.html"));
    assert!(!map.is_article("posts/"));

    // Should have exactly 2 articles (My Article + About)
    assert_eq!(map.articles.len(), 2);
}

#[test]
fn test_build_article_map_includes_html_content() {
    let temp_dir = TempDir::new().unwrap();
    let source_path = temp_dir.path();

    // Create source markdown file
    let posts_dir = source_path.join("posts");
    fs::create_dir_all(&posts_dir).unwrap();
    fs::write(
        posts_dir.join("hello.md"),
        "---\ntitle: \"Hello\"\ntags:\n  - test\n---\n\n# Hello World\n\nSome content.",
    )
    .unwrap();

    // ParsedDocument with html_content populated (as pulldown-cmark would produce)
    let documents = vec![ParsedDocument {
        title: "Hello".to_string(),
        label: "Hello".to_string(),
        content: "# Hello World\n\nSome content.".to_string(),
        html_content: "<h1>Hello World</h1>\n<p>Some content.</p>\n".to_string(),
        url_path: "posts/hello/index.html".to_string(),
        slug: "hello".to_string(),
        permalink: "/posts/hello".to_string(),
        kind: PageKind::Article,
        ..Default::default()
    }];

    let (mut map, shards) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    let folder = TempDir::new().unwrap();
    crate::build::scan::article_bodies::store_bodies(folder.path(), &mut map, &shards).unwrap();
    let article = map.articles.get("posts/hello/").unwrap();
    let body = map.body_of(article).unwrap();

    // html_content should be populated from ParsedDocument.html_content
    assert_eq!(body.html_content.as_deref(), Some("<h1>Hello World</h1>\n<p>Some content.</p>\n"));
    // markdown content should also still be present
    assert!(!body.content.is_empty());
}

#[test]
fn test_article_map_html_content_roundtrips_through_json() {
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = &temp_dir.path().join(".moss");
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir()).unwrap();

    let mut map = ArticleMap::new();
    map.articles.insert(
        "posts/test/".to_string(),
        ArticleInfo {
            source_path: "posts/test.md".to_string(),
            title: "Test".to_string(),
            body: None,
            frontmatter: HashMap::new(),
            url_path: "posts/test/".to_string(),
            date: None,
            tags: vec![],
            uid: None,
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        },
    );

    crate::build::scan::article_bodies::give_bodies(temp_dir.path(), &mut map, &[("posts/test/", "# Test", Some("<h1>Test</h1>\n<p>Body.</p>\n"))]).unwrap();
    // Save and reload
    map.save_linked(moss_dir).unwrap();
    let loaded = ArticleMap::load(moss_dir).unwrap();
    let article = loaded.articles.get("posts/test/").unwrap();

    // html_content should survive serialization roundtrip
    assert_eq!(
        loaded.body_of(article).unwrap().html_content.as_deref(),
        Some("<h1>Test</h1>\n<p>Body.</p>\n")
    );
}

#[test]
fn test_article_map_loads_without_html_content_field() {
    // Old article-map.json files won't have html_content
    // Deserialization should still work (field defaults to None)
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = &temp_dir.path().join(".moss");
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir()).unwrap();

    let old_json = r##"{
            "articles": {
                "posts/old/": {
                    "source_path": "posts/old.md",
                    "title": "Old Article",
                    "content": "# Old",
                    "url_path": "posts/old/",
                    "tags": []
                }
            }
        }"##;
    fs::write(MossPaths::from_moss_dir(moss_dir.to_path_buf()).article_map(), old_json).unwrap();

    let loaded = ArticleMap::load(moss_dir).unwrap();
    let article = loaded.articles.get("posts/old/").unwrap();

    // A map written before bodies moved out of it still gives them, through the accessor.
    assert_eq!(article.title, "Old Article");
    let body = loaded.body_of(article).unwrap();
    assert_eq!((body.content.as_str(), body.html_content), ("# Old", None));
    // uid should also be None (not present in old JSON)
    assert!(article.uid.is_none());
}

#[test]
fn test_article_map_uid_serialization() {
    // Test that uid field is serialized to JSON and can be loaded back
    let temp_dir = TempDir::new().unwrap();
    let moss_dir = &temp_dir.path().join(".moss");
    fs::create_dir_all(MossPaths::from_moss_dir(moss_dir.to_path_buf()).build_dir()).unwrap();

    let mut map = ArticleMap::new();
    map.articles.insert(
        "posts/test/".to_string(),
        ArticleInfo {
            source_path: "posts/test.md".to_string(),
            title: "Test".to_string(),
            body: None,
            frontmatter: HashMap::new(),
            url_path: "posts/test/".to_string(),
            date: None,
            tags: vec![],
            uid: Some("a7b3c9d2".to_string()),
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        },
    );

    // Save and verify JSON contains uid
    map.save_linked(moss_dir).unwrap();
    let json = fs::read_to_string(MossPaths::from_moss_dir(moss_dir.to_path_buf()).article_map()).unwrap();
    assert!(json.contains("a7b3c9d2"), "JSON should contain uid value");

    // Load and verify uid roundtrips
    let loaded = ArticleMap::load(moss_dir).unwrap();
    let article = loaded.articles.get("posts/test/").unwrap();
    assert_eq!(article.uid, Some("a7b3c9d2".to_string()));
}

#[test]
fn test_article_map_uid_none_omitted_from_json() {
    // Test that uid: None is omitted from JSON (skip_serializing_if)
    let mut map = ArticleMap::new();
    map.articles.insert(
        "posts/test/".to_string(),
        ArticleInfo {
            source_path: "posts/test.md".to_string(),
            title: "Test".to_string(),
            body: None,
            frontmatter: HashMap::new(),
            url_path: "posts/test/".to_string(),
            date: None,
            tags: vec![],
            uid: None,
            syndicate: None,
            untitled: false,
            hidden_from_search_engines: false,
        },
    );

    let json = serde_json::to_string_pretty(&map).unwrap();
    assert!(
        !json.contains("\"uid\""),
        "JSON should not contain uid when None"
    );
}

#[test]
fn test_build_article_map_propagates_uid_from_parsed_document() {
    // Test that uid flows from ParsedDocument to ArticleInfo in the map
    let temp_dir = TempDir::new().unwrap();
    let source_path = temp_dir.path();

    // Create source markdown file (WITHOUT uid in frontmatter)
    let posts_dir = source_path.join("posts");
    fs::create_dir_all(&posts_dir).unwrap();
    fs::write(
        posts_dir.join("my-article.md"),
        "---\ntitle: \"My Article\"\ntags:\n  - test\n---\n\n# Hello World",
    )
    .unwrap();

    // ParsedDocument with uid set (as pipeline would do)
    let documents = vec![ParsedDocument {
        title: "My Article".to_string(),
        label: "My Article".to_string(),
        url_path: "posts/my-article/index.html".to_string(),
        slug: "my-article".to_string(),
        permalink: "/posts/my-article".to_string(),
        kind: PageKind::Article,
        uid: Some("a1b2c3d4".to_string()),
        ..Default::default()
    }];

    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    let article = map.articles.get("posts/my-article/").unwrap();

    // uid should be propagated from ParsedDocument
    assert_eq!(article.uid, Some("a1b2c3d4".to_string()));
}

/// A slot file (`footer.md`) must never enter the article map. It emits no
/// page, so an entry here is a URL nothing else believes in: the editor's
/// preview follower navigates to `/footer/` and 404s, and `resolve_page_source`
/// reports `is_article: true`, which arms the syndicate path.
#[test]
fn test_slot_only_doc_excluded_from_article_map() {
    let mut doc = make_doc("Footer", "footer/index.html", false);
    doc.slot_only = true;
    doc.source_path = Some("footer.md".to_string());

    let (map, _) = build_article_map(&[doc], &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());

    assert!(
        !map.is_article("footer/"),
        "slot-only footer must not be in the article map: {:?}",
        map.articles.keys().collect::<Vec<_>>()
    );
    assert!(map.articles.is_empty(), "no articles expected");
    assert!(map.pages.is_empty(), "a slot file is not a page either");
}

/// The slot gate must not swallow ordinary pages that merely live near a
/// footer — only `slot_only` docs are excluded.
#[test]
fn test_non_slot_doc_still_included_alongside_slot_file() {
    let mut footer = make_doc("Footer", "footer/index.html", false);
    footer.slot_only = true;
    footer.source_path = Some("footer.md".to_string());
    let about = make_doc("About", "about/index.html", false);

    let (map, _) = build_article_map(&[footer, about], &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());

    assert!(map.is_article("about/"), "normal page must survive the gate");
    assert!(!map.is_article("footer/"), "slot file must not");
    assert_eq!(map.articles.len(), 1);
}

/// Helper to create a minimal ParsedDocument for testing build_article_map filtering.
fn make_doc(title: &str, url_path: &str, is_index: bool) -> ParsedDocument {
    let kind = if is_index {
        PageKind::Folder
    } else {
        PageKind::Article
    };
    ParsedDocument {
        title: title.to_string(),
        label: title.to_string(),
        url_path: url_path.to_string(),
        kind,
        ..Default::default()
    }
}

#[test]
fn test_root_level_article_included_in_article_map() {
    // 友链.md builds to 友链/index.html with is_index=false (it's an article, not a folder note)
    let documents = vec![make_doc("友链", "友链/index.html", false)];
    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    assert!(
        map.is_article("友链/"),
        "Root-level article should be included in article-map"
    );
}

#[test]
fn test_folder_index_excluded_from_article_map() {
    // 文字/海港诸风物/index.md is a folder note (is_index=true)
    let documents = vec![make_doc("海港诸风物", "文字/海港诸风物/index.html", true)];
    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    assert!(
        !map.is_article("文字/海港诸风物/"),
        "Folder index page should NOT be in article-map"
    );
}

#[test]
fn test_top_level_folder_index_excluded() {
    // 文字/index.md is a top-level folder index (is_index=true)
    let documents = vec![make_doc("文字", "文字/index.html", true)];
    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    assert!(
        !map.is_article("文字/"),
        "Top-level folder index should NOT be in article-map"
    );
}

#[test]
fn test_deep_article_included() {
    // A deep article like 文字/游记/某篇/index.html with is_index=false
    let documents = vec![make_doc("某篇", "文字/游记/某篇/index.html", false)];
    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    assert!(
        map.is_article("文字/游记/某篇/"),
        "Deep article should be included in article-map"
    );
}

#[test]
fn test_build_article_map_special_character_filenames() {
    // Regression test: filenames with special characters (fullwidth colon,
    // spaces, fullwidth comma) get slugified in URL paths, so the
    // reconstructed source path won't match the actual file on disk.
    // build_article_map must NOT rely on re-reading the source file.
    let temp_dir = TempDir::new().unwrap();
    let source_path = temp_dir.path();

    // Create directory structure but DO NOT create the source .md files
    // that the slug-based path reconstruction would expect. The real files
    // have special characters that don't match the slugified URL path.
    let articles_dir = source_path.join("articles");
    fs::create_dir_all(&articles_dir).unwrap();

    // File: "白海星：一个童话.md" but slug becomes "白海星-一个童话"
    // File: "潮汐算法 ，全民基本休假，与可折叠的世界观.md" but slug converts spaces/commas
    // File: "通过港口费法治理 Matters 标签.md" but slug converts spaces
    // We intentionally do NOT create these files — that's the bug scenario.

    let documents = vec![
        ParsedDocument {
            title: "白海星：一个童话".to_string(),
            label: "白海星：一个童话".to_string(),
            content: "# 白海星：一个童话\n\n故事内容".to_string(),
            html_content: "<h1>白海星：一个童话</h1><p>故事内容</p>".to_string(),
            url_path: "articles/白海星-一个童话/index.html".to_string(),
            date: Some("2024-03-01".to_string()),
            slug: "白海星-一个童话".to_string(),
            permalink: "/articles/白海星-一个童话".to_string(),
            kind: PageKind::Article,
            uid: Some("abc12345".to_string()),
            ..Default::default()
        },
        ParsedDocument {
            title: "通过港口费法治理 Matters 标签".to_string(),
            label: "通过港口费法治理 Matters 标签".to_string(),
            content: "# 通过港口费法治理\n\n内容".to_string(),
            html_content: "<h1>通过港口费法治理</h1><p>内容</p>".to_string(),
            url_path: "articles/通过港口费法治理-matters-标签/index.html".to_string(),
            date: Some("2024-02-15".to_string()),
            slug: "通过港口费法治理-matters-标签".to_string(),
            permalink: "/articles/通过港口费法治理-matters-标签".to_string(),
            kind: PageKind::Article,
            uid: Some("def67890".to_string()),
            ..Default::default()
        },
    ];

    let (mut map, shards) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    let folder = TempDir::new().unwrap();
    crate::build::scan::article_bodies::store_bodies(folder.path(), &mut map, &shards).unwrap();

    // Both articles MUST be in the map even though no source .md files
    // exist at the slug-derived paths
    assert_eq!(
        map.articles.len(),
        2,
        "Both special-character articles should be in the map"
    );

    // Check first article
    let article1 = map
        .articles
        .get("articles/白海星-一个童话/")
        .expect("Article with fullwidth colon in original filename should be in map");
    assert_eq!(article1.title, "白海星：一个童话");
    assert_eq!(
        map.body_of(article1).unwrap().html_content.as_deref(),
        Some("<h1>白海星：一个童话</h1><p>故事内容</p>")
    );
    assert_eq!(article1.date, Some("2024-03-01".to_string()));
    assert_eq!(article1.uid, Some("abc12345".to_string()));

    // Check second article
    let article2 = map
        .articles
        .get("articles/通过港口费法治理-matters-标签/")
        .expect("Article with spaces in original filename should be in map");
    assert_eq!(article2.title, "通过港口费法治理 Matters 标签");
    assert_eq!(article2.uid, Some("def67890".to_string()));
}

// ===== Tests for parse_frontmatter() =====

#[test]
fn test_parse_frontmatter_basic() {
    let content = "---\ntitle: Hello\ndate: 2024-01-15\n---\n\n# Content";
    let fm = parse_frontmatter(content);
    assert_eq!(fm.get("title"), Some(&Value::String("Hello".into())));
    assert_eq!(fm.get("date"), Some(&Value::String("2024-01-15".into())));
}

#[test]
fn test_parse_frontmatter_with_tags_array() {
    let content = "---\ntitle: Test\ntags:\n  - rust\n  - wasm\n---\n\nBody";
    let fm = parse_frontmatter(content);
    assert_eq!(
        fm.get("tags"),
        Some(&Value::Array(vec![
            Value::String("rust".into()),
            Value::String("wasm".into()),
        ]))
    );
}

#[test]
fn test_parse_frontmatter_with_syndicated_array() {
    let content = "---\ntitle: My Post\nsyndicated:\n  - https://matters.town/@user/123\n  - https://medium.com/post/456\n---\n\nBody";
    let fm = parse_frontmatter(content);
    let syndicated = fm.get("syndicated").unwrap();
    assert!(syndicated.is_array());
    let arr = syndicated.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(
        arr[0],
        Value::String("https://matters.town/@user/123".into())
    );
}

#[test]
fn test_parse_frontmatter_with_cover_string() {
    let content = "---\ntitle: Photo Post\ncover: https://example.com/photo.jpg\n---\n\nBody";
    let fm = parse_frontmatter(content);
    assert_eq!(
        fm.get("cover"),
        Some(&Value::String("https://example.com/photo.jpg".into()))
    );
}

#[test]
fn test_parse_frontmatter_no_frontmatter() {
    let content = "# Just a heading\n\nNo frontmatter here.";
    let fm = parse_frontmatter(content);
    assert!(fm.is_empty());
}

#[test]
fn test_parse_frontmatter_empty_frontmatter() {
    let content = "---\n---\n\nBody";
    let fm = parse_frontmatter(content);
    assert!(fm.is_empty());
}

#[test]
fn test_parse_frontmatter_malformed_yaml() {
    let content = "---\ntitle: [unclosed bracket\n---\n\nBody";
    let fm = parse_frontmatter(content);
    // Malformed YAML should return empty HashMap, not panic
    assert!(fm.is_empty());
}

#[test]
fn test_parse_frontmatter_with_bom() {
    let content = "\u{feff}---\ntitle: BOM Test\n---\n\nBody";
    let fm = parse_frontmatter(content);
    assert_eq!(fm.get("title"), Some(&Value::String("BOM Test".into())));
}

#[test]
fn test_parse_frontmatter_boolean_and_number_values() {
    let content = "---\ndraft: true\nweight: 10\n---\n\nBody";
    let fm = parse_frontmatter(content);
    assert_eq!(fm.get("draft"), Some(&Value::Bool(true)));
    assert_eq!(fm.get("weight"), Some(&Value::Number(10.into())));
}

#[test]
fn test_parse_frontmatter_crlf_line_endings() {
    // Windows-created files use \r\n line endings
    let content = "---\r\ntitle: CRLF Test\r\ntags:\r\n  - one\r\n  - two\r\n---\r\n\r\n# Content";
    let fm = parse_frontmatter(content);
    assert_eq!(fm.get("title"), Some(&Value::String("CRLF Test".into())));
    assert_eq!(
        fm.get("tags"),
        Some(&Value::Array(vec![
            Value::String("one".into()),
            Value::String("two".into()),
        ]))
    );
}

#[test]
fn test_parse_frontmatter_closing_delimiter_with_whitespace() {
    // Closing delimiter may have leading/trailing whitespace
    let content = "---\ntitle: Spaced\n  ---  \n\n# Content";
    let fm = parse_frontmatter(content);
    assert_eq!(fm.get("title"), Some(&Value::String("Spaced".into())));
}

#[test]
fn test_parse_frontmatter_closing_delimiter_with_leading_spaces() {
    // Closing delimiter with only leading spaces (no trailing)
    let content = "---\ntitle: Indented Close\n   ---\n\nBody";
    let fm = parse_frontmatter(content);
    assert_eq!(
        fm.get("title"),
        Some(&Value::String("Indented Close".into()))
    );
}

#[test]
fn test_parse_frontmatter_crlf_with_whitespace_delimiter() {
    // Combine both: CRLF line endings AND whitespace around closing delimiter
    let content = "---\r\ntitle: Both Issues\r\n  ---  \r\n\r\nBody";
    let fm = parse_frontmatter(content);
    assert_eq!(fm.get("title"), Some(&Value::String("Both Issues".into())));
}

// ===== Tests for extract_tags() =====

#[test]
fn test_extract_tags_from_frontmatter() {
    let mut fm = std::collections::BTreeMap::new();
    fm.insert(
        "tags".to_string(),
        Value::Array(vec![
            Value::String("rust".into()),
            Value::String("wasm".into()),
        ]),
    );
    let tags = extract_tags(&fm);
    assert_eq!(tags, vec!["rust".to_string(), "wasm".to_string()]);
}

#[test]
fn test_extract_tags_missing() {
    let fm = std::collections::BTreeMap::new();
    let tags = extract_tags(&fm);
    assert!(tags.is_empty());
}

#[test]
fn test_extract_tags_not_array() {
    let mut fm = std::collections::BTreeMap::new();
    fm.insert("tags".to_string(), Value::String("not-an-array".into()));
    let tags = extract_tags(&fm);
    assert!(tags.is_empty());
}

// ===== Tests for build_article_map field population =====

#[test]
fn test_build_article_map_populates_source_path() {
    let documents = vec![ParsedDocument {
        title: "Test".to_string(),
        label: "Test".to_string(),
        url_path: "posts/test/index.html".to_string(),
        slug: "test".to_string(),
        permalink: "/posts/test".to_string(),
        kind: PageKind::Article,
        source_path: Some("posts/test-article.md".to_string()),
        ..Default::default()
    }];

    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    let article = map.articles.get("posts/test/").unwrap();
    assert_eq!(article.source_path, "posts/test-article.md");
}

#[test]
fn test_build_article_map_source_path_defaults_to_empty() {
    // When source_path is None, should default to empty string
    let documents = vec![make_doc("Test", "posts/test/index.html", false)];
    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    let article = map.articles.get("posts/test/").unwrap();
    assert_eq!(article.source_path, "");
}

#[test]
fn test_build_article_map_populates_frontmatter_and_tags() {
    // Simulate a ParsedDocument with raw_frontmatter populated
    let mut raw_fm = std::collections::BTreeMap::new();
    raw_fm.insert("title".to_string(), Value::String("My Post".into()));
    raw_fm.insert(
        "tags".to_string(),
        Value::Array(vec![
            Value::String("rust".into()),
            Value::String("web".into()),
        ]),
    );
    raw_fm.insert(
        "syndicated".to_string(),
        Value::Array(vec![Value::String("https://matters.town/@user/123".into())]),
    );
    raw_fm.insert(
        "cover".to_string(),
        Value::String("https://example.com/cover.jpg".into()),
    );

    let documents = vec![ParsedDocument {
        title: "My Post".to_string(),
        label: "My Post".to_string(),
        content: "Body text".to_string(),
        html_content: "<p>Body text</p>".to_string(),
        url_path: "posts/my-post/index.html".to_string(),
        date: Some("2024-06-01".to_string()),
        slug: "my-post".to_string(),
        permalink: "/posts/my-post".to_string(),
        cover: Some("https://example.com/cover.jpg".to_string()),
        tags: Some(vec!["rust".into(), "web".into()]),
        kind: PageKind::Article,
        uid: Some("abc123".to_string()),
        source_path: Some("posts/my-post.md".to_string()),
        raw_frontmatter: raw_fm,
        ..Default::default()
    }];

    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    let article = map.articles.get("posts/my-post/").unwrap();

    // source_path should be populated
    assert_eq!(article.source_path, "posts/my-post.md");

    // frontmatter should contain all raw fields including syndicated
    assert_eq!(
        article.frontmatter.get("title"),
        Some(&Value::String("My Post".into()))
    );
    assert_eq!(
        article.frontmatter.get("cover"),
        Some(&Value::String("https://example.com/cover.jpg".into()))
    );
    let syndicated = article.frontmatter.get("syndicated").unwrap();
    assert!(syndicated.is_array());
    assert_eq!(
        syndicated.as_array().unwrap()[0],
        Value::String("https://matters.town/@user/123".into())
    );

    // tags should be extracted from frontmatter
    assert_eq!(article.tags, vec!["rust".to_string(), "web".to_string()]);
}

#[test]
fn test_build_article_map_empty_frontmatter_gives_empty_tags() {
    // When raw_frontmatter is empty, tags should be empty
    let documents = vec![make_doc("Test", "posts/test/index.html", false)];
    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &Default::default(), &Default::default());
    let article = map.articles.get("posts/test/").unwrap();
    assert!(article.tags.is_empty());
    assert!(article.frontmatter.is_empty());
}

#[test]
fn test_build_article_map_resolves_cover_paths_through_dir_overrides() {
    // Cover paths in frontmatter should be resolved through dir_overrides
    // so plugins receive URL-ready paths, not source paths with Chinese names.
    let mut doc = make_doc("Review", "writings/reviews/tools/index.html", false);
    doc.raw_frontmatter.insert(
        "cover".to_string(),
        Value::String("图片/配图/286b63.jpg".to_string()),
    );
    doc.cover = Some("图片/配图/286b63.jpg".to_string());

    let mut dir_overrides = HashMap::new();
    dir_overrides.insert("图片".to_string(), "image".to_string());
    dir_overrides.insert("图片/配图".to_string(), "assets".to_string());

    let documents = vec![doc];
    let (map, _) = build_article_map(&documents, &[], &dir_overrides, &[], &[], &Default::default(), &Default::default());
    let article = map.articles.get("writings/reviews/tools/").unwrap();

    assert_eq!(
        article.frontmatter.get("cover"),
        Some(&Value::String("image/assets/286b63.jpg".to_string())),
        "Cover path should be resolved through dir_overrides"
    );
}

#[test]
fn article_map_persists_kinds_and_fields_with_members() {
    // A three-field kind where one term is reached through two of the three
    // fields: the persisted summary must name exactly those two, in the
    // kind's own field order, so the editor can pick a claim field without
    // re-deriving anything.
    use crate::build::terms::{derive_terms, TermKind};

    let kinds = vec![TermKind { sort: Vec::new(), roles: Default::default(), values: Default::default(), lang: String::new(),
        cards: false,
        key: "people".to_string(),
        fields: vec![
            "author".to_string(),
            "editor".to_string(),
            "jury".to_string(),
        ],
        title: "People".to_string(),
        titles: Vec::new(), counts: Vec::new(), is_place: false, parents: Default::default(), explorer: None, line: None, slugs: Default::default(),
    }];

    let mut documents = vec![
        make_doc("A Piece", "posts/a-piece/index.html", false),
        make_doc("A Season", "seasons/one/index.html", false),
    ];
    documents[0].author = vec!["Ada Lin".to_string()];
    documents[1].jury = vec!["Ada Lin".to_string()];

    let terms = derive_terms(&mut documents, kinds.clone());
    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &terms, &Default::default());

    assert_eq!(map.kinds, kinds, "the kinds table must be persisted as-is");
    assert_eq!(
        map.fields_with_members.get("people/ada-lin").map(Vec::as_slice),
        Some(["author".to_string(), "jury".to_string()].as_slice()),
        "only the fields with a member, in kind.fields order: {:?}",
        map.fields_with_members
    );
}

#[test]
fn article_map_omits_a_term_no_field_claims_a_member_for() {
    // A claimed term page whose person is named nowhere else has no member
    // through any field. No entry at all, so the editor's `.get()` miss and
    // its fallback-to-`fields[0]` branch agree.
    use crate::build::terms::{derive_terms, TermKind};

    let kinds = vec![TermKind { sort: Vec::new(), roles: Default::default(), values: Default::default(), lang: String::new(),
        cards: false,
        key: "people".to_string(),
        fields: vec!["author".to_string(), "editor".to_string()],
        title: "People".to_string(),
        titles: Vec::new(), counts: Vec::new(), is_place: false, parents: Default::default(), explorer: None, line: None, slugs: Default::default(),
    }];

    let mut documents = vec![make_doc("Sam Okafor", "people/sam-okafor/index.html", false)];
    documents[0].author_page = Some(moss_core::terms::TermClaim::UseTitle);

    let terms = derive_terms(&mut documents, kinds);
    let (map, _) = build_article_map(&documents, &[], &HashMap::new(), &[], &[], &terms, &Default::default());

    assert!(
        map.terms.contains_key("people/sam-okafor"),
        "the term itself still exists: {:?}",
        map.terms.keys().collect::<Vec<_>>()
    );
    assert!(
        !map.fields_with_members.contains_key("people/sam-okafor"),
        "a term whose only page is its own self-reference has no member field"
    );
}

#[test]
fn test_build_article_map_leaves_http_covers_unchanged() {
    // HTTP/HTTPS cover URLs should not be modified by dir_overrides
    let mut doc = make_doc("Post", "blog/post/index.html", false);
    doc.raw_frontmatter.insert(
        "cover".to_string(),
        Value::String("https://example.com/cover.jpg".to_string()),
    );
    doc.cover = Some("https://example.com/cover.jpg".to_string());

    let dir_overrides = HashMap::new();
    let documents = vec![doc];
    let (map, _) = build_article_map(&documents, &[], &dir_overrides, &[], &[], &Default::default(), &Default::default());
    let article = map.articles.get("blog/post/").unwrap();

    assert_eq!(
        article.frontmatter.get("cover"),
        Some(&Value::String("https://example.com/cover.jpg".to_string())),
        "HTTP cover URLs should remain unchanged"
    );
}
