//! Typed frontmatter structs for the build pipeline.
//!
//! Lives in moss-core so validation, the resolver, and moss-build's
//! pipeline all share one definition.

use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use serde_yaml::Value;

/// Series declaration field: sequential mode (`series: true`) or explicit
/// wikilink order (`series: ["[[Ch 1]]", "[[Ch 2]]"]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(untagged)]
pub enum SeriesField {
    /// `series: true` — previous and next in the folder's own order.
    Flag(bool),
    /// `series: ["[[Ch 1]]", "[[Ch 2]]"]` — explicit wikilink order.
    Ordered(Vec<String>),
}

/// Analytics configuration for script injection.
///
/// Supports two frontmatter formats:
/// - String shorthand: `analytics: "https://mysite.goatcounter.com/count"` (provider auto-detected from URL)
/// - Object form: `analytics: { provider: goatcounter, url: "..." }`
#[derive(Debug, Serialize, Default, Clone)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AnalyticsConfig {
    /// Analytics provider: "goatcounter", "umami" (default when absent)
    pub provider: Option<String>,
    /// URL — script src for Umami, count endpoint for GoatCounter
    pub url: String,
    /// Site ID for the analytics service (Umami only)
    pub site_id: Option<String>,
}

impl<'de> serde::Deserialize<'de> for AnalyticsConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de;

        struct AnalyticsVisitor;

        impl<'de> de::Visitor<'de> for AnalyticsVisitor {
            type Value = AnalyticsConfig;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a URL string or an analytics config object")
            }

            fn visit_str<E: de::Error>(self, url: &str) -> Result<Self::Value, E> {
                Ok(AnalyticsConfig {
                    provider: None,
                    url: url.to_string(),
                    site_id: None,
                })
            }

            fn visit_map<M>(self, map: M) -> Result<Self::Value, M::Error>
            where
                M: de::MapAccess<'de>,
            {
                #[derive(Deserialize)]
                struct Inner {
                    provider: Option<String>,
                    url: String,
                    site_id: Option<String>,
                }
                let inner =
                    Inner::deserialize(de::value::MapAccessDeserializer::new(map))?;
                Ok(AnalyticsConfig {
                    provider: inner.provider,
                    url: inner.url,
                    site_id: inner.site_id,
                })
            }
        }

        deserializer.deserialize_any(AnalyticsVisitor)
    }
}

impl AnalyticsConfig {
    /// Generate the HTML script tag for this analytics configuration.
    /// When `provider` is None, auto-detects from the URL domain.
    pub fn to_script_tag(&self) -> String {
        let provider = self.provider.as_deref().unwrap_or_else(|| {
            if self.url.contains("goatcounter.com") {
                "goatcounter"
            } else {
                "umami"
            }
        });
        match provider {
            "goatcounter" => {
                format!(
                    r#"<script data-goatcounter="{}" async src="//gc.zgo.at/count.js"></script>"#,
                    self.url
                )
            }
            _ => match self.site_id.as_deref().filter(|id| !id.is_empty()) {
                Some(id) => format!(r#"<script defer src="{}" data-website-id="{id}"></script>"#, self.url),
                None => format!(r#"<script defer src="{}"></script>"#, self.url),
            },
        }
    }

    /// Generate a tracking pixel URL for the given path, if the provider supports it.
    /// GoatCounter's /count endpoint returns a 1x1 GIF when accessed without JavaScript,
    /// making it suitable as an `<img>` src for RSS feed tracking.
    pub fn to_pixel_url(&self, path: &str) -> Option<String> {
        let provider = self.provider.as_deref().unwrap_or_else(|| {
            if self.url.contains("goatcounter.com") {
                "goatcounter"
            } else {
                "umami"
            }
        });
        match provider {
            "goatcounter" => {
                let clean_path = if path.starts_with('/') {
                    path.to_string()
                } else {
                    format!("/{}", path) // allow:served-path-url-construct (GoatCounter analytics page path, not a framework asset URL)
                };
                Some(format!("{}?p={}", self.url, clean_path))
            }
            _ => None,
        }
    }
}

/// Frontmatter structure for parsing YAML metadata from markdown files
#[derive(Debug, Deserialize, Serialize, Default)]
pub struct FrontMatter {
    /// Optional title override from frontmatter
    #[serde(default, deserialize_with = "deserialize_string_lenient")]
    pub title: Option<String>,
    /// Optional publication date
    #[serde(default, deserialize_with = "deserialize_string_lenient")]
    pub date: Option<String>,
    /// The page's place among its siblings, lower first. Read only through
    /// [`project_typed`], which also reads the older `weight:` and an
    /// `order:` list (a `sort:`), so it is never deserialized directly.
    #[serde(skip_deserializing)]
    pub order: Option<i32>,
    /// A shorter name for the site's own navigation (nav bar, footer links)
    /// than `title`. Blank counts as unset. Everywhere the page is named as
    /// content (heading, `<title>`, cards, breadcrumbs, feeds) keeps `title`.
    #[serde(default, deserialize_with = "deserialize_string_lenient")]
    pub nav_label: Option<String>,
    /// Draws this page's nav-bar link as a button (a call to action such as
    /// "Donate"), marked `data-nav-cta` so a theme restyles it without
    /// matching the link's address.
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub nav_cta: Option<bool>,
    /// Custom URL slug (e.g., "links" -> "/links/"). Pin a stable ASCII slug when
    /// the filename isn't one — moss's convention is to name files after the page
    /// title in their own language, then pin `url:` here (隐私.md + url: privacy -> /privacy).
    /// Takes priority over filename-based slug generation.
    pub url: Option<String>,
    /// Author name(s). A single string is one name kept verbatim (including
    /// pre-formatted forms like "A and B"); a YAML list is one name per entry
    /// for co-authors. Normalized by
    /// [`crate::frontmatter_union::normalize_name_list`]; serialized back as a
    /// plain string when there is exactly one name, so the dominant
    /// single-author form round-trips unchanged. Captured automatically by
    /// `moss import` from JSON-LD / OpenGraph metadata.
    #[serde(
        default,
        deserialize_with = "deserialize_name_list",
        serialize_with = "serialize_name_list"
    )]
    pub author: Option<Vec<String>>,
    /// Term-page claim: this page IS the term page for an author name.
    /// `true` claims the name equal to the page's own title; a string claims
    /// that name explicitly. The claiming page hosts the author's works
    /// listing and replaces the generated `/authors/<slug>/` page; term links
    /// site-wide point here. See `moss_core::terms`.
    #[serde(
        default,
        deserialize_with = "deserialize_term_claim",
        serialize_with = "serialize_term_claim"
    )]
    pub author_page: Option<crate::terms::TermClaim>,
    /// Term-page claim for a tag — same shapes and behaviour as
    /// `author_page`, in the `tags/` namespace.
    #[serde(
        default,
        deserialize_with = "deserialize_term_claim",
        serialize_with = "serialize_term_claim"
    )]
    pub tag_page: Option<crate::terms::TermClaim>,
    /// Editor name(s), field-agnostic sibling of `author` — same shapes and
    /// normalizer, feeding whichever term kind's `fields` names "editor".
    #[serde(
        default,
        deserialize_with = "deserialize_name_list",
        serialize_with = "serialize_name_list"
    )]
    pub editor: Option<Vec<String>>,
    /// Jury member name(s), same shapes and normalizer as `author`/`editor`.
    #[serde(
        default,
        deserialize_with = "deserialize_name_list",
        serialize_with = "serialize_name_list"
    )]
    pub jury: Option<Vec<String>>,
    /// Place name(s), same shapes and normalizer as `author`/`editor`/`jury`
    /// — feeding whichever term kind's `fields` names "location". Each name
    /// is looked up in `.moss/places.toml` (`crate::terms` knows nothing
    /// about the gazetteer; that lookup happens in moss-build).
    #[serde(
        default,
        deserialize_with = "deserialize_name_list",
        serialize_with = "serialize_name_list"
    )]
    pub location: Option<Vec<String>>,
    /// Opt in to drawing `location:`'s already-ordered list as a route: a
    /// dashed line through the stops in list order, with numbered badges,
    /// on this page's own map and locator (`moss-build`'s
    /// `build::place_map::svg::route` actually draws it; this crate only
    /// carries the flag through). No second ordered-list field — the one
    /// `location:` already keeps its declared order is the route. Has no
    /// effect on a listing map (the places root, a folder's `style: map`
    /// card), which never draws a route regardless of this flag.
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub route: Option<bool>,
    /// Term-page claim for the `editor` field — same shapes and behaviour as
    /// `author_page`, in whichever kind carries `editor`.
    #[serde(
        default,
        deserialize_with = "deserialize_term_claim",
        serialize_with = "serialize_term_claim"
    )]
    pub editor_page: Option<crate::terms::TermClaim>,
    /// Term-page claim for the `jury` field — same shapes and behaviour as
    /// `author_page`, in whichever kind carries `jury`.
    #[serde(
        default,
        deserialize_with = "deserialize_term_claim",
        serialize_with = "serialize_term_claim"
    )]
    pub jury_page: Option<crate::terms::TermClaim>,
    /// Term-page claim for the `location` field — same shapes and behaviour
    /// as `author_page`, in whichever kind carries `location`.
    #[serde(
        default,
        deserialize_with = "deserialize_term_claim",
        serialize_with = "serialize_term_claim"
    )]
    pub place_page: Option<crate::terms::TermClaim>,
    /// The country-map settings (`by`, `levels`, `unrated`, `action`, `search`, `as_of`), carried
    /// as written: moss-build reads them, so a malformed block is a build
    /// problem naming the page instead of a frontmatter parse failure.
    pub country_map: Option<Value>,
    /// Byline shown under the article title: the credit lines a reader sees,
    /// as the author wrote them. One row per list entry, or per line of a
    /// block scalar:
    ///
    /// ```yaml
    /// byline: |
    ///   作者　陳遠山
    ///   編輯　周一
    ///   首發媒體　[遠聲媒體](https://…)
    /// ```
    ///
    /// A display string, not structured data: moss renders each row as inline
    /// markdown and makes no machine claim about who did what. That is
    /// deliberate — `author:` is used for the *editor* on real sites, so
    /// asserting roles from credit text would put false statements in
    /// structured data. Independent of `author:`, which stays a plain name.
    #[serde(default, deserialize_with = "deserialize_credit_rows")]
    pub byline: Option<Vec<String>>,
    /// Colophon: the same kind of credit rows as `byline`, rendered at the
    /// FOOT of the page instead of under the title.
    ///
    /// ```yaml
    /// colophon: |
    ///   首發媒體　[遠聲媒體](https://…)、[夜讀](https://…)
    ///   封面　山城舊教堂門口的無名將士紀念牆（拍攝：陳遠山）
    ///   編輯　周一，記者、作家，曾任《遠方》主編
    /// ```
    ///
    /// Two fields rather than one because publications agree on the split: a
    /// byline holds the two or three names a reader needs before the piece,
    /// and everything else — contributor biographies, where it first ran,
    /// production credits — belongs after it. Same shapes, same inline
    /// markdown, same "display string, no machine claims" rule.
    #[serde(default, deserialize_with = "deserialize_credit_rows")]
    pub colophon: Option<Vec<String>>,
    /// Publishing outlet name (for imported pages). `moss import` resolves this
    /// from schema.org `publisher` (via `@id` ref to an `Organization` entry)
    /// or OpenGraph `og:site_name`, falling back to the URL host.
    pub publisher: Option<String>,
    /// The line under a page's title, and under its card's.
    #[serde(default, deserialize_with = "deserialize_string_lenient")]
    pub subtitle: Option<String>,
    /// Linkblog target: when set, internal references to this page (cards,
    /// link rewrites, canonical, sitemap) point here instead of the local URL.
    /// The page is still built locally — direct visits to its slug still
    /// work — but the canonical home is elsewhere on the web. Pattern from
    /// [JSON Feed 1.1](https://www.jsonfeed.org/version/1.1/): `external_url`
    /// is the same as the href in a linkblog post.
    ///
    /// This is a manual linkblog field. Note: `moss import` does NOT set it —
    /// an import is the user's own content (POSSE), so the vault copy is
    /// canonical and the source URL is recorded in `syndicated` instead. (Before
    /// 2026-07 import wrote `external_url`; that was reversed.)
    ///
    /// `source_url` alias — accepts existing files with the previous (one-PR)
    /// field name without breaking. Single-direction back-compat: writes use
    /// `external_url` only. Remove the alias one release after merge.
    #[serde(alias = "source_url")]
    pub external_url: Option<String>,
    /// The address this page was imported from — provenance, not syndication.
    /// Written automatically by `moss import`. Unlike `external_url` (a
    /// manual linkblog pointer meaning "the canonical home is elsewhere"),
    /// `origin` makes no claim that the content is published anywhere but
    /// here — a site port's old address is going away, not gaining a
    /// mirror. A future redirect feature reads a site's declared former
    /// domain(s) against this field's host to keep old links working across
    /// a port.
    pub origin: Option<String>,
    /// Event start: a local date (all-day) or local date-time, `YYYY-MM-DD` or
    /// `YYYY-MM-DD HH:MM`. Wall-clock time where the event happens; no offset.
    /// A page with `start` is an event. Kept as text (see [`crate::event`]).
    pub start: Option<String>,
    /// Event end, same forms as `start`. A multi-day all-day `end` is inclusive.
    pub end: Option<String>,
    /// IANA zone name the `start`/`end` wall-clock times are in, e.g.
    /// `Asia/Taipei`. moss-core checks only its shape, not a zone database.
    pub timezone: Option<String>,
    /// Event status: `cancelled`, `postponed`, `moved-online` or
    /// `rescheduled`. Absent means scheduled.
    pub status: Option<String>,
    /// Where to get tickets: a URL.
    pub tickets: Option<String>,
    /// Where to attend online: a URL.
    pub online: Option<String>,
    /// Analytics configuration for privacy-focused analytics
    pub analytics: Option<AnalyticsConfig>,
    /// Site logo image path (rendered before site name in nav)
    pub logo: Option<String>,
    /// Cover image URL for collection pages. `false` (read as the text
    /// "false") says the page has no listing picture, not even its first one.
    #[serde(default, deserialize_with = "deserialize_string_lenient")]
    pub cover: Option<String>,
    /// Explicit cover type override: "image", "video", or "iframe"
    pub cover_type: Option<String>,
    /// Whether to show in navigation
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub nav: Option<bool>,
    /// Explicit folder-home marker: this file is its folder's home page,
    /// regardless of filename. Written by moss on homes it creates; survives rename.
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub home: Option<bool>,
    /// Restrict this page to members. Invalid values fail closed as subscribers.
    #[serde(default, deserialize_with = "crate::frontmatter::members::deserialize_members")]
    pub members: Option<crate::frontmatter::members::Members>,
    /// Draft: built so the preview can show it, but never published, and
    /// hidden from all listings, feeds, sitemap, and navigation (and marked
    /// `noindex`).
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub draft: Option<bool>,
    /// Listed: when `false`, the page is hidden from moss's auto-generated
    /// surfaces (home feed, recent, folder embeds, RSS, llms.txt, sitemap, and
    /// auto sidebar listings) but remains indexable, share-cardable, and
    /// reachable at its direct URL. Absent ⇒ listed. Orthogonal to `draft`:
    /// a draft is never published, so it has no address to reach; `listed:
    /// false` stays published. Nav bar / footer link placement (explicit `nav:` / `footer:`)
    /// are independent of this flag.
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub listed: Option<bool>,
    /// `false` asks search engines not to index the page (`noindex`) and keeps
    /// it off every surface that names pages to the whole site; on a folder's
    /// home it covers everything in the folder.
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub search_engines: Option<bool>,
    /// Partial: the page exists only to be transcluded into other pages
    /// (`![[name]]`). It resolves like any page but is never built, listed,
    /// or given a URL, so it is absent from nav, sitemap, feeds, search and
    /// `llms.txt`, and is never reported as an unlinked page.
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub partial: Option<bool>,
    /// Page description for SEO and list previews
    pub description: Option<String>,
    /// Content tags for organization
    pub tags: Option<Vec<String>>,
    /// The channels this page's copies are posted to: a list of channel ids,
    /// one id, or `false`. Read leniently, as a value, so a wrong shape is
    /// reported by the build rather than failing the whole page's frontmatter.
    pub syndicate: Option<Value>,
    /// Whether to render child pages below content.
    /// Accepts bool (true/false) or a wikilink/path string like "[[News]]".
    /// The lenient deserializer resolves ANY non-bool string to `Some(true)`
    /// (= render children on); [`project_typed`] puts the folder reference
    /// itself in `children_source`.
    #[serde(default, deserialize_with = "deserialize_children_lenient")]
    pub children: Option<bool>,
    /// Wikilink reference for targeted children rendering (e.g. "[[News]]").
    /// When set, only the referenced folder's articles are rendered as
    /// children, instead of all direct children of the current page.
    pub children_source: Option<String>,
    /// Wikilink to folder whose children appear in sidebar (e.g. "[[News]]")
    pub sidebar: Option<String>,
    /// How child pages are rendered: "list" (default), "card"
    pub children_style: Option<String>,
    /// How children are grouped: a property name, "year", "upcoming" or "none"
    pub children_group: Option<String>,
    /// What children to include: "direct" (default), "all" descendants
    pub children_depth: Option<String>,
    /// "here" keeps the pages under this folder out of every ancestor's
    /// `depth: all` listing; "everywhere" (or absent) lists them as usual.
    pub children_listed: Option<String>,
    /// Where to render the children feed: "body" (default) or "sidebar".
    /// Resolved at consumer; absent means body.
    pub children_in: Option<String>,
    /// Cap the children feed at N items. If truncated, a "More →" link
    /// is added. Absent = no cap.
    pub children_limit: Option<u32>,
    /// Wikilink to a page the truncated "More →" link should point at,
    /// instead of the listing's own folder (e.g. "[[Everything]]").
    pub children_more: Option<String>,
    /// Listing filter: "only" keeps pages that have a cover. Applied after
    /// flattening and before `children_limit`. Absent = no filter.
    pub children_covers: Option<String>,
    /// Listing filter: "past" or "upcoming" keeps only the pages whose event
    /// has ended, or has not. Applied before `children_limit`. Absent = no filter.
    pub children_when: Option<String>,
    /// Draw up to N of each page's own pictures as a strip on a `summary`
    /// listing's rows, in place of the one cover. Read raw here; the build checks the
    /// range with `folder_list::picture_count`. Absent = one cover.
    pub children_pictures: Option<u32>,
    /// `marquee`: the strip of `children_pictures` slides sideways in a loop.
    pub children_motion: Option<String>,
    /// What this listing's folder cards say they count: `false` hides it, a
    /// string replaces the text (see [`crate::frontmatter_union::ChildrenCount`]).
    pub children_count: Option<crate::frontmatter_union::ChildrenCount>,
    /// Internal: marks frontmatter that came from the deprecated `sidebar:` alias.
    /// Used by the sidebar callsite to apply the legacy default-3 limit on cross-ref.
    /// Skip-serialize so the form doesn't round-trip the synthetic flag back into the file.
    ///
    /// The sidebar callsite reads this flag (not `sidebar.is_some()`) so a
    /// conflict like `sidebar: "[[A]]" + children: "[[B]]"` — where the alias
    /// yields and warns "sidebar ignored" — actually skips the right rail
    /// rather than rendering it. Removed alongside the alias itself.
    #[serde(skip_serializing, default)]
    pub _from_sidebar_alias: Option<bool>,
    /// Listing sort: axis (date/order/title) or explicit list of child stems.
    pub sort: Option<crate::sort::SortField>,
    /// Series declaration: bool for prev/next chrome. Legacy list form
    /// (SeriesField::Ordered) preserved for back-compat but normalized away
    /// at deserialize time — see FrontMatter::normalize (Task 5).
    pub series: Option<SeriesField>,
    /// Override site-wide breadcrumb setting: `true`/`false`, or `label` for
    /// the parent-section link above the title (see [`BreadcrumbSetting`]).
    #[serde(default, deserialize_with = "deserialize_breadcrumb_setting")]
    pub breadcrumb: Option<BreadcrumbSetting>,
    /// Override site-wide footer setting
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub footer: Option<bool>,
    /// Frontmatter values to cascade to all descendants
    pub cascade: Option<HashMap<String, Value>>,
    /// Folder paths where this article also appears in lists
    #[serde(alias = "also")]
    pub also_in: Option<Vec<String>>,
    /// Fields taken from embedded files' derived facts when not set here
    pub inferred: Option<Vec<String>>,
    /// Language override (e.g., "en", "zh-hans", "zh-hant")
    pub lang: Option<String>,
    /// Translation key for linking arbitrary files as translations
    #[serde(rename = "translationKey")]
    pub translation_key: Option<String>,
    /// Whether to show comments on this page: default true on an article; default FALSE on a folder-index page (homepage included), which needs explicit `comments: true` to opt in
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub comments: Option<bool>,
    /// Page-level opt-out for the term map a claimed term page or a real
    /// folder index at a place-typed term namespace root (`places/index.md`)
    /// hosts below its own content. `false` hides it; unset or `true`
    /// renders it when one would otherwise show. No effect elsewhere.
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub map: Option<bool>,
    /// Durable page identity: 8 RANDOM hex chars, never derivable, written by the first publish and never changed once published
    #[serde(default, deserialize_with = "deserialize_string_lenient")]
    pub uid: Option<String>,
    /// Typesetting direction: "horizontal" (default) or "vertical"
    pub typesetting: Option<String>,
    /// Content width preset: "wide" or "full"
    pub content_width: Option<String>,
    /// The width a top-level grid or band takes when it has no width word:
    /// "body", "wide", "page" or "screen"
    pub block_width: Option<String>,
    /// `true` wraps each `##` heading's run of the page in a `<section>`
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub sections: Option<bool>,
    /// Where the title block goes: "after-picture" puts it under the body's leading picture, "beside-picture" next to it
    pub title_block: Option<String>,
    /// `none` draws the page without the site's header, nav island and footer
    pub chrome: Option<String>,
    /// `false` removes the reader's text-size control from a dated page; unset or `true` keeps it
    #[serde(default, deserialize_with = "deserialize_bool_lenient")]
    pub reader_controls: Option<bool>,
    /// On a folder's home page: the accent colour (`#rgb` or `#rrggbb`) of the
    /// folder's section. Validated and inherited by `build::scan::section_color`.
    #[serde(default, deserialize_with = "deserialize_string_lenient")]
    pub color: Option<String>,
    /// Template layout override: "page" or "article"
    pub layout: Option<String>,
    /// URL of item being reviewed (activates review feature for this page)
    pub review_of: Option<String>,
    /// Author's rating of the reviewed item (1-5)
    pub rating: Option<u8>,
    /// Named slot this page injects into (e.g. `footer-left`).
    /// Validation against the recognized slot vocabulary happens at consumer
    /// time in the build pipeline, so authors get a deferred warning rather
    /// than a hard parse error.
    pub slot: Option<String>,
}

