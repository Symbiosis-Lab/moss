//! A folder home's own listing as a host's preview draws it: the build's
//! selection, card reader and renderers over the texts the host sent. A
//! listed page's body is parsed only when its card asks for a picture or a
//! stream draws it whole.
//!
//! Not drawn yet: a cover's colour band, and a reply thread in a stream,
//! whose parts each stand alone. A listing a
//! plugin draws is the host's to add, since the preview runs no plugins.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::inherit::CascadeStep;
use super::card::{CardAction, CardHost, SectionAccent, TermCardFacts};
use super::card_pictures::{card_pictures_after_cover, PagePictures};
use super::site_page::{PageFacts, SitePage, SitePages};
use super::SiteInputs;
use crate::content_graph::ContentGraph;
use crate::fields::card::{card_slots, meta_after_credits, CardSlots};
use crate::fields::text::decimal_mark;
use crate::fields::cascade::{cascade_declared, PageDeclared};
use crate::fields::{declare_one, FieldDecl, PageFormat, TypedValue};
use crate::frontmatter_union::ChildrenCount;
use crate::render::cards::{listing, stream};

/// The pages a preview listing shows, with their texts.
struct PreviewCards<'a> {
    texts: &'a HashMap<String, String>,
    site: &'a SiteInputs,
    graph: ContentGraph,
    typesetting: Option<&'a str>,
    pages: &'a [PageFacts],
    site_pages: &'a SitePages,
    /// The folders' cascades in application order, planned once for the listing.
    plan: Vec<CascadeStep>,
    terms: &'a crate::terms::index::TermIndex,
    /// Each listed page's pictures and listing cover, once read.
    pictures: RefCell<HashMap<String, (PagePictures, Option<String>)>>,
    /// Each listed page's declared fields as its card draws them, once read.
    card_slots: RefCell<HashMap<String, CardSlots>>,
    /// Each term's card by the address of the page that draws it, once worked out.
    term_cards: RefCell<Option<HashMap<String, TermCardFacts>>>,
}

impl PreviewCards<'_> {
    fn index_of(&self, page: &PageFacts) -> Option<usize> {
        self.pages.iter().position(|p| p.url_path == page.url_path)
    }

    fn text(&self, page: &PageFacts) -> Option<&str> {
        page.source_path.as_deref().and_then(|p| self.texts.get(p)).map(String::as_str)
    }

    /// The page's own picture, or none after `cover: false`.
    fn listing_cover(&self, page: &PageFacts) -> Option<String> {
        page.card.cover.clone().or_else(|| self.body_cover(page))
    }

    fn cover_opted_out(&self, page: &PageFacts) -> bool {
        self.text(page).is_some_and(|t| crate::frontmatter_typed::cover_opted_out(crate::frontmatter::read_page(t).0.cover.as_deref()))
    }

    /// `read` over the page's pictures and its body cover.
    fn with_pictures<T>(&self, page: &PageFacts, read: impl FnOnce(&PagePictures, Option<&str>) -> T) -> Option<T> {
        let path = page.source_path.as_deref()?;
        let mut cache = self.pictures.borrow_mut();
        if !cache.contains_key(path) {
            let text = self.texts.get(path)?;
            let pictures = super::page_pictures(path, text, self.site, &self.graph);
            let cover = pictures.card_cover(crate::frontmatter::read_page(text).0.cover.as_deref());
            cache.insert(path.to_string(), (pictures, cover));
        }
        cache.get(path).map(|(pictures, cover)| read(pictures, cover.as_deref()))
    }
}

impl PreviewCards<'_> {
    /// `read` over the card slots of the page's declared fields; `None` when the site declares none for a card.
    fn with_card_slots<T>(&self, page: &PageFacts, read: impl FnOnce(&CardSlots) -> T) -> Option<T> {
        if !self.site.field_decls.iter().any(|d| d.card.is_some()) {
            return None;
        }
        let path = page.source_path.as_deref()?;
        let mut cache = self.card_slots.borrow_mut();
        if !cache.contains_key(path) {
            let declared = self.site_pages.declared_with(self.index_of(page)?, self.texts.get(path)?, &self.site.field_decls, &self.plan);
            cache.insert(path.to_string(), card_slots(&self.site.field_decls, &declared, page.lang, self.typesetting));
        }
        cache.get(path).map(read)
    }
}

