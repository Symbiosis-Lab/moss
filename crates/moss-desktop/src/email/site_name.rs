//! Per-scope From-name resolution for newsletter sends.
//!
//! For a single-language site (no scope or scope=""): returns the root
//! homepage's title (mirrors the build's site_name computation
//! in `moss_build`'s render stage).
//!
//! For multi-language sites with scope="en" / "zh" / etc.: looks up the
//! homepage at `{scope}/index.html` and returns its title. Falls back to
//! the root site_name when the scoped homepage is missing or its title
//! is a filename-stem fallback (matches the root lookup's filter).
//!
//! `email_send_article` threads `pages` through, which lets this helper do the
//! lookup.

use crate::build::types::ParsedDocument;

/// Look up the From-name for an email send in the given scope.
///
/// `pages` is the same `&[ParsedDocument]` slice already passed to the
/// newsletter renderer.
/// `root_site_name` is the already-resolved root homepage title (the
/// existing `layout_config.site_name` value).
/// `scope` is `""` for single-lang sites, or `"en"` / `"zh"` etc.
pub fn resolve_site_name_for_scope(
    pages: &[ParsedDocument],
    root_site_name: &str,
    scope: &str,
) -> String {
    if scope.is_empty() {
        return root_site_name.to_string();
    }
    let target_url = format!("{scope}/index.html");
    if let Some(doc) = pages.iter().find(|d| d.url_path == target_url) {
        // Filter out filename-stem fallbacks (same logic as
        // the render stage uses for the root).
        if !moss_core::home::is_index_stem(&doc.title) {
            return doc.title.clone();
        }
    }
    root_site_name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(url: &str, title: &str) -> ParsedDocument {
        let mut d = ParsedDocument::default();
        d.url_path = url.into();
        d.title = title.into();
        d
    }

    #[test]
    fn single_lang_returns_root_site_name() {
        let pages = vec![doc("index.html", "My Site")];
        assert_eq!(
            resolve_site_name_for_scope(&pages, "My Site", ""),
            "My Site"
        );
    }

    #[test]
    fn multi_lang_returns_scoped_homepage_title() {
        let pages = vec![
            doc("index.html", "Chao Xi"),
            doc("en/index.html", "Chao Xi (EN)"),
            doc("zh/index.html", "潮汐"),
        ];
        assert_eq!(
            resolve_site_name_for_scope(&pages, "Chao Xi", "en"),
            "Chao Xi (EN)"
        );
        assert_eq!(
            resolve_site_name_for_scope(&pages, "Chao Xi", "zh"),
            "潮汐"
        );
    }

    #[test]
    fn falls_back_to_root_when_scope_homepage_missing() {
        let pages = vec![doc("index.html", "Chao Xi")];
        assert_eq!(
            resolve_site_name_for_scope(&pages, "Chao Xi", "en"),
            "Chao Xi"
        );
    }

    #[test]
    fn falls_back_when_scope_homepage_title_is_filename_stem() {
        // A scope homepage with title=="index" is the filename fallback —
        // we don't want to emit "index" as the From-name.
        let pages = vec![
            doc("index.html", "Chao Xi"),
            doc("en/index.html", "index"),
        ];
        assert_eq!(
            resolve_site_name_for_scope(&pages, "Chao Xi", "en"),
            "Chao Xi"
        );
    }
}
