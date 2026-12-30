//! Build-local types: parsed document model, series metadata, and source file metadata.
//!
//! These types are consumed exclusively within the build pipeline and are co-located
//! here. Consumers import these directly from `crate::build::types`.

use serde::{Deserialize, Serialize};
use moss_core::page::site_page::SitePage;
use specta::Type;

// SeriesField moved to moss-core. Re-exported for backward compat.
pub use moss_core::frontmatter_typed::SeriesField;
pub use crate::build::scan::sort_inference::UnlinkedFolder;
pub use crate::build::render::{DraftLinkOccurrence, ReferenceOccurrence, PublishPreflightProjection, SourceRevision, SourceSpan};

/// Validated event facts shared by page metadata, listings and calendar files.
/// Present when `start` parses; `end` must also parse and not precede it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EventFields {
    pub start: moss_core::event::EventTime,
    pub end: Option<moss_core::event::EventTime>,
    /// `start` normalized so that string order is chronological: the page's
    /// "when", which listings sort by in place of `date`.
    pub when: String,
    /// The trimmed `timezone:` text, if set and non-empty.
    pub timezone: Option<String>,
    pub status: Option<String>,
    pub tickets: Option<String>,
    pub online: Option<String>,
}

impl EventFields {
    pub fn from_frontmatter(fm: &moss_core::frontmatter_typed::FrontMatter) -> Option<Self> {
        let moss_core::event::EventSpan { start, end } = moss_core::event::EventSpan::from_fields(fm.start.as_deref(), fm.end.as_deref())?;
        Some(Self {
            when: start.sort_key(),
            start,
            end,
            timezone: fm.timezone.as_deref().map(str::trim).filter(|z| !z.is_empty()).map(str::to_string),
            status: fm.status.clone(),
            tickets: fm.tickets.clone(),
            online: fm.online.clone(),
        })
    }

    pub fn span(&self) -> moss_core::event::EventSpan {
        moss_core::event::EventSpan { start: self.start, end: self.end }
    }

    /// The UTC offset of the event's zone at the wall-clock minute `at`, when
    /// `timezone:` names a known zone.
    pub fn offset_at(&self, at: &str) -> Option<String> {
        crate::build::feeds::calendar::zone::utc_offset(self.timezone.as_deref()?, &moss_core::event::EventTime::parse(at).ok()?)
    }

    /// Where the event stands at `now`, its end carrying the zone's offset.
    pub fn when(&self, now: &str) -> moss_core::event::when::EventWhen {
        moss_core::event::when::EventWhen::of(self.span(), now).zoned(|at| self.offset_at(at))
    }
}

pub use moss_core::page::card::SectionAccent;

pub use moss_core::page::card::TermCardFacts;

/// What a parsed page's markup places in frames: paths as written, resolved
/// from the site root. The frames the cover chain picks come later, from the
/// whole build.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PicturePlaces {
    /// The opening hero's pictures, one per slide.
    pub hero: Vec<String>,
    /// The width over height of the hero's desktop frame: its box, or the cap an author set.
    pub hero_ratio: f64,
    /// Every picture in a grid's cells.
    pub cells: Vec<String>,
}