impl CardHost<PageFacts> for PreviewCards<'_> {
    /// Relative to the site root, which is the preview's base.
    fn resolve_url(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            return path.to_string();
        }
        crate::resolve::fuzzy_path::percent_encode_path_segments(path.trim_start_matches('/'))
    }
    fn typesetting(&self) -> Option<&str> { self.typesetting }
    fn now(&self) -> &str { &self.site.now }
    fn term_card(&self, page: &PageFacts) -> Option<TermCardFacts> {
        let mut cards = self.term_cards.borrow_mut();
        let cards = cards.get_or_insert_with(|| {
            let found = crate::terms::cards::term_cards(self.pages, self.terms, |p| self.listing_cover(p), |p| self.cover_opted_out(p));
            found.into_iter().map(|(i, card)| (self.pages[i].url_path.clone(), card)).collect()
        });
        cards.get(&page.url_path).cloned()
    }
    fn body_cover(&self, page: &PageFacts) -> Option<String> {
        self.with_pictures(page, |_, cover| cover.map(str::to_string)).flatten()
    }
    fn place_names(&self, page: &PageFacts) -> Option<String> { crate::terms::lines::place_names(page, self.terms) }
    fn credits(&self, page: &PageFacts) -> Option<String> {
        let credits = crate::terms::cards::card_credits(page, self.terms.kinds());
        match self.with_card_slots(page, |slots| slots.meta.clone()) {
            Some(meta) => meta_after_credits(credits, meta),
            None => credits,
        }
    }
    fn title_kicker(&self, page: &PageFacts) -> Option<String> { self.with_card_slots(page, |slots| slots.kicker.clone()).flatten() }
    fn field_actions(&self, page: &PageFacts) -> Vec<(CardAction, Option<String>)> {
        self.with_card_slots(page, |slots| slots.actions.clone()).unwrap_or_default()
    }
    fn section(&self, page: &PageFacts) -> Option<SectionAccent> { page.section.clone() }
    fn pictures_after_cover(&self, page: &PageFacts, n: usize) -> Vec<String> {
        let own = page.card.cover.clone();
        self.with_pictures(page, |pictures, body_cover| {
            card_pictures_after_cover(own.as_deref().or(body_cover), pictures.hero.as_deref(), &pictures.body, n)
        })
        .unwrap_or_default()
    }
    fn listed_body(&self, page: &PageFacts) -> Option<String> {
        let path = page.source_path.as_deref()?;
        let body = super::render_page(path, self.texts.get(path)?, self.site).body_html;
        (!body.contains(crate::resolve::embed_renderer::folder_list::MARKER_FOLDER_LIST)).then_some(body)
    }
}

impl SitePages {
    /// The page at `path`'s declared fields as its card reads them; `None` for a path that is no page.
    pub fn declared_fields(&self, path: &str, texts: &HashMap<String, String>, decls: &[FieldDecl]) -> Option<BTreeMap<String, TypedValue>> {
        let index = self.paths.iter().position(|p| p == path)?;
        Some(self.declared_with(index, texts.get(path)?, decls, &self.cascade_plan()))
    }

    fn cascade_plan(&self) -> Vec<CascadeStep> {
        super::inherit::cascade_plan(self.pages.iter().zip(&self.cascades).map(|(p, c)| (p.url_path.as_str(), c.is_some())))
    }

    /// The page's own fields, then each folder's cascade onto what it leaves unstated.
    fn declared_with(&self, index: usize, text: &str, decls: &[FieldDecl], plan: &[CascadeStep]) -> BTreeMap<String, TypedValue> {
        let page = &self.pages[index];
        let path = page.source_path.as_deref().unwrap_or_default();
        let frontmatter = crate::frontmatter::frontmatter_map(text);
        let format = PageFormat { lang: page.lang.as_bcp47_attr(), decimal: decimal_mark(page.lang) };
        let (mut values, mut errors, mut written) = (BTreeMap::new(), BTreeMap::new(), BTreeSet::new());
        for decl in decls {
            if frontmatter.contains_key(&decl.name) {
                written.insert(decl.name.clone());
            }
            match declare_one(decl, path, frontmatter.get(&decl.name), format) {
                Some(Ok(value)) => { values.insert(decl.name.clone(), value); }
                Some(Err(reason)) => { errors.insert(decl.name.clone(), reason); }
                None => {}
            }
        }
        cascade_declared(decls, path, format, index, plan, &self.cascades, &mut PageDeclared { values: &mut values, errors: &mut errors, written: &written });
        values
    }