impl FrontMatter {
    /// The page's `nav_label`, trimmed; a blank one names nothing.
    pub fn nav_label_text(&self) -> Option<String> {
        self.nav_label.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string)
    }

    /// Whether the page's nav-bar link is drawn as a button (`nav_cta: true`).
    pub fn draws_nav_cta(&self) -> bool {
        self.nav_cta == Some(true)
    }

    /// One-time normalization after deserialize: consume legacy
    /// `series: [list]` (SeriesField::Ordered) into `sort: List + series: Flag(true)`.
    /// Idempotent. If `sort:` is already set explicitly, only the `series` field
    /// flips to Flag(true) (preserving the chrome-implied semantics).
    pub fn normalize(&mut self) {
        if let Some(SeriesField::Ordered(items)) = &self.series {
            if self.sort.is_none() {
                self.sort = Some(crate::sort::SortField::List(items.clone()));
            }
            self.series = Some(SeriesField::Flag(true));
        }
    }
}

/// One dropped field, for build advisories and (later) chip diagnostics.
///
/// Only `Dropped` outcomes exist today — a field whose value couldn't satisfy
/// its typed field and was removed so its neighbours survive. Severity tiers
/// (coerced/lossy) wait for their first real consumer
/// (the chip UI), per the "consumer before it ships" rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldWarning {
    /// Frontmatter key that was dropped.
    pub key: String,
    /// Author-facing message (the serde error that rejected the value).
    pub message: String,
}

/// Project the canonical parsed frontmatter map into the typed `FrontMatter`.
///
/// The single typed projection shared by the build (publish) and, later, the
/// editor. `serde_yaml::from_value` reuses every `#[derive(Deserialize)]` +
/// `deserialize_with` on `FrontMatter` — no per-field code — and serde_yaml
/// coerces YAML scalars, so a numeric uid/title becomes a string here.
///
/// Resilience: if a value genuinely cannot satisfy its typed field
/// (e.g. `weight: high`, or an `analytics` object missing its required `url`),
/// that ONE field is dropped and every good neighbour survives. Offending
/// fields are found by deserializing each field in ISOLATION — this is
/// serde-driven, not schema-driven, so it also covers `skip_schema` fields and
/// custom-deserializer fields the validation engine can't see (the gap that an
/// earlier schema-driven attempt missed). Pure; no I/O.
pub fn project_typed(values: &serde_yaml::Mapping) -> (FrontMatter, Vec<FieldWarning>) {
    let mut values = std::borrow::Cow::Borrowed(values);
    let (order, mut order_warnings) = if values.contains_key("order") || values.contains_key("weight") {
        take_order(values.to_mut())
    } else {
        (None, Vec::new())
    };
    let (mut fm, mut warnings) = project_fields(&values);
    fm.order = order;
    warnings.append(&mut order_warnings);
    if let Some(children) = values.get("children") {
        let norm = crate::frontmatter_union::normalize_children(children);
        fm.children = Some(norm.children);
        fm.children_source = norm.source;
    }
    (fm, warnings)
}

