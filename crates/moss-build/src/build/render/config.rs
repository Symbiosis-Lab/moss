//! Site-level configuration struct and HTML attribute resolvers shared by blocking and html modules.

use crate::build::incremental_gates::IncrementalGates;

/// The address the header asks for a `logo:` at. An external URL stays as
/// written. A local path becomes the URL the build publishes the file at, whose
/// folders are slugs, so not the path as written. A path no file matches is made
/// root-absolute with its `.` and `..` segments resolved.
pub(super) fn logo_src(graph: &moss_core::content_graph::ContentGraph, logo: &str, from_path: &str) -> String {
    if logo.starts_with("http://") || logo.starts_with("https://") {
        return logo.to_string();
    }
    if let Some(source) = graph.resolve_path(logo, from_path) {
        return graph.pinned_url(&source);
    }
    match moss_core::content_graph::join_written("", logo) {
        Some(clean) => format!("/{clean}"), // allow:served-path-url-construct (a logo path no site file matches)
        None if logo.starts_with('/') => logo.to_string(),
        None => format!("/{logo}"), // allow:served-path-url-construct (a logo path no site file matches)
    }
}

/// Bundled into a single struct to keep `generate_blocking_content`'s signature clean.
pub struct SiteConfig {
    /// The site's RESOLVED language code, not the raw `[site] lang` — the
    /// ladder (`[site] lang` → homepage `lang:` → detection → system language)
    /// runs once at the construction site, the same way `implicit_figure` and
    /// `math` resolve their defaults there. Consumers do not re-decide.
    ///
    /// A BCP-47 code, so a site declaring one moss ships no UI for keeps it;
    /// the render path maps it to a `Language` and falls back to English
    /// itself, where the fallback means "no translation table".
    pub lang: String,
    /// Whether the author declared `lang` (`[site] lang` or the home page's
    /// `lang:`). A declared language holds on every page; only a guessed one
    /// lets each folder's prose decide its own.
    pub lang_declared: bool,
    pub typesetting: Option<String>,
    /// `[site] date_style`: how cards write a full date.
    pub date_style: moss_core::i18n::dates::DateStyle,
    pub content_width: Option<String>,
    pub block_width: Option<String>,
    pub sections: Option<bool>,
    /// `[site] children_count` as language pairs.
    pub children_count: Vec<(String, String)>,
    pub comments: Option<bool>,
    /// `[site].implicit_figure` — when true, an image alone in a paragraph
    /// with non-empty alt renders as `<figure>` with the alt as caption
    /// (Pandoc-style implicit figure). Resolved at the construction site:
    /// pre-existing sites get `false` from the v2→v3 config migration; new
    /// sites (no config.toml yet) default to `true`. Stored as a resolved
    /// bool so consumers don't have to re-decide the default.
    pub implicit_figure: bool,
    /// `[site].math` — when true, `$…$` and `$$…$$` are parsed as LaTeX
    /// equations. Default ON: an absent key resolves to `true`
    /// at the construction site, so every site gets math without writing
    /// any config.
    ///
    /// Default-on is safe because enabling it changes what a *character*
    /// means, and the empirical check found zero `$` outside fenced code
    /// (which pulldown never parses as math) in any existing vault. An
    /// author who writes prose where `$` pairs up — unspaced CJK price
    /// lists like `一个$5，两个$10` are the known false positive — turns
    /// it off with `[site].math = false`.
    ///
    /// Stored resolved, like `implicit_figure`, so consumers never
    /// re-decide the default.
    pub math: bool,
    /// `[site].hard_line_breaks` — when true, a single newline inside a
    /// paragraph renders as `<br>`, matching Obsidian's default
    /// (`strictLineBreaks = false`). Default ON: moss's compatibility target
    /// is Obsidian, and this is the one place ordinary two-line paragraphs
    /// diverged. Measured before flipping (mosspub.com, 2,347 pages): 4.8%
    /// of pages gain a break, concentrated in one demo site; poetry sites —
    /// the content most sensitive to breaks — measured zero because their
    /// authors already write explicit breaks. Authors who want CommonMark's
    /// "newline is a space" write `[site].hard_line_breaks = false`.
    ///
    /// Stored resolved, like `math`, so consumers never re-decide the default.
    pub hard_line_breaks: bool,
    /// `[site].link_preview` — when true, hovering a wikilink shows a
    /// preview card (title/excerpt/cover from `_moss/previews.json`).
    /// Default ON: an absent key resolves to `true` at the construction
    /// site. Authors who don't want the popup write
    /// `[site].link_preview = false`.
    ///
    /// Stored resolved, like `math`, so consumers never re-decide the default.
    pub link_preview: bool,
    /// Whether the site allows heading permalink marks. An absent
    /// `[site].heading_anchors` resolves to `true` and leaves the decision to
    /// the per-page rule; `false` turns the marks off everywhere.
    ///
    /// Stored resolved, like `math`, so consumers never re-decide the default.
    pub heading_anchors: bool,
    /// Whether the header returns as a row (`nav::resolve_row`): `[site].floating_nav`,
    /// `header_scroll = "hide"` or `header = "none"`. Default OFF: an absent key
    /// resolves to `false`. Authors who want it write `[site].floating_nav = true`
    /// (or flip the Services-tab toggle, which writes exactly that key).
    ///
    /// Stored resolved, so consumers never re-decide it.
    pub floating_nav: bool,
    /// `[site].series_position` — "2 of 4" under a series page's previous
    /// and next. Default ON.
    pub series_position: bool,
    /// `[site].selection_tools` — Share and Copy on selected text, and the
    /// QR codes the shared picture carries. Default OFF: sharing tools are
    /// asked for, not inherited.
    pub selection_tools: bool,
    /// The comments service is switched on, so some page may offer Comment
    /// on selected text: a page's own `comments: true` beats `[site].comments`.
    pub selection_comments: bool,
    /// `[site].colophon` — moss's one-line "Published with moss" credit.
    /// Default ON: an absent key resolves to `true` at the construction
    /// site. Authors who don't want it write `[site].colophon = false`, and
    /// the build leaves the element out of every page.
    pub colophon: bool,
    /// `[site].credit` — the site's own line before moss's mark. `None` when
    /// unset, unreadable, or `colophon = false` (which leaves the whole line out).
    pub colophon_credit: Option<crate::build::render::credits::ColophonCredit>,
    /// `[site].header` — resolved (`HeaderMode::from_config`, which also
    /// carries the default and the unrecognized-value fallback), so
    /// consumers never re-decide either.
    pub header: crate::build::components::nav::HeaderMode,
    /// `[site].header_scroll` — resolved with the row (`nav::resolve_row`).
    pub header_scroll: crate::build::components::nav::HeaderScroll,
    /// `[site].share_cover` — resolved (`ShareCover::from_config`).
    pub share_cover: crate::build::page::cover::ShareCover,
    /// `[site].color_scheme` — automatic reader choice or a fixed palette.
    pub color_scheme: crate::build::page::color_scheme::ColorScheme,
    /// CLI `--site-url` override. When set, `resolve_site_url` will use this
    /// value instead of deriving the URL from `.moss/state.toml`. `None` means
    /// "derive from deployment state as usual". Consumed by Task 2.5.
    pub site_url_override: Option<String>,
    /// `[redirects]` from the config the build parsed once: old address, new
    /// address, as the author wrote them.
    pub declared_redirects: Vec<(String, String)>,
    /// `[site]` `search_engines` / `ai_answers` / `ai_training` and
    /// `ai_policy`, resolved: robots.txt, the robots meta tag, `llms.txt` and
    /// `tdmrep.json` all read this one value.
    pub ai: crate::build::feeds::robots::AiSettings,
    /// `[site].markdown`: whether each listed page has a markdown copy.
    pub markdown_copies: bool,
    /// `[site].publish_source` (formerly `archival`): set when the source files
    /// are published, to the site's own fields they keep.
    pub publish_source: Option<std::collections::BTreeSet<String>>,
    /// `[site].me` and `[site].atproto_did`.
    pub identity: crate::config::site_identity::SiteIdentity,
    /// `[site].search` — full-text search, resolved at the construction site
    /// in `build/pipeline.rs`: `true` when the author turned the Services-tab
    /// toggle on. By design, the gate is expressed here in the
    /// per-invocation config, not as a side-channel read inside the pipeline.
    ///
    /// Note this is still not the final "is search live" answer — the render
    /// phase ANDs it with `site_url.is_deployed()` (the same condition RSS
    /// uses) so preview/dev builds neither index nor show the nav button.
    pub search: bool,
    /// The kinds table `build::terms::term_kinds` resolves from
    /// `.moss/config.toml`'s `[terms]` section — every name-list field's
    /// namespace, built-in (`authors`, `tags`) and declared alike. The one
    /// thing `build::terms::derive_terms` reads to decide term membership.
    pub term_kinds: Vec<crate::build::terms::TermKind>,
    /// The term kinds that asked for a nav-bar entry (`nav = true`), in config
    /// order — `ConfigFile::terms_nav`.
    pub term_nav: Vec<(String, Option<i32>)>,
    /// The `[fields.<name>]` declarations, read once per build; the markdown
    /// pipeline checks each page's frontmatter against them.
    pub field_decls: Vec<moss_core::fields::FieldDecl>,
    /// Where request forms post, without a trailing slash: `[services.forms]
    /// endpoint`, else seta on the moss host; with neither, forms are pending.
    pub forms: Result<String, crate::config::services::FormsOff>,
    /// The seta this build's subscribe and request forms post to.
    pub seta: crate::build::site_config::SetaSite,
    pub email_installed: bool,
    /// The default signup footer needs the subscribe script on every page.
    pub email_footer: bool,
    /// The blocks the enabled plugins declare, resolved once per build.
    pub blocks: std::sync::Arc<crate::plugins::contributions::blocks::BlockPlan>,
    /// The settings the enabled plugins publish.
    pub public_data: Vec<crate::plugins::contributions::public_data::PublicFile>,
    /// `[services.booking]` as read: the offer, or why it could not be read.
    pub booking: Option<Result<crate::config::services::BookingService, String>>,
    /// `[channels.email] provider` as read: the newsletter service, or why it is refused.
    pub newsletter: Option<Result<String, String>>,
    /// Who may subscribe, which is what opens members pages.
    pub members: crate::config::services::MembersConfig,
    /// The folder's moderation as the build reads it; `None` with comments off.
    pub comment_moderation: Option<crate::build::features::comment::link_block::CommentModeration>,
    /// Decoded geography, gazetteer, place namespace and locator preference.
    pub place_maps: Option<crate::build::place_map::PlaceMapRenderContext>,
    /// What this build may reuse from the last one. Both bits are
    /// resolved at the entry point (by design, the render phase reads neither the
    /// build trigger nor the environment). See [`IncrementalGates`].
    pub incremental: IncrementalGates,
    /// The plugins' derivations (`![[file.ext#fragment]]`), `None` when plugins
    /// are off or none declares one.
    pub derivations: Option<std::sync::Arc<crate::system::derive::site::DerivedSite>>,
    /// `--no-plugins`: `derivations` is `None` because plugins were skipped.
    pub plugins_skipped: bool,
}

