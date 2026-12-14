//! The page a listing is drawn on, and the notes it gets: when its own embeds
//! and its automatic child listing show the same pages, and when a card's
//! text is cut short.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};

use moss_core::render::cards::stream::IdScopes;
use crate::build::markdown::body_plan::BodyPlan;
use crate::build::types::ParsedDocument;

/// What the listings of one build count their cards in where a page says
/// nothing, and the pages whose `children_count:` they read.
#[derive(Default)]
pub(crate) struct ListingCounts {
    /// `[site] children_count` as language pairs.
    pub site: Vec<(String, String)>,
    pub reads: std::sync::Mutex<crate::build::emit::inventory::CountReads>,
}

impl ListingCounts {
    /// Records whether a listing on the page at `url_path` counted a card in the page's wording.
    pub(crate) fn note(&self, url_path: &str, read: &Cell<bool>) {
        if read.get() {
            self.reads.lock().unwrap_or_else(std::sync::PoisonError::into_inner).read.insert(url_path.to_string());
        }
    }

    /// Records that the page at `url_path` was kept from the last build unrendered.
    pub(crate) fn carry(&self, url_path: &str) {
        self.reads.lock().unwrap_or_else(std::sync::PoisonError::into_inner).carried.insert(url_path.to_string());
    }
}

/// The page the listings being drawn sit on, and what they have drawn on it.
pub(crate) struct ListingHost {
    pub url_path: String,
    /// Its language tag, to mark a row in another language.
    pub lang_tag: String,
    /// The pages its listings show.
    pub urls: RefCell<BTreeSet<String>>,
    /// Whether one of them is a `style:stream` listing, and the pages it draws whole.
    pub stream: Cell<bool>,
    pub streamed: RefCell<BTreeSet<String>>,
    /// The id prefixes the bodies drawn whole on it took.
    pub id_scopes: RefCell<IdScopes>,
    /// Its `children_count:`, else `[site] children_count` in its language:
    /// what every listing on it counts in.
    pub count: Option<moss_core::frontmatter_union::ChildrenCount>,
    /// A card on it counted in `count`'s place, set or not.
    pub count_read: Cell<bool>,
    /// The id of the heading right above each folder's own listing on it, by
    /// the folder home's `url_path`: that folder's card leads there.
    pub sections: HashMap<String, String>,
}

impl ListingHost {
    pub(crate) fn of(doc: &ParsedDocument, counts: &ListingCounts) -> Self {
        let lang_tag = moss_core::page::site_page::SitePage::content_lang(doc).to_string();
        let own_html = format!("{}{}", doc.hero_html.as_deref().unwrap_or_default(), doc.html_content);
        Self {
            url_path: doc.url_path.clone(),
            count: doc.children_count.clone().or_else(|| moss_core::frontmatter_union::ChildrenCount::in_lang(&counts.site, &lang_tag)),
            lang_tag,
            urls: Default::default(),
            stream: Cell::new(false),
            streamed: Default::default(),
            id_scopes: RefCell::new(IdScopes::around(&own_html)),
            count_read: Cell::new(false),
            sections: HashMap::new(),
        }
    }

    /// Reads [`Self::sections`] from the page's unexpanded body: a heading
    /// over nothing but folder embeds is where each of those folders' cards
    /// leads. A folder embedded under two headings leads to the first.
    pub(crate) fn with_sections(mut self, plan: Option<&BodyPlan>, from: &str, folders: &crate::build::folder_index::BuildFolderIndex) -> Self {
        for (id, marker) in plan.map(BodyPlan::section_embeds).unwrap_or_default() {
            for folder in super::embedded_folders(marker, from, folders) {
                let home = super::folder_home(&folders.url_slug(&folder));
                self.sections.entry(home).or_insert_with(|| id.to_string());
            }
        }
        self
    }
}

/// `children` is what the page's child listing shows.
pub(crate) fn note_repeated_child_listing(doc: &ParsedDocument, children: &ListingHost) {
    let repeated = children.urls.borrow().intersection(&doc.embedded_listing_urls).count();
    if repeated > 0 {
        let page = doc.source_path.as_deref().unwrap_or(doc.url_path.as_str());
        let noun = if repeated == 1 { "page is" } else { "pages are" };
        crate::build::cli_output::log_note!(
            "[{page}] {repeated} {noun} listed both by this page's embeds and by its automatic child listing below them; set `children: false` in its frontmatter to keep only the embeds."
        );
    }
}

/// A `style:summary` or `style:lead` listing shows each card's text; when a
/// page's opening is longer than a card holds, the writer is told which pages
/// and how to choose the words.
pub(crate) fn note_cut_card_texts(from: &str, style: &str, cards: &[&ParsedDocument]) {
    if !matches!(style, "summary" | "lead") {
        return;
    }
    let cut: Vec<&str> = cards
        .iter()
        .filter(|d| d.opening.as_ref().is_some_and(|o| o.cut))
        .map(|d| d.source_path.as_deref().unwrap_or(d.url_path.as_str()))
        .collect();
    if cut.is_empty() {
        return;
    }
    let chars = moss_core::page::excerpt::CARD_TEXT_CHARS;
    crate::build::cli_output::log_note!(
        "[{from}] a card shows the first {chars} characters of its page's opening, so these are cut short: {}. A `description:` in the page's frontmatter sets the card's words in full.",
        cut.join(", ")
    );
}
