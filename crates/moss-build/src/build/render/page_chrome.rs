//! Common shell facts for authored pages and generated folder indexes.

use crate::build::assets::paths::{compute_content_hash, PathResolver};
use crate::build::assets::theme_modules::ThemeModules;
use crate::build::cloud_ledger::InputEvidence;
use crate::build::components::nav::NavigationBuilder;
use moss_core::page::nav::TrailRule;
use crate::build::emit::scripts::ScriptAssets;
use crate::build::page::layout::LayoutConfig;
use crate::build::page::meta::escape_html_attr;
use crate::build::page::shell::ShellVars;
use crate::build::served_path::served_address;
use crate::build::types::ParsedDocument;
use crate::i18n::Language;
use crate::types::content::ProjectStructure;
use std::collections::HashMap;
use std::path::Path;

use super::config::{resolve_data_attr, resolve_comments_attr};

/// Every page's `<html>` takes the sidebar layout class while any page asks
/// for a sidebar.
pub(super) fn has_sidebar_layout(documents: &[ParsedDocument]) -> bool {
    documents.iter().any(|d| d.sidebar.is_some())
}

pub(super) enum PageFamily {
    Authored,
    GeneratedFolder,
}

/// The same asset snapshot every page links and the emitter writes.
pub(super) struct ChromeAssets<'a> {
    pub paths: PathResolver,
    pub scripts: &'a ScriptAssets,
    pub has_user_css: bool,
    pub has_user_js: bool,
    pub page_owned: &'a PageOwnedAssets,
    pub head_alternates: Option<&'a str>,
    pub theme_modules: &'a ThemeModules,
}

pub(super) struct PageChromeContext<'a, 'd> {
    pub documents: &'d [ParsedDocument],
    pub project: &'a ProjectStructure,
    pub layout: &'a LayoutConfig,
    pub site_lang: Language,
    pub assets: ChromeAssets<'a>,
    pub show_rss_in_footer: bool,
    pub emit_source_lines: bool,
    pub has_sidebar_layout: bool,
    pub trail: TrailRule<'d>,
    /// The build's media lookup, for the logo's intrinsic size.
    pub media_lookup: &'a crate::build::media::dimensions::MediaDimensionLookup,
}

/// What the page's own render takes from the site's layout, folded into its
/// fingerprint so a change reaches exactly the pages it affects.
pub(crate) fn shell_facts(layout: &LayoutConfig, trail: &TrailRule<'_>, doc: &ParsedDocument) -> crate::build::facade::ShellFacts {
    crate::build::facade::ShellFacts {
        path_menu: has_path_menu(layout, trail, Some(doc)),
        verify_link: layout.page_link(&doc.url_path).map(str::to_string),
    }
}

/// Whether the page's path follows the reader and its words open their
/// folders: a `[site].floating_nav` site, and a page that draws a trail. The
/// render verdict folds it into the page's fingerprint, so a toggle re-renders
/// only the pages whose answer moved.
pub(crate) fn has_path_menu(layout: &LayoutConfig, trail: &TrailRule<'_>, doc: Option<&ParsedDocument>) -> bool {
    layout.floating_nav && layout.header == crate::build::components::nav::HeaderMode::Brand
        && doc.is_some_and(|d| !d.bare && trail.island_shows(d, layout.is_explorer_root(d)))
}

/// `contents: pictures`, and whether the island lists the page's sections:
/// sections too short to navigate get no list unless `contents: pictures`
/// asks for one. A bare page never takes `contents: pictures`.
fn contents_lane(doc: Option<&ParsedDocument>) -> (bool, bool) {
    let pictures = doc.is_some_and(asks_for_pictures);
    (pictures, pictures || doc.is_some_and(|d| d.contents_list))
}

/// The name the page's nav bar gives the site: the configured one, else the
/// home's title, each as `doc`'s language has it.
pub(crate) fn site_title(
    documents: &[ParsedDocument],
    site_name: &str,
    has_homepage: bool,
    site_lang: crate::i18n::Language,
    doc: Option<&ParsedDocument>,
) -> String {
    let fallback = if site_name.is_empty() {
        has_homepage
            .then(|| documents.iter().find(|d| d.url_path == "index.html"))
            .flatten()
            .map(|d| d.title.clone())
            .filter(|t| !moss_core::home::is_index_stem(t))
            .unwrap_or_else(|| crate::i18n::t(site_lang, "site").to_string())
    } else {
        site_name.to_string()
    };
    doc.map_or(fallback.clone(), |d| {
        moss_core::page::site_page::localized_site_title(documents, d.lang, site_lang, &fallback, |d| &d.title)
    })
}

