//! What a whole-site pass reads about each page.
//!
//! The build's parsed document and a host's page record both implement
//! [`SitePage`], so a pass written once over the trait draws the same page
//! around an article for the build and for every host.

use std::collections::HashMap;

use crate::frontmatter_typed::{BreadcrumbSetting, FrontMatter, SeriesField};
use crate::event::EventSpan;
use crate::i18n::Language;
use crate::resolved::Resolved;
use crate::sort::{ResolvedSort, SortField, SortableDoc, SortableLabel};

/// The site's not-found page, served at `/404/`.
pub const NOT_FOUND_PAGE: &str = "404/index.html";

/// The per-page facts the whole-site passes read, beyond those sorting reads
/// (including the label chrome shows, [`SortableLabel`]).
///
/// Every method returns a borrow, so a pass that walks every page allocates
/// nothing per page.
pub trait SitePage: SortableDoc + SortableLabel {
    /// The title: [`crate::heading::page_title`].
    fn title(&self) -> &str;
    /// The layout the author wrote.
    fn layout(&self) -> Option<&str>;
    fn series(&self) -> Option<&SeriesField>;
    fn draft(&self) -> Option<bool>;
    fn listed(&self) -> Option<bool>;
    fn search_engines(&self) -> Option<bool>;
    /// A file whose content fills a slot (`footer.md`, a partial), not a page.
    fn slot_only(&self) -> bool;
    /// The hidden folder holding this page, as a url-path prefix.
    fn hidden_home(&self) -> Option<&str>;
    /// The folder's resolved sort for its direct children; `None` on a page.
    fn direct_children_sort(&self) -> Option<&ResolvedSort>;
    /// The site-relative source file, `None` for a page the build made.
    fn source_path(&self) -> Option<&str>;
    /// The interface language the page's chrome is drawn in.
    fn lang(&self) -> Language;
    /// The language edition the page is in, `""` for the site's own.
    fn edition(&self) -> &str;
    /// The language the page's text is in: its declared tag, else the site's own.
    fn content_lang(&self) -> &str;
    /// At the top of its edition: the site root, or directly in a language tree.
    fn is_root_level(&self) -> bool;
    /// `partial: true`.
    fn partial(&self) -> bool;
    /// The author's `nav:`.
    fn nav(&self) -> Option<bool>;
    /// The author's `footer:`: `true` puts a link to the page in the site footer.
    fn footer(&self) -> Option<bool>;
    /// The slot the author's `slot:` names, as written.
    fn slot(&self) -> Option<&str>;
    /// The author's `nav_label:`, trimmed and non-empty.
    fn nav_label(&self) -> Option<&str>;
    /// `nav_cta: true`: the nav bar draws the page's link as a button.
    fn nav_cta(&self) -> bool;
    /// The page's `external_url:` when it is a valid nav target.
    fn nav_link(&self) -> Option<&str>;
    fn breadcrumb(&self) -> Option<BreadcrumbSetting>;
    /// A translation of the site's home page.
    fn translates_home(&self) -> bool;
    /// The `[build].passthrough` folder holding this page.
    fn passthrough_root(&self) -> Option<&str>;
    /// The folders the page's `also_in:` lists it in too.
    fn also_in(&self) -> &[String];
    /// The addresses of the page's translations.
    fn translation_urls(&self) -> impl Iterator<Item = &str>;
    fn children_source(&self) -> Option<&str>;
    fn children_depth(&self) -> Option<&str>;
    /// `children_listed:`; `here` keeps the folder's pages out of a
    /// flattened listing above it.
    fn children_listed(&self) -> Option<&str>;
    /// The term whose members this page lists, when it claims one.
    fn term_listing(&self) -> Option<&str>;
    /// The page's own listing settings, cascaded from its folders.
    fn children_style(&self) -> Option<&Resolved<String>>;
    fn children_group(&self) -> Option<&Resolved<String>>;
    fn children_covers(&self) -> Option<&str>;
    fn children_when(&self) -> Option<&str>;
    fn children_limit(&self) -> Option<u32>;
    /// The names the page gives the name-list field `field`.
    fn term_values(&self, field: &str) -> Vec<String>;
    /// The term name the page claims through `field`'s claim key.
    fn term_claim(&self, field: &str) -> Option<String>;
    /// `children: false`: the page lists nothing, even as a term's claimer.
    fn children_off(&self) -> bool;
    /// The event's times when the page is an event.
    fn event_span(&self) -> Option<EventSpan>;
    /// A `start:` with no usable value: an event still waiting for its date.
    fn awaits_event_date(&self) -> bool;
    /// The page's own facts a listing's card reads.
    fn card_facts(&self) -> std::borrow::Cow<'_, super::card::CardFacts>;
    /// The accent of the section the page sits in.
    fn section(&self) -> Option<&super::card::SectionAccent>;
    /// A post named by its filename's stamp alone, with no title and no date
    /// of its own: listings draw it without a title.
    fn untitled(&self) -> bool;
    /// The source paths of the pages in the page's reply thread, in thread
    /// order, the page included; empty when it is in none.
    fn thread(&self) -> impl Iterator<Item = &str>;

    /// A partial that says `listed: true`: a row in its own folder's listings
    /// with no page behind it. Only folder listings take it; every surface
    /// that needs an address (feeds, sitemap, search, prev/next, the "N pages"
    /// count) keeps to [`Self::is_listable_in`].
    fn is_pageless_entry(&self) -> bool {
        self.partial() && self.listed() == Some(true)
    }

    /// The text the site's own navigation shows for the page.
    fn nav_text(&self) -> &str {
        self.nav_label().unwrap_or(self.label())
    }

    fn is_not_found_page(&self) -> bool {
        self.url_path() == NOT_FOUND_PAGE
    }

    /// Whether a listing of `folder` may name this page at all: false only
    /// for a page in a hidden folder that `folder` is outside of.
    fn reaches(&self, folder: &str) -> bool {
        self.hidden_home().is_none_or(|home| folder.starts_with(home))
    }

