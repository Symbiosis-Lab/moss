//! Integration tests for site-name and asset handling fixes
//!
//! These tests verify:
//! 1. Site name uses index.md title (frontmatter or H1) instead of folder name
//! 2. Static asset directories are copied to output

use std::fs;
use std::path::PathBuf;
use moss_build::moss_paths::MossPaths;

/// Strip staging/ preview annotation attributes from HTML before content assertions.
///
/// staging/ carries `data-source-line`, `data-source-fm`, `data-source-none`,
/// and `data-moss-preview` attributes for editor scroll-sync. These are stripped
/// in deploy-ready output by ship_phase. Content assertions must call this helper
/// to stay portable between staging/ and deploy output.
fn strip_moss_preview_attrs(html: &str) -> String {
    let re_line = regex::Regex::new(r#" data-source-line="\d+""#).unwrap();
    let s = re_line.replace_all(html, "");
    let re_fm = regex::Regex::new(r#" data-source-fm="[^"]*""#).unwrap();
    let s = re_fm.replace_all(&s, "");
    let re_none = regex::Regex::new(r#" data-source-none"#).unwrap();
    let s = re_none.replace_all(&s, "");
    let re_preview = regex::Regex::new(r#" data-moss-preview"#).unwrap();
    let s = re_preview.replace_all(&s, "");
    // data-source-range="<value>" (used on shortcode/embed container elements)
    let re_range = regex::Regex::new(r#" data-source-range="[^"]*""#).unwrap();
    re_range.replace_all(&s, "").into_owned()
}

/// Helper to create a test site and build it using build_sync
fn compile_test_site(site_content: &[(&str, &str)]) -> (PathBuf, PathBuf) {
    compile_test_site_with_binary(site_content, &[])
}

/// Helper variant that also writes binary asset files (e.g. real JPEG
/// bytes for image-pipeline tests).
fn compile_test_site_with_binary(
    site_content: &[(&str, &str)],
    binary_assets: &[(&str, &[u8])],
) -> (PathBuf, PathBuf) {
    // Create temp directory for the test site
    let temp_dir = std::env::temp_dir().join(format!("moss_test_{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&temp_dir).expect("Failed to create temp directory");

    // Create text site files
    for (path, content) in site_content {
        let file_path = temp_dir.join(path);
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent).expect("Failed to create directory");
        }
        fs::write(&file_path, content).expect("Failed to write file");
    }

    // Create binary asset files
    for (path, bytes) in binary_assets {
        let file_path = temp_dir.join(path);
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent).expect("Failed to create directory");
        }
        fs::write(&file_path, bytes).expect("Failed to write binary file");
    }

    // Build the site using the high-level API
    let result = moss::build_sync(&temp_dir.to_string_lossy(), false);
    assert!(result.is_ok(), "Build failed: {:?}", result);

    let output_dir = MossPaths::new(&temp_dir).staging_dir();
    (temp_dir, output_dir)
}

/// Smallest valid JPEG: 1×1 white pixel. Used by image-pipeline tests
/// so the converter doesn't fail SOI-marker validation on Linux CI
/// (macOS happens to be more forgiving but CI is the source of truth).
const TINY_JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00, 0x01,
    0x00, 0x01, 0x00, 0x00, 0xff, 0xdb, 0x00, 0x43, 0x00, 0x08, 0x06, 0x06, 0x07, 0x06, 0x05, 0x08,
    0x07, 0x07, 0x07, 0x09, 0x09, 0x08, 0x0a, 0x0c, 0x14, 0x0d, 0x0c, 0x0b, 0x0b, 0x0c, 0x19, 0x12,
    0x13, 0x0f, 0x14, 0x1d, 0x1a, 0x1f, 0x1e, 0x1d, 0x1a, 0x1c, 0x1c, 0x20, 0x24, 0x2e, 0x27, 0x20,
    0x22, 0x2c, 0x23, 0x1c, 0x1c, 0x28, 0x37, 0x29, 0x2c, 0x30, 0x31, 0x34, 0x34, 0x34, 0x1f, 0x27,
    0x39, 0x3d, 0x38, 0x32, 0x3c, 0x2e, 0x33, 0x34, 0x32, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x01,
    0x00, 0x01, 0x01, 0x01, 0x11, 0x00, 0xff, 0xc4, 0x00, 0x1f, 0x00, 0x00, 0x01, 0x05, 0x01, 0x01,
    0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04,
    0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0xff, 0xc4, 0x00, 0xb5, 0x10, 0x00, 0x02, 0x01, 0x03,
    0x03, 0x02, 0x04, 0x03, 0x05, 0x05, 0x04, 0x04, 0x00, 0x00, 0x01, 0x7d, 0x01, 0x02, 0x03, 0x00,
    0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32,
    0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72,
    0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35,
    0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55,
    0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75,
    0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94,
    0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2,
    0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9,
    0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6,
    0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa, 0xff, 0xda,
    0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3f, 0x00, 0xfb, 0xd0, 0xff, 0xd9,
];

/// Cleanup helper - removes the temp directory
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// =============================================================================
// Site Name Tests
// =============================================================================

#[test]
fn test_site_name_uses_frontmatter_title() {
    let site_content = vec![
        ("index.md", "---\ntitle: \"My Custom Site Name\"\n---\n\nWelcome to my site."),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    // Read generated HTML
    let index_html = fs::read_to_string(output_dir.join("index.html"))
        .expect("Failed to read index.html");

    // Verify site name appears in navigation
    assert!(
        index_html.contains(r#"class="site-name">My Custom Site Name</a>"#),
        "Site name should use frontmatter title. HTML: {}",
        &index_html[..500.min(index_html.len())]
    );
}

#[test]
fn test_site_name_uses_filename_when_no_frontmatter_title() {
    // Per Obsidian-match: site_name NEVER sources from
    // body H1. When index.md has no `title:` frontmatter, the FOLDER name is
    // used — NOT the bare "index" stem (a root index.md is root-aware).
    // The body H1 stays as verbatim content.
    let site_content = vec![
        ("index.md", "# Welcome to My Blog\n\nThis is the homepage."),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    let index_html_raw = fs::read_to_string(output_dir.join("index.html"))
        .expect("Failed to read index.html");
    // Strip staging/ preview annotation attributes before content assertions —
    // staging/ carries data-source-line etc. for scroll sync; ship_phase strips
    // them for deploy-ready output. The site-name and chrome assertions are not
    // sensitive to annotations, but the H1 body assertion is.
    let index_html = strip_moss_preview_attrs(&index_html_raw);

    // site_name uses the FOLDER name, not the body H1 and not the "index" stem.
    assert!(
        !index_html.contains(r#"class="site-name">Welcome to My Blog</a>"#),
        "Site name MUST NOT come from body H1 (Obsidian-match). HTML: {}",
        &index_html[..500.min(index_html.len())]
    );
    // Regression guard: the home `<title>` must NOT be the bare stem
    // "index" — it must be the folder name (here the `moss_test_<uuid>` temp
    // folder, normalized by `filename_text` to "moss test <uuid words>").
    assert!(
        !index_html.contains("<title>index</title>"),
        "Root index.md home title regressed to the 'index' stem. HTML: {}",
        &index_html[..500.min(index_html.len())]
    );
    assert!(
        index_html.contains("<title>moss test "),
        "Root index.md home title must be the folder name. HTML: {}",
        &index_html[..500.min(index_html.len())]
    );
    // The H1 is preserved verbatim in the body content. Body headings carry a trailing permalink anchor, so the exact tail
    // `text</h1>` no longer appears — match the heading opening + text run
    // instead.
    assert!(
        index_html.contains(r#"<h1 id="welcome-to-my-blog">Welcome to My Blog"#),
        "Body H1 must be preserved verbatim. HTML: {}",
        &index_html[..1000.min(index_html.len())]
    );
}

#[test]
fn test_site_name_uses_chinese_title() {
    let site_content = vec![
        ("index.md", "---\ntitle: \"週報\"\n---\n\n看潮水，记风向。"),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    let index_html = fs::read_to_string(output_dir.join("index.html"))
        .expect("Failed to read index.html");

    // Chinese title should be preserved
    assert!(
        index_html.contains(r#"class="site-name">週報</a>"#),
        "Site name should support Chinese characters. HTML: {}",
        &index_html[..500.min(index_html.len())]
    );
}

#[test]
fn test_site_name_fallback_to_folder_name() {
    // When index.md has no title and no H1, fall back to folder name.
    // The filename stem "index" should NOT be used as the site name —
    // it's a filename fallback, not a user-chosen title.
    let site_content = vec![
        ("index.md", "Just some content without title or heading."),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    let index_html = fs::read_to_string(output_dir.join("index.html"))
        .expect("Failed to read index.html");

    // Should fall back to folder name, NOT show "index"
    assert!(
        !index_html.contains(r#"class="site-name">index<"#),
        "Site name should NOT be 'index' (filename fallback). HTML: {}",
        &index_html[..500.min(index_html.len())]
    );
    assert!(
        index_html.contains(r#"class="site-name">"#),
        "Site name element should exist"
    );
}

// =============================================================================
// Asset Copying Tests
// =============================================================================

#[test]
fn test_assets_directory_copied() {
    let site_content = vec![
        ("index.md", "# Home\n\n![image](assets/photo.jpg)"),
        ("assets/photo.jpg", "fake jpeg content"),
        ("assets/subfolder/icon.png", "fake png content"),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    // Verify assets directory exists in output
    let assets_dir = output_dir.join("assets");
    assert!(assets_dir.exists(), "assets directory should be copied to output");

    // Verify files were copied
    assert!(
        output_dir.join("assets/photo.jpg").exists(),
        "assets/photo.jpg should exist in output"
    );
    assert!(
        output_dir.join("assets/subfolder/icon.png").exists(),
        "assets/subfolder/icon.png should exist in output"
    );

    // Verify content was preserved
    let content = fs::read_to_string(output_dir.join("assets/photo.jpg"))
        .expect("Failed to read copied asset");
    assert_eq!(content, "fake jpeg content", "Asset content should be preserved");
}

#[test]
fn test_images_directory_copied() {
    let site_content = vec![
        ("index.md", "# Home\n\n![image](images/photo.jpg)"),
        ("images/photo.jpg", "fake jpeg content"),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    assert!(
        output_dir.join("images/photo.jpg").exists(),
        "images/photo.jpg should exist in output"
    );
}

#[test]
fn test_static_directory_copied() {
    let site_content = vec![
        ("index.md", "# Home"),
        ("static/robots.txt", "User-agent: *"),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    assert!(
        output_dir.join("static/robots.txt").exists(),
        "static/robots.txt should exist in output"
    );
}

#[test]
fn test_public_directory_copied() {
    let site_content = vec![
        ("index.md", "# Home"),
        ("public/favicon.ico", "fake ico content"),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    assert!(
        output_dir.join("public/favicon.ico").exists(),
        "public/favicon.ico should exist in output"
    );
}

#[test]
fn test_no_assets_directory_no_error() {
    // Site without any asset directories should build without errors
    let site_content = vec![
        ("index.md", "# Simple Site\n\nNo assets here."),
    ];

    let (temp_dir, output_dir) = compile_test_site(&site_content);
    let _cleanup = Cleanup(temp_dir);

    // Just verify the site built successfully
    assert!(
        output_dir.join("index.html").exists(),
        "index.html should be generated even without assets"
    );

    // Assets directory is created for the default favicon even when source has no assets/
    assert!(
        output_dir.join("assets/favicon.svg").exists(),
        "default favicon should be written even when source has no assets directory"
    );
}

#[test]
fn test_relative_image_paths_in_nested_articles() {
    let site_content = vec![
        ("index.md", "# Home"),
        ("articles/post.md", "# My Post\n\n![photo](../assets/photo.jpg)"),
    ];
    // Real JPEG bytes — Linux CI's image::open is stricter than macOS
    // and rejects "fake jpeg" with an SOI-marker error, which dropped
    // the asset from the output.
    let binary_assets: &[(&str, &[u8])] = &[("assets/photo.jpg", TINY_JPEG)];

    let (temp_dir, output_dir) = compile_test_site_with_binary(&site_content, binary_assets);
    let _cleanup = Cleanup(temp_dir);

    // Verify the article was generated (pretty URL format)
    assert!(
        output_dir.join("articles/post/index.html").exists(),
        "articles/post/index.html should be generated"
    );

    // The author's `../assets/photo.jpg` resolves to the asset, and the asset
    // is emitted as its *pinned* URL: root-absolute, so the referencing page's
    // depth cannot enter the answer. See tests/pinned_asset_url_test.rs.
    let article_html = fs::read_to_string(output_dir.join("articles/post/index.html"))
        .expect("Failed to read article HTML");

    assert!(
        article_html.contains("src=\"/assets/photo.jpg\""),
        "Relative reference should resolve to the asset's pinned root-absolute \
         URL. IMG LINES: {:?}",
        article_html
            .lines()
            .filter(|l| l.contains("<img"))
            .collect::<Vec<_>>()
    );

    // A depth-relative src is the regression this asset kept suffering: from
    // `/articles/post/` a `../`-spelled path names `/articles/assets/...`,
    // where no bytes exist.
    assert!(
        !article_html.contains("../assets/photo.jpg"),
        "No asset URL may be spelled relative to the referencing page"
    );

    // The URL names bytes that are actually there.
    assert!(
        output_dir.join("assets/photo.jpg").exists(),
        "Asset should be at the path its pinned URL names"
    );
}

// =============================================================================
// Inline image dir slugification with NO dir_overrides
// =============================================================================

/// An override-free site whose body image lives in a spaced/mixed-case asset
/// directory must emit a src that references the *slugified* directory
/// (`My Photos` → `my-photos`), matching the slugified path copy_deferred_assets
/// writes on disk. Before the fix the inline src leaked the raw source folder
/// name (`My%20Photos`) and 404'd, while the physical file (and covers) already
/// used the slug — an inline-vs-cover parity break.
#[test]
fn override_less_site_slugifies_body_image_dir() {
    let site_content = vec![(
        "articles/post.md",
        "---\ntitle: My Post\ncover: \"[[pic.jpg]]\"\n---\n\n![[pic.jpg]]\n",
    )];
    // Real JPEG bytes so Linux CI's stricter image::open keeps the asset.
    let binary_assets: &[(&str, &[u8])] = &[("assets/My Photos/pic.jpg", TINY_JPEG)];

    let (temp_dir, output_dir) = compile_test_site_with_binary(&site_content, binary_assets);
    let _cleanup = Cleanup(temp_dir);

    let article_html = fs::read_to_string(output_dir.join("articles/post/index.html"))
        .expect("Failed to read article HTML");

    // The inline body image src must reference the slugified dir.
    assert!(
        article_html.contains("assets/my-photos/pic.jpg"),
        "Inline body image should reference the slugified asset dir. HTML: {}",
        article_html
    );
    // The raw source folder name (literal or percent-encoded) must NOT survive
    // anywhere in the page — this also asserts inline-vs-cover parity: neither
    // the inline src nor the cover reference may leak `My Photos`.
    assert!(
        !article_html.contains("My Photos") && !article_html.contains("My%20Photos"),
        "No emitted reference may leak the un-slugified source dir. HTML: {}",
        article_html
    );

    // The physical asset lands at the slugified output path.
    assert!(
        output_dir.join("assets/my-photos/pic.jpg").exists(),
        "Asset should be copied to the slugified output path"
    );
}
