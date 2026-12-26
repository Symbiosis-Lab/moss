//! The line a copy opens with: the site's name, the entries of the page's nav
//! bar and its language links, chosen by what the HTML bar is chosen by.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use moss_core::page::nav::{chrome_lang, home_path, nav_list, NavBar};
use moss_core::render::markdown::text_to_markdown;

use crate::build::components::nav::HeaderMode;
use crate::build::render::lang_roots::{bar_site_lang, page_language_links, site_lang_roots, site_publishes_multiple_languages};
use crate::build::terms::{nav_terms, TermNavEntry};
use crate::build::types::ParsedDocument;
use crate::i18n::site_languages::LangRoot;
use crate::i18n::Language;

/// What the whole site decides about its nav bar.
#[derive(Debug, Clone, Default)]
pub(crate) struct SiteBar {
    site_lang: Language,
    lang_tag: String,
    site_name: String,
    has_homepage: bool,
    has_content_folders: bool,
    header: HeaderMode,
    terms: Vec<TermNavEntry>,
}

impl SiteBar {
    pub(crate) fn of(layout: &crate::build::page::layout::LayoutConfig, project: &crate::types::content::ProjectStructure, site_lang: Language) -> Self {
        Self {
            site_lang,
            lang_tag: layout.lang_tag.clone(),
            site_name: layout.site_name.clone(),
            has_homepage: project.homepage_file.is_some(),
            has_content_folders: project.has_content_folders,
            header: layout.header,
            terms: layout.term_nav.clone(),
        }
    }
}

struct Entry {
    name: String,
    href: String,
    /// The page the entry stands for, to tell the one being read.
    page_path: String,
}

/// A menu's bar language, interface language, edition and home.
type MenuKey<'a> = (Language, Language, &'a str, String);

pub(super) struct Lines<'a> {
    documents: &'a [ParsedDocument],
    site: &'a SiteBar,
    roots: Vec<LangRoot>,
    multilingual: bool,
    /// One menu for each language and edition, listed once.
    menus: RefCell<HashMap<MenuKey<'a>, Rc<Vec<Entry>>>>,
}

impl<'a> Lines<'a> {
    pub(super) fn of(documents: &'a [ParsedDocument], site: &'a SiteBar) -> Self {
        let roots = site_lang_roots(documents, site.site_lang);
        let multilingual = site_publishes_multiple_languages(documents, &roots, site.site_lang);
        Self { documents, site, roots, multilingual, menus: RefCell::default() }
    }

    /// The line of `doc`'s copy, `address` making each link from a page's
    /// address. `None` when there is nothing to link to.
    pub(super) fn line(&self, doc: &'a ParsedDocument, address: &dyn Fn(&str) -> String) -> Option<String> {
        let site = self.site;
        let url = Some(doc.url_path.as_str());
        let site_lang = bar_site_lang(doc, site.site_lang);
        let home = home_path(url, &doc.edition, doc.lang, site_lang);
        let is_home = super::key(&home) == super::key(&doc.url_path);
        let link = |name: &str, href: &str| format!("[{}]({})", text_to_markdown(name), super::destination(&address(href)));
        // A page without a header band has no menu; its language links stay.
        let no_menu = site.header == HeaderMode::None || doc.bare;

        let mut parts: Vec<(bool, String)> = Vec::new();
        if !is_home && (no_menu || site.header != HeaderMode::Nav) {
            let name = crate::build::render::site_title(self.documents, &site.site_name, site.has_homepage, site.site_lang, Some(doc));
            parts.push((true, link(&name, &home)));
        }
        if !no_menu {
            let lang = chrome_lang(url, doc.lang, site_lang);
            for entry in self.menu(lang, doc.lang, &doc.edition, &home).iter() {
                let here = entry.page_path == doc.url_path;
                parts.push((!here, if here { text_to_markdown(&entry.name) } else { link(&entry.name, &entry.href) }));
            }
        }
        for other in page_language_links(doc, &site.lang_tag, &self.roots, self.multilingual) {
            let mut name = moss_core::home::endonym(&other.lang_tag).unwrap_or(other.display_name).to_string();
            // No translation of this page: the link is to that language's home.
            if !is_home && !doc.translations.iter().any(|t| t.lang_tag == other.lang_tag) {
                let ui = Language::from_code(&other.lang_tag).unwrap_or(Language::En);
                name = format!("{name} ({})", crate::i18n::t(ui, "nav_home"));
            }
            parts.push((true, link(&name, &super::site_address(&other.url_path))));
        }
        parts.iter().any(|(linked, _)| *linked)
            .then(|| parts.into_iter().map(|(_, part)| part).collect::<Vec<_>>().join(" · "))
    }

    fn menu(&self, lang: Language, ui: Language, edition: &'a str, home: &str) -> Rc<Vec<Entry>> {
        let key = (lang, ui, edition, home.to_string());
        self.menus.borrow_mut().entry(key).or_insert_with(|| {
            let terms = nav_terms(&self.site.terms, edition);
            let bar = NavBar {
                lang, edition, has_content_folders: self.site.has_content_folders, current_url: None, terms: &terms,
                home: (self.site.header == HeaderMode::Nav).then(|| (home, crate::i18n::t(ui, "nav_home"))),
            };
            Rc::new(nav_list(self.documents, &bar).iter()
                .map(|item| Entry { name: item.label.to_string(), href: item.link.href().to_string(), page_path: item.page_path().to_string() })
                .collect())
        }).clone()
    }
}