    /// Whether a listing of the folder `folder` (`a/b/`, url space; `""` for
    /// the root) shows this page. False for a draft, a page listed off-feed
    /// (`listed: false`) or kept from search engines, a slot file, the
    /// not-found page, and a page in a hidden folder `folder` is outside of.
    /// Every listing asks this, so a new visibility flag is added here once.
    fn is_listable_in(&self, folder: &str) -> bool {
        self.draft() != Some(true)
            && self.listed() != Some(false)
            && self.search_engines() != Some(false)
            && !self.slot_only()
            && !self.is_not_found_page()
            && self.reaches(folder)
    }

    /// Did the author write `layout: article` on this page? The authored
    /// intent, not the resolved template, which is also an article for every
    /// nested page that said nothing: a folder home is a step in its siblings'
    /// series only when its author called it a piece.
    fn is_article_layout(&self) -> bool {
        self.layout() == Some("article")
    }

    /// The folder's sort for its direct children, by date when none was resolved.
    fn resolve_for_direct_children(&self) -> ResolvedSort {
        self.direct_children_sort().cloned().unwrap_or(ResolvedSort::by(crate::sort::SortAxis::Date))
    }
}

/// Every fact a whole-site pass reads about one page, as owned values. A host
/// builds these from the site's texts; the build's documents produce the same
/// through [`PageFacts::from_page`], so a test can hold the two equal.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct PageFacts {
    pub url_path: String,
    /// The event `start` if the page has one, else its `date`.
    pub date: Option<String>,
    pub order: Option<i32>,
    pub declared_sort: Option<SortField>,
    pub clean_stem: String,
    pub is_folder_index: bool,
    pub order_match_name: String,
    pub label: String,
    /// What a term claim and a term line read as the page's title.
    pub title: String,
    pub layout: Option<String>,
    pub series: Option<SeriesField>,
    pub draft: Option<bool>,
    pub listed: Option<bool>,
    pub search_engines: Option<bool>,
    pub slot_only: bool,
    pub hidden_home: Option<String>,
    pub direct_children_sort: Option<ResolvedSort>,
    pub source_path: Option<String>,
    pub lang: Language,
    pub edition: String,
    pub content_lang: String,
    pub is_root_level: bool,
    pub partial: bool,
    pub nav: Option<bool>,
    pub footer: Option<bool>,
    pub slot: Option<String>,
    pub nav_label: Option<String>,
    pub nav_cta: bool,
    pub nav_link: Option<String>,
    pub breadcrumb: Option<BreadcrumbSetting>,
    pub translates_home: bool,
    pub passthrough_root: Option<String>,
    pub also_in: Vec<String>,
    pub translations: Vec<String>,
    pub children_source: Option<String>,
    pub children_depth: Option<String>,
    pub children_listed: Option<String>,
    pub term_listing: Option<String>,
    pub children_style: Option<Resolved<String>>,
    pub children_group: Option<Resolved<String>>,
    pub children_covers: Option<String>,
    pub children_when: Option<String>,
    pub children_limit: Option<u32>,
    pub children_off: bool,
    /// What the term index reads, checked through what it derives.
    #[serde(skip)]
    pub terms: TermFacts,
    pub event: Option<EventSpan>,
    pub awaits_event_date: bool,
    pub card: super::card::CardFacts,
    pub section: Option<super::card::SectionAccent>,
    pub untitled: bool,
}

impl PageFacts {
    pub fn from_page<P: SitePage + ?Sized>(page: &P) -> Self {
        Self {
            url_path: page.url_path().to_string(),
            date: page.date().map(str::to_string),
            order: page.order(),
            declared_sort: page.declared_sort().cloned(),
            clean_stem: page.clean_stem().to_string(),
            is_folder_index: page.is_folder_index(),
            order_match_name: page.order_match_name().to_string(),
            label: page.label().to_string(),
            title: page.title().to_string(),
            layout: page.layout().map(str::to_string),
            series: page.series().cloned(),
            draft: page.draft(),
            listed: page.listed(),
            search_engines: page.search_engines(),
            slot_only: page.slot_only(),
            hidden_home: page.hidden_home().map(str::to_string),
            direct_children_sort: page.direct_children_sort().cloned(),
            source_path: page.source_path().map(str::to_string),
            lang: page.lang(),
            edition: page.edition().to_string(),
            content_lang: page.content_lang().to_string(),
            is_root_level: page.is_root_level(),
            partial: page.partial(),
            nav: page.nav(),
            footer: page.footer(),
            slot: page.slot().map(str::to_string),
            nav_label: page.nav_label().map(str::to_string),
            nav_cta: page.nav_cta(),
            nav_link: page.nav_link().map(str::to_string),
            breadcrumb: page.breadcrumb(),
            translates_home: page.translates_home(),
            passthrough_root: page.passthrough_root().map(str::to_string),
            also_in: page.also_in().to_vec(),
            translations: page.translation_urls().map(str::to_string).collect(),
            children_source: page.children_source().map(str::to_string),
            children_depth: page.children_depth().map(str::to_string),
            children_listed: page.children_listed().map(str::to_string),
            term_listing: page.term_listing().map(str::to_string),
            children_style: page.children_style().cloned(),
            children_group: page.children_group().cloned(),
            children_covers: page.children_covers().map(str::to_string),
            children_when: page.children_when().map(str::to_string),
            children_limit: page.children_limit(),
            children_off: page.children_off(),
            terms: TermFacts::default(),
            event: page.event_span(),
            awaits_event_date: page.awaits_event_date(),
            card: page.card_facts().into_owned(),
            section: page.section().cloned(),
            untitled: page.untitled(),
        }
    }
}

