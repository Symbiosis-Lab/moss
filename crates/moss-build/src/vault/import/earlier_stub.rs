//! The placeholder page earlier imports wrote for a page they could not
//! fetch. No import writes one now; this reads them so a re-import can clear
//! the ones nobody has touched and leave the ones somebody has.

/// What an earlier import wrote in a stub's body, before the reason and address.
const OPENING: &str = "This page could not be imported.\n\n**Reason:** ";

/// Whether `text` is a stub exactly as an earlier import wrote it: the four
/// fields it set and the one body it had, with nothing added or changed.
pub(crate) fn is_untouched(text: &str) -> bool {
    use moss_core::frontmatter::{frontmatter_map, frontmatter_span, value_as_string};
    let Some(span) = frontmatter_span(text) else { return false };
    let fields = frontmatter_map(text);
    let field = |key: &str| fields.get(key).and_then(value_as_string);
    let (Some(reason), Some(address)) = (field("scrape_error"), field("external_url")) else { return false };
    fields.len() == 4
        && field("title").as_deref() == Some("Page Unavailable")
        && fields.get("listed").and_then(|v| v.as_bool()) == Some(false)
        && text.get(span.body..) == Some(format!("\n{OPENING}{reason}\n\n[View original page]({address})").as_str())
}

#[cfg(test)]
mod tests {
    use super::is_untouched;

    /// Written by the renderer this module replaced.
    const EARLIER: &str = include_str!("../../../tests/fixtures/earlier-import-stub.md");

    #[test]
    fn a_stub_as_an_earlier_import_wrote_it_is_untouched() {
        assert!(is_untouched(EARLIER));
    }

    #[test]
    fn any_change_to_the_fields_or_the_body_makes_it_the_persons() {
        for edited in [
            format!("{EARLIER}\n\nMoved to the new shop.\n"),
            format!("{EARLIER}\n"),
            EARLIER.replace("Page Unavailable", "Old post"),
            EARLIER.replace("listed: false", "listed: true"),
            EARLIER.replace("listed: false\n", "listed: false\nnav: true\n"),
            EARLIER.replace("This page could not", "This page can not"),
            EARLIER.replace("(https://example.test/old-post/)", "(https://example.test/other/)"),
            EARLIER.replace("**Reason:** 404 Not Found", "**Reason:** gone"),
        ] {
            assert!(!is_untouched(&edited), "{edited}");
        }
    }
}