impl PageChromeContext<'_, '_> {
    pub fn site_title(&self, doc: Option<&ParsedDocument>) -> String {
        let has_homepage = self.project.homepage_file.is_some();
        site_title(self.documents, &self.layout.site_name, has_homepage, self.site_lang, doc)
    }

    /// Page-specific body and metadata are filled by the caller. The generated
    /// family keeps its root logo and CSS whitespace for output compatibility.
    pub fn shell_vars(
        &self,
        doc: Option<&ParsedDocument>,
        family: PageFamily,
        is_homepage: bool,
        force_breadcrumb: bool,
        column: Option<&str>,
        site_url: &crate::build::site_url::SiteUrl,
    ) -> ShellVars {
        let generated = matches!(family, PageFamily::GeneratedFolder);
        let bare = doc.is_some_and(|d| d.bare);
        let (contents_pictures, contents_list) = contents_lane(doc);
        let path_menu = has_path_menu(self.layout, &self.trail, doc);
        let site_title = self.site_title(doc);
        let ui_lang = doc.map(|d| d.lang).unwrap_or(self.site_lang);
        let page_lang_tag = doc.and_then(|d| d.lang_tag.clone())
            .unwrap_or_else(|| self.layout.lang_tag.clone());
        let logo_is_own_field = doc.is_some_and(|d| {
            d.logo.is_some() && (d.url_path == "index.html"
                || d.url_path == format!("{}/index.html", d.lang.code()))
        });
        // Generated folders historically scope the initial navigation in their
        // own language; authored pages scope it in the site language.
        let page_css_link = self.assets.page_owned.link(doc.and_then(|d| d.source_path.as_deref()), &self.assets.paths);
        let nav_themed = self.assets.has_user_css || !page_css_link.is_empty();
        let mut nav = NavigationBuilder::new(
            self.documents, &site_title, doc.map(|d| d.url_path.as_str()),
            if generated { ui_lang } else { self.site_lang }, self.project.has_content_folders,
        ).with_color_scheme(self.layout.color_scheme).with_search(self.layout.assets.search).with_header_mode(self.layout.header).with_term_nav(self.layout.term_nav.clone(), doc.map_or("", |d| d.edition.as_str()))
            .with_asset_snapshot(self.media_lookup.asset_snapshot()).with_themed(nav_themed);
        if !generated {
            nav = nav.with_source_fm(self.emit_source_lines, self.emit_source_lines && logo_is_own_field);
        }
        let logo = if !generated && ui_lang != self.site_lang {
            let root = format!("{}/index.html", ui_lang.code());
            self.documents.iter().find(|d| d.url_path == root)
                .and_then(|d| d.logo.clone())
                .or_else(|| self.layout.logo_path.clone())
        } else {
            self.layout.logo_path.clone()
        };
        if let Some(logo) = logo {
            nav = nav.with_logo(logo);
        }
        if let Some(d) = doc {
            if let Some(segments) = self.trail.segments(d, self.documents, &site_title, force_breadcrumb) {
                nav = nav.with_breadcrumb(segments, force_breadcrumb);
            }
            let roots = super::lang_roots::site_lang_roots(self.documents, self.site_lang);
            let multi = super::lang_roots::site_publishes_multiple_languages(self.documents, &roots, self.site_lang);
            let links = crate::i18n::site_languages::other_language_links(
                &page_lang_tag, &d.translations, &roots, multi,
            );
            if !contents_list { nav = nav.without_island_sections(); }
            nav = nav.with_translations(ui_lang, &page_lang_tag, links);
        }
        // The site's row is resolved once (`nav::resolve_row`); a page with
        // `contents: pictures` asks for it on its own.
        let headerless = self.layout.header == crate::build::components::nav::HeaderMode::None;
        let header_scroll = match self.layout.header_scroll {
            crate::build::components::nav::HeaderScroll::Static if contents_pictures => crate::build::components::nav::HeaderScroll::Hide,
            scroll => scroll,
        };
        let has_header = !bare;
        let row = has_header && (self.layout.floating_nav || contents_pictures);
        nav = nav.with_row(row);
        // Gated like the canonical link: a relative hreflang misleads
        // crawlers, so absent is safer than wrong.
        let hreflang_links = doc.filter(|_| site_url.is_deployed()).and_then(|d| {
            crate::build::page::meta::build_hreflang_link_tags(
                &page_lang_tag, &d.url_path, &d.translations, site_url.as_str(), &self.layout.lang_tag,
            )
        });
        let paths = &self.assets.paths;
        let page_source = doc.and_then(|d| d.source_path.as_deref());
        let (theme_js_tag, theme_importmap) = self.assets.theme_modules.shell_tags(
            paths, self.assets.has_user_js, &self.assets.scripts.theme_api_attrs(&self.layout.assets),
        );
        let indexable = doc.is_none_or(|d| d.is_indexable());
        let mut body_attrs = String::new();
        if self.emit_source_lines { body_attrs.push_str(" data-moss-preview"); }
        // Pagefind's own word for "not this page", read by `feeds::search::read_pages`.
        if !indexable { body_attrs.push_str(r#" data-pagefind-ignore="all""#); }
        use moss_core::page::site_page::SitePage as _;
        if is_homepage {
            body_attrs.push_str(r#" data-page="home""#);
        } else if doc.is_some_and(|d| d.is_not_found_page()) {
            body_attrs.push_str(r#" data-page="404""#);
        }
        // The page's published address, spelled as the sitemap and links spell
        // it. A page with no document is the synthetic homepage.
        let address = served_address(doc.map(|d| d.url_path.as_str()).unwrap_or("index.html"));
        body_attrs.push_str(&format!(r#" data-path="{}""#, escape_html_attr(&address)));
        if contents_pictures { body_attrs.push_str(r#" data-contents="pictures""#); }
        if bare { body_attrs.push_str(r#" data-chrome="none""#); }
        if path_menu { body_attrs.push_str(" data-path-menu"); }
        // The body names the mode only where there is a header. One laid over
        // the page's opening hero scrolls away with it rather than stay.
        let header_over = doc.is_some_and(|d| d.header_over.is_some());
        if has_header && !(header_over && header_scroll == crate::build::components::nav::HeaderScroll::Sticky) {
            if let Some(value) = header_scroll.attr_value() {
                body_attrs.push_str(&format!(r#" data-header-scroll="{value}""#));
            }
        }
        if let Some(section) = doc.and_then(|d| d.section.as_ref()) {
            if !section.segment.is_empty() {
                body_attrs.push_str(&format!(r#" data-section="{}""#, escape_html_attr(&section.segment)));
            }
            body_attrs.push_str(&format!(r#" style="{}""#, escape_html_attr(&section.style())));
        }
        let homepage = self.project.homepage_file.as_ref()
            .and_then(|_| self.documents.iter().find(|d| d.url_path == "index.html"));
        // Generated indexes have always read root analytics even when the
        // scanner has no homepage-file designation (for an empty site).
        let analytics_home = if generated {
            self.documents.iter().find(|d| d.url_path == "index.html")
        } else { homepage };
        let column = column.map(str::to_string);
        ShellVars {
            title: String::new(),
            css_path: paths.css_path(), js_path: paths.js_path(),
            lazy_chunk_attrs: self.assets.scripts.lazy_chunk_attrs(&self.layout.assets),
            navigation: nav.generate_navigation(),
            has_header,
            bare,
            colophon: self.layout.colophon,
            color_scheme: self.layout.color_scheme,
            theme_color: self.layout.theme_color.clone(),
            colophon_credit: self.layout.colophon_credit.clone(),
            // A bare page keeps only the controls, loose where a headerless
            // site's header puts them at the top of the page.
            bare_nav: if bare { nav.nav_icons_html("") } else { String::new() },
            footer: (!bare).then(|| nav.generate_footer(self.show_rss_in_footer)),
            favicon: Some(paths.favicon_link()),
            apple_touch_icon: paths.apple_touch_icon_link(),
            head_alternates: Some([self.assets.head_alternates.unwrap_or_default(), doc.and_then(crate::build::markdown::copy::head_link).as_deref().unwrap_or_default(), self.layout.profile_links.as_str(), doc.and_then(|d| self.layout.page_link(&d.url_path)).unwrap_or_default()]
                .iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join("\n    "))
                .filter(|tags| !tags.is_empty()),
            analytics: analytics_home.and_then(|d| d.analytics.as_ref()).map(|a| a.to_script_tag()),
            body_attrs,
            lang: page_lang_tag, ui_lang,
            user_css_link: Some(format!(
                "{}{}",
                self.assets.has_user_css.then(|| format!(
                    "{}{}", if generated { "\n    " } else { "" }, themes_layer_import(&paths.user_css_path()),
                )).unwrap_or_default(),
                page_css_link,
            )).filter(|tags| !tags.is_empty()),
            user_js_tag: Some(format!(
                "{}{}",
                theme_js_tag.unwrap_or_default(),
                self.assets.page_owned.script(page_source, paths),
            )).filter(|tags| !tags.is_empty()),
            theme_importmap,
            has_sidebar_layout: self.has_sidebar_layout,
            runtime_js_tags: self.assets.scripts.shell_tags(&self.layout.assets, doc.map(|d| &d.features), paths),
            inline_js: self.assets.scripts.inline_tags(&self.layout.assets),
            nav_themed,
            content_width_attr: resolve_data_attr(column.as_ref(), None, "content-width", None),
            typesetting_attr: resolve_data_attr(doc.and_then(|d| d.typesetting.as_ref()), self.layout.typesetting.as_ref(), "typesetting", Some("horizontal")),
            comments_attr: resolve_comments_attr(doc.and_then(|d| d.comments), self.layout.comments),
            homepage_content: String::new(), latest_list: None, latest_sidebar: None,
            page_wrapper_class: String::new(), hero_section: None, header_attrs: header_none_attr(headerless).to_string(),
            share_cover_attr: String::new(), share_qr_attr: String::new(), main_class: String::new(),
            date: None, formatted_date: None, date_line: None, short_date: None, content: None,
            description: None, og_tags: None, twitter_tags: None, canonical_link: None,
            hreflang_links, schema_json_ld: None, embed_head_assets: String::new(),
            post_article: String::new(), lightbox: String::new(), robots_meta: self.layout.ai.robots_tag(doc.is_some_and(|d| d.is_noindex())).map(|t| format!("\n    {t}")),
        }
    }
}

// A page's own script and stylesheet: `essay.js` and `essay.css` beside
// `essay.md` (same folder, same stem as the page's source file). The files stay
// ordinary site files, published at their own address; this only decides which
// page links them. It is resolved at render time rather than stored on
// `ParsedDocument` because a parse-cache replay would otherwise keep describing
// a sibling that has since appeared or gone.

/// A sibling file's source path and the hash of its bytes.
#[derive(Debug, Clone)]
struct Owned {
    source: String,
    hash: String,
}

#[derive(Debug, Clone, Default)]
struct Pair {
    css: Option<Owned>,
    js: Option<Owned>,
}

/// Every page-owned file of one build, keyed by the owning page's source path.
#[derive(Debug, Default)]
pub(super) struct PageOwnedAssets {
    by_page: HashMap<String, Pair>,
}

fn stem_key(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(stem, _)| stem)
}

impl PageOwnedAssets {
    pub fn collect(project: &ProjectStructure, root: &Path, evidence: &InputEvidence) -> Result<Self, String> {
        let page_stems: HashMap<&str, &str> = project
            .markdown_files
            .iter()
            .map(|f| (stem_key(&f.path), f.path.as_str()))
            .collect();
        let mut by_page: HashMap<String, Pair> = HashMap::new();
        for file in &project.other_files {
            let is_css = file.file_type == "css";
            if !is_css && file.file_type != "js" {
                continue;
            }
            let Some(page) = page_stems.get(stem_key(&file.path)) else { continue };
            let label = if is_css { "page stylesheet" } else { "page script" };
            let Some(text) = crate::build::cloud_readiness::read_optional_build_input(
                &crate::build::scan::path_collision::on_disk(root, &file.path), label, evidence,
            )? else { continue };
            let owned = Owned { source: file.path.clone(), hash: compute_content_hash(&text) };
            let pair = by_page.entry((*page).to_string()).or_default();
            if is_css { pair.css = Some(owned) } else { pair.js = Some(owned) }
        }
        Ok(Self { by_page })
    }

    fn href(owned: &Owned, paths: &PathResolver) -> String {
        format!("{}?v={}", paths.resolve_url(&owned.source), owned.hash)
    }

    /// The import of the page's stylesheet, with its leading indent, or `""`.
    pub fn link(&self, page_source: Option<&str>, paths: &PathResolver) -> String {
        page_source.and_then(|p| self.by_page.get(p)).and_then(|pair| pair.css.as_ref()).map_or_else(
            String::new,
            |css| format!("\n    {}", themes_layer_import(&Self::href(css, paths))),
        )
    }

    /// The module `<script>` for the page's script, with its leading indent, or `""`.
    pub fn script(&self, page_source: Option<&str>, paths: &PathResolver) -> String {
        page_source.and_then(|p| self.by_page.get(p)).and_then(|pair| pair.js.as_ref()).map_or_else(
            String::new,
            |js| format!("\n    <script type=\"module\" src=\"{}\"></script>", escape_html_attr(&Self::href(js, paths))),
        )
    }
}

/// A stylesheet imported into the `themes` cascade layer. Browsers ignore a
/// `layer` attribute on `<link>`; `@import … layer()` is the standard form.
/// `<style>` is raw text, so the URL is a CSS string and `<` is escaped so
/// it can never close the element. It needs no `style-src` beyond the inline
/// `<style>` moss already ships.
pub(crate) fn themes_layer_import(href: &str) -> String {
    let mut url = String::with_capacity(href.len());
    for c in href.chars() {
        match c {
            '\\' | '"' => { url.push('\\'); url.push(c); }
            '<' => url.push_str("\\3c "),
            c if c.is_control() => url.push_str(&format!("\\{:x} ", u32::from(c))),
            c => url.push(c),
        }
    }
    format!(r#"<style>@import url("{url}") layer(themes);</style>"#)
}

/// The URL of every top-level `@import` in `css`, as written.
pub(crate) fn css_import_urls(css: &str) -> Vec<String> {
    use cssparser::Token;
    let mut input = cssparser::ParserInput::new(css);
    let mut parser = cssparser::Parser::new(&mut input);
    let mut urls = Vec::new();
    let mut after_import = false;
    while let Ok(token) = parser.next() {
        let url = match token.clone() {
            Token::AtKeyword(name) => {
                after_import = name.eq_ignore_ascii_case("import");
                continue;
            }
            Token::UnquotedUrl(url) | Token::QuotedString(url) if after_import => Some(url.to_string()),
            Token::Function(name) if after_import && name.eq_ignore_ascii_case("url") => parser
                .parse_nested_block(|p| -> Result<String, cssparser::ParseError<'_, ()>> {
                    Ok(p.expect_string()?.to_string())
                })
                .ok(),
            _ => None,
        };
        after_import = false;
        urls.extend(url);
    }
    urls
}

/// The members-only version of every members page among the `published`
/// pages, with the path it is written at. It is the page rendered from its
/// whole source: the same page as its public version in everything but the
/// body, with no share card of its own. A draft has none, and neither has a
/// page with no public version, since the address would then answer members
/// with a page nobody published.
pub(super) fn render_gated_pages<'d>(
    context: &super::html::RenderCtx<'_, 'd>,
    documents: &[crate::build::types::ParsedDocument],
    published: &std::collections::BTreeSet<String>,
) -> Result<Vec<(crate::build::served_path::ServedPath, String, Option<moss_core::frontmatter::members::Gate>)>, String> {
    let gated = documents.iter().filter(|doc| doc.draft != Some(true) && published.contains(&doc.url_path));
    gated.filter_map(|doc| Some((doc, doc.members_full.as_deref()?))).map(|(doc, full)| {
        let address = crate::build::served_path::ServedPath::from_source(&doc.url_path)
            .map_err(|e| format!("Failed to construct article URL path: {e}"))?;
        let whole = doc.with_body_of(full);
        let html = super::html::render_page(context, Some(&whole), crate::build::render::lang_roots::is_language_root(&doc.url_path), None)?;
        Ok((address.gated(), html, doc.members_gate))
    }).collect()
}

/// The header's mark under `[site].header = "none"`: the stylesheet takes it
/// out of the flow and hides the name at the top.
pub(crate) fn header_none_attr(headerless: bool) -> &'static str {
    if headerless { r#" data-header="none""# } else { "" }
}

#[cfg(test)]
mod theme_import_tests {
    use super::{css_import_urls, themes_layer_import};

    #[test]
    fn the_import_reads_back_the_url_it_was_given() {
        let href = r#"/a "b"\c</style>.css"#;
        let tag = themes_layer_import(href);
        assert!(!tag.trim_end_matches("</style>").contains("</style"), "{tag}");
        let css = tag.strip_prefix("<style>").and_then(|t| t.strip_suffix("</style>")).unwrap();
        assert!(css.ends_with(" layer(themes);"), "{css}");
        assert_eq!(css_import_urls(css), vec![href.to_string()]);
    }

    #[test]
    fn every_import_form_is_read_and_nothing_else() {
        let css = r#"@charset "utf-8"; @import "/a.css"; @import url(/b.css) layer(x);
            @IMPORT url( "/c.css" ); /* @import "/no.css"; */ p { background: url("/no.png") }"#;
        assert_eq!(css_import_urls(css), vec!["/a.css", "/b.css", "/c.css"]);
    }
}

/// The page asks for `contents: pictures`, which brings the row with it.
pub(crate) fn asks_for_pictures(d: &ParsedDocument) -> bool {
    !d.bare && d.raw_frontmatter.get("contents").and_then(|v| v.as_str()) == Some("pictures")
}