    /// The listing the page at `path` ends in, drawn from `texts`, every
    /// page's source by path; `None` when it ends in none.
    pub fn own_listing(&self, path: &str, texts: &HashMap<String, String>, site: &SiteInputs, typesetting: Option<&str>) -> Option<String> {
        let host = &self.pages[self.paths.iter().position(|p| p == path)?];
        let cards = PreviewCards { texts, site, graph: super::graph(site), typesetting, pages: &self.pages, site_pages: self, plan: self.cascade_plan(), terms: &self.terms, pictures: RefCell::default(), card_slots: RefCell::default(), term_cards: RefCell::default() };
        let ordered = super::listing::host_listing(
            host,
            &self.pages,
            self.listing_site(),
            cards.now(),
            |p: &PageFacts| listing::is_rich(p.card.cover.is_some(), p.card.text.as_deref()),
            |p| p.card.cover.is_some() || cards.body_cover(p).is_some(),
        )?;
        let style = ordered.style.value.as_str();
        let fm = cards.text(host).map(|t| crate::frontmatter::read_page(t).0).unwrap_or_default();
        let count = fm.children_count.clone().or_else(|| ChildrenCount::in_lang(&site.children_count, host.content_lang()));
        let items: Vec<_> = ordered
            .limited
            .iter()
            .map(|page| {
                let (mut props, _) = listing::row_props(*page, &self.pages, &cards, style, fm.children_pictures.map(|n| n as usize), count.as_ref());
                if let Some(field) = listing::group_property(&ordered.group).filter(|_| style != "stream") {
                    if let (Some(text), Some(index)) = (cards.text(page), cards.index_of(page)) {
                        let declared = self.declared_with(index, text, &site.field_decls, &cards.plan);
                        props.groups = listing::group_values(field, declared.get(field), &site.terms, host.lang, typesetting, || {
                            let mut fm = crate::frontmatter::frontmatter_map(text);
                            fm.remove(field).and_then(|v| serde_json::to_value(v).ok())
                        });
                    }
                }
                props.marquee = fm.children_motion.is_some();
                props.lang = super::card::RowLang::of(*page, host.content_lang(), host.lang);
                props
            })
            .collect();
        let upcoming = ordered.limited.iter().filter(|p| super::listing::is_upcoming(**p, cards.now())).map(|p| p.url_path.as_str()).collect();
        let folder = if ordered.folder.is_empty() { "/".to_string() } else { format!("/{}/", ordered.folder) };
        let ask = listing::RowsAsk {
            style,
            group: &ordered.group,
            pre_ordered: ordered.pre_ordered,
            sort: Some(&ordered.resolved),
            upcoming: &upcoming,
            is_embed: false,
            placement: &Default::default(),
            lazy_cards: false,
            no_dates: false,
            folder: Some(&folder),
        };
        let rows = if style == "stream" {
            // The preview's bodies already resolve from its base, the site root.
            let stream_ask = stream::StreamAsk {
                host_url_path: &host.url_path,
                rebase: false,
                is_embed: false,
                placement: &Default::default(),
                lazy_cards: false,
                id_scopes: None,
                fold_threads: true,
            };
            stream::render(&listing::arrange(&items, &ask).flat(), &ordered.limited, &cards, &stream_ask)
        } else {
            listing::rows_html(&items, &ask, &(), host.lang, typesetting)
        };
        // A folder home's own listing draws only a `children_more:` link: the default one would lead back here.
        let more = fm.children_more.as_deref().filter(|m| ordered.truncated && !m.is_empty() && *m != "none")
            .and_then(|m| super::listing::more_target(m, path, &self.pages))
            .map(|target| super::listing::more_link_html(target, |url| cards.resolve_url(url)));
        Some(match more {
            Some(more) => format!("{rows}\n{more}"),
            None => rows,
        })
    }
}