/// The place an `order:` or `weight:` value gives a page: a whole number,
/// written bare or quoted.
pub fn order_place(v: &serde_yaml::Value) -> Option<i32> {
    match v {
        serde_yaml::Value::String(s) => s.trim().parse().ok(),
        _ => v.as_i64().and_then(|n| i32::try_from(n).ok()),
    }
}

/// Whether an `order:` value is the older spelling of `sort:`: a list of
/// pages, or the name of a sort axis.
pub fn order_as_sort(v: &serde_yaml::Value) -> bool {
    match v {
        serde_yaml::Value::Sequence(_) => true,
        serde_yaml::Value::String(s) => crate::sort::SortAxis::named(s.trim()).is_some(),
        _ => false,
    }
}

/// Take `order:` and its older spelling `weight:` out of `values`, returning
/// the page's place. An integer `order:` is the place; an `order:` list or axis
/// name is the older spelling of `sort:` and moves there. Where a page sets
/// both, `order:` wins over `weight:`, and an explicit `sort:` over an `order:` list.
pub fn take_order(values: &mut serde_yaml::Mapping) -> (Option<i32>, Vec<FieldWarning>) {
    use serde_yaml::Value;
    let mut warnings = Vec::new();
    let mut warn = |key: &str, message: String| warnings.push(FieldWarning { key: key.to_string(), message });
    let mut order = None;
    if let Some(v) = values.remove("order") {
        match v {
            _ if order_place(&v).is_some() => order = order_place(&v),
            _ if order_as_sort(&v) && !values.contains_key("sort") => {
                values.insert(Value::String("sort".into()), v);
            }
            _ if order_as_sort(&v) => warn("order", "'order' as a list was ignored because 'sort' is set".into()),
            // Anything else is neither a place nor a sort, which the schema check names.
            _ => {}
        }
    }
    if let Some(v) = values.remove("weight") {
        match (order_place(&v), order) {
            (Some(_), Some(_)) => warn("weight", "'weight' was ignored because 'order' is set; delete it".into()),
            (Some(n), None) => order = Some(n),
            (None, _) => warn("weight", "'weight' must be a whole number; this value was ignored".into()),
        }
    }
    (order, warnings)
}

fn project_fields(values: &serde_yaml::Mapping) -> (FrontMatter, Vec<FieldWarning>) {
    // Happy path: serde_yaml coerces scalars (numeric uid/title → string) and
    // ignores unknown fields, so all coercible inputs succeed with no warnings.
    if let Ok(fm) = serde_yaml::from_value::<FrontMatter>(serde_yaml::Value::Mapping(values.clone())) {
        return (fm, Vec::new());
    }
    // One or more fields can't satisfy the typed schema. Identify them by
    // deserializing each field in ISOLATION: `FrontMatter` fields are
    // independent `Option`s with no required cross-field state, so a field that
    // fails on its own is exactly a field that poisons the whole struct. Drop
    // those, keep the rest. Unknown fields are ignored by `from_value` and so
    // never appear here.
    let mut sanitized = values.clone();
    let mut warnings: Vec<FieldWarning> = Vec::new();
    for (k, v) in values.iter() {
        let Some(key) = k.as_str() else { continue };
        let mut single = serde_yaml::Mapping::new();
        single.insert(k.clone(), v.clone());
        if let Err(e) = serde_yaml::from_value::<FrontMatter>(serde_yaml::Value::Mapping(single)) {
            sanitized.remove(k);
            warnings.push(FieldWarning {
                key: key.to_string(),
                message: format!("{key}: {e}"),
            });
        }
    }
    // With every poisoning field removed, the re-projection succeeds. The
    // defensive `unwrap_or_default` covers only the theoretical residual case
    // of a cross-field interaction (none exist in `FrontMatter` today).
    let fm = serde_yaml::from_value::<FrontMatter>(serde_yaml::Value::Mapping(sanitized))
        .unwrap_or_default();
    (fm, warnings)
}

/// Deserialize a credit-row union (`byline`, `colophon`): one string, or a
/// list of strings.
///
/// Hand-rolled rather than `#[serde(untagged)]`. An untagged enum reports
/// every mismatch as "data did not match any variant of untagged enum" — a
/// message that names neither the field nor what was wrong, and which
/// `project_typed`'s per-field isolation would then hand to the author
/// verbatim. Going through [`crate::frontmatter_union::normalize_credit_rows`]
/// gives the author "byline: expected a string or a list of strings, found a
/// number" AND keeps one definition of what the shapes mean, shared with the
/// editor.
///
/// An empty result (`byline: ""`, `byline: []`, blank lines only) is `None`:
/// nothing to display is the same as absent, and no empty row is emitted.
pub fn deserialize_credit_rows<'de, D>(deserializer: D) -> Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;
    let value = Value::deserialize(deserializer)?;
    let rows = crate::frontmatter_union::normalize_credit_rows(&value).map_err(D::Error::custom)?;
    Ok(if rows.is_empty() { None } else { Some(rows) })
}

/// Deserialize the `author` union: one name string, or a list of names.
/// Same hand-rolled-over-untagged rationale as [`deserialize_credit_rows`];
/// the shape rules live in [`crate::frontmatter_union::normalize_name_list`].
pub fn deserialize_name_list<'de, D>(deserializer: D) -> Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;
    let value = Value::deserialize(deserializer)?;
    let names = crate::frontmatter_union::normalize_name_list(&value).map_err(D::Error::custom)?;
    Ok(if names.is_empty() { None } else { Some(names) })
}

/// Deserialize a term-claim union (`author_page`, `tag_page`): `true`, or the
/// claimed name as a string. Shape rules live in
/// [`crate::frontmatter_union::normalize_term_claim`].
pub fn deserialize_term_claim<'de, D>(
    deserializer: D,
) -> Result<Option<crate::terms::TermClaim>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;
    let value = Value::deserialize(deserializer)?;
    crate::frontmatter_union::normalize_term_claim(&value).map_err(D::Error::custom)
}

/// Serialize a term claim back to its authored form: `UseTitle` → `true`,
/// `Name(s)` → the string.
pub fn serialize_term_claim<S>(
    v: &Option<crate::terms::TermClaim>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use crate::terms::TermClaim;
    use serde::Serialize;
    match v {
        Some(TermClaim::UseTitle) => true.serialize(serializer),
        Some(TermClaim::Name(n)) => n.serialize(serializer),
        None => serializer.serialize_none(),
    }
}

/// Serialize `author` back to its dominant authored form: exactly one name
/// emits a plain string (`author: 林小滿`), several emit a list. Keeps the
/// single-author round-trip byte-shape stable for every existing file.
pub fn serialize_name_list<S>(v: &Option<Vec<String>>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::Serialize;
    match v.as_deref() {
        Some([one]) => one.serialize(serializer),
        other => other.serialize(serializer),
    }
}

/// A page's `breadcrumb:` value. `On` and `Off` are the old bool; `Label`
/// (home page only) replaces the header trail with a parent-section link above
/// each page's title, and on any other page it means `On`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum BreadcrumbSetting {
    On,
    Off,
    Label,
}

impl<'de> Deserialize<'de> for BreadcrumbSetting {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        deserialize_breadcrumb_setting(deserializer)?
            .ok_or_else(|| D::Error::custom("expected true, false or label"))
    }
}

impl Serialize for BreadcrumbSetting {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            BreadcrumbSetting::On => serializer.serialize_bool(true),
            BreadcrumbSetting::Off => serializer.serialize_bool(false),
            BreadcrumbSetting::Label => serializer.serialize_str("label"),
        }
    }
}

/// Shared visitor behind the lenient field deserializers. A missing or null
/// value is `None`; a bool, string or number goes through the matching
/// converter, and a number with no converter is a type error naming `expecting`.
struct Lenient<T> {
    expecting: &'static str,
    from_bool: fn(bool) -> T,
    from_str: fn(&str) -> Result<T, String>,
    from_number: Option<fn(String) -> T>,
}

impl<T> Lenient<T> {
    fn number<E: serde::de::Error>(&self, unexpected: serde::de::Unexpected, text: String) -> Result<Option<T>, E> {
        match self.from_number {
            Some(convert) => Ok(Some(convert(text))),
            None => Err(E::invalid_type(unexpected, &self.expecting)),
        }
    }
}

impl<'de, T> serde::de::Visitor<'de> for Lenient<T> {
    type Value = Option<T>;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(self.expecting) }
    fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> { Ok(Some((self.from_bool)(v))) }
    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
        (self.from_str)(v).map(Some).map_err(E::custom)
    }
    fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
        self.number(serde::de::Unexpected::Signed(v), v.to_string())
    }
    fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
        self.number(serde::de::Unexpected::Unsigned(v), v.to_string())
    }
    fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
        self.number(serde::de::Unexpected::Float(v), v.to_string())
    }
    fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> { Ok(None) }
    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> { Ok(None) }
}

/// Deserialize `breadcrumb:` from a bool, the string "true"/"false", or "label".
/// Any other string is a per-field error, which `project_typed` reports as a
/// build warning naming the file and the allowed values.
pub fn deserialize_breadcrumb_setting<'de, D>(deserializer: D) -> Result<Option<BreadcrumbSetting>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    deserializer.deserialize_any(Lenient {
        expecting: "true, false or label",
        from_bool: |v| if v { BreadcrumbSetting::On } else { BreadcrumbSetting::Off },
        from_str: |v| match v {
            "true" => Ok(BreadcrumbSetting::On),
            "false" => Ok(BreadcrumbSetting::Off),
            "label" => Ok(BreadcrumbSetting::Label),
            _ => Err(format!("\"{v}\" is not valid; use true, false or label")),
        },
        from_number: None,
    })
}

/// Deserialize a bool that may be a YAML string ("true"/"false") or a native bool.
/// Returns None for missing values, Some(bool) for valid values, errors for invalid strings.
pub fn deserialize_bool_lenient<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    deserializer.deserialize_any(Lenient {
        expecting: "a boolean or string \"true\"/\"false\"",
        from_bool: |v| v,
        from_str: |v| match v {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(format!("invalid bool string: {v}")),
        },
        from_number: None,
    })
}

/// Lenient deserializer for the `children` union field.
///
/// Accepts `bool` OR a string. A bool passes through; a string is resolved via
/// the SHARED `crate::frontmatter_union::normalize_children` so the build
/// pipeline and the editor agree byte-for-byte on what a value means. A field
/// deserializer cannot write the sibling `children_source`, so
/// [`project_typed`] does.
pub fn deserialize_children_lenient<'de, D>(
    deserializer: D,
) -> Result<Option<bool>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    deserializer.deserialize_any(Lenient {
        expecting: "a boolean or a wikilink/path string",
        from_bool: |v| v,
        from_str: |v| Ok(crate::frontmatter_union::normalize_children(&serde_yaml::Value::String(v.to_string())).children),
        from_number: None,
    })
}

/// Lenient deserializer for string fields YAML may have implicitly typed as a
/// non-string scalar. `uid: 20304050` -> integer, `uid: 753659e7` -> float,
/// `title: 2024` -> integer. serde struct deserialize is atomic, so without this
/// one such field fails the WHOLE `FrontMatter` (and the pipeline blanks every
/// field). Stringify int/float/bool scalars so a numeric value can't poison its
/// neighbors. Integer round-trips exactly; a float token is lossy (YAML already
/// collapsed it to f64) — accepted because losing the whole block is worse.
pub fn deserialize_string_lenient<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    deserializer.deserialize_any(Lenient {
        expecting: "a string, or a number/bool YAML coerced from one",
        from_bool: |v| v.to_string(),
        from_str: |v| Ok(v.to_string()),
        from_number: Some(|text| text),
    })
}

/// Whether `cover:` says the page has no listing picture, not even its first one.
pub fn cover_opted_out(cover: Option<&str>) -> bool {
    cover.is_some_and(|c| c.trim() == "false")
}

