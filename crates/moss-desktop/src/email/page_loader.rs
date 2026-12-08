//! The pages a newsletter names: the `:::recent` list and a scope's From name.
//!
//! They are the pages of the site's last publish, at the addresses it serves,
//! so the mail links nothing the site lacks whatever the folder says now.
//! Before a first publish there is nothing to read, and the folder is walked
//! as it is, with the build's own frontmatter reader.

use std::path::Path;

use crate::build::scan::article_map::parse_frontmatter;
use crate::build::types::ParsedDocument;

/// The pages an email may list or name: those the last publish serves, or the
/// folder's own before a first publish.
pub fn load_pages_for_email(project_path: &str) -> Vec<ParsedDocument> {
    let root = Path::new(project_path);
    match moss_build::build::manifest::published_pages(root) {
        Some(published) => served_pages(&published),
        // Goes when every site that can send has a publish with a kept page
        // map: the composer no longer opens before a first publish, and no
        // supported moss publishes without keeping one.
        None => folder_pages(project_path),
    }
}

/// The pages of the last publish, at the addresses the site serves them: an
/// article at its own address, a home or section page at `…/index.html`,
/// which is how `recent::query_posts` and `resolve_site_name_for_scope`
/// already tell a folder's home from an article.
fn served_pages(published: &moss_build::build::manifest::PublishedPages) -> Vec<ParsedDocument> {
    let page = |title: &str, url_path: String| {
        let mut doc = ParsedDocument::default();
        doc.title = title.to_string();
        doc.url_path = url_path;
        doc
    };
    let articles = published.articles().map(|article| {
        let mut doc = page(&article.title, article.url_path.clone());
        doc.date = article.date.clone();
        doc.description = article.frontmatter.get("description").and_then(|v| v.as_str()).map(str::to_string);
        doc
    });
    let index_pages = published.index_pages().map(|(address, title)| page(title, format!("{address}index.html")));
    articles.chain(index_pages).collect()
}

/// The folder's pages as they are now, for a site that has no publish to read.
/// `url_path` is the file's own: `foo.md` is `foo.html`.
///
/// Skips exactly what the build's scan walker skips (`is_excluded_dir_name`:
/// hidden directories including `.moss/build.nosync/`, plus `node_modules`) and the
/// `[editor].attachment_folder` storage the scan treats as non-content.
fn folder_pages(project_path: &str) -> Vec<ParsedDocument> {
    let root = Path::new(project_path);
    if !root.is_dir() {
        return Vec::new();
    }

    // Read once, outside the walk: `filter_entry` runs per directory and this
    // is a config-file read.
    let attachment_folder = crate::build::site_config::load_attachment_folder(project_path);

    let mut out: Vec<ParsedDocument> = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            // The root itself always passes (depth 0). filter_entry applies
            // to the seed too, so a project_path with a leading `.` (or a
            // tempdir starting with `.tmp...` in tests) would otherwise be
            // rejected at the gate, returning zero pages.
            if e.depth() == 0 {
                return true;
            }
            if !e.file_type().is_dir() {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            // Ask the build's own walker, not a copy of it. The copy this
            // replaced still skipped `assets`, `images`, `static`, `public`,
            // `css`, `js` and `fonts` by name — a list the build deliberately
            // emptied out of `EXCLUDED_DIR_NAMES`, so an article the author
            // filed under `images/` published on the site and was invisible to
            // `:::recent`.
            if crate::build::scan::classify::is_excluded_dir_name(&name) {
                return false;
            }
            // Attachment folders are the one place the newsletter still skips
            // that the site scans: they hold a page's images, never its prose.
            let Ok(rel) = e.path().strip_prefix(root) else {
                return true;
            };
            !moss_core::attachment::is_attachment_dir(
                &attachment_folder,
                &moss_core::slug::normalize_separators(&rel.to_string_lossy()),
            )
        })
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        // Windows `strip_prefix` yields backslash-separated relative paths;
        // normalize to `/` so the url_path matches the build convention.
        let rel_str = moss_core::slug::normalize_separators(&rel.to_string_lossy());
        let url_path = md_path_to_url(&rel_str);

        let fm = parse_frontmatter(&content);
        let title = fm
            .get("title")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| filename_stem_title(&rel_str));
        let date = fm.get("date").and_then(|v| v.as_str()).map(str::to_string);
        let description = fm
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::to_string);

        let mut doc = ParsedDocument::default();
        doc.title = title;
        doc.url_path = url_path;
        doc.date = date;
        doc.description = description;
        doc.draft = crate::infra::newsletter::says_draft(&content).then_some(true);
        out.push(doc);
    }

    out
}

