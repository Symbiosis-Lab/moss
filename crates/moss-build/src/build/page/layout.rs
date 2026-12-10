//! Layout configuration module for moss static site generator
//!
//! Provides site name resolution from homepage title or folder name.

use crate::build::types::SiteAssets;

/// Layout configuration for rendering decisions
#[derive(Debug, Clone)]
pub struct LayoutConfig {
    /// Site name (derived from homepage title or folder name)
    pub site_name: String,
    /// Path to site logo relative to output root (e.g., "/assets/logo.svg")
    pub logo_path: Option<String>,
    /// Typesetting direction from site config: "horizontal" (default) or "vertical"
    pub typesetting: Option<String>,
    /// `[site] date_style`, for the cards a page draws.
    pub date_style: moss_core::i18n::dates::DateStyle,
    /// Content width preset from site config: "wide" or "full"
    pub content_width: Option<String>,
    /// `[site].block_width`, read with `content_width` by `default_width::of_page`
    pub block_width: Option<String>,
    /// `[site].sections`, read with the widths by `default_width::of_page`
    pub sections: Option<bool>,
    /// Site-wide comments preference: true = opt-in, false = opt-out, None = plugin default
    pub comments: Option<bool>,
    /// The site-level facts that gate optional assets — which runtime
    /// scripts get a `<script>` tag, which CSS partials ship. One embedded
    /// [`SiteAssets`] rather than a private copy of five of its bools: the
    /// render paths used to read `LayoutConfig::math` while the emitter read
    /// `SiteAssets::math`, two names for one fact that could disagree.
    /// `with_math`/`with_search`/`with_link_preview`/
    /// `with_heading_anchors` write here; `with_assets` replaces the whole set
    /// once the page fold and the asset registry know the rest.
    ///
    /// Every gate in here is SITE-level, never per page: the preview's
    /// morph-guard forces a full reload when the script set differs across a
    /// navigation, so a tag that came and went per page would turn every such
    /// navigation into a reload.
    pub assets: SiteAssets,
    /// `[site].floating_nav` — the floating nav island (default OFF
    /// since 2026-08-30, explicit opt-in). Site-level for the same reason as
    /// `math`: the island is chrome, present on every breadcrumbed page or none.
    pub floating_nav: bool,
    /// `[site].series_position` — whether series navigation says "2 of 4".
    pub series_position: bool,
    /// What the site asks of search engines and AI; read here for the robots
    /// meta tag every page carries.
    pub ai: crate::build::feeds::robots::AiSettings,
    /// `[site].colophon` — whether moss's credit line is emitted (default ON).
    pub colophon: bool,
    /// `[site].credit` — the site's own line before the colophon's mark.
    pub colophon_credit: Option<crate::build::render::credits::ColophonCredit>,
    /// `[site].header` — resolved. See `crate::build::components::nav::HeaderMode`.
    pub header: crate::build::components::nav::HeaderMode,
    /// `[site].header_scroll` — resolved. See `crate::build::components::nav::HeaderScroll`.
    pub header_scroll: crate::build::components::nav::HeaderScroll,
    /// `[site].share_cover` — whether a cover of any shape is shared as itself.
    pub share_cover: crate::build::page::cover::ShareCover,
    /// `[site].color_scheme` — automatic reader choice or a fixed palette.
    pub color_scheme: crate::build::page::color_scheme::ColorScheme,
    /// The theme's page colour for `<meta name="theme-color">`.
    pub theme_color: crate::build::page::color_scheme::ThemeColor,
    /// The SITE's declared language as a BCP-47 tag — what `<html lang>` says
    /// on a page that declares none of its own.
    ///
    /// A tag, not a [`Language`]: moss draws its interface in a few languages
    /// and `lang` describes the content, so `[site] lang = "fr"`
    /// belongs here in full even though the chrome falls back to English.
    /// Before 2026-09-01 the render path only had the three-variant enum, so
    /// a French site's artifact said `fr` while its pages said `en`.
    pub lang_tag: String,
    pub place_maps: Option<crate::build::place_map::PlaceMapRenderContext>,
    /// Term kinds that asked for a nav-bar entry (`[terms.<key>] nav = true`)
    /// and have a root page, one entry per edition, in config order.
    pub term_nav: Vec<crate::build::terms::TermNavEntry>,
    /// `[site].me` as ready-to-place `<link rel="me">` tags, or `""`.
    pub profile_links: String,
    /// Head elements for one page, from its copy records, keyed by its pretty url path.
    pub page_links: std::collections::HashMap<String, String>,
}