/// Extract a meaningful name from a frontmatter reference that may be either
/// a wikilink (`[[Departure]]`), a resolved path (`travel/departure.md`),
/// or a plain name (`Departure`).
///
/// **Note:** Wikilink resolution is centralized in `crates/moss-core/src/resolve/`.
/// Frontmatter values like sidebar, cover, and series are already resolved paths
/// by the time they reach this module. Do not add wikilink handling here.
///
/// After `resolve_frontmatter_wikilinks`, series/sidebar entries are resolved
/// to file paths.  This helper extracts a name for matching against
/// `ParsedDocument::clean_stem` or folder slugs.
///
/// For folder notes (`index.md`), returns the parent folder name since
/// the meaningful identifier is the folder, not "index".
///
/// Examples:
///   - `"[[Departure]]"` → `"Departure"` (wikilink fallback)
///   - `"travel/departure.md"` → `"departure"` (path → filename stem)
///   - `"blog/index.md"` → `"blog"` (folder note → folder name)
///   - `"news.md"` → `"news"` (root file → stem)
///   - `"Departure"` → `"Departure"` (plain name, pass-through)
#[allow(clippy::string_slice)] // char-aligned: ASCII quote chars (single-byte) + len >= 2 guard prevents [1..0] panic
pub fn frontmatter_ref_to_stem(s: &str) -> String {
    let trimmed = s.trim();

    // Strip optional surrounding quotes (simplified frontmatter preserves them)
    let unquoted = if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };

    // Safety fallback: handle wikilink brackets for direct callers that
    // bypass the resolve phase (e.g. direct process_markdown_file calls).
    #[allow(clippy::string_slice)] // char-aligned: starts_with/ends_with already verified ASCII bracket chars (single-byte)
    let cleaned = if unquoted.starts_with("[[") && unquoted.ends_with("]]") {
        let inner = &unquoted[2..unquoted.len() - 2];
        // Strip leading / (Obsidian root-relative paths)
        inner.trim_start_matches('/')
    } else {
        unquoted
    };

    // If the result looks like a file path (has / or .md extension),
    // extract the meaningful name.
    if cleaned.contains('/') || crate::source_edit::policy::is_page_path(std::path::Path::new(cleaned)) {
        #[allow(clippy::unwrap_used)] // rsplit always has at least one element
        let filename = cleaned.rsplit('/').next().unwrap_or(cleaned);
        #[allow(clippy::string_slice)] // byte index from rfind is char-aligned (ASCII dot)
        let stem = match filename.rfind('.') {
            Some(pos) if pos > 0 => &filename[..pos],
            _ => filename,
        };
        // For folder notes (index.md), use the parent folder name
        if stem == "index" {
            let parent = cleaned.rsplit('/').nth(1);
            match parent {
                Some(folder) => folder.to_string(),
                None => stem.to_string(),
            }
        } else {
            stem.to_string()
        }
    } else {
        cleaned.to_string()
    }
}

/// Translate the deprecated `sidebar:` field into the unified `children` family.
///
/// Fires when `sidebar:` is set AND there is no positive `children:` intent
/// (children unset, or `false`). Sets `children_source`, `children = true`,
/// `children_in = "sidebar"`, and the `_from_sidebar_alias` provenance flag
/// so the sidebar callsite can apply the legacy default-3 limit on cross-ref.
///
/// If `children:` is `true` or a wikilink, the alias yields and `sidebar:` is
/// ignored — explicit children intent wins.
pub fn apply_sidebar_alias(fm: &mut FrontMatter) -> Option<SidebarAlias> {
    let sidebar_ref = fm.sidebar.clone()?;
    let has_positive_children_intent =
        fm.children_source.is_some() || matches!(fm.children, Some(true));

    if has_positive_children_intent {
        return Some(SidebarAlias::Ignored(
            "`sidebar:` ignored because `children:` is set; remove `sidebar:` and use `children_in: sidebar`"
                .to_string(),
        ));
    }
    fm.children = Some(true);
    fm.children_source = Some(sidebar_ref.clone());
    fm.children_in = Some("sidebar".to_string());
    fm._from_sidebar_alias = Some(true);
    let r = crate::contract::retired::row(crate::contract::retired::RetiredKind::FrontMatter, "sidebar");
    Some(SidebarAlias::Applied(format!(
        "`sidebar:` was replaced {}. The current spelling is `{}: {sidebar_ref}` with `children_in: sidebar`.",
        r.when(),
        r.renamed_to()
    )))
}

/// What [`apply_sidebar_alias`] tells the build log.
#[derive(Debug, PartialEq, Eq)]
pub enum SidebarAlias {
    /// The alias took effect: a note, not a problem, since the page renders.
    Applied(String),
    /// `sidebar:` lost to an explicit `children:`: a problem, since it did nothing.
    Ignored(String),
}

/// Whether content opens with simplified frontmatter (no leading `---`) — the
/// one splitter's answer ([`crate::frontmatter::frontmatter_span`]), never a
/// second scan.
pub fn is_simplified_frontmatter(content: &str) -> bool {
    simplified_fields(content).is_some()
}

/// The simplified field text and the body, or `None` in any other dialect. Every
/// simplified reader in this module reads it, so none can disagree about where
/// the frontmatter ends.
fn simplified_fields(content: &str) -> Option<(&str, &str)> {
    let span = crate::frontmatter::frontmatter_span(content)?;
    if span.kind != crate::frontmatter::FrontmatterKind::Simplified {
        return None;
    }
    // Char-aligned: `fields` and `body` are line-boundary offsets from
    // `frontmatter_span`, which splits on the ASCII `\n`.
    #[allow(clippy::string_slice)]
    Some((&content[span.fields], &content[span.body..]))
}

/// One line of simplified frontmatter: blank, a known bare flag, or `key: value`.
/// Prose, headings, list items, HTML and fence markers all fail it — which is
/// the point: they mark where the body starts.
///
/// The halves are deliberately asymmetric. An unknown **key** is tolerated;
/// the parser ignores keys it doesn't know and sites carry custom ones. An
/// unknown **bare word** is not: `Introduction\n---` is CommonMark for an
/// `<h2>`, ordinary in an Obsidian vault, and accepting it would let uid
/// stamping rewrite that heading on disk. Strictness costs nothing here — a
/// bare word outside [`SIMPLIFIED_BARE_FLAGS`] never meant anything anyway.
///
/// The colon must be followed by a space or end the line — YAML's own rule for
/// what makes a line a mapping rather than a plain string. Without it a bare
/// link, `https://example.com`, reads as the field `https` and the setext `---`
/// underneath it reads as the delimiter, so uid stamping splices `uid:` between
/// an author's link and its own heading underline. The same rule covers
/// `mailto:`, `tel:` and every other scheme for free.
pub(crate) fn is_frontmatter_field_line(trimmed: &str) -> bool {
    match trimmed.split_once(':') {
        None => trimmed.is_empty() || SIMPLIFIED_BARE_FLAGS.contains(&trimmed),
        // Only the key is judged; the value is unconstrained. Lowercase initial
        // because every `BUILTIN_FIELDS` entry has one, and it is what tells
        // `url: x` apart from a sentence like `Note: x`.
        Some((key, value)) => {
            let key = key.trim_end();
            (value.is_empty() || value.starts_with([' ', '\t']))
                && key.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        }
    }
}

/// Keys that may be written bare, as `nav` rather than `nav: true`. Must stay in
/// step with the bare-flag arm of [`parse_simplified_frontmatter`];
/// `every_bare_flag_is_recognised_by_the_parser` fails if it drifts.
pub(crate) const SIMPLIFIED_BARE_FLAGS: [&str; 10] = [
    "nav", "home", "draft", "listed", "partial", "breadcrumb", "footer", "comments", "children", "members",
];

/// The field names a simplified frontmatter block declares, in source order.
///
/// [`parse_simplified_frontmatter`] drops every name it doesn't recognize —
/// exactly what a caller wanting to say something *about* an unrecognized name
/// needs back. Same delimiter call and same `key: value` / bare-flag shapes as
/// that parser, so the two cannot disagree about what counts as a field. Path-
/// free by moss-core's no-I/O rule; the caller owns the path and the decision
/// to warn (`foreign_frontmatter_warnings` in `build/markdown/pipeline.rs`).
pub fn simplified_frontmatter_keys(content: &str) -> Vec<String> {
    simplified_field_pairs(content).into_iter().map(|(key, _)| key.to_string()).collect()
}

/// Every simplified field as `(key, value)`, in source order; `None` marks a
/// bare flag. Both are slices of `content`, so a caller can locate them. The one owner of "which lines are fields and what are their keys",
/// shared by [`simplified_frontmatter_keys`] and
/// [`crate::frontmatter::frontmatter_map`]. What a VALUE means is deliberately
/// NOT settled here — this hands back raw text, and the typed parser below
/// applies the per-field coercions (comma lists, wikilink refs) it has no schema for.
pub(crate) fn simplified_field_pairs(content: &str) -> Vec<(&str, Option<&str>)> {
    let Some((fields, _body)) = simplified_fields(content) else {
        return Vec::new();
    };
    fields
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            match trimmed.split_once(':') {
                Some((key, value)) => Some((key.trim(), Some(value.trim()))),
                None => Some((trimmed, None)),
            }
        })
        .collect()
}