/// Convert a relative .md path to the build pipeline's url_path convention.
fn md_path_to_url(rel_path: &str) -> String {
    let p = rel_path.trim_start_matches('/');
    if let Some(stripped) = p.strip_suffix(".md") {
        format!("{stripped}.html")
    } else {
        p.to_string()
    }
}

/// Filename-stem fallback for missing frontmatter title. Mirrors the
/// build's behavior loosely — the build also does title-casing and
/// `home::is_index_stem` filtering, but `:::recent` doesn't surface
/// such pages (it filters out index.html); this fallback is mostly a
/// safety net so the loader doesn't synthesize empty-string titles.
fn filename_stem_title(rel_path: &str) -> String {
    Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn write_md(dir: &Path, rel: &str, frontmatter: &str, body: &str) {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let content = if frontmatter.is_empty() {
            body.to_string()
        } else {
            format!("---\n{frontmatter}\n---\n\n{body}")
        };
        fs::write(&path, content).unwrap();
    }

    #[test]
    fn loads_pages_with_title_date_description() {
        let tmp = TempDir::new().unwrap();
        write_md(
            tmp.path(),
            "posts/a.md",
            "title: Post A\ndate: 2026-05-20\ndescription: First post",
            "Body A",
        );
        let pages = load_pages_for_email(tmp.path().to_str().unwrap());
        let p = pages.iter().find(|p| p.url_path == "posts/a.html").unwrap();
        assert_eq!(p.title, "Post A");
        assert_eq!(p.date, Some("2026-05-20".into()));
        assert_eq!(p.description, Some("First post".into()));
    }

    #[test]
    fn url_path_matches_build_convention() {
        let tmp = TempDir::new().unwrap();
        write_md(tmp.path(), "posts/a.md", "title: A", "");
        write_md(tmp.path(), "section/index.md", "title: Section", "");
        write_md(tmp.path(), "index.md", "title: Home", "");
        let pages = load_pages_for_email(tmp.path().to_str().unwrap());
        let urls: Vec<&str> = pages.iter().map(|p| p.url_path.as_str()).collect();
        assert!(urls.contains(&"posts/a.html"));
        assert!(urls.contains(&"section/index.html"));
        assert!(urls.contains(&"index.html"));
    }

    fn titles_of(root: &std::path::Path) -> Vec<String> {
        load_pages_for_email(root.to_str().unwrap())
            .into_iter()
            .map(|p| p.title)
            .collect()
    }

    #[test]
    fn skips_what_the_build_skips() {
        let tmp = TempDir::new().unwrap();
        write_md(tmp.path(), ".moss/build.nosync/foo.md", "title: Hidden", "");
        write_md(tmp.path(), "node_modules/bar.md", "title: Vendor", "");
        write_md(tmp.path(), "real.md", "title: Real", "");
        let titles = titles_of(tmp.path());
        assert!(titles.iter().any(|t| t == "Real"));
        assert!(!titles.iter().any(|t| t == "Hidden"));
        assert!(!titles.iter().any(|t| t == "Vendor"));
    }

    #[test]
    fn a_folder_named_assets_is_content_until_the_setting_says_otherwise() {
        // The loader does not skip `assets` (or `images`, `static`, `public`,
        // `css`, `js`, `fonts`) by name: an article filed under `images/` would
        // publish on the site yet be invisible to `:::recent`. What decides is
        // the same setting the build reads, so the two cannot disagree.
        let tmp = TempDir::new().unwrap();
        write_md(tmp.path(), "assets/baz.md", "title: Asset", "");
        assert!(titles_of(tmp.path()).iter().any(|t| t == "Asset"));

        let moss = tmp.path().join(".moss");
        std::fs::create_dir_all(&moss).unwrap();
        std::fs::write(
            moss.join("config.toml"),
            "[editor]\nattachment_folder = \"assets\"\n",
        )
        .unwrap();
        assert!(!titles_of(tmp.path()).iter().any(|t| t == "Asset"));
    }

    #[test]
    fn missing_title_falls_back_to_filename_stem() {
        let tmp = TempDir::new().unwrap();
        write_md(tmp.path(), "untitled.md", "", "just a body");
        let pages = load_pages_for_email(tmp.path().to_str().unwrap());
        let p = pages
            .iter()
            .find(|p| p.url_path == "untitled.html")
            .unwrap();
        assert_eq!(p.title, "untitled");
    }

    #[test]
    fn nonexistent_path_returns_empty() {
        let pages = load_pages_for_email("/nonexistent/path/here");
        assert!(pages.is_empty());
    }
}