/// Parsed markdown document with frontmatter and content.
///
/// Represents a processed markdown file ready for HTML generation.
/// Enhanced data model following Jekyll/Hugo patterns for consistent site generation.
/// References:
/// - https://jekyllrb.com/docs/variables/
/// - https://gohugo.io/variables/page/
/// Most fields are `Option<T>`, `String`, or `Vec<T>` whose `Default` is
/// well-defined. Use `..Default::default()` in tests and synthesizers that
/// only care about a subset of fields, instead of spelling every field
/// every time. The single canonical full-literal constructor lives in
/// `pipeline::process_markdown_file` — that's where missing fields should
/// fail compilation when a new field is added (forcing a real decision).
#[derive(Debug, Clone, Default, Serialize, Deserialize, Type)]
pub struct ParsedDocument {
    /// Document title.
    ///
    /// For ARTICLE pages: always equals `label` (frontmatter `title:` if non-
    /// empty, else filename).
    ///
    /// For INDEX/folder pages: frontmatter `title:` if non-empty, else the
    /// filename/folder name (`filename_text`). NEVER sourced from body content
    /// (as Obsidian does). A no-`title:` index.md therefore feeds
    /// `homepage_title` with the folder name (or, for the root home where the
    /// stem is an index-stem, `homepage_title` is filtered to None and
    /// `LayoutConfig::site_name` falls back to the folder name).
    pub title: String,
    /// Raw markdown content without frontmatter
    pub content: String,
    /// HTML content generated from markdown
    pub html_content: String,
    /// What a page that also fills a slot draws there: its body as a fill, as
    /// a slot-only file is drawn, without the page's title. `None` for every
    /// other file, whose fill (if any) is `html_content`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(skip)]
    pub fill_html: Option<String>,
    /// Relative URL path for the generated page
    pub url_path: String,
    /// Publication date if specified in frontmatter
    pub date: Option<String>,
    /// Body text length: one per CJK character or space-separated word.
    pub article_text_count: u32,
    /// URL-safe slug identifier (auto-generated from title/filename)
    /// Following Hugo slug conventions
    pub slug: String,
    /// Complete URL with depth-aware path generation
    /// Following Jekyll permalink patterns
    pub permalink: String,
    /// Plain-text label used in site chrome (nav, breadcrumb, cards, tabs, RSS).
    /// Never rendered as a heading — that's body H1's job.
    /// Source priority: frontmatter `title` → title-cased filename
    /// (folder name for index/self-named notes). Never sourced from body content.
    pub label: String,
    /// Frontmatter `nav_label`, trimmed; `None` when absent or blank. Read only
    /// by the site's own navigation (nav bar, footer links, trail) through
    /// [`ParsedDocument::nav_text`]; everything that names the page as content
    /// keeps `label`/`title`.
    pub nav_label: Option<String>,
    /// Frontmatter `nav_cta: true`: the nav bar draws the link as a button.
    pub nav_cta: bool,
    /// Navigation order for ordering (lower numbers = higher priority)
    pub order: Option<i32>,
    /// Analytics configuration for privacy-focused analytics
    pub analytics: Option<crate::build::markdown::AnalyticsConfig>,
    /// The `logo:` as the URL the header asks for (`render::config::logo_src`)
    #[serde(skip)]
    #[specta(skip)]
    pub logo: Option<String>,
    /// Cover image URL for collections
    pub cover: Option<String>,
    /// The page's own first picture as a source path, kept for listing cards
    /// when the page names no `cover:` and has not opted out with `cover: false`.
    /// Read through [`Self::listing_cover`]; never drawn on the page itself.
    #[serde(skip)]
    #[specta(skip)]
    pub card_cover: Option<String>,
    /// The body's opening, the card text of a page with no `description:` or
    /// `byline:`; `None` when either is written, so it is read only through
    /// [`crate::build::components::child_list::card_text`].
    #[serde(skip)]
    #[specta(skip)]
    pub opening: Option<moss_core::page::excerpt::Opening>,
    /// The page wrote `cover: false`: no picture on the page or its card, not
    /// even one a claimed term's card would borrow from a member.
    #[serde(skip)]
    #[specta(skip)]
    pub cover_opted_out: bool,
    /// A term pseudo-folder's card: its member count and the listing picture of
    /// the first member in the term page's order. Set by `terms::set_term_cards`.
    #[serde(skip)]
    #[specta(skip)]
    pub term_card: Option<TermCardFacts>,
    /// Explicit cover type override ("video", "iframe", or "image")
    pub cover_type: Option<String>,
    /// Media items marked for collection pages (photography, video, interactive)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[specta(skip)]
    pub media_items: Vec<crate::build::media_collection::MediaItem>,
    /// Whether to show in navigation
    pub nav: Option<bool>,
    /// Whether the source file is at the top of its edition: the site root, or
    /// directly inside a language tree. Used for auto-navigation: top-level
    /// non-index files default to nav, in their own edition's bar.
    pub is_root_level: bool,
    /// The language edition this page is in (`de`), `""` for the default
    /// edition: [`moss_core::home::Editions::of`] over the final `url_path`,
    /// set once the build has every page.
    pub edition: String,
    /// True iff this document is its folder's home via the `home: true`
    /// frontmatter marker rather than its filename — i.e. it won the home
    /// slot in [`crate::build::scan::page_map::compute_home_overrides`].
    /// This is the ONE centralized home-override signal: the
    /// markdown pipeline derives it once (from the page_map URL shape) and
    /// every consumer reads it from here instead of re-deriving from
    /// `translation_key == "home"`. Render code uses it to suppress the
    /// folder-title `<h1>` on a language home (e.g. `en/Mountain Home.md` →
    /// `en/index.html`), which is the language-specific site root, not a
    /// generic folder listing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[specta(skip)]
    pub is_home_override: bool,
    /// Draft: built for the preview, never published; hidden from every
    /// listing, feed, sitemap and nav, and marked `noindex`.
    pub draft: Option<bool>,
    /// The source has no text and no fields. Written only by
    /// [`mark_empty_source`](Self::mark_empty_source).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[specta(skip)]
    pub empty_source: bool,
    /// Listed: when `Some(false)`, hidden from moss's auto-generated index
    /// surfaces (feeds/lists/sitemap) via `is_listable()`, but still a public
    /// page — indexable, share-cardable, reachable (see `is_public_page`).
    /// `None` ⇒ listed. Orthogonal to `draft` (which adds `noindex` + drops
    /// the share card).
    pub listed: Option<bool>,
    /// The page's own `search_engines:`. Read through [`Self::is_indexable`]
    /// and [`Self::is_listable_in`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(skip)]
    pub search_engines: Option<bool>,
    /// The folder (`a/b/`, URL space) of the nearest home above this page that
    /// says `search_engines: false`: the page is then shown only by listings
    /// inside that folder. Set by [`mark_hidden_folders`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(skip)]
    pub hidden_home: Option<String>,
    /// When set, this page's rendered HTML is emitted into the named slot
    /// instead of (or in addition to) being a page.
    ///
    /// Recognized values: see `crate::build::slots::Slot`. Author-targetable:
    /// `"footer-left"`. Other values produce a build warning and are no-op.
    ///
    /// Authors who use the reserved filename `footer.md` at site root do
    /// NOT need this field — the slot is inferred from the filename
    /// (auto-targets `footer-left`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// True if this document is parsed but never emitted as a page: it fills
    /// a layout slot (e.g., `footer.md`) or is a `partial: true` transclusion
    /// source. Mirrors
    /// [`moss_core::ast::Document::slot_only`] on the production type so
    /// page-emission, native-slot collection, and auto-H1 injection can
    /// branch on a single structural flag.
    ///
    /// Set at parse time by `process_markdown_file` from the reserved-name
    /// convention (`crate::build::footer::is_excluded_from_pages`) or from
    /// `partial: true`. Authors may target additional slots via the `slot:` frontmatter field above,
    /// but reserved-name detection is the canonical signal.
    ///
    /// Lands as part of the typed-AST migration; replaces the
    /// filesystem-scan + on-demand re-render at `build/footer.rs::render_footer_pages_from_disk`
    /// (deleted in the same change) by letting `footer.md` flow through the
    /// normal parse pipeline with this flag set, and the page-emission
    /// loop in `build/render/blocking.rs` skip it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[specta(skip)]
    pub slot_only: bool,
    /// Page description for SEO and list previews
    pub description: Option<String>,
    /// Byline rows from frontmatter `byline:` — the credit lines a reader
    /// sees under the page title (article or folder index alike), already
    /// normalized to one row per line
    /// by `moss_core::frontmatter_union::normalize_byline`. Empty when the
    /// field is absent. Rendered by `build::render::byline`; nothing else
    /// reads it, and it is deliberately absent from JSON-LD and RSS (a
    /// display string carries no reliable role information — see the field's
    /// doc comment in `frontmatter_typed.rs`).
    #[serde(skip)]
    #[specta(skip)]
    pub byline: Vec<String>,
    /// Colophon rows from frontmatter `colophon:` — the same credit rows as
    /// `byline`, rendered at the foot of the page instead of the head.
    /// Same normalization, same "display only, never structured data" rule.
    #[serde(skip)]
    #[specta(skip)]
    pub colophon: Vec<String>,
    /// Content tags for organization
    pub tags: Option<Vec<String>>,
    /// The `tags:` frontmatter list BEFORE inline `#hashtags` merged in.
    /// Only this list derives tag term pages (`build::terms`): a frontmatter
    /// tag is deliberate cataloguing; an inline hashtag is prose, and
    /// deriving pages from prose shipped junk pages on the first real vault.
    /// `tags` (the merged set) stays the source for article:tag metadata.
    #[serde(skip)]
    #[specta(skip)]
    pub fm_tags: Option<Vec<String>>,
    /// Author names from frontmatter `author:`, already normalized to one
    /// name per entry (a single string stays one verbatim entry) by
    /// `moss_core::frontmatter_union::normalize_name_list`. Empty when the
    /// field is absent. Feeds the term derivation (`build::terms`) and the
    /// byline author-link pass; unlike `byline` this IS a machine claim.
    #[serde(skip)]
    #[specta(skip)]
    pub author: Vec<String>,
    /// The channels this page's copies go to: its own `syndicate:`, else the
    /// nearest folder cascade's. `Some(empty)` is `syndicate: false`.
    #[serde(skip)]
    #[specta(skip)]
    pub syndicate: Option<Vec<String>>,
    /// A post with no title of its own: its `title` and `label` are its
    /// opening words. See `moss_core::heading::is_untitled_stamp`.
    #[serde(skip)]
    #[specta(skip)]
    pub untitled: bool,
    /// Editor names from frontmatter `editor:` — field-agnostic sibling of
    /// `author`, feeding whichever term kind's `fields` names "editor".
    /// Unread until `build::terms::derive_terms` is rewritten over kinds.
    #[serde(skip)]
    #[specta(skip)]
    pub editor: Vec<String>,
    /// Jury member names from frontmatter `jury:` — same story as `editor`.
    #[serde(skip)]
    #[specta(skip)]
    pub jury: Vec<String>,
    /// Place names from frontmatter `location:` — same story as `editor`/
    /// `jury`, feeding whichever term kind's `fields` names "location".
    #[serde(skip)]
    #[specta(skip)]
    pub location: Vec<String>,
    /// The event fields (`start`, `end`, `status`, `tickets`, `online`), present
    /// exactly when the page has a valid `start`. Read by the article meta line.
    #[serde(skip)]
    #[specta(skip)]
    pub event: Option<EventFields>,
    /// Term-page claim from `author_page:` — this page is the author page
    /// for the claimed name (see `moss_core::terms::TermClaim`). Resolved by
    /// `build::terms::derive_terms` into [`Self::term_listing`] on the
    /// winning claimer; the render layer reads that, never this.
    #[serde(skip)]
    #[specta(skip)]
    pub author_page: Option<moss_core::terms::TermClaim>,
    /// Term-page claim from `tag_page:` — same as `author_page`, `tags/` namespace.
    #[serde(skip)]
    #[specta(skip)]
    pub tag_page: Option<moss_core::terms::TermClaim>,
    /// Term-page claim from `editor_page:` — same as `author_page`, for
    /// whichever kind carries the `editor` field.
    #[serde(skip)]
    #[specta(skip)]
    pub editor_page: Option<moss_core::terms::TermClaim>,
    /// Term-page claim from `jury_page:` — same as `author_page`, for
    /// whichever kind carries the `jury` field.
    #[serde(skip)]
    #[specta(skip)]
    pub jury_page: Option<moss_core::terms::TermClaim>,
    /// Term-page claim from `place_page:` — same as `author_page`, for
    /// whichever kind carries the `location` field.
    #[serde(skip)]
    #[specta(skip)]
    pub place_page: Option<moss_core::terms::TermClaim>,
    /// The term pseudo-folder key (`authors/<slug>`, `tags/<slug>`) whose
    /// member listing this page hosts. Set by `build::terms::derive_terms`
    /// on the page that WINS a term claim — and only when the author didn't
    /// route `children` explicitly (their routing wins) — so `render/html.rs`
    /// and the listing-group digest read one resolved field instead of
    /// re-running claim resolution.
    #[serde(skip)]
    #[specta(skip)]
    pub term_listing: Option<String>,
    /// The claiming page's listing, split by field: for each of the term
    /// kind's `fields` (in kind order), the member `url_path`s that field
    /// claims; plus a trailing `(None, urls)` group for members reachable
    /// only through a hand-authored `also_in:` cross-list. Set on a claimed
    /// page by `build::terms::derive_terms` alongside `term_listing`, and on
    /// a generated term page by `render::blocking::synthetic_folder_doc`.
    /// The renderer reads this resolved field instead of re-deriving the
    /// split, and the facade includes it so generated pages track membership.
    #[serde(skip)]
    #[specta(skip)]
    pub term_sections: Option<Vec<moss_core::terms::lines::TermSection>>,
    /// This place term's direct children, `(display, url, count)`, set
    /// alongside `term_sections` for claiming and generated term pages.
    /// `None` for a non-place page and for a leaf place with no children.
    #[serde(skip)]
    #[specta(skip)]
    pub place_children: Option<Vec<(String, String, usize)>>,
    /// The lines this page's terms are drawn as, each name a link to its
    /// term page, set by `build::terms::set_term_lines`.
    #[serde(skip)]
    #[specta(skip)]
    pub term_lines: Vec<crate::build::terms::TermLine>,
    /// Author term URLs, resolved in the page's edition before rendering.
    #[serde(skip)]
    #[specta(skip)]
    pub author_urls: std::collections::BTreeMap<String, String>,
    /// The page's resolved place names, plain and unlinked, joined with ", "
    /// and with no role label: for a card's compact meta line to show next to
    /// its date. Set by `build::terms::set_term_lines`, whether or not the
    /// place line is drawn. `None` when no place resolves.
    #[serde(skip)]
    #[specta(skip)]
    pub place_names: Option<String>,
    /// What this page adds to a listing card's meta line, pre-rendered: a
    /// `moss-card-credits` span for the term kinds with `cards = true` that
    /// name it (`terms::roles::set_card_credits`), then one `moss-card-field`
    /// span per declared `card = true` field it has a value for
    /// (`field_places::set_card_fields`). `None` when there is nothing.
    #[serde(skip)]
    #[specta(skip)]
    pub card_extras: Option<String>,
    /// The declared url fields a card draws as its own action links
    /// (`field_places::set_card_fields`), each with the last day it shows on.
    #[serde(skip)]
    #[specta(skip)]
    pub card_actions: Vec<(moss_core::page::card::CardAction, Option<String>)>,
    /// The `moss-card-field` span of the declared `card = "kicker"` field the page
    /// has a value for (`field_places::set_card_fields`).
    #[serde(skip)]
    #[specta(skip)]
    pub card_kicker: Option<String>,
    /// True for a folder-index page sitting exactly at a place-typed term
    /// namespace root — an authored `places/index.md` with no `place_page:`
    /// claim, or a synthetic one when no such file exists. An authored page
    /// is flagged once in `build::terms::derive_terms` from
    /// `TermIndex::place_namespace_roots` (the same "render layer cannot see
    /// `TermIndex`" reasoning as `term_sections` above); a synthetic page is
    /// flagged inline by `render::blocking::synthetic_folder_doc`, from the
    /// same `TermIndex`, because it is constructed after that pass already
    /// ran. Gates the term-map splice AND the explorer root's hidden-heading
    /// treatment in `render/html.rs`: such a page's own intro no longer wins
    /// outright over the map the unclaimed synthetic root would have shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[specta(skip)]
    pub is_place_namespace_root: bool,
    /// Hash of the shared places-data asset referenced by this explorer root's
    /// map markup. Set before incremental verdicts so a changed member title
    /// invalidates this root's own HTML without becoming a site-wide surface.
    #[serde(skip)]
    #[specta(skip)]
    pub explorer_places_hash: Option<String>,
    /// The `[build].passthrough` folder this page sits inside, as a folder key.
    /// A folder at or under it that has no page of its own gets no listing, so
    /// the trail does not link it.
    #[serde(skip)]
    #[specta(skip)]
    pub passthrough_root: Option<String>,
    /// The one per-page switch for this page's own map. On a claimed term
    /// page or a place-namespace-root page it gates the term map spliced
    /// below the content (see `is_place_namespace_root`): `Some(false)`
    /// suppresses it, unset or `Some(true)` renders it when one would
    /// otherwise show. On a located page it gates the article locator:
    /// `Some(false)` hides it, `Some(true)` shows it even when `[site]
    /// locator` is `none`, unset follows the site.
    pub map: Option<bool>,
    /// An authored reference to this page's own map replaces its automatic locator.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[specta(skip)]
    pub has_own_map_embed: bool,
    /// Country maps whose list this page places itself with `style:levels`, and how.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[specta(skip)]
    pub country_lists: std::collections::BTreeMap<String, crate::build::folder_embed::ListPlacement>,
    /// URL paths of the pages this page's body embeds list.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    #[specta(skip)]
    pub embedded_listing_urls: std::collections::BTreeSet<String>,
    /// The page's `country_map:` block read with its table; `None` for every other page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(skip)]
    pub country_map: Option<crate::build::place_map::country_map::resolve::Model>,
    /// Opt-in from frontmatter `route:` to draw this page's `location:` list,
    /// in its existing declared order, as a route: a dashed line through the
    /// stops with numbered badges, on this page's own map and the locator
    /// beside it (`build::place_map::svg::route`). Mapped from
    /// `frontmatter.route` by the canonical constructor
    /// (`markdown::pipeline::process_markdown_file`). No effect without a
    /// `location:` list, and no effect on a listing map (the places root, a
    /// folder's `style: map` card), which never draws a route.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[specta(skip)]
    pub route: bool,
    /// Whether to render child pages below content.
    /// Accepts bool or wikilink in frontmatter (e.g. `children: "[[News]]"`).
    /// true = render children, false = hide, None = default to true.
    pub children: Option<bool>,
    /// Wikilink reference for targeted children (e.g. "[[News]]").
    /// When set, renders the target folder's articles inline instead of
    /// the page's own direct children.
    pub children_source: Option<String>,
    /// Wikilink to folder whose children appear in sidebar (e.g. "[[News]]")
    pub sidebar: Option<String>,
    /// How child pages are rendered: "list" (default), "card".
    ///
    /// Wrapped in [`moss_core::Resolved`] so the renderer can tell
    /// author intent (frontmatter / cascade) apart from auto-detected
    /// defaults. Author intent survives axis-driven overrides.
    pub children_style: Option<moss_core::Resolved<String>>,
    /// How children are grouped: "year" (default for list), "none" (default for card).
    ///
    /// Wrapped in [`moss_core::Resolved`] so the renderer can tell
    /// author intent apart from auto-detected defaults — explicit
    /// `children_group: year` survives a non-Date sort axis. Only auto-detected values are overridden.
    pub children_group: Option<moss_core::Resolved<String>>,
    /// What children to include: "direct" (default), "all" descendants
    pub children_depth: Option<String>,
    /// "here" on a folder's home keeps every page under the folder out of the
    /// ancestors' `depth: all` listings.
    pub children_listed: Option<String>,
    /// Where to render the children feed: "body" (default) or "sidebar".
    pub children_in: Option<String>,
    /// Cap the children feed at N items. Truncation appends "More →".
    pub children_limit: Option<u32>,
    /// Wikilink to a page the truncated "More →" link should point at,
    /// instead of the listing's own folder — the folder_embed self-listing
    /// suppression (a "More →" back to the page you're already on) is
    /// pointless otherwise.
    pub children_more: Option<String>,
    /// Listing filter: "only" keeps pages that have a cover. Applied after
    /// flattening and before `children_limit`. A folder entry is covered
    /// when ITS OWN index page (the same `ParsedDocument`) has a cover —
    /// no special-casing needed, `cover` is already that page's field.
    pub children_covers: Option<String>,
    /// Listing filter: "past" or "upcoming" keeps only the pages whose event
    /// has ended, or has not. Applied before `children_limit`.
    pub children_when: Option<String>,
    /// Pictures a `summary` row draws as a strip in place of its one cover
    /// (`children_pictures:`); see `FolderEmbedParams::pictures`.
    pub children_pictures: Option<u32>,
    /// `children_motion:` — `Some("marquee")` slides that strip sideways.
    pub children_motion: Option<String>,
    /// What this listing's folder cards say they count; absent = the built-in
    /// "N articles" text. Left out of the exported bindings: the listing
    /// reads it, no UI does.
    #[specta(skip)]
    pub children_count: Option<moss_core::frontmatter_union::ChildrenCount>,
    /// Internal: marks documents whose `children_*` fields came from the deprecated
    /// `sidebar:` alias. Sidebar callsite uses this to apply the legacy default-3
    /// limit on cross-ref. Skip-serialize so it never round-trips into stored frontmatter.
    #[serde(skip_serializing, default)]
    pub from_sidebar_alias: Option<bool>,
    /// Series declaration: bool turns the folder's series on or off, Vec<String> declares the order
    pub series: Option<SeriesField>,
    /// Override site-wide breadcrumb setting
    pub breadcrumb: Option<moss_core::frontmatter_typed::BreadcrumbSetting>,
    /// Override site-wide footer setting
    pub footer: Option<bool>,
    /// Frontmatter values to cascade to all descendants
    ///
    /// `BTreeMap`, not `HashMap`: this field is part of the `Debug` string
    /// `PageFacade` hashes for the incremental-build facade
    /// diff. `HashMap`'s per-process-random hasher makes its `Debug`
    /// iteration order — and thus the facade hash — differ between build
    /// invocations for byte-identical content; `BTreeMap` iterates in
    /// sorted-key order regardless of process.
    #[serde(skip)]
    #[specta(skip)]
    pub cascade: Option<std::collections::BTreeMap<String, serde_yaml::Value>>,
    /// What cascade filled in on this page, for the inventory.
    #[serde(skip)]
    #[specta(skip)]
    pub inherited: Vec<crate::build::emit::inventory::Inherited>,
    /// Folder paths where this article also appears in lists
    pub also_in: Option<Vec<String>>,
    /// Whether to show comments on this page (default: true)
    pub comments: Option<bool>,
    /// Document language (resolved from frontmatter > filename suffix > auto-detect > site default)
    #[serde(skip)]
    #[specta(skip)]
    pub lang: crate::i18n::Language,
    /// The document's own BCP-47 tag when it declares a language moss
    /// recognizes but has no interface for (`ja`, `fr`, `de`, …).
    ///
    /// `None` — the common case — means the document's language is one of the
    /// three [`crate::i18n::Language`] variants, whose canonical tag comes from
    /// `Language::as_bcp47_attr()`. This field exists because `lang` above
    /// answers "which interface strings" and `<html lang>` asks "what language
    /// is this text", and those diverge for a `ja/` tree: the chrome is
    /// honestly the site default's, but the content is Japanese and used to say
    /// otherwise. Set by `i18n::declared_lang_tag`.
    #[serde(skip)]
    #[specta(skip)]
    pub lang_tag: Option<String>,
    /// Clean filename stem without language suffix (for translation linking)
    #[serde(skip)]
    #[specta(skip)]
    pub clean_stem: String,
    /// Translation key for linking arbitrary files as translations
    #[serde(skip)]
    #[specta(skip)]
    pub translation_key: Option<String>,
    /// Links to translated versions of this document
    #[serde(skip)]
    #[specta(skip)]
    pub translations: Vec<crate::i18n::link::TranslationLink>,
    /// Hero section HTML (extracted from :::hero block)
    /// Placed outside <main> at template level for full-width display
    #[serde(skip)]
    #[specta(skip)]
    pub hero_html: Option<String>,
    /// The site header lies over the block that opens the page (`header=over`
    /// on its hero or `screen` band), with the ink read from its pictures.
    #[serde(skip)]
    #[specta(skip)]
    pub header_over: Option<crate::build::markdown::hero_ink::HeaderOver>,
    /// A `from=` hero, drawn once every page is known; `hero_html`,
    /// `hero_image_url` and `hero_overlay_text` start as its fallback.
    #[serde(skip)]
    #[specta(skip)]
    pub hero_from: Option<crate::build::folder_embed::hero_from::HeroFrom>,
    /// The page's one eager image is its hero or its opening body content, so
    /// its own children listing loads lazily. Set by the body planner.
    #[serde(skip)]
    #[specta(skip)]
    pub body_claims_eager: bool,
    /// The page's body or hero asks for a folder listing (`![[folder/]]`, or a
    /// `from=` hero), known when the page is parsed. A listing that draws pages
    /// whole shows such a page as a row: its body is a marker, or already
    /// another listing, depending on which pages were expanded first.
    #[serde(skip)]
    #[specta(skip)]
    pub lists_folders: bool,
    /// Hero image URL — populated at hoisting time from `HeroShortcode.image`
    /// (post-resolution). `None` when the hero had no `image=` attribute
    /// (text-only overlay) or the page has no hero. Feeds the homepage-hero
    /// cover-cascade rung in `cover.rs`. Invariant: never re-derive from
    /// `hero_html`; `None` means "the hero genuinely had no image."
    #[serde(skip)]
    #[specta(skip)]
    pub hero_image_url: Option<String>,
    /// First markdown-origin `![]()` image in the document body
    /// (post-resolution, ready to use as `<img src>`). Captured at
    /// parse time by `transform_events`. Feeds the body-image rung of
    /// `cover.rs::resolve_cover_chain` so the cover fallback no longer
    /// requires a regex post-pass over rendered HTML.
    ///
    /// Intentionally excludes raw HTML `<img>` tags embedded in markdown
    /// source (pulldown-cmark passes them as `Event::Html`, not
    /// `Tag::Image` — they're a documented carve-out) and shortcode-
    /// emitted images (`:::hero` etc., which have their own cascade
    /// rungs). Authors who want a raw `<img>` or a hero image as cover
    /// should use frontmatter `cover:` or the hero cascade.
    #[serde(skip)]
    #[specta(skip)]
    pub body_cover_path: Option<String>,
    /// Every markdown-origin body image that is a raster, in document order
    /// (same source and filters as `body_cover_path`). The share image takes
    /// the first of these a platform can use as-is.
    #[serde(skip)]
    #[specta(skip)]
    pub body_cover_candidates: Vec<crate::build::page::cover::BodyPicture>,
    /// The `# Heading` the body opens with when its text is not the title: a
    /// case study's question over its name. A card for the page headlines it.
    #[serde(skip)]
    #[specta(skip)]
    pub opening_heading: Option<String>,
    /// Hero overlay text — the opening prose of `HeroShortcode.overlay_markdown`
    /// after running through `meta::extract_description`: its first paragraph,
    /// or that paragraph plus the next where the first is only a fragment (an
    /// unpunctuated headline over a subhead reads as one line here). `None`
    /// when the overlay was empty or contained only headings/shortcodes/code-blocks.
    /// Feeds the description fallback chain in `meta.rs`. Invariant: same
    /// extractor as the body-paragraph rung; never re-extract from `hero_html`.
    #[serde(skip)]
    #[specta(skip)]
    pub hero_overlay_text: Option<String>,
    /// The pictures the page's own markup places in frames the cover chain does
    /// not name: its opening hero and its grid cells.
    #[serde(skip)]
    #[specta(skip)]
    pub picture_places: PicturePlaces,
    /// The sources of the page's cited quotations, one per distinct address,
    /// in page order. Feeds the JSON-LD `citation` list.
    #[serde(skip)]
    #[specta(skip)]
    pub citations: Vec<moss_core::ast::quote_source::QuoteSource>,
    /// Per-page feature-presence flags. See `PageFeatures`.
    #[serde(skip)]
    #[specta(skip)]
    pub features: PageFeatures,
    /// Kind of page this document represents.
    ///
    /// Set once at ingestion (for markdown files, in `markdown::process_markdown_file`)
    /// or at synthesis time (for per-asset pages, in `render.rs`). All downstream
    /// code classifies pages by reading this field — do not infer kind from filename,
    /// extension, or other fields.
    #[serde(skip)]
    #[specta(skip)]
    pub kind: moss_core::PageKind,
    /// The note identity this build uses: the page's own `uid:`, else the uid
    /// a publish recorded for its path, else one derived from its composed
    /// path and bytes (`uid_dedup::assign_note_ids`). A build never writes it
    /// into the page; the publish that first puts it online does, since a
    /// published uid is the join key for the page's comment thread, its signed
    /// moderation events and its copies.
    pub uid: Option<String>,
    /// The build derived `uid` from the page's path and bytes, so it changes
    /// with each edit until a publish records it.
    #[serde(skip)]
    #[specta(skip)]
    pub uid_derived: bool,
    /// Typesetting direction: "horizontal" or "vertical" (from frontmatter)
    #[serde(skip)]
    #[specta(skip)]
    pub typesetting: Option<String>,
    /// Content width preset: "wide" or "full" (from frontmatter)
    #[serde(skip)]
    #[specta(skip)]
    pub content_width: Option<String>,
    /// `block_width:` from frontmatter, else a folder's `cascade:`
    #[serde(skip)]
    #[specta(skip)]
    pub block_width: Option<String>,
    /// `sections:` from frontmatter, else a folder's `cascade:`
    #[serde(skip)]
    #[specta(skip)]
    pub sections: Option<bool>,
    /// Template layout override: "page" or "article" (from frontmatter)
    #[serde(skip)]
    #[specta(skip)]
    pub layout: Option<String>,
    /// `color:` as written in frontmatter. Only a folder's home page's is read;
    /// the resolved colour a page inherits from it is [`Self::section`].
    #[serde(skip)]
    #[specta(skip)]
    pub color: Option<String>,
    /// The section this page sits in, when its folder (or an ancestor folder)
    /// declares a valid `color:`. Set by `build::scan::section_color`.
    #[serde(skip)]
    #[specta(skip)]
    pub section: Option<SectionAccent>,
    /// Original relative file path (e.g. "友链.md") for filesystem fallbacks like creation date
    #[serde(skip)]
    #[specta(skip)]
    pub source_path: Option<String>,
    /// Custom URL override from frontmatter (preserved for cascade resolution)
    #[serde(skip)]
    #[specta(skip)]
    pub url_override: Option<String>,
    /// Raw frontmatter as generic key-value pairs (preserves all fields including plugin-specific ones like `syndicated`)
    ///
    /// `BTreeMap`, not `HashMap` — see the doc comment on `cascade` above
    /// for why (`PageFacade` determinism).
    #[serde(skip)]
    #[specta(skip)]
    pub raw_frontmatter: std::collections::BTreeMap<String, serde_json::Value>,
    /// The feed entry id the page had on the site it was imported from, so a
    /// feed reader does not show it again as new. Set from the import ledger.
    #[serde(skip)]
    #[specta(skip)]
    pub import_feed_id: Option<String>,
    /// The site's declared fields this page's own frontmatter carries, parsed
    /// at the markdown stage. Folder `cascade:` values are not included.
    #[serde(skip)]
    #[specta(skip)]
    pub declared: std::collections::BTreeMap<String, moss_core::fields::TypedValue>,
    /// The declared fields this page's frontmatter names, blank or not. A folder's
    /// cascade leaves these alone, so a page's blank value stays empty.
    #[serde(skip)]
    #[specta(skip)]
    pub declared_written: std::collections::BTreeSet<String>,
    /// For each declared field whose value does not fit, the reason, as the
    /// build warning states it. Filled in the same pass as `declared`.
    #[serde(skip)]
    #[specta(skip)]
    pub field_errors: std::collections::BTreeMap<String, String>,
    /// The pages joined to this one by `in_reply_to`, this page among them,
    /// root first; empty when none. Set once per build by `replies::mark_threads`.
    #[serde(skip)]
    #[specta(skip)]
    pub thread: Vec<crate::build::scan::replies::ThreadMember>,
    /// The declared fields this page draws: each declaration with a `place`
    /// and the page's valid value for it, in declaration order. Empty on a
    /// folder index. Drawn at render by `components::field_places`.
    #[serde(skip)]
    #[specta(skip)]
    pub placed_fields: Vec<moss_core::fields::Placed>,
    /// `title_block:` — `after-picture` draws the title block after the body's
    /// leading picture, `beside-picture` next to it. Set on the page or cascaded from a folder.
    #[serde(skip)]
    #[specta(skip)]
    pub title_block: Option<String>,
    /// The text of the page's markdown copy. After `markdown::copy::settle` it
    /// is set on exactly the pages that have one.
    #[serde(skip)]
    #[specta(skip)]
    pub markdown_copy: Option<crate::build::markdown::copy::PageMarkdown>,
    /// A members page parsed from its whole source. Every other field holds
    /// the public part only; this is read by the members-only render alone
    /// and is never serialized.
    #[serde(skip)]
    #[specta(skip)]
    pub members_full: Option<Box<ParsedDocument>>,
    /// Who the members-only version is served to; set with `members_full`.
    #[serde(skip)]
    #[specta(skip)]
    pub members_gate: Option<moss_core::frontmatter::members::Gate>,
    /// What the whole version names, `paid` included, when it holds more than
    /// the public part.
    #[serde(skip)]
    #[specta(skip)]
    pub members_uses: Option<crate::build::scan::members::MembersUses>,
    /// The data files this version draws as tables; their HTML does not name them.
    #[serde(skip)]
    #[specta(skip)]
    pub drawn_files: Vec<String>,
    /// `chrome: none` — the page is drawn without the site's header, nav
    /// island, footer and skip link. The page's own, never cascaded.
    #[serde(skip)]
    #[specta(skip)]
    pub bare: bool,
    /// The body's sections are worth the floating contents bar
    /// (`moss_core::ast::wants_contents_list`). False on a page without a parsed
    /// body (a generated listing), whose bar then has no sections button.
    #[serde(skip)]
    #[specta(skip)]
    pub contents_list: bool,
    /// `reader_controls: false` removes the text-size control from a dated
    /// page. Set on the page or cascaded from a folder.
    #[serde(skip)]
    #[specta(skip)]
    pub reader_controls: Option<bool>,
    /// Declared listing sort from frontmatter (folder index pages only;
    /// `None` on article pages).
    pub sort: Option<moss_core::sort::SortField>,
    /// Scan-time axis inference over the folder's DIRECT children only
    /// (not flattened descendants). Renderers must NOT read this field
    /// directly — use [`ParsedDocument::resolve_for_direct_children`]
    /// (cache hit) or `moss_core::sort::resolve_folder_sort` (re-computes on
    /// the flattened scope) to get the right value for what's about to be
    /// iterated.
    ///
    /// Populated by `build::scan::sort_inference::populate_direct_children_sorts`.
    pub(crate) direct_children_sort: Option<moss_core::sort::ResolvedSort>,
    /// `html_content` in the pieces the serializer emitted it in, plus the
    /// typed grid cells behind them.
    ///
    /// Rendering happens per page, before any page knows about the others, so
    /// two structural decisions have to wait for whole-build state: which grid
    /// cells link to a collection, and where a cover-bearing folder home
    /// releases its narrow column. The render phase makes them on the typed
    /// `Block`s recorded here instead of re-parsing `html_content` — the
    /// scanning that produced an earlier char-boundary abort.
    ///
    /// `None` for documents synthesized outside `process_markdown_file`
    /// (tests, generated index pages); those fall back to `html_content`
    /// treated as one opaque segment, which is exactly the behavior before
    /// typed grid cells, minus the grid/cover enhancements they never needed.
    ///
    /// Not serialized: it is derived build state, and the frontend has no use
    /// for a second copy of the body.
    #[serde(skip)]
    #[specta(skip)]
    pub body_plan: Option<super::markdown::body_plan::BodyPlan>,
    /// Every wikilink/embed/markdown-link target this document resolved
    /// during parsing (`markdown/pipeline.rs`'s `outgoing_links`, both the
    /// wikilink-dispatch pass and the content-graph URL-resolve pass).
    /// `OutgoingLink.link_type` already discriminates plain links from
    /// `![[embed]]` transclusions (`LinkType::Embed`) — there is no separate
    /// "embed_deps" field to duplicate that split.
    ///
    /// Not read by anything yet (the future `DepGraph` is the first
    /// consumer). Not serialized: it's derived build
    /// state the frontend has no use for, same rationale as `body_plan`.
    #[serde(skip)]
    #[specta(skip)]
    pub outgoing_links: Vec<moss_core::resolve::OutgoingLink>,
    /// `(target, immediate_embedder)` pairs for every `![[transclusion]]` the
    /// resolve phase spliced into this document's markdown, transitively.
    ///
    /// Verbatim `ResolveResult::embed_deps` (`moss_core::resolve`). NOT the
    /// same relation as `outgoing_links`' `LinkType::Embed` entries: a
    /// transclusion is lowered to an HTML comment and replaced with the
    /// target's raw bytes *before* the AST dispatcher that populates
    /// `outgoing_links` runs, so the only page→page embed edges in the build
    /// are these.
    ///
    /// The second element is the file the marker was found IN, which for a
    /// nested chain is an intermediate file, not this document — see
    /// [`moss_core::dep_graph::DepGraph::with_embed_pairs`]. Consumers must go
    /// through `DepGraph::embed_closure`, never filter these pairs on this
    /// document's own path.
    ///
    /// Not serialized: derived build state, same rationale as `outgoing_links`.
    #[serde(skip)]
    #[specta(skip)]
    pub embed_deps: Vec<(String, String)>,
    /// Missing references with physical source evidence; not serialized.
    #[serde(skip)]
    #[specta(skip)]
    pub missing_reference_occurrences: Vec<ReferenceOccurrence>,
    /// Pictures from other sites, with the same evidence; not serialized.
    #[serde(skip)]
    #[specta(skip)]
    pub remote_picture_occurrences: Vec<ReferenceOccurrence>,
    /// The page lies in a plain folder (`[build] plain` or `guest`).
    #[serde(skip)]
    #[specta(skip)]
    pub plain: bool,
    /// The page, or the folder a generated one lists, lies in a guest folder.
    /// Set for every page by `FolderIndexPlan::resolve`.
    #[serde(skip)]
    #[specta(skip)]
    pub guest: bool,
}

