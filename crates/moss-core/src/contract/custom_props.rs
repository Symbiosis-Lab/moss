//! Theming escape hatches — Source 2b of the federated contract.
//!
//! Two tables that do not fit the class-keyed [`super::components::COMPONENTS`]
//! table, kept here rather than bolted onto it.
//!
//! Why they are separate: 167 component entries would each need an empty array
//! that says nothing, and several of these hooks have no single owning class at
//! all — `--moss-nav-width` is shared by the header and floating bar,
//! `--moss-escape` is set by `[data-width]` on any block, and `data-page` lives
//! on `<body>`, which carries no `moss-*` class. Inventing a `moss-body` entry
//! to give it a home would have added an orphan contract entry for a class moss
//! never emits — precisely what teaches agents to target dead selectors.
//!
//! ## Adding a hook
//!
//! 1. Read it from a stylesheet as `var(--moss-foo, <fallback>)`.
//! 2. Add a [`CustomProp`] here, with `default` copied **verbatim** from the
//!    call site. A declared hook with an invented default is worse than an
//!    undeclared one: an agent reasons from the wrong starting point and has no
//!    way to tell.
//! 3. `cargo test -p moss-core --test it components_sync_test::` — `every_escape_hatch_is_declared`
//!    fails on a read nothing declares, and `every_declared_custom_prop_is_read`
//!    fails on a declaration nothing reads.

/// A CSS custom property a theme may set to reconfigure a component.
///
/// These are read by moss's stylesheets as `var(--moss-foo, <fallback>)` and
/// are deliberately **never declared** — that is exactly what makes them opt-in
/// escape hatches rather than design tokens. A token has a value in `:root` and
/// cascades site-wide; one of these has no value until a theme sets it, and it
/// is set *on a component or a scope* to change that component.
///
/// The distinction matters because it is the whole theming API in practice.
/// In an audit, two heavily customized sites overrode **zero** design tokens between them
/// and set six of these. None was discoverable — not in `moss describe --json`,
/// not in any published doc — so one of them hand-fought the hero
/// height caps that `--moss-hero-max-height` exists to lift, across three
/// selectors and a 12-line comment.
pub struct CustomProp {
    /// Property name including the leading dashes (e.g. `"--moss-hero-max-height"`).
    pub name: &'static str,
    /// Class of the component whose rules read it, or a scope selector when no
    /// single class owns it (e.g. `"body"`). Free-form: this is documentation,
    /// not a foreign key.
    pub owner: &'static str,
    /// The fallback moss's own CSS uses when the theme does not set it.
    /// Taken verbatim from the `var()` call site — never invented.
    pub default: &'static str,
    /// What setting it does, and when you would want to.
    pub description: &'static str,
}