impl SortableDoc for PageFacts {
    fn url_path(&self) -> &str { &self.url_path }
    fn date(&self) -> Option<&str> { self.date.as_deref() }
    fn order(&self) -> Option<i32> { self.order }
    fn declared_sort(&self) -> Option<&SortField> { self.declared_sort.as_ref() }
    fn clean_stem(&self) -> &str { &self.clean_stem }
    fn is_folder_index(&self) -> bool { self.is_folder_index }
    fn order_match_name(&self) -> &str { &self.order_match_name }
}

impl SortableLabel for PageFacts {
    fn label(&self) -> &str { &self.label }
}

impl SitePage for PageFacts {
    fn title(&self) -> &str { &self.title }
    fn layout(&self) -> Option<&str> { self.layout.as_deref() }
    fn series(&self) -> Option<&SeriesField> { self.series.as_ref() }
    fn draft(&self) -> Option<bool> { self.draft }
    fn listed(&self) -> Option<bool> { self.listed }
    fn search_engines(&self) -> Option<bool> { self.search_engines }
    fn slot_only(&self) -> bool { self.slot_only }
    fn hidden_home(&self) -> Option<&str> { self.hidden_home.as_deref() }
    fn direct_children_sort(&self) -> Option<&ResolvedSort> { self.direct_children_sort.as_ref() }
    fn source_path(&self) -> Option<&str> { self.source_path.as_deref() }
    fn lang(&self) -> Language { self.lang }
    fn edition(&self) -> &str { &self.edition }
    fn content_lang(&self) -> &str { &self.content_lang }
    fn is_root_level(&self) -> bool { self.is_root_level }
    fn partial(&self) -> bool { self.partial }
    fn nav(&self) -> Option<bool> { self.nav }
    fn footer(&self) -> Option<bool> { self.footer }
    fn slot(&self) -> Option<&str> { self.slot.as_deref() }
    fn nav_label(&self) -> Option<&str> { self.nav_label.as_deref() }
    fn nav_cta(&self) -> bool { self.nav_cta }
    fn nav_link(&self) -> Option<&str> { self.nav_link.as_deref() }
    fn breadcrumb(&self) -> Option<BreadcrumbSetting> { self.breadcrumb }
    fn translates_home(&self) -> bool { self.translates_home }
    fn passthrough_root(&self) -> Option<&str> { self.passthrough_root.as_deref() }
    fn also_in(&self) -> &[String] { &self.also_in }
    fn translation_urls(&self) -> impl Iterator<Item = &str> { self.translations.iter().map(String::as_str) }
    fn children_source(&self) -> Option<&str> { self.children_source.as_deref() }
    fn children_depth(&self) -> Option<&str> { self.children_depth.as_deref() }
    fn children_listed(&self) -> Option<&str> { self.children_listed.as_deref() }
    fn term_listing(&self) -> Option<&str> { self.term_listing.as_deref() }
    fn children_style(&self) -> Option<&Resolved<String>> { self.children_style.as_ref() }
    fn children_group(&self) -> Option<&Resolved<String>> { self.children_group.as_ref() }
    fn children_covers(&self) -> Option<&str> { self.children_covers.as_deref() }
    fn children_when(&self) -> Option<&str> { self.children_when.as_deref() }
    fn children_limit(&self) -> Option<u32> { self.children_limit }
    fn term_values(&self, field: &str) -> Vec<String> {
        if field == "location" {
            return self.card.location.clone();
        }
        self.terms.values.iter().find(|(f, _)| f == field).map(|(_, names)| names.clone()).unwrap_or_default()
    }
    fn term_claim(&self, field: &str) -> Option<String> {
        self.terms.claims.iter().find(|(f, _)| f == field).map(|(_, name)| name.clone())
    }
    fn children_off(&self) -> bool { self.children_off }
    fn event_span(&self) -> Option<EventSpan> { self.event }
    fn awaits_event_date(&self) -> bool { self.awaits_event_date }
    fn card_facts(&self) -> std::borrow::Cow<'_, super::card::CardFacts> { std::borrow::Cow::Borrowed(&self.card) }
    fn section(&self) -> Option<&super::card::SectionAccent> { self.section.as_ref() }
    fn untitled(&self) -> bool { self.untitled }
    /// Replies are not read from page texts yet, so each part of a thread
    /// stands alone.
    fn thread(&self) -> impl Iterator<Item = &str> { std::iter::empty() }
}

