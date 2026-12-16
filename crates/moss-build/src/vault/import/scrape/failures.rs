//! The pages a crawl could not import: why, and what the report says about
//! them. A failed page writes no file; it is listed here instead.

use serde::{Deserialize, Serialize};
use specta::Type;

/// Pages that linked to a failed address the report names.
pub(crate) const REPORTED_REFERRERS: usize = 3;

/// Whose breakage a failed page is, which decides whether the import is partial.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum FailureKind {
    /// The source site answers this way every time, a browser included: a
    /// 404 or 410, a redirect loop, a chain of too many hops. A re-run
    /// changes nothing, so the import is not partial for it.
    SourceBroken,
    /// The import did not finish this page: still refused after retries, the
    /// connection failed or timed out, or the page loaded with no content
    /// found. A re-run may change it, so the import is partial.
    Incomplete,
}

/// One page that did not import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PageFailure {
    pub url: String,
    pub kind: FailureKind,
    pub reason: String,
    /// Pages that linked to it, as many as the report names.
    pub linked_from: Vec<String>,
    /// The site's sitemap declared this address.
    pub in_sitemap: bool,
    /// The page loaded, and nothing in it was content.
    pub no_content: bool,
}

impl PageFailure {
    fn line(&self) -> String {
        let why = if self.no_content { "loaded, no content found" } else { self.reason.as_str() };
        let mut line = format!("- {} — {why}", self.url);
        if !self.linked_from.is_empty() {
            line.push_str(&format!("; linked from {}", self.linked_from.join(", ")));
        }
        if self.in_sitemap {
            line.push_str("; listed in sitemap");
        }
        line
    }
}

/// The failures of one kind, in crawl order.
pub fn of_kind(failures: &[PageFailure], kind: FailureKind) -> impl Iterator<Item = &PageFailure> {
    failures.iter().filter(move |f| f.kind == kind)
}

/// The report's sections for a crawl: what is broken on the source site, what
/// to try again, the earlier placeholder pages kept because they were edited,
/// and the pages edited while the import ran.
pub(crate) fn report_sections(failures: &[PageFailure], kept_stubs: &[String], kept_edited: &[String]) -> String {
    let mut out = String::new();
    let mut section = |title: &str, note: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            out.push_str(&format!("## {title}\n\n{note}\n\n{}\n\n", lines.join("\n")));
        }
    };
    section(
        "Broken on the source site",
        "These addresses fail the same way in a browser. No page was written for them. Links to them keep the same address on this site, and the build lists them as dead links.",
        of_kind(failures, FailureKind::SourceBroken).map(PageFailure::line).collect(),
    );
    section(
        "Not imported, try again",
        "The import could not finish these. No page was written for them; running it again may bring them in.",
        of_kind(failures, FailureKind::Incomplete).map(PageFailure::line).collect(),
    );
    section(
        "Earlier placeholder pages kept",
        "An earlier import wrote these for addresses that failed. Kept until their pages load. The ones you edited stay as you left them.",
        kept_stubs.iter().map(|path| format!("- {path}")).collect(),
    );
    section(
        "Edited during the import",
        "These pages changed while the import ran. They stay as you left them.",
        kept_edited.iter().map(|path| format!("- {path}")).collect(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(url: &str, kind: FailureKind) -> PageFailure {
        PageFailure { url: url.into(), kind, reason: "404 Not Found".into(), linked_from: vec!["https://a.test/".into()], in_sitemap: false, no_content: false }
    }

    #[test]
    fn each_kind_gets_its_own_section_and_an_empty_one_is_left_out() {
        let mut busy = failure("https://a.test/busy/", FailureKind::Incomplete);
        busy.no_content = true;
        let text = report_sections(&[failure("https://a.test/gone/", FailureKind::SourceBroken), busy], &[], &[]);
        let (broken, retry) = text.split_once("## Not imported, try again").unwrap();
        assert!(broken.contains("## Broken on the source site") && broken.contains("/gone/ — 404 Not Found; linked from https://a.test/"), "{text}");
        assert!(retry.contains("/busy/ — loaded, no content found"), "{text}");
        assert!(!text.contains("Earlier placeholder pages"), "{text}");
        assert_eq!(report_sections(&[], &[], &[]), "");
    }
}
