//! sitemap.xml (Sitemap Protocol 0.9) from the site's pages. robots.txt is
//! `robots.rs`.

/// A page entry for the sitemap.
pub struct SitemapEntry {
    /// Relative URL path (e.g., "posts/hello/index.html")
    pub url_path: String,
    /// Optional last-modified date in YYYY-MM-DD format
    pub lastmod: Option<String>,
}

/// Whether a raw `.html` file's head carries a `<meta name="robots">` or
/// `<meta name="googlebot">` with a `noindex` or `none` token. Read until the
/// body starts, at most 4 MiB; past that, or on a read error, the page counts
/// as noindex, so a tag that was not seen never publishes a hidden address.
pub(crate) fn declares_noindex(path: &std::path::Path) -> bool {
    read_head_at(path).noindex
}

/// [`read_head`] of a file; one that cannot be opened is unreadable.
pub(crate) fn read_head_at(path: &std::path::Path) -> HeadFacts {
    std::fs::File::open(path).map_or_else(|_| HeadFacts::unreadable(), read_head)
}

/// [`declares_noindex`] over a page already open or in memory.
pub(crate) fn head_declares_noindex(page: impl std::io::Read) -> bool {
    read_head(page).noindex
}

/// What a raw `.html` page's head says about itself, as far as moss reads it.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct HeadFacts {
    /// See [`declares_noindex`]; also true for a head that could not be read.
    pub noindex: bool,
    pub title: Option<String>,
    pub description: Option<String>,
    pub og_image: Option<String>,
    pub og_url: Option<String>,
}

impl HeadFacts {
    pub(crate) fn unreadable() -> Self {
        HeadFacts { noindex: true, ..HeadFacts::default() }
    }
}

/// Read a page's head in one pass, until the body starts, at most 4 MiB.
pub(crate) fn read_head(mut page: impl std::io::Read) -> HeadFacts {
    use crate::build::markdown::html_post::html_reader;
    use lol_html::{element, text, Settings};
    use std::cell::{Cell, RefCell};

    const LIMIT: usize = 4 << 20;
    let facts = RefCell::new(HeadFacts::default());
    let title = RefCell::new(String::new());
    let (title_over, head_over) = (Cell::new(false), Cell::new(false));
    let mut rewriter = html_reader(Settings {
        element_content_handlers: vec![
            element!("meta", |el| {
                if head_over.get() {
                    return Ok(());
                }
                let content = el.get_attribute("content").map(|c| moss_core::html_entities::decode(&c));
                let mut f = facts.borrow_mut();
                if let Some(name) = el.get_attribute("name") {
                    let for_crawlers = name.eq_ignore_ascii_case("robots") || name.eq_ignore_ascii_case("googlebot");
                    let blocks = content.as_deref().is_some_and(|c| {
                        c.split(|ch: char| ch == ',' || ch.is_whitespace())
                            .any(|t| t.eq_ignore_ascii_case("noindex") || t.eq_ignore_ascii_case("none"))
                    });
                    if for_crawlers && blocks {
                        f.noindex = true;
                    }
                    if name.eq_ignore_ascii_case("description") && f.description.is_none() {
                        f.description = content.clone();
                    }
                }
                match el.get_attribute("property").as_deref() {
                    Some("og:image") if f.og_image.is_none() => f.og_image = content,
                    Some("og:url") if f.og_url.is_none() => f.og_url = content,
                    _ => {}
                }
                Ok(())
            }),
            // Not `head title`: `<head>` may be left out, and an inline
            // drawing in the body has titles of its own.
            text!("title", |t| {
                if !title_over.get() && !head_over.get() {
                    title.borrow_mut().push_str(t.as_str());
                    title_over.set(t.last_in_text_node());
                }
                Ok(())
            }),
            element!("body", |_| {
                head_over.set(true);
                Ok(())
            }),
        ],
        adjust_charset_on_meta_tag: true,
        ..Settings::default()
    });
    let (mut buf, mut read) = ([0u8; 16384], 0);
    while !head_over.get() {
        if read >= LIMIT {
            return HeadFacts::unreadable();
        }
        match page.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                read += n;
                if rewriter.write(&buf[..n]).is_err() {
                    return HeadFacts::unreadable();
                }
            }
            Err(_) => return HeadFacts::unreadable(),
        }
    }
    drop(rewriter);
    let mut facts = facts.into_inner();
    let title = title.into_inner().split_whitespace().collect::<Vec<_>>().join(" ");
    let title = moss_core::html_entities::decode(&title);
    facts.title = (!title.is_empty()).then_some(title);
    facts
}

