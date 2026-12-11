---
title: Theme reference
url: theme
uid: 5a6a0afc
order: 6
description: "Tokens, component classes, HTML structure, slots."
translationKey: docs-reference-theme
builds_on: ["[[Themes]]"]
cover: false
---

Every name a theme can rely on. The tables come from `moss describe --json`, which prints the same lists from the moss you have installed, and `moss describe --css <selector>` prints moss's own rules for one selector.

## The theme folder

```
my-site/
├── .moss/
│   └── theme/
│       ├── style.css
│       └── script.js
├── index.md
└── ...
```

`style.css` and `script.js` load on every page, with no build step and no setting. moss's own styles sit in cascade layers and `style.css` is loaded after them, outside any layer, so a plain rule beats moss's without `!important`. Preview with the moss app or `moss build . --serve`, which reload on each save. An agent: `moss guide styling`.

The ways a rule reaches, smallest first:

- a token: one `--moss-*` custom property in `:root` restyles every component that reads it:

```css
:root {
  --moss-color-accent: #2d5a2d;
  --moss-font-body: "Inter", -apple-system, sans-serif;
}
```

- an element or a component class, such as `blockquote` or `.moss-colophon`:

```css
blockquote {
  border-inline-start: 3px solid var(--moss-color-accent);
}
```

- a class given to one block (`:::grid 3 {.profiles}`), styled with the component's own properties ([[Theme reference#Component properties]]):

```css
.profiles {
  --moss-grid-image-radius: 50%;
}
```

