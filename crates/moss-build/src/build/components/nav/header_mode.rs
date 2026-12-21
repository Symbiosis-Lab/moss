//! `[site].header` — what leads the masthead's left side.
//!
//! A standalone value type rather than a private field on
//! `NavigationBuilder` itself: unlike `breadcrumb`/`island`, nothing here
//! needs the builder's private state, so it earns a plain sibling module
//! instead of one built for privacy access.

/// `[site].header_scroll` — whether the header stays at the top while the
/// reader scrolls. `Static` (the default) scrolls away with the page;
/// `Sticky` stays; `Hide` is the header that returns as a row on any scroll
/// up (`header-row.ts`; without JavaScript it scrolls away).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HeaderScroll {
    #[default]
    Static,
    Sticky,
    Hide,
}

impl HeaderScroll {
    /// An absent key, empty string or `"static"` is the default; an
    /// unrecognized value falls back to `Static` with a build warning.
    pub fn from_config(value: Option<&str>) -> Self {
        match value {
            None | Some("") | Some("static") => Self::Static,
            Some("sticky") => Self::Sticky,
            Some("hide") => Self::Hide,
            Some(other) => {
                crate::build::cli_output::log_warn_problem!(
                    "[site].header_scroll must be 'static', 'sticky' or 'hide', not '{other}'; using 'static'"
                );
                Self::Static
            }
        }
    }

    /// The `<body data-header-scroll>` value the stylesheet and script read.
    pub fn attr_value(self) -> Option<&'static str> {
        match self {
            Self::Static => None,
            Self::Sticky => Some("sticky"),
            Self::Hide => Some("hide"),
        }
    }
}

/// `Brand` (the default) is the site name or breadcrumb trail
/// `NavigationBuilder::nav_left_html` already renders. `Nav` drops that
/// entirely: no site name or breadcrumb on any page, and the link list opens
/// with a Home item instead (see `NavigationBuilder::generate_navigation`).
/// Breadcrumbs are suppressed too under `Nav` — the Home link already gives
/// every page a way back, which is the same job breadcrumb auto-enable
/// exists to do. `None` drops the header band altogether: its controls stand
/// on the title's first line, and the header exists only as the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HeaderMode {
    #[default]
    Brand,
    Nav,
    None,
}

impl HeaderMode {
    /// Parse `[site].header`. An absent key, empty string, or `"brand"` all
    /// resolve to the default; anything but `"nav"` or `"none"` besides those falls back
    /// to `Brand` with a build warning, the same shape as
    /// `LocatorPlacement::from_config`.
    pub fn from_config(value: Option<&str>) -> Self {
        match value {
            None | Some("") | Some("brand") => Self::Brand,
            Some("nav") => Self::Nav,
            Some("none") => Self::None,
            Some(other) => {
                crate::build::cli_output::log_warn_problem!(
                    "[site].header must be 'brand', 'nav' or 'none', not '{other}'; using 'brand'"
                );
                Self::Brand
            }
        }
    }
}

/// The row, decided once for the site: whether the page writes the row's
/// parts (the contents panel, the progress line) and how the header scrolls.
/// `floating_nav = true`, `header_scroll = "hide"` and `header = "none"` each
/// ask for the row; it returns on scroll up unless the site keeps the whole
/// header with `"sticky"`. A page's `contents: pictures` asks for it too, per
/// page, in the page's chrome.
pub fn resolve_row(floating_nav: bool, scroll: HeaderScroll, header: HeaderMode) -> (bool, HeaderScroll) {
    let headerless = header == HeaderMode::None;
    let row = floating_nav || scroll == HeaderScroll::Hide || headerless;
    let scroll = match scroll {
        _ if headerless => HeaderScroll::Hide,
        HeaderScroll::Static if row => HeaderScroll::Hide,
        scroll => scroll,
    };
    (row, scroll)
}