/// Generates a sitemap.xml string from page entries.
///
/// # Arguments
/// * `entries` - Page entries with URL paths and optional dates
/// * `site_url` - Base URL of the site (e.g., "https://example.com")
pub fn generate_sitemap(entries: &[SitemapEntry], site_url: &str) -> String {
    let base = site_url.trim_end_matches('/');

    // Sort: root first, then alphabetical
    let mut sorted: Vec<&SitemapEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| {
        let a_is_root = a.url_path == "index.html";
        let b_is_root = b.url_path == "index.html";
        match (a_is_root, b_is_root) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.url_path.cmp(&b.url_path),
        }
    });

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");

    for entry in sorted {
        // The host serves `x/index.html` at `x/` but a static `foo.html` only at
        // `foo.html`, so the extension stays on every path that is not a directory index.
        let full_url = match entry.url_path.strip_suffix("index.html") {
            Some("") => format!("{}/", base),
            Some(dir) if dir.ends_with('/') => format!("{}/{}", base, dir),
            _ => format!("{}/{}", base, entry.url_path),
        };

        xml.push_str("<url>\n");
        xml.push_str(&format!("<loc>{}</loc>\n", moss_core::media::xml_escape(&full_url)));
        if let Some(ref date) = entry.lastmod {
            xml.push_str(&format!("<lastmod>{}</lastmod>\n", moss_core::media::xml_escape(date)));
        }
        xml.push_str("</url>\n");
    }

    xml.push_str("</urlset>");
    xml
}

