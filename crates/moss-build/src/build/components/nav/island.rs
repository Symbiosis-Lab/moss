//! The floating nav island — the second, smaller navigation object that
//! appears part-way down a long page.
//!
//! A child module of `nav` rather than a sibling file for one reason: it
//! builds from `NavigationBuilder`'s private state, and a child module can
//! read its parent's privates. Keeping it out of `nav.rs` keeps that file
//! under the size the ratchet caps at, and matches how the island reads on
//! screen — related to the masthead, not part of it.

use super::NavigationBuilder;
use moss_core::page::nav::BreadcrumbSegment;
use moss_core::page::nav::{fold_more_fragment, SEPARATOR};

/// What the island is for this page, decided once when the builder is set up.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) enum IslandShape {
    /// The breadcrumb trail continued by the current page; none when the page
    /// has no trail.
    #[default]
    Trail,
    /// A page with `contents: pictures` but no trail (the home page): the
    /// island, which mounts the ruler, with the page's title as its only crumb.
    TitleOnly(String),
    /// Home `breadcrumb: label`: the header draws no trail, so the island
    /// carries its own.
    OwnTrail(Vec<BreadcrumbSegment>),
    /// `[site].header = "none"`: the page's only chrome, with no trail. A home
    /// page with no logo and no sections button gets no bar, only the controls.
    Pinned,
}