/// Parse simplified frontmatter format into FrontMatter struct.
/// Format:
/// - Boolean flags: just the word (e.g., `nav` → nav: true)
/// - Key-value: `key: value`
/// - Comma lists: `key: a, b, c`
pub fn parse_simplified_frontmatter(content: &str) -> (FrontMatter, String) {
    let mut frontmatter = FrontMatter::default();
    // WHERE the frontmatter ends is `frontmatter_span`'s call — the same one the
    // caller's `is_simplified_frontmatter` gate made. Re-deriving it here asked a
    // different question, and the two drifted.
    let Some((fields, body)) = simplified_fields(content) else {
        return (frontmatter, content.to_string());
    };

    let mut ordering = serde_yaml::Mapping::new();
    for line in fields.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Parse the line
        if let Some(colon_pos) = trimmed.find(':') {
            // Key-value pair
            #[allow(clippy::string_slice)] // byte index from find(':') is char-aligned (ASCII colon)
            let key = trimmed[..colon_pos].trim();
            #[allow(clippy::string_slice)] // byte index from find(':') + 1 is char-aligned (ASCII colon is single-byte)
            let value = trimmed[colon_pos + 1..].trim();

            match key {
                "members" => {
                    let value = serde_yaml::from_str(value).unwrap_or(serde_yaml::Value::Null);
                    frontmatter.members = Some(crate::frontmatter::members::Members::from_value(&value));
                }
                "title" => frontmatter.title = Some(value.to_string()),
                "date" => frontmatter.date = Some(value.to_string()),
                "start" => frontmatter.start = Some(value.to_string()),
                "end" => frontmatter.end = Some(value.to_string()),
                "timezone" => frontmatter.timezone = Some(value.to_string()),
                "status" => frontmatter.status = Some(value.to_string()),
                "tickets" => frontmatter.tickets = Some(value.to_string()),
                "online" => frontmatter.online = Some(value.to_string()),
                "order" | "weight" => _ = ordering.insert(key.into(), serde_yaml::from_str(value).unwrap_or(serde_yaml::Value::Null)),
                "url" => frontmatter.url = Some(value.to_string()),
                "cover" => frontmatter.cover = Some(value.to_string()),
                // D1: children is boolean — "true" → Some(true), "false" → Some(false)
                // D5: `list` alias removed (breaking change)
                "children" => {
                    match value {
                        "true" | "" => frontmatter.children = Some(true),
                        "false" => frontmatter.children = Some(false),
                        v if v.starts_with("[[") && v.ends_with("]]") => {
                            // Wikilink reference: render children from the target folder
                            frontmatter.children = Some(true);
                            frontmatter.children_source = Some(v.to_string());
                        }
                        _ => {
                            eprintln!("Warning: children: \"{}\" is not valid. Use true, false, or \"[[Folder]]\".", value);
                        }
                    }
                }
                "sidebar" => frontmatter.sidebar = Some(value.to_string()),
                "children_style" => frontmatter.children_style = Some(value.to_string()),
                "children_group" => frontmatter.children_group = Some(value.to_string()),
                "children_depth" => frontmatter.children_depth = Some(value.to_string()),
                "children_listed" => match value {
                    "here" | "everywhere" => frontmatter.children_listed = Some(value.to_string()),
                    _ => eprintln!(
                        "Warning: children_listed: \"{}\" is not valid. Use \"here\" or \"everywhere\".",
                        value
                    ),
                },
                "children_in" => match value {
                    "body" | "sidebar" => frontmatter.children_in = Some(value.to_string()),
                    _ => eprintln!(
                        "Warning: children_in: \"{}\" is not valid. Use \"body\" or \"sidebar\".",
                        value
                    ),
                },
                "children_limit" => frontmatter.children_limit = value.parse().ok(),
                "children_more" => frontmatter.children_more = Some(value.to_string()),
                "children_count" => {
                    use crate::frontmatter_union::ChildrenCount;
                    let unquoted = value.trim_matches(|c| c == '\'' || c == '"');
                    frontmatter.children_count = match unquoted {
                        "true" => None,
                        "false" => Some(ChildrenCount(String::new())),
                        text => Some(ChildrenCount(text.to_string())),
                    };
                }
                "children_covers" => match value {
                    "only" => frontmatter.children_covers = Some(value.to_string()),
                    _ => eprintln!(
                        "Warning: children_covers: \"{}\" is not valid. Use \"only\".",
                        value
                    ),
                },
                "children_when" => match value {
                    "past" | "upcoming" => frontmatter.children_when = Some(value.to_string()),
                    _ => eprintln!(
                        "Warning: children_when: \"{}\" is not valid. Use \"past\" or \"upcoming\".",
                        value
                    ),
                },
                "children_pictures" => frontmatter.children_pictures = value.parse().ok(),
                "children_motion" => match value {
                    "marquee" => frontmatter.children_motion = Some(value.to_string()),
                    _ => eprintln!("Warning: children_motion: \"{value}\" is not valid. Use \"marquee\"."),
                },
                "description" => frontmatter.description = Some(value.to_string()),
                "nav_label" => frontmatter.nav_label = Some(value.to_string()),
                "lang" => frontmatter.lang = Some(value.to_string()),
                "translationKey" | "translation_key" => {
                    frontmatter.translation_key = Some(value.to_string())
                }
                "also" | "also_in" => {
                    let items: Vec<String> = value
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !items.is_empty() {
                        frontmatter.also_in = Some(items);
                    }
                }
                "inferred" => {
                    let items: Vec<String> = value
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !items.is_empty() {
                        frontmatter.inferred = Some(items);
                    }
                }
                "tags" => {
                    let items: Vec<String> = value
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    if !items.is_empty() {
                        frontmatter.tags = Some(items);
                    }
                }
                // Handle boolean with explicit value. Strip quotes first: authors
                // copying YAML habits into simplified frontmatter (`nav: 'true'`)
                // would otherwise compare "'true'" != "true" and silently land on
                // `false` — a worse variant of that failure mode (miscoercion, not just drop).
                "breadcrumb" => {
                    let unquoted = value.trim_matches(|c| c == '\'' || c == '"');
                    frontmatter.breadcrumb = match unquoted {
                        "true" | "" => Some(BreadcrumbSetting::On),
                        "false" => Some(BreadcrumbSetting::Off),
                        "label" => Some(BreadcrumbSetting::Label),
                        _ => {
                            eprintln!(
                                "Warning: {}: \"{}\" is not valid. Use true, false or label.",
                                key, value
                            );
                            None
                        }
                    };
                }
                "nav" | "nav_cta" | "home" | "draft" | "listed" | "search_engines" | "partial" | "footer" | "comments" => {
                    let unquoted = value.trim_matches(|c| c == '\'' || c == '"');
                    // Anything other than "true"/"false" is a likely typo (e.g.
                    // "yes", "Ture"); warn rather than silently defaulting to
                    // false — the same failure mode in this hand-rolled
                    // parser, mirroring the "children"/"children_in" warnings above.
                    let flag = match unquoted {
                        "true" | "" => Some(true),
                        "false" => Some(false),
                        _ => {
                            eprintln!(
                                "Warning: {}: \"{}\" is not valid. Use true or false.",
                                key, value
                            );
                            None
                        }
                    };
                    match key {
                        "nav" => frontmatter.nav = flag,
                        "nav_cta" => frontmatter.nav_cta = flag,
                        "home" => frontmatter.home = flag,
                        "draft" => frontmatter.draft = flag,
                        "listed" => frontmatter.listed = flag,
                        "search_engines" => frontmatter.search_engines = flag,
                        "partial" => frontmatter.partial = flag,
                        "footer" => frontmatter.footer = flag,
                        "comments" => frontmatter.comments = flag,
                        _ => unreachable!(),
                    }
                }
                "slot" => {
                    if !value.is_empty() {
                        // Validation against known slot names happens at
                        // consumer time in `build::footer::collect_footer_slots_by_language`,
                        // so authors get a deferred warning rather than a
                        // hard parse error.
                        frontmatter.slot = Some(value.to_string());
                    }
                }
                // Unknown key, ignore. Deliberately silent HERE: this parser runs
                // ~5x per file (uid stamping, scanning, editor chips) and never
                // sees the path, so a warning from it repeats and names no file.
                // pipeline.rs raises it once, with the path, over
                // `simplified_frontmatter_keys`.
                _ => {}
            }
        } else {
            // Boolean flag (just the word)
            match trimmed {
                "members" => frontmatter.members = Some(crate::frontmatter::members::Members::Subscribers),
                "nav" => frontmatter.nav = Some(true),
                "home" => frontmatter.home = Some(true),
                "draft" => frontmatter.draft = Some(true),
                "listed" => frontmatter.listed = Some(true),
                "breadcrumb" => frontmatter.breadcrumb = Some(BreadcrumbSetting::On),
                "partial" => frontmatter.partial = Some(true),
                "footer" => frontmatter.footer = Some(true),
                "comments" => frontmatter.comments = Some(true),
                "children" => frontmatter.children = Some(true),
                _ => {} // Unknown flag, ignore
            }
        }
    }
    let (order, _) = take_order(&mut ordering);
    frontmatter.order = order;
    if let Some(sort) = ordering.get("sort").filter(|_| frontmatter.sort.is_none()) {
        frontmatter.sort = serde_yaml::from_value(sort.clone()).ok();
    }

    (frontmatter, body.to_string())
}

/// Compute the output URL path for a source file.
/// This is the single source of truth for file-tree → page-tree mapping.
///
/// All directory segments and the file basename go through [`crate::slug::generate_slug`],
/// so URLs are always lowercase kebab-case regardless of how the source files
/// and folders are cased on disk.
///
/// # Arguments
/// * `file_path` - Relative path from site root (e.g., "posts/hello.md")
/// * `is_index_file` - Whether this file is the index/home file for its folder
/// * `frontmatter_url` - Optional `url` override from frontmatter
/// * `clean_stem` - Language-suffix-stripped filename stem (e.g., "hello" from "hello.zh.md")
pub fn compute_url_path(
    file_path: &str,
    is_index_file: bool,
    frontmatter_url: Option<&str>,
    clean_stem: &str,
) -> String {
    use std::path::Path;
    use crate::slug::{generate_slug, slugify_path_segments, slugify_url_override};

    if is_index_file {
        let parent_path = Path::new(file_path)
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("");
        if parent_path.is_empty() {
            "index.html".to_string()
        } else if let Some(custom_url) = frontmatter_url {
            // url override replaces the last segment of the parent path
            let grandparent = Path::new(parent_path)
                .parent()
                .and_then(|p| p.to_str())
                .unwrap_or("");
            let slug = slugify_url_override(custom_url);
            if grandparent.is_empty() {
                format!("{}/index.html", slug)
            } else {
                format!("{}/{}/index.html", slugify_path_segments(grandparent), slug)
            }
        } else {
            format!("{}/index.html", slugify_path_segments(parent_path))
        }
    } else {
        // Check for frontmatter url override first
        let slug = if let Some(custom_url) = frontmatter_url {
            slugify_url_override(custom_url)
        } else {
            // Use clean stem (language suffix stripped)
            generate_slug(clean_stem)
        };

        // Preserve directory structure, output as slug/index.html (pretty URL)
        let parent_path = Path::new(file_path)
            .parent()
            .and_then(|p| p.to_str())
            .unwrap_or("");

        if parent_path.is_empty() {
            format!("{}/index.html", slug)
        } else {
            format!("{}/{}/index.html", slugify_path_segments(parent_path), slug)
        }
    }
}

#[cfg(test)]
mod project_typed_tests {
    use super::*;

    fn map_of(pairs: &[(&str, serde_yaml::Value)]) -> serde_yaml::Mapping {
        let mut m = serde_yaml::Mapping::new();
        for (k, v) in pairs {
            m.insert(serde_yaml::Value::String((*k).to_string()), v.clone());
        }
        m
    }

    #[test]
    fn a_year_alone_is_a_valid_date_though_yaml_reads_it_as_an_integer() {
        let fm: FrontMatter = serde_yaml::from_str("title: Kept\ndate: 2018\nstart: 2019\n").expect("parse");
        assert_eq!(fm.date.as_deref(), Some("2018"));
        assert_eq!(fm.start.as_deref(), Some("2019"));
        assert_eq!(fm.title.as_deref(), Some("Kept"));
    }