impl SiteConfig {
    /// The `[site]` answers `process_markdown_file` reads, as the one value
    /// both it and the parse cache's fingerprint take.
    pub fn markdown(&self) -> crate::build::markdown::SiteMarkdown<'_> {
        crate::build::markdown::SiteMarkdown {
            implicit_figure: self.implicit_figure,
            math: self.math,
            hard_line_breaks: self.hard_line_breaks,
            heading_anchors: self.heading_anchors,
            typesetting: self.typesetting.as_deref(),
            fields: &self.field_decls,
            lang: &self.lang,
            undeclared_lang: &self.lang,
            forms_endpoint: self.forms.as_deref().ok(),
            blocks: Some(&self.blocks),
        }
    }
}

/// Hand-written rather than derived for one field: `#[derive(Default)]` gives
/// `lang: ""`, which is not a language code — it reaches `<html lang="">` and
/// the site-languages artifact as an invalid value that nothing rejects.
/// English is what "no site language resolved" means everywhere else here.
impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            lang: "en".to_string(),
            lang_declared: false,
            // Every other field keeps the derived zero it has always had —
            // written out rather than `..Default::default()` (which cannot
            // recurse) so a new field is a compile error here, not a silent
            // false. The `true` defaults these docs describe are resolved at
            // the construction site, never here.
            typesetting: None,
            date_style: Default::default(),
            content_width: None,
            block_width: None,
            sections: None,
            children_count: Vec::new(),
            comments: None,
            implicit_figure: false,
            math: false,
            hard_line_breaks: false,
            link_preview: false,
            heading_anchors: false,
            floating_nav: false,
            series_position: true,
            selection_tools: false,
            selection_comments: false,
            colophon: true,
            color_scheme: Default::default(),
            colophon_credit: None,
            header: crate::build::components::nav::HeaderMode::Brand,
            header_scroll: crate::build::components::nav::HeaderScroll::Static,
            share_cover: Default::default(),
            site_url_override: None,
            declared_redirects: Vec::new(),
            ai: Default::default(),
            identity: Default::default(),
            search: false,
            term_kinds: Vec::new(),
            term_nav: Vec::new(),
            field_decls: Vec::new(),
            forms: Err(crate::config::services::FormsOff::NoEndpoint),
            seta: Default::default(),
            email_installed: false,
            email_footer: false,
            booking: None,
            newsletter: None,
            members: Default::default(),
            comment_moderation: None,
            place_maps: None,
            incremental: IncrementalGates::default(),
            derivations: None,
            blocks: Default::default(),
            public_data: Vec::new(),
            markdown_copies: false,
            publish_source: None,
            plugins_skipped: false,
        }
    }
}