/// Every page of the site as the build sees it once all pages are read: its
/// address after home election, `url:` overrides and duplicate resolution,
/// its label, its hidden folder, its cascaded `sort`, and each folder's
/// resolved sort for its children. `texts` holds every page's source by
/// site-relative path; the bundle supplies the language and what the last
/// build inferred. `root_name` is the site folder's own name, which the
/// root's home may be named after.
pub fn site_pages(texts: &HashMap<String, String>, bundle: &super::SiteBundle, root_name: &str) -> SitePages {
    use super::page_map::{apply_cascading_dir_overrides, home_file_winners, home_overrides, page_map_entry, HomeClaim};
    let site_lang = Language::from_code(&bundle.lang).unwrap_or(Language::En);
    let html: Vec<&str> = bundle.files.iter().map(String::as_str)
        .filter(|f| std::path::Path::new(f).extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_lowercase().as_str(), "html" | "htm")))
        .collect();
    let passthrough = crate::source_edit::policy::compute_passthrough_roots(&html, &bundle.passthrough);
    let mut paths: Vec<&str> = texts.keys().map(String::as_str).filter(|p| crate::source_edit::policy::is_site_page(p, &passthrough)).collect();
    // Duplicate-address ties keep this order, so it is the build's walk order.
    paths.sort_by(|a, b| crate::slug::walk_order(a, b));
    let graph = crate::content_graph::ContentGraph::from_paths(&bundle.files.iter().map(String::as_str).collect::<Vec<_>>());
    let read = |path: &str, text: &str| crate::frontmatter::read_page(&crate::resolve::with_frontmatter_links_resolved(text, &graph, path));
    let authored: Vec<_> = paths.iter().map(|p| read(p, &texts[*p])).collect();

    // A folder with a verbatim `index.html` has no home election, as in the build.
    let reserved = crate::source_edit::policy::reserved_home_dirs(html.iter().copied(), &passthrough);
    let open = |path: &&str| !reserved.contains(crate::resolve::parent_dir(path));
    let claims: Vec<HomeClaim<'_>> = paths.iter().zip(&authored).filter(|(path, _)| open(path))
        .map(|(path, (fm, _))| HomeClaim { path, home: fm.home, translation_key: fm.translation_key.as_deref() })
        .collect();
    let (overrides, _) = home_overrides(&claims, root_name);
    let winners = home_file_winners(paths.iter().copied().filter(open), root_name, &overrides);
    use crate::frontmatter::source_policy::{declared_cascade, HomeCascade, SourcePolicy};
    let members = SourcePolicy::from_homes(super::page_map::folder_homes(&winners, &overrides, root_name).into_iter()
        .map(|home| (home, texts.get(home).map_or(HomeCascade::Unreadable, |text| HomeCascade::Read(declared_cascade(text))))), false);
    let public: Vec<_> = paths.iter().map(|path| members.public_source(path, &texts[*path])).collect();
    let read: Vec<_> = paths.iter().zip(&public).zip(authored).map(|((path, public), authored)| {
        match public {
            std::borrow::Cow::Borrowed(_) => authored,
            std::borrow::Cow::Owned(text) => read(path, text),
        }
    }).collect();
    let public_note = |path: &str| texts.get(path).map(|text| members.public_source(path, text).into_owned());
    let mut dir_overrides = HashMap::new();
    let mut entries: Vec<(String, String, bool)> = paths.iter().zip(&read).map(|(path, (fm, _))| {
        let (url, is_index, dir_override) = page_map_entry(path, fm.url.as_deref(), root_name, &winners, &overrides);
        dir_overrides.extend(dir_override);
        (path.to_string(), url, is_index)
    }).collect();
    apply_cascading_dir_overrides(&mut entries, &dir_overrides);

    let detected = paths.iter().zip(&public).filter_map(|(path, source)| {
        matches!(source, std::borrow::Cow::Borrowed(_)).then(|| bundle.detected.get(*path)).flatten().map(|d| (*path, d))
    }).collect();
    let site_langs = SiteLangs { site: site_lang, folders: folder_languages(&paths, &read, bundle, &detected) };
    let mut pages = Vec::with_capacity(paths.len());
    let mut translation_keys = Vec::with_capacity(paths.len());
    let mut cascades = Vec::with_capacity(paths.len());
    let mut colors = Vec::with_capacity(paths.len());
    for (((path, url_path, _), (mut fm, body)), text) in entries.into_iter().zip(read).zip(public) {
        cascades.push(fm.cascade.take());
        colors.push(fm.color.take());
        translation_keys.push(fm.translation_key.clone());
        fill_inferred(&mut fm, &path, &text, &public_note, &graph, bundle);
        let (term_facts, claims) = term_facts(&fm, &text, &bundle.terms);
        let mut page = one_page(&path, url_path, fm, &body, root_name, &site_langs, bundle);
        page.terms = TermFacts { claims: claims.into_iter().map(|(f, c)| (f, c.name(&page.title).to_string())).collect(), ..term_facts };
        // An empty `start:` parses to nothing, yet it still marks an event waiting for its date.
        page.awaits_event_date = page.event.is_none() && text.contains("start") && crate::frontmatter::key_spans(&text).iter().any(|(key, _)| key == "start");
        pages.push(page);
    }

    let slug_entries: Vec<super::page_map::SlugEntry<'_>> = pages.iter().zip(&paths)
        .map(|(p, path)| super::page_map::SlugEntry {
            url_path: &p.url_path, is_folder: p.is_folder_index && winners.contains(*path), lang_tag: &p.content_lang, slot_only: p.slot_only, source_path: Some(path), plain: bundle.plain.is_plain(path),
        })
        .collect();
    let (moved, _) = super::page_map::resolve_duplicate_slugs(&slug_entries, &bundle.lang);
    for (i, url_path) in moved {
        pages[i].url_path = url_path;
    }

    place_in_editions(&mut pages, &bundle.lang, &passthrough, &dir_overrides);
    mark_home_translations(&mut pages, &paths, translation_keys);

    let hidden = super::inherit::hidden_homes(pages.iter().map(|p| (p.url_path.as_str(), p.is_folder_index && p.search_engines == Some(false))));
    for (page, home) in pages.iter_mut().zip(hidden) {
        page.hidden_home = home;
    }

    apply_folder_cascades(&mut pages, &cascades);
    set_sections(&mut pages, &colors);
    super::inherit::mirror_place_fields_into_location(&mut pages, &bundle.terms, |p| &mut p.card.location);
    super::inherit::inherit_work_locations(&mut pages, |p| &p.card.location, |p| &mut p.card.location);
    let derived = crate::terms::index::derive_index(&pages, bundle.terms.clone());
    for (page, added) in pages.iter_mut().zip(derived.pages) {
        page.also_in.extend(added.also_in);
        page.term_listing = added.term_listing.or(page.term_listing.take());
    }

    let sorts: Vec<(usize, ResolvedSort)> = crate::sort::direct_children_sorts(&pages).into_iter().map(|(i, s, _)| (i, s)).collect();
    for (i, sort) in sorts {
        pages[i].direct_children_sort = Some(sort);
    }
    let content_files = || bundle.files.iter().map(String::as_str).filter(|f| {
        std::path::Path::new(f).extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_lowercase().as_str(), "md" | "html" | "htm"))
    });
    let has_content_folders = super::nav::has_content_folders(content_files());
    let has_language_trees = content_files().any(|f| crate::home::lang_tree_prefix(f).is_some());
    let home = pages.iter().find(|p| p.url_path == "index.html");
    let site_name = crate::home::site_name(home.and_then(|p| p.source_path.as_deref()), home.map(|p| p.label.as_str()), root_name);
    SitePages { paths: paths.into_iter().map(str::to_string).collect(), pages, cascades, site_lang, has_content_folders, has_language_trees, site_name, terms: derived.index, series_position: bundle.series_position.unwrap_or(true) }
}