    #[test]
    fn project_typed_clean_map_no_warnings() {
        use serde_yaml::Value;
        let m = map_of(&[
            ("title", Value::String("Hello".into())),
            ("date", Value::String("2025-05-28".into())),
        ]);
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.title.as_deref(), Some("Hello"));
        assert_eq!(fm.date.as_deref(), Some("2025-05-28"));
        assert!(warnings.is_empty(), "clean frontmatter yields no warnings");
    }

    #[test]
    fn project_typed_children_count_forms() {
        use crate::frontmatter_union::ChildrenCount;
        use serde_yaml::Value;
        let (fm, w) = project_typed(&map_of(&[("children_count", Value::Bool(false))]));
        assert_eq!(fm.children_count, Some(ChildrenCount(String::new())));
        assert!(w.is_empty());
        let (fm, w) = project_typed(&map_of(&[("children_count", Value::String("{n} x".into()))]));
        assert_eq!(fm.children_count, Some(ChildrenCount("{n} x".into())));
        assert!(w.is_empty());
    }

    #[test]
    fn project_typed_children_count_of_another_type_warns_and_is_ignored() {
        use serde_yaml::Value;
        let m = map_of(&[
            ("title", Value::String("T".into())),
            ("children_count", Value::Number(serde_yaml::Number::from(3u64))),
        ]);
        let (fm, w) = project_typed(&m);
        assert_eq!(fm.children_count, None);
        assert_eq!(fm.title.as_deref(), Some("T"));
        assert_eq!(w.len(), 1, "{w:?}");
        assert_eq!(w[0].key, "children_count");
    }

    #[test]
    fn simplified_children_count() {
        use crate::frontmatter_union::ChildrenCount;
        let parse = |v: &str| parse_simplified_frontmatter(&format!("children_count: {v}\n---\nbody")).0.children_count;
        assert_eq!(parse("false"), Some(ChildrenCount(String::new())));
        assert_eq!(parse("\"{n} productions\""), Some(ChildrenCount("{n} productions".into())));
    }

    #[test]
    fn project_typed_numeric_uid_coerces() {
        use serde_yaml::Value;
        // The canonical parse produced a YAML integer for uid (the real-world bug).
        let m = map_of(&[
            ("title", Value::String("Paper".into())),
            ("uid", Value::Number(serde_yaml::Number::from(20304050u64))),
        ]);
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.uid.as_deref(), Some("20304050"));
        assert_eq!(fm.title.as_deref(), Some("Paper"));
        assert!(warnings.is_empty());
    }

    #[test]
    fn project_typed_ignores_unknown_fields() {
        use serde_yaml::Value;
        let m = map_of(&[
            ("title", Value::String("T".into())),
            ("syndicated", Value::String("https://example.com".into())),
            ("some_plugin_field", Value::Number(serde_yaml::Number::from(7u64))),
        ]);
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.title.as_deref(), Some("T"));
        assert!(warnings.is_empty(), "unknown fields are ignored, not errors");
    }

    #[test]
    fn project_typed_drops_only_the_unrepresentable_field() {
        use serde_yaml::Value;
        // `weight: high` cannot become i32. Field-granular: weight is dropped, but
        // every good field (title) survives. One bad field can't poison neighbors.
        let m = map_of(&[
            ("title", Value::String("Kept".into())),
            ("weight", Value::String("high".into())),
        ]);
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.title.as_deref(), Some("Kept"), "good field survives");
        assert_eq!(fm.order, None, "bad field defaulted");
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].key, "weight");
        assert!(!warnings[0].message.is_empty());
    }

    #[test]
    fn project_typed_drops_malformed_skip_schema_field_keeps_neighbors() {
        use serde_yaml::Value;
        // `analytics` is skip_schema (invisible to validate_frontmatter) and has
        // a custom Deserialize requiring `url`. A malformed analytics must NOT
        // blank the whole block — the gap a schema-driven drop loop missed.
        // Isolation testing catches it because from_value fails on it alone.
        let mut analytics = serde_yaml::Mapping::new();
        analytics.insert(Value::String("provider".into()), Value::String("goatcounter".into()));
        let m = map_of(&[
            ("title", Value::String("Important Title".into())),
            ("date", Value::String("2025-05-28".into())),
            ("analytics", Value::Mapping(analytics)),
        ]);
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.title.as_deref(), Some("Important Title"), "title survives malformed analytics");
        assert_eq!(fm.date.as_deref(), Some("2025-05-28"), "date survives too");
        assert!(warnings.iter().any(|w| w.key == "analytics"), "analytics is flagged dropped");
    }

    #[test]
    fn project_typed_keeps_coercible_uid_drops_bad_weight() {
        use serde_yaml::Value;
        let m = map_of(&[
            ("title", Value::String("Paper".into())),
            ("uid", Value::Number(20304050u64.into())),
            ("weight", Value::String("high".into())),
        ]);
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.title.as_deref(), Some("Paper"));
        assert_eq!(fm.uid.as_deref(), Some("20304050"), "numeric uid is coerced, NOT dropped");
        assert_eq!(fm.order, None);
        assert_eq!(warnings.len(), 1, "only weight warns; uid is coerced silently");
        assert_eq!(warnings[0].key, "weight");
    }

    #[test]
    fn project_typed_drops_multiple_bad_fields_keeps_good() {
        use serde_yaml::Value;
        let m = map_of(&[
            ("title", Value::String("T".into())),
            ("weight", Value::String("high".into())),
            ("tags", Value::String("not-an-array".into())),
        ]);
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.title.as_deref(), Some("T"), "good field survives multiple bad neighbors");
        let keys: std::collections::HashSet<_> = warnings.iter().map(|w| w.key.as_str()).collect();
        assert!(keys.contains("weight"));
        assert!(keys.contains("tags"));
    }

    // --- byline / colophon: the shapes an author actually writes, parsed from
    //     real YAML.
    //     Row-splitting rules live in frontmatter_union's decision table; what
    //     these pin is that the hand-rolled deserializer is wired to it and
    //     that a bad value drops only itself. ---

    fn byline_of(yaml: &str) -> (Option<Vec<String>>, Vec<FieldWarning>) {
        let m: serde_yaml::Mapping = serde_yaml::from_str(yaml).expect("test yaml parses");
        let (fm, warnings) = project_typed(&m);
        (fm.byline, warnings)
    }

    #[test]
    fn byline_accepts_a_block_scalar_with_a_markdown_link() {
        let (byline, warnings) = byline_of(
            "byline: |\n  作者　陳遠山\n  編輯　周一\n  首發媒體　[遠聲媒體](https://example.org/a)\n",
        );
        assert_eq!(
            byline.unwrap(),
            vec![
                "作者　陳遠山",
                "編輯　周一",
                "首發媒體　[遠聲媒體](https://example.org/a)"
            ]
        );
        assert!(warnings.is_empty());
    }

    #[test]
    fn byline_accepts_a_list() {
        let (byline, warnings) = byline_of("byline:\n  - 作者　陳遠山\n  - 編輯　周一\n");
        assert_eq!(byline.unwrap(), vec!["作者　陳遠山", "編輯　周一"]);
        assert!(warnings.is_empty());
    }

    #[test]
    fn byline_absent_or_empty_is_none() {
        assert_eq!(byline_of("title: T\n").0, None, "absent");
        assert_eq!(byline_of("byline: \"\"\n").0, None, "empty string");
        assert_eq!(byline_of("byline: []\n").0, None, "empty list");
    }

    #[test]
    fn colophon_parses_like_byline_and_is_independent_of_it() {
        let m: serde_yaml::Mapping = serde_yaml::from_str(
            "byline: 作者　陳遠山\ncolophon: |\n  首發媒體　[遠聲媒體](https://example.org/a)\n  封面　拍攝：陳遠山\n",
        )
        .expect("yaml parses");
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.byline.unwrap(), vec!["作者　陳遠山"]);
        assert_eq!(
            fm.colophon.unwrap(),
            vec!["首發媒體　[遠聲媒體](https://example.org/a)", "封面　拍攝：陳遠山"]
        );
        assert!(warnings.is_empty());
    }

    #[test]
    fn byline_of_the_wrong_shape_drops_only_itself() {
        let m: serde_yaml::Mapping =
            serde_yaml::from_str("title: T\nbyline: 42\n").expect("yaml parses");
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.title.as_deref(), Some("T"), "neighbour survives");
        assert_eq!(fm.byline, None);
        let w = warnings.iter().find(|w| w.key == "byline").expect("byline flagged");
        assert!(
            w.message.contains("a string or a list of strings"),
            "the author is told what byline accepts, not 'untagged enum': {}",
            w.message
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // serde_yaml coerces numbers→String on its own, so these document behavior; the real
    // build-path guards are the *_via_json_path tests below.
    #[test]
    fn numeric_title_coerces_to_string() {
        let fm: FrontMatter = serde_yaml::from_str("title: 2024\ndate: 2024-01-01\n").expect("parse");
        assert_eq!(fm.title.as_deref(), Some("2024"));
        assert_eq!(fm.date.as_deref(), Some("2024-01-01"));
    }

    #[test]
    fn numeric_uid_coerces_and_preserves_siblings() {
        let yaml = "title: Kept Title\nuid: 20304050\ndate: 2025-05-28\n";
        let fm: FrontMatter = serde_yaml::from_str(yaml).expect("must not fail to parse");
        assert_eq!(fm.uid.as_deref(), Some("20304050"), "integer uid round-trips exactly");
        assert_eq!(fm.title.as_deref(), Some("Kept Title"), "sibling title must survive");
        assert_eq!(fm.date.as_deref(), Some("2025-05-28"), "sibling date must survive");
    }
    #[test]
    fn float_like_uid_does_not_blank_struct() {
        let yaml = "title: T\nuid: 753659e7\n";
        let fm: FrontMatter = serde_yaml::from_str(yaml).expect("must not fail to parse");
        assert!(fm.uid.is_some(), "float-like uid yields some string");
        assert_eq!(fm.title.as_deref(), Some("T"));
    }
    #[test]
    fn string_uid_unchanged() {
        let fm: FrontMatter = serde_yaml::from_str("title: T\nuid: 3ab4c5d0\n").expect("parse");
        assert_eq!(fm.uid.as_deref(), Some("3ab4c5d0"));
    }
    #[test]
    fn missing_uid_is_none() {
        let fm: FrontMatter = serde_yaml::from_str("title: T\n").expect("parse");
        assert_eq!(fm.uid, None);
        assert_eq!(fm.title.as_deref(), Some("T"));
    }
    #[test]
    fn null_uid_is_none() {
        let fm: FrontMatter = serde_yaml::from_str("title: T\nuid:\n").expect("parse");
        assert_eq!(fm.uid, None);
    }

    // These mirror the BUILD path: gray_matter's Pod::deserialize lowers to
    // serde_json::Value (Pod::Integer => json!(val)) then serde_json::from_value,
    // which — unlike serde_yaml — does NOT coerce numbers to String. Without
    // deserialize_string_lenient these FAIL ("invalid type: integer, expected a
    // string") and the whole FrontMatter would blank.
    #[test]
    fn numeric_uid_via_json_path_coerces_and_preserves_siblings() {
        let v = serde_json::json!({ "title": "Kept Title", "uid": 20304050u64, "date": "2025-05-28" });
        let fm: FrontMatter = serde_json::from_value(v).expect("build path must not fail on numeric uid");
        assert_eq!(fm.uid.as_deref(), Some("20304050"));
        assert_eq!(fm.title.as_deref(), Some("Kept Title"));
        assert_eq!(fm.date.as_deref(), Some("2025-05-28"));
    }
    #[test]
    fn numeric_title_via_json_path_coerces() {
        let v = serde_json::json!({ "title": 2024u64, "date": "2024-01-01" });
        let fm: FrontMatter = serde_json::from_value(v).expect("build path must not fail on numeric title");
        assert_eq!(fm.title.as_deref(), Some("2024"));
        assert_eq!(fm.date.as_deref(), Some("2024-01-01"));
    }

    #[test]
    fn frontmatter_ref_to_stem_single_char_quote_no_panic() {
        // Regression: single-char `"` or `'` must not panic at [1..0]
        assert_eq!(frontmatter_ref_to_stem("\""), "\"");
        assert_eq!(frontmatter_ref_to_stem("'"), "'");
    }

    #[test]
    fn parses_home_marker() {
        let fm: FrontMatter = serde_yaml::from_str("home: true\n").expect("parse");
        assert_eq!(fm.home, Some(true));
    }

    #[test]
    fn parses_home_marker_simplified() {
        // Simplified frontmatter (no leading `---`, terminated by a `---` line).
        // Both the `home: true` key:value form and the bare `home` flag set it.
        let (fm_kv, _) = parse_simplified_frontmatter("home: true\n---\nbody\n");
        assert_eq!(fm_kv.home, Some(true));
        let (fm_flag, _) = parse_simplified_frontmatter("home\n---\nbody\n");
        assert_eq!(fm_flag.home, Some(true));
        let (fm_none, _) = parse_simplified_frontmatter("nav\n---\nbody\n");
        assert_eq!(fm_none.home, None);
    }

    #[test]
    fn series_field_flag_roundtrips() {
        let v: SeriesField = serde_yaml::from_str("true").unwrap();
        assert!(matches!(v, SeriesField::Flag(true)));
        let v: SeriesField = serde_yaml::from_str("false").unwrap();
        assert!(matches!(v, SeriesField::Flag(false)));
    }

    #[test]
    fn series_field_ordered_roundtrips() {
        let v: SeriesField = serde_yaml::from_str(r#"["[[Ch 1]]", "[[Ch 2]]"]"#).unwrap();
        assert!(matches!(v, SeriesField::Ordered(ref items) if items.len() == 2));
    }

    #[test]
    fn parses_listed_field_typed() {
        let off: FrontMatter = serde_yaml::from_str("listed: false\n").expect("parse");
        assert_eq!(off.listed, Some(false));
        let on: FrontMatter = serde_yaml::from_str("listed: true\n").expect("parse");
        assert_eq!(on.listed, Some(true));
        let absent: FrontMatter = serde_yaml::from_str("title: X\n").expect("parse");
        assert_eq!(absent.listed, None);
    }

    #[test]
    fn quoted_nav_string_coerces_instead_of_vanishing() {
        // Regression: `nav: 'true'` (quoted YAML string) must not
        // silently drop the field. Every Option<bool> field shares the same
        // lenient deserializer, so this is a single behavior, not per-field.
        let fm: FrontMatter = serde_yaml::from_str("nav: 'true'\n").expect("parse");
        assert_eq!(fm.nav, Some(true), "quoted 'true' coerces to Some(true), not None");

        let fm: FrontMatter = serde_yaml::from_str("nav: 'false'\n").expect("parse");
        assert_eq!(fm.nav, Some(false));

        let mut m = serde_yaml::Mapping::new();
        m.insert(
            serde_yaml::Value::String("nav".into()),
            serde_yaml::Value::String("true".into()),
        );
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.nav, Some(true));
        assert!(warnings.is_empty(), "coerced bool must not warn as dropped");
    }

    #[test]
    fn quoted_bool_strings_coerce_for_every_option_bool_field() {
        // home/draft/listed/comments had the same gap as nav; close it uniformly.
        let yaml = "home: 'true'\ndraft: 'false'\nlisted: 'true'\ncomments: 'false'\n";
        let fm: FrontMatter = serde_yaml::from_str(yaml).expect("parse");
        assert_eq!(fm.home, Some(true));
        assert_eq!(fm.draft, Some(false));
        assert_eq!(fm.listed, Some(true));
        assert_eq!(fm.comments, Some(false));
    }

    #[test]
    fn invalid_bool_string_still_drops_with_warning() {
        // A genuinely invalid bool string (not "true"/"false") must still warn
        // and drop, not be silently accepted as truthy.
        let mut m = serde_yaml::Mapping::new();
        m.insert(
            serde_yaml::Value::String("nav".into()),
            serde_yaml::Value::String("yes".into()),
        );
        let (fm, warnings) = project_typed(&m);
        assert_eq!(fm.nav, None, "invalid bool string is dropped, not coerced");
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].key, "nav");
    }

    #[test]
    fn simplified_frontmatter_strips_quotes_from_bool_value() {
        // Regression: authors copying YAML habits into simplified frontmatter
        // (`nav: 'true'`) must not have the quotes poison the `== "true"`
        // comparison and silently land on `false`.
        let (fm, _) = parse_simplified_frontmatter("nav: 'true'\nhome: \"false\"\n---\nbody\n");
        assert_eq!(fm.nav, Some(true));
        assert_eq!(fm.home, Some(false));
    }

    #[test]
    fn simplified_frontmatter_invalid_bool_value_is_unset_not_false() {
        // A typo'd bool value (not "true"/"false") must not silently become
        // `Some(false)` — that's the same failure mode (a page author
        // writes `nav: yes` expecting it to show, and it silently doesn't)
        // in this parser's own hand-rolled bool matching.
        let (fm, _) = parse_simplified_frontmatter("nav: yes\n---\nbody\n");
        assert_eq!(fm.nav, None);
    }

    #[test]
    fn parses_partial_field_in_both_dialects() {
        let yaml: FrontMatter = serde_yaml::from_str("partial: true\n").expect("parse");
        assert_eq!(yaml.partial, Some(true));
        let (kv, _) = parse_simplified_frontmatter("partial: true\n---\nbody\n");
        assert_eq!(kv.partial, Some(true));
        let (bare, _) = parse_simplified_frontmatter("partial\n---\nbody\n");
        assert_eq!(bare.partial, Some(true));
    }

    #[test]
    fn parses_listed_field_simplified() {
        let (off, _) = parse_simplified_frontmatter("listed: false\n---\nbody\n");
        assert_eq!(off.listed, Some(false));
        let (on, _) = parse_simplified_frontmatter("listed: true\n---\nbody\n");
        assert_eq!(on.listed, Some(true));
        let (flag, _) = parse_simplified_frontmatter("listed\n---\nbody\n");
        assert_eq!(flag.listed, Some(true));
        let (none, _) = parse_simplified_frontmatter("nav\n---\nbody\n");
        assert_eq!(none.listed, None);
    }

    #[test]
    fn editor_and_jury_round_trip_like_author() {
        // Name lists: single-string and list forms deserialize into
        // Vec<String>, same contract as `author` — `editor`/`jury` share its
        // deserializer/serializer, field-agnostically.
        let fm: FrontMatter =
            serde_yaml::from_str("editor: Ada Lin\njury:\n  - Kane\n  - Kaneda\n").expect("parse");
        assert_eq!(fm.editor.as_deref(), Some(&["Ada Lin".to_string()][..]));
        assert_eq!(fm.jury.as_deref(), Some(&["Kane".to_string(), "Kaneda".to_string()][..]));

        let single = FrontMatter { editor: Some(vec!["Ada Lin".to_string()]), ..Default::default() };
        let yaml = serde_yaml::to_string(&single).expect("serialize");
        assert!(
            yaml.contains("editor: Ada Lin\n"),
            "a single editor name serializes as a plain string, like author: {yaml}"
        );

        // Term claims: same shapes as author_page/tag_page.
        let fm: FrontMatter =
            serde_yaml::from_str("editor_page: true\njury_page: Kane\n").expect("parse");
        assert_eq!(fm.editor_page, Some(crate::terms::TermClaim::UseTitle));
        assert_eq!(fm.jury_page, Some(crate::terms::TermClaim::Name("Kane".to_string())));
    }

    #[test]
    fn location_and_place_page_round_trip_like_editor_and_jury() {
        let fm: FrontMatter =
            serde_yaml::from_str("location: Kyoto\nplace_page: true\n").expect("parse");
        assert_eq!(fm.location.as_deref(), Some(&["Kyoto".to_string()][..]));
        assert_eq!(fm.place_page, Some(crate::terms::TermClaim::UseTitle));

        let single = FrontMatter { location: Some(vec!["Kyoto".to_string()]), ..Default::default() };
        let yaml = serde_yaml::to_string(&single).expect("serialize");
        assert!(
            yaml.contains("location: Kyoto\n"),
            "a single place name serializes as a plain string, like author: {yaml}"
        );

        let fm: FrontMatter = serde_yaml::from_str("place_page: Kyoto\n").expect("parse");
        assert_eq!(fm.place_page, Some(crate::terms::TermClaim::Name("Kyoto".to_string())));
    }
}

