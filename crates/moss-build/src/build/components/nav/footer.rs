//! The site footer (`generate_footer`). A child module of `nav` for the same
//! reason as `breadcrumb`/`island`: it reads `NavigationBuilder`'s private
//! state without widening any of it.

use super::NavigationBuilder;

impl<'a> NavigationBuilder<'a> {
    /// The footer element, drawn by `moss_core::page::nav::footer::footer_html`;
    /// `current_page_url`'s link is marked `.active`.
    pub fn generate_footer(&self, show_rss: bool) -> String {
        let rss_url = show_rss.then(|| crate::build::served_path::ServedPath::for_rss("").unwrap().to_relative_url());
        moss_core::page::nav::footer::footer_html(self.documents, self.current_page_url, self.effective_lang(), self.page_edition, self.lang, rss_url.as_deref())
    }
}