impl LayoutConfig {
    /// Create layout configuration.
    ///
    /// # Site Name Priority
    /// 1. `homepage_title` from index.md frontmatter (if non-empty)
    /// 2. `folder_name` as fallback
    pub fn new(folder_name: &str, homepage_title: Option<&str>) -> Self {
        let site_name = homepage_title
            .filter(|t| !t.is_empty())
            .unwrap_or(folder_name)
            .to_string();
        Self {
            site_name,
            logo_path: None,
            typesetting: None,
            date_style: Default::default(),
            content_width: None,
            block_width: None,
            sections: None,
            comments: None,
            assets: SiteAssets {
                math: true,
                search: false,
                link_preview: true,
                heading_anchors: true,
                ..SiteAssets::default()
            },
            floating_nav: false,
            series_position: true,
            ai: Default::default(),
            colophon: true,
            color_scheme: Default::default(),
            theme_color: Default::default(),
            colophon_credit: None,
            header: crate::build::components::nav::HeaderMode::Brand,
            header_scroll: crate::build::components::nav::HeaderScroll::Static,
            share_cover: Default::default(),
            lang_tag: "en".to_string(),
            place_maps: None,
            term_nav: Vec::new(),
            profile_links: String::new(),
            page_links: Default::default(),
        }
    }

    /// Set the `rel="me"` head links — see [`Self::profile_links`].
    pub fn with_profile_links(mut self, profile_links: String) -> Self {
        self.profile_links = profile_links;
        self
    }

    /// Set the per-page head links — see [`Self::page_links`].
    pub fn with_page_links(mut self, page_links: std::collections::HashMap<String, String>) -> Self {
        self.page_links = page_links;
        self
    }

    /// The head elements the page at `url_path` (a document's) carries beyond the site's.
    pub fn page_link(&self, url_path: &str) -> Option<&str> {
        self.page_links.get(&crate::build::scan::article_map::to_pretty_url(url_path)).map(String::as_str)
    }

    /// Set the term kinds that are nav-bar entries — see [`Self::term_nav`].
    pub fn with_term_nav(mut self, term_nav: Vec<crate::build::terms::TermNavEntry>) -> Self {
        self.term_nav = term_nav;
        self
    }

    /// Set the site's declared language tag (from the resolved site language).
    pub fn with_lang_tag(mut self, lang_tag: String) -> Self {
        self.lang_tag = lang_tag;
        self
    }

    /// Set the logo path (from homepage frontmatter `logo` field)
    pub fn with_logo(mut self, logo_path: String) -> Self {
        self.logo_path = Some(logo_path);
        self
    }

    /// Set the typesetting direction (from site config)
    pub fn with_typesetting(mut self, typesetting: String) -> Self {
        self.typesetting = Some(typesetting);
        self
    }

    /// Set the content width preset (from site config)
    pub fn with_content_width(mut self, content_width: Option<String>) -> Self {
        self.content_width = content_width;
        self
    }

    /// Set the default block width (from site config)
    pub fn with_block_width(mut self, block_width: Option<String>) -> Self {
        self.block_width = block_width;
        self
    }

    /// Set whether pages are split into sections at their `##` headings (from site config)
    pub fn with_sections(mut self, sections: Option<bool>) -> Self {
        self.sections = sections;
        self
    }

    /// Set the site-wide comments preference (from site config)
    pub fn with_comments(mut self, comments: bool) -> Self {
        self.comments = Some(comments);
        self
    }

    /// Set the site-wide math preference (`[site].math`, default true)
    pub fn with_math(mut self, math: bool) -> Self {
        self.assets.math = math;
        self
    }

    /// Set the resolved search gate — `[site].search` as resolved at the
    /// `SiteConfig` construction site. It must be the SAME value the index
    /// emitter is gated on: the nav search button reads it too, so a
    /// divergent value points readers at a bundle that was never written
    /// (a dead button on every page).
    pub fn with_search(mut self, search: bool) -> Self {
        self.assets.search = search;
        self
    }