#[cfg(test)]
mod url_path_tests {
    use super::*;

    // Tests for slugify_path_segments and compute_url_path
    // (folder-name URL slugify regression coverage)

    #[test]
    fn test_slugify_path_segments_lowercase_passthrough() {
        assert_eq!(crate::slug::slugify_path_segments("posts"), "posts");
        assert_eq!(crate::slug::slugify_path_segments("posts/2024"), "posts/2024");
    }

    #[test]
    fn test_slugify_path_segments_title_case_lowercased() {
        assert_eq!(crate::slug::slugify_path_segments("News"), "news");
        assert_eq!(crate::slug::slugify_path_segments("Projects"), "projects");
    }

    #[test]
    fn test_slugify_path_segments_spaces_kebabed() {
        assert_eq!(crate::slug::slugify_path_segments("My Section"), "my-section");
        assert_eq!(
            crate::slug::slugify_path_segments("News/Sub Section"),
            "news/sub-section"
        );
    }

    #[test]
    fn test_slugify_path_segments_empty() {
        assert_eq!(crate::slug::slugify_path_segments(""), "");
    }

    #[test]
    fn test_slugify_path_segments_unicode_preserved() {
        assert_eq!(crate::slug::slugify_path_segments("文章"), "文章");
        assert_eq!(crate::slug::slugify_path_segments("文章/Hello World"), "文章/hello-world");
    }