- the attributes moss sets on `<body>` and `<html>`, for a whole page or section: `body[data-page="home"]`, `body[data-path^="/work/"]`, `[data-section]` ([[Theme reference#Data attributes]]).

A fact that repeats on many pages (a year, a role, a place) is a page property, which moss draws in place ([[Page properties reference]]).

### Dark mode

moss sets `data-theme="light"` or `"dark"` on `<html>` before the page paints: the visitor's choice from the toggle, otherwise the system's setting. Write dark values under `:root[data-theme="dark"]`. `@media (prefers-color-scheme: dark)` ignores the toggle.

```css
:root[data-theme="dark"] {
  --moss-color-bg: #0f0f0f;
  --moss-color-accent: #6abf6a;
}
```

### Navigation and link colour

Navigation links, buttons and other site controls use `--moss-color-ui-accent`, which follows `--moss-color-accent` unless set; `--moss-color-ui-accent: var(--moss-color-text);` in `:root` lets the controls recede while links in the text keep the accent. Links in a page's text rest in the text colour, underlined, and take the accent on hover and focus. To show them in the accent at rest, set both `--moss-link-color` and `--moss-link-hover-color`, or the hover shows no change:

```css
:root {
  --moss-link-color: var(--moss-color-accent);
  --moss-link-hover-color: var(--moss-color-accent-hover);
}
```

### Fonts and other files

Fonts, textures and pictures sit beside `style.css` and are referred to by relative name:

```css
@font-face {
  font-family: "My Font";
  src: url("fonts/my-font.woff2") format("woff2");
}
```

moss publishes the theme folder at `/_moss/theme/`, with fonts and pictures under names that change when the file does, so browsers can cache them and still see edits. A font's licence file stays beside it.

### Scripts

`script.js` runs on every page of the published site. Before it runs, moss sets `window.mossTheme.base` to the theme folder's address:

```js
const url = new URL("figure-data.json", mossTheme.base);
```

A `script.mjs` loads as a module, and every other `.js` or `.mjs` file in the theme folder can be imported from it by relative name (`import { draw } from "./figures.js"`). An edit to one file changes only that file's address, so a visitor never gets a stale copy. A page should still read without JavaScript.

### Vertical pages

On a page set in vertical type, moss leaves the scrollbar to the browser. To hide the page's own bar and keep sideways reading:

```css
body[data-typesetting="vertical"] {
  scrollbar-width: none;
}
body[data-typesetting="vertical"]::-webkit-scrollbar {
  display: none;
}
```

### What makes up a look

A site's look is more than its stylesheet: the whole `.moss/theme/` folder (`style.css`, scripts, `fonts/` with their licences), the display settings in `.moss/config.toml` such as `[site] header`, which decides whether the header leads with the site name or with a row of links ([[Configuration]]), and the page settings its pages rely on, such as which sections sit in the header ([[Page properties reference]]). A selector like `body[data-page="home"] h1 + p` expects a front page that opens with a heading and one paragraph, and matches no other page.

## CSS tokens

Set any of these in `:root` in `.moss/theme/style.css`, and under `:root[data-theme="dark"]` for dark mode. The size scale runs `--moss-size-2xs` to `--moss-size-2xl`.

<!-- auto:start:css-tokens -->
| Category | Variable | Default | Description |
|---|---|---|---|
| chart | `--moss-chart-1` | `#046bd0` | Chart series 1 (blue) |
| chart | `--moss-chart-2` | `#c24100` | Chart series 2 (rust) |
| chart | `--moss-chart-3` | `#007c59` | Chart series 3 (teal) |
| chart | `--moss-chart-4` | `#d81428` | Chart series 4 (red) |
| chart | `--moss-chart-5` | `#824ae4` | Chart series 5 (violet) |
| chart | `--moss-chart-6` | `#8f6504` | Chart series 6 (ochre) |
| chart | `--moss-chart-7` | `#ca1d87` | Chart series 7 (magenta) |
| chart | `--moss-chart-8` | `#257d04` | Chart series 8 (green) |
| code | `--moss-code-accent-primary` | `#2d5a2d` | Code accent, primary: moss green, for systems and primary languages. |
| code | `--moss-code-accent-quaternary` | `#6b5b4f` | Code accent, quaternary: deeper brown, for configuration and data. |
| code | `--moss-code-accent-secondary` | `#5d5853` | Code accent, secondary: warm gray, for web languages. |
| code | `--moss-code-accent-tertiary` | `#74706c` | Code accent, tertiary: muted brown, for scripting. |
| code | `--moss-code-background` | `#f8f6f3` | Code block background |
| code | `--moss-code-border` | `#e0ddd6` | Code block border |
| color | `--moss-border-light` | `#e6e2db` | Light border color |
| color | `--moss-border-medium` | `#d1cdc4` | Medium border color |
| color | `--moss-border-strong` | `#8e8b85` | Border that marks where a control is, such as the underline of a text field. Keep at least 3:1 against the page. Decorative lines use the light and medium borders. |
| color | `--moss-color-accent` | `#2d5a2d` | Links, highlights and accent elements. The dark value is a lighter green, so it stays readable on the dark page; keep at least 4.5:1 against `--moss-color-bg` in both. |
| color | `--moss-color-accent-hover` | `color-mix(in oklch, var(--moss-color-accent) 85%, black)` | Accent colour on hover, mixed from `--moss-color-accent`: a little darker on a light page, a little lighter on a dark one. Set it only if the mix looks wrong with your palette. |
| color | `--moss-color-accent-quiet` | `rgba(45, 90, 45, 0.28)` | Faint accent for hairlines, such as the breadcrumb's. Too faint to show focus; use `--moss-color-ui-accent` for that. |
| color | `--moss-color-bg` | `#faf8f5` | Page background |
| color | `--moss-color-highlight` | `#fbe98a` | Background of ==highlighted== text (the mark element). The page text colour on it reaches 4.5:1 in both schemes. |
| color | `--moss-color-muted` | `#716d69` | Secondary text. It is body text in many places, not decoration: keep at least 4.5:1 against the page, surface and code backgrounds. |
| color | `--moss-color-surface` | `#f4f1ec` | Card and surface background |
| color | `--moss-color-text` | `#2c2825` | Primary text |
| color | `--moss-color-text-secondary` | `#5d5853` | Secondary text that is darker than `--moss-color-muted`: navigation links, dates and excerpts. |
| color | `--moss-color-ui-accent` | `var(--moss-color-accent)` | Accent for navigation, buttons, and site controls (chrome). Defaults to the content accent; set to a neutral (e.g. var(--moss-color-text)) for quiet chrome. |
| color | `--moss-focus-ring` | `var(--moss-color-ui-accent)` | Colour a focused text field draws on its own edge (an underline or a border, doubled to 2px), the one focus treatment of every text field moss ships. Defaults to the UI accent; keep at least 3:1 against the page. |
| elevation | `--moss-edge-light` | `rgba(255, 255, 255, 0.45)` | The hairline highlight on the edge that faces the light. Nearly invisible on paper; on the dark ground it is what lifts a surface, since the shadow alone cannot. |
| elevation | `--moss-elevation-1` | `inset calc(var(--moss-light-x) * -1px) calc(var(--moss-light-y) * -1px) 0 var(--moss-edge-light), calc(var(--moss-light-x) * -6.8px) calc(var(--moss-light-y) * -6.8px) 4.8px 0.8px color-mix(in srgb, var(--moss-shadow-color) calc(32% * var(--moss-shadow-strength)), transparent)` | Shadow and lit edge of a control resting on its surface: pills, toggles, close buttons, a hovered card. |
| elevation | `--moss-elevation-2` | `inset calc(var(--moss-light-x) * -1px) calc(var(--moss-light-y) * -1px) 0 var(--moss-edge-light), calc(var(--moss-light-x) * -13.6px) calc(var(--moss-light-y) * -13.6px) 9.6px 0.8px color-mix(in srgb, var(--moss-shadow-color) calc(24% * var(--moss-shadow-strength)), transparent)` | Shadow and lit edge of what floats over the page: tooltips, menus and popovers. |
| elevation | `--moss-elevation-3` | `inset calc(var(--moss-light-x) * -1px) calc(var(--moss-light-y) * -1px) 0 var(--moss-edge-light), calc(var(--moss-light-x) * -20.4px) calc(var(--moss-light-y) * -20.4px) 14.4px 0.8px color-mix(in srgb, var(--moss-shadow-color) calc(16% * var(--moss-shadow-strength)), transparent)` | Shadow and lit edge of a layer over everything, such as a dialog. |
| elevation | `--moss-light-x` | `0` | Where the light comes from, horizontally: -1 is the left edge, 1 the right, 0 straight above. Shadows fall the other way. |
| elevation | `--moss-light-y` | `-0.5` | Where the light comes from, vertically: -1 is above, 1 below. moss is lit from directly above, like paper under a lamp. |
| elevation | `--moss-shadow-color` | `#2b2117` | The colour of every shadow before opacity. Warm near-black on paper, because a black shadow on a warm ground is the wrong colour; black on the dark ground. |
| elevation | `--moss-shadow-strength` | `0.5` | Multiplier on every shadow opacity. A dark ground needs a much stronger shadow to read at all. |
| layout | `--moss-container-padding` | `2rem` | Container side padding from 48rem up. Below 48rem a phone takes --moss-container-padding-narrow (default 1.5rem), so a site sets that one to change the phone gutter alone. |
| layout | `--moss-content-width` | `calc(42 * var(--moss-reading-size))` | Maximum width of a page's text. It is a multiple of `--moss-reading-size`, not a `ch` value, so text, images and figures share one column whatever font a theme sets, and the column widens with the reader's font size. |
| layout | `--moss-content-width-sidebar` | `calc(39 * var(--moss-reading-size))` | Maximum width of a page's text beside a sidebar; a multiple of `--moss-reading-size`, like `--moss-content-width`. |
| layout | `--moss-sidebar-width` | `clamp(200px, 22vw, 320px)` | Width of the side rail beside a page, on a wide screen (below 64rem the rail stacks at full width) |
| layout | `--moss-site-max-width` | `1200px` | Maximum overall site width, including the side gutter (--moss-container-padding) on each side: the text is 2 gutters narrower |
| layout | `--moss-width-wide` | `min(calc(56 * var(--moss-reading-size)), var(--moss-site-max-width))` | Width of a `data-width="wide"` band: a multiple of `--moss-reading-size`, never wider than the site, so it stays in line with the navigation at the largest font size. A `data-width="page"` band uses `--moss-site-max-width`. |
| spacing | `--moss-space-2xl` | `4rem` | Double extra large (64px) |
| spacing | `--moss-space-lg` | `2rem` | Large (32px) |
| spacing | `--moss-space-md` | `1.5rem` | Medium (24px) |
| spacing | `--moss-space-sm` | `1rem` | Small (16px) |
| spacing | `--moss-space-xl` | `3rem` | Extra large (48px) |
| spacing | `--moss-space-xs` | `0.5rem` | Extra small (8px) |
| syntax | `--moss-hl-addition-bg` | `rgba(74, 106, 42, 0.1)` | Diff addition background. |
| syntax | `--moss-hl-attr` | `#5a6a4a` | Syntax: attribute |
| syntax | `--moss-hl-builtin` | `#2d5a2d` | Syntax: builtin |
| syntax | `--moss-hl-comment` | `#787064` | Syntax: comment. Both values meet 4.5:1 on the code background — a comment is text a reader is expected to read, so it is not exempt as decoration. |
| syntax | `--moss-hl-deletion` | `#8a4a3a` | Syntax: deletion |
| syntax | `--moss-hl-deletion-bg` | `rgba(138, 74, 58, 0.1)` | Diff deletion background. |
| syntax | `--moss-hl-function` | `#3a5a6a` | Syntax: function |
| syntax | `--moss-hl-keyword` | `#7a5834` | Syntax: keyword (also used for tags — intentionally shared) |
| syntax | `--moss-hl-meta` | `#7c6e5f` | Syntax: meta |
| syntax | `--moss-hl-number` | `#6b5b8a` | Syntax: number |
| syntax | `--moss-hl-operator` | `#5d5853` | Syntax: operator |
| syntax | `--moss-hl-string` | `#4a6a2a` | Syntax: string |
| syntax | `--moss-hl-tag` | `#7a5834` | Syntax: tag (same value as moss-hl-keyword — intentionally shared) |
| syntax | `--moss-hl-type` | `#8a5a3a` | Syntax: type |
| typography | `--moss-font-body` | `-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, 'Helvetica Neue', 'Noto Sans', 'Moss PingFang SC', 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', 'Noto Sans SC', 'WenQuanYi Micro Hei', sans-serif` | Body text font stack. On a page in a Latin-script language the Latin faces come first (each platform's interface sans), then the Chinese faces for any Han character. On a Chinese, Japanese or Korean page the Han faces come first, so Latin inside Chinese text matches it. |
| typography | `--moss-font-heading` | `'Source Serif 4', 'Source Serif Pro', Charter, 'Bitstream Charter', 'Sitka Text', Cambria, Georgia, 'Noto Serif', 'Source Han Serif SC', 'Noto Serif CJK SC', 'Songti SC', 'STSongti', 'SimSun', serif` | Font stack for a page's title, a folder's title and a card's title. Section headings in a page's text use the body face; `--moss-font-section` changes that. A serif by default. On a page in a Latin-script language the Latin serifs come first (Source Serif where installed, then Charter, Sitka, Cambria and Georgia) and the Han faces follow. On a Chinese, Japanese or Korean page the Han faces come first, so a mixed heading is drawn in one face. |
| typography | `--moss-font-heading-weight` | `480` | Weight of every heading, h1 to h6, in a page's title and in its text. |
| typography | `--moss-font-mono` | `ui-monospace, 'Cascadia Code', 'SF Mono', SFMono-Regular, 'JetBrains Mono', Menlo, Consolas, 'Liberation Mono', 'Courier New', monospace` | Monospace stack for code |
| typography | `--moss-font-weight-body` | `400` | Body font weight: 400 on a page in a Latin-script language, 320 on a Chinese, Japanese or Korean page, where Han characters are drawn in Regular and the Latin beside them a little lighter to match. |
| typography | `--moss-font-weight-strong` | `480` | Weight of bold text (`strong`, `b`), a comment's author and a callout's title. 480 is a medium on the variable system sans and on the pinned PingFang faces. A family the theme hosts with no face from 401 to 500 would draw it in Regular, so the build sets this to that family's lightest face above 500 unless the theme sets it. |
| typography | `--moss-read-caption` | `calc(var(--moss-reading-size) * 0.722)` | Figure caption — 13px at the default reading size. See --moss-read-title for what the ratio is measured against. |
| typography | `--moss-read-h1` | `calc(var(--moss-reading-size) * 1.667)` | Article `#` section heading — 30px at the default reading size. |
| typography | `--moss-read-h2` | `calc(var(--moss-reading-size) * 1.333)` | Article `##` section heading — 24px at the default reading size. |
| typography | `--moss-read-h3` | `calc(var(--moss-reading-size) * 1.125)` | Article `###` section heading: 19px at the default reading size, close to body text; its weight and the space above set it apart. |
| typography | `--moss-read-h4` | `calc(var(--moss-reading-size) * 1.028)` | Article `####` section heading — 18.5px at the default reading size. |
| typography | `--moss-read-h5` | `calc(var(--moss-reading-size) * 0.889)` | Article `#####` section heading — 16px at the default reading size. |
| typography | `--moss-read-h6` | `calc(var(--moss-reading-size) * 0.778)` | Article `######` section heading — 14px at the default reading size. |
| typography | `--moss-read-leading` | `1.75` | Line height of body text, without a unit. On a Chinese page it is 1.8, since Chinese needs looser lines. `--moss-read-line` follows it. |
| typography | `--moss-read-line` | `calc(var(--moss-reading-size) * var(--moss-read-leading))` | One line of body text: the unit of the space between paragraphs, headings and figures in a page's text. It grows with the text when a reader enlarges it. |
| typography | `--moss-read-title` | `calc(var(--moss-reading-size) * 2.222)` | Title of a page or a folder: 40px at the default reading size. Every size in a page's text is a ratio of `--moss-reading-size`, so the reader's font size control moves them together. To retune the text, override these ratios; the `--moss-size-*` tokens are for the navigation and controls and stay fixed. |
| typography | `--moss-reading-script-scale` | `1` | Multiplier on the reading size for the page's script: 1.06 on a Chinese page, whose characters look smaller than Latin at the same size. Headings and captions follow it. |
| typography | `--moss-reading-size` | `calc(var(--moss-reading-size-base) * var(--moss-reading-script-scale) * var(--moss-reading-step))` | Effective reading text size, and the base of the whole prose scale (--moss-read-*): --moss-reading-size-base times the per-script multiplier times the reader's font-scale step (--moss-reading-step). |
| typography | `--moss-reading-size-base` | `1.125rem` | Body / reading text size before the per-script multiplier and the reader font-scale step. Prose headings and captions are ratios of the result (--moss-read-*), so they follow this token; --moss-size-* is chrome and does not. |
| typography | `--moss-reading-step` | `1` | The step a reader chose with the font size control, as a multiplier: 0.89, 1, 1.12 or 1.25. It scales `--moss-reading-size`, and the body text of a vertical page. |
| typography | `--moss-size-2xl` | `1.625rem` | 26px |
| typography | `--moss-size-2xs` | `0.75rem` | 12px — metadata, captions, chip labels |
| typography | `--moss-size-lg` | `1.25rem` | 20px |
| typography | `--moss-size-md` | `1.125rem` | 18px. Like every `--moss-size-*`, it stays fixed when a reader changes the font size; text in a page uses `--moss-read-*`. |
| typography | `--moss-size-sm` | `1rem` | 16px |
| typography | `--moss-size-xl` | `1.375rem` | 22px |
| typography | `--moss-size-xs` | `0.875rem` | 14px |
| typography | `--moss-vertical-font-size` | `clamp(1rem, 1.9svh, 1.4rem)` | Body font size on a vertical page (`data-typesetting="vertical"`). It scales with the height of the screen, so a column takes the same share of a short screen and a tall one. |
<!-- auto:end:css-tokens -->

## Component properties

Finer settings for one component, such as a card's cover shape. Set them on the component's class, or on a wider scope to change every one inside it.

<!-- auto:start:custom-properties -->
| Property | Set on | Default | Description |
|---|---|---|---|
| `--moss-subscribe-status-size` | `.moss-subscribe-form` | `0.95rem` | Font size of a subscribe form's status message; the success circle takes the same size, and a line height as tall as the message's, so the two read as one line. Set it on the form, together with the form's line height. |
| `--moss-embed-height` | `.moss-embed` | `unset (16:9 box; 60vh for a local page in its full-screen wrapper)` | The height an embed's `\|WxH` size asks for (`\|100%x600`, `\|100%x100vh`), written by moss on the iframe's `style`, and read by moss's iframe rules in place of their default height. |
| `--moss-field-edge` | `.moss-input` | `var(--moss-border-strong)` | Colour of an underline text field's edge. moss sets it to --moss-focus-ring while the field has focus; a stylesheet that draws its own underline reads it with var(--moss-field-edge, `<resting colour>`) to join in the focus treatment. |
| `--moss-country-land` | `.moss-country-map` | `#e3dfd6 (dark: #22262a)` | Fill of land with no value, and of disputed land, on a country map. |
| `--moss-country-fill-low` | `.moss-country-map` | `#b85c22 (dark: #a2602f)` | Colour of the lowest level of a country map; level i of n is mixed between this and --moss-country-fill-high in OKLCH. The defaults run light to dark on the light theme and dark to light on the dark one, each step 3:1 against the land colour; keep that if you change either end. |
| `--moss-country-fill-high` | `.moss-country-map` | `#2b0e07 (dark: #fff6e8)` | Colour of the highest level on a country map; see --moss-country-fill-low. |
| `--moss-country-graticule` | `.moss-country-map` | `#d2cdc2 (dark: #33383d)` | The faint 30-degree grid drawn under a country map. |
| `--moss-country-chosen` | `.moss-country-map` | `#1c1a17 (dark: #f4f1ea)` | Outline of the country a reader has chosen on a country map. |
| `--moss-country-fill-1` | `.moss-country-map` | `mixed between fill-low and fill-high` | Overrides the colour of level 1 (counting from the lowest) on a country map. |
| `--moss-country-fill-2` | `.moss-country-map` | `mixed between fill-low and fill-high` | Overrides the colour of level 2 (counting from the lowest) on a country map. |
| `--moss-country-fill-3` | `.moss-country-map` | `mixed between fill-low and fill-high` | Overrides the colour of level 3 (counting from the lowest) on a country map. |
| `--moss-country-fill-4` | `.moss-country-map` | `mixed between fill-low and fill-high` | Overrides the colour of level 4 (counting from the lowest) on a country map. |
| `--moss-country-fill-5` | `.moss-country-map` | `mixed between fill-low and fill-high` | Overrides the colour of level 5 (counting from the lowest) on a country map. |
| `--moss-country-fill-6` | `.moss-country-map` | `mixed between fill-low and fill-high` | Overrides the colour of level 6 (counting from the lowest) on a country map. |
| `--moss-country-fill-7` | `.moss-country-map` | `mixed between fill-low and fill-high` | Overrides the colour of level 7 (counting from the lowest) on a country map. |
| `--moss-bar-fill-1` | `.moss-bars` | `the accent` | Colour of segment 1 of a `style:bars` bar and its key, counting from the first value of `by:`. |
| `--moss-bar-fill-2` | `.moss-bars` | `the accent mixed 70% into the background` | Colour of segment 2 of a `style:bars` bar and its key, counting from the first value of `by:`. |
| `--moss-bar-fill-3` | `.moss-bars` | `the accent mixed 50% into the background` | Colour of segment 3 of a `style:bars` bar and its key, counting from the first value of `by:`. |
| `--moss-bar-fill-4` | `.moss-bars` | `the accent mixed 36% into the background` | Colour of segment 4 of a `style:bars` bar and its key, counting from the first value of `by:`. |
| `--moss-bar-fill-5` | `.moss-bars` | `the accent mixed 25% into the background` | Colour of segment 5 of a `style:bars` bar and its key, counting from the first value of `by:`. |
| `--moss-bar-fill-6` | `.moss-bars` | `the accent mixed 16% into the background` | Colour of segment 6 of a `style:bars` bar and its key, counting from the first value of `by:`. |
| `--moss-bar-fill-7` | `.moss-bars` | `the accent mixed 9% into the background` | Colour of segment 7 of a `style:bars` bar and its key, counting from the first value of `by:`. |
| `--moss-title-size` | `.moss-article-title` | `an article's title: --moss-read-title (40px); a folder's title: 2rem, and no more than that on a phone` | Font size of a page's title and a folder's title, at every width: set it once (a length, or `clamp()`) and the defaults no longer apply. Without it a folder's title is 2rem from 48rem up and follows the reading size below that, capped at 2rem so a phone's title is never larger than a desktop's. |
| `--moss-hero-image` | `:root` | `unset (no picture hero, before it loads, or with scripts off)` | Set by the script on `<html>` once the opening hero's picture has loaded: `url()` of the file the browser chose from its srcset. A theme that paints the hero a second time (a ground behind the page) uses `background-image: var(--moss-hero-image, none)` over a `background-color`, and the picture downloads once. Read-only for a theme; moss's own stylesheet does not read it. |
| `--moss-hero-max-height` | `.moss-hero` | `70vb` | Cap on hero media block size on desktop (height horizontally, width under vertical typesetting). `none` removes the crop entirely rather than raising it — the image renders at its own intrinsic size instead of a taller band; to make the band taller, give this a longer length (e.g. `120vb`) instead. Note the wrapper has its own cap — `.moss-hero { max-block-size: min(80vb, 800px) }` reads the same property, so setting it once lifts both. It is also the minimum height of a `mobile=overlay` hero on a phone, so `100svh` makes that hero fill the first screen. A hero's `max-height=` option sets it on that hero. On a closing picture it is the whole height of the picture's box from 48rem, in place of the picture's own shape, and the build measures the words' ink over the part of the picture that capped box shows; a value a theme sets itself is honoured by the stylesheet but not measured. On a phone it is a closing picture's minimum height instead (with `fade=top` and no cap, 38rem); the box still grows to hold the words. |
| `--moss-hero-content-width` | `.moss-hero-content` | `auto` | Width of the words block over a hero's picture, measured as its border box (the block's padding is inside it), from tablet width up (a phone stacks or full-widths it). Unset, the block is as wide as its text, so a title over a wide poster can shrink to its longest word; give it a length or a percentage of the hero (e.g. `29%`, `24rem`) to use the poster's clear area. It also replaces the block's default cap of `max(600px, 35%)`, so a wider value is not clamped. On a closing picture this sets the block's width; a title's own measure belongs on the heading, as `max-inline-size` in `ch` on the closing heading, which moss reads. The build measures the words' ink over this width when it is set in `:root`, `.moss-hero` or `.moss-hero-content` as a length or a percentage. |
| `--moss-hero-progress` | `.moss-hero-indicator-segment` | `0` | How far the playing clip of a sequence hero has played, 0 to 1. Set by the script on each indicator segment from the video's time; the segment's bar fills by that fraction. Read-only for a theme: restyle the bar, do not set this. |
| `--moss-hero-object-position` | `.moss-hero` | `top` | Crop anchor for hero media, which is `object-fit: cover`. The default anchors the top, which suits landscapes; use `center` for portraits and faces. A hero image's own display words (`focus:X%,Y%`, `top`, `bottom left`, ...) after its pipe set the crop for that image instead. |
| `--moss-hero-tone-color` | `.moss-hero` | `#2c2825` | Text colour over a pale ('light'-toned) hero image, in both overlaid layouts (desktop, and mobile in `data-mobile="overlay"`). Deliberately not `var(--moss-color-text)`: that token is `#2c2825` in light mode but `#d4cbba` in dark, while the photograph underneath does not repaint with the colour scheme, so the token's dark-mode value would put pale text back on the same pale image. Set this to tune the exact shade; it stays fixed across both colour schemes. |
| `--moss-hero-title-size` | `.moss-hero-content` | `2.5rem (1.75rem under 64rem, 1.4rem on a phone overlay)` | Font size of a hero's lead heading, at every width: set it once (a length, or `clamp()` of px, rem and vw) and the stepped defaults no longer apply. A closing picture's ink measurement reads it when it is declared in `:root`, so the words can stay in ink with no panel. |
| `--moss-hero-link-size` | `.moss-hero-content` | `1em` | Font size of the link button in a hero's words (the closing picture's call to action). Read by the ink measurement when declared in `:root`. |
| `--moss-hero-link-padding` | `.moss-hero-content` | `0.5em 1.2em` | Padding of the link button in a hero's words, block then inline, in `em` of the link's own size. Read by the ink measurement when declared in `:root` as one or two `em` values; any other form leaves the words their panel. |
| `--moss-hero-words-gap` | `.moss-hero-content` | `var(--moss-space-sm)` | The space between a hero's heading and its text, and between its text and its row of links. One value sets both. A heading followed straight by the links is two gaps from them: the heading's and the link's. Read by the ink measurement when it is a positive px, rem or vw length in `:root`. |
| `--moss-hero-credit-size` | `.moss-hero-credit` | `0.75rem` | Font size of a closing picture's credit (`caption=`), on a 1.45 line. Read by the ink measurement when it is a positive px, rem or vw length in `:root`, so the credit's area and the contrast it needs follow the size. |
| `--moss-hero-panel-bg` | `.moss-hero-content` | `rgba(20, 16, 12, 0.82)` | Colour of the panel behind a hero's words where they lie on the picture (on a wide screen, and on a phone under `mobile=overlay`), so the text stays legible over any part of the photo. Unset, moss takes the panel's colour from the picture's own main colour, dense enough that the text on it keeps its contrast. A value set on `:root` or `.moss-hero` wins over that colour. The default here applies only when moss could not read the picture's colour; on a pale hero it is `rgba(250, 248, 244, 0.82)`. |
| `--moss-hero-panel-feather` | `.moss-hero-content` | `2.5rem` | How far the overlay panel's edge fades into the picture, outside the words' box, on the sides that face the picture (the picture's own edges clip the rest). The words stay on the solid panel, so the fade costs no contrast. `0px` gives the panel a hard edge (a bare `0` is not a length in the calculation). The fade copies the panel's background, so a theme that clears the panel (`background: none` on `.moss-hero-content`) gets no fade either. |
| `--moss-hero-credit-font` | `.moss-hero-credit` | `var(--moss-font-body)` | The face of a closing picture's credit (`caption=`). It defaults to moss's UI face, `--moss-font-body`; set it to `var(--moss-font-mono)`, or any font stack, to give the credit a face of its own. The build does not see the face: it takes a letter as 0.6 em wide, a monospace face's width, when it works out how many lines the credit sets and so where its ink is measured, which can only make that area larger. |
| `--moss-credit-end` | `.moss-hero-closing` | `0px` | Where a closing picture's credit box ends, measured from the picture's inline end: the end of the page's text column less the credit's 0.5rem of padding, so the credit's text is right-aligned to the column's end. Set by moss on the closing picture from `--moss-words-inset`; read-only for a theme (`--moss-hero-credit-font` restyles the credit). |
| `--moss-contents-faint` | `.moss-contents-ruler` | `var(--moss-color-text-secondary)` | The colour the open contents list's names fade to, far from the pointer. The list's script sets it on the list when it opens, as the mix of the text colour toward the colour under the list (the page, or a band) that just reaches 4.6:1 against the fade behind the names over a black picture and over a white one, so a name never falls below AA. Until then, and where the text colour itself does not reach 4.6:1 there, the names fade to `--moss-color-text-secondary`. Written by the script, not a theme hook: set `--moss-color-text` and the background instead. |
| `--moss-contents-room` | `.moss-contents-ruler` | `100vw` | How wide the open pictures list's names may run: from the first name to a gutter short of the text. The list's script sets it on the ruler when that margin holds a name beside its picture, and clears it otherwise, so the names run at full length over the text. Written by the script, not a theme hook. |
| `--moss-contents-reach` | `.moss-contents-ruler` | `100vw` | How far from the ruler's own edge the open pictures list's veil reaches: to a gutter short of the text. The list's script sets and clears it with `--moss-contents-room`. Written by the script, not a theme hook. |
| `--moss-hero-mobile-band` | `.moss-hero` | `min(45vb, 320px)` | Under `mobile=overlay`, the height of picture kept clear above the words on a phone, so that long words never cover the whole picture. Raise it for a subject that needs more room, or lower it toward `0px` for a short caption. |
| `--moss-header-scroll-duration` | `body > header` | `0.2s` | How long the header takes to slide out of view and back under `[site].header_scroll = "hide"`. Not applied under reduced motion, where the header stays. |
| `--moss-header-scroll-ease` | `body > header` | `ease-out` | The easing of that slide, any CSS timing function. |
| `--moss-header-height` | `html` | `4.5rem until measured` | The header's height in px, written by the site runtime on a site with `[site].header_scroll` set; the root's `scroll-padding-top` is this plus a small gap, so a heading reached by a link is not left under the sticky header. Not a theme hook. |
| `--moss-callout-fold-duration` | `details.callout` | `0.4s` | How long a folded callout's answer takes to open or close. Browsers without animated `<details>` content, and readers who ask for reduced motion, get no motion at all. |
| `--moss-callout-fold-ease` | `details.callout` | `cubic-bezier(0.19, 1, 0.22, 1)` | The easing of that motion, any CSS timing function: an expo ease-out by default. |
| `--moss-nav-island-display` | `.moss-nav-island` | `block` | `none` takes the floating nav island away, at some widths only when set inside a media query; the header then scrolls away and nothing replaces it. The island is off unless `[site].floating_nav = true`, so this is for a site that has it on. The island is as wide as the header's row, `--moss-nav-width`. |
| `--moss-controls-display` | `.nav-icons` | `flex` | `none` takes away the controls (search, language links, theme toggle) that stand loose at the top of a `chrome: none` page or a site with no header, and the room the title's first line keeps for them: `body[data-chrome="none"] { --moss-controls-display: none; }`. Hiding `.nav-icons` itself leaves that room empty. |
| `--moss-sidenote-reserve` | `body` | `0px` | Width of the gutter kept on the right for margin sidenotes, which is the width of the note column. The page gives up only what the window is short of fitting it: nothing from about 1316px up, where a centred column has margin enough. On a site with footnotes moss sets it on a wide screen, on every page except the front page, full-width pages and sidebar pages, where notes open from the bottom of the window at any width. Set it to widen or narrow the note column. On a site without footnotes it keeps a gutter nothing fills. |
| `--moss-eyebrow-separator` | `.moss-eyebrow` | `" · "` | The text drawn between the fields of the eyebrow line above a page title, as a CSS string. The markup puts only a space between fields, which this string's own spaces absorb, so give it spaces on both sides: `" / "` for a slash, or `" "` for a plain space. |
| `--moss-field-group-separator` | `.moss-field-group` | `" · "` | The text drawn between the parts of a declared field group, as a CSS string. The markup puts one space between the parts, which this string's own spaces absorb, so give it spaces on both sides, as for `--moss-eyebrow-separator`. A part with no value is not in the markup, so it takes its separator with it. |
| `--moss-hint-x` | `[data-tooltip]` | `0px` | How far a hover hint is moved from the start edge of its button so that it stays inside the window. moss's script sets it on each hover or focus. Not a theme hook: a hand-set value is overwritten on the next hover. |
| `--moss-path-columns` | `.moss-breadcrumb-menu` | `1` | How many columns a folder's panel has at most: the number of folders with pages among its rows, up to four. moss's script sets it on each open, in the header and in the floating bar. Not a theme hook: a hand-set value is overwritten on the next open. |
| `--moss-hint-max-w` | `[data-tooltip]` | `calc(100vw - 24px)` | The widest a hover hint may be before its text wraps. moss's script sets it on each hover or focus, from the window's width without the scrollbar. Not a theme hook: a hand-set value is overwritten on the next hover. |
| `--moss-grid-ratio` | `.moss-grid` | `repeat(N, minmax(0, 1fr))` | Column widths of a `:::grid`, as a `grid-template-columns` value. moss sets it from the ratio the author writes: `:::grid 2 1:2` gives `minmax(0, 1fr) minmax(0, 2fr)`. Without a ratio the columns are even. A theme that sets it replaces the author's ratio at every width. |
| `--moss-gallery-row-height` | `.moss-gallery` | `16rem` | Height of each row in a `:::gallery rows` (the justified layout). Every photo in a row is scaled to this height, so the row's widths fill the container and each photo keeps its proportions. Set it on the gallery or on an ancestor; a narrow screen (600px and under) overrides it with 9rem so a row holds about two photos. |
| `--moss-gallery-gap` | `.moss-gallery` | `6px` | Space between photos in a `:::gallery rows` block, on both the row and the column axis. The grid layout keeps its own gap; this only applies to the justified rows. |
| `--moss-grid-scroll-peek` | `.moss-grid` | `2.5rem` | Exact width of the next card's visible slice at the edge of a scrolling row (`:::grid N {scroll}`) — how much of it shows, not an approximation. moss solves the row's `grid-auto-columns` so `data-columns` cards fit fully and precisely this much of the next one peeks past the edge. Raise it for a more insistent hint, lower it toward `0` to hide the cue. |
| `--moss-container-padding-narrow` | `:root` | `1.5rem` | The page's side gutter below 48rem, a phone. `--moss-container-padding` (`2rem`) is the gutter from 48rem up; below it moss uses this value instead. Set this, on `:root`, to change the phone gutter alone (`1rem` for 16px) without touching the desktop gutter. Setting `--moss-container-padding` itself still changes the gutter at every width. |
| `--moss-font-section` | `article` | `var(--moss-font-body)` | Face of the section headings in a page's text (`#`, `##`, `###` in the body). They use the body face; `--moss-font-heading` sets the page's title, a folder's title and a card's title. Set this to give the section headings a face of their own, for example `var(--moss-font-heading)` for serif sections. |
| `--moss-font-reading` | `article` | `unset (the article inherits the page's face)` | Face of a page's running text: its paragraphs, lists, quotes, tables and captions. Unset, the article inherits the page's face; set this for a reading face apart from the interface, for example `var(--moss-font-heading)` for a serif text under a sans interface. The date line, byline, cards, forms and section headings keep their own faces. |
| `--moss-collage-gap` | `.moss-grid` | `6px` | Gap between the tiles of a collage (`:::grid {collage}`), the same in both directions at every width. |
| `--moss-collage-lead` | `.moss-grid` | `6fr (4fr for an upright lead)` | Width of a collage's lead column on a wide screen, against six `1fr` columns for the other tiles. Unset, it is `6fr`, half the collage, or `4fr` when the lead cell is `data-upright` (a picture taller than wide). Setting it fixes the width whatever the lead holds. |
| `--moss-collage-row` | `.moss-grid` | `216px (160px at 8 or 9 tiles, 180px under 1024px, 300px at 3 or 4)` | Least height of each collage row on a wide screen. A row is never shorter; it grows only when a quote or other text in it needs more room, never for a picture, whose media is absolutely placed. |
| `--moss-collage-span` | `.moss-grid-card` | `set by the build` | How many of the six columns right of the lead a collage tile takes on a wide screen, written by the build into the tile's `style`. Read-only for a theme: a row's spans sum to six. |
| `--moss-grid-parts` | `.moss-grid-card` | `1` | How many tracks each card of a `:::grid {rows=equal}` spans: the most children (picture, title, text, list, a fenced `{.class}` block, …) any card in the grid has once it is rendered, written by the build into the grid's `style`. A raw-HTML or fenced wrapper around a whole card counts as one. Read-only for a theme. |
| `--moss-grid-part-gap` | `.moss-grid-card` | `10px` | The space between the parts of one card in a `:::grid {rows=equal}`. It is also the grid's row gap there, so a theme's own `gap` on such a grid does not set it (the part gap wins, `!important`): set `--moss-grid-card-gap` for the space between cards. |
| `--moss-grid-card-gap` | `.moss-grid-card` | `the grid's usual row gap` | The space between the rows of cards in a `:::grid {rows=equal}`, written as a top margin on every card below the first row. Needed because the grid's own row gap is the gap between a card's parts there (`--moss-grid-part-gap`). A value below the part gap is raised to the part gap. |
| `--moss-collage-span-sm` | `.moss-grid-card` | `set by the build` | How many of six columns a collage tile takes on a phone, written by the build into the tile's `style`: 6 for a quote or other text, which takes a full row at its own height; 2 for a picture (square), and 3 (4:3) or 6 (3:2) for the pictures of a short last row. Read-only for a theme. |
| `--moss-link-color` | `article` | `var(--moss-color-text)` | Colour of a link in a page's text (`article a`, not a button). Links rest in the text colour and are underlined; set this to accent them, for example `--moss-link-color: var(--moss-color-accent)`. |
| `--moss-link-hover-color` | `article` | `var(--moss-color-accent)` | Colour of a link in a page's text under the pointer or with focus. In the dark theme the default is `--moss-color-accent-hover`. A theme that accents its resting links sets this to a different colour, for example `var(--moss-color-accent-hover)`, so a hover or focus still shows. |
| `--moss-font-body-han` | `:root` | `-apple-system, BlinkMacSystemFont, 'Helvetica Neue', 'Moss PingFang SC', 'PingFang SC', 'Hiragino Sans GB', 'Microsoft YaHei', 'Noto Sans SC', 'WenQuanYi Micro Hei', sans-serif` | The Han-first body stack, which `--moss-font-body` takes on a Chinese, Japanese or Korean page; on a `zh-Hant` page its Traditional faces come first. Set on every page's root, so a theme font for those pages stands in front of it: `html:is([lang\|="zh"], [lang\|="ja"], [lang\|="ko"]) { --moss-font-body: 'Your Face', var(--moss-font-body-han); }`. |
| `--moss-font-heading-han` | `:root` | `'Source Han Serif SC', 'Noto Serif CJK SC', 'Songti SC', 'STSongti', 'NSimSun', 'SimSun', 'Source Serif 4', 'Source Serif Pro', 'Times New Roman', Times, serif` | The Han-first heading stack, which `--moss-font-heading` takes on a Chinese, Japanese or Korean page; on a `zh-Hant` page its Traditional faces come first. Set on every page's root, so a theme font for those pages stands in front of it, as with `--moss-font-body-han`. |
| `--moss-font-cjk` | `.moss-quote` | `var(--moss-font-heading-han)` | Face of a collage quote tile whose words are Chinese or Japanese (`data-script="cjk"`, written by the build), set at 17px to 21px with wide tracking. The default is the Han heading stack, on a page in any language, whose serifs follow the page's Traditional or Simplified setting. `--moss-font-quote`, when set, wins. |
| `--moss-font-quote` | `.moss-quote` | `var(--moss-font-body)` | Face of a quote cell's words (`figure.moss-quote`). Unset, the body face, whose stack already carries the CJK faces, so a quote in Chinese needs no markup. |
| `--moss-grid-beside` | `.moss-grid-card` | `9rem` | Width of the picture beside the words in a `:::grid 1` cell that opens with an uncaptioned picture; at most 5.5rem in a cell of 34rem or narrower. A theme that sets `display` on such a cell turns the picture's float off and also resets `margin-inline-start` on the cell's other parts. |
| `--moss-grid-image-ratio` | `.moss-grid-card` | `1 / 1` | Aspect ratio of images inside a `:::grid`. Set to the source art's own ratio when the image is a designed artifact whose edges carry meaning (a poster, a titled tile) rather than a photograph. |
| `--moss-grid-image-radius` | `.moss-grid-card` | `8px` | Corner radius of grid images. `50%` makes circular portraits; `0` suits art that has its own designed corners. |
| `--moss-grid-image-fit` | `.moss-grid-card` | `cover` | `object-fit` for grid images. `contain` letterboxes onto the surface colour instead of cropping — the right choice for typographic work, where a crop costs words rather than scenery. |
| `--moss-share-card-bg` | `:root` | `#faf8f5` | Ground of the card moss draws for a link preview when a page has no picture of its own. Read by the build, not by a stylesheet, from the theme's `:root`; any opaque colour. Set it when the card should not be moss's paper, for example a dark site's night. |
| `--moss-share-card-ink` | `:root` | `#1a1816` | Title colour of the link-preview card. Read by the build from the theme's `:root`. |
| `--moss-share-card-muted` | `:root` | `the ink at 65%` | Site-name colour of the link-preview card. Read by the build from the theme's `:root`. The card's face is the lead family of `--moss-font-heading` when the theme hosts it as a `.ttf` or `.otf` (a `.ttf` of the same name beside a `.woff2` counts); otherwise Inter, and the build says which file to add. |
| `--moss-share-card-picture` | `:root` | `none` | A picture in `.moss/theme/` (`url("card.jpg")`) filling the link-preview card's full height at its inline end, as wide as its shape at 630px, at most 540px (cropped about its middle beyond that). A horizontal title card only; a page's own picture still makes its own card. |
| `--moss-share-card-logo` | `:root` | `none` | A logo in `.moss/theme/` (`url("logo.svg")`, SVG or a picture) that signs the link-preview card in place of the site name: at the card's foot, at most 112px high and 480px wide (48px high on a card that frames the page's picture). A vertical card keeps the site name. |
| `--moss-card-cover-ratio` | `.moss-card-cover` | `4 / 3` | Aspect ratio of the cover pictures in a folder listing, as `--moss-grid-image-ratio` is for a `:::grid`. Set it to the pictures' own ratio when their edges carry meaning. `auto` gives each picture cover its own shape, uncropped; a video or iframe cover needs a ratio. On a page set in vertical type the default is `3 / 4`. |
| `--moss-card-cover-fit` | `.moss-card-cover` | `cover` | `object-fit` for card covers. `contain` for artwork whose edges carry meaning; `cover` stays right for photography. |
| `--moss-picture-ground` | `.moss-card-cover` | `var(--moss-color-surface)` | The colour behind a picture that does not fill its box: a card cover fitted with `contain` or `auto`, a card's empty cover slot, and a collage picture shown whole. One setting gives every such picture the same ground. |
| `--moss-card-pictures-ratio` | `.moss-card-pictures` | `5 / 3` | Aspect ratio every picture in a summary row's strip (`pictures:N`) is cropped to. `--moss-card-cover-fit` applies to the strip too. |
| `--moss-stream-media-max` | `.moss-stream-body` | `28rem` | Tallest a picture or video may be inside a `style:stream` listing, so a tall photograph cannot fill the column. |
| `--moss-marquee-speed` | `.moss-marquee-track` | `60` | How fast a marquee strip (`motion:marquee`, `:::gallery marquee`) slides, in pixels per second, as a bare number. A long strip and a short one move at the same pace. |
| `--moss-marquee-duration` | `.moss-marquee-track` | `40s` | The time one loop of a marquee takes. moss's script sets it on each strip from its width and `--moss-marquee-speed`; set `--moss-marquee-speed` instead of this. |
| `--moss-marquee-hover` | `.moss-marquee-track` | `paused` | `animation-play-state` of a marquee under the pointer: `paused` (the default, so a reader can stop it) or `running` to keep it moving. Focus inside the strip always pauses it. |
| `--moss-marquee-item-width` | `.moss-card-pictures` | `clamp(12rem, 28vw, 22rem)` | Width of each picture in a sliding summary-row strip; `--moss-card-pictures-ratio` sets its height. |
| `--moss-marquee-height` | `.moss-gallery` | `14rem` | Height of the pictures in a `:::gallery marquee`; each keeps its own proportions, so its width follows. |
| `--moss-card-pictures-gap` | `.moss-card-pictures` | `var(--moss-space-xs)` | Space between the pictures of a summary row's strip. |
| `--moss-card-min` | `.moss-cards` | `280px` | Minimum column width in the auto-filled card grid. Lower it for denser grids of short items, raise it to force fewer, wider cards. Set it on `:root` for every grid or on a grid for that one; with none set, the grid picks a width by its sort order. |
| `--moss-cover-color` | `.moss-card` | `var(--moss-bg, var(--moss-color-bg, #fff))` | Background behind card content when the card carries `data-cover-color`. moss does not set this itself: it publishes each card's colour from the cover image's dominant colour as `--item-cover-color` and paints with `var(--moss-cover-color, var(--item-cover-color))`, so a theme that sets `--moss-cover-color` (on `:root`, or on `.moss-card`) wins over the extracted tint — set it to `transparent` to opt out of the tint entirely. The same `--item-cover-color` is published on a `.moss-grid-card` whose cell opens with an image, where moss paints nothing, so a hand-built cell can wear the same band with `background: var(--moss-cover-color, var(--item-cover-color))`. |
| `--moss-cover-ink` | `.moss-card` | `#fff` | Text colour on a card's tinted content band (title, and the kicker, meta and description derived from it at 75%, 70% and 85% opacity), and on the text block of a hero stacked below its image on a phone. Pairs with `--moss-cover-color`: `--moss-cover-color: transparent; --moss-cover-ink: var(--moss-color-text)` gives plain cards on the page background with readable text and no class selectors. Set it on `:root`, or on `.moss-card` for one scope. |
| `--moss-poster-scrim` | `.moss-cards` | `linear-gradient(rgb(0 0 0 / 0), rgb(0 0 0 / 0.6) 2.5rem, rgb(0 0 0 / 0.8))` | The shade under a poster card's words (`style:poster`), drawn over the lower edge of its picture so the words stay readable over any picture. Set it on `.moss-cards[data-poster]`. |
| `--moss-poster-ink` | `.moss-cards` | `#fff` | The colour of a poster card's words (`style:poster`) over its picture. Change it together with `--moss-poster-scrim`, keeping 4.5:1 between them. |
| `--moss-header-bg` | `body > header` | `transparent` | Background of the site header's band. Unset, the header has none. A page whose opening hero or full-width band says `header=over` keeps its header transparent over the photo whatever this is set to, so a theme that only sets this token never needs to know about `header=over`. Set it on `:root`, with its dark-mode pair under `:root[data-theme="dark"]`. |
| `--moss-header-ink` | `body > header` | `var(--moss-color-text-secondary)` | Colour of the nav links in the header, and of the site name beside them (whose own default is `var(--moss-color-text)`). Hover and the current page keep the accent colour. The opened phone menu takes it too, unless `--moss-menu-ink` is set. Under `header=over` the links take the light colour of the photo whatever this is set to. Use it with `--moss-header-bg` so the text stays readable on the band. |
| `--moss-header-rule` | `body > header` | `var(--moss-border-light)` | Colour of the hairline under the header's navigation. Set it to `transparent` when `--moss-header-bg` gives the header a band, since the band's own edge already divides it from the page; the hairline would otherwise draw inside the band. |
| `--moss-menu-bg` | `.nav-links` | `var(--moss-header-bg, var(--moss-color-bg))` | Background of the opened phone menu, the full-screen sheet that replaces the nav links below 20rem (320px). It follows the header's band, so with `--moss-header-bg` set the sheet matches it and the header's own rule is the only line between them. Keep it opaque: the page behind must not show through. |
| `--moss-menu-ink` | `.nav-links` | `var(--moss-header-ink, var(--moss-color-text))` | Colour of the links in the opened phone menu. The current page keeps the interface accent colour. Set it with `--moss-menu-bg` so the links stay readable on the sheet. |
| `--moss-menu-link-size` | `.nav-links` | `1.875rem` | Font size of the links in the opened phone menu, set in the heading font. The links stay in one column, flush left on the page gutter, and a label too long for the width wraps. |
| `--moss-footer-bg` | `footer.container` | `transparent` | Background colour of the site footer's band, which runs the full page width although the footer's content stays in its column. It takes a colour, not a gradient or image. Unset, the footer has none. Set it on `:root`, with its dark-mode pair under `:root[data-theme="dark"]`. |
| `--moss-footer-ink` | `footer.container` | `var(--moss-color-muted)` | Colour of the text, links and headings in the footer. Hover and focus keep the accent colour; the colophon keeps its own at rest, and its mark takes this colour when reached for (and at rest on an archival copy, where the mark shows in colour). The footer's own text defaults to `var(--moss-color-muted)`, its authored links to `var(--moss-color-accent)` and its headings and generated link list to `var(--moss-color-text)`; setting this replaces all of them with one colour. Use it with `--moss-footer-bg` so the text stays readable on the band. |
| `--moss-footer-rule` | `footer.container` | `var(--moss-border-light)` | Colour of the hairline at the top of the footer and of any horizontal rule (`---`) inside it, which is a plain line in the footer rather than the three-dot ornament. Set it to `transparent` when `--moss-footer-bg` gives the footer a band, since the band's own edge already divides it from the page. |
| `--moss-footer-end` | `footer.container` | `var(--moss-space-2xl)` | The space at the very end of the page, below the footer's last content. moss's colophon (the "Published with moss" line) puts the same space above itself, and the footer keeps it when a theme hides the colophon. Set it to `0` when the footer ends on a picture that should touch the page end; the value is smaller on a phone. |
| `--moss-bg` | `.moss-card` | `var(--moss-color-bg, #fff)` | Fallback background in the `--moss-cover-color` chain, for a scope that wants a different neutral than the site background without redefining the `--moss-color-bg` token. |
| `--moss-sheet-away` | `.moss-footnotes-lifted` | `1` | How far the lifted footnote sheet is from its place at the end of the page: 1 is away, 0 is in place. moss's script sets it as the page scrolls and removes it when the sheet closes. Not a theme hook: a hand-set value is overwritten. |
| `--moss-nav-toggle-size` | `:root` | `2.25rem` | The box of the header's search, language and theme buttons (the language toggle takes its height only). On a phone a breadcrumb header holds each of its rows at this height too, so the trail and the links stay the buttons' height and moving the buttons up beside the trail shifts nothing below; a theme that resizes the buttons sets it here rather than on each button. |
| `--moss-nav-link-gap` | `.nav-links` | `var(--_nav-link-gap)` | Space between the header's links, and how far the logo's spacer reaches back over it. Unset, it grows with the window from `--moss-space-sm` to `--moss-space-md`, and 19px on a phone or touch screen. Set it on `:root`, inside a media query for some widths only, rather than the links' `column-gap`, which leaves the spacer misplaced. |
| `--moss-nav-menu` | `:root` | `sheet below 20rem, unset above` | `sheet` folds the header's links into a sheet behind a menu button. moss sets it below 20rem; a theme turns the sheet on at its own breakpoint with one line in its own media query, `@media (max-width: 48rem) { :root { --moss-nav-menu: sheet; } }`, or off with any other value, and writes no sheet rules. A browser without style queries keeps the links in the header row. |
| `--moss-nav-phone` | `.nav-content` | `unset` | `1` where the header is wider than 20rem and narrower than 48rem, unset elsewhere: there moss first tries to keep the header on one row by drawing its gaps in. Not a theme hook. |
| `--moss-nav-width` | `.main-nav` | `var(--moss-site-max-width)` | Width of the header and floating navigation, including the gutters. Defaults to the site maximum. To align navigation with each page's reading column, use `body { --moss-nav-width: var(--moss-content-width); }` in the theme. |
| `--moss-escape` | `[data-width]` | `100%` | Width a `data-width` block escapes to. moss sets it per keyword (`wide`, `page`, `screen`); set it directly for a width the keywords do not cover. Always clamped by `min(…, 100cqi)`, so a narrow viewport stays safe. Under vertical typesetting the tokens are inert: every band stays in the column, which is already the full measure. |
| `--moss-success` | `.moss-input-feedback` | `#10b981` | Colour of a success message under a form field. |
| `--moss-error` | `.moss-input-feedback` | `#c85450` | Colour of an error message under a form field, and of comment-thread error states. The message of a one-line subscribe form does not read it; colour `.moss-subscribe-form .moss-form__status` in the theme. |
| `--moss-radius-md` | `.moss-subscribe` | `0.5rem` | Corner radius of the subscribe card. Set to `0` for a square-cornered form that matches a flat theme. |
| `--moss-mark-paint` | `.moss-mark` | `var(--moss-mark-ink)` | What the mark's black half is painted with. Unset, it takes the ink for the ground it is on — black on paper, a held-back near-white on dark, where a solid mass at full white out-weighs the name beside it — so a surface that wants the mark inked sets nothing. Set it to quiet the mark or give it a colour of its own; the colophon sets `currentColor`, which rests the mark in the credit's own grey and takes the ink back on hover. Set `--moss-mark-drop-paint` with it: a grey mark beside a green drop is a broken mark, not a quiet one. |
| `--moss-mark-drop-paint` | `.moss-mark` | `var(--moss-mark-drop)` | The same for the mark's green, the far-end ink the eye weighs. Unset, it takes the ground's drop colour (`#4f7031` on paper, lifted to `#a3d483` on dark). Reach for this pair rather than `opacity` whenever a surface wants the mark quieter: opacity bleaches the green to a sage grey while the black half merely fades, and the two-tone reading is the design. |
| `--moss-mark-fade` | `.moss-mark` | `0s` | How long the mark takes to change colour. The default snaps, which is what a surface that never recolours it wants. Give it a duration where the paint changes on hover or focus, so the mark fades rather than snaps — the colophon sets 240ms, the duration its wording fades out on. |
| `--moss-colophon-mark-ink` | `.moss-colophon-icon` | `var(--moss-footer-ink, var(--moss-mark-ink))` | The colour the colophon's mark takes for its black half when it shows in colour: reached for, and at rest on an archival copy. It is the footer's ink when the theme sets one, so the mark reads on a dark footer band, and moss's own ink otherwise. A theme sets `--moss-footer-ink`, not this. |
| `--moss-colophon-mark-drop` | `.moss-colophon-icon` | `var(--moss-footer-ink, var(--moss-mark-drop))` | The same for the mark's green: the footer's ink when the theme sets one, the ground's drop colour otherwise. A theme sets `--moss-footer-ink`, not this. |
| `--moss-place-marker` | `.moss-places-marker` | `#2d5a2d` | Colour of the places explorer's markers: the dots, the counts on clusters, and the ring a cluster opens into. A static place map's dots take it too, so one value recolours both. |
| `--moss-place-map-ar` | `.moss-place-map` | `3 / 2` | Aspect ratio of a static place map. moss sets it on a figure drawn over a historical layer (`data-map-cut`), so the figure is cut to the part of the frame the layer covers; read-only for a theme, which sizes the map through its container instead. |
| `--moss-place-focus` | `.moss-place-map` | `#1b4fd8` | Colour of the ring around a linked dot of a static place map while it has keyboard focus. Keep at least 3:1 against the land. |
| `--moss-place-marker-casing` | `.moss-places-marker` | `#ffffff` | Colour of the ring around a marker's dot and a group's badge. The page background by default, so that markers close together still read as separate dots. |
| `--moss-place-water` | `.moss-places-viewport` | `#dbe7ea` | Colour of the water behind the places explorer until its map has loaded. `.moss-place-map` already carries the site's light and dark values. |
| `--moss-place-tile-opacity` | `.moss-places-tiles` | `0` | How far the places explorer's regional map detail has faded in over the world map. The script sets it from the zoom. Not a theme hook: a hand-set value is overwritten. |
| `--moss-place-world-detail` | `.moss-places-viewport` | `1` | How much of the built-in world map's detail (sea-floor and relief bands, urban areas, rivers) the explorer shows: 1 down to its clean depth, falling to 0 past it, where only the flat land and water tones remain instead of enlarged shapes the data cannot support. Written by the explorer from the camera's zoom on every settle; detail layers are unaffected. Not a theme hook: a hand-set value is overwritten. |
| `--moss-place-land` | `.moss-places-viewport` | `#e3e6d5` | The flat land tone of the world map, which stays once its detail has faded past the clean depth. `.moss-place-map` already carries the site's light and dark values; the default here matches the light one. |
| `--moss-place-river-scale` | `[data-map-layer="rivers"]` | `1` | Scale on the width of the rivers in the places explorer, so that they stay equally thin at every zoom. The script sets it. Not a theme hook: a hand-set value is overwritten. |
| `--moss-section-color` | `body` | `unset` | The accent colour of the section a page sits in, written by moss as an inline style on `<body>` (and on a listing card for such a page, on the card's root element) when a folder's home page declares `color:`; the nearest coloured ancestor folder wins, and an ordinary page's own `color:` replaces it for that page alone. No moss style reads it, so nothing changes until a theme does: `var(--moss-section-color, var(--moss-color-accent))`. Not set on pages outside any coloured folder, so always give `var()` a fallback. |
| `--moss-section-text` | `body` | `unset` | A readable text colour for the section accent: the hue of `--moss-section-color`, adjusted until it reaches 4.5:1 contrast (WCAG 2) against moss's default page background, with one value for the light theme and one for the dark, switching with `data-theme` like moss's own colour tokens. A colour that already passes is used unchanged. moss derives it at build time and writes the two variants (`--moss-section-text-light`, `--moss-section-text-dark`) beside `--moss-section-color`, on `<body>` and on a listing card for the page; the default stylesheet picks the one for the current theme. Write `color: var(--moss-section-text, var(--moss-color-text))`. The guarantee is against moss's default `--moss-color-bg`: a theme that repaints the page background checks its own contrast. Not set on pages outside any coloured folder, so always give `var()` a fallback. |
| `--moss-section-text-light` | `body` | `var(--moss-color-text)` | The light-theme variant of `--moss-section-text`, written by moss as an inline style on `<body>` and on a listing card, beside `--moss-section-color`, when a folder's home page declares `color:`. The default stylesheet copies the variant for the current theme into `--moss-section-text`; a theme should read `--moss-section-text` instead of this. |
| `--moss-section-text-dark` | `body` | `var(--moss-color-text)` | The dark-theme variant of `--moss-section-text`, written by moss as an inline style on `<body>` and on a listing card, beside `--moss-section-color`, when a folder's home page declares `color:`. The default stylesheet copies the variant for the current theme into `--moss-section-text`; a theme should read `--moss-section-text` instead of this. |
| `--moss-sidenote-inset` | `body` | `0px` | How much width the page gives up on the right for the sidenote gutter, worked out from `--moss-sidenote-reserve` and applied as `<body>` padding. The places explorer's full-width figure adds it back, so the map still reaches the window's edge. Not a theme hook: set `--moss-sidenote-reserve` instead. |
| `--moss-nav-island-edge` | `body` | `0px` | The floating nav island bar's border width, 0 since the bar is a borderless row on the page's own ground. Declared on `body` with the bar's other geometry so the headerless controls that stand in the bar's end slot are placed from the same numbers. Not a theme hook. |
| `--moss-nav-island-pad-block` | `body` | `calc((3rem - var(--moss-size-lg) - var(--moss-nav-island-control-pad)) / 2)` | The floating nav island bar's padding above and below its controls, which makes the bar one 48px row. Declared on `body`, beside `--moss-nav-island-edge`, for the same reason. Not a theme hook. |
| `--moss-nav-island-pad-end` | `body` | `0px` | The floating nav island bar's padding at its end edge, before its last control or the headerless controls' slot. Declared on `body`, beside `--moss-nav-island-edge`. Not a theme hook. |
| `--moss-nav-island-control-pad` | `body` | `12px` | The island's sections button padding, both sides together; with its 1em glyph at `--moss-size-lg` it sets the bar's height, and the headerless controls are centred on that. Not a theme hook. |
| `--moss-nav-island-controls` | `body` | `2.25rem` | How wide the controls (`.nav-icons`) of a page with no header are in a row: the slot the floating bar keeps free at its end for them, and the room the first line of the page title keeps for them at the top. Measured and set by moss's script. Not a theme hook. |
| `--moss-nav-title-line` | `body` | `unset` | Where the centre of the page title's first line is, in px, on a page with no header: at the top of the page the controls (`.nav-icons`) stand centred on it. Measured and set by moss's script; unset on a page with no title. Not a theme hook. |
| `--moss-nav-island-controls-guess` | `body` | `3rem` | The room the page title's first line keeps for the headerless controls before the site runtime has measured them, or without scripting: 3rem for each control (one, two or three), more than any of them takes. Not a theme hook. |
| `--moss-contents-inset` | `body` | `32px` | How far the contents ruler stands from the window's left edge (its dashes start one `--moss-contents-pad` further in, where the headerless controls under the ruler start too). The lens's fade is placed from it. Not a theme hook. |
| `--moss-contents-pad` | `body` | `8px` | The contents ruler list's own side padding, which its hit strips reach back across. Not a theme hook. |
| `--moss-contents-dash` | `body` | `10px` | The length of a contents ruler dash at rest (and of a sections panel row's dash). Not a theme hook. |
| `--moss-contents-lane` | `body` | `unset` | The room kept free at the window's left edge for the contents list on a page with `contents: pictures`. Set only on a window at least 64rem wide with a mouse or trackpad, on a horizontal, left-to-right page; the page's column narrows to leave it free. Not a theme hook. |
| `--moss-page-inline` | `main > *` | `100vw` | The width of `main`, set by moss; outside `main` it is 100vw. Not a theme hook. |
| `--moss-contents-column` | `body` | `unset` | The page column before the contents list's lane narrows it: `--moss-content-width` as `body` resolves it, copied so the children of `body` can take the smaller of it and the room the lane leaves. Set only where `--moss-contents-lane` is. Not a theme hook. |
| `--moss-contents-veil` | `.moss-contents-ruler-veil` | `var(--moss-color-bg)` | The colour of the fade behind the open names of a `contents: pictures` list: the background colour of the block under the list's middle (a tinted band, or the page), read by the site runtime each time the list opens. Not a theme hook. |
| `--moss-contents-gutter` | `body` | `24px` | The clear space between the contents list's lane and the text column on a page with `contents: pictures`: part of `--moss-contents-lane`, and where the list's hit strips stop. Not a theme hook. |
| `--moss-contents-row` | `body` | `24px` | The height of one row of the contents ruler, at rest and in its hit strip; the title surfaces and the lens derive their sizes from it. The site runtime assumes 24px, so a theme should leave it. |
| `--moss-contents-measure` | `.moss-contents-ruler` | `34ch` | How wide an open name of a `contents: pictures` ruler may be; a longer title is ended with an ellipsis, never wrapped. A theme may set it on `.moss-contents-ruler`. |
| `--moss-contents-ink` | `.moss-contents-ruler-label` | `1` | How near an open row of a `contents: pictures` list is to the focused one, from 0 to 1, set on its link: the name's ink runs from a floor that keeps every name legible at 0 to full at 1. moss's script sets it while the list is open. Not a theme hook. |
| `--moss-place-figure-top` | `article.container > figure[data-moss-places-explorer]` | `0px` | The places explorer's distance from the top of the page in px, which is the header's height, so that the map fills the window below the header exactly. Measured and set by moss's script, again on resize. Not a theme hook: a hand-set value is overwritten. |
<!-- auto:end:custom-properties -->

## Component classes

The classes moss writes on the components it draws. Target them directly.

<!-- auto:start:components -->
| Class | Kind | Description |
|---|---|---|
| `.moss-cards` | container | A listing of child pages — auto-generated from a folder's children, or embedded with `![[folder/]]`. The single canonical container; layout density on `data-layout` (`grid` for cover-led tiles, `list` for cover+excerpt rows, `minimal` for text-only year-grouped indexes). Wrapped in `.moss-cards-container` to scope CSS container queries. |
| `.moss-cards-container` | container | The wrapper around `.moss-cards` in every layout, and the container its container queries measure (`container-type: inline-size`). A listing embedded in a page's text also carries its placement here: `data-width`, a `moss-align-left` or `moss-align-right` class, or a size as inline `style="width:NN%"`, which replaces `data-width` when both are written. The listing moss draws at the end of a page carries none of the three. |
| `.moss-cards-minimal-year-group` | container | Year-grouped section in minimal card layout (e.g. blog index). Modifier `--summary` collapses past years. |
| `.minimal` | instance | A second class on `.moss-cards-minimal-year-group`, for themes that use the shorter name. |
| `.moss-cards-minimal-year-group--summary` | container | On a `.moss-cards-minimal-year-group` drawn collapsed, such as a past year on a blog's index. |
| `.moss-card` | instance | One card in a listing, in every layout; it says its shape as `data-shape` (`grid`, `list` or `minimal`), so style one shape with `.moss-card[data-shape=X]`, which reaches it whichever route drew it. The element is an `<a>` for ordinary cards and a `<div>` for linkblog cards (`[data-linkblog]`). A card whose cover is a picture moss read carries the picture's width over its height as `--item-cover-ratio` in its `style` (`3 / 2`), for a theme that lays cards out by each cover's shape. |
| `.moss-card-link` | instance | The title link of a card with its own `.moss-card-action` links, which then is not one whole-card anchor. Its `::after` stretches over the card, so the card is still one click target; the card carries `position: relative`. |
| `.moss-card-cover` | instance | Cover media slot inside `.moss-card`. Gets `.moss-card-no-cover` modifier when the card has no picture, `data-cover="missing"` on a link card whose picture is not in hand, or `data-cover="quote"` when a sibling card in the same listing has a cover and this one doesn't. |
| `.moss-marquee-track` | instance | The strip that slides sideways: inside a `.moss-card-pictures[data-motion="marquee"]` (`motion:marquee`) or a `.moss-gallery[data-motion="marquee"]` (`:::gallery marquee`). It holds two `.moss-marquee-set`s and moves by one set's width, so the loop has no seam. A strip whose set is narrower than its box does not move. |
| `.moss-marquee-control` | container | The one button on a page that pauses and resumes every sliding strip, so a reader can stop the motion for good (WCAG 2.2.2). moss's script adds it before the first strip that moves; its label switches between "Pause motion" and "Play motion" and the choice is remembered across pages. Hidden when no strip moves, under prefers-reduced-motion and in print. A theme may restyle it but should keep it visible. |
| `.moss-marquee-set` | instance | One copy of a marquee's pictures. The first is the real strip; the second carries `aria-hidden` and `inert`, empty alt text and no links a reader can reach, and is not drawn at all while the strip is still. |
| `.moss-card-pictures` | instance | A strip of the page's own pictures in a summary row, in place of the single `.moss-card-cover`, when the listing says `pictures:N` (or `children_pictures: N`) and the page has more than one picture. Each picture is a `.moss-card-cover`. One row of equal columns on a wide screen; a sideways scroll row below 48rem. |
| `.moss-card-no-cover` | instance | Modifier applied to `.moss-card-cover` when no cover media is available. |
| `.moss-card-row` | instance | Row wrapper inside a list-layout `.moss-card` holding body + cover side-by-side. |
| `.moss-card-body` | instance | The card's text: kicker, meta, title, subtitle and description, on every shape. A `grid` card with a cover has a tinted band here (`--moss-cover-color`) with white title, meta and description (`--moss-cover-ink`). A theme that clears that band with `--moss-cover-color: transparent` sets `--moss-cover-ink` to its own text colour, or the text is white on the page. |
| `.moss-card-title` | instance | Title inside `.moss-card`. |
| `.moss-card-meta` | instance | The line above the title of a `.moss-card`: the date of an article, the number of pages in a folder, the domain of a link. An article's place follows its date when `location:` names one; a folder with its own `date:` shows that date and place, then its count. In vertical type it stands to the right of the title. |
| `.moss-stream` | instance | A listing drawn with `children_style: stream` or `style:stream`: one column, each page drawn whole, a hairline between pages. |
| `.moss-stream-item` | instance | One page in a stream: its title as a heading when it has one of its own, its body, then its date. A page that cannot be drawn whole (a folder, or a page that lists folders itself) also carries `moss-stream-row` and shows its title and opening words. |
| `.moss-stream-row` | instance | A stream item drawn as a row of its title and opening words, for a page that cannot be drawn whole: a folder, a page that lists folders itself, or the page the stream sits on. |
| `.moss-stream-title` | instance | The title of a page that has one of its own, as a link to the page. A post with no title has none. |
| `.moss-stream-body` | instance | The page's rendered body. Headings are one level lower than on the page itself, and ids are prefixed per page. |
| `.moss-stream-date` | instance | The page's date as a link to the page. |
| `.moss-stream-thread` | instance | The pages of one `in_reply_to` thread in a stream, drawn as one unit joined by a line: all of them up to three, else the first, a fold and the last two. |
| `.moss-stream-thread-more` | instance | The fold in a long thread: a link to its newest page saying how many pages are left out. |
| `.moss-thread` | instance | A page's thread: the other pages joined to it by `in_reply_to`, drawn as a stream draws them. |
| `.moss-in-reply-to` | instance | Above a page's title, the post elsewhere it answers, when `in_reply_to` names an http(s) address. |
| `.moss-card-credits` | instance | The names a term kind with `cards = true` shows on a listing card, in the meta after the date and place: each field's names in the kind's `fields` order, separated by `.moss-event-sep`. Plain text, never a link. |
| `.moss-credit` | instance | One credited name on a listing card, with its role inside. `data-term` is the term kind's key and `data-value` the slug of the name, the one its term page has in its address, so `.moss-card:has(.moss-credit[data-term="marks"][data-value="wanted"])` selects the cards that credit the term `Wanted` in the `marks` kind. |
| `.moss-card-action` | instance | A card's own link after its meta, beside the title link (`.moss-card-link`): an open event's `tickets:` and its `online:` (which keep `.moss-event-link .moss-event-tickets` / `.moss-event-online`), then each declared url field with `card = true` and `text` that holds a web address, labelled with that text. A field with `until` names a date field, and its link is gone once that day has passed. |
| `.moss-card-field` | instance | A declared field with `card = true`, drawn on a listing card or row of a page that has a value for it, in the meta after the date and the term credits, in the fields' declaration order. With `card = "kicker"` it is drawn instead as the first child of the card's title, inside `.moss-card-kicker`, on a grid or summary card (a row has no slot for it), and no longer in the meta. Never a link: a url field with `text` and a web address is drawn as a `.moss-card-action` instead. A text value keeps inline emphasis (`<em>`, `<strong>`, `<code>`) and drops a markdown link's target. `data-field` is the field's name; `data-value` is the slug of a choice's key in config (the text is its label), as on a placed choice, and for any other type the text itself without markup, so `.moss-card:has(.moss-card-field[data-field="mark"][data-value="wanted"])` selects the cards of one value. |
| `.moss-credit-role` | instance | The role after a credited name: the field's label, lowercased, after a comma. A kind of one field shows none. |
| `.moss-card-kicker` | instance | Eyebrow / overline above the title inside `.moss-card`. A declared field with `card = "kicker"` draws its `.moss-card-field` here as the first child of `.moss-card-title`, a block by default; `.moss-card-title > .moss-card-kicker { display: inline; }` runs it into the title's first line. On a card with action links it comes before the title link, never inside it. |
| `.moss-card-kicker-favicon` | instance | The linked site's icon before the domain, in the kicker of a `[data-external]` card. Absent when moss has no icon for the link. |
| `.moss-card-permalink` | instance | The ★ in the kicker of a linkblog card, a card whose page has `external_url:`. The card's title links to the publisher; the ★ links to the copy of the piece on this site. It reads as part of the kicker line: "Publisher · Year ★". |
| `.moss-card-title-link` | instance | The link around the title of a linkblog card. An ordinary card is one link as a whole; a linkblog card is a `<div>`, so its title, cover and description each link to the publisher and the ★ in its kicker links to the copy on this site. |
| `.moss-card-cover-link` | instance | Anchor wrapping the `.moss-card-cover` on linkblog cards — same role as `.moss-card-title-link` but for the cover image / media. Targets the canonical (external) URL. |
| `.moss-card-description-link` | instance | Anchor wrapping the `.moss-card-description` on linkblog cards — same role as `.moss-card-title-link` but for the description excerpt. Targets the canonical (external) URL. |
| `.moss-card-description` | instance | Excerpt / description paragraph inside a `.moss-card` — below the title in both grid- and list-layout cards. |
| `.moss-card-subtitle` | instance | The page's `subtitle:` under its title, on grid and summary cards and on list rows. Absent when the page has no subtitle. Muted and smaller than the title by default. |
| `.moss-lang-mark` | instance | The language of a listed page, after its title, when that page is in another language than the page listing it. The text is the language's name in the listing page's language and the mark carries that page's `lang`; the title and description of such a row carry the listed page's own `lang`. Absent on a row in the listing's language. Small, muted and outlined by default. |
| `.moss-embed-more` | instance | Trailing "More →" link on a truncated children listing (emitted when `children_limit` caps the embed); links to the folder's full index. Rendered as a sibling immediately after `.moss-cards-container`, so it sits outside the listing's flex `gap` and binds to the list via its own `margin-top`. |
| `.moss-folder-item` | instance | Modifier on `.moss-card-minimal` for folder-type entries in minimal listings. |
| `.moss-folder-title` | instance | Title text of a folder entry in minimal listings. |
| `.moss-folder-description` | instance | Description paragraph of a folder entry in minimal listings. |
| `.moss-folder-link` | instance | Modifier on `.moss-prefix-link` for folder-type links in minimal listings. |
| `.moss-prefix-link` | instance | Link with a prefix span (date or icon) and a title span. Used inside minimal cards. |
| `.moss-prefix-link-prefix` | instance | Prefix slot of a prefix-link (typically a date). |
| `.moss-prefix-link-title` | instance | Title slot of a prefix-link. |
| `.moss-prefix-link-text` | instance | Stacks a prefix-link's title over the page's subtitle. Present only on a row whose page has a subtitle; otherwise the title span sits directly in the link. |
| `.title` | instance | A second class on `moss-prefix-link-title`, as `date` is on the prefix span. |
| `.moss-prefix-link-suffix` | instance | Optional trailing slot of a prefix-link. |
| `.moss-callout` | standalone | An Obsidian callout (`> [!note]`). It also carries the class `callout`; its type is in `data-type`. |
| `.callout` | standalone | The class Obsidian gives a callout, on every callout beside `moss-callout`, so a theme written for Obsidian reaches it. Its type is in `data-type`. |
| `.moss-accordion` | container | A fenced div written `::: {accordion}`: the folded callouts directly inside it open one at a time. Callouts outside the fence, and in another fence, are not part of the group. |
| `.callout-title` | instance | Title row of a callout. |
| `.callout-content` | instance | Body container of a callout. |
| `.moss-embed` | standalone | An embed of any kind, which is in `data-type`. An audio or video embed also carries `.moss-embed-audio` or `.moss-embed-video`. A background video is `![[clip.mp4\|loop]]`, which adds `data-loop`. |
| `.moss-derived` | standalone | Wraps the text derived from a file by an embed of it (`![[file.ext#fragment]]`) that is ready, and carries `data-fragment`, so a theme can tell derived text from the author's own and lay it out beside the source file. The text inside is ordinary page content and renders as markdown. The `--pending` and `--skipped` forms are the status blocks that stand in while the text is being read or when it cannot be. |
| `.moss-derived--pending` | instance | Modifier: the text is still being read. In the local preview it shows the blueprint grid and a short line saying so; the build replaces it once the text exists, and a publish waits for that. |
| `.moss-derived--skipped` | instance | Modifier: no text will appear — the deriver declined the file or could not read it. Carries a reader-facing message. |
| `.moss-embed-figure` | standalone | Wraps an embed with a caption that is not an image (video, audio, PDF, iframe, 3D model, folder listing), as `.moss-image` wraps an image. It holds the `<figcaption>` and carries the embed's `data-width`, its `moss-align-*` class and its size (`style="width:NN%"`); the `.moss-embed` inside keeps its `data-type` and fills it. |
| `.moss-embed-pending` | instance | On an `.moss-embed` whose file is still downloading from iCloud Drive. It says so in place of the file, and moss rebuilds the page when the file arrives. moss gives it no style of its own. |
| `.moss-embed-audio` | instance | On every audio embed, beside `.moss-embed`. moss's own styles use `[data-type=audio]`; this class is there for themes. |
| `.moss-embed-video` | instance | On every video embed, beside `.moss-embed`. moss's own styles use `[data-type=video]`; this class is there for themes. Its `poster` is the video's 800-pixel thumbnail (`clip.thumb.jpg`); inside a `:::hero` it is `clip.poster.jpg` instead, the same frame at the video's own size (up to 1920x1080), because a hero shows the poster across the whole window until the video plays. |
| `.moss-embed-ipynb` | instance | On an embedded Jupyter notebook. |
| `.moss-embed-error` | instance | Error state for embeds whose target cannot be resolved. |
| `.moss-embed-missing` | instance | What stands where a page names something that is not in the folder: a folder listing (`![[journal/]]`), a transcluded page, or a picture or other media file (`Picture not found: slide.jpg`). A `div` as a block of its own, a `span` within a line of text. A missing picture or media file is seen in the preview only, since a site with one is not published. |
| `.moss-hero` | standalone | The hero: a picture or video with words, usually at the top of a page. `alt="…"` on the fence describes the picture; without it (and without an alt on a `![…](…)` or `![[…]]` embed) the picture is decorative. `data-width` is its width. `from="<folder>/\|<embed options>"` draws the hero from the first page of that listing (its picture, title, event line, description and a link); the hero's own `image=` and words show only when the listing is empty. |
| `.moss-hero-content` | instance | Text content slot inside `.moss-hero` — text laid ON the image. For text ABOUT the image, see `.moss-hero-caption`. |
| `.moss-links` | instance | Marks a paragraph made only of links, with nothing between them but spaces and line breaks (a link around a picture does not count): a row of buttons or a call to action, which CSS alone cannot tell from a sentence holding a link. moss draws nothing for it; it is a hook for themes. `.moss-links > a` is each link of the row and `.moss-links > a:only-child` is a lone call to action. |
| `.moss-bold-line` | instance | Marks a paragraph that is one bold run and nothing else, whatever the bold holds: a line standing as a small title, which CSS alone cannot tell from a sentence with one bold word in it (`:only-child` does not see the text around it). moss draws nothing for it; it is a hook for themes. `.moss-grid-card:has(> p.moss-bold-line:first-child)` is a grid cell that opens with one. |
| `.moss-section` | instance | One section of a page with `sections: true`: a `##` heading and what follows it up to the next, or the lead before the first. As wide as the window, its blocks in the page's column. moss draws nothing for it; it is a hook for themes. `.moss-section:nth-child(even of .moss-section)` is every other section. The endnotes and what moss adds after the page's own text stay outside it. |
| `.moss-hero-actions` | instance | A paragraph of a hero's words that holds nothing but links: the hero's call to action, each link drawn as a button. A link inside a sentence stays a text link in the words' colour, underlined. |
| `.moss-hero-captions` | standalone | Shared wrapper for the per-slide captions of a multi-slide hero, after the slides and outside the `<section>`. Each slide's caption is a `.moss-hero-caption` carrying `data-slide`; the container is `aria-live="polite"` so a slide change is announced. Placement: with hero content, in the hero's bottom stack directly above it (over the picture with a scrim; a quiet credit under the picture in a stacked phone hero), except `align=end` on a wide screen, where it sits at the bottom start beside the end-aligned content. |
| `.moss-parent-label` | standalone | The parent section's name, as a small link above the page title, in place of the header trail. Turned on by `breadcrumb: label` in the home page's frontmatter. |
| `.moss-hero-caption` | standalone | Caption or credit for a hero image, from `:::hero {caption="…"}`. A SIBLING of `.moss-hero`, immediately after it — not a child: the section is a fixed-height cropping frame, and a photographer's credit has to survive as text below the picture rather than be printed across it. Rendered as inline markdown, so a credit can be a link, exactly like a `byline:` / `colophon:` row. |
| `.moss-hero-closing` | instance | The hero that is the last block of `footer.md`: the page's closing picture. The footer drops its column, padding, divider and fill, and the picture runs the viewport's full width as the last painted thing on the page, with its words on it at every width (the build adds `data-mobile="overlay"`), starting where the article's text starts, and the colophon on its bottom edge. From 48rem its box takes the picture's own shape at the window's width, so the whole picture shows, even when taller than the window; the hero's `max-height=` caps it (emitted as `--moss-hero-max-height`), and the crop keeps the side away from the words (`align=top` keeps the foot) unless `image=` names a position, both of which the ink measurement follows. On a phone a kept panel ends in a fade into the picture instead of a hard edge. It is never darkened, and where its picture is quiet under the words the words sit in ink with no panel (`data-words`); its `caption=` is the picture's credit (`.moss-hero-credit`). With `align=top` the words start `clamp(8px, 2vw, 24px)` below its top edge and its display heading sets at a line height of 1.08, and a link in the words' row of links (`.moss-hero-actions`) is a button of weight 500 in the text colour, with its border, on the page colour at 80% (inverted on hover), so it reads on any picture whatever ink the words take. With no words it keeps its `data-align`, `data-fade` and credit. A `dark=` picture replaces the light one in dark mode through `data-hero-variant="light"\|"dark"` on each picture. `fade=top` fades its top into the page (`data-fade`); the words that sit in ink on that faded top take the theme's own page text colour and page colour (the darker of the two as the dark ink), not fixed inks. |
| `.moss-hero-credit` | instance | The closing picture's `caption=`, set small inside the picture at its foot, right-aligned to the end of the page's text column (not the window's edge) and on one line where it fits, above the colophon's row, instead of below the picture as an ordinary hero's caption is. It is in moss's UI face unless the theme sets `--moss-hero-credit-font`. It stays at the foot at every width, the last thing on the foot before the colophon. Its ink is measured there per theme (`data-credit`): the theme's secondary text colour or its page colour, whichever clears 4.5:1, or a small panel of its own where neither does. |
| `.moss-hero-slides` | instance | Wrapper holding the `.moss-hero-slide` images of a multi-image hero; the CSS ambient crossfade cycles one slide visible at a time. |
| `.moss-hero-pause` | instance | Pause toggle of a moving hero: a checkbox that stops the crossfade (no script) or the video sequence (script) while checked. Emitted with `data-slides` and with `data-sequence`; the accessible name is localized. Sits at the block-end inline-end corner (inline-start with `align=end`), 44px hit area, hidden under reduced motion. The rotation also pauses while the hero is hovered or holds keyboard focus. It pauses the crossfade only; a video slide keeps playing. In an all-video hero that plays as a sequence the same checkbox is emitted and the script reads it: checked holds the current video and stops the advance. |
| `.moss-hero-indicator` | instance | Clip indicator of an all-video (sequence) hero, added by the script as the first child of `.moss-hero-captions` (which it creates if the hero has no captions), so it sits directly above the caption at its inline start. One `.moss-hero-indicator-segment` per clip. Not emitted in the markup, and absent under reduced motion. |
| `.moss-hero-indicator-segment` | instance | One clip of the sequence indicator: a real button (34 x 24px target) drawing a 2px bar in the caption's colour. Labelled "Clip N of M" plus the clip's caption; `aria-current="true"` on the playing clip. Activating it jumps to that clip from its start (staying paused if the visitor paused). The playing clip's bar fills as the clip plays, driven by `--moss-hero-progress` (0 to 1) which the script sets from the video's time. |
| `.moss-hero-slide` | instance | One picture of a hero with two or more, which fade into each other. Under reduced motion the first one stays. |
| `.moss-image` | standalone | Wrapper around an inline `<img>` for sizing and figure semantics. `data-width` carries a named width token (body\|wide\|page\|screen); a content-relative width is instead emitted as inline `style="width:NN%"` (set by the editor drag-resize), which also forces the inner image to fill that percent box. Images narrower than the content column center horizontally. A captioned image is announced once, through its `<figcaption>`: when the alt is empty or only repeats the caption the inner `<img>` has `alt=""`. An alt that differs from the caption comes from an italic line under the image: `![description](x.jpg)` then `*caption*` on the next line. A picture inside a link with an italic line under it (`[![alt](x.jpg)](url)`, or the wikilink form) is a figure too, with the link around the `<img>` only and the line as its `<figcaption>`; without the line it stays a linked image in a paragraph. With scripting, a figure that has alt text or a caption opens in the full-screen viewer, and the viewer shows its `<figcaption>`, links included; a linked one is left to its link, except in a collage on a touch screen, where it opens and the viewer adds an "Open its page" link. |
| `.moss-quote` | standalone | A grid cell whose whole content is a blockquote followed by one italic line: the quote, with the line as its source in the `<figcaption>`. Only the source line links. Its words use `--moss-font-quote`. Matched only in a grid cell (a collage or a plain grid); in running prose the same shape stays a blockquote and a paragraph. When the source line links to an `http` or `https` address, the `<blockquote>` carries it as `cite`, and the page's structured data lists it under `citation`; a prose quotation whose last paragraph starts with an em dash and links the same way gets the same two. |
| `.no-viewer` | state | Written by the author on a fenced div, a `:::grid` or a `:::gallery` to keep the pictures inside it out of the full-screen viewer; they stay plain images. Pictures inside a link, a hero or a listing card never open it either. |
| `.moss-align-left` | standalone | Floats an embed to the left with the text running around it: an image, a captioned figure (`.moss-image`, `.moss-embed-figure`), a bare `.moss-embed`, or a `.moss-cards-container` listing. It takes at most half the column on a wide screen unless it has its own `data-width` or size, and below 48rem it is a full-width block. The class is on the embed's outermost element, except that an image in a figure carries it on the `<img>` and the figure floats. |
| `.moss-align-right` | standalone | Floats an embed to the right with the text running around it, as `.moss-align-left` does to the left. |
| `.moss-article-title` | instance | Article-page H1 title emitted from frontmatter. |
| `.moss-eyebrow` | standalone | A small line above the page title holding every declared field whose `place` is `eyebrow`, in declaration order, one `<span data-field>` each. The spans are separated by a single space, so the fields stay separate words in the page's text; the visible separator is drawn by the stylesheet from `--moss-eyebrow-separator` and absorbs that space. Emitted only on a page that has a value for such a field. |
| `.moss-title-beside` | standalone | Pairs a page's leading picture with its title block (eyebrow, title, subtitle, facts) in two columns from 48rem up, stacked below. Emitted only on a page with `title_block: beside-picture` whose body opens with a picture; the picture comes first, the title block follows in a plain div. |
| `.moss-subtitle` | standalone | A line under the page title holding the first declared field, in declaration order, whose `place` is `subtitle`. Emitted only on a page that has a value for it. |
| `.moss-field-group` | standalone | The element a declared group draws in its `place`: the group's parts that have a value, in the order `of` names them, each in its own `<span data-field>`, separated by one space that the stylesheet's `--moss-field-group-separator` absorbs. It sits on the subtitle, key-figure or facts element of its place, or in the eyebrow as a span. Emitted only on a page that has a value for at least one part. |
| `.moss-key-figure` | standalone | A large number under the page title for a declared field whose `place` is `key-figure`: the count in a `<data value>` element, then its noun; any other value, such as a word or a date, is one `<span>`, so `.moss-key-figure > span:only-child` styles it. One paragraph per such field, in declaration order. Emitted only on a page that has a value for it. |
| `.moss-facts` | standalone | A list of the page's declared fields whose `place` is `facts`: one `<div data-field>` per field in declaration order, with the field's label in `<dt>` and its value in `<dd>`. A row for a `choice` field also carries `data-value`, the slug of the choice's key as written in config. On a wide screen the list sits in the right margin beside the title; on a narrow, vertical, full-width or sidebar page, or one with sidenotes, it stays in the flow. Emitted only on a page that has a value for such a field. |
| `.moss-article-end` | standalone | The end block of an article: a partial with `slot: before-article-end`, saved in a folder, written once and drawn at the end of every article in that folder and the folders beneath it, the nearest file winning. It comes after the article's own end sections, inside the article and before comments and series navigation, and stays out of feeds, search and email. A language tree uses only blocks in its own folders. The default stylesheet gives it its top margin and nothing else. |
| `.moss-field-end` | standalone | The section a page field of type `page` or `pages` draws when its `place` is `end`: after the page's body, inside the article and before comments and series navigation. A `<h2 class="moss-field-end-label">` carries the field's label, then one summary card per linked page that resolves, headlined by the linked page's own opening heading when it has one that differs from its title, with `pictures` of its pictures as a strip. Emitted only on a page that has a value for the field. |
| `.moss-field-end-label` | instance | The heading of a `moss-field-end` section: the field's `label`, or its name capitalised when it has none. |
| `.moss-align-end` | standalone | The automatic place map as a block of its own rather than a float: after a body with no text, or at the head of the facts column. At its usual width on the end edge, full width on a phone. |
| `.moss-facts-column` | standalone | The facts list headed by the page's automatic place map, on a page that has both a `facts` field and a locator. It takes the list's place in the right margin or the flow, and the map fills its width above the first fact. Without a locator the list stands alone as `moss-facts`. |
| `.moss-heading-anchor` | instance | The `#` link at the end of a section heading in a page's text, pointing at that heading. The element is empty and the `#` is drawn by the stylesheet, so selecting a heading never copies it. A press copies the address, and `data-copied` is on the mark while it shows a check. The page's title, other level-1 headings and the headings in a `:::hero` have none, and a heading in a `:::grid` cell has one only when its id is named, `## Setup {#setup}`. `[site] heading_anchors = false` turns every mark off. |
| `.moss-heading-end` | instance | A section heading's last run of text in one box with its `moss-heading-anchor`, so a heading a theme lays out with `flex` or `grid` has no extra item. A heading that ends in a link, emphasis or code has none, and its mark is the heading's own child. Unstyled. |
| `.moss-nobreak` | instance | Wraps a run of digits joined by hyphens or dashes (a year range such as 1626–1705) in a heading, so the run is never split across two lines; the build adds it to the page title, a folder title and every body heading, and nowhere else. Styled `white-space: nowrap`. |
| `.moss-grid` | container | The container of a `:::grid`. `no-cards` on the fence sets `data-kind` on its cells. With one cell to a row, `data-beside` sets each card's picture beside its words, so hand-picked page links read like a summary listing. `data-width` is the grid's width; `data-scroll` marks a scrolling row. |
| `.moss-grid-card` | instance | Card instance inside `.moss-grid`. Its variant is the `data-kind` attribute. |
| `.moss-gallery` | container | The container of a `:::gallery`. `data-width` is its width. |
| `.moss-gallery-item` | instance | Single image entry inside `.moss-gallery`, with its caption under the link when the author wrote one. |
| `.moss-gallery-caption` | instance | The visible caption of a gallery item: the italic line under the image in `:::gallery`, inline markdown so it may hold a link. It sits under the image link, never inside it, and the full-screen viewer shows it, links and credit included, as the large view's caption. An item without the line has none, and `:::gallery rows` keeps the caption under its item. Under a line of several pictures in running text, the italic line captions the whole row and follows the gallery. |
| `.moss-gallery-link` | instance | The link around a gallery image. With scripting it opens the image in the full-screen viewer (the same one as the media collection pages), stepping through the page's pictures, the gallery's included, with the arrow keys; without scripting it opens the full-size image. `href` is the full image and `data-title` is its caption. |
| `.moss-buttons` | container | A row of `.moss-btn` buttons. The inverted row is `data-style="inverted"`. |
| `.moss-btn` | standalone | A button. Its role is in `data-role`. A `:::buttons` link that leaves the site carries `target="_blank" rel="noopener"` and ends in a `.visually-hidden` span saying, in the page's language, that it opens in a new tab. |
| `.moss-btn__label` | instance | Label span inside `.moss-btn`. |
| `.moss-btn__check` | instance | Success checkmark slot inside `.moss-btn`. |
| `.moss-btn__spinner` | instance | Loading spinner slot inside `.moss-btn`. |
| `.moss-edition` | standalone | Footer block on every page of a site with `[site] archival = true`: the build date and id, a link to the published source, the citation block and the licence. |
| `.moss-edition-line` | instance | The edition date and short build id, with a link to the source copy under `_moss/source/`. |
| `.moss-cite` | instance | The citation block: a label and one line naming the author, page, site, edition and address. |
| `.moss-cite-label` | instance | The citation block's label, in the page's interface language. |
| `.moss-cite-text` | instance | The citation itself, plain text a reader can copy. |
| `.moss-edition-rights` | instance | The site's `[site] license`, stated after the citation on every page. Absent when the site declares no licence. |
| `.moss-members` | standalone | Public fallback for a members page: its access notice and, except on a paid page, a subscribe form. Only the public preview is built; no private body is emitted, including for paid pages. |
| `.moss-subscribe` | standalone | Newsletter subscribe block (auto-injected into footer when email channel configured). |
| `.moss-subscribe-script` | instance | On the `<script>` moss adds to `<head>` of a page with a subscribe form. It has no look; a script can find or remove moss's own by it. |
| `.moss-subscribe-form` | instance | Form element inside `.moss-subscribe`. |
| `.moss-btn-slot` | instance | Fixed-width slot wrapping a form's submit button; used by both the subscribe and comment forms to prevent layout shift across idle/loading/success states. |
| `.moss-subscribe-status` | instance | Status message shown after submit (success/error). |
| `.moss-subscribe-subscribed` | instance | Shown in place of the field and button while the page's root carries `data-moss-subscribed` (a browser signed in to the site); hidden otherwise. |
| `.moss-subscribe-status__icon` | instance | Icon slot inside `.moss-subscribe-status`. |
| `.moss-subscribe-landing` | standalone | Standalone subscribe landing page surface (larger variant). |
| `.moss-calendar-links` | standalone | Closing line of an event page ("Add to calendar") or of a folder that holds events (its calendar file and a webcal subscribe link). |
| `.moss-calendar-link` | instance | One calendar link: the .ics file, or the webcal:// subscription. |
| `.moss-external-link` | standalone | The link out at the end of a page with an http(s) `external_url:`, named by that address's host. Left out when the body already links to that address. |
| `.moss-series-nav` | standalone | Series navigation bar (prev/next/collection) on the pages of a folder whose home page sets `series:` (`true` or a list). Ordering the folder with `sort:` or `order:` does not draw it. |
| `.moss-series-nav-links` | instance | Row holding prev/next links in series nav. |
| `.moss-series-nav-link` | instance | Individual link inside series nav. Modifiers: `moss-series-nav-prev`, `moss-series-nav-next`, `empty` (placeholder). |
| `.empty` | instance | Co-class on a series-nav link with nowhere to go — the previous link on the first entry, the next link on the last. The element is still emitted so the pair keeps its layout. |
| `.moss-series-nav-prev` | instance | Previous-page modifier on a series nav link. |
| `.moss-series-nav-next` | instance | Next-page modifier on a series nav link. |
| `.moss-series-nav-arrow` | instance | Arrow glyph inside a series-nav link. |
| `.moss-series-nav-title` | instance | Title text of the destination page in a series-nav link. |
| `.moss-series-nav-collection` | instance | Collection-listing slot in series nav (sibling pages). |
| `.moss-series-nav-collection-row` | instance | Row inside the collection listing of series nav. |
| `.moss-series-nav-position` | instance | Where this page sits in its series — "2 of 3" / 「第 2 篇，共 3 篇」. Counts only the pages still in the reading order, so a page that stepped out with `series: false` is not in the total. Omitted when the folder holds a single page. |
| `.moss-collection-cover` | standalone | Header surface on a collection landing page. |
| `.moss-collection-cover-row` | instance | Row inside `.moss-collection-cover`. |
| `.moss-collection-cover-body` | instance | Body content slot inside `.moss-collection-cover`. On a folder home with a cover this slot holds the whole body, embedded listings included; to style only the prose, target its paragraphs. |
| `.moss-input` | standalone | A text field. |
| `.moss-field` | container | Form field group (label + input). Modifier `--inline` for horizontal layout. |
| `.moss-label` | instance | The label of a `.moss-field`. `.moss-label--small` is a smaller one. |
| `.moss-link` | standalone | A link in running text, or a button drawn as one. `--subtle` is a muted variant. |
| `.moss-field--inline` | instance | On a `.moss-field` whose label and input stand on one line. |
| `.moss-label--small` | instance | On a smaller `.moss-label`. |
| `.moss-info-grid` | container | Rows of a label and a value in two aligned columns. |
| `.moss-row` | container | A row of `.moss-field`s of equal width. |
| `.moss-input--boxed` | standalone | A text field with a full border. While focused it takes the accent on its own edge instead of an outline. |
| `.moss-input-feedback` | instance | Auto-save status hint slot under `.moss-field`. Three state modifiers: `--success`, `--error`, `--fade-out`. |
| `.moss-input-feedback--success` | instance | Success state modifier on `.moss-input-feedback`. |
| `.moss-input-feedback--error` | instance | Error state modifier on `.moss-input-feedback`. |
| `.moss-input-feedback--fade-out` | instance | Transient fade-out modifier on `.moss-input-feedback` (applied after a success message to dismiss it). |
| `.moss-comments` | standalone | The comments under a page: the thread and the form. |
| `.comment-form-slot` | instance | The place on the page where the comment form is drawn. A reply moves the form to another one. |
| `.comment-form` | instance | The comment submission form. `data-state` carries the submission lifecycle, so a theme can style submitting and error states without watching the network. |
| `.comment-form-meta` | instance | Row holding the commenter identity fields (name, and email where configured), as distinct from the comment body textarea. |
| `.comment-form-status` | instance | The line that says whether a comment was sent, read aloud by screen readers at once. |
| `.comment-form-submit` | instance | Co-class on the comment form's submit button, alongside `moss-btn`. `aria-busy` tracks the in-flight submission. |
| `.comment-field` | instance | A text input inside the comment form. Applied to every field so a theme styles them once rather than per name. |
| `.moss-service-inactive` | instance | Co-class applied to `.moss-comments` and `.moss-subscribe-form` when the backing service is not configured. Hidden by default in published sites and revealed inside the preview chrome so authors can see the inactive surface during editing. |
| `.moss-preview-popup` | chrome | The card that opens when a reader points at an internal link, with the linked page's title, description and opening words. It opens only for a wikilink in a paragraph of the page's main text; links in a hero, figure or caption, card or card grid, list, navigation, header or footer never open it. `[site].link_preview = false` in `.moss/config.toml` turns it off. |
| `.moss-preview-title` | instance | Title slot inside `.moss-preview-popup`. |
| `.moss-preview-desc` | instance | Description slot inside `.moss-preview-popup` (from frontmatter `description`). |
| `.moss-preview-text` | instance | Excerpt slot inside `.moss-preview-popup` (auto-extracted from the linked article body). |
| `.moss-skip-link` | chrome | First focusable element in `<body>`, before the nav island and header. Visually hidden until it receives keyboard focus, then jumps to `<main id="main-content">` (WCAG 2.4.1). Themes may restyle it but should keep it off-screen at rest and visible on `:focus`. |
| `.moss-colophon` | chrome | Footer colophon credit appended by moss, the last child of the page's `<footer>` (after `</main>`, as a direct child of `<body>`, on a page with no footer). Carries its own margin and block padding, and so does its link. `[site] colophon = false` leaves the element out of every page; the footer keeps its own end space either way; a theme that places the mark in its own row sets the colophon's whole `margin` (the end margin cancels the footer's end space) and padding and keeps the link's padding, which holds the line the hover wording appears on. Shows the moss mark alone at rest, quiet in the same muted grey as the footer above it; on hover or keyboard focus the mark takes its ink and the name fades in beneath it, without moving the mark. |
| `.moss-colophon-icon` | instance | The moss mark in the line `.moss-colophon`, 1.25rem wide. It rests in the line's muted colour and takes its own colours when the credit is hovered or focused. On a site with `[site] archival = true` it is 1rem, in its own colours at rest, and closes the edition line. Decorative: the link's `aria-label` carries the name. |
| `.moss-colophon-label` | instance | Localized attribution wording inside `.moss-colophon`. Transparent at rest and faded in on hover/focus, positioned out of flow beneath the mark so the reveal shifts nothing — it stays in the DOM because it is the link's accessible name. Carries `.moss-wordmark` for the face. |
| `.moss-colophon-credit` | instance | The site's own line (`[site] credit`, inline Markdown) before moss's mark, inside `.moss-colophon`, in the footer's smallest size and muted ink (`--moss-footer-ink`). It wraps like text, centred. Only its links are underlined, at 40% of the ink at rest and the full ink on hover and focus. Its stylesheet ships only when the key is set. Not the page `colophon:` rows (`.moss-article-colophon`) and not a hero's `caption=` (`.moss-hero-credit`). |
| `.moss-colophon-dot` | instance | The middle dot that joins `.moss-colophon-credit` to the mark. It leads the mark's link, so on a narrow line the two wrap together. Decorative, so it is hidden from assistive technology. |
| `.moss-mark` | chrome | The moss mark: black ink on a light ground and near-white on a dark one, with a green drop. A built site draws it once, in `.moss-colophon-icon`. To recolour it set `--moss-mark-paint` and `--moss-mark-drop-paint` together, and `--moss-mark-fade` for how long the change takes. |
| `.moss-wordmark` | chrome | moss's name beside or beneath the mark. In Chinese it is set in Long Cang, the running hand that matches the mark's real ink, keyed on the element's inherited `lang`; the Latin `moss` stays in the body face. Size is the surface's to set — the colophon's label is one instance. |
| `.moss-shell-frame` | chrome | On `<html>` while the page shows in the moss app's preview. Never on a published page. |
| `.moss-mobile-frame` | chrome | On `<html>` while the moss app's preview shows the page at phone size. Nothing in moss's styles uses it, and it is never on a published page. |
| `.main-nav` | chrome | The site's navigation bar, in the header. |
| `.date-line` | chrome | Byline row under an article title: the publication date on the left, the reading-size control on the right. Emitted only when the page has a `date`. |
| `.date` | instance | The formatted publication date inside `.date-line`. Text is localized to the page's language. |
| `.moss-event-meta` | container | The event facts of a page with `start`, in place of the posted date inside `.date-line`: the time, the `status` label, the place, and the `tickets` / `online` links. Also carries `.date`. Absent on a page without `start`. |
| `.moss-event-time` | instance | A `<time>` element holding the event's human-readable time (localized to the page language, with the end when `end` is set). Its pieces carry the same `.moss-when-*` spans as a listing's time, so a theme can lay the date out as it likes. `datetime` is the start as written, venue-local, with no zone offset. Struck through when the event is cancelled. |
| `.moss-event-status` | instance | Text label for `status` (Cancelled, Postponed, Moved online, Rescheduled), beside the time. Absent for a scheduled event. |
| `.moss-event-place` | instance | The event's `location` as plain text, in the page's meta line and after the time in a listing row or card (preceded there by `.moss-event-sep`). On the page it is emitted only when the place did not resolve to a place page; a resolved place shows in the linked place line under the meta line instead. |
| `.moss-event-link` | instance | A `tickets` (label Tickets) or `online` (label Online) link; only http and https addresses are linked. |
| `.moss-event-calendar` | instance | The "Add to calendar" link to the event's `.ics` file, after the tickets and online links. Carries `.moss-event-link` too. |
| `.moss-event-tickets` | instance | The `tickets` link, which also carries `.moss-event-link`. An event card with `tickets:` in a listing carries one too, after its meta, as a `.moss-card-action`. |
| `.moss-event-online` | instance | The `online` link, which also carries `.moss-event-link`. An event card with `online:` in a listing carries one too, after its Tickets link. |
| `.moss-event-upcoming` | instance | The word "Upcoming" (translated) after the time of an event that has not ended, on a card or a list row in a folder listing. Past events carry no label; their `data-when="past"` is the hook. |
| `.moss-event-sep` | instance | The separator between an event's time and its place in a listing row or card. |
| `.moss-when` | container | An event's time in a listing item (list row, card, grid card), in place of the compact date: a `<time>` whose `datetime` is the start as written, venue-local. The visible text is the same words the event page shows (localized to the page language). Each piece sits in its own span so a theme can lay the date out as it likes, for instance a large day numeral. The same spans appear inside an event page's `.moss-event-time`. |
| `.moss-when-weekday` | instance | The weekday name. |
| `.moss-when-month` | instance | The month name (`11月` in Chinese). |
| `.moss-when-day` | instance | The day of the month (`1日` in Chinese). |
| `.moss-when-year` | instance | The year (`2026年` in Chinese). |
| `.moss-when-time` | instance | The time of day, with the end when `end` is later the same day. Absent for an all-day event. |
| `.moss-when-sep` | instance | The separator between an event's date and its clock time; hide it to set the time on a line of its own. |
| `.moss-cards-group` | container | A run of listing items under `children_group: upcoming` (or `group:upcoming` on an embed). An empty run is not emitted. Computed when the site is built. |
| `.moss-term-line` | container | One field's names as links to their term pages, under the page's title after the byline, drawn for a term kind with `line = true` (on by default for a place-typed kind, which also carries `moss-place-line`). One line per field, in the kinds' order and each kind's `fields` order. Absent on a page whose only name in the field is its own title. |
| `.moss-term-line-label` | instance | The field's role before the names, the text a term page heads that field's section with. Hide it visually for a line that reads as a kicker. |
| `.moss-byline` | container | Credit block under the page title, below `.date-line` when there is one. Emitted from the `byline` frontmatter field on every page kind — articles, folder indexes, the homepage and plain pages alike — one `.moss-byline-row` per authored line. On a page moss gives no title of its own (the homepage, a `home: true` folder page, a plain page) it sits under the author's own opening `<h1>`, or at the top of the page content when the body has none. Absent when the field is. |
| `.moss-byline-row` | instance | One credit line. Its content is the author's text rendered as inline markdown, so a row may contain links or emphasis. moss does not know which part is a role and which is a name — style the whole row. |
| `.moss-article-colophon` | container | Credit block at the FOOT of the page, emitted from the `colophon` frontmatter field — where the piece first ran, contributor biographies, production credits. Same rows as `.moss-byline`, different end of the page. Emitted on every page kind: inside `<article>` on an article page, and last in the page content everywhere else — after the children listing on a folder index or the homepage — where the enclosing element is not an `<article>` despite the class name. Unrelated to `.review-colophon`, which is the review feature's book card. |
| `.moss-article-colophon-row` | instance | One foot-credit line, rendered as inline markdown exactly like `.moss-byline-row`. |
| `.site-name` | instance | The site title link at the left of the nav bar. On a non-home page the same slot may instead carry `.breadcrumb-segment`. Absent on every page under `[site] header = "nav"`, which drops the brand from the header in favor of a leading Home item in `.nav-links`. |
| `.breadcrumb-segment` | instance | One ancestor link in the nav-left breadcrumb trail, used in place of `.site-name` once the page is below the site root. |
| `.nav-icons` | chrome | Right-hand icon cluster in the nav bar (search, theme toggle, and similar). Stationary chrome, present whether or not the site has nav links. Under `[site].header = "none"` it is the next sibling of `.moss-nav-island`, placed by the island's state (see its `data-header`). |
| `.nav-left` | chrome | Left group of the nav bar. Holds either `.site-name` or the breadcrumb trail, never both — or, under `[site] header = "nav"`, neither: the element itself is not emitted, and `.nav-right` takes the full row. |
| `.nav-right` | chrome | Right group of the nav bar: the mobile menu button, the nav links, and the icon cluster, in that order. |
| `.nav-links` | chrome | The nav link list. The link for the page currently being viewed carries the bare class `active` — style `.nav-links .active`, not a `moss-` class — and `aria-current="page"`. Below 20rem (320px) the list becomes a full-screen sheet under the header, opened by `.mobile-menu-button`; set `--moss-menu-bg`, `--moss-menu-ink` and `--moss-menu-link-size` to restyle it rather than its selectors. Under `[site] header = "nav"` the list always opens with an unstyled Home link ahead of the site's own nav items. That mode drops the breadcrumb trail, so a nav item whose section contains the page being viewed — without being that exact page — carries `active` and `aria-current="true"` instead of `"page"`, the one remaining cue for which section a deep page is under. |
| `.moss-nav-group` | chrome | A header entry that has a submenu: the folder's own link, its `.moss-nav-sub-toggle` and its `.moss-nav-sub` list, together. Written when a header page sits inside a header folder; a header without such pages has none. |
| `.moss-nav-sub-toggle` | chrome | The button that opens and closes a `.moss-nav-sub` list. It is written `hidden` and shown by the site script, so without the script the list stays a plain set of links; `aria-expanded` carries its state. |
| `.moss-nav-sub` | chrome | A header folder's submenu: the header pages inside that folder, a third level joining the same list. The site script keeps an open list inside the viewport. |
| `.site-logo` | instance | Optional logo image inside the site-name link. Decorative by construction (`alt=""` + `aria-hidden`), because the adjacent text already names the site. A raster logo carries its intrinsic `width` and `height`, so the header does not move when it loads; an SVG logo carries neither. |
| `.breadcrumb-label` | instance | The text inside a breadcrumb segment, the part that shortens with an ellipsis when the trail runs out of room. |
| `.breadcrumb-current` | instance | The final, non-linked breadcrumb segment, the page you are on, drawn only where the trail must name it (a places root). `.breadcrumb-segment` is the linked form for ancestors. |
| `.breadcrumb-separator` | instance | The `/` between breadcrumb segments, hidden from assistive technology and drawn in `--moss-border-strong` (3:1 non-text contrast). Restyle or hide this rather than trying to remove it from the markup. |
| `.mobile-menu-button` | chrome | The hamburger. Emitted on every page and hidden by media query above the mobile breakpoint — it is not conditionally rendered, so a rule that shows it always will. While the menu is open its three strokes form a cross; its `aria-label` stays "Menu" and `aria-expanded` carries open or closed. |
| `.nav-search-btn` | instance | Search button in the nav icon cluster. Its glyph is `.search-icon`. |
| `.search-icon` | instance | The magnifier glyph. Sized in `em` and stroked with `currentColor`, so it follows the button's font-size and color rather than needing its own rule. |
| `.nav-theme-btn` | instance | Light/dark toggle in the nav icon cluster. Its glyph is `.theme-toggle-icon`. |
| `.theme-toggle-icon` | instance | The sun/moon glyph. One SVG whose clip path animates between states — restyle it, but do not expect two separate icons to swap. |
| `.nav-lang-toggle` | chrome | The language switcher. Present only when the site has more than one edition among the three the switcher resolves (English, Simplified Chinese, Traditional Chinese) — a `ja/` or `fr/` tree publishes but adds no entry here. |
| `.nav-lang-current` | instance | The edition being viewed, as inert text rather than a link — style the current-language affordance here. |
| `.nav-lang-link` | instance | A link to another edition of the same page. Carries `hreflang`, so `[hreflang="en"]` is a stable hook for per-language styling. |
| `.moss-nav-island` | chrome | Floating navigation island: a one-line bar, aligned to the header, revealed on scroll-up once the masthead has left the screen. Opt-in — a site gets none until it sets `[site].floating_nav = true` (the Services-tab toggle writes that key), or `[site].header = "none"`, which pins it instead (see `data-header`). On a site that opted in, every page with a breadcrumb trail has it. It carries the sections button where the page's sections are worth listing, decided by the build from the page's text: at least two sections at the shallowest heading level the page uses (`##`, or `###` without one) each hold 80 words of paragraphs, quotes, callouts and list items, a CJK character counting as half a word (grids, card listings, buttons and embeds do not count). `contents: pictures` brings the island and the button regardless. `--moss-nav-island-display: none` forces it off from CSS, media query included. |
| `.moss-nav-island-bar` | instance | The visible rounded bar. It follows the header width setting, capped at the site maximum. |
| `.moss-nav-island-trail` | instance | The breadcrumb inside the island. Same segment classes as the masthead's, plus the current page as a final crumb. It never wraps: ancestors fold into `.moss-nav-island-more` until the row fits. |
| `.moss-nav-island-current` | instance | The page you are on, as the trail's last crumb. The only crumb permitted to truncate — an ancestor either fits whole or folds away. |
| `.moss-nav-island-more` | instance | The button that stands for the ancestor pages the trail has no room for. It names them on hover and lists them when pressed. |
| `.moss-nav-island-actions` | instance | Button cluster at the island's end edge. Holds the sections button only, and is absent without one — theme, language and search stay in the masthead. Under `[site].header = "none"` there is no masthead: the sections button sits directly in the bar after the site's name, and the `.nav-icons` cluster that carries those controls follows the island. |
| `.moss-nav-island-sections` | instance | Opens this page's section list. Present in an emitted island unless the page's sections are too short to list, and shown only on a page with two or more sections, so it always has something to open. The glyph is a small ruler, and the button's name is its `aria-label`. The site runtime hides the button while the contents ruler is on screen (not under `[site].header = "none"`, where the island stays). |
| `.moss-nav-island-menu` | instance | Popover opened by `.moss-nav-island-more`, by a folder's word in the trail (`data-path-menu`) or by `.moss-nav-island-sections`. In the sections menu every row leads with a short dash (darker once read, a long accent dash for the current section) in a gutter all rows reserve, so the labels line up in one column whether or not a row is current. |
| `.moss-breadcrumb-more` | instance | The button in the header's trail that stands for the ancestor pages it has no room for. It names them on hover and lists them when pressed. Present, hidden, on a trail of three or more steps. |
| `.moss-breadcrumb-menu` | instance | Popover of the masthead's trail: the folded ancestor levels, opened by `.moss-breadcrumb-more`, or a folder's pages, opened by its word (`data-path-menu`). A sibling of `.nav-left` (which clips its own overflow), positioned against `.nav-content`. Same shape as `.moss-nav-island-menu`. Made by the site runtime; absent from emitted HTML. |
| `.moss-nav-island-progress` | instance | Reading-progress track along the island's own bottom edge — not a separate bar across the window. Currently measures document scroll. |
| `.moss-nav-island-progress-fill` | instance | The filled portion of the progress track. Its `width` is written inline by the site runtime; with JavaScript off it stays at 0 and the track reads as empty. |
| `.moss-contents-ruler` | chrome | Contents ruler: one short dash per section in the left margin, pinned to the window and vertically centred, with the section titles opening to its right on hover or focus. Added by the site runtime (never in emitted HTML) beside `<main>` on a page where the nav island is live, and only where the margin leaves a title at least 96px (a ruler on a page with `contents: pictures` needs only room for its dashes); hidden under vertical typesetting, in print, when the dashes do not fit the window's height, and while the article's body is off screen. |
| `.moss-contents-ruler-dash` | instance | One section's mark: 10px by 1px at rest, darker once read, 18px by 2px in the accent colour for the current section. |
| `.moss-contents-ruler-label` | instance | A section's title, to the right of its dash and hidden until the ruler is hovered or focused. Cut in the middle to the room left before the text column; the link carries the full title as its accessible name. On a page with `contents: pictures` it is one line of up to about 34 characters (`--moss-contents-measure`), ended with an ellipsis beyond, and may reach over the page; the link carries the full title as its accessible name and tooltip. |
| `.moss-contents-ruler-veil` | instance | A soft fade of the page colour behind the open names of a `contents: pictures` ruler, from the window's edge, so they read over the page; not a panel, with no edge or shadow. Not drawn and takes no pointer at rest; while open it spans the drawn rows and counts as part of the ruler, so a pointer over it keeps the list open and a click on it goes to the focused row. Written by the site runtime. |
| `.moss-contents-ruler-pic` | instance | A 64 by 48px picture standing for a section on a page with `contents: pictures`: the section's first image, read from the image already on the page at the narrowest width moss generated, with that image's focal point (`object-position`). Shown after the name of the focused row only, unfolding from a thin line. Written by the site runtime; a section with no image has none. |
| `.moss-nav-island-section-title` | instance | A sections-panel row's title, in a box of its own beside the row's picture, on a page with `contents: pictures`. Rows without a picture hold their title directly. Written by the site runtime. |
| `.footer-default` | chrome | The generated footer link row, emitted only when the site has no authored `footer.md`. Authoring a footer replaces it, so a rule targeting this stops applying the moment the site gains one. |
| `.footer-link` | instance | One link in the generated footer row (RSS and similar). Off-site ones also carry `data-external`. |
| `.footer-bottom` | chrome | The footer's bottom row: everything in `footer.md` after its first `---` line. The default stylesheet lays its children out as one row with space between them, wrapping on a narrow screen. |
| `.moss-child-section-divider` | instance | Divider rule between auto-generated child sections. |
| `.moss-unknown-shortcode` | standalone | Fallback wrapper emitted for any `:::name` fence whose name is not a registered shortcode. The body is still parsed as markdown and a build warning names the shortcode, so a misspelling degrades to a styled region rather than losing content. |
| `.moss-recent` | container | The list a `:::recent` block draws in an email: the newest posts first, with their dates and descriptions. On a web page `:::recent` draws its own body as ordinary text and no list, so give it a body. To list posts on a page, embed the folder (`![[journal/]]`) or use the listing a folder's home page ends with. |
| `.moss-recent__date` | instance | The date of one entry in `.moss-recent`, as `YYYY-MM-DD`. Empty when the post has no date moss can read. |
| `.moss-recent__desc` | instance | The description of one entry in `.moss-recent`, from the post's `description:`. Empty when it has none. |
| `.moss-ambient-video` | standalone | The box around a background video (`video[data-loop]`) that holds its pause button. Added by moss's script, not in the built HTML. |
| `.moss-ambient-toggle` | instance | The button that pauses and plays a background video (WCAG 2.2.2). Added by moss's script. It shows while `.moss-ambient-video` is hovered or focused, and always while the video is paused; its label switches between "Pause video" and "Play video". |
| `.moss-math` | standalone | A LaTeX equation, drawn as an inline `<svg>` when the site is built. An equation moss cannot draw is a `<code>` holding its source, `$` signs included. `[site].math = false` turns equations off. |
| `.moss-math-scroll` | container | The box around a display equation (`$$…$$`). An equation wider than the screen scrolls inside it at its own size. An equation shown as its source has no such box. |
| `.moss-diagram` | standalone | A diagram drawn from a fenced `mermaid` block when the site is built, so the page carries the SVG and no script. The drawing takes its colours and fonts from `--pele-*` custom properties set from the site's tokens, so it follows the theme and dark mode. Each SVG shrinks to its column but never below the scale that keeps its smallest text at 11px; past that the figure scrolls, which is why it is focusable. |
| `.moss-diagram-wide` | instance | The diagram's natural layout. Hidden under 640px when the figure has a narrow layout. |
| `.moss-diagram-narrow` | instance | The layout drawn for a narrow column, shown only under 640px; `display: none` otherwise, so a screen reader meets one drawing. |
| `.moss-diagram-error` | state | A diagram that could not be drawn (a syntax error, an unknown type, a limit or the safety check). The figure shows the source as a code block with the reason above it; the build warns, and `--strict` fails. |
| `.moss-diagram-message` | instance | The plain reason a diagram was not drawn, above its source. |
| `.moss-table-scroll` | container | Horizontal-scroll wrapper the renderer emits around every Markdown table and every CSV/TSV embed (`.moss-embed[data-type="table"]`). Keeps the `<table>` semantically intact (unlike a `display:block` table, which breaks column layout and assistive-tech table semantics) while letting a wide table scroll inside its own box instead of pushing the page into horizontal overflow. `tabindex="0"` makes an overflowing table keyboard-scrollable. |
| `.moss-code` | container | Wraps every fenced or indented code block, so the copy button stays in the corner while a long line scrolls inside `pre`. It carries the space above and below the block; the box itself is drawn on the `pre` inside. |
| `.moss-code-line` | instance | A paragraph that is one code span and nothing else, drawn as a block line with a copy button at its end. The opening paragraph of a list item has the class and keeps the look of inline code: there the code is the term its item describes. |
| `.moss-copy` | instance | The copy button a script adds inside `.moss-code` and `.moss-code-line`. Its words are drawn from its attributes, so selecting a block never copies them. `.moss-copy { display: none }` takes it off a site. |
| `.moss-scroll-dots` | container | Position indicator after a `:::grid N {scroll}` row. Added by the `scroll-row` runtime script, never by the build, so a page without scripts keeps the plain scrolling row. Up to seven cards it holds one dot per card (cards in view carry `.is-visible`, the first of them `aria-current`); a longer row gets a count and ‹ › buttons that move one view. A theme can hide it for one row and draw its own from the row's `moss-scroll-position` event. Hidden when the row has nothing to scroll, and in print. |
| `.moss-scroll-dots-viewport` | container | The row of dot buttons inside a `dots` indicator. `touch-action: pan-y` keeps a horizontal drag across the dots for scrubbing through the cards instead of panning the page. Added by the `scroll-row` runtime script, never by the build. |
| `.moss-scroll-dots-count` | instance | The current card's number and the total, in a `count` indicator, with tabular figures. A button press also announces the card it reached in a live region. Added by the `scroll-row` runtime script. |
| `.moss-scroll-dots-count-size` | instance | The count's widest value, set invisibly in the same grid cell as the visible number so the count keeps one width as the number changes and nothing beside it moves. Added by the `scroll-row` runtime script. |
| `.moss-scroll-dots-prev` | instance | Moves a `count` row back one view. `aria-disabled="true"` at the start of the row, so it keeps its place in the tab order. Added by the `scroll-row` runtime script. |
| `.moss-scroll-dots-next` | instance | Moves a `count` row forward one view. `aria-disabled="true"` once the last card is current. Added by the `scroll-row` runtime script. |
| `.moss-col-right` | instance | Right-aligned table cell (`<th>`/`<td>`). Applied to a whole column when the author right-aligned it in GFM (`\|--:\|`) or when the column auto-detects as numeric, so figures register on their trailing digits. Pairs with the table's `font-variant-numeric: tabular-nums`. |
| `.moss-col-center` | instance | Center-aligned table cell (`<th>`/`<td>`). Applied to a whole column the author center-aligned in GFM (`\|:-:\|`). |
| `.moss-search` | chrome | The search box that opens over the page. Added by moss's script the first time a reader opens it, with the search button, `/`, ⌘K or Ctrl+K, so it is not in the built HTML. Its parts are `__backdrop` (the page dimmed behind it), `__panel`, `__field` and `__input`, `__progress` (a thin line shown while a search takes longer than 200ms), `__seam` (the line under the field), `__status` (the line shown before a search and when nothing matches) and `__results`, with `__row`, `__link`, `__title` and `__excerpt` for each result. The selected result has a 2px `--moss-color-ui-accent` edge on its left and a faint tint. A `<mark>` in `__excerpt` is the matched word. |
| `.moss-footnotes` | container | The document's endnote section, appended after the body by the renderer. Holds one `<li id="fn-N">` per footnote in first-reference order, whatever depth the author wrote the definition at — a definition inside a blockquote or a list item is hoisted here too. Present only on pages that define at least one footnote. `role="doc-endnotes"` (DPUB-ARIA) names the region for assistive tech. |
| `.moss-footnote-ref` | instance | The marker of a footnote in the text: a raised number that links to the note. Notes are numbered in the order they are first cited, whatever label the author wrote, so `[^method]` and `[^1]` both show a number. A second marker of the same note has the id `fnref-N-2`, the next `fnref-N-3`. |
| `.moss-footnote-number` | instance | The ordinal in the gutter beside an endnote, drawn via CSS counter. On a cited note it is an anchor to the note's first reference in the text (pointer-only, hidden from keyboard and assistive tech because `.moss-footnote-backref` carries the accessible return link); on an uncited note, or when anchors are disabled, it is a `<span>`. |
| `.moss-footnote-backref` | instance | The arrow at the end of a note, which leads back to its marker. A note cited twice ends with two arrows, and one that is never cited has none. |
| `.moss-sidenote` | instance | A footnote in the page's margin, beside the line that cites it, on a window wide enough for the gutter. Added by moss's script as a copy of the endnote, just after its marker, which names it with `aria-describedby`. On a narrow window it is not shown, and the endnotes open from the bottom of the window instead. |
| `.moss-sidenote-number` | instance | The ordinal at the head of a margin sidenote, repeating its marker's number. The one raised element inside the note, and what lets a reader tell two adjacent notes apart. |
| `.moss-footnotes-title` | instance | The heading of the endnotes, in the page's language, in the display face, small and muted. Added by moss's script. |
| `.moss-footnote-grab` | instance | The handle at the top of the endnotes while they are open as a sheet. Dragging it opens or closes the sheet; it is also a button, for a tap, the keyboard and screen readers. Hidden while the endnotes are in their place on the page. |
| `.moss-footnote-scroller` | instance | The box around the endnotes' content, which scrolls inside the lifted sheet. Added by moss's script. `data-scrolly` is present while the sheet is fully open. |
| `.moss-footnotes-cloned` | state | On the endnotes when every note also stands in the margin. On a window wide enough for the margin notes the endnotes are then hidden, so a reader meets each note once; in print they always show. |
| `.moss-footnotes-lifted` | state | On the endnotes while they are open as a sheet at the bottom of the window. It shows the tapped note; dragged up it opens to 62vh with all of them; scrolling to the end of the page puts it back in its place. |
| `.moss-footnote-slot` | instance | An empty box before the endnotes that keeps the page's length the same while they are lifted as a sheet. Added by moss's script. |
| `.moss-footnote-landed` | instance | On the note or marker a reader has just landed on, so that it lights up briefly: a margin note reached by a link to it, or the marker a note's return arrow leads back to. One element carries it at a time. Added by moss's script. |
| `.container` | chrome | The box that holds a page to its reading width. It is the `<article>` of a page, and also the `<nav class="main-nav container">`, so the header lines up with the text under it; `article.container` is the article alone. |
| `.nav-content` | chrome | The row in the navigation bar that holds `.nav-left` and `.nav-right`. When the two no longer fit on one line, moss first draws the gaps in (`data-nav-compact`), then moves the links to a second row (`data-nav-split`). |
| `.font-anchor` | chrome | Positioning box for the reading-preferences control that sits at the end of an article's date line. Holds the trigger and the size pills; exists so the pills can be positioned against the trigger rather than the page. |
| `.font-pill` | instance | The reading-size control that opens from the font trigger. Each button carries `data-scale`; the one matching the current size additionally carries the bare class `active`. |
| `.font-trigger` | instance | The button that opens the reading-size choices. Its second class is the chosen size (`size-std` by default), for a theme that wants to show it; moss's own button looks the same at every size. |
| `.size-std` | instance | Co-class on the font trigger reflecting the current reading size (`size-std` at the default). The default theme's closed glyph is one fixed size regardless of this class; it remains a hook for a theme that wants to show the active size on the closed control. |
| `.cover-thumb` | instance | The still picture over a video cover, inside `.moss-card-cover` or `.moss-collection-cover`. It fades out and the video plays while the cover is hovered. |
| `.media-item` | instance | One tile on a media collection page. The viewer steps through the tiles in their order on the page. |
| `.lightbox-content` | chrome | The middle of the media collection's viewer. It holds an image, a video and an embed, and shows the one that matches the opened tile. |
| `.lightbox-image` | instance | The lightbox's image player. Emitted empty and hidden; its `src` is filled in when an image item opens. |
| `.lightbox-video` | instance | The lightbox's video player. Emitted empty and hidden; paused and cleared when the lightbox closes so audio never outlives the overlay. |
| `.lightbox-iframe` | instance | The lightbox's embed surface, for media items that are an external player rather than a file. |
| `.lightbox-title` | instance | Caption line under the lightbox stage. Filled from the open item's `data-title`. |
| `.lightbox-article-link` | instance | The way back from a media tile to the article it appeared in. Its `href` is filled from the open item's `data-article`, and it is hidden when the item has none. |
| `.lightbox-close` | instance | Dismisses the media-collection lightbox. Escape does the same thing. |
| `.lightbox-next` | instance | Steps forward through the `.media-item` playlist, wrapping at the end. Carries `lightbox-nav` as well, which styles both arrows together. |
| `.lightbox-prev` | instance | Steps backward through the `.media-item` playlist, wrapping at the start. |
| `.comments-toggle` | instance | The `<summary>` that opens and closes the comment thread. Its `<span>` holds the number of comments, which changes as they arrive. |
| `.comments-icon` | instance | Speech-bubble icon inside the comments disclosure summary. |
| `.comments-chevron` | instance | Disclosure arrow inside the comments summary. Rotates with the `<details>` open state; the rotation is the only affordance saying the section collapses. |
| `.comment-list` | container | The comments under a page, top level. They are in the built page, and new ones are added to the list. |
| `.comment-item` | instance | One comment: a `.comment-header`, a `.comment-body` and, when it has replies, a `.comment-replies`. |
| `.comment-header` | instance | Attribution row of a single comment: who wrote it, when, and where it came from. |
| `.comment-body` | instance | The comment text itself, separated from the attribution header so the two can be styled independently. |
| `.comment-author` | instance | The commenter's name, linked to the URL they supplied. Always carries `rel="nofollow ugc"`: the link is reader-supplied content, not an endorsement by the site. |
| `.comment-date` | instance | Publication time of a comment, as a `<time>` element carrying a machine-readable `datetime`. |
| `.comment-replies` | container | Nested replies under a comment, same shape as `.comment-list`. Emitted only when a comment has replies; the client creates one on demand when the first reply arrives. |
| `.comment-reply-btn` | instance | Moves the comment form under this comment so the reply is written where it will appear. Emitted only for Artalk comments, which moss can reply to. |
| `.review-colophon` | standalone | Footer block of a review page carrying the details of the work being reviewed. A `<footer>` because it describes the subject rather than continuing the argument. |
| `.review-colophon-details` | instance | Container for the reviewed work's identifying fields inside the colophon. |
| `.review-biblio` | instance | Full bibliographic citation of the reviewed work, formatted as one line. |
| `.review-rating` | instance | The reviewer's own rating of the work. |
| `.review-community-rating` | instance | Aggregate rating carried over from the source catalogue, kept visually distinct from the reviewer's own so the two are never read as one judgement. |
| `.review-links` | instance | Navigation to the reviewed work elsewhere — catalogue entries, purchase pages, the publisher. |
| `.review-sep` | instance | Separator between review links. An element rather than a `::before` so it can be hidden when links wrap. |
| `.review-colophon-title` | instance | Title of the work being reviewed — not the title of the review itself, which is the page heading. |
| `.review-colophon-subtitle` | instance | Subtitle of the reviewed work, rendered only when one is present. |
| `.review-colophon-identity` | instance | The reviewed work's identifier (ISBN, DOI or equivalent), which is what makes a review resolvable to a specific edition. |
| `.page-wrapper` | container | Outermost wrapper of a generated media-collection page. |
| `.main-content` | instance | Primary content column of a media-collection page, inside the page wrapper. |
| `.media-grid` | instance | The grid of media items on a media-collection page. |
| `.media-overlay` | instance | Caption overlay drawn over a media thumbnail, typically revealed on hover or focus. |
| `.media-title` | instance | Title of a single media item, inside its overlay. |
| `.lightbox` | standalone | Full-screen viewer for a media collection. Hidden, and out of the tab order, until it is opened. |
| `.lightbox-caption` | instance | Caption area of the lightbox, describing the item currently shown. |
| `.lightbox-nav` | instance | The previous and next buttons of the viewer. Each also carries `lightbox-prev` or `lightbox-next`, and an `aria-label`. |
| `.latest-sidebar` | standalone | Sidebar listing the most recent entries. A `<nav>` because it is a navigational aid, not part of the page's argument. |
| `.sidebar-more` | instance | Link from the latest-entries sidebar to the full listing. |
| `.active` | instance | Bare state co-class marking the currently-selected item in a set — the current page in `.nav-links`, the current size in `.font-pill`. Style it scoped to its container (`.nav-links .active`), never on its own. |
| `.has-sidebar-layout` | instance | On the `<html>` element of every page when any page of the site sets `sidebar`, for a theme that changes the whole site's layout then; moss's own styles don't use it. A page that shows a sidebar has `has-sidebar` on its `<main>`. |
| `.wikilink` | instance | Marks a link that came from `[[wikilink]]` syntax rather than a markdown link, so a theme can distinguish internal cross-references from ordinary links. |
| `.moss-term-role` | instance | Section heading on a term page (e.g. /people/`<name>`/) for one name-list field's group of works, when the kind names more than one field. |
| `.moss-card-meta-author` | instance | The author names on a collapsed `moss-places-cards` card's one-line meta, joined with the language's list separator. It shrinks and is ellipsised when the line is too long; the date beside it never is. |
| `.moss-card-meta-date` | instance | The date on a collapsed `moss-places-cards` card's meta line. It carries its own leading no-break-space, middle dot, no-break-space separator when an author precedes it, and never shrinks or wraps. |
| `.immersive-fullscreen-btn` | standalone | The expand control moss adds over an embedded iframe (a places map or any embed that goes fullscreen); inside fullscreen it is the exit control, a solid 36px circle with the same shadow as the map's own zoom controls so it reads over any map colour. |
| `.immersive-iframe-wrapper` | container | Added by site script, not in the built HTML: the box around a local iframe that is a direct child of the article (a places map or any embed of a page on the same site), holding the iframe and its fullscreen and open-in-new-window controls. It copies the iframe's `moss-align-left` or `moss-align-right` class and `data-width`, so a floated or wide embed keeps its placement. An iframe from another site is not wrapped. |
| `.moss-count` | standalone | A number drawn inside a sentence by `style:count`: how many pages the listing holds, after `where:`. Rebuilt whenever one of those pages changes. |
| `.moss-bars` | container | Bars drawn by `style:bars`: one row per group of the listing's pages (a term of a kind, or a subfolder), each a link to the group with its label, a bar as long as its count and the count. `by:` splits each bar into a segment per value of that field, and `count:<kind>` counts each group's namesake term in that kind. |
| `.moss-bar-label` | instance | The group's name at the start of a bar row. |
| `.moss-bar` | instance | One bar: an inline SVG scaled to the largest row, a `rect` per segment. The data attributes are on its `rect`s. |
| `.moss-bar-count` | instance | The row's count at its end; with `by:`, "{n} of {total}": the first value's count, then the row's. |
| `.moss-bars-key` | standalone | The key under bars split `by:` a field, the element right after `.moss-bars` (not inside it): one entry per value, in segment order, its swatch in that segment's colour. The data attributes are on its `span`s. |
| `.moss-form` | standalone | A request form written as a list; posts to the form service named by `[services.forms] endpoint`. |
| `.moss-form__field` | instance | One field: its label, control, help text and error line. |
| `.moss-form__group` | instance | A radio or checkbox group; the `<legend>` is the field's label. |
| `.moss-form__label` | instance | A field's visible label. |
| `.moss-form__optional` | instance | Marks a field the reader may skip, beside its label. |
| `.moss-form__choice` | instance | One radio button or checkbox with its label. |
| `.moss-form__other` | instance | The text field after the choice that asks for its own answer, such as "Other"; hidden until that choice is picked. |
| `.moss-form__help` | instance | A field's help text, tied to it with `aria-describedby`. |
| `.moss-form__error` | instance | A field's reason when a press is refused, by the form script before sending or by the service after; tied to the field with `aria-describedby`. |
| `.moss-form__status` | instance | The one live line under the button: on a refused press, the names of what is still to fill in; otherwise errors that are not about a single field. A form a theme or plugin draws gets the same check by adding `data-moss-check` (see `moss guide authoring`). |
| `.moss-country-map` | container | A country map: inline SVG with the land, then one path per country of the site's `shapes:` files (or, under `within`, per feature under one parent), a legend, the as-of stamp and the panel a reader's choice fills; embedded on another page it also carries the rows as a list, unless that page places the list itself with `style:levels`, when `data-moss-country-map` holds the key that list carries. Drawn from a page's `country_map:` frontmatter and its table. |
| `.moss-country-own` | instance | The map on its own page, the page whose table it is drawn from. While script runs, the page's first table after it is clipped out of sight (kept for screen readers, shown on focus or when the search's see-the-list link targets it), so the map is the display and the rows are not repeated. |
| `.moss-country-regions` | instance | A map of one country's regions (`within:`): it keeps the country's own shape at every width, no taller than 80% of the window, with no graticule. |
| `.moss-country` | instance | One country's path. `data-level` (from 1, lowest) colours it; a country with no value carries none and shows the land colour. `data-box` is the area the map frames when it is chosen. Choosing it opens the panel (`is-chosen` outlines it); hovering lifts its colour (`is-lifted` does too, from the legend). |
| `.moss-country-disputed` | instance | A `moss-country` path whose land the site's own file marks as disputed (Natural Earth's `featurecla`). It is coloured and chosen like any other. |
| `.moss-country-graticule` | instance | The faint 30-degree grid under the land, on a world map only. |
| `.moss-country-land` | container | The group holding every country's path. |
| `.moss-country-ground` | instance | The land under the countries, drawn from moss's natural map. Around one country's regions it is faded, so the country's outline reads. |
| `.moss-country-legend` | container | The levels in order, lowest first, each with its swatch and name, so colour is never the only carrier. |
| `.moss-country-swatch` | instance | A level's colour chip; `data-level` picks the level. |
| `.moss-country-stamp` | instance | The as-of line, "As of `<the page's date>`". Under `as_of: today` the site script shows the visitor's date instead, and a page with no `date:` is built with the build day. |
| `.moss-country-panel` | container | The panel a chosen country opens: name, level, the row's other columns (or the level's text), the as-of date and an optional action link. Hidden until a country is chosen; filled by the site script. |
| `.moss-country-panel-head` | instance | The panel's name row, with its close button. |
| `.moss-country-panel-name` | instance | The chosen country's name. |
| `.moss-country-panel-close` | instance | The panel's close button; Esc and a click on empty sea close it too. |
| `.moss-country-panel-level` | instance | The chosen country's level, with its swatch. |
| `.moss-country-list` | container | An embedded country map's rows as text, grouped by level; every row has its own anchor, so the list works without script. A `style:levels` embed places it apart from its map, with `data-moss-country-list` naming the map it belongs to and the map's colour shares set inline. |
| `.moss-country-group` | container | One level's rows. |
| `.moss-country-group-title` | instance | A group's level name, with its swatch. |
| `.moss-country-stage` | container | The map and the panel that opens over its right side (a sheet from the bottom of the screen under 56rem). With script it zooms: the shared zoom controls sit at its bottom right, and it takes ctrl or ⌘ + wheel, pinch, drag and the keyboard. |
| `.moss-country-search` | container | The search field above the map: a link to the list without script, an ARIA combobox with it. Turn it off with `search: false` under `country_map`. |
| `.moss-country-search-name` | instance | A search result's place; each row also carries the level's swatch and its name. |
| `.moss-country-search-level` | instance | A search result's level, or "Not rated". |
| `.moss-country-search-none` | instance | The line shown when nothing matches, with a link to the list. |
| `.moss-country-search-status` | instance | The result count, read aloud by screen readers and not shown. |
| `.moss-country-key-hint` | instance | The map's keyboard help, which the zoomable map region names with aria-describedby; read by screen readers and not shown. |
| `.moss-country-tip` | instance | The small label that follows the pointer over a country on devices that hover: the name and the level, or "Not rated". Disputed land gives none. |
| `.moss-country-data` | instance | The JSON the panel reads: levels, their texts, the unrated text, the action and each row's columns. |
| `.moss-place-children` | instance | Direct child places on a place page, each with its roll-up-inclusive member count. Absent for a leaf place with no children, and for every non-place term. |
| `.moss-place-line` | instance | The place-typed kind's `moss-term-line`: the automatic place line under a page's byline, generated from `location:`, every declared place linked to its term page. Absent when `location:` is unset, the site declares no place-typed kind, or the kind sets `line = false`. |
| `.moss-place-map` | instance | Offline SVG map on a place term page or explicit `style:map` embed. Geography and privacy precision come from `.moss/places.toml`; no browser network request is made. A dot whose place has its own page is an SVG `<a href>` named for the place (a dot standing for several places is named for all of them), with a 24 by 24 CSS px hit target and a focus ring that shows on keyboard focus; the place's own page does not link its own dot. A figure holding such links is a labelled `figure` without `role="img"`, and its svg is not `aria-hidden`; a figure with no linked dot keeps `role="img"` and a hidden svg. |
| `.moss-place-map-credit` | instance | The credit line in a map figure's bottom-right corner, present only on a site that declares `[map.layers]`; on a figure with a card row (`data-moss-places-cards`) it sits at the top-left, under the scope chip. Empty (and hidden) until the places explorer fills it with the credit of a detail layer that draws in view. |
| `.moss-place-map-frame` | container | Placement wrapper for an explicit map embed. Carries the standard width, alignment and size attributes while the semantic map figure remains self-contained. |
| `.moss-place-map-caption` | instance | Optional caption below an explicitly embedded place map. |
| `.moss-place-locator` | container | Compact sparse map after an authored page's location line when `[site].locator = "align-right"`; collapses into the reading flow on narrow screens. |
| `.moss-places-viewport` | instance | The focusable, pannable region the explorer lays over the static figure's box once the world map has loaded. Captures drag, wheel, pinch and arrow-key gestures; absent (the static SVG alone) until then or if the data fetch fails. |
| `.moss-places-world` | instance | The world map the explorer moves and zooms, with its rivers. |
| `.moss-places-world-surface` | instance | The picture of the world map, an `<img>` or an `<svg>`. |
| `.moss-places-world-flat` | instance | The world layer's land, water and lakes alone, flat, drawn under `moss-places-world-surface`. Past the depth the world data supports, the surface's detail (relief, sea floor, built-up areas) fades out through `--moss-place-world-detail` and this keeps land and water distinct instead of enlarging shapes the data cannot carry. |
| `.moss-places-tile-flat` | instance | A regional tile's land, water and lakes alone, as live SVG under the tile's detail raster, so the coast stays a crisp edge when the detail fades past the world data's clean depth. |
| `.moss-places-rivers` | instance | The rivers, drawn over the world map or over one piece of regional detail, so that they keep their width at every zoom. |
| `.moss-places-tiles` | instance | The layer of regional detail over `moss-places-world`. Zoomed in past the world map's own detail, it holds a `moss-places-tile` for each part of the map in view. |
| `.moss-places-tile` | instance | One piece of regional detail in its place on the map, with its rivers if it has any. |
| `.moss-places-labels` | container | The layer of place names above the map and below `moss-places-markers`: cities, mountain ranges, peaks and rivers. It is drawn again each time the map comes to rest, and a name never covers another name, a marker, the controls or the cards. |
| `.moss-places-label` | instance | One place name on the map. It is `hidden` when there is no room for it. |
| `.moss-places-label-dot` | instance | The dot of a city whose name had to move aside from a marker. Hidden when the marker already stands on that city, and when the name is hidden. |
| `.moss-places-markers` | instance | The layer of markers, above the map. It is drawn again each time the map comes to rest, from the works in the current place and in view. |
| `.moss-places-marker` | instance | One button for a work, or for several works close together at the current zoom. Pressing a single work selects it. Pressing a group zooms in until its works part, or, when they are too close to part, opens them into a ring. |
| `.moss-places-ring-leg` | instance | A thin line from the centre of an open ring to one of its `moss-places-ring-dot` buttons. |
| `.moss-places-ring-dot` | instance | One work in an open ring, as a button. A ring opens from a group whose works are too close to part by zooming; the dots are in the order of the cards. |
| `.moss-places-controls` | container | Floating control stack, top right in the places explorer and bottom right in a country map: the zoom capsule and the reset circle (hidden while the view is the whole view), sharing one glass material. |
| `.moss-places-capsule` | container | The pill that holds the zoom in and zoom out buttons. |
| `.moss-places-control` | instance | One button of the map's controls: a 36px circle that answers a press within 44px. |
| `.moss-places-chip` | container | The trail at the top left of the map, from all works down to the current place, the selected work or the open ring. Pressing an earlier step widens the map to it; pressing the last one lists the places inside it. |
| `.moss-places-chip-trail` | instance | The row of steps in the trail: `moss-places-chip-crumb`s with a `moss-places-chip-sep` between them. |
| `.moss-places-chip-crumb` | instance | One step of the trail. It is a `<button>` when pressing it does something, and a `<span>` for a last step with nothing inside it, such as a selected work. |
| `.moss-places-chip-sep` | instance | The `›` between two steps, hidden from screen readers. |
| `.moss-places-chip-chevron` | instance | The arrow on the last step, present when there are places inside the current one. It turns over while their list is open. |
| `.moss-places-chip-collapsible` | instance | The steps of the trail between the first and the last. On a phone they are hidden and `moss-places-chip-ellipsis` stands in their place; `data-expanded` shows them. |
| `.moss-places-chip-ellipsis` | instance | On a phone, the button that stands for `moss-places-chip-collapsible`. Pressing it shows the hidden steps. |
| `.moss-places-chip-menu` | container | The list of places inside the current one, opened from the last step of the trail. It closes on Escape, a press outside it, or a choice; the arrow keys move between its items. |
| `.moss-places-chip-menu-item` | instance | One place under the current one; places with the most works come first, then by name. Pointing at it dims the works elsewhere; choosing it narrows the map to that place. |
| `.moss-places-chip-menu-count` | instance | The number of works in a listed place, in parentheses. |
| `.moss-places-cards` | container | The row of cards along the bottom of the map: the works in the current place and in view, newest first. Each is a `moss-card`. |
| `.moss-places-card-select` | instance | The part of a `moss-places-cards` card that is pressed to open or close its `moss-places-card-detail`. |
| `.moss-places-card-detail` | instance | What an opened card shows: the description, the place names, its links and a link to the article. Closed on every other card. |
| `.moss-places-chip-scope` | instance | The two-segment "This article \| All articles" switch that replaces the breadcrumb trail on an article's own map. The current segment carries `aria-current`. |
| `.moss-places-chip-scope-option` | instance | One segment of the `moss-places-chip-scope` switch. |
| `.moss-places-card-read` | instance | Link to the work's own article, inside an expanded card's detail region. |
| `.moss-places-status` | standalone | A line only screen readers meet, which says when the place or the selected work changes. |
| `.moss-places-embed-frame` | instance | The frame that holds an embedded map's interactive version. Added by moss's script when the reader scrolls near it, or presses the load button where the browser saves data. Hidden until the map in it is ready. |
| `.moss-places-embed-frame--settled` | instance | On the frame once the map in it is ready, which then shows in place of the still map. |
| `.moss-places-embed-status` | instance | The line that says an embedded map is loading. Removed when the map is ready, or when the still map is kept. |
| `.moss-places-embed-load` | instance | The button that loads an embedded map where the browser saves data or the connection is slow. Nothing is loaded until it is pressed. |
| `.moss-places-coop-hint` | instance | The line that says which key to hold to zoom, shown the first time a reader turns the wheel over an embedded map without it. Never on the full explorer. |
| `.moss-places-coop-hint--visible` | instance | On the hint while it shows, for a couple of seconds. |
<!-- auto:end:components -->

## HTML structure

Every page shares this frame:

```html
<html lang="en" data-theme="light">
  <body data-path="/posts/a/">
    <header>
      <nav class="main-nav container">
        <div class="nav-content">...</div>
      </nav>
    </header>
    <main id="main-content">
      <article class="container">
        <h1 class="moss-article-title">...</h1>
        <div class="date-line">...</div>
        <!-- the page's text -->
      </article>
    </main>
    <footer class="container">
      <!-- footer.md -->
      <div class="moss-colophon">...</div>
    </footer>
  </body>
</html>
```

The `<footer>` appears when the site has a footer; without one, `.moss-colophon` follows `</main>`. Style the navigation as you like, but leave its children in place: moss's scripts work on them. Anything inside `article` is yours to change from `script.js`.

## Data attributes

The attributes moss promises to set, for scoping a rule to one page, one section or one kind of content.

<!-- auto:start:scope-attributes -->
| Element | Attribute | Values | Description |
|---|---|---|---|
| `body` | `data-page` | `home`, `404` | Present as `home` on the front page of EVERY language the site publishes, not just the site-default locale's — a multilingual site's `zh-hans/` front page carries this exactly like the default-locale one at the root. Scope front-page-only rules to `body[data-page="home"]` rather than to something merely unique to your homepage today — a hero that fills the screen, a suppressed footer, a different nav treatment. Present as `404` on the not-found page written from `404.md`, at both `/404/` and `/404.html`: scope its look to `body[data-page="404"]`, not to its address. |
| `body` | `data-path` |  | The page's published address, with a leading and trailing slash, exactly as the sitemap and links spell it: `/` on the front page, `/contact/` for a page at that address, `/zh-hans/about/` for a language edition. It is the address as moss writes it, so a folder named `Film & Sound` is `/film-and-sound/`, and characters outside ASCII appear as written, not percent-encoded. It is for a script that needs to know where it runs, not for layout: a theme rule keyed on an address picks a layout the page's writer cannot see, and it breaks when the page is renamed. Write the choice in the page (a shortcode option, `content_width`) and style the structure moss emits. |
| `body` | `data-section` |  | The url path segment of the folder whose home page sets `color:` for this page: `work` for every page under `/work/`, the nearest coloured folder when they nest. An ordinary page's own `color:` does not change it; only on a page outside any coloured folder is it the page's own name. Absent on pages with no colour at all, and on a site-wide colour set by the front page. Style every coloured section at once with a valueless `body[data-section]` and the section tokens, `var(--moss-section-color)` and `var(--moss-section-text)`, never by a folder's name: `body[data-section="work"]`, like `body[data-path^="/work/"]`, breaks when the folder is renamed, and `moss doctor --surface` reports both. |
| `blockquote` | `cite` |  | The address of the record a quotation comes from, set when the blockquote's last paragraph begins with an em dash and links to an `http` or `https` address (a grid quote cell takes it from its italic source line). Only the attribute is added: the markup and the source line are as before. Style the cited ones with `blockquote[cite]`. |
| `body` | `data-chrome` | `none` | The page's `chrome: none`: it is drawn without the site's header, floating nav island, footer and skip link. The controls (search, language, theme) stay at the top of the page and the colophon after it; a theme that wants neither sets `--moss-controls-display: none` on `body[data-chrome="none"]` and hides `body[data-chrome="none"] .moss-colophon`. |
| `html` | `data-moss-color-scheme` | `light`, `dark` | The site's fixed `[site].color_scheme`. Absent in auto mode. Fixed pages omit the theme toggle and ignore the reader's stored theme, OS preference and preview shell theme. |
| `html` | `data-theme` | `light`, `dark` | The resolved colour scheme, set on `<html>` before the first paint by an inline script, from `[site].color_scheme` when fixed to `light` or `dark`, otherwise from the reader's stored choice or their OS preference. So `[data-theme="dark"]` alone is sufficient for dark-mode rules — do not also write an `@media (prefers-color-scheme: dark)` block, which ignores the toggle and will disagree with it. |
| `article > [data-width]` | `data-width` | `body`, `wide`, `page`, `screen` | Set by block shortcodes, and by a fenced div that carries a width word (`::: {screen}`), to escape the text column. The width resolves through `--moss-escape`, clamped by `min(…, 100cqi)` so a narrow viewport stays safe. |
| `div[data-text-align]` | `data-text-align` | `center` | Set by a fenced div written `::: {center}`: its words are centred. It sets no width, so it combines with a width word (`::: {wide center}`) or stands alone at the reading width. |
| `body > header` | `data-header` | `over` | Present on the site header when it lies over the block that opens the page: a hero with `header=over`, or a `screen` band written `::: {screen header=over}`. The header leaves the flow, has no band of its own and passes the pointer through except on its own controls. `data-header-ink` and `data-header-ink-night` (`light` or `dark`) name the ink the build found over the block's pictures in each theme; neither means white over a stronger wash. |
| `body` | `data-typesetting` | `vertical` | Present as `vertical` when the page is set in vertical CJK writing mode, from `[site] typesetting` in `.moss/config.toml` or a page's `typesetting:` frontmatter. Absent means horizontal. It reorients roughly 50 rules — nav, article flow, scroll direction — so a theme for a vertical site scopes to `body[data-typesetting="vertical"]` rather than reinventing the mode. |
| `body` | `data-content-width` | `wide`, `full` | Present when a page widens its column via `content_width:` frontmatter; absent at the default reading measure. Use it to target the wider column. Navigation keeps the site width unless the theme explicitly ties it to the column. |
| `main :is(div, h1, h2, h3, h4, h5, h6)` | `data-contents-end` |  | Present on the element an author marked as the end of the page's main sections, with `contents=end` on a fenced div (`::: {screen contents=end}`) or on a heading (`## Proposals {contents=end}`). The contents ruler lists only the sections before it and steps aside once the element's top passes the middle of the window, and returns when the reader scrolls back above it. The nav island's sections panel still lists every heading, and the island ignores the marker. |
| `main :is(h1, h2, h3, h4, h5, h6)` | `data-contents-label` |  | The section's short name, from `{contents-label="Short name"}` at the end of its heading (with `{#id}` and `contents=end` in any order). The contents ruler, the nav island's section name and its sections panel show it instead of the heading's text; the heading itself is unchanged. A name too long for its row is cut at its end with an ellipsis. |
| `body` | `data-contents` | `pictures` | Present as `pictures` when a page asks, with `contents: pictures` in its frontmatter, for pictures in its contents list: on a wide screen the ruler in the left margin stays the ruler of dashes, and hovering it opens the rows around the pointer like a wheel, each section that has an image showing a small picture of it beside its title; the nav island's sections panel carries the same pictures. Absent keeps the plain ruler. |
| `.moss-eyebrow > span, .moss-subtitle, .moss-key-figure, .moss-facts > div, .moss-field-group > [data-field]` | `data-field` |  | The declared field's name, on each element a placed field draws: each eyebrow span, the subtitle, each key figure and each facts row, and each part of a declared group. Scope one field with `[data-field="ja"]` rather than a selector on the page's address. |
| `.moss-eyebrow > span, .moss-subtitle, .moss-key-figure, .moss-facts > div, .moss-field-group > [data-field]` | `data-value` |  | On an element a placed `choice` field draws (beside its `data-field`): the slug of the choice's key as written in config, whatever language its label is shown in. Select a page by it with `article:has([data-field="mark"][data-value="wanted"])`. Other field types carry none. |
| `.moss-credit` | `data-term` |  | The key of the term kind a listing-card credit belongs to (`marks` for `[terms.marks]`), on each credit of a kind with `cards = true`. Pair it with `data-value`. |
| `.moss-credit` | `data-value` |  | The slug of the credited term, the same one its term page has in its address. `.moss-card:has(.moss-credit[data-term="marks"][data-value="wanted"])` selects every card that credits the term `Wanted`. |
<!-- auto:end:scope-attributes -->

Read the current theme in a script with:

```js
const isDark = document.documentElement.dataset.theme === "dark";
```

## Slots

Named places in the page frame that moss fills with its own parts, such as the comments, the subscribe form and the analytics script. The two marked authorable are yours too: a page whose page settings say `slot: footer-left` (or a file named `footer.md`) fills the footer, and one with `slot: before-article-end` adds its text to the end of every article in its folder and the folders beneath it.

<!-- auto:start:slots -->
| Slot | Position | Authorable |
|---|---|---|
| `head-end` | Before `</head>` — for stylesheets, scripts, and meta tags. | no |
| `after-title` | Inside `<article>`, after the title/date row — for article metadata (e.g. book block, review colophon). | no |
| `before-article-end` | Inside `<article>`, before `</article>` — filled by a partial with slot: before-article-end, for the articles of its folder and the folders beneath it, and by plugins for article addenda. | yes |
| `after-article` | Between `</article>` and `</main>` — for comments, reactions (NOT part of the article). | no |
| `footer-left` | Inside footer, leading position — filled by footer.md or any file with slot: footer-left frontmatter. | yes |
| `footer-end` | Inside footer, trailing position — for the auto-injected subscribe form and plugin widgets. | no |
| `body-end` | Before `</body>` — for scripts that must run after DOM is ready. | no |
<!-- auto:end:slots -->

A slot nobody fills leaves nothing in the published page.