pub use moss_core::resolve::folder_within;

/// Addresses of a page's copies on other sites, from its frontmatter
/// `syndicated:` value (a list, or one string).
pub(crate) fn syndicated_urls(value: Option<&serde_json::Value>) -> Vec<String> {
    match value {
        Some(serde_json::Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        Some(serde_json::Value::String(one)) => vec![one.clone()],
        _ => Vec::new(),
    }
}

impl ParsedDocument {
    /// The text the site's own navigation shows for this page: `nav_label`
    /// when set, else the chrome `label`.
    pub fn nav_text(&self) -> &str {
        self.nav_label.as_deref().unwrap_or(&self.label)
    }

    /// Whether this page shows its own map: `map:` when the page sets it,
    /// else `site_default`. The one definition of the `map` key's meaning,
    /// read for a place page's term map (default on) and for a located
    /// article's locator (default `[site] locator`).
    pub fn shows_own_map(&self, site_default: bool) -> bool {
        self.map.unwrap_or(site_default)
    }

    /// This page with the body of `full`, its parse from the whole source:
    /// what the members-only version of the page renders. Everything that
    /// names the page (its address, title, date, place in the site) stays this
    /// page's own, so both versions are one page.
    pub(crate) fn with_body_of(&self, full: &ParsedDocument) -> ParsedDocument {
        ParsedDocument {
            members_full: None,
            members_gate: None,
            members_uses: None,
            drawn_files: Vec::new(),
            markdown_copy: None,
            content: full.content.clone(),
            html_content: full.html_content.clone(),
            body_plan: full.body_plan.clone(),
            article_text_count: full.article_text_count,
            media_items: full.media_items.clone(),
            features: full.features.clone(),
            citations: full.citations.clone(),
            opening_heading: full.opening_heading.clone(),
            body_cover_path: full.body_cover_path.clone(),
            body_cover_candidates: full.body_cover_candidates.clone(),
            picture_places: full.picture_places.clone(),
            body_claims_eager: full.body_claims_eager,
            lists_folders: full.lists_folders,
            has_own_map_embed: full.has_own_map_embed,
            contents_list: full.contents_list,
            country_lists: full.country_lists.clone(),
            embedded_listing_urls: full.embedded_listing_urls.clone(),
            ..self.clone()
        }
    }

    /// Rewrite the page body, keeping the typed plan and the flattened
    /// `html_content` in sync.
    ///
    /// `html_content` IS [`Self::body_plan`] flattened, and the render
    /// phase renders from the plan. So a pass that edited only the string would
    /// be silently discarded at render time, and a pass that edited only the
    /// plan would be invisible to the ~38 places that read the bytes (RSS,
    /// excerpts, search, syndication). Every body rewrite between parse and
    /// render goes through here so the two shapes cannot drift.
    ///
    /// `f` must rewrite within single elements (attribute values, a self-closing
    /// marker comment): it is applied per segment, so it cannot see across a
    /// top-level block boundary. Nothing that needs the whole body belongs in a
    /// string pass at all — it belongs in the render phase, on typed blocks.
    pub(crate) fn rewrite_body(&mut self, f: &dyn Fn(&str) -> String) {
        match &mut self.body_plan {
            Some(plan) => {
                plan.map_html(f);
                self.html_content = plan.to_html();
            }
            None => self.html_content = f(&self.html_content),
        }
    }

    /// The picture listings show for this page: its `cover:`, or else its own
    /// first picture. The page body and the folder cover row read `cover`
    /// itself, so an inferred picture is never drawn twice on its own page.
    pub fn listing_cover(&self) -> Option<&str> {
        self.cover.as_deref().or(self.card_cover.as_deref())
    }

    pub fn is_draft(&self) -> bool { self.draft == Some(true) }

    /// Withheld from the publish by the author's own `draft: true`.
    pub fn withheld_by_author(&self) -> bool { self.is_draft() && !self.empty_source }

    /// A page with nothing in it yet is built for the preview and withheld
    /// from the publish as a draft is, without being the author's `draft: true`.
    pub fn mark_empty_source(&mut self) {
        self.draft = Some(true);
        self.empty_source = true;
    }

    /// Whether this document appears on the listing surfaces that serve the
    /// whole site — the home's listings, RSS, llms.txt, the sitemap, tag
    /// pages, recent lists, auto-index pages: [`Self::is_listable_in`] the
    /// root. A page in a hidden folder is listed only inside that folder.
    ///
    /// **NOT** to be used for: nav/footer placement (explicit `nav:`/`footer:`,
    /// independent of this flag); page-emission gating (drafts and off-feed
    /// pages both render — emission only branches on `slot_only`); or
    /// `noindex`/share-card gating (use `is_indexable` / `is_public_page`).
    pub fn is_listable(&self) -> bool {
        self.is_listable_in("")
    }

    /// Named outside the site ([`Self::is_named_outside`]), and not a link out
    /// to another site (`external_url`): its home is here.
    pub fn is_home_here(&self) -> bool {
        self.is_named_outside() && crate::build::scan::page_map::external_url(&self.raw_frontmatter).is_none()
    }

    /// Whether moss draws this page itself, at its own address: home here,
    /// and not shadowed by a file of the folder that owns that address
    /// (`owned_by_files`).
    pub fn is_drawn_by_moss(&self, owned_by_files: &std::collections::HashSet<String>) -> bool {
        self.is_home_here() && !owned_by_files.contains(&self.url_path)
    }

    /// The source path with `/` separators, which every comparison and split
    /// of it expects. `None` for a generated page.
    pub fn source_path_slashed(&self) -> Option<String> {
        self.source_path.as_deref().map(moss_core::slug::normalize_separators)
    }

    /// The HTML this file draws into the slot it fills.
    pub fn slot_fill(&self) -> &str {
        self.fill_html.as_deref().unwrap_or(&self.html_content)
    }

    /// An authored `partial: true` file that is not a draft. Read from the
    /// frontmatter, not `slot_only`: `footer.md` is slot-only too and is
    /// neither a header link nor a listing row.
    pub fn is_partial(&self) -> bool {
        self.slot_only
            && self.draft != Some(true)
            && self.raw_frontmatter.get("partial").and_then(|v| v.as_bool()) == Some(true)
    }

    /// Whether this is a real reader-facing page, eligible for an og/twitter
    /// share card + JSON-LD + QR. Independent of *listing* membership — a
    /// `listed: false` page is still a public page. Only `draft`
    /// (work-in-progress), `slot_only` (layout chrome) and the not-found page
    /// are excluded. Whether search engines and the site's own site-wide files
    /// may name it is [`Self::is_indexable`].
    pub fn is_public_page(&self) -> bool {
        self.draft != Some(true) && !self.slot_only && !self.is_not_found_page()
    }

    /// A public page that does not ask to be left out of search
    /// (`search_engines: false`, its own or its folder home's). It alone
    /// decides the page's place in the site's search, the hover-preview file,
    /// the places map and the photography and video pages.
    pub fn is_indexable(&self) -> bool {
        self.is_public_page() && !self.hidden_from_search_engines()
    }

    /// Whether the files that name pages outside the site (`sitemap.xml`,
    /// `llms.txt` and the feeds) hold the page: one the lists hold and no guest
    /// wrote. A feed reader keeps an entry after the page is deleted.
    pub fn is_named_outside(&self) -> bool {
        self.is_listable() && !self.guest
    }

    /// Whether the page is `noindex`. A guest's page always is, though the site's
    /// own lists and search show it: it goes live before its owner has read it,
    /// and a search result outlives the file.
    pub fn is_noindex(&self) -> bool {
        self.guest || !self.is_indexable()
    }

    /// A copy posted elsewhere names the page to everyone and speaks for the
    /// site, so one reached only by its link posts none, and neither does one
    /// that strangers write, whatever a folder cascades.
    pub fn kept_from_channels(&self) -> bool {
        self.plain || self.hidden_from_search_engines()
    }

    /// `search_engines: false`, the page's own or its folder home's.
    pub fn hidden_from_search_engines(&self) -> bool {
        self.search_engines == Some(false) || self.hidden_home.is_some()
    }

    /// Where this page's copies go.
    pub fn channels(&self) -> Option<Vec<String>> {
        if self.kept_from_channels() { Some(Vec::new()) } else { self.syndicate.clone() }
    }
}

/// Sets every page's [`ParsedDocument::hidden_home`]: the folder of the
/// nearest home above it whose own frontmatter says `search_engines: false`.
/// Runs once every authored page has its final address, and again for the
/// folder pages generated after. The site root is not such a home: the whole
/// site's switch is `[site] search_engines`.
pub(crate) fn mark_hidden_folders(docs: &mut [ParsedDocument]) {
    let homes = moss_core::page::inherit::hidden_homes(
        docs.iter().map(|d| (d.url_path.as_str(), d.kind == moss_core::PageKind::Folder && d.search_engines == Some(false))),
    );
    for (doc, home) in docs.iter_mut().zip(homes) {
        doc.hidden_home = home;
    }
}

/// Per-page feature-presence flags.
///
/// Set during markdown processing as shortcodes/blocks fire. Aggregated by
/// the build feature pass to decide which feature-CSS modules and JS
/// bundles to embed. This is a precursor of a `SiteFeatures`
/// registry, where `PageFeatures` would be a typed enum-set or
/// bitset; today it's a struct of `bool`s for legibility.
///
/// **Adding a new feature flag:** add a field here, set it where the feature
/// fires (typically a shortcode arm or markdown processor), and read it in
/// `build/features.rs` to gate CSS/JS injection. Do not add ad-hoc bools
/// elsewhere on `ParsedDocument` for this purpose.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PageFeatures {
    /// True if the page contains a `:::form`, nested ones included. Gates the forms
    /// stylesheet and script, and tells `commerce.json` which pages to read.
    pub forms: bool,
    /// The scripts and stylesheets of the plugin blocks this page
    /// places, nested ones included. Sorted, so each loads once.
    pub block_assets: std::collections::BTreeSet<crate::plugins::contributions::blocks::BlockAsset>,
    /// True if the page contains a `:::subscribe` inline shortcode block.
    /// When any page in a build has this set, the subscribe form's CSS and reader
    /// check ship even without `[channels.email]` (the email feature pass), and so
    /// does `forms.js` (`SiteAssets::subscribe`).
    pub inline_subscribe: bool,
    /// True if the page contains an Obsidian-style callout (`> [!note]`),
    /// nested ones included. Gates the `callouts` stylesheet partial via
    /// [`SiteAssets`]. Read from the typed AST
    /// (`moss_core::ast::has_callout_recursive`), never from emitted HTML.
    pub callouts: bool,
    /// True if the page defines at least one footnote (`[^label]` plus its
    /// `[^label]: ...` definition). Gates the sidenote runtime script via
    /// [`SiteAssets`]. Read from the typed AST
    /// (`moss_core::ast::footnotes::FootnoteIndex::build`), never from
    /// emitted HTML.
    pub footnotes: bool,
    /// True if the page has a `:::grid N {scroll}` row. Gates the scroll-row
    /// runtime script via [`SiteAssets`]. Read from the typed AST
    /// (`moss_core::ast::has_scroll_row_recursive`).
    pub scroll_rows: bool,
    /// True if the page has a `:::gallery marquee`, or a folder embed with
    /// `motion:marquee` (set when the embed is expanded). A page's own
    /// `children_motion` is read from the document itself. Gates `marquee.js`
    /// via [`SiteAssets`].
    pub marquee: bool,
    /// True if the page may have a picture the full-screen viewer opens: a
    /// figure, an image or a `:::gallery`. A coarse superset; `fullscreen.js`
    /// decides which pictures actually open. Gates the viewer via
    /// [`SiteAssets`] and puts the viewer's markup on this page. Read from the typed AST
    /// (`moss_core::ast::has_viewable_picture_recursive`).
    pub viewer: bool,
    /// True if a declared field was drawn on the page. Gates the
    /// `field-places` stylesheet partial via [`SiteAssets`].
    pub field_places: bool,
    /// True if the page has a fenced `mermaid` block
    /// (`moss_core::ast::has_diagram_recursive`). Gates the `diagrams`
    /// stylesheet partial via [`SiteAssets`].
    pub diagrams: bool,
    /// True if the page has a code block or a line of code on its own
    /// (`moss_core::ast::has_code_recursive`). Gates the copy button's script and
    /// stylesheet via [`SiteAssets`].
    pub code: bool,
    /// True if the page draws a `style:stream` listing, which gates the
    /// `stream` stylesheet partial.
    pub stream: bool,
}