    #[test]
    fn test_compute_url_path_top_level_file() {
        // Top-level file: filename slugified, no parent.
        assert_eq!(
            compute_url_path("Funding.md", false, None, "Funding"),
            "funding/index.html"
        );
        assert_eq!(
            compute_url_path("Code of Conduct.md", false, None, "Code of Conduct"),
            "code-of-conduct/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_file_in_lowercase_folder() {
        // Regression: pre-existing lowercase folder still produces lowercase URL.
        assert_eq!(
            compute_url_path("posts/hello.md", false, None, "hello"),
            "posts/hello/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_file_in_title_case_folder() {
        // Bug fix: Title-Case folder must be lowercased in the URL.
        assert_eq!(
            compute_url_path(
                "News/2026-04-22-lovelace.md",
                false,
                None,
                "2026-04-22-lovelace"
            ),
            "news/2026-04-22-lovelace/index.html"
        );
        assert_eq!(
            compute_url_path("Projects/paper-lanterns.md", false, None, "paper-lanterns"),
            "projects/paper-lanterns/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_file_in_nested_title_case_folders() {
        assert_eq!(
            compute_url_path(
                "My Section/Sub Page/page.md",
                false,
                None,
                "page"
            ),
            "my-section/sub-page/page/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_index_file_in_title_case_folder() {
        // Bug fix: folder-file (e.g., News/News.md) URL must be /news/.
        assert_eq!(
            compute_url_path("News/News.md", true, None, "News"),
            "news/index.html"
        );
        assert_eq!(
            compute_url_path("Projects/Projects.md", true, None, "Projects"),
            "projects/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_index_file_in_lowercase_folder() {
        // Regression: lowercase folder index unchanged.
        assert_eq!(
            compute_url_path("posts/index.md", true, None, "index"),
            "posts/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_root_index_file() {
        // Root index has no parent path; stays "index.html".
        assert_eq!(
            compute_url_path("index.md", true, None, "index"),
            "index.html"
        );
    }

    #[test]
    fn test_compute_url_path_url_override_with_title_case_grandparent() {
        // url: override slugifies to its own segment; the grandparent path
        // is also slugified so a Title-Case grandparent produces lowercase URL.
        assert_eq!(
            compute_url_path(
                "Section/Old Name/page.md",
                true,
                Some("New Name"),
                "page"
            ),
            "section/new-name/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_url_override_no_grandparent() {
        // url: override at top level (no grandparent) — slug is the only segment.
        assert_eq!(
            compute_url_path("News/index.md", true, Some("Custom Name"), "index"),
            "custom-name/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_non_index_with_url_override_in_title_case_folder() {
        // Non-index file with its own `url:` override, sitting in a Title-Case
        // folder. The override slug becomes the file segment; the parent folder
        // segment is independently slugified.
        assert_eq!(
            compute_url_path(
                "News/page.md",
                false,
                Some("Custom Slug"),
                "page"
            ),
            "news/custom-slug/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_url_override_keeps_slashes() {
        assert_eq!(
            compute_url_path("share.md", false, Some("share/ID"), "share"),
            "share/id/index.html"
        );
        assert_eq!(
            compute_url_path("News/page.md", false, Some("a b/c d"), "page"),
            "news/a-b/c-d/index.html"
        );
        assert_eq!(
            compute_url_path("Sec/Old/index.md", true, Some("share/ID"), "index"),
            "sec/share/id/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_url_override_cannot_escape() {
        assert_eq!(
            compute_url_path("posts/p.md", false, Some("../../etc"), "p"),
            "posts/etc/index.html"
        );
        assert_eq!(
            compute_url_path("posts/p.md", false, Some("/abs/./x"), "p"),
            "posts/abs/x/index.html"
        );
        assert_eq!(
            compute_url_path("posts/p.md", false, Some(".."), "p"),
            "posts/untitled/index.html"
        );
    }

    #[test]
    fn test_compute_url_path_idempotent_for_already_lowercase() {
        // The fix must not break paths that were already correct.
        assert_eq!(
            compute_url_path("blog/post.md", false, None, "post"),
            "blog/post/index.html"
        );
        assert_eq!(
            compute_url_path("blog/index.md", true, None, "index"),
            "blog/index.html"
        );
    }

    #[test]
    fn simplified_frontmatter_ignores_dashes_inside_a_code_fence() {
        // Docs pages show YAML frontmatter examples inside fenced code blocks.
        // Those `---` lines belong to the example, not to the page.
        let content = "Intro.\n\n```yaml\n---\ntitle: Example\n---\n```\n\nOutro.";
        assert!(!is_simplified_frontmatter(content));

        let tilde = "Intro.\n\n~~~yaml\n---\ntitle: Example\n---\n~~~\n\nOutro.";
        assert!(!is_simplified_frontmatter(tilde));
    }

    #[test]
    fn simplified_frontmatter_ignores_dashes_inside_a_directive_block() {
        let content = "Intro.\n\n:::grid 3\n[A](/a/)\n\n---\n\n[B](/b/)\n:::\n";
        assert!(!is_simplified_frontmatter(content));
    }

    #[test]
    fn simplified_frontmatter_must_be_the_files_own_first_lines() {
        // Frontmatter is a prefix. Once a line of body has gone by — a
        // directive, a fence, anything — a later `nav\n---` is prose that
        // happens to sit above a thematic break, not a late frontmatter block.
        assert!(!is_simplified_frontmatter(":::note\nhi\n:::\nnav\n---\n\n# Body"));
        assert!(!is_simplified_frontmatter("```\ncode\n```\nnav\n---\n\n# Body"));
        // The prefix itself still works, blank lines and all.
        assert!(is_simplified_frontmatter("nav\ntitle: Hi\n\n---\n\n# Body"));
    }

    #[test]
    fn simplified_frontmatter_ignores_a_setext_heading() {
        // `Introduction\n---` is CommonMark for `<h2>Introduction</h2>`, and
        // Obsidian vaults are full of them. Reading it as a bare flag closed by
        // a delimiter would let uid stamping rewrite the heading on disk.
        assert_eq!(simplified_fields("Introduction\n---\n\nText.\n"), None);
        assert_eq!(simplified_fields("Note: this matters\n\n---\n"), None);
        // A known flag in the same position IS frontmatter.
        assert_eq!(simplified_fields("draft\n---\n\nText.\n"), Some(("draft\n", "\nText.\n")));
    }

    #[test]
    fn simplified_frontmatter_ignores_a_url_above_a_setext_underline() {
        // `https://example.com` split on its first colon reads as the field
        // `https`, so the `---` underneath it read as the delimiter and uid
        // stamping wrote `uid:` between an author's link and its own heading
        // underline. YAML says a mapping needs a space after the colon; a URL
        // scheme has none, and neither does `mailto:` or `tel:`.
        assert_eq!(simplified_fields("https://example.com/x\n---\n\nText.\n"), None);
        assert_eq!(simplified_fields("mailto:hi@example.com\n---\n"), None);
        // A key with nothing after the colon is still a field (`title:`).
        assert_eq!(simplified_fields("title:\n---\nBody\n"), Some(("title:\n", "Body\n")));
    }

    #[test]
    fn every_bare_flag_is_recognised_by_the_parser() {
        // The predicate gates on SIMPLIFIED_BARE_FLAGS; the parser has its own
        // match arm. If one grows a flag the other lacks, that flag either stops
        // being detected or stops being parsed — so pin them to each other.
        for flag in SIMPLIFIED_BARE_FLAGS {
            let content = format!("{flag}\n---\nbody\n");
            assert!(
                is_simplified_frontmatter(&content),
                "`{flag}` is listed as a bare flag but is not detected"
            );
            let (fm, _) = parse_simplified_frontmatter(&content);
            let set = format!("{fm:?}");
            assert!(
                set.contains("Some(true)") || set.contains("Some(On)") || set.contains("Some(Subscribers)"),
                "`{flag}` is detected but the parser sets no field from it"
            );
        }
    }

    #[test]
    fn simplified_frontmatter_ignores_a_thematic_break_after_a_closed_fence() {
        // The shape that made this urgent: uid stamping writes its answer back
        // to disk, and nine of moss's own docs pages look exactly like this.
        let release_notes = "# Release notes\n\n```sh\nmoss build\n```\n\nOlder:\n\n---\n\n## 0.1\n";
        assert_eq!(simplified_fields(release_notes), None);
    }

    #[test]
    fn simplified_frontmatter_body_split_survives_crlf() {
        // `lines()` drops the `\r`, so summing its lengths lost a byte per line
        // and the body came back starting mid-delimiter.
        let (fm, body) = parse_simplified_frontmatter("nav\r\ntitle: Hi\r\n---\r\n\r\n# Body\r\n");
        assert_eq!(fm.title.as_deref(), Some("Hi"));
        assert_eq!(body, "\r\n# Body\r\n");
    }

    #[test]
    fn simplified_keys_include_the_names_the_typed_parser_drops() {
        // The whole point: `slug` never reaches FrontMatter, so a caller that
        // wants to tell the author it was ignored has to read it from here.
        let content = "title: Privacy\nslug: privacy\nnav\nmy_field: x\n---\n\nBody\n";
        let keys = simplified_frontmatter_keys(content);
        assert_eq!(keys, vec!["title", "slug", "nav", "my_field"]);
    }

    #[test]
    fn simplified_keys_stop_at_the_delimiter_and_survive_colons_in_values() {
        // A body line containing `x: y` must not be read as a field, and a
        // value that itself contains a colon must not split the key.
        let content = "title: Hello: World\n---\n\nNote: this is prose.\n";
        assert_eq!(simplified_frontmatter_keys(content), vec!["title"]);
    }

    #[test]
    fn simplified_keys_are_empty_without_simplified_frontmatter() {
        // Traditional YAML (leading `---`) is the other branch's business, and
        // a plain body has no frontmatter at all.
        assert_eq!(
            simplified_frontmatter_keys("---\ntitle: Hi\nslug: x\n---\n\nBody\n"),
            Vec::<String>::new()
        );
        assert_eq!(
            simplified_frontmatter_keys("Just prose.\n"),
            Vec::<String>::new()
        );
    }

    // ── event fields ──────────────────────────────────────────────────────
    // `start`/`end` are venue-local wall-clock text. A YAML 1.1 loader turns an
    // unquoted `2026-11-01 14:00` into a UTC timestamp and shifts the hour;
    // serde_yaml does not, and these tests pin that so a parser swap cannot
    // silently change an event's time.

    #[test]
    fn event_times_arrive_as_their_original_text_in_the_yaml_dialect() {
        let m: serde_yaml::Mapping = serde_yaml::from_str(
            "start: 2026-11-01 14:00\nend: 2026-11-03\ntimezone: Asia/Taipei\nstatus: cancelled\ntickets: https://tickets.example/x\nonline: https://live.example/x\n",
        )
        .expect("yaml parses");
        let (fm, warnings) = project_typed(&m);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(fm.start.as_deref(), Some("2026-11-01 14:00"));
        assert_eq!(fm.end.as_deref(), Some("2026-11-03"));
        assert_eq!(fm.timezone.as_deref(), Some("Asia/Taipei"));
        assert_eq!(fm.status.as_deref(), Some("cancelled"));
        assert_eq!(fm.tickets.as_deref(), Some("https://tickets.example/x"));
        assert_eq!(fm.online.as_deref(), Some("https://live.example/x"));
        let t: FrontMatter = serde_yaml::from_str("start: 2026-11-01T14:00\n").expect("parse");
        assert_eq!(t.start.as_deref(), Some("2026-11-01T14:00"));
    }

    #[test]
    fn event_times_arrive_as_their_original_text_in_the_simplified_dialect() {
        let (fm, _) = parse_simplified_frontmatter(
            "start: 2026-11-01 14:00\nend: 2026-11-03\ntimezone: Asia/Taipei\nstatus: cancelled\ntickets: https://tickets.example/x\nonline: https://live.example/x\n---\nbody\n",
        );
        assert_eq!(fm.start.as_deref(), Some("2026-11-01 14:00"));
        assert_eq!(fm.end.as_deref(), Some("2026-11-03"));
        assert_eq!(fm.timezone.as_deref(), Some("Asia/Taipei"));
        assert_eq!(fm.status.as_deref(), Some("cancelled"));
        assert_eq!(fm.tickets.as_deref(), Some("https://tickets.example/x"));
        assert_eq!(fm.online.as_deref(), Some("https://live.example/x"));
        let (day, _) = parse_simplified_frontmatter("start: 2026-11-01\n---\nbody\n");
        assert_eq!(day.start.as_deref(), Some("2026-11-01"));
    }

    #[test]
    fn breadcrumb_accepts_label_and_warns_on_an_unknown_value() {
        let ok: serde_yaml::Mapping = serde_yaml::from_str("breadcrumb: label\n").unwrap();
        let (fm, warnings) = project_typed(&ok);
        assert_eq!(fm.breadcrumb, Some(BreadcrumbSetting::Label));
        assert!(warnings.is_empty());

        let bad: serde_yaml::Mapping = serde_yaml::from_str("breadcrumb: sideways\n").unwrap();
        let (fm, warnings) = project_typed(&bad);
        assert_eq!(fm.breadcrumb, None);
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].key, "breadcrumb");
        assert!(warnings[0].message.contains("true, false or label"), "{}", warnings[0].message);
    }

    macro_rules! lenient_table {
        ($ty:ty, $de:literal, [$(($doc:literal, $want:literal)),* $(,)?]) => {{
            #[derive(Debug, Deserialize)]
            struct W {
                #[serde(default, deserialize_with = $de)]
                v: $ty,
            }
            $(
                let got = serde_yaml::from_str::<W>($doc)
                    .map(|w| w.v)
                    .map_err(|e| e.to_string());
                assert_eq!(format!("{got:?}"), $want, "input {:?}", $doc);
            )*
        }};
    }

    #[test]
    fn breadcrumb_deserializer_input_table() {
        lenient_table!(Option<BreadcrumbSetting>, "deserialize_breadcrumb_setting", [
            ("v: true", r#"Ok(Some(On))"#),
            ("v: false", r#"Ok(Some(Off))"#),
            ("v: 'true'", r#"Ok(Some(On))"#),
            ("v: 'false'", r#"Ok(Some(Off))"#),
            ("v: label", r#"Ok(Some(Label))"#),
            ("v: Label", r#"Err("v: \"Label\" is not valid; use true, false or label at line 1 column 4")"#),
            ("v: yes", r#"Err("v: \"yes\" is not valid; use true, false or label at line 1 column 4")"#),
            ("v: ''", r#"Err("v: \"\" is not valid; use true, false or label at line 1 column 4")"#),
            ("v: '[[Notes]]'", r#"Err("v: \"[[Notes]]\" is not valid; use true, false or label at line 1 column 4")"#),
            ("v: notes/", r#"Err("v: \"notes/\" is not valid; use true, false or label at line 1 column 4")"#),
            ("v: null", r#"Ok(None)"#),
            ("v: ~", r#"Ok(None)"#),
            ("v:", r#"Ok(None)"#),
            ("{}", r#"Ok(None)"#),
            ("v: 5", r#"Err("v: invalid type: integer `5`, expected true, false or label at line 1 column 4")"#),
            ("v: -5", r#"Err("v: invalid type: integer `-5`, expected true, false or label at line 1 column 4")"#),
            ("v: 1.5", r#"Err("v: invalid type: floating point `1.5`, expected true, false or label at line 1 column 4")"#),
            ("v: [a]", r#"Err("v: invalid type: sequence, expected true, false or label at line 1 column 4")"#),
            ("v: {a: b}", r#"Err("v: invalid type: map, expected true, false or label at line 1 column 4")"#),
        ]);
    }

    #[test]
    fn bool_lenient_deserializer_input_table() {
        lenient_table!(Option<bool>, "deserialize_bool_lenient", [
            ("v: true", r#"Ok(Some(true))"#),
            ("v: false", r#"Ok(Some(false))"#),
            ("v: 'true'", r#"Ok(Some(true))"#),
            ("v: 'false'", r#"Ok(Some(false))"#),
            ("v: label", r#"Err("v: invalid bool string: label at line 1 column 4")"#),
            ("v: Label", r#"Err("v: invalid bool string: Label at line 1 column 4")"#),
            ("v: yes", r#"Err("v: invalid bool string: yes at line 1 column 4")"#),
            ("v: ''", r#"Err("v: invalid bool string:  at line 1 column 4")"#),
            ("v: '[[Notes]]'", r#"Err("v: invalid bool string: [[Notes]] at line 1 column 4")"#),
            ("v: notes/", r#"Err("v: invalid bool string: notes/ at line 1 column 4")"#),
            ("v: null", r#"Ok(None)"#),
            ("v: ~", r#"Ok(None)"#),
            ("v:", r#"Ok(None)"#),
            ("{}", r#"Ok(None)"#),
            ("v: 5", r#"Err("v: invalid type: integer `5`, expected a boolean or string \"true\"/\"false\" at line 1 column 4")"#),
            ("v: -5", r#"Err("v: invalid type: integer `-5`, expected a boolean or string \"true\"/\"false\" at line 1 column 4")"#),
            ("v: 1.5", r#"Err("v: invalid type: floating point `1.5`, expected a boolean or string \"true\"/\"false\" at line 1 column 4")"#),
            ("v: [a]", r#"Err("v: invalid type: sequence, expected a boolean or string \"true\"/\"false\" at line 1 column 4")"#),
            ("v: {a: b}", r#"Err("v: invalid type: map, expected a boolean or string \"true\"/\"false\" at line 1 column 4")"#),
        ]);
    }

    #[test]
    fn children_lenient_deserializer_input_table() {
        lenient_table!(Option<bool>, "deserialize_children_lenient", [
            ("v: true", r#"Ok(Some(true))"#),
            ("v: false", r#"Ok(Some(false))"#),
            ("v: 'true'", r#"Ok(Some(true))"#),
            ("v: 'false'", r#"Ok(Some(false))"#),
            ("v: label", r#"Ok(Some(true))"#),
            ("v: Label", r#"Ok(Some(true))"#),
            ("v: yes", r#"Ok(Some(true))"#),
            ("v: ''", r#"Ok(Some(false))"#),
            ("v: '[[Notes]]'", r#"Ok(Some(true))"#),
            ("v: notes/", r#"Ok(Some(true))"#),
            ("v: null", r#"Ok(None)"#),
            ("v: ~", r#"Ok(None)"#),
            ("v:", r#"Ok(None)"#),
            ("{}", r#"Ok(None)"#),
            ("v: 5", r#"Err("v: invalid type: integer `5`, expected a boolean or a wikilink/path string at line 1 column 4")"#),
            ("v: -5", r#"Err("v: invalid type: integer `-5`, expected a boolean or a wikilink/path string at line 1 column 4")"#),
            ("v: 1.5", r#"Err("v: invalid type: floating point `1.5`, expected a boolean or a wikilink/path string at line 1 column 4")"#),
            ("v: [a]", r#"Err("v: invalid type: sequence, expected a boolean or a wikilink/path string at line 1 column 4")"#),
            ("v: {a: b}", r#"Err("v: invalid type: map, expected a boolean or a wikilink/path string at line 1 column 4")"#),
        ]);
    }

    #[test]
    fn string_lenient_deserializer_input_table() {
        lenient_table!(Option<String>, "deserialize_string_lenient", [
            ("v: true", r#"Ok(Some("true"))"#),
            ("v: false", r#"Ok(Some("false"))"#),
            ("v: 'true'", r#"Ok(Some("true"))"#),
            ("v: 'false'", r#"Ok(Some("false"))"#),
            ("v: label", r#"Ok(Some("label"))"#),
            ("v: Label", r#"Ok(Some("Label"))"#),
            ("v: yes", r#"Ok(Some("yes"))"#),
            ("v: ''", r#"Ok(Some(""))"#),
            ("v: '[[Notes]]'", r#"Ok(Some("[[Notes]]"))"#),
            ("v: notes/", r#"Ok(Some("notes/"))"#),
            ("v: null", r#"Ok(None)"#),
            ("v: ~", r#"Ok(None)"#),
            ("v:", r#"Ok(None)"#),
            ("{}", r#"Ok(None)"#),
            ("v: 5", r#"Ok(Some("5"))"#),
            ("v: -5", r#"Ok(Some("-5"))"#),
            ("v: 1.5", r#"Ok(Some("1.5"))"#),
            ("v: [a]", r#"Err("v: invalid type: sequence, expected a string, or a number/bool YAML coerced from one at line 1 column 4")"#),
            ("v: {a: b}", r#"Err("v: invalid type: map, expected a string, or a number/bool YAML coerced from one at line 1 column 4")"#),
        ]);
    }
}
