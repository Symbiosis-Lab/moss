//! A site's design decisions, read from its home page and written beside the
//! pages the crawl produced.
//!
//! A page's words travel through [`super::converter`]; a site's chrome — its
//! name, its navigation, its logo, its footer, its icon — is not part of any
//! page, so it is read once, from the home page's raw HTML, and written once.
//! [`facts`] reads the chrome (pure, no network), [`footer`] turns the footer
//! into markdown, [`write`] puts the facts where moss looks for them. The look
//! is the second family: [`style`] reads fonts, colours and the type scale
//! from the home page's stylesheets, [`mapping`] turns them into overrides of
//! moss's design tokens, [`theme`] writes those and copies the fonts.
//!
//! Convention, from every migration importer: write only when the file or key
//! is absent. A re-run, or a folder the author already shaped, is never
//! overwritten.
//!
//! The family has a module of its own, not a stage inside the page pipeline:
//! none of it touches a page's body, and each fact is decided from the whole
//! home page rather than from one extracted article.

mod facts;
mod footer;
mod headings;
mod mapping;
mod repeated_tail;
mod style;
mod theme;
mod write;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use specta::Type;

use super::crawl_state::HostPacer;
use super::extractor::post_groups::GroupRow;
use super::fetch::Client;

pub(crate) use facts::{norm_url, NavEntry};
pub(crate) use headings::{read_sized_headings, written_as_headings, SizedHeading};
pub(crate) use repeated_tail::lift_repeated_tail;
pub(crate) use style::has_text_link;
pub(crate) use theme::fetch_sheets;

/// What the import did about one piece of chrome.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum ChromePart {
    /// The home page had none, or it could not be fetched.
    #[default]
    NotFound,
    /// Written by this run.
    Written,
    /// Found, but the folder already had its own: left as it was.
    LeftUnchanged,
    /// The folder's own was left as it was, and this site's says something
    /// else: the two are for the author to merge.
    Differs,
}

/// What a recursive import wrote for the site's chrome and look. All defaults
/// for a run that did not look (a single-page import).
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct ChromeSummary {
    /// True when the crawl read a home page for chrome at all.
    pub ran: bool,
    /// Pages given `nav: true`.
    pub nav_items: usize,
    pub nav: ChromePart,
    pub logo: ChromePart,
    pub footer: ChromePart,
    /// Pages that keep their own footer because the folder's says something else.
    pub footer_pages_kept: usize,
    pub favicon: ChromePart,
    /// The design tokens in `.moss/theme/style.css`.
    pub theme: ChromePart,
    /// Tokens written.
    pub tokens: usize,
    /// Font families copied into `.moss/theme/fonts/`.
    pub fonts: Vec<String>,
    /// What the source's look states that no moss token expresses, one line each.
    pub residuals: Vec<String>,
}

impl ChromeSummary {
    /// The one summary line, `None` when no chrome was looked for.
    pub fn line(&self) -> Option<String> {
        if !self.ran {
            return None;
        }
        let part = |name: &str, p: ChromePart| match p {
            ChromePart::Written => Some(name.to_string()),
            ChromePart::LeftUnchanged => Some(format!("{name} left unchanged")),
            ChromePart::Differs => Some(format!("{name} left unchanged (this site's differs)")),
            ChromePart::NotFound => None,
        };
        let nav = match self.nav {
            ChromePart::Written => Some(format!("nav {} item(s)", self.nav_items)),
            other => part("nav", other),
        };
        let theme = match self.theme {
            ChromePart::Written if self.fonts.is_empty() => Some(format!("design {} token(s)", self.tokens)),
            ChromePart::Written => Some(format!("design {} token(s), font {}", self.tokens, self.fonts.join(", "))),
            other => part("design", other),
        };
        let parts: Vec<String> = [
            nav,
            part("logo", self.logo),
            match self.footer {
                ChromePart::Differs if self.footer_pages_kept > 0 => {
                    Some(format!("footer left unchanged (this site's differs; {} page(s) keep their own)", self.footer_pages_kept))
                }
                other => part("footer", other),
            },
            part("favicon", self.favicon),
            theme,
        ]
        .into_iter()
        .flatten()
        .collect();
        Some(if parts.is_empty() {
            "site chrome: none found".to_string()
        } else {
            format!("site chrome: {}", parts.join(", "))
        })
    }
}

/// One home page, as the crawl saw it.
pub(crate) struct HomePage {
    pub url: String,
    pub html: String,
    /// True when `url` is the site's own start page, whose note carries the
    /// site's name; a fallback first page contributes chrome but no home note.
    pub is_start: bool,
}