impl PageFeatures {
    /// Take on what a page drawn whole inside this one needs.
    ///
    /// Every field is named, so a new feature has to be decided here.
    pub fn absorb(&mut self, inlined: &PageFeatures) {
        let PageFeatures {
            forms,
            block_assets,
            inline_subscribe,
            callouts,
            footnotes,
            scroll_rows,
            marquee,
            viewer,
            field_places,
            diagrams,
            code,
            // A page drawn whole lists no folder, so it draws no stream itself.
            stream: _,
        } = inlined;
        self.forms |= *forms;
        self.block_assets.extend(block_assets.iter().cloned());
        self.inline_subscribe |= *inline_subscribe;
        self.callouts |= *callouts;
        self.footnotes |= *footnotes;
        self.scroll_rows |= *scroll_rows;
        self.marquee |= *marquee;
        self.viewer |= *viewer;
        self.field_places |= *field_places;
        self.diagrams |= *diagrams;
        self.code |= *code;
    }
}

/// Which optional asset partials this build ships — the site-level union of
/// every page's [`PageFeatures`] with the resolved site config.
///
/// **One asset set per build.** Every page links the same scripts, except
/// those `emit::scripts::ON_ITS_PAGE` links only where their markup is (a
/// script set that varies per page costs a preview reload); for CSS,
/// content-hashed caching means one
/// `_moss/style.<hash>.css` shared by every page. A per-page stylesheet
/// would multiply the cache-key space by page count to save bytes it then
/// spends on cache misses.
///
/// Consumed by `build/emit/stylesheet.rs`, which decides from it which
/// partials to concatenate, and by `build/emit/scripts.rs`, which decides
/// from it which runtime `<script>` tags the shell carries. It reaches the
/// render paths as `LayoutConfig::assets`.
///
/// **Not** the key of the global invalidator. Changing the partial
/// set changes the stylesheet's content-hashed filename, which every already-
/// rendered page references — but so does editing `site.css` or `tokens.json`
/// or upgrading moss. That whole class is keyed on the emitted
/// `css_version`/`js_version` instead; see `FacadeCache::asset_versions`.
///
/// **Adding a partial:** add a field here, compute it in [`SiteAssets::of`],
/// add the `CssPartial` row in `build/emit/stylesheet.rs`, and drop the
/// stylesheet in `assets/css/site/`. The totality test there fails if the
/// row and the file disagree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SiteAssets {
    /// Any page has a `:::form`. Gates the `forms` stylesheet partial and `forms.js`.
    pub forms: bool,
    /// A subscribe form can be on a page: the email channel is installed or a
    /// page has `:::subscribe`. Gates `forms.js`, which binds it.
    pub subscribe: bool,
    /// Any page has a callout block.
    pub callouts: bool,
    /// Any page defines a footnote. Gates the sidenote runtime script — the
    /// one entry here that gates JS rather than a stylesheet partial, which
    /// is why it is named `has_footnotes` rather than `footnotes`: it reads
    /// at the `SITE_SCRIPTS` gate as a question, not as a partial name.
    pub has_footnotes: bool,
    /// Any page has a `:::grid N {scroll}` row. Gates `scroll-row.js`.
    pub scroll_rows: bool,
    /// Any page has a picture strip that slides sideways. Gates `marquee.js`.
    pub marquee: bool,
    /// Some event has not ended at the build, so a hero, meta line, card or
    /// row may turn past in the browser. Gates `event-ends.js`.
    pub event_ends: bool,
    /// `[site].link_preview` — hover link previews. Defaults ON.
    pub link_preview: bool,
    /// Click-to-copy section permalinks. Absent `[site].heading_anchors` means
    /// ON; `false` turns them off.
    pub heading_anchors: bool,
    /// The header can return as a row: the site's resolved row, or a page
    /// with `contents: pictures`. Gates the `header-morph` chunk.
    pub header_row: bool,
    /// `[site].selection_tools` — Share and Copy on selected text, the
    /// share-card chunk and every page's QR code. Defaults OFF.
    pub selection_tools: bool,
    /// Comments may be on somewhere, so selected text offers Comment and the
    /// selection script ships even with `selection_tools` off.
    pub selection_comments: bool,
    /// `[site].math` — click-to-copy LaTeX on math nodes. Defaults ON.
    pub math: bool,
    /// This build generated at least one media collection page
    /// (`/photography`, `/videos`, `/experiments`), which is what
    /// `fullscreen.js` attaches to.
    pub media_pages: bool,
    /// Some page has a picture that opens in the same full-screen viewer
    /// (`fullscreen.js`) as the media collection pages.
    pub viewer: bool,
    /// Some page draws declared fields (`place`). Gates the `field-places` stylesheet partial.
    pub field_places: bool,
    /// Some page has a mermaid diagram. Gates the `diagrams` stylesheet partial.
    pub diagrams: bool,
    /// Some page has a code block or a line of code on its own. Gates `code-copy.js` and the `code` stylesheet partial.
    pub code: bool,
    /// The moss decorations the theme stylesheet takes over (the divider's
    /// dots, the card's band), whose partials then do not ship.
    pub theme_takes: moss_core::css::ThemeTakes,
    /// Some page draws a `style:stream` listing, a thread or a reply line. Gates the `stream` stylesheet partial.
    pub stream: bool,
    /// The site ships the search overlay: `[site].search`, resolved once by the config phase
    /// (`LayoutConfig::with_search`) and read from `LayoutConfig::assets` by
    /// the nav button, the search-index emitter and `search.js`'s tag alike.
    /// All three must read this one value: a rawer one gives a reader a button
    /// — or a runtime — pointing at an index that was never written. Not a
    /// page fact:
    /// the overlay is site chrome, present on every page or none. Off by
    /// default, so most sites drop the whole 237-rule partial.
    pub search: bool,
    /// Any page renders in vertical typesetting — either the site default is
    /// `vertical` or some page's frontmatter sets it. Deliberately an
    /// over-approximation: a site defaulting to vertical whose every page
    /// overrides to horizontal still ships the partial, which costs bytes,
    /// where the reverse would cost a broken layout.
    pub vertical: bool,
    /// Some video on this site was encoded into an HLS ladder. Read from the
    /// asset registry rather than folded from `documents`: the registry is
    /// where the ladder's `<source>` also comes from, so the gate and the tag
    /// that needs it cannot disagree.
    pub video_ladder: bool,
    /// The theme has a `script.js` or a `script.mjs`. Gates the scripts its
    /// `mossTheme` object loads.
    pub theme_script: bool,
    /// `features::should_inject_places_explorer` — a place-typed namespace
    /// root (real or synthetic) is in use in this build AND its kind
    /// resolves `explorer` true. Not a page fact folded here the way
    /// `callouts`/`has_footnotes` are: it needs the term index alongside the
    /// kinds table, so the caller (`render/blocking.rs`, right where
    /// `media_pages`/`video_ladder` are also set) computes it and this field
    /// just carries the answer through to the `places-explorer` script/CSS
    /// gates.
    pub places_explorer: bool,
    /// Some page is a country map, so the panel script and the map's stylesheet ship.
    pub country_map: bool,
    /// Some page draws `style:bars`. Read from the expanded body, since bars
    /// come from an embed.
    pub bars: bool,
    /// The site declares `[map.layers]`, so its map figures carry a credit line.
    pub map_layers: bool,
    /// The site shows its own credit before moss's mark in the colophon
    /// (`[site].credit`). Gates the `colophon-credit` stylesheet partial.
    pub colophon_credit: bool,
}