impl<'a> NavigationBuilder<'a> {
    /// Generates the floating nav island — the small bar that appears when the
    /// reader scrolls back up past the masthead.
    ///
    /// It is **not** the masthead pinned. It is a second, smaller object: the
    /// same breadcrumb trail continued one level (the current page becomes the
    /// last crumb), a reading-progress rule and, on a page with sections worth
    /// listing, a sections button. Wherever
    /// the contents ruler is on screen the island is hidden, so the page offers
    /// one contents list at a time. No nav
    /// links, no theme toggle, no language switcher — those are set-once
    /// preferences that belong at the top of the document. No search either:
    /// the masthead has it and an inert icon in shipped chrome is worse than no
    /// icon.
    ///
    /// Reached on every page with a trail where the site opted in with
    /// `[site].floating_nav = true`, or when the page asks for `contents:
    /// pictures`. Returns an empty string when the page has no breadcrumb
    /// trail: the homepage (nowhere to go "up" to) and any site that has turned
    /// breadcrumbs off. A site with no header has the bar on every page but a
    /// home page it would add nothing to (see `IslandShape::Pinned`).
    ///
    /// The sections button ships where the page's sections hold enough text to
    /// be worth listing (`moss_core::ast::wants_contents_list`, decided from
    /// the parsed body). The script still counts the rendered headings at the
    /// level it lists and shows the button only from two up.
    ///
    /// # What the emitted markup promises with JavaScript off
    ///
    /// Everything here is a link the masthead also carries, so nothing is
    /// reachable only through this bar. The island is `display: none` until
    /// `nav-island.ts` writes `data-shown` on it, so with no
    /// script the page behaves exactly as it does today. The `…` ships
    /// `hidden` because the fold may never need it.
    pub fn generate_nav_island(&self) -> String {
        if self.island == IslandShape::Pinned {
            // The site name, since nothing else on such a page names the
            // site. The controls (search, language, theme) follow the island
            // rather than sitting in it: the stylesheet moves them between the
            // top of the page, the foot of the contents ruler and the bar's
            // end by position alone, so they are never hidden with the bar.
            // On the home page the name would only link to itself under a
            // title that already names the site, so with no logo to show and
            // no sections button there is no bar, and the controls stay loose
            // at the top.
            let home_path = self.home_path();
            let sections = self.sections_button_html();
            if self.is_home_page(&home_path) && self.logo_path.is_none() && sections.is_none() {
                return self.nav_icons_html("");
            }
            let site_name = self.site_name_link_html(&home_path, &self.logo_html());
            let bar = [site_name, sections.unwrap_or_default()];
            return format!("{}{}", self.island_frame(true, &bar), self.nav_icons_html(""));
        }
        // `nav` header mode carries no breadcrumb trail — a home segment
        // would reintroduce the brand link this mode exists to drop, in the
        // one nav surface that isn't gated on it. The Home link the masthead
        // already opens with covers the same "way back" job.
        let trail = self.breadcrumb_segments.as_deref().filter(|s| !s.is_empty());
        if self.header_mode == super::HeaderMode::Nav && trail.is_some() {
            return String::new();
        }
        // A page with `contents: pictures` but no trail (the home page) still
        // gets the island, with itself as the only crumb.
        let only;
        let segments = match (trail, &self.island) {
            (Some(trail), _) => trail,
            (None, IslandShape::TitleOnly(title)) => {
                only = [BreadcrumbSegment { title: title.clone(), url: String::new(), is_current: true }];
                &only[..]
            }
            (None, IslandShape::OwnTrail(own)) if !own.is_empty() => own,
            _ => return String::new(),
        };

        let home_path = self.home_path();
        let logo_html = self.logo_html();
        let lang = self.current_lang;
        let separator = SEPARATOR;

        // The trail is the masthead's markup continued: same
        // `site-name` / `breadcrumb-segment` / `breadcrumb-label` /
        // `breadcrumb-separator` classes, same order, so "it matches the nav
        // bar" is true by construction rather than by eye. The one
        // difference is the tail: `generate_navigation` skips
        // `segment.is_current` because the page title is directly below it on
        // screen. In the island it is not, so the island appends it as the
        // final crumb with `aria-current="page"`.
        let mut crumbs: Vec<String> = Vec::new();
        for segment in segments {
            let is_home = !segment.is_current && segment.url == home_path;
            let content = if is_home {
                format!("{}{}", logo_html, segment.title)
            } else {
                format!(r#"<span class="breadcrumb-label">{}</span>"#, segment.title)
            };
            // `data-island-crumb` is the fold algorithm's handle on the trail.
            // It is on EVERY crumb, including the two that can never fold, so
            // the script can index the list positionally (first and last
            // survive; the middle is sacrificed left to right) instead of
            // re-deriving which is which from class names.
            if segment.is_current {
                // Not a link: this is the page you are already on. It is also
                // the only crumb allowed to truncate — an ancestor either fits
                // whole or folds away, because half an ancestor name tells the
                // reader nothing.
                //
                // Because it is the one crumb that CAN be cut, it is also the
                // one that needs a way to say what was cut off:
                // `breadcrumb-hint.ts` promotes `data-hint-label`
                // to a real tooltip exactly while the label is truncated, and
                // drops it again when the window widens — reveal
                // the full text only when it is genuinely cut off.
                crumbs.push(format!(
                    r#"<span class="breadcrumb-segment moss-nav-island-current" aria-current="page" data-island-crumb data-hint-label="{}">{}</span>"#,
                    crate::build::page::meta::escape_html_attr(&segment.title),
                    content
                ));
            } else {
                crumbs.push(format!(
                    r#"<a href="{}" class="{}" data-island-crumb>{}</a>"#,
                    segment.url,
                    if is_home { "site-name" } else { "breadcrumb-segment" },
                    content
                ));
            }
        }

        // The `…` button and its separator live immediately after the first
        // crumb, which is where the fold opens up: ancestors are dropped from
        // the middle outward, so the gap always starts there.
        let more_label =
            crate::build::page::meta::escape_html_attr(crate::i18n::t(lang, "nav_hidden_levels"));
        // The masthead's trail folds with the same fragment (see
        // `fold_more_fragment` above) — only the class differs.
        let more = fold_more_fragment("moss-nav-island-more", &more_label);

        // Fewer than three crumbs means there is no middle to sacrifice — the
        // first and the current page both always survive — so such a trail
        // carries no `…` at all rather than a button that can never unhide.
        let trail_body = if crumbs.len() < 3 {
            crumbs.join(separator)
        } else {
            format!("{}{separator}{more}{}", crumbs[0], crumbs[1..].join(separator))
        };

        let trail_label =
            crate::build::page::meta::escape_html_attr(crate::i18n::t(lang, "nav_breadcrumb"));

        self.island_frame(
            false,
            &[
                format!(r#"<nav class="moss-nav-island-trail" aria-label="{trail_label}">{trail_body}</nav>"#),
                self.sections_button_html()
                    .map(|button| format!(r#"<span class="moss-nav-island-actions">{button}</span>"#))
                    .unwrap_or_default(),
                r#"<span class="moss-nav-island-progress"><span class="moss-nav-island-progress-fill"></span></span>"#.to_string(),
            ],
        )
    }

    /// The island's scaffolding: the bar around `bar`, and the sections panel
    /// beside it, which the script fills. It is a sibling of the bar rather
    /// than a child because the bar clips its own overflow, which makes its
    /// containing block `.moss-nav-island`; `nav-island.ts` places it against
    /// THAT box. The trail's own panel is made by the script (`path-menu.ts`).
    fn island_frame(&self, pinned: bool, bar: &[String]) -> String {
        // Without scripting nothing writes `data-shown`, and a site with no
        // header has no other place for its language links: a pinned island
        // shows as a plain bar at the top of the page, without the sections
        // button and panel the script drives.
        let no_script = if pinned {
            "<noscript><style>.moss-nav-island[data-header=none]{display:block;position:absolute}.moss-nav-island[data-header=none] .moss-nav-island-sections,.moss-nav-island[data-header=none] [data-island-menu]{display:none}</style></noscript>"
        } else {
            ""
        };
        let sections = if self.island_sections { r#"<div class="moss-nav-island-menu" data-island-menu="sections" hidden></div>"# } else { "" };
        format!(
            r#"<div class="moss-nav-island"{}><div class="moss-nav-island-bar">{}</div>{sections}{no_script}</div>"#,
            if pinned { r#" data-header="none""# } else { "" },
            bar.concat(),
        )
    }

    /// The sections button: a ruler glyph the script fills with the current
    /// section's name and wires to the sections panel. None on a page whose
    /// sections are too short to list.
    fn sections_button_html(&self) -> Option<String> {
        if !self.island_sections {
            return None;
        }
        let sections_label =
            crate::build::page::meta::escape_html_attr(crate::i18n::t(self.current_lang, "nav_sections"));
        // The glyph is a ruler: dashes of one length with one longer, the mark
        // the contents ruler and the panel's rows use for the current section.
        // The sections glyph and the progress rule are inert markup until
        // `nav-island.ts` fills them in; both are `hidden` / zero-width so a
        // script-less page shows neither. `aria-label` only, no `data-tooltip`
        // — toggles carry no hover hints (the glyph is its own label, and a
        // hint sticks after a tap on touch); the island's one hint is the `…`
        // button's, which names levels the bar has hidden and is set by
        // nav-island.ts while folded.
        Some(format!(
            r#"<button type="button" class="moss-nav-island-sections" aria-expanded="false" aria-label="{sections_label}"><svg xmlns="http://www.w3.org/2000/svg" aria-hidden="true" width="1em" height="1em" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M5 6h6M5 10h6M5 14h13M5 18h6"/></svg></button>"#
        ))
    }
}