/// Every escape-hatch custom property moss's stylesheets read.
///
/// Kept as its own table rather than a field on [`ComponentEntry`] for two
/// reasons: 167 entries would each need a `custom_props: &[]` that says
/// nothing, and several of these are not owned by a single class anyway
/// (`--moss-nav-width` is shared by the header and floating bar;
/// `--moss-escape` is set by `[data-width]` on any block).
///
/// Enforced by `every_escape_hatch_is_declared` in this crate's own
/// `tests/it/components_sync_test.rs`: a `var(--moss-*, …)` read that no
/// entry here declares fails the build. That test is the point of the table —
/// a hook nothing declares is a hook no agent can find.
pub const CUSTOM_PROPS: &[CustomProp] = &[
    CustomProp { name: "--moss-subscribe-status-size", owner: "moss-subscribe-form", default: "0.95rem", description: "Font size of a subscribe form's status message; the success circle takes the same size, and a line height as tall as the message's, so the two read as one line. Set it on the form, together with the form's line height." },
    CustomProp { name: "--moss-embed-height", owner: "moss-embed", default: "unset (16:9 box; 60vh for a local page in its full-screen wrapper)", description: "The height an embed's `|WxH` size asks for (`|100%x600`, `|100%x100vh`), written by moss on the iframe's `style`, and read by moss's iframe rules in place of their default height." },
    CustomProp { name: "--moss-field-edge", owner: "moss-input", default: "var(--moss-border-strong)", description: "Colour of an underline text field's edge. moss sets it to --moss-focus-ring while the field has focus; a stylesheet that draws its own underline reads it with var(--moss-field-edge, <resting colour>) to join in the focus treatment." },
    CustomProp { name: "--moss-country-land", owner: "moss-country-map", default: "#e3dfd6 (dark: #22262a)", description: "Fill of land with no value, and of disputed land, on a country map." },
    CustomProp { name: "--moss-country-fill-low", owner: "moss-country-map", default: "#b85c22 (dark: #a2602f)", description: "Colour of the lowest level of a country map; level i of n is mixed between this and --moss-country-fill-high in OKLCH. The defaults run light to dark on the light theme and dark to light on the dark one, each step 3:1 against the land colour; keep that if you change either end." },
    CustomProp { name: "--moss-country-fill-high", owner: "moss-country-map", default: "#2b0e07 (dark: #fff6e8)", description: "Colour of the highest level on a country map; see --moss-country-fill-low." },
    CustomProp { name: "--moss-country-graticule", owner: "moss-country-map", default: "#d2cdc2 (dark: #33383d)", description: "The faint 30-degree grid drawn under a country map." },
    CustomProp { name: "--moss-country-chosen", owner: "moss-country-map", default: "#1c1a17 (dark: #f4f1ea)", description: "Outline of the country a reader has chosen on a country map." },
    CustomProp { name: "--moss-country-fill-1", owner: "moss-country-map", default: "mixed between fill-low and fill-high", description: "Overrides the colour of level 1 (counting from the lowest) on a country map." },
    CustomProp { name: "--moss-country-fill-2", owner: "moss-country-map", default: "mixed between fill-low and fill-high", description: "Overrides the colour of level 2 (counting from the lowest) on a country map." },
    CustomProp { name: "--moss-country-fill-3", owner: "moss-country-map", default: "mixed between fill-low and fill-high", description: "Overrides the colour of level 3 (counting from the lowest) on a country map." },
    CustomProp { name: "--moss-country-fill-4", owner: "moss-country-map", default: "mixed between fill-low and fill-high", description: "Overrides the colour of level 4 (counting from the lowest) on a country map." },
    CustomProp { name: "--moss-country-fill-5", owner: "moss-country-map", default: "mixed between fill-low and fill-high", description: "Overrides the colour of level 5 (counting from the lowest) on a country map." },
    CustomProp { name: "--moss-country-fill-6", owner: "moss-country-map", default: "mixed between fill-low and fill-high", description: "Overrides the colour of level 6 (counting from the lowest) on a country map." },
    CustomProp { name: "--moss-country-fill-7", owner: "moss-country-map", default: "mixed between fill-low and fill-high", description: "Overrides the colour of level 7 (counting from the lowest) on a country map." },

    CustomProp { name: "--moss-bar-fill-1", owner: "moss-bars", default: "the accent", description: "Colour of segment 1 of a `style:bars` bar and its key, counting from the first value of `by:`." },
    CustomProp { name: "--moss-bar-fill-2", owner: "moss-bars", default: "the accent mixed 70% into the background", description: "Colour of segment 2 of a `style:bars` bar and its key, counting from the first value of `by:`." },
    CustomProp { name: "--moss-bar-fill-3", owner: "moss-bars", default: "the accent mixed 50% into the background", description: "Colour of segment 3 of a `style:bars` bar and its key, counting from the first value of `by:`." },
    CustomProp { name: "--moss-bar-fill-4", owner: "moss-bars", default: "the accent mixed 36% into the background", description: "Colour of segment 4 of a `style:bars` bar and its key, counting from the first value of `by:`." },
    CustomProp { name: "--moss-bar-fill-5", owner: "moss-bars", default: "the accent mixed 25% into the background", description: "Colour of segment 5 of a `style:bars` bar and its key, counting from the first value of `by:`." },
    CustomProp { name: "--moss-bar-fill-6", owner: "moss-bars", default: "the accent mixed 16% into the background", description: "Colour of segment 6 of a `style:bars` bar and its key, counting from the first value of `by:`." },
    CustomProp { name: "--moss-bar-fill-7", owner: "moss-bars", default: "the accent mixed 9% into the background", description: "Colour of segment 7 of a `style:bars` bar and its key, counting from the first value of `by:`." },

    CustomProp {
        name: "--moss-title-size",
        owner: "moss-article-title",
        default: "an article's title: --moss-read-title (40px); a folder's title: 2rem, and no more than that on a phone",
        description: "Font size of a page's title and a folder's title, at every width: set it once (a length, or `clamp()`) and the defaults no longer apply. Without it a folder's title is 2rem from 48rem up and follows the reading size below that, capped at 2rem so a phone's title is never larger than a desktop's.",
    },
    CustomProp { name: "--moss-hero-image", owner: ":root", default: "unset (no picture hero, before it loads, or with scripts off)", description: "Set by the script on `<html>` once the opening hero's picture has loaded: `url()` of the file the browser chose from its srcset. A theme that paints the hero a second time (a ground behind the page) uses `background-image: var(--moss-hero-image, none)` over a `background-color`, and the picture downloads once. Read-only for a theme; moss's own stylesheet does not read it." },
    CustomProp {
        name: "--moss-hero-max-height",
        owner: "moss-hero",
        default: "70vb",
        description: "Cap on hero media block size on desktop (height horizontally, width under vertical typesetting). `none` removes the crop entirely rather than raising it — the image renders at its own intrinsic size instead of a taller band; to make the band taller, give this a longer length (e.g. `120vb`) instead. Note the wrapper has its own cap — `.moss-hero { max-block-size: min(80vb, 800px) }` reads the same property, so setting it once lifts both. It is also the minimum height of a `mobile=overlay` hero on a phone, so `100svh` makes that hero fill the first screen. A hero's `max-height=` option sets it on that hero. On a closing picture it is the whole height of the picture's box from 48rem, in place of the picture's own shape, and the build measures the words' ink over the part of the picture that capped box shows; a value a theme sets itself is honoured by the stylesheet but not measured. On a phone it is a closing picture's minimum height instead (with `fade=top` and no cap, 38rem); the box still grows to hold the words.",
    },
    CustomProp {
        name: "--moss-hero-content-width",
        owner: "moss-hero-content",
        default: "auto",
        description: "Width of the words block over a hero's picture, measured as its border box (the block's padding is inside it), from tablet width up (a phone stacks or full-widths it). Unset, the block is as wide as its text, so a title over a wide poster can shrink to its longest word; give it a length or a percentage of the hero (e.g. `29%`, `24rem`) to use the poster's clear area. It also replaces the block's default cap of `max(600px, 35%)`, so a wider value is not clamped. On a closing picture this sets the block's width; a title's own measure belongs on the heading, as `max-inline-size` in `ch` on the closing heading, which moss reads. The build measures the words' ink over this width when it is set in `:root`, `.moss-hero` or `.moss-hero-content` as a length or a percentage.",
    },
    CustomProp {
        name: "--moss-hero-progress",
        owner: "moss-hero-indicator-segment",
        default: "0",
        description: "How far the playing clip of a sequence hero has played, 0 to 1. Set by the script on each indicator segment from the video's time; the segment's bar fills by that fraction. Read-only for a theme: restyle the bar, do not set this.",
    },
    CustomProp {
        name: "--moss-at",
        owner: "img, video",
        default: "50% 50%",
        description: "The centre of a picture's marked area, as an `object-position`, for any frame that has no `--moss-at-*` of its own. Written inline by the build on a picture whose author marked an area (`focus:x%,y%,w%,h%`); read-only for a theme. A theme that gives a frame its own shape sets `object-position: var(--moss-at)` on that picture.",
    },
    CustomProp {
        name: "--moss-at-hero",
        owner: "moss-hero",
        default: "var(--moss-at)",
        description: "Where a hero picture sits in the hero's wide frame, so the marked area stays in view at that shape. Written inline by the build on a picture whose author marked an area (`focus:x%,y%,w%,h%`); read-only for a theme.",
    },
    CustomProp {
        name: "--moss-at-hero-phone",
        owner: "moss-hero",
        default: "var(--moss-at)",
        description: "Where a hero picture sits in the hero's frame on a phone. Written inline by the build on a picture whose author marked an area (`focus:x%,y%,w%,h%`); read-only for a theme.",
    },
    CustomProp {
        name: "--moss-at-card",
        owner: "moss-card-cover",
        default: "var(--moss-at, 50% 50%)",
        description: "Where a listing card's cover sits in the card's frame. Written inline by the build on a picture whose author marked an area (`focus:x%,y%,w%,h%`); read-only for a theme.",
    },
    CustomProp {
        name: "--moss-at-card-narrow",
        owner: "moss-card-cover",
        default: "var(--moss-at, 50% 50%)",
        description: "Where a listing card's cover sits in a grid listing's narrower frame. Written inline by the build on a picture whose author marked an area (`focus:x%,y%,w%,h%`); read-only for a theme.",
    },
    CustomProp {
        name: "--moss-at-card-lead",
        owner: "moss-card-cover",
        default: "var(--moss-at, 50% 50%)",
        description: "Where the lead card's cover sits in its wider frame, in a listing with a lead. Written inline by the build on a picture whose author marked an area (`focus:x%,y%,w%,h%`); read-only for a theme.",
    },
    CustomProp {
        name: "--moss-at-cell",
        owner: "moss-grid-card",
        default: "var(--moss-at, 50% 50%)",
        description: "Where a picture sits in a grid cell's frame. Written inline by the build on a picture whose author marked an area (`focus:x%,y%,w%,h%`); read-only for a theme.",
    },
    CustomProp {
        name: "--moss-hero-object-position",
        owner: "moss-hero",
        default: "top",
        description: "Crop anchor for hero media, which is `object-fit: cover`. The default anchors the top, which suits landscapes; use `center` for portraits and faces. A hero image's own display words (`focus:X%,Y%`, `top`, `bottom left`, ...) after its pipe set the crop for that image instead.",
    },
    CustomProp {
        name: "--moss-hero-tone-color",
        owner: "moss-hero",
        default: "#2c2825",
        description: "Text colour over a pale ('light'-toned) hero image, in both overlaid layouts (desktop, and mobile in `data-mobile=\"overlay\"`). Deliberately not `var(--moss-color-text)`: that token is `#2c2825` in light mode but `#d4cbba` in dark, while the photograph underneath does not repaint with the colour scheme, so the token's dark-mode value would put pale text back on the same pale image. Set this to tune the exact shade; it stays fixed across both colour schemes.",
    },
    CustomProp {
        name: "--moss-hero-title-size",
        owner: "moss-hero-content",
        default: "2.5rem (1.75rem under 64rem, 1.4rem on a phone overlay)",
        description: "Font size of a hero's lead heading, at every width: set it once (a length, or `clamp()` of px, rem and vw) and the stepped defaults no longer apply. A closing picture's ink measurement reads it when it is declared in `:root`, so the words can stay in ink with no panel.",
    },
    CustomProp {
        name: "--moss-hero-link-size",
        owner: "moss-hero-content",
        default: "1em",
        description: "Font size of the link button in a hero's words (the closing picture's call to action). Read by the ink measurement when declared in `:root`.",
    },
    CustomProp {
        name: "--moss-hero-link-padding",
        owner: "moss-hero-content",
        default: "0.5em 1.2em",
        description: "Padding of the link button in a hero's words, block then inline, in `em` of the link's own size. Read by the ink measurement when declared in `:root` as one or two `em` values; any other form leaves the words their panel.",
    },
    CustomProp {
        name: "--moss-hero-words-gap",
        owner: "moss-hero-content",
        default: "var(--moss-space-sm)",
        description: "The space between a hero's heading and its text, and between its text and its row of links. One value sets both. A heading followed straight by the links is two gaps from them: the heading's and the link's. Read by the ink measurement when it is a positive px, rem or vw length in `:root`.",
    },
    CustomProp {
        name: "--moss-hero-credit-size",
        owner: "moss-hero-credit",
        default: "0.75rem",
        description: "Font size of a closing picture's credit (`caption=`), on a 1.45 line. Read by the ink measurement when it is a positive px, rem or vw length in `:root`, so the credit's area and the contrast it needs follow the size.",
    },
    CustomProp {
        name: "--moss-hero-panel-bg",
        owner: "moss-hero-content",
        default: "rgba(20, 16, 12, 0.82)",
        description: "Colour of the panel behind a hero's words where they lie on the picture (on a wide screen, and on a phone under `mobile=overlay`), so the text stays legible over any part of the photo. Unset, moss takes the panel's colour from the picture's own main colour, dense enough that the text on it keeps its contrast. A value set on `:root` or `.moss-hero` wins over that colour. The default here applies only when moss could not read the picture's colour; on a pale hero it is `rgba(250, 248, 244, 0.82)`.",
    },
    CustomProp {
        name: "--moss-hero-panel-feather",
        owner: "moss-hero-content",
        default: "2.5rem",
        description: "How far the overlay panel's edge fades into the picture, outside the words' box, on the sides that face the picture (the picture's own edges clip the rest). The words stay on the solid panel, so the fade costs no contrast. `0px` gives the panel a hard edge (a bare `0` is not a length in the calculation). The fade copies the panel's background, so a theme that clears the panel (`background: none` on `.moss-hero-content`) gets no fade either.",
    },
    CustomProp {
        name: "--moss-hero-credit-font",
        owner: "moss-hero-credit",
        default: "var(--moss-font-body)",
        description: "The face of a closing picture's credit (`caption=`). It defaults to moss's UI face, `--moss-font-body`; set it to `var(--moss-font-mono)`, or any font stack, to give the credit a face of its own. The build does not see the face: it takes a letter as 0.6 em wide, a monospace face's width, when it works out how many lines the credit sets and so where its ink is measured, which can only make that area larger.",
    },
    CustomProp {
        name: "--moss-credit-end",
        owner: "moss-hero-closing",
        default: "0px",
        description: "Where a closing picture's credit box ends, measured from the picture's inline end: the end of the page's text column less the credit's 0.5rem of padding, so the credit's text is right-aligned to the column's end. Set by moss on the closing picture from `--moss-words-inset`; read-only for a theme (`--moss-hero-credit-font` restyles the credit).",
    },
    CustomProp {
        name: "--moss-contents-faint",
        owner: "moss-contents-ruler",
        default: "var(--moss-color-text-secondary)",
        description: "The colour the open contents list's names fade to, far from the pointer. The list's script sets it on the list when it opens, as the mix of the text colour toward the colour under the list (the page, or a band) that just reaches 4.6:1 against the fade behind the names over a black picture and over a white one, so a name never falls below AA. Until then, and where the text colour itself does not reach 4.6:1 there, the names fade to `--moss-color-text-secondary`. Written by the script, not a theme hook: set `--moss-color-text` and the background instead.",
    },
    CustomProp {
        name: "--moss-contents-room",
        owner: "moss-contents-ruler",
        default: "100vw",
        description: "How wide the open pictures list's names may run: from the first name to a gutter short of the text. The list's script sets it on the ruler when that margin holds a name beside its picture, and clears it otherwise, so the names run at full length over the text. Written by the script, not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-reach",
        owner: "moss-contents-ruler",
        default: "100vw",
        description: "How far from the ruler's own edge the open pictures list's veil reaches: to a gutter short of the text. The list's script sets and clears it with `--moss-contents-room`. Written by the script, not a theme hook.",
    },
    CustomProp {
        name: "--moss-hero-mobile-band",
        owner: "moss-hero",
        default: "min(45vb, 320px)",
        description: "Under `mobile=overlay`, the height of picture kept clear above the words on a phone, so that long words never cover the whole picture. Raise it for a subject that needs more room, or lower it toward `0px` for a short caption.",
    },
    CustomProp {
        name: "--moss-header-scroll-duration",
        owner: "body > header",
        default: "0.2s",
        description: "How long the header takes to slide out of view and back under `[site].header_scroll = \"hide\"`. Not applied under reduced motion, where the header stays.",
    },
    CustomProp {
        name: "--moss-header-scroll-ease",
        owner: "body > header",
        default: "ease-out",
        description: "The easing of that slide, any CSS timing function.",
    },
    CustomProp {
        name: "--moss-header-height",
        owner: "html",
        default: "4.5rem until measured",
        description: "The header's height in px, written by the site runtime on a site with `[site].header_scroll` set; the root's `scroll-padding-top` is this plus a small gap, so a heading reached by a link is not left under the sticky header. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-callout-fold-duration",
        owner: "details.callout",
        default: "0.4s",
        description: "How long a folded callout's answer takes to open or close. Browsers without animated `<details>` content, and readers who ask for reduced motion, get no motion at all.",
    },
    CustomProp {
        name: "--moss-callout-fold-ease",
        owner: "details.callout",
        default: "cubic-bezier(0.19, 1, 0.22, 1)",
        description: "The easing of that motion, any CSS timing function: an expo ease-out by default.",
    },
    CustomProp {
        name: "--moss-controls-display",
        owner: ".nav-icons",
        default: "flex",
        description: "`none` takes away the controls (search, language links, theme toggle) that stand loose at the top of a `chrome: none` page or a site with no header, and the room the title's first line keeps for them: `body[data-chrome=\"none\"] { --moss-controls-display: none; }`. Hiding `.nav-icons` itself leaves that room empty.",
    },
    CustomProp {
        name: "--moss-sidenote-reserve",
        owner: "body",
        default: "0px",
        description: "Width of the gutter kept on the right for margin sidenotes, which is the width of the note column. The page gives up only what the window is short of fitting it: nothing from about 1316px up, where a centred column has margin enough. On a site with footnotes moss sets it on a wide screen, on every page except the front page, full-width pages and sidebar pages, where notes open from the bottom of the window at any width. Set it to widen or narrow the note column. On a site without footnotes it keeps a gutter nothing fills.",
    },
    CustomProp {
        name: "--moss-eyebrow-separator",
        owner: ".moss-eyebrow",
        default: "\" · \"",
        description: "The text drawn between the fields of the eyebrow line above a page title, as a CSS string. The markup puts only a space between fields, which this string's own spaces absorb, so give it spaces on both sides: `\" / \"` for a slash, or `\" \"` for a plain space.",
    },
    CustomProp {
        name: "--moss-field-group-separator",
        owner: ".moss-field-group",
        default: "\" · \"",
        description: "The text drawn between the parts of a declared field group, as a CSS string. The markup puts one space between the parts, which this string's own spaces absorb, so give it spaces on both sides, as for `--moss-eyebrow-separator`. A part with no value is not in the markup, so it takes its separator with it.",
    },
    CustomProp {
        name: "--moss-hint-x",
        owner: "[data-tooltip]",
        default: "0px",
        description: "How far a hover hint is moved from the start edge of its button so that it stays inside the window. moss's script sets it on each hover or focus. Not a theme hook: a hand-set value is overwritten on the next hover.",
    },
    CustomProp {
        name: "--moss-path-columns",
        owner: ".moss-breadcrumb-menu",
        default: "1",
        description: "How many columns a folder's panel has at most: the number of folders with pages among its rows, up to four. moss's script sets it on each open, in the header and in the floating bar. Not a theme hook: a hand-set value is overwritten on the next open.",
    },
    CustomProp {
        name: "--moss-hint-max-w",
        owner: "[data-tooltip]",
        default: "calc(100vw - 24px)",
        description: "The widest a hover hint may be before its text wraps. moss's script sets it on each hover or focus, from the window's width without the scrollbar. Not a theme hook: a hand-set value is overwritten on the next hover.",
    },
    CustomProp {
        name: "--moss-grid-ratio",
        owner: "moss-grid",
        default: "repeat(N, minmax(0, 1fr))",
        description: "Column widths of a `:::grid`, as a `grid-template-columns` value. moss sets it from the ratio the author writes: `:::grid 2 1:2` gives `minmax(0, 1fr) minmax(0, 2fr)`. Without a ratio the columns are even. A theme that sets it replaces the author's ratio at every width.",
    },
    CustomProp {
        name: "--moss-gallery-row-height",
        owner: "moss-gallery",
        default: "16rem",
        description: "Height of each row in a `:::gallery rows` (the justified layout). Every photo in a row is scaled to this height, so the row's widths fill the container and each photo keeps its proportions. Set it on the gallery or on an ancestor; a narrow screen (600px and under) overrides a value set on an ancestor with 0.32 of the page column's width, at most 9rem, so that two 4:3 photos share a row.",
    },
    CustomProp {
        name: "--moss-gallery-gap",
        owner: "moss-gallery",
        default: "6px",
        description: "Space between photos in a `:::gallery rows` block, on both the row and the column axis. The grid layout keeps its own gap; this only applies to the justified rows.",
    },
    CustomProp {
        name: "--moss-grid-scroll-peek",
        owner: "moss-grid",
        default: "2.5rem",
        description: "Exact width of the next card's visible slice at the edge of a scrolling row (`:::grid N {scroll}`) — how much of it shows, not an approximation. moss solves the row's `grid-auto-columns` so `data-columns` cards fit fully and precisely this much of the next one peeks past the edge. Raise it for a more insistent hint, lower it toward `0` to hide the cue.",
    },
    CustomProp {
        name: "--moss-container-padding-narrow",
        owner: ":root",
        default: "1.5rem",
        description: "The page's side gutter below 48rem, a phone. `--moss-container-padding` (`2rem`) is the gutter from 48rem up; below it moss uses this value instead. Set this, on `:root`, to change the phone gutter alone (`1rem` for 16px) without touching the desktop gutter. Setting `--moss-container-padding` itself still changes the gutter at every width.",
    },
    CustomProp {
        name: "--moss-font-section",
        owner: "article",
        default: "var(--moss-font-body)",
        description: "Face of the section headings in a page's text (`#`, `##`, `###` in the body). They use the body face; `--moss-font-heading` sets the page's title, a folder's title and a card's title. Set this to give the section headings a face of their own, for example `var(--moss-font-heading)` for serif sections.",
    },
    CustomProp {
        name: "--moss-font-reading",
        owner: "article",
        default: "unset (the article inherits the page's face)",
        description: "Face of a page's running text: its paragraphs, lists, quotes, tables and captions. Unset, the article inherits the page's face; set this for a reading face apart from the interface, for example `var(--moss-font-heading)` for a serif text under a sans interface. The date line, byline, cards, forms and section headings keep their own faces.",
    },
    CustomProp {
        name: "--moss-collage-gap",
        owner: "moss-grid",
        default: "6px",
        description: "Gap between the tiles of a collage (`:::grid {collage}`), the same in both directions at every width.",
    },
    CustomProp {
        name: "--moss-collage-lead",
        owner: "moss-grid",
        default: "6fr (4fr for an upright lead)",
        description: "Width of a collage's lead column on a wide screen, against six `1fr` columns for the other tiles. Unset, it is `6fr`, half the collage, or `4fr` when the lead cell is `data-upright` (a picture taller than wide). Setting it fixes the width whatever the lead holds.",
    },
    CustomProp {
        name: "--moss-collage-row",
        owner: "moss-grid",
        default: "216px (160px at 8 or 9 tiles, 180px under 1024px, 300px at 3 or 4)",
        description: "Least height of each collage row on a wide screen. A row is never shorter; it grows only when a quote or other text in it needs more room, never for a picture, whose media is absolutely placed.",
    },
    CustomProp {
        name: "--moss-collage-span",
        owner: "moss-grid-card",
        default: "set by the build",
        description: "How many of the six columns right of the lead a collage tile takes on a wide screen, written by the build into the tile's `style`. Read-only for a theme: a row's spans sum to six.",
    },
    CustomProp {
        name: "--moss-grid-parts",
        owner: "moss-grid-card",
        default: "1",
        description: "How many tracks each card of a `:::grid {rows=equal}` spans: the most children (picture, title, text, list, a fenced `{.class}` block, …) any card in the grid has once it is rendered, written by the build into the grid's `style`. A raw-HTML or fenced wrapper around a whole card counts as one. Read-only for a theme.",
    },
    CustomProp {
        name: "--moss-grid-part-gap",
        owner: "moss-grid-card",
        default: "10px",
        description: "The space between the parts of one card in a `:::grid {rows=equal}`. It is also the grid's row gap there, so a theme's own `gap` on such a grid does not set it (the part gap wins, `!important`): set `--moss-grid-card-gap` for the space between cards.",
    },
    CustomProp {
        name: "--moss-grid-card-gap",
        owner: "moss-grid-card",
        default: "the grid's usual row gap",
        description: "The space between the rows of cards in a `:::grid {rows=equal}`, written as a top margin on every card below the first row. Needed because the grid's own row gap is the gap between a card's parts there (`--moss-grid-part-gap`). A value below the part gap is raised to the part gap.",
    },
    CustomProp {
        name: "--moss-collage-span-sm",
        owner: "moss-grid-card",
        default: "set by the build",
        description: "How many of six columns a collage tile takes on a phone, written by the build into the tile's `style`: 6 for a quote or other text, which takes a full row at its own height; 2 for a picture (square), and 3 (4:3) or 6 (3:2) for the pictures of a short last row. Read-only for a theme.",
    },
    CustomProp {
        name: "--moss-link-color",
        owner: "article",
        default: "var(--moss-color-text)",
        description: "Colour of a link in a page's text (`article a`, not a button). Links rest in the text colour and are underlined; set this to accent them, for example `--moss-link-color: var(--moss-color-accent)`.",
    },
    CustomProp {
        name: "--moss-link-hover-color",
        owner: "article",
        default: "var(--moss-color-accent)",
        description: "Colour of a link in a page's text under the pointer or with focus. In the dark theme the default is `--moss-color-accent-hover`. A theme that accents its resting links sets this to a different colour, for example `var(--moss-color-accent-hover)`, so a hover or focus still shows.",
    },
    CustomProp {
        name: "--moss-font-body-han",
        owner: ":root",
        default: "-apple-system, BlinkMacSystemFont, 'Helvetica Neue', 'Moss PingFang SC', 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', 'Noto Sans SC', 'WenQuanYi Micro Hei', sans-serif",
        description: "The Han-first body stack, which `--moss-font-body` takes on a Chinese, Japanese or Korean page; on a `zh-Hant` page its Traditional faces come first. Set on every page's root, so a theme font for those pages stands in front of it: `html:is([lang|=\"zh\"], [lang|=\"ja\"], [lang|=\"ko\"]) { --moss-font-body: 'Your Face', var(--moss-font-body-han); }`.",
    },
    CustomProp {
        name: "--moss-font-heading-han",
        owner: ":root",
        default: "'Source Han Serif SC', 'Noto Serif CJK SC', 'Songti SC', 'STSongti', 'NSimSun', 'SimSun', 'Source Serif 4', 'Source Serif Pro', 'Times New Roman', Times, serif",
        description: "The Han-first heading stack, which `--moss-font-heading` takes on a Chinese, Japanese or Korean page; on a `zh-Hant` page its Traditional faces come first. Set on every page's root, so a theme font for those pages stands in front of it, as with `--moss-font-body-han`.",
    },
    CustomProp {
        name: "--moss-font-cjk",
        owner: "moss-quote",
        default: "var(--moss-font-heading-han)",
        description: "Face of a collage quote tile whose words are Chinese or Japanese (`data-script=\"cjk\"`, written by the build), set at 17px to 21px with wide tracking. The default is the Han heading stack, on a page in any language, whose serifs follow the page's Traditional or Simplified setting. `--moss-font-quote`, when set, wins.",
    },
    CustomProp {
        name: "--moss-font-quote",
        owner: "moss-quote",
        default: "var(--moss-font-body)",
        description: "Face of a quote cell's words (`figure.moss-quote`). Unset, the body face, whose stack already carries the CJK faces, so a quote in Chinese needs no markup.",
    },
    CustomProp {
        name: "--moss-grid-beside",
        owner: "moss-grid-card",
        default: "9rem",
        description: "Width of the picture beside the words in a `:::grid 1` cell that opens with an uncaptioned picture; at most 5.5rem in a cell of 34rem or narrower. A theme that sets `display` on such a cell turns the picture's float off and also resets `margin-inline-start` on the cell's other parts.",
    },
    CustomProp {
        name: "--moss-grid-image-ratio",
        owner: "moss-grid-card",
        default: "1 / 1",
        description: "Aspect ratio of images inside a `:::grid`. Set to the source art's own ratio when the image is a designed artifact whose edges carry meaning (a poster, a titled tile) rather than a photograph.",
    },
    CustomProp {
        name: "--moss-grid-image-radius",
        owner: "moss-grid-card",
        default: "8px",
        description: "Corner radius of grid images. `50%` makes circular portraits; `0` suits art that has its own designed corners.",
    },
    CustomProp {
        name: "--moss-grid-image-fit",
        owner: "moss-grid-card",
        default: "cover",
        description: "`object-fit` for grid images. `contain` letterboxes onto the surface colour instead of cropping — the right choice for typographic work, where a crop costs words rather than scenery.",
    },
    CustomProp {
        name: "--moss-share-card-bg",
        owner: ":root",
        default: "the theme's --moss-color-bg, else #faf8f5",
        description: "Ground of the card moss draws for a link preview when a page has no picture of its own. Read by the build, not by a stylesheet, from the theme's `:root`; any opaque colour. Set it when the card should not be moss's paper, for example a dark site's night.",
    },
    CustomProp {
        name: "--moss-share-card-ink",
        owner: ":root",
        default: "the theme's --moss-color-text, else #1a1816",
        description: "Title colour of the link-preview card. Read by the build from the theme's `:root`.",
    },
    CustomProp {
        name: "--moss-share-card-muted",
        owner: ":root",
        default: "the theme's --moss-color-muted, else the ink at 65%",
        description: "Site-name colour of the link-preview card. Read by the build from the theme's `:root`. The card's face is the lead family of `--moss-font-heading` when the theme hosts it as a `.ttf` or `.otf` (a `.ttf` of the same name beside a `.woff2` counts); otherwise Inter, and the build says which file to add.",
    },
    CustomProp {
        name: "--moss-share-card-picture",
        owner: ":root",
        default: "none",
        description: "A picture in `.moss/theme/` (`url(\"card.jpg\")`) filling the link-preview card's full height at its inline end, as wide as its shape at 630px, at most 540px (cropped about its middle beyond that). A horizontal title card only; a page's own picture still makes its own card.",
    },
    CustomProp {
        name: "--moss-share-card-logo",
        owner: ":root",
        default: "none",
        description: "A logo in `.moss/theme/` (`url(\"logo.svg\")`, SVG or a picture) that signs the link-preview card in place of the site name: at the card's foot, at most 112px high and 480px wide (48px high on a card that frames the page's picture). A vertical card keeps the site name.",
    },
    CustomProp {
        name: "--moss-card-cover-ratio",
        owner: "moss-card-cover",
        default: "4 / 3",
        description: "Aspect ratio of the cover pictures in a folder listing, as `--moss-grid-image-ratio` is for a `:::grid`. Set it to the pictures' own ratio when their edges carry meaning. `auto` gives each picture cover its own shape, uncropped; a video or iframe cover needs a ratio. On a page set in vertical type the default is `3 / 4`.",
    },
    CustomProp {
        name: "--moss-card-cover-fit",
        owner: "moss-card-cover",
        default: "cover",
        description: "`object-fit` for card covers. `contain` for artwork whose edges carry meaning; `cover` stays right for photography.",
    },
    CustomProp {
        name: "--moss-picture-ground",
        owner: "moss-card-cover",
        default: "var(--moss-color-surface)",
        description: "The colour behind a picture that does not fill its box: a card cover fitted with `contain` or `auto`, a card's empty cover slot, and a collage picture shown whole. One setting gives every such picture the same ground.",
    },
    CustomProp {
        name: "--moss-card-pictures-ratio",
        owner: "moss-card-pictures",
        default: "5 / 3",
        description: "Aspect ratio every picture in a summary row's strip (`pictures:N`) is cropped to. `--moss-card-cover-fit` applies to the strip too.",
    },
    CustomProp {
        name: "--moss-stream-media-max",
        owner: "moss-stream-body",
        default: "28rem",
        description: "Tallest a picture or video may be inside a `style:stream` listing, so a tall photograph cannot fill the column.",
    },
    CustomProp {
        name: "--moss-marquee-speed",
        owner: "moss-marquee-track",
        default: "60",
        description: "How fast a marquee strip (`motion:marquee`, `:::gallery marquee`) slides, in pixels per second, as a bare number. A long strip and a short one move at the same pace.",
    },
    CustomProp {
        name: "--moss-marquee-duration",
        owner: "moss-marquee-track",
        default: "40s",
        description: "The time one loop of a marquee takes. moss's script sets it on each strip from its width and `--moss-marquee-speed`; set `--moss-marquee-speed` instead of this.",
    },
    CustomProp {
        name: "--moss-marquee-hover",
        owner: "moss-marquee-track",
        default: "paused",
        description: "`animation-play-state` of a marquee under the pointer: `paused` (the default, so a reader can stop it) or `running` to keep it moving. Focus inside the strip always pauses it.",
    },
    CustomProp {
        name: "--moss-marquee-item-width",
        owner: "moss-card-pictures",
        default: "clamp(12rem, 28vw, 22rem)",
        description: "Width of each picture in a sliding summary-row strip; `--moss-card-pictures-ratio` sets its height.",
    },
    CustomProp {
        name: "--moss-marquee-height",
        owner: "moss-gallery",
        default: "14rem",
        description: "Height of the pictures in a `:::gallery marquee`; each keeps its own proportions, so its width follows.",
    },
    CustomProp {
        name: "--moss-card-pictures-gap",
        owner: "moss-card-pictures",
        default: "var(--moss-space-xs)",
        description: "Space between the pictures of a summary row's strip.",
    },
    CustomProp {
        name: "--moss-card-min",
        owner: "moss-cards",
        default: "280px",
        description: "Minimum column width in the auto-filled card grid. Lower it for denser grids of short items, raise it to force fewer, wider cards. Set it on `:root` for every grid or on a grid for that one; with none set, the grid picks a width by its sort order.",
    },
    CustomProp {
        name: "--moss-cover-color",
        owner: "moss-card",
        default: "var(--moss-bg, var(--moss-color-bg, #fff))",
        description: "Background behind card content when the card carries `data-cover-color`. moss does not set this itself: it publishes each card's colour from the cover image's dominant colour as `--item-cover-color` and paints with `var(--moss-cover-color, var(--item-cover-color))`, so a theme that sets `--moss-cover-color` (on `:root`, or on `.moss-card`) wins over the extracted tint — set it to `transparent` to opt out of the tint entirely. The same `--item-cover-color` is published on a `.moss-grid-card` whose cell opens with an image, where moss paints nothing, so a hand-built cell can wear the same band with `background: var(--moss-cover-color, var(--item-cover-color))`.",
    },
    CustomProp {
        name: "--moss-cover-ink",
        owner: "moss-card",
        default: "#fff",
        description: "Text colour on a card's tinted content band (title, and the kicker, meta and description derived from it at 75%, 70% and 85% opacity), and on the text block of a hero stacked below its image on a phone. Pairs with `--moss-cover-color`: `--moss-cover-color: transparent; --moss-cover-ink: var(--moss-color-text)` gives plain cards on the page background with readable text and no class selectors. Set it on `:root`, or on `.moss-card` for one scope.",
    },
    CustomProp {
        name: "--moss-poster-scrim",
        owner: "moss-cards",
        default: "linear-gradient(rgb(0 0 0 / 0), rgb(0 0 0 / 0.6) 2.5rem, rgb(0 0 0 / 0.8))",
        description: "The shade under a poster card's words (`style:poster`), drawn over the lower edge of its picture so the words stay readable over any picture. Set it on `.moss-cards[data-poster]`.",
    },
    CustomProp {
        name: "--moss-poster-ink",
        owner: "moss-cards",
        default: "#fff",
        description: "The colour of a poster card's words (`style:poster`) over its picture. Change it together with `--moss-poster-scrim`, keeping 4.5:1 between them.",
    },
    CustomProp {
        name: "--moss-header-bg",
        owner: "body > header",
        default: "transparent",
        description: "Background of the site header's band. Unset, the header has none. A page whose opening hero or full-width band says `header=over` keeps its header transparent over the photo whatever this is set to, so a theme that only sets this token never needs to know about `header=over`. Set it on `:root`, with its dark-mode pair under `:root[data-theme=\"dark\"]`.",
    },
    CustomProp {
        name: "--moss-header-ink",
        owner: "body > header",
        default: "var(--moss-color-text-secondary)",
        description: "Colour of the nav links in the header, and of the site name beside them (whose own default is `var(--moss-color-text)`). Hover and the current page keep the accent colour. The opened phone menu takes it too, unless `--moss-menu-ink` is set. Under `header=over` the links take the light colour of the photo whatever this is set to. Use it with `--moss-header-bg` so the text stays readable on the band.",
    },
    CustomProp {
        name: "--moss-header-rule",
        owner: "body > header",
        default: "var(--moss-border-light)",
        description: "Colour of the hairline under the header's navigation. Set it to `transparent` when `--moss-header-bg` gives the header a band, since the band's own edge already divides it from the page; the hairline would otherwise draw inside the band.",
    },
    CustomProp {
        name: "--moss-menu-bg",
        owner: ".nav-links",
        default: "var(--moss-header-bg, var(--moss-color-bg))",
        description: "Background of the opened phone menu, the full-screen sheet that replaces the nav links below 20rem (320px). It follows the header's band, so with `--moss-header-bg` set the sheet matches it and the header's own rule is the only line between them. Keep it opaque: the page behind must not show through.",
    },
    CustomProp {
        name: "--moss-menu-ink",
        owner: ".nav-links",
        default: "var(--moss-header-ink, var(--moss-color-text))",
        description: "Colour of the links in the opened phone menu. The current page keeps the interface accent colour. Set it with `--moss-menu-bg` so the links stay readable on the sheet.",
    },
    CustomProp {
        name: "--moss-menu-link-size",
        owner: ".nav-links",
        default: "1.875rem",
        description: "Font size of the links in the opened phone menu, set in the heading font. The links stay in one column, flush left on the page gutter, and a label too long for the width wraps.",
    },
    CustomProp {
        name: "--moss-footer-bg",
        owner: "footer.container",
        default: "transparent",
        description: "Background colour of the site footer's band, which runs the full page width although the footer's content stays in its column. It takes a colour, not a gradient or image. Unset, the footer has none. Set it on `:root`, with its dark-mode pair under `:root[data-theme=\"dark\"]`.",
    },
    CustomProp {
        name: "--moss-footer-ink",
        owner: "footer.container",
        default: "var(--moss-color-muted)",
        description: "Colour of the text, links and headings in the footer. Hover and focus keep the accent colour; the colophon keeps its own at rest, and its mark takes this colour when reached for. The footer's own text defaults to `var(--moss-color-muted)`, its authored links to `var(--moss-color-accent)` and its headings and generated link list to `var(--moss-color-text)`; setting this replaces all of them with one colour. Use it with `--moss-footer-bg` so the text stays readable on the band.",
    },
    CustomProp {
        name: "--moss-footer-rule",
        owner: "footer.container",
        default: "var(--moss-border-light)",
        description: "Colour of the hairline at the top of the footer and of any horizontal rule (`---`) inside it, which is a plain line in the footer rather than the three-dot ornament. Set it to `transparent` when `--moss-footer-bg` gives the footer a band, since the band's own edge already divides it from the page.",
    },
    CustomProp {
        name: "--moss-footer-end",
        owner: "footer.container",
        default: "var(--moss-space-2xl)",
        description: "The space at the very end of the page, below the footer's last content. moss's mark keeps it below the footer's line when it sits on that line, and puts the same space above itself when it closes the footer on its own row; the footer keeps it when a theme hides the mark. Set it to `0` when the footer ends on a picture that should touch the page end; the value is smaller on a phone.",
    },
    CustomProp {
        name: "--moss-bg",
        owner: "moss-card",
        default: "var(--moss-color-bg, #fff)",
        description: "Fallback background in the `--moss-cover-color` chain, for a scope that wants a different neutral than the site background without redefining the `--moss-color-bg` token.",
    },
    CustomProp {
        name: "--moss-sheet-away",
        owner: "moss-footnotes-lifted",
        default: "1",
        description: "How far the lifted footnote sheet is from its place at the end of the page: 1 is away, 0 is in place. moss's script sets it as the page scrolls and removes it when the sheet closes. Not a theme hook: a hand-set value is overwritten.",
    },
    CustomProp {
        name: "--moss-nav-toggle-size",
        owner: ":root",
        default: "2.25rem",
        description: "The box of the header's search, language and theme buttons (the language toggle takes its height only). On a phone a breadcrumb header holds each of its rows at this height too, so the trail and the links stay the buttons' height and moving the buttons up beside the trail shifts nothing below; a theme that resizes the buttons sets it here rather than on each button.",
    },
    CustomProp {
        name: "--moss-nav-link-gap",
        owner: ".nav-links",
        default: "var(--_nav-link-gap)",
        description: "Space between the header's links, and how far the logo's spacer reaches back over it. Unset, it grows with the window from `--moss-space-sm` to `--moss-space-md`, and 19px on a phone or touch screen. Set it on `:root`, inside a media query for some widths only, rather than the links' `column-gap`, which leaves the spacer misplaced.",
    },
    CustomProp {
        name: "--moss-nav-menu",
        owner: ":root",
        default: "sheet below 20rem, unset above",
        description: "`sheet` folds the header's links into a sheet behind a menu button. moss sets it below 20rem; a theme turns the sheet on at its own breakpoint with one line in its own media query, `@media (max-width: 48rem) { :root { --moss-nav-menu: sheet; } }`, or off with any other value, and writes no sheet rules. A browser without style queries keeps the links in the header row.",
    },
    CustomProp {
        name: "--moss-nav-phone",
        owner: ".nav-content",
        default: "unset",
        description: "`1` where the header is wider than 20rem and narrower than 48rem, unset elsewhere: there moss first tries to keep the header on one row by drawing its gaps in. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-nav-width",
        owner: ".main-nav",
        default: "var(--moss-content-width)",
        description: "Width of the header and floating navigation, including the gutters. Defaults to the page's reading column. With a sidebar, it spans both columns. For a consistent width across pages, set `body { --moss-nav-width: var(--moss-site-max-width); }` in the theme.",
    },
    CustomProp {
        name: "--moss-escape",
        owner: "[data-width]",
        default: "100%",
        description: "Width a `data-width` block escapes to. moss sets it per keyword (`wide`, `page`, `screen`); set it directly for a width the keywords do not cover. Always clamped by `min(…, 100cqi)`, so a narrow viewport stays safe. Under vertical typesetting the tokens are inert: every band stays in the column, which is already the full measure.",
    },
    CustomProp {
        name: "--moss-success",
        owner: "moss-input-feedback",
        default: "#10b981",
        description: "Colour of a success message under a form field.",
    },
    CustomProp {
        name: "--moss-error",
        owner: "moss-input-feedback",
        default: "#c85450",
        description: "Colour of an error message under a form field, and of comment-thread error states. The message of a one-line subscribe form does not read it; colour `.moss-subscribe-form .moss-form__status` in the theme.",
    },
    CustomProp {
        name: "--moss-radius-md",
        owner: "moss-subscribe",
        default: "0.5rem",
        description: "Corner radius of the subscribe card. Set to `0` for a square-cornered form that matches a flat theme.",
    },
    CustomProp {
        name: "--moss-mark-paint",
        owner: "moss-mark",
        default: "var(--moss-mark-ink)",
        description: "What the mark's black half is painted with. Unset, it takes the ink for the ground it is on — black on paper, a held-back near-white on dark, where a solid mass at full white out-weighs the name beside it — so a surface that wants the mark inked sets nothing. Set it to quiet the mark or give it a colour of its own; the colophon sets `currentColor`, which rests the mark in the credit's own grey and takes the ink back on hover. Set `--moss-mark-drop-paint` with it: a grey mark beside a green drop is a broken mark, not a quiet one.",
    },
    CustomProp {
        name: "--moss-mark-drop-paint",
        owner: "moss-mark",
        default: "var(--moss-mark-drop)",
        description: "The same for the mark's green, the far-end ink the eye weighs. Unset, it takes the ground's drop colour (`#4f7031` on paper, lifted to `#a3d483` on dark). Reach for this pair rather than `opacity` whenever a surface wants the mark quieter: opacity bleaches the green to a sage grey while the black half merely fades, and the two-tone reading is the design.",
    },
    CustomProp {
        name: "--moss-mark-fade",
        owner: "moss-mark",
        default: "0s",
        description: "How long the mark takes to change colour. The default snaps, which is what a surface that never recolours it wants. Give it a duration where the paint changes on hover or focus, so the mark fades rather than snaps — the colophon sets 240ms, the duration its wording fades out on.",
    },
    CustomProp {
        name: "--moss-colophon-mark-ink",
        owner: "moss-colophon-icon",
        default: "var(--moss-footer-ink, var(--moss-mark-ink))",
        description: "The colour the colophon's mark takes for its black half when it shows in colour, as when the credit is reached for. It is the footer's ink when the theme sets one, so the mark reads on a dark footer band, and moss's own ink otherwise. A theme sets `--moss-footer-ink`, not this.",
    },
    CustomProp {
        name: "--moss-colophon-mark-drop",
        owner: "moss-colophon-icon",
        default: "var(--moss-footer-ink, var(--moss-mark-drop))",
        description: "The same for the mark's green: the footer's ink when the theme sets one, the ground's drop colour otherwise. A theme sets `--moss-footer-ink`, not this.",
    },
    CustomProp {
        name: "--moss-place-marker",
        owner: "moss-places-marker",
        default: "#2d5a2d",
        description: "Colour of the places explorer's markers: the dots, the counts on clusters, and the ring a cluster opens into. A static place map's dots take it too, so one value recolours both.",
    },
    CustomProp {
        name: "--moss-place-map-ar",
        owner: "moss-place-map",
        default: "3 / 2",
        description: "Aspect ratio of a static place map. moss sets it on a figure drawn over a historical layer (`data-map-cut`), so the figure is cut to the part of the frame the layer covers; read-only for a theme, which sizes the map through its container instead.",
    },
    CustomProp {
        name: "--moss-place-focus",
        owner: "moss-place-map",
        default: "#1b4fd8",
        description: "Colour of the ring around a linked dot of a static place map while it has keyboard focus. Keep at least 3:1 against the land.",
    },
    CustomProp {
        name: "--moss-place-marker-casing",
        owner: "moss-places-marker",
        default: "#ffffff",
        description: "Colour of the ring around a marker's dot and a group's badge. The page background by default, so that markers close together still read as separate dots.",
    },
    CustomProp {
        name: "--moss-place-water",
        owner: "moss-places-viewport",
        default: "#dbe7ea",
        description: "Colour of the water behind the places explorer until its map has loaded. `.moss-place-map` already carries the site's light and dark values.",
    },
    CustomProp {
        name: "--moss-place-tile-opacity",
        owner: "moss-places-tiles",
        default: "0",
        description: "How far the places explorer's regional map detail has faded in over the world map. The script sets it from the zoom. Not a theme hook: a hand-set value is overwritten.",
    },
    CustomProp {
        name: "--moss-place-world-detail",
        owner: "moss-places-viewport",
        default: "1",
        description: "How much of the built-in world map's detail (sea-floor and relief bands, urban areas, rivers) the explorer shows: 1 down to its clean depth, falling to 0 past it, where only the flat land and water tones remain instead of enlarged shapes the data cannot support. Written by the explorer from the camera's zoom on every settle; detail layers are unaffected. Not a theme hook: a hand-set value is overwritten.",
    },
    CustomProp {
        name: "--moss-place-land",
        owner: "moss-places-viewport",
        default: "#e3e6d5",
        description: "The flat land tone of the world map, which stays once its detail has faded past the clean depth. `.moss-place-map` already carries the site's light and dark values; the default here matches the light one.",
    },
    CustomProp {
        name: "--moss-place-river-scale",
        owner: "[data-map-layer=\"rivers\"]",
        default: "1",
        description: "Scale on the width of the rivers in the places explorer, so that they stay equally thin at every zoom. The script sets it. Not a theme hook: a hand-set value is overwritten.",
    },
    CustomProp {
        name: "--moss-section-color",
        owner: "body",
        default: "unset",
        description: "The accent colour of the section a page sits in, written by moss as an inline style on `<body>` (and on a listing card for such a page, on the card's root element) when a folder's home page declares `color:`; the nearest coloured ancestor folder wins, and an ordinary page's own `color:` replaces it for that page alone. No moss style reads it, so nothing changes until a theme does: `var(--moss-section-color, var(--moss-color-accent))`. Not set on pages outside any coloured folder, so always give `var()` a fallback.",
    },
    CustomProp {
        name: "--moss-section-text",
        owner: "body",
        default: "unset",
        description: "A readable text colour for the section accent: the hue of `--moss-section-color`, adjusted until it reaches 4.5:1 contrast (WCAG 2) against moss's default page background, with one value for the light theme and one for the dark, switching with `data-theme` like moss's own colour tokens. A colour that already passes is used unchanged. moss derives it at build time and writes the two variants (`--moss-section-text-light`, `--moss-section-text-dark`) beside `--moss-section-color`, on `<body>` and on a listing card for the page; the default stylesheet picks the one for the current theme. Write `color: var(--moss-section-text, var(--moss-color-text))`. The guarantee is against moss's default `--moss-color-bg`: a theme that repaints the page background checks its own contrast. Not set on pages outside any coloured folder, so always give `var()` a fallback.",
    },
    CustomProp {
        name: "--moss-section-text-light",
        owner: "body",
        default: "var(--moss-color-text)",
        description: "The light-theme variant of `--moss-section-text`, written by moss as an inline style on `<body>` and on a listing card, beside `--moss-section-color`, when a folder's home page declares `color:`. The default stylesheet copies the variant for the current theme into `--moss-section-text`; a theme should read `--moss-section-text` instead of this.",
    },
    CustomProp {
        name: "--moss-section-text-dark",
        owner: "body",
        default: "var(--moss-color-text)",
        description: "The dark-theme variant of `--moss-section-text`, written by moss as an inline style on `<body>` and on a listing card, beside `--moss-section-color`, when a folder's home page declares `color:`. The default stylesheet copies the variant for the current theme into `--moss-section-text`; a theme should read `--moss-section-text` instead of this.",
    },
    CustomProp {
        name: "--moss-sidenote-inset",
        owner: "body",
        default: "0px",
        description: "How much width the page gives up on the right for the sidenote gutter, worked out from `--moss-sidenote-reserve` and applied as `<body>` padding. The places explorer's full-width figure adds it back, so the map still reaches the window's edge. Not a theme hook: set `--moss-sidenote-reserve` instead.",
    },
    CustomProp {
        name: "--moss-nav-controls",
        owner: "body",
        default: "2.25rem",
        description: "How wide the controls (`.nav-icons`) of a page with no header are in a row: the room the first line of the page title keeps for them at the top. Measured and set by moss's script. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-nav-title-line",
        owner: "body",
        default: "unset",
        description: "Where the centre of the page title's first line is, in px, on a page with no header: at the top of the page the controls (`.nav-icons`) stand centred on it. Measured and set by moss's script; unset on a page with no title. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-nav-controls-guess",
        owner: "body",
        default: "3rem",
        description: "The room the page title's first line keeps for the headerless controls before the site runtime has measured them, or without scripting: 3rem for each control (one, two or three), more than any of them takes. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-row-flow",
        owner: "body > header",
        default: "auto",
        description: "The header's height at rest, in px, which it keeps in the page's flow while it returns as a row on scroll up, so the page does not jump. Measured and set by moss's script. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-row-start",
        owner: "body > header",
        default: "var(--moss-container-padding)",
        description: "Where the header's words start, in px from the window's left edge, while the header returns as a row on scroll up: the row keeps them where the page had them. Measured and set by moss's script. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-row-end",
        owner: "body > header",
        default: "var(--moss-container-padding)",
        description: "How far the header's words end from the window's right edge, in px, while the header returns as a row on scroll up. Measured and set by moss's script. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-row-ground",
        owner: "body > header",
        default: "var(--moss-color-bg)",
        description: "The returning row's background: the header's own when it is opaque, else the page's. Read and set by moss's script. Not a theme hook: style the header's background instead.",
    },
    CustomProp {
        name: "--moss-contents-inset",
        owner: "body",
        default: "32px",
        description: "How far the contents ruler stands from the window's left edge (its dashes start one `--moss-contents-pad` further in, where the headerless controls under the ruler start too). The lens's fade is placed from it. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-pad",
        owner: "body",
        default: "8px",
        description: "The contents ruler list's own side padding, which its hit strips reach back across. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-dash",
        owner: "body",
        default: "18px",
        description: "The length of a section's dash on the contents ruler and in the sections panel. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-sub-dash",
        owner: "body",
        default: "8px",
        description: "The length of a sub-section's dash on the contents ruler and in the sections panel. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-indent",
        owner: "body",
        default: "12px",
        description: "How far a sub-section steps in on the open contents ruler and in the sections panel. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-sub-step",
        owner: "moss-nav-island-menu",
        default: "0px",
        description: "How far a row of the sections panel steps in, set by moss to `--moss-contents-indent` on a sub-section's row. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-lane",
        owner: "body",
        default: "unset",
        description: "The room kept free at the window's left edge for the contents list on a page with `contents: pictures`. Set only on a window at least 64rem wide with a mouse or trackpad, on a horizontal, left-to-right page; the page's column narrows to leave it free. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-page-inline",
        owner: "main > *",
        default: "100vw",
        description: "The width of `main`, set by moss; outside `main` it is 100vw. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-column",
        owner: "body",
        default: "unset",
        description: "The page column before the contents list's lane narrows it: `--moss-content-width` as `body` resolves it, copied so the children of `body` can take the smaller of it and the room the lane leaves. Set only where `--moss-contents-lane` is. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-veil",
        owner: ".moss-contents-ruler-veil",
        default: "var(--moss-color-bg)",
        description: "The colour of the fade behind the open names of a `contents: pictures` list: the background colour of the block under the list's middle (a tinted band, or the page), read by the site runtime each time the list opens. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-gutter",
        owner: "body",
        default: "24px",
        description: "The clear space between the contents list's lane and the text column on a page with `contents: pictures`: part of `--moss-contents-lane`, and where the list's hit strips stop. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-contents-row",
        owner: "body",
        default: "24px",
        description: "The height of one row of the contents ruler, at rest and in its hit strip; the title surfaces and the lens derive their sizes from it. The site runtime assumes 24px, so a theme should leave it.",
    },
    CustomProp {
        name: "--moss-contents-measure",
        owner: ".moss-contents-ruler",
        default: "34ch",
        description: "How wide an open name of a `contents: pictures` ruler may be; a longer title is ended with an ellipsis, never wrapped. A theme may set it on `.moss-contents-ruler`.",
    },
    CustomProp {
        name: "--moss-contents-ink",
        owner: ".moss-contents-ruler-label",
        default: "1",
        description: "How near an open row of a `contents: pictures` list is to the focused one, from 0 to 1, set on its link: the name's ink runs from a floor that keeps every name legible at 0 to full at 1. moss's script sets it while the list is open. Not a theme hook.",
    },
    CustomProp {
        name: "--moss-place-figure-top",
        owner: "article.container > figure[data-moss-places-explorer]",
        default: "0px",
        description: "The places explorer's distance from the top of the page in px, which is the header's height, so that the map fills the window below the header exactly. Measured and set by moss's script, again on resize. Not a theme hook: a hand-set value is overwritten.",
    },
];