impl SiteAssets {
    /// Compute the set from this build's parsed pages plus the site-level
    /// facts that are not page facts: the typesetting default
    /// (`LayoutConfig::typesetting`) and whether search is on.
    /// `from_config` carries the site-level flags — `link_preview`,
    /// `heading_anchors`, `math`, `media_pages`, `search` — which the caller
    /// sets **by name**. It is a `Self` rather than five `bool` parameters on
    /// purpose: five adjacent bools transpose silently at the call site and
    /// compile, and the failure mode is shipping `math-copy.js` on the flag
    /// that was meant to gate the search overlay. `callouts` and `vertical`
    /// are ignored — this function derives them from `pages` — so
    /// `..SiteAssets::default()` is the idiomatic tail. `subscribe` goes in as
    /// "the email channel is installed" and comes out as "a subscribe form can
    /// be on a page", through `features::should_inject_subscribe_assets`.
    pub fn of(
        pages: &[ParsedDocument],
        site_typesetting: Option<&str>,
        now: chrono::NaiveDateTime,
        from_config: Self,
    ) -> Self {
        // One pass, no per-page clone: `PageFeatures` is a handful of bools,
        // and this runs once per build over every page in the site.
        let mut out = Self {
            forms: false,
            subscribe: crate::build::features::should_inject_subscribe_assets(pages, from_config.subscribe),
            callouts: false,
            has_footnotes: false,
            scroll_rows: false,
            marquee: false,
            event_ends: false,
            viewer: false,
            field_places: false,
            diagrams: false,
            code: false,
            stream: false,
            vertical: site_typesetting == Some("vertical"),
            ..from_config
        };
        for page in pages {
            out.forms |= page.features.forms;
            out.callouts |= page.features.callouts;
            out.vertical |= crate::build::render::config::effective_typesetting(
                page.typesetting.as_deref(),
                site_typesetting,
            ) == Some("vertical");
            out.has_footnotes |= page.features.footnotes;
            out.scroll_rows |= page.features.scroll_rows;
            out.marquee |= page.features.marquee || page.children_motion.is_some();
            out.event_ends |= crate::build::folder_embed::upcoming::is_upcoming(page, now);
            out.viewer |= page.features.viewer;
            out.diagrams |= page.features.diagrams;
            out.code |= page.features.code;
            out.stream |= page.features.stream || page.declared.contains_key(moss_core::fields::IN_REPLY_TO);
            out.country_map |= page.country_map.is_some();
            out.header_row |= crate::build::render::asks_for_pictures(page);
            out.bars |= page.html_content.contains("<ul class=\"moss-bars\">");
            out.field_places |= page.features.field_places || crate::build::components::field_places::title_block_beside_picture(page);
        }
        out
    }
}