    /// Set the site-wide wikilink hover-preview preference (`[site].link_preview`, default true)
    pub fn with_link_preview(mut self, link_preview: bool) -> Self {
        self.assets.link_preview = link_preview;
        self
    }

    /// Allow heading permalink marks site-wide (default true: the per-page rule decides); false turns them off
    pub fn with_heading_anchors(mut self, heading_anchors: bool) -> Self {
        self.assets.heading_anchors = heading_anchors;
        self
    }

    /// Whether `doc` is a places-explorer root, which hides its own title, so
    /// its trail names it.
    pub fn is_explorer_root(&self, doc: &crate::build::types::ParsedDocument) -> bool {
        self.place_maps.as_ref().is_some_and(|maps| maps.is_explorer_root_for_doc(doc))
    }

    /// Set the site-wide floating-nav preference (`[site].floating_nav`, default false)
    pub fn with_floating_nav(mut self, floating_nav: bool) -> Self {
        self.floating_nav = floating_nav;
        self
    }

    /// Set whether series navigation shows the page's position (`[site].series_position`, default true)
    pub fn with_series_position(mut self, series_position: bool) -> Self {
        self.series_position = series_position;
        self
    }

    /// Set what the site asks of search engines and AI.
    pub fn with_ai(mut self, ai: crate::build::feeds::robots::AiSettings) -> Self {
        self.ai = ai;
        self
    }

    /// Set the site-wide colophon preference (`[site].colophon`, default true)
    pub fn with_colophon(mut self, colophon: bool) -> Self {
        self.colophon = colophon;
        self
    }

    /// Set the site's own credit line (`[site].credit`).
    pub fn with_colophon_credit(mut self, credit: Option<crate::build::render::credits::ColophonCredit>) -> Self {
        self.colophon_credit = credit;
        self
    }

    pub fn with_color_scheme(mut self, color_scheme: crate::build::page::color_scheme::ColorScheme) -> Self {
        self.color_scheme = color_scheme;
        self
    }

    pub fn with_theme_color(mut self, theme_color: crate::build::page::color_scheme::ThemeColor) -> Self {
        self.theme_color = theme_color;
        self
    }

    /// Set `[site].header` (default `HeaderMode::Brand`)
    pub fn with_header_mode(mut self, header: crate::build::components::nav::HeaderMode) -> Self {
        self.header = header;
        self
    }

    /// Set `[site].share_cover` (default `ShareCover::Auto`)
    pub fn with_share_cover(mut self, share_cover: crate::build::page::cover::ShareCover) -> Self {
        self.share_cover = share_cover;
        self
    }

    /// Set `[site].header_scroll` (default `HeaderScroll::Static`)
    pub fn with_header_scroll(mut self, header_scroll: crate::build::components::nav::HeaderScroll) -> Self {
        self.header_scroll = header_scroll;
        self
    }

    /// Replace the whole gate set with the build's folded [`SiteAssets`].
    /// Called once, after the page fold and the asset registry know the
    /// content-derived facts (`has_footnotes`, `media_pages`, `video_ladder`);
    /// the per-flag builders above are what the config phase — and tests —
    /// use before that point.
    pub fn with_assets(mut self, assets: SiteAssets) -> Self {
        self.assets = assets;
        self
    }

    pub fn with_place_maps(mut self, place_maps: Option<crate::build::place_map::PlaceMapRenderContext>) -> Self {
        self.place_maps = place_maps;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_site_name_uses_homepage_title() {
        let config = LayoutConfig::new("my-blog", Some("山居"));
        assert_eq!(config.site_name, "山居");
    }

    #[test]
    fn test_site_name_fallback_to_folder() {
        let config = LayoutConfig::new("fallback-name", None);
        assert_eq!(config.site_name, "fallback-name");
    }

    #[test]
    fn test_site_name_fallback_when_empty() {
        let config = LayoutConfig::new("fallback-name", Some(""));
        assert_eq!(config.site_name, "fallback-name");
    }

    #[test]
    fn floating_nav_is_opt_in() {
        // As amended 2026-08-30: a second navigation bar is an
        // addition to someone's site, so it is asked for rather than
        // inherited — and `render/html.rs` emits the island only when this is
        // true, which makes this line the whole of "no island by default".
        assert!(!LayoutConfig::new("any-site", None).floating_nav);
        assert!(LayoutConfig::new("any-site", None).with_floating_nav(true).floating_nav);
    }
}