/// The home page's stylesheets, and a line for each that could not be read.
#[derive(Default)]
pub(crate) struct HomeSheets {
    sheets: Vec<style::Sheet>,
    notes: Vec<String>,
}

/// Everything one chrome pass needs from the finished crawl.
pub(crate) struct Capture<'a> {
    pub out_dir: &'a Path,
    pub client: &'a Client,
    pub home: &'a HomePage,
    pub sheets: &'a HomeSheets,
    pub keep_title: bool,
    pub assets: Option<&'a super::crawl_state::AssetMap>,
    /// Addresses of the dated feed that became the home page's own list.
    pub listed: Option<&'a HashSet<String>>,
    /// A page whose text holds a link, for the reading styles.
    pub post: Option<&'a str>,
    /// Normalised URL ([`norm_url`]) → the note written for it, relative to
    /// `out_dir`.
    pub written: &'a HashMap<String, String>,
    /// A source's menu, the nav bar when the home page shows none.
    pub menu: &'a [NavEntry],
    /// The site's readers come to moss, so its footer keeps a sign-up form.
    pub newsletter: bool,
}

/// The files of `written` that `home`'s nav bar will hold, read before they are there.
pub(crate) fn nav_bar(home: &HomePage, menu: &[NavEntry], written: &HashMap<String, String>) -> HashSet<String> {
    let home_note = norm_url(&home.url).and_then(|key| written.get(&key));
    write::nav_bar(written, &facts::read(&home.html, &home.url, false).nav, menu, home_note.map(String::as_str))
}

/// The groups of posts `home` shows beside each other.
pub(super) fn group_rows(home: &HomePage, sheets: &HomeSheets) -> Vec<GroupRow> {
    style::group_rows(&home.html, &home.url, &sheets.sheets)
}

/// Make `menu` the nav bar of the pages in `written`, for pages no home page
/// was read for.
pub(crate) fn place_menu(out_dir: &Path, written: &HashMap<String, String>, menu: &[NavEntry]) -> Result<(), String> {
    let home = HomePage { url: String::new(), html: String::new(), is_start: false };
    write::write_menu(&Capture { out_dir, client: &Client::no_own_site(), home: &home, sheets: &HomeSheets::default(), keep_title: false, assets: None, listed: None, post: None, written, menu, newsletter: false })
}

/// Read the home page's chrome and write it into the crawl's output folder.
pub(crate) async fn capture_site_chrome(
    capture: &Capture<'_>,
    pacer: &mut HostPacer,
) -> Result<ChromeSummary, String> {
    let facts = facts::read(&capture.home.html, &capture.home.url, capture.newsletter);
    let listed = capture.listed.map(|links| (capture.home.url.as_str(), links));
    let style = style::read(&capture.home.html, capture.post, &capture.sheets.sheets, listed);
    let mut summary = write::apply(capture, &facts, style.grid_feed, pacer).await?;
    summary.residuals = capture.sheets.notes.clone();
    theme::apply(capture, pacer, &mut summary, &style).await?;
    Ok(summary)
}

/// An export already has all the posts. Use the same chronology as a crawl
/// to identify their layout, without importing a second copy of the cards.
pub(in crate::vault::import) fn export_feed(html: &str, base: &url::Url, posts: &HashMap<String, String>, archives: &HashSet<String>) -> Option<HashSet<String>> {
    use super::extractor::post_groups;
    if posts.len() < 2 { return None; }
    let groups = post_groups::read(&scraper::Html::parse_document(html), base);
    post_groups::selected(&groups, posts, archives).map(|(_, links)| links)
}

#[cfg(test)]
#[path = "design/crawl_tests.rs"]
mod crawl_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_names_what_was_written_and_what_was_left() {
        let summary = ChromeSummary {
            ran: true,
            nav_items: 3,
            nav: ChromePart::Written,
            logo: ChromePart::Written,
            footer: ChromePart::LeftUnchanged,
            footer_pages_kept: 0,
            favicon: ChromePart::Written,
            theme: ChromePart::Written,
            tokens: 6,
            fonts: vec!["Inter".to_string()],
            residuals: Vec::new(),
        };
        assert_eq!(
            summary.line().unwrap(),
            "site chrome: nav 3 item(s), logo, footer left unchanged, favicon, design 6 token(s), font Inter"
        );
    }

    #[test]
    fn the_line_says_so_when_nothing_was_found_and_is_absent_when_nothing_ran() {
        let found_nothing = ChromeSummary { ran: true, ..Default::default() };
        assert_eq!(found_nothing.line().unwrap(), "site chrome: none found");
        assert_eq!(ChromeSummary::default().line(), None);
    }
}