/// Each page's section accent from the `color:` each page declares.
fn set_sections(pages: &mut [PageFacts], colors: &[Option<String>]) {
    let colors: Vec<Option<&str>> = colors.iter().map(Option::as_deref).collect();
    let (accents, _) = super::card::section_accents(pages, &colors);
    for (page, accent) in pages.iter_mut().zip(accents) {
        page.section = accent;
    }
}

/// Each page's language edition, and the passthrough folder it sits in,
/// addressed as the folder's own `url:` moved it.
fn place_in_editions(pages: &mut [PageFacts], site_lang: &str, passthrough: &std::collections::HashSet<String>, dir_overrides: &HashMap<String, String>) {
    let editions = crate::home::Editions::new(site_lang, pages.iter().map(|p| p.url_path.as_str()));
    let passthrough: Vec<String> = passthrough.iter().filter_map(|root| root.strip_suffix('/'))
        .filter_map(|dir| crate::resolve::output_url::resolve_path_with_overrides(&format!("{dir}/index.html"), dir_overrides).strip_suffix("/index.html").map(str::to_string))
        .collect();
    for page in pages {
        page.edition = editions.of(&page.url_path);
        let folder = page.url_path.rsplit_once('/').map_or("", |(dir, _)| dir);
        page.passthrough_root = passthrough.iter().find(|root| crate::resolve::folder_within(root, folder)).cloned();
    }
}

/// Marks each page that is a translation of the site's home page.
fn mark_home_translations(pages: &mut [PageFacts], paths: &[&str], translation_keys: Vec<Option<String>>) {
    let translations = crate::i18n::link::build_translation_links(&pages.iter().zip(paths).zip(translation_keys).enumerate()
        .map(|(index, ((p, path), translation_key))| crate::i18n::link::DocumentInfo {
            index,
            clean_stem: p.clean_stem.clone(),
            directory: translation_directory(path),
            lang_tag: p.content_lang.clone(),
            url_path: p.url_path.clone(),
            translation_key,
        })
        .collect::<Vec<_>>());
    for (page, links) in pages.iter_mut().zip(translations) {
        page.translates_home = links.iter().any(|l| l.url_path == "index.html");
        page.translations = links.into_iter().map(|l| l.url_path).collect();
    }
}

/// Of the keys a folder cascades, the facts a pass reads: `sort`, `nav`,
/// `breadcrumb`, `children_depth`, `children_style` and `children_group`. A page's own value wins. The build parses them in its own
/// cascade pass; `core_site_pages_match_the_builds_pages_on_every_fixture` holds the two equal.
fn apply_folder_cascades(pages: &mut [PageFacts], cascades: &[Option<HashMap<String, serde_yaml::Value>>]) {
    let plan = super::inherit::cascade_plan(pages.iter().zip(cascades).map(|(p, c)| (p.url_path.as_str(), c.is_some())));
    for step in plan {
        let Some(cascade) = cascades[step.source].as_ref() else { continue };
        let value = |key: &str| cascade.get(key).cloned();
        let sort = value("sort").and_then(|v| serde_yaml::from_value::<SortField>(v).ok());
        let nav = value("nav").and_then(|v| serde_yaml::from_value::<bool>(v).ok());
        let breadcrumb = value("breadcrumb").and_then(|v| serde_yaml::from_value::<BreadcrumbSetting>(v).ok());
        let children_depth = value("children_depth").and_then(|v| serde_yaml::from_value::<String>(v).ok());
        let style = value("children_style").and_then(|v| serde_yaml::from_value::<String>(v).ok()).map(Resolved::cascade);
        let group = value("children_group").and_then(|v| serde_yaml::from_value::<String>(v).ok()).map(Resolved::cascade);
        for i in step.targets {
            let page = &mut pages[i];
            if page.declared_sort.is_none() { page.declared_sort = sort.clone(); }
            if page.nav.is_none() { page.nav = nav; }
            if page.breadcrumb.is_none() { page.breadcrumb = breadcrumb; }
            if page.children_depth.is_none() { page.children_depth = children_depth.clone(); }
            if page.children_style.is_none() { page.children_style = style.clone(); }
            if page.children_group.is_none() { page.children_group = group.clone(); }
        }
    }
}

/// A page's names and claims per name-list field, `location` aside (it is
/// [`super::card::CardFacts::location`]).
#[derive(Debug, Clone, Default)]
pub struct TermFacts {
    pub values: Vec<(String, Vec<String>)>,
    pub claims: Vec<(String, String)>,
}

/// What a page gives each field the site's kinds read.
/// The claims stay unresolved until the page's title is known.
fn term_facts(fm: &FrontMatter, text: &str, kinds: &[crate::terms::kinds::TermKind]) -> (TermFacts, Vec<(String, crate::terms::TermClaim)>) {
    let mut raw = None;
    let mut raw_value = |key: &str| raw.get_or_insert_with(|| crate::frontmatter::frontmatter_map(text)).get(key).cloned();
    let mut facts = TermFacts::default();
    let mut claims = Vec::new();
    for field in kinds.iter().flat_map(|k| &k.fields).filter(|f| *f != "location") {
        let values = match field.as_str() {
            "author" => fm.author.clone().unwrap_or_default(),
            "tags" => fm.tags.clone().unwrap_or_default(),
            "editor" => fm.editor.clone().unwrap_or_default(),
            "jury" => fm.jury.clone().unwrap_or_default(),
            declared => raw_value(declared).and_then(|v| crate::frontmatter_union::normalize_name_list(&v).ok()).unwrap_or_default(),
        };
        facts.values.push((field.clone(), values));
    }
    for field in kinds.iter().flat_map(|k| &k.fields) {
        let claim = match field.as_str() {
            "author" => fm.author_page.clone(),
            "tags" => fm.tag_page.clone(),
            "editor" => fm.editor_page.clone(),
            "jury" => fm.jury_page.clone(),
            "location" => fm.place_page.clone(),
            declared => raw_value(&crate::terms::claim_field_key(declared))
                .and_then(|v| crate::frontmatter_union::normalize_term_claim(&v).ok().flatten()),
        };
        claims.extend(claim.map(|claim| (field.clone(), claim)));
    }
    (facts, claims)
}