/// `[site] date_style`, read once for the build; an unknown value warns and
/// builds as the default.
pub(crate) fn date_style(value: Option<&str>) -> moss_core::i18n::dates::DateStyle {
    use moss_core::i18n::dates::DateStyle;
    match value {
        None | Some("") => DateStyle::default(),
        Some(v) => DateStyle::parse(v).unwrap_or_else(|| {
            let values = DateStyle::VALUES.join("', '");
            crate::build::cli_output::log_warn_problem!("[site].date_style must be one of '{values}', not '{v}'; using '{}'", DateStyle::VALUES[0]);
            DateStyle::default()
        }),
    }
}

/// A page's effective typesetting: its own `typesetting:` if it set one, else
/// `[site].typesetting`. The one owner of that precedence — the page shell,
/// the stylesheet's vertical partial and a body image's `sizes=` (through
/// [`crate::build::markdown::SiteMarkdown`]) must agree on which pages are
/// vertical, and three hand-written copies of this line were how they could
/// drift apart.
pub(crate) fn effective_typesetting<'a>(page: Option<&'a str>, site: Option<&'a str>) -> Option<&'a str> {
    page.or(site)
}

/// `suppress` omits the attribute when the resolved value equals the default (e.g. "horizontal").
pub(super) fn resolve_data_attr(
    page_value: Option<&String>,
    site_default: Option<&String>,
    attr_name: &str,
    suppress: Option<&str>,
) -> String {
    page_value
        .or(site_default)
        .filter(|v| suppress.map_or(true, |d| v.as_str() != d))
        // Escaped, because this is the one `data-` attribute whose value is
        // raw author input. `content_width`/`typesetting` are filtered to a
        // known set on the CASCADE path (scan/cascade.rs) but not on the
        // page-frontmatter path (markdown/pipeline.rs) nor the `[site]` path
        // (build/pipeline.rs's `site_str`), so `full" onload="…` reached
        // `<body>` verbatim. One boundary, enforced once, at the emission site
        // every path funnels through.
        .map(|v| {
            format!(r#" data-{}="{}""#, attr_name, crate::build::page::meta::escape_html_attr(v))
        })
        .unwrap_or_default()
}


/// The one ladder for "does this page prefer comments on or off": an explicit
/// page-level value always wins; absent that, the site-wide default decides.
/// `None` means neither layer expressed a preference — callers supply their
/// own fallback (`generate_native_slots` uses a per-page-kind default;
/// `resolve_comments_attr` below leaves the attribute off).
///
/// `pub(crate)` because both the `[site] comments` HTML attribute (this
/// module) and the native comments-section injector
/// (`build::features::generate_native_slots`) must agree on the same
/// resolution — the two used to diverge, which is how `[site] comments =
/// false` left the section rendered while only the JS attribute went false.
pub(crate) fn resolve_comments_pref(page_value: Option<bool>, site_default: Option<bool>) -> Option<bool> {
    page_value.or(site_default)
}

/// Whether a page shows its comment section once the site's comments service
/// is on: an article unless it or `[site] comments` opts out, a folder page
/// (the homepage among them) only when it opts in itself, so turning comments
/// on site-wide never grows a section under every listing page. The render
/// and a publish's uid stamp both ask this, so a page that shows comments is
/// a page whose uid the publish writes down.
pub(crate) fn shows_comments(page_value: Option<bool>, is_folder: bool, site_default: Option<bool>) -> bool {
    if is_folder {
        page_value.unwrap_or(false)
    } else {
        resolve_comments_pref(page_value, site_default).unwrap_or(true)
    }
}

/// None = no preference (follow plugin default), Some(true) = opt-in, Some(false) = opt-out.
pub(super) fn resolve_comments_attr(page_value: Option<bool>, site_default: Option<bool>) -> String {
    match resolve_comments_pref(page_value, site_default) {
        Some(false) => r#" data-comments="false""#.to_string(),
        Some(true) => r#" data-comments="true""#.to_string(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_data_attr;

    /// `content_width` is filtered to a known set on the cascade path but not
    /// on the page-frontmatter or `[site]` paths, so the value arriving here
    /// can be anything the author typed.
    #[test]
    fn an_author_value_cannot_open_a_second_attribute() {
        let hostile = r#"full" onload="alert(1)"#.to_string();
        let out = resolve_data_attr(Some(&hostile), None, "content-width", None);
        assert!(!out.contains(r#"onload="alert(1)"#), "{out}");
        assert_eq!(out, r#" data-content-width="full&quot; onload=&quot;alert(1)""#);
    }

    #[test]
    fn an_ordinary_value_is_unchanged() {
        let wide = "wide".to_string();
        assert_eq!(
            resolve_data_attr(Some(&wide), None, "content-width", None),
            r#" data-content-width="wide""#
        );
    }
}