/// Metadata for a source file, used for fast-path cache validation.
///
/// By storing file size and modification time alongside the hash,
/// we can skip expensive SHA-256 computation when the file metadata
/// hasn't changed.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct SourceMetadata {
    /// SHA-256 hash of the file content
    pub hash: String,
    #[serde(flatten)]
    pub stat: crate::build::stat::FileStat,
}

impl SourceMetadata {
    pub fn from_stat(hash: String, stat: crate::build::stat::FileStat) -> Self {
        Self { hash, stat }
    }

    /// Whether `current`, the file stat'd now, proves it still holds the bytes
    /// this record hashed, without reading them: the shared rule plus the
    /// racy-write window around `captured_at`, the manifest's clock.
    pub(crate) fn vouches_for(&self, current: &crate::build::stat::FileStat, captured_at: Option<u64>) -> bool {
        !crate::build::stat::mtime_is_racy(self.stat.mtime, captured_at) && self.stat.vouches_for(current, captured_at)
    }
}

impl moss_core::page::site_page::SitePage for ParsedDocument {
    fn title(&self) -> &str { &self.title }
    fn layout(&self) -> Option<&str> { self.layout.as_deref() }
    fn series(&self) -> Option<&SeriesField> { self.series.as_ref() }
    fn draft(&self) -> Option<bool> { self.draft }
    fn listed(&self) -> Option<bool> { self.listed }
    fn search_engines(&self) -> Option<bool> { self.search_engines }
    fn slot_only(&self) -> bool { self.slot_only }
    fn hidden_home(&self) -> Option<&str> { self.hidden_home.as_deref() }
    fn direct_children_sort(&self) -> Option<&moss_core::sort::ResolvedSort> { self.direct_children_sort.as_ref() }
    fn source_path(&self) -> Option<&str> { self.source_path.as_deref() }
    fn lang(&self) -> crate::i18n::Language { self.lang }
    fn edition(&self) -> &str { &self.edition }
    // Reached only before `render::lang_roots::fill_missing_lang_tags` gives every page the site's tag.
    fn content_lang(&self) -> &str { self.lang_tag.as_deref().unwrap_or_else(|| self.lang.as_bcp47_attr()) }
    fn is_root_level(&self) -> bool { self.is_root_level }
    fn partial(&self) -> bool { self.is_partial() }
    fn nav(&self) -> Option<bool> { self.nav }
    fn footer(&self) -> Option<bool> { self.footer }
    fn slot(&self) -> Option<&str> { self.slot.as_deref() }
    fn nav_label(&self) -> Option<&str> { self.nav_label.as_deref() }
    fn nav_cta(&self) -> bool { self.nav_cta }
    fn nav_link(&self) -> Option<&str> { crate::build::scan::page_map::nav_external_href(&self.raw_frontmatter) }
    fn breadcrumb(&self) -> Option<moss_core::frontmatter_typed::BreadcrumbSetting> { self.breadcrumb }
    fn translates_home(&self) -> bool { self.translations.iter().any(|t| t.url_path == "index.html") }
    fn passthrough_root(&self) -> Option<&str> { self.passthrough_root.as_deref() }
    fn also_in(&self) -> &[String] { self.also_in.as_deref().unwrap_or_default() }
    fn translation_urls(&self) -> impl Iterator<Item = &str> { self.translations.iter().map(|t| t.url_path.as_str()) }
    fn children_source(&self) -> Option<&str> { self.children_source.as_deref() }
    fn children_depth(&self) -> Option<&str> { self.children_depth.as_deref() }
    fn children_listed(&self) -> Option<&str> { self.children_listed.as_deref() }
    fn term_listing(&self) -> Option<&str> { self.term_listing.as_deref() }
    fn children_style(&self) -> Option<&moss_core::Resolved<String>> { self.children_style.as_ref() }
    fn children_group(&self) -> Option<&moss_core::Resolved<String>> { self.children_group.as_ref() }
    fn children_covers(&self) -> Option<&str> { self.children_covers.as_deref() }
    fn children_when(&self) -> Option<&str> { self.children_when.as_deref() }
    fn children_limit(&self) -> Option<u32> { self.children_limit }
    fn term_values(&self, field: &str) -> Vec<String> { crate::build::terms::field_names(self, field) }
    fn term_claim(&self, field: &str) -> Option<String> {
        crate::build::terms::term_claim_of(self, field).map(|claim| claim.name(&self.title).to_string())
    }
    fn children_off(&self) -> bool { self.children == Some(false) }
    fn event_span(&self) -> Option<moss_core::event::EventSpan> { self.event.as_ref().map(|e| moss_core::event::EventSpan { start: e.start, end: e.end }) }
    fn awaits_event_date(&self) -> bool { self.event.is_none() && self.raw_frontmatter.contains_key("start") }
    fn section(&self) -> Option<&SectionAccent> { self.section.as_ref() }
    fn untitled(&self) -> bool { self.untitled }
    fn thread(&self) -> impl Iterator<Item = &str> { self.thread.iter().map(|m| m.source_path.as_str()) }
    fn card_facts(&self) -> std::borrow::Cow<'_, moss_core::page::card::CardFacts> {
        let str_field = |key: &str| self.raw_frontmatter.get(key).and_then(|v| v.as_str());
        std::borrow::Cow::Owned(moss_core::page::card::CardFacts {
            posted_date: self.date.clone(),
            text: crate::build::components::child_list::card_text(self),
            cover: self.cover.clone(),
            cover_type: self.cover_type.clone(),
            outlet: moss_core::page::card::outlet_href(str_field("external_url"), self.is_pageless_entry()),
            by_stranger: self.plain,
            kicker: str_field("publisher").filter(|s| !s.is_empty()).map(str::to_string),
            location: self.location.clone(),
            tickets: self.event.as_ref().and_then(|e| e.tickets.clone()),
            online: self.event.as_ref().and_then(|e| e.online.clone()),
            subtitle: crate::build::components::child_list::card_subtitle(self),
        })
    }
}