/// A `data-*` attribute moss emits on an element that carries no `moss-*` class.
///
/// `<body data-page="home">` is the case that forced this to exist. It is a
/// first-class part of the contract — the only thing that tells a stylesheet
/// which page it is on, and a site's entire front page can hang off it — but
/// `<body>` has no class, so declaring it would have meant inventing a
/// `moss-body` entry for a class moss never emits. That is the orphan-entry
/// problem in miniature: a contract that names selectors moss does not
/// produce teaches agents to target dead ones.
pub struct ScopeAttr {
    /// CSS selector for the element carrying it (e.g. `"body"`).
    pub selector: &'static str,
    /// Attribute name including the `data-` prefix.
    pub name: &'static str,
    /// Allowed values. Empty means free-form.
    pub values: &'static [&'static str],
    /// What it marks, and what to scope to it.
    pub description: &'static str,
}

/// Structural attributes on classless elements. See [`ScopeAttr`].
pub const SCOPE_ATTRS: &[ScopeAttr] = &[
    ScopeAttr {
        selector: "body",
        name: "data-page",
        values: &["home", "404"],
        description: "Present as `home` on the front page of EVERY language the site publishes, not just the site-default locale's — a multilingual site's `zh-hans/` front page carries this exactly like the default-locale one at the root. Scope front-page-only rules to `body[data-page=\"home\"]` rather than to something merely unique to your homepage today — a hero that fills the screen, a suppressed footer, a different nav treatment. Present as `404` on the not-found page written from `404.md`, at both `/404/` and `/404.html`: scope its look to `body[data-page=\"404\"]`, not to its address.",
    },
    ScopeAttr {
        selector: "body",
        name: "data-path",
        values: &[],
        description: "The page's published address, with a leading and trailing slash, exactly as the sitemap and links spell it: `/` on the front page, `/contact/` for a page at that address, `/zh-hans/about/` for a language edition. It is the address as moss writes it, so a folder named `Film & Sound` is `/film-and-sound/`, and characters outside ASCII appear as written, not percent-encoded. It is for a script that needs to know where it runs, not for layout: a theme rule keyed on an address picks a layout the page's writer cannot see, and it breaks when the page is renamed. Write the choice in the page (a shortcode option, `content_width`) and style the structure moss emits.",
    },
    ScopeAttr {
        selector: "body",
        name: "data-section",
        values: &[],
        description: "The url path segment of the folder whose home page sets `color:` for this page: `work` for every page under `/work/`, the nearest coloured folder when they nest. An ordinary page's own `color:` does not change it; only on a page outside any coloured folder is it the page's own name. Absent on pages with no colour at all, and on a site-wide colour set by the front page. Style every coloured section at once with a valueless `body[data-section]` and the section tokens, `var(--moss-section-color)` and `var(--moss-section-text)`, never by a folder's name: `body[data-section=\"work\"]`, like `body[data-path^=\"/work/\"]`, breaks when the folder is renamed, and `moss doctor --surface` reports both.",
    },
    ScopeAttr {
        selector: "blockquote",
        name: "cite",
        values: &[],
        description: "The address of the record a quotation comes from, set when the blockquote's last paragraph begins with an em dash and links to an `http` or `https` address (a grid quote cell takes it from its italic source line). Only the attribute is added: the markup and the source line are as before. Style the cited ones with `blockquote[cite]`.",
    },
    ScopeAttr {
        selector: "body",
        name: "data-chrome",
        values: &["none"],
        description: "The page's `chrome: none`: it is drawn without the site's header, footer and skip link. The controls (search, language, theme) stay at the top of the page and the colophon after it; a theme that wants neither sets `--moss-controls-display: none` on `body[data-chrome=\"none\"]` and hides `body[data-chrome=\"none\"] .moss-colophon`.",
    },
    ScopeAttr {
        selector: "html",
        name: "data-moss-color-scheme",
        values: &["light", "dark"],
        description: "The site's fixed `[site].color_scheme`. Absent in auto mode. Fixed pages omit the theme toggle and ignore the reader's stored theme, OS preference and preview shell theme.",
    },
    ScopeAttr {
        selector: "html",
        name: "data-theme",
        values: &["light", "dark"],
        description: "The resolved colour scheme, set on `<html>` before the first paint by an inline script, from `[site].color_scheme` when fixed to `light` or `dark`, otherwise from the reader's stored choice or their OS preference. So `[data-theme=\"dark\"]` alone is sufficient for dark-mode rules — do not also write an `@media (prefers-color-scheme: dark)` block, which ignores the toggle and will disagree with it.",
    },
    ScopeAttr {
        selector: "article > [data-width]",
        name: "data-width",
        values: &["body", "wide", "page", "screen"],
        description: "Set by block shortcodes, and by a fenced div that carries a width word (`::: {screen}`), to escape the text column. The width resolves through `--moss-escape`, clamped by `min(…, 100cqi)` so a narrow viewport stays safe.",
    },
    ScopeAttr {
        selector: "div[data-text-align]",
        name: "data-text-align",
        values: &["center"],
        description: "Set by a fenced div written `::: {center}`: its words are centred. It sets no width, so it combines with a width word (`::: {wide center}`) or stands alone at the reading width.",
    },
    ScopeAttr {
        selector: "body > header",
        name: "data-header",
        values: &["over"],
        description: "Present on the site header when it lies over the block that opens the page: a hero with `header=over`, or a `screen` band written `::: {screen header=over}`. The header leaves the flow, has no band of its own and passes the pointer through except on its own controls. `data-header-ink` and `data-header-ink-night` (`light` or `dark`) name the ink the build found over the block's pictures in each theme; neither means white over a stronger wash.",
    },
    ScopeAttr {
        selector: "body",
        name: "data-typesetting",
        values: &["vertical"],
        description: "Present as `vertical` when the page is set in vertical CJK writing mode, from `[site] typesetting` in `.moss/config.toml` or a page's `typesetting:` frontmatter. Absent means horizontal. It reorients roughly 50 rules — nav, article flow, scroll direction — so a theme for a vertical site scopes to `body[data-typesetting=\"vertical\"]` rather than reinventing the mode.",
    },
    ScopeAttr {
        selector: "body",
        name: "data-content-width",
        values: &["wide", "full"],
        description: "Present when a page widens its column via `content_width:` frontmatter; absent at the default reading measure. Use it to target the wider column. Navigation keeps the site width unless the theme explicitly ties it to the column.",
    },
    ScopeAttr {
        selector: "main :is(div, h1, h2, h3, h4, h5, h6)",
        name: "data-contents-end",
        values: &[],
        description: "Present on the element an author marked as the end of the page's main sections, with `contents=end` on a fenced div (`::: {screen contents=end}`) or on a heading (`## Proposals {contents=end}`). The contents ruler lists only the sections before it and steps aside once the element's top passes the middle of the window, and returns when the reader scrolls back above it. The sections panel still lists every heading.",
    },
    ScopeAttr {
        selector: "main :is(h1, h2, h3, h4, h5, h6)",
        name: "data-contents-label",
        values: &[],
        description: "The section's short name, from `{contents-label=\"Short name\"}` at the end of its heading (with `{#id}` and `contents=end` in any order). The contents ruler and the sections panel show it instead of the heading's text; the heading itself is unchanged. A name too long for its row is cut at its end with an ellipsis.",
    },
    ScopeAttr {
        selector: "body",
        name: "data-contents",
        values: &["pictures"],
        description: "Present as `pictures` when a page asks, with `contents: pictures` in its frontmatter, for pictures in its contents list: on a wide screen the ruler in the left margin stays the ruler of dashes, and hovering it opens the rows around the pointer like a wheel, each section that has an image showing a small picture of it beside its title; the sections panel carries the same pictures. Absent keeps the plain ruler.",
    },
    ScopeAttr {
        selector: ".moss-eyebrow > span, .moss-subtitle, .moss-key-figure, .moss-facts > div, .moss-field-group > [data-field]",
        name: "data-field",
        values: &[],
        description: "The declared field's name, on each element a placed field draws: each eyebrow span, the subtitle, each key figure and each facts row, and each part of a declared group. Scope one field with `[data-field=\"ja\"]` rather than a selector on the page's address.",
    },
    ScopeAttr {
        selector: ".moss-eyebrow > span, .moss-subtitle, .moss-key-figure, .moss-facts > div, .moss-field-group > [data-field]",
        name: "data-value",
        values: &[],
        description: "On an element a placed `choice` field draws (beside its `data-field`): the slug of the choice's key as written in config, whatever language its label is shown in. Select a page by it with `article:has([data-field=\"mark\"][data-value=\"wanted\"])`. Other field types carry none.",
    },
    ScopeAttr {
        selector: ".moss-credit",
        name: "data-term",
        values: &[],
        description: "The key of the term kind a listing-card credit belongs to (`marks` for `[terms.marks]`), on each credit of a kind with `cards = true`. Pair it with `data-value`.",
    },
    ScopeAttr {
        selector: ".moss-credit",
        name: "data-value",
        values: &[],
        description: "The slug of the credited term, the same one its term page has in its address. `.moss-card:has(.moss-credit[data-term=\"marks\"][data-value=\"wanted\"])` selects every card that credits the term `Wanted`.",
    },
];