/// Every page of a site, in the build's walk order: each one's source path
/// and facts at the same index.
#[derive(Debug, Clone, Default)]
pub struct SitePages {
    pub paths: Vec<String>,
    pub pages: Vec<PageFacts>,
    /// Each page's own `cascade:` at the same index, which a preview applies to declared fields.
    pub cascades: Vec<Option<HashMap<String, serde_yaml::Value>>>,
    pub site_lang: Language,
    pub has_content_folders: bool,
    pub has_language_trees: bool,
    /// The home page's title, else the folder's name.
    pub site_name: String,
    pub terms: crate::terms::index::TermIndex,
    /// `[site].series_position`: whether series navigation says "2 of 4".
    pub series_position: bool,
}

impl SitePages {
    /// What a listing reads about the site as a whole.
    pub fn listing_site(&self) -> super::listing::ListingSite {
        super::listing::ListingSite { has_language_trees: self.has_language_trees, has_content_folders: self.has_content_folders }
    }

    /// The series navigation drawn on the page at `path`, as the build draws it.
    /// `url` turns a url path into a link.
    pub fn series_nav(&self, path: &str, url: &dyn Fn(&str) -> String, typesetting: Option<&str>) -> Option<String> {
        use super::series;
        let i = self.paths.iter().position(|p| p == path)?;
        let page = &self.pages[i];
        let parent = series::series_parent(page, &self.pages)?;
        series::nav(page, parent, &series::chain(&self.pages, parent), url, page.lang, typesetting, self.series_position)
    }