impl moss_core::sort::SortableDoc for ParsedDocument {
    fn url_path(&self) -> &str { &self.url_path }
    /// The page's one "when": its event `start` if it has one, else its `date`.
    fn date(&self) -> Option<&str> { self.event.as_ref().map(|e| e.when.as_str()).or(self.date.as_deref()) }
    fn order(&self) -> Option<i32> { self.order }
    fn declared_sort(&self) -> Option<&moss_core::sort::SortField> { self.sort.as_ref() }
    fn clean_stem(&self) -> &str { &self.clean_stem }
    fn is_folder_index(&self) -> bool { self.kind == moss_core::PageKind::Folder }

    /// A folder's own directory name — NOT `clean_stem`, which for a folder
    /// names its home FILE, not the folder itself, and is "index" whenever
    /// that file is the generic `index.md` rather than a self-named one. An
    /// explicit `sort: [a, b, c]` names folders the way the body links to
    /// them (`[[Appendix]]`, or a bare `appendix`), not by their home
    /// file's filename.
    ///
    /// Read off `source_path` (the raw on-disk relative path, e.g.
    /// `"appendix/index.md"`) rather than `url_path`: a page's `clean_stem`
    /// is the raw filename, untouched by slug rules, so a folder's own name
    /// has to come from an equally raw source to match the same way a page
    /// does — a directory named with a space or a CJK interpunct
    /// (`京都・鎌倉/`) slugs to `url_path`'s `京都-鎌倉`, which an author's
    /// `sort: [京都・鎌倉]` (typed exactly as the folder reads) would never
    /// match. Falls back to the `url_path` segment only when `source_path`
    /// is unavailable (a hand-built test document, say), and to
    /// `clean_stem` after that, same as before.
    fn order_match_name(&self) -> &str {
        moss_core::sort::order_match_name(self.is_folder_index(), self.source_path.as_deref(), &self.url_path, &self.clean_stem)
    }
}

impl moss_core::sort::SortableLabel for ParsedDocument {
    fn label(&self) -> &str { &self.label }
}