/// The sitemap entries for `pages`, the served paths of the pages a build
/// produced. Leaves out a page whose document keeps it out of listings, and a
/// linkblog page (an absolute `external_url:`): its canonical home is
/// elsewhere on the web, and listing the local URL beside the canonical tag
/// would split crawler attention between two URLs claiming the same content.
pub(crate) fn entries_for_pages<'a>(
    pages: impl IntoIterator<Item = &'a String>,
    documents: &[crate::build::types::ParsedDocument],
) -> Vec<SitemapEntry> {
    // The first document supplies the date, even when absent. Any document
    // with a different canonical home or a listing restriction vetoes the URL.
    let mut by_path = std::collections::HashMap::with_capacity(documents.len());
    for doc in documents {
        let path = doc.url_path.as_str();
        if doc.is_home_here() {
            by_path.entry(path).or_insert(Some(doc));
        } else {
            by_path.insert(path, None);
        }
    }

    pages
        .into_iter()
        .filter(|k| !crate::build::served_path::is_not_found_address(k))
        .filter_map(|url_path| {
            let lastmod = match by_path.get(url_path.as_str()) {
                Some(Some(doc)) => doc.date.clone(),
                Some(None) => return None,
                None => None,
            };
            Some(SitemapEntry { url_path: url_path.clone(), lastmod })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_address_keeps_its_first_date_unless_any_document_excludes_it() {
        use crate::build::types::ParsedDocument;
        let page = |path: &str, date: Option<&str>, guest| ParsedDocument {
            url_path: path.into(),
            date: date.map(String::from),
            guest,
            kind: moss_core::PageKind::Article,
            ..Default::default()
        };
        let date = Some("2026-01-02");
        let docs = [
            page("first.html", date, false), page("first.html", None, false),
            page("undated.html", None, false), page("undated.html", date, false),
            page("hidden.html", date, true), page("hidden.html", date, false),
            page("guest.html", date, false), page("guest.html", date, true),
        ];
        let paths = ["undated.html", "hidden.html", "404.html", "first.html", "guest.html",
            "404/index.html", "raw.html", "first.html"].map(String::from);
        let entries = entries_for_pages(&paths, &docs);
        let rows: Vec<_> = entries.iter().map(|e| (e.url_path.as_str(), e.lastmod.as_deref())).collect();
        assert_eq!(rows, [("undated.html", None), ("first.html", date), ("raw.html", None), ("first.html", date)]);
    }

    #[test]
    fn test_generates_valid_xml_structure() {
        let entries = vec![
            SitemapEntry {
                url_path: "posts/first-post/index.html".to_string(),
                lastmod: Some("2025-01-15".to_string()),
            },
        ];

        let sitemap = generate_sitemap(&entries, "https://example.com");

        assert!(sitemap.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(sitemap.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"));
        assert!(sitemap.contains("</urlset>"));
    }

    #[test]
    fn test_includes_all_pages_with_correct_urls() {
        let entries = vec![
            SitemapEntry {
                url_path: "index.html".to_string(),
                lastmod: None,
            },
            SitemapEntry {
                url_path: "about.html".to_string(),
                lastmod: None,
            },
            SitemapEntry {
                url_path: "posts/hello/index.html".to_string(),
                lastmod: None,
            },
        ];

        let sitemap = generate_sitemap(&entries, "https://example.com");

        // Root index.html -> site root
        assert!(sitemap.contains("<loc>https://example.com/</loc>"));
        // about.html -> /about.html (the host serves no extensionless address)
        assert!(sitemap.contains("<loc>https://example.com/about.html</loc>"));
        // posts/hello/index.html -> /posts/hello/
        assert!(sitemap.contains("<loc>https://example.com/posts/hello/</loc>"));
    }

    #[test]
    fn test_static_html_page_keeps_extension_in_sitemap() {
        let entries = vec![
            SitemapEntry {
                url_path: "index.html".to_string(),
                lastmod: None,
            },
            SitemapEntry {
                url_path: "docs/index.html".to_string(),
                lastmod: None,
            },
            SitemapEntry {
                url_path: "ui/editor.html".to_string(),
                lastmod: None,
            },
        ];

        let sitemap = generate_sitemap(&entries, "https://example.com");

        assert!(sitemap.contains("<loc>https://example.com/</loc>"));
        assert!(sitemap.contains("<loc>https://example.com/docs/</loc>"));
        assert!(sitemap.contains("<loc>https://example.com/ui/editor.html</loc>"));
        assert!(!sitemap.contains("<loc>https://example.com/ui/editor</loc>"));
    }

    #[test]
    fn test_lastmod_present_only_when_date_exists() {
        let entries = vec![
            SitemapEntry {
                url_path: "posts/dated/index.html".to_string(),
                lastmod: Some("2025-03-01".to_string()),
            },
            SitemapEntry {
                url_path: "about.html".to_string(),
                lastmod: None,
            },
        ];

        let sitemap = generate_sitemap(&entries, "https://example.com");

        // Dated page should have lastmod
        assert!(sitemap.contains("<lastmod>2025-03-01</lastmod>"));
        // Count lastmod occurrences — should be exactly 1
        let lastmod_count = sitemap.matches("<lastmod>").count();
        assert_eq!(lastmod_count, 1, "Only pages with dates should have <lastmod>");
    }

    #[test]
    fn test_escapes_xml_special_characters_in_urls() {
        let entries = vec![
            SitemapEntry {
                url_path: "page&special/index.html".to_string(),
                lastmod: None,
            },
        ];

        let sitemap = generate_sitemap(&entries, "https://example.com");

        assert!(sitemap.contains("&amp;special"));
        assert!(!sitemap.contains("&special"));
    }

    #[test]
    fn test_empty_entries_produces_valid_sitemap() {
        let entries = vec![];
        let sitemap = generate_sitemap(&entries, "https://example.com");

        assert!(sitemap.contains("<urlset"));
        assert!(sitemap.contains("</urlset>"));
        assert!(!sitemap.contains("<url>"));
    }

    #[test]
    fn test_trailing_slash_in_site_url_handled() {
        let entries = vec![
            SitemapEntry {
                url_path: "about.html".to_string(),
                lastmod: None,
            },
        ];

        let sitemap = generate_sitemap(&entries, "https://example.com/");

        // Should not produce double slashes
        assert!(sitemap.contains("<loc>https://example.com/about.html</loc>"));
        assert!(!sitemap.contains("example.com//"));
    }

    #[test]
    fn test_entries_sorted_deterministically() {
        let entries = vec![
            SitemapEntry {
                url_path: "z-page.html".to_string(),
                lastmod: None,
            },
            SitemapEntry {
                url_path: "index.html".to_string(),
                lastmod: None,
            },
            SitemapEntry {
                url_path: "a-page.html".to_string(),
                lastmod: None,
            },
        ];

        let sitemap = generate_sitemap(&entries, "https://example.com");

        // Root (index.html) should come first, then alphabetical
        let root_pos = sitemap.find("https://example.com/</loc>").unwrap();
        let a_pos = sitemap.find("https://example.com/a-page.html</loc>").unwrap();
        let z_pos = sitemap.find("https://example.com/z-page.html</loc>").unwrap();
        assert!(root_pos < a_pos, "Root should come before a-page");
        assert!(a_pos < z_pos, "a-page should come before z-page");
    }
}