    /// The masthead the build draws on the page at `path`: the trail, or the
    /// linked site name, and the nav bar's page items. It leaves out the logo,
    /// term-kind entries, the toggles, `[site].header`'s other modes and the
    /// trail the build forces onto a places root.
    pub fn masthead(&self, path: &str) -> Option<String> {
        use super::nav;
        let page = &self.pages[self.paths.iter().position(|p| p == path)?];
        let url = Some(page.url_path.as_str());
        let lang = nav::chrome_lang(url, page.lang, self.site_lang);
        let home_path = nav::home_path(url, &page.edition, page.lang, self.site_lang);
        let title = self.site_title(page.lang);
        let left = match nav::breadcrumb_segments(page, &self.pages, &title, self.has_content_folders, false) {
            Some(segments) if !segments.is_empty() => nav::trail_html(&segments, &nav::TrailMarkup {
                home_path: &home_path, logo_html: "", current: nav::CurrentCrumb::Skipped, source_fm: false, lang: page.lang,
            }),
            _ => format!(r#"<div class="nav-left"><a href="{home_path}" class="site-name">{title}</a></div>"#),
        };
        let bar = nav::nav_bar_pages(&self.pages, lang, &page.edition, self.has_content_folders);
        let items = nav::sort_root_nav_items(nav::nav_items(&bar, Some(&page.url_path), page.lang), &self.pages, &page.edition);
        let links: String = items.into_iter().map(|item| item.html).collect();
        let links = if links.is_empty() { links } else { format!(r#"<div class="nav-links" id="nav-links">{links}</div>"#) };
        Some(format!(r#"<header><nav class="main-nav container"><div class="nav-content">{left}<div class="nav-right">{links}</div></div></nav></header>"#))
    }

    /// The folder title the build draws above a folder home's body, for the
    /// page at `path` with body `body_markdown`; `None` off a folder home. A
    /// site or edition home sits under the masthead, which names the site, so
    /// its title is hidden.
    pub fn folder_heading(&self, path: &str, body_markdown: &str) -> Option<String> {
        let page = &self.pages[self.paths.iter().position(|p| p == path)?];
        page.is_folder_index.then(|| crate::heading::folder_heading(body_markdown, &page.title, false, crate::home::is_language_root(&page.url_path)))
    }

    /// The footer the build draws on the page at `path`: the links to
    /// `footer: true` pages, or the language tree's `footer.md` (the site's own
    /// for a tree with none) rendered from `texts`. It leaves out the feed
    /// link, which only a published site shows, the subscribe form and plugin
    /// widgets.
    pub fn footer(&self, path: &str, texts: &HashMap<String, String>, inputs: &super::SiteInputs) -> Option<String> {
        use super::nav::{self, footer, slot};
        let page = &self.pages[self.paths.iter().position(|p| p == path)?];
        let url = Some(page.url_path.as_str());
        let element = footer::footer_html(&self.pages, url, nav::chrome_lang(url, page.lang, self.site_lang), &page.edition, self.site_lang, None);
        let sources = slot::slot_sources(&self.pages);
        let tree = crate::home::lang_tree_prefix(&page.url_path).map(|t| t.to_lowercase()).unwrap_or_default();
        let source = [tree, String::new()].into_iter().find_map(|tree| sources.chosen.get(&(tree, slot::Slot::Footer)));
        let fill = source.and_then(|p| p.source_path.as_deref())
            .and_then(|path| Some(super::render_fill(path, texts.get(path)?, inputs).body_html))
            .unwrap_or_default();
        let filled = element.replace("<!-- slot:footer-left -->", &fill).replace("<!-- slot:footer-end -->", "");
        Some(footer::strip_empty_footer(filled, !fill.trim().is_empty(), false, None))
    }

    /// The site's name on a page in `lang`: its edition home's own title, else the site name.
    pub fn site_title(&self, lang: Language) -> String {
        localized_site_title(&self.pages, lang, self.site_lang, &self.site_name, |p| &p.label)
    }
}

/// `lang`'s home page: `<lang>/index.html` off the site's language, else the site's `index.html`.
pub fn edition_home<P: SortableDoc>(pages: &[P], lang: Language, site_lang: Language) -> Option<&P> {
    let own = (lang != site_lang).then(|| format!("{}/index.html", lang.code()));
    own.and_then(|own| pages.iter().find(|p| p.url_path() == own))
        .or_else(|| pages.iter().find(|p| p.url_path() == "index.html"))
}

/// The site's name on a page in `lang`: the `title` of that edition's own
/// home, unless it is missing or only a filename, else `fallback`.
pub fn localized_site_title<P: SitePage>(pages: &[P], lang: Language, site_lang: Language, fallback: &str, title: impl Fn(&P) -> &str) -> String {
    if lang == site_lang {
        return fallback.to_string();
    }
    edition_home(pages, lang, site_lang)
        .filter(|p| p.url_path() != "index.html" && p.source_path().is_some())
        .map(title)
        .filter(|t| !t.is_empty() && !crate::home::is_index_stem(t))
        .map_or_else(|| fallback.to_string(), str::to_string)
}

/// The `title` and `date` a page lists under `inferred:`, filled from the
/// files it still embeds, through the resolver the build uses: the first ready
/// derivation that has a field gives it, and the page's own value wins.
fn fill_inferred(fm: &mut FrontMatter, path: &str, text: &str, note: &dyn Fn(&str) -> Option<String>, graph: &crate::content_graph::ContentGraph, bundle: &super::SiteBundle) {
    use crate::resolve::embeds::derived::{Derivations, DerivedFragment, DerivedTable};
    let Some(listed) = fm.inferred.as_deref().filter(|l| !l.is_empty() && !bundle.derived.is_empty()) else { return };
    let mut table = DerivedTable::new();
    for (ext, fragment) in bundle.derivable.iter().flat_map(|(ext, fragments)| fragments.iter().map(move |f| (ext, f))) {
        table.declare(ext, fragment);
    }
    let reader = |file: &str, fragment: &str| match bundle.derived.get(file) {
        None => DerivedFragment::Pending,
        Some(record) if record.fragments.iter().any(|f| f == fragment) => DerivedFragment::Ready { markdown: String::new(), facts: record.facts.clone() },
        Some(_) => DerivedFragment::Failed { message: String::new() },
    };
    let facts = crate::resolve::resolve_content_with_derivations(
        path, text, graph, note, &Default::default(),
        &crate::asset_snapshot::AssetSnapshot::new(), Some(&Derivations { table: &table, reader: &reader }),
    ).derived_facts;
    if let Some(title) = facts.fact_for("title", fm.title.as_deref(), listed) {
        fm.title = Some(title);
    }
    if let Some(date) = facts.fact_for("date", fm.date.as_deref(), listed) {
        fm.date = Some(date);
    }
}

/// The folder a page shares with its translations: its source folder, less a
/// leading language tree, so `a/x.md` and `zh-hans/a/x.md` pair.
fn translation_directory(path: &str) -> String {
    let within = crate::home::lang_tree_prefix(path).and_then(|tree| path.strip_prefix(tree)).and_then(|rest| rest.strip_prefix('/')).unwrap_or(path);
    std::path::Path::new(within).parent().and_then(|p| p.to_str()).unwrap_or_default().to_string()
}

/// The site's language and each folder's, settled once for every page.
struct SiteLangs {
    site: Language,
    folders: HashMap<String, Language>,
}

/// Each folder's language from its index's `lang:`, else a vote over the
/// languages the host detected in its pages (none without a detector).
fn folder_languages(paths: &[&str], read: &[(FrontMatter, String)], bundle: &super::SiteBundle, detected_pages: &HashMap<&str, &crate::i18n::vote::Detected>) -> HashMap<String, Language> {
    let declared: HashMap<&str, String> = paths.iter().zip(read)
        .filter_map(|(p, (fm, _))| Some((*p, fm.lang.as_deref()?.trim().to_string())))
        .filter(|(_, code)| crate::home::is_known_language_code(code))
        .collect();
    let partial: std::collections::HashSet<&str> = paths.iter().zip(read).filter(|(_, (fm, _))| fm.partial == Some(true)).map(|(p, _)| *p).collect();
    let detected = |path: &str| detected_pages.get(path).map(|d| (d.lang.as_deref().and_then(Language::from_code), d.weight));
    crate::i18n::vote::folder_languages(
        paths.iter().copied(),
        &|p| declared.get(p).cloned(),
        &|p| crate::source_edit::policy::is_excluded_from_pages(p) || partial.contains(p),
        bundle.lang_declared,
        &mut |_, files| crate::i18n::vote::language_vote(files.iter().filter_map(|f| detected(f))),
    )
}

/// The date listings sort a page by: an event's start, else `date:`, else a
/// stamp on the file name (written into `fm.date`). Also whether the page
/// declared a date itself.
pub fn listing_date(fm: &mut FrontMatter, stem: &str) -> (Option<String>, bool) {
    let event_when = EventSpan::from_fields(fm.start.as_deref(), fm.end.as_deref()).map(|e| e.start.sort_key());
    let dated = fm.date.is_some() || fm.start.is_some();
    if !dated {
        fm.date = crate::date::parse_filename_stamp(stem).map(|s| s.page_date());
    }
    (event_when.or_else(|| fm.date.clone()), dated)
}

/// What a listing sort reads of one page: its date, whether the page declared
/// it, the title it shows, and the title taken from its file name.
pub struct ListingFacts {
    pub date: Option<String>,
    pub dated: bool,
    pub label: String,
    pub filename_title: String,
    /// No title of its own: its label is its opening words.
    pub untitled: bool,
}

/// The build's own reading of a page for the listing sort. The build and the
/// file tree both call it, so the two orders cannot drift apart. `body` is the
/// page's markdown after its frontmatter; `stem` is the file name without its
/// extension.
pub fn listing_facts(fm: &mut FrontMatter, path: &str, stem: &str, body: &str, root_name: &str, is_home_override: bool, math: bool) -> ListingFacts {
    use crate::heading;
    let slot_only = super::nav::slot::SourceRole::of(path, fm.partial == Some(true), None).slot_only;
    let (date, dated) = listing_date(fm, stem);
    let filename_title = heading::filename_text_with_root(path, Some(root_name));
    let untitled = heading::is_untitled_stamp(path, fm.title.as_deref(), dated);
    let label = if untitled {
        // The build reads the body after source hygiene, before link resolution.
        let (source, _) = crate::resolve::prepare_markdown_source(body, 0);
        heading::opening_words(&super::excerpt::extract_description(&source, math)).unwrap_or_else(|| filename_title.clone())
    } else {
        let state = heading::compute(heading::HeadingInputs {
            file_path: path,
            frontmatter_title: fm.title.as_deref(),
            body_markdown: body,
            root_folder_name: Some(root_name),
            is_home_override,
            slot_only,
            dated,
        });
        if state.text.is_empty() { filename_title.clone() } else { state.text }
    };
    ListingFacts { date, dated, label, filename_title, untitled }
}

/// One page's own facts, before any other page is consulted, and its language.
fn one_page(
    path: &str,
    url_path: String,
    mut fm: FrontMatter,
    body: &str,
    root_name: &str,
    langs: &SiteLangs,
    bundle: &super::SiteBundle,
) -> PageFacts {
    fm.normalize();
    // `sidebar:` lists a folder in the rail, read as `children_source`.
    let _ = crate::frontmatter_typed::apply_sidebar_alias(&mut fm);
    let event = EventSpan::from_fields(fm.start.as_deref(), fm.end.as_deref());
    let stem = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let slot_only = super::nav::slot::SourceRole::of(path, fm.partial == Some(true), None).slot_only;
    let folder = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let inferred = langs.folders.get(folder).copied();
    let ancestor = crate::i18n::folder_language(path, inferred, slot_only);
    let (lang, clean_stem) = crate::i18n::resolve_document_language(fm.lang.as_deref(), if stem.is_empty() { "untitled" } else { stem }, langs.site, ancestor);
    let content_lang = crate::i18n::declared_lang_tag(fm.lang.as_deref(), stem, path, ancestor).unwrap_or_else(|| crate::i18n::lang_tag(&bundle.lang));

    let parent_name = folder.rsplit('/').next().filter(|_| !folder.is_empty()).unwrap_or(root_name);
    let by_name = crate::home::is_home_file(&stem.to_lowercase(), parent_name);
    let home_url = if folder.is_empty() { "index.html".to_string() } else { format!("{folder}/index.html") };
    let is_home_override = !by_name && url_path == home_url;
    let is_folder_index = by_name || is_home_override;

    let ListingFacts { date: when, label, filename_title, untitled, .. } = listing_facts(&mut fm, path, stem, body, root_name, is_home_override, bundle.math.unwrap_or(true));
    let order_match_name = crate::sort::order_match_name(is_folder_index, Some(path), &url_path, &clean_stem).to_string();
    let nav_label = fm.nav_label_text();
    let nav_cta = fm.draws_nav_cta();
    let nav_link = super::nav::nav_link(fm.external_url.as_deref()).map(str::to_string);
    let pageless = fm.partial == Some(true) && fm.listed == Some(true);
    let card = super::card::CardFacts {
        posted_date: fm.date.clone(),
        text: super::card::card_text(fm.description.as_deref(), fm.byline.as_ref().and_then(|b| b.first()).map(String::as_str), || super::excerpt::opening(&crate::resolve::prepare_markdown_source(body, 0).0, bundle.math.unwrap_or(true)).map(|o| o.text)),
        cover: fm.cover.as_deref().and_then(|c| super::card::frontmatter_cover(c, path)),
        cover_type: fm.cover_type.clone(),
        outlet: super::card::outlet_href(fm.external_url.as_deref(), pageless),
        by_stranger: bundle.plain.is_plain(path),
        kicker: fm.publisher.clone().filter(|s| !s.is_empty()),
        location: fm.location.clone().unwrap_or_default(),
        tickets: event.and(fm.tickets.clone()),
        online: event.and(fm.online.clone()),
        subtitle: super::card::trimmed(fm.subtitle.as_deref()),
    };
    PageFacts {
        untitled,
        date: when,
        order: fm.order,
        declared_sort: fm.sort,
        is_folder_index,
        order_match_name,
        clean_stem,
        title: crate::heading::page_title(is_folder_index, fm.title.as_deref(), &filename_title, &label),
        label,
        layout: fm.layout,
        series: fm.series,
        draft: fm.draft,
        listed: fm.listed,
        search_engines: fm.search_engines,
        slot_only,
        hidden_home: None,
        direct_children_sort: None,
        source_path: Some(path.to_string()),
        lang,
        edition: String::new(),
        content_lang,
        is_root_level: crate::home::is_edition_top_level(path, &bundle.lang),
        partial: slot_only && fm.partial == Some(true) && fm.draft != Some(true),
        nav: fm.nav,
        footer: fm.footer,
        slot: fm.slot,
        nav_label,
        nav_cta,
        nav_link,
        breadcrumb: fm.breadcrumb,
        translates_home: false,
        passthrough_root: None,
        also_in: fm.also_in.unwrap_or_default(),
        translations: Vec::new(),
        children_source: fm.children_source,
        children_depth: fm.children_depth,
        children_listed: fm.children_listed,
        term_listing: None,
        children_style: fm.children_style.map(Resolved::frontmatter),
        children_group: fm.children_group.map(Resolved::frontmatter),
        children_covers: fm.children_covers,
        children_when: fm.children_when,
        children_limit: fm.children_limit,
        children_off: fm.children == Some(false),
        terms: TermFacts::default(),
        awaits_event_date: false,
        section: None,
        event,
        url_path,
        card,
    }
}

#[cfg(test)]
#[path = "site_page_tests.rs"]
mod tests;