#[cfg(test)]
impl ParsedDocument {
    /// Sets the body of a hand-built document and the card text the build
    /// derives from it.
    pub(crate) fn set_body(&mut self, body: &str) {
        self.content = body.to_string();
        self.opening = crate::build::markdown::pipeline::card_opening(self.description.as_deref(), Some(&self.byline), body, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syndicated_takes_a_list_or_one_address() {
        let value = |v: serde_json::Value| syndicated_urls(Some(&v));
        assert_eq!(value(serde_json::json!(["https://a.example/1", 3, "https://b.example/2"])), ["https://a.example/1", "https://b.example/2"]);
        assert_eq!(value(serde_json::json!("https://a.example/1")), ["https://a.example/1"]);
        assert!(value(serde_json::json!(true)).is_empty() && syndicated_urls(None).is_empty());
    }

    #[test]
    fn parsed_document_implements_sortable_doc() {
        use moss_core::sort::{SortableDoc, SortableLabel};
        let doc = ParsedDocument {
            url_path: "blog/post.html".to_string(),
            date: Some("2025-01-01".to_string()),
            order: Some(10),
            clean_stem: "post".to_string(),
            label: "Post".to_string(),
            ..Default::default()
        };
        assert_eq!(doc.url_path(), "blog/post.html");
        assert_eq!(doc.date(), Some("2025-01-01"));
        assert_eq!(doc.order(), Some(10));
        assert!(doc.declared_sort().is_none());
        assert_eq!(doc.clean_stem(), "post");
        assert_eq!(doc.label(), "Post");
    }

    /// `order_match_name` is what `sort: [a, b, c]` matches a child against.
    /// For a leaf it's `clean_stem` (its own filename) — unaffected.
    #[test]
    fn order_match_name_is_clean_stem_for_a_leaf() {
        use moss_core::sort::SortableDoc;
        let doc = ParsedDocument {
            url_path: "blog/appendix.html".to_string(),
            clean_stem: "appendix".to_string(),
            kind: moss_core::PageKind::Article,
            ..Default::default()
        };
        assert_eq!(doc.order_match_name(), "appendix");
    }

    /// The bug this exists for: a folder's home file is very often literally
    /// `index.md`, so its `clean_stem` is the fixed string "index" — never
    /// the folder's own name an author writes in `sort: [a, appendix]`.
    /// `order_match_name` must read the folder's own name off its URL
    /// instead, the same way `render/html.rs`'s sibling lookup already does.
    #[test]
    fn order_match_name_is_the_folder_name_not_its_index_files_clean_stem() {
        use moss_core::sort::SortableDoc;
        let doc = ParsedDocument {
            url_path: "blog/appendix/index.html".to_string(),
            clean_stem: "index".to_string(),
            kind: moss_core::PageKind::Folder,
            ..Default::default()
        };
        assert_eq!(doc.order_match_name(), "appendix");
    }

    /// A folder named with a CJK interpunct (`京都・鎌倉`) slugs to
    /// `京都-鎌倉` in its URL — the interpunct isn't alphanumeric, so
    /// `generate_slug` turns it into a separator. `order_match_name` must
    /// still read `京都・鎌倉`, straight off the raw on-disk path, so it
    /// matches a `sort: [...]` entry written exactly as the folder reads —
    /// the same way a page named `京都・鎌倉.md` already matches by its own
    /// untouched `clean_stem`.
    #[test]
    fn order_match_name_matches_a_cjk_interpunct_name_the_same_way_a_page_does() {
        use moss_core::sort::SortableDoc;
        let folder = ParsedDocument {
            url_path: "works/京都-鎌倉/index.html".to_string(),
            source_path: Some("works/京都・鎌倉/index.md".to_string()),
            clean_stem: "index".to_string(),
            kind: moss_core::PageKind::Folder,
            ..Default::default()
        };
        let page = ParsedDocument {
            url_path: "works/京都-鎌倉-2/index.html".to_string(),
            clean_stem: "京都・鎌倉".to_string(),
            kind: moss_core::PageKind::Article,
            ..Default::default()
        };
        assert_eq!(folder.order_match_name(), "京都・鎌倉");
        assert_eq!(page.order_match_name(), "京都・鎌倉");
    }

    /// End-to-end regression for the same bug, through `sort_by_resolved`
    /// itself: `sort: [appendix, intro]` kept its declared order in a flat
    /// folder, but silently fell back to the inferred axis the moment the
    /// named child was a subfolder with a child of its own (`appendix/`,
    /// home file `appendix/index.md` — a self-named `appendix/appendix.md`
    /// never hit this, since its clean_stem already happened to equal
    /// "appendix"). `appendix` must keep its declared first position.
    #[test]
    fn page_facts_sort_as_the_documents_they_come_from() {
        let folder = ParsedDocument {
            url_path: "trips/京都-鎌倉/index.html".to_string(),
            source_path: Some("trips/京都・鎌倉/index.md".to_string()),
            clean_stem: "index".to_string(),
            kind: moss_core::PageKind::Folder,
            ..Default::default()
        };
        let page = ParsedDocument {
            url_path: "trips/osaka.html".to_string(),
            clean_stem: "osaka".to_string(),
            kind: moss_core::PageKind::Article,
            ..Default::default()
        };
        let resolved = moss_core::sort::ResolvedSort::with_list(moss_core::sort::SortAxis::Title, vec!["京都・鎌倉".to_string(), "osaka".to_string()]);
        let docs: Vec<&ParsedDocument> = vec![&page, &folder];
        let facts: Vec<moss_core::page::site_page::PageFacts> = docs.iter().map(|d| moss_core::page::site_page::PageFacts::from_page(*d)).collect();
        let by_docs: Vec<&str> = moss_core::sort::sort_by_resolved(&docs, &resolved).iter().map(|d| d.url_path.as_str()).collect();
        let by_facts: Vec<&str> = moss_core::sort::sort_by_resolved(&facts.iter().collect::<Vec<_>>(), &resolved).iter().map(|f| f.url_path.as_str()).collect();
        assert_eq!(by_docs, ["trips/京都-鎌倉/index.html", "trips/osaka.html"]);
        assert_eq!(by_facts, by_docs);
    }

    #[test]
    fn explicit_order_keeps_a_subfolder_in_its_declared_position() {
        let intro = ParsedDocument {
            url_path: "journal/intro.html".to_string(),
            clean_stem: "intro".to_string(),
            kind: moss_core::PageKind::Article,
            ..Default::default()
        };
        let appendix = ParsedDocument {
            url_path: "journal/appendix/index.html".to_string(),
            clean_stem: "index".to_string(),
            kind: moss_core::PageKind::Folder,
            ..Default::default()
        };
        let appendix_note = ParsedDocument {
            url_path: "journal/appendix/notes.html".to_string(),
            clean_stem: "notes".to_string(),
            kind: moss_core::PageKind::Article,
            ..Default::default()
        };
        let closing = ParsedDocument {
            url_path: "journal/closing.html".to_string(),
            clean_stem: "closing".to_string(),
            kind: moss_core::PageKind::Article,
            ..Default::default()
        };

        // `appendix_note` is `appendix`'s own child, not a direct child of
        // `journal/` — it plays no part in the sort below; it just gives
        // `appendix` children of its own, the reason its home file is `index.md`
        // rather than a self-named one in the first place.
        let _ = &appendix_note;

        let resolved = moss_core::sort::ResolvedSort::with_list(moss_core::sort::SortAxis::Title, vec!["appendix".to_string(), "intro".to_string()]);
        let docs: Vec<&ParsedDocument> = vec![&intro, &appendix, &closing];
        let sorted = moss_core::sort::sort_by_resolved(&docs, &resolved);

        assert_eq!(
            sorted.iter().map(|d| d.url_path.as_str()).collect::<Vec<_>>(),
            vec!["journal/appendix/index.html", "journal/intro.html", "journal/closing.html"],
            "appendix (a subfolder) must keep its declared first position"
        );
    }

    /// A page takes the nearest hidden home above it, never itself; the
    /// site's own home hides nothing but itself.
    #[test]
    fn a_page_takes_the_nearest_hidden_home_above_it() {
        let page = |url: &str, kind: moss_core::PageKind, hidden: bool| ParsedDocument {
            url_path: url.to_string(),
            kind,
            search_engines: hidden.then_some(false),
            ..Default::default()
        };
        use moss_core::PageKind::{Article, Folder};
        let mut docs = vec![
            page("index.html", Folder, true),
            page("about/index.html", Article, false),
            page("rooms/index.html", Folder, true),
            page("rooms/plan/index.html", Article, false),
            page("rooms/acme/index.html", Folder, true),
            page("rooms/acme/brief/index.html", Article, false),
        ];
        mark_hidden_folders(&mut docs);
        let homes: Vec<Option<&str>> = docs.iter().map(|d| d.hidden_home.as_deref()).collect();
        assert_eq!(homes, [None, None, None, Some("rooms/"), Some("rooms/"), Some("rooms/acme/")]);
    }

    #[test]
    fn listable_and_public_page_truth_table() {
        let mk = |draft: Option<bool>, listed: Option<bool>, slot_only: bool| {
            ParsedDocument { draft, listed, slot_only, ..Default::default() }
        };
        // (draft, listed, slot_only) -> (is_listable, is_public_page)
        // default page: listed + public
        let d = mk(None, None, false);
        assert_eq!((d.is_listable(), d.is_public_page()), (true, true));
        // listed: false -> off feeds, but still a public (indexable) page
        let d = mk(None, Some(false), false);
        assert_eq!((d.is_listable(), d.is_public_page()), (false, true));
        // listed: true explicit -> same as default
        let d = mk(None, Some(true), false);
        assert_eq!((d.is_listable(), d.is_public_page()), (true, true));
        // draft -> off feeds AND not a public page (noindex)
        let d = mk(Some(true), None, false);
        assert_eq!((d.is_listable(), d.is_public_page()), (false, false));
        // draft wins even if listed: true
        let d = mk(Some(true), Some(true), false);
        assert_eq!((d.is_listable(), d.is_public_page()), (false, false));
        // draft wins even if listed: false (both exclusions agree)
        let d = mk(Some(true), Some(false), false);
        assert_eq!((d.is_listable(), d.is_public_page()), (false, false));
        // slot_only chrome: neither
        let d = mk(None, None, true);
        assert_eq!((d.is_listable(), d.is_public_page()), (false, false));
    }

    /// One page carrying a footnote is enough to ship the sidenote script,
    /// and no page carrying one means it is never emitted — the asset set is
    /// per BUILD, not per page, so this OR is the whole gate.
    #[test]
    fn site_assets_of_aggregates_has_footnotes_across_pages() {
        let with_footnote = ParsedDocument {
            features: PageFeatures { footnotes: true, ..Default::default() },
            ..Default::default()
        };
        let without = ParsedDocument::default();

        let assets = SiteAssets::of(&[without.clone(), with_footnote], None, chrono::NaiveDateTime::default(), SiteAssets::default());
        assert!(assets.has_footnotes, "one footnote page must set the flag");

        let none = SiteAssets::of(&[without], None, chrono::NaiveDateTime::default(), SiteAssets::default());
        assert!(!none.has_footnotes, "no footnote page must leave it clear");
    }

    #[test]
    fn a_page_drawn_whole_brings_the_block_assets_it_places() {
        use crate::plugins::contributions::blocks::BlockAsset;
        let mut host = PageFeatures::default();
        host.block_assets.insert(BlockAsset::Stylesheet("/_moss/plugins/a/a.css".to_string()));
        let mut inlined = PageFeatures::default();
        inlined.block_assets.insert(BlockAsset::Script("/_moss/plugins/b/b.js".to_string()));
        host.absorb(&inlined);
        assert_eq!(host.block_assets.len(), 2, "{:?}", host.block_assets);
    }
}

#[cfg(test)]
mod series_field_tests {
    use super::*;

    #[test]
    fn series_field_deserializes_from_bool() {
        let yaml = "true";
        let field: SeriesField = serde_yaml::from_str(yaml).unwrap();
        match field {
            SeriesField::Flag(true) => {}
            _ => panic!("Expected Flag(true), got {:?}", field),
        }
    }

    #[test]
    fn series_field_deserializes_from_list() {
        let yaml = r#"
- "[[Chapter One]]"
- "[[Chapter Two]]"
- "[[Chapter Three]]"
"#;
        let field: SeriesField = serde_yaml::from_str(yaml).unwrap();
        match field {
            SeriesField::Ordered(list) => {
                assert_eq!(list.len(), 3);
                assert_eq!(list[0], "[[Chapter One]]");
            }
            _ => panic!("Expected Ordered, got {:?}", field),
        }
    }

    #[test]
    fn series_field_false() {
        let yaml = "false";
        let field: SeriesField = serde_yaml::from_str(yaml).unwrap();
        match field {
            SeriesField::Flag(false) => {}
            _ => panic!("Expected Flag(false), got {:?}", field),
        }
    }

    #[test]
    fn series_field_empty_list() {
        let yaml = "[]";
        let field: SeriesField = serde_yaml::from_str(yaml).unwrap();
        match field {
            SeriesField::Ordered(list) => assert!(list.is_empty()),
            _ => panic!("Expected Ordered([]), got {:?}", field),
        }
    }
}
