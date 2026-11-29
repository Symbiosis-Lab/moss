---
title: Themes
url: themes
uid: bb01030e
weight: 24
description: "Style a site with CSS and JavaScript, in its own folder."
translationKey: docs-design
---

Start with moss’s default theme when you want to publish quickly. Choose this guide when the site needs its own colors, typography, spacing, component treatment, or small browser interactions.

Put a `style.css` and, when needed, a `script.js` in `.moss/theme/`. moss loads them automatically for the site. CSS changes are the usual path; JavaScript is appropriate for behavior the page itself needs, and it runs in the published site.

The theme files are site-local and remain ordinary files in the project. There is no separate theme build step. Preview the site after each change so the light and dark states, responsive layout, and generated components stay usable.

For the selector and variable contracts, component names, dark-mode rules, and script context, continue to [Write a theme](/docs/make-it-yours/themes/). The [CSS tokens](/docs/reference/theme/#css-tokens) and [Components](/docs/reference/theme/#component-classes) references fill in the exact surface.

How to take a site from stock to styled.

## Where your files go

Put your custom CSS and JavaScript here:

```
my-site/
├── .moss/
│   └── theme/
│       ├── style.css
│       └── script.js
├── index.md
└── ...
```

moss serves `.moss/theme/` verbatim to `/_moss/theme/` in the built site. Both files load automatically on every page. No build step, no config entry.

## How your CSS wins

moss loads **`.moss/theme/style.css`** into the last CSS layer (`@layer themes`). It wins over all of moss's built-in styles by layer order. No `!important` needed. No `@layer` needed.

## The three styling rungs

Work at the level that matches what you're changing.

### Token override

Change a CSS custom property and every component that uses it follows:

```css
:root {
  --moss-color-accent: #2d5a2d;
  --moss-font-body: "Inter", -apple-system, sans-serif;
  --moss-content-width: 72ch;
}
```

Use this rung for colors, fonts, spacing, and width — anything that should be consistent across the whole site.

### CSS selector on semantic HTML

Target moss's stable class names for component-level changes. moss emits `.moss-collection-card`, `.moss-article-listing`, `.moss-colophon`, and many others. Target them directly:

```css
.moss-collection-card {
  border-radius: 0;
}
```

The full list is in [[Theme reference#Component classes|Component classes]].

### Named-class fenced div

Attach a custom class to a shortcode block with `{.class}` syntax, then target the combination:

```markdown
:::grid 3 {.profiles}
...
:::
```

```css
.profiles .moss-grid-card {
  border-radius: 50%;
}
```

Use this rung for one-off layout variations on a single page.

## Dark mode

moss sets `data-theme` on `<html>` before first paint. It reads `localStorage["moss-theme"]` and falls back to the OS `prefers-color-scheme`. One block in your stylesheet covers both the toggle and the system preference.

Do not write `@media (prefers-color-scheme: dark)`. Write this instead, which applies whenever dark mode is active regardless of how the visitor arrived there:

```css
:root[data-theme="dark"] {
  --moss-color-bg: #0f0f0f;
  --moss-color-accent: #6abf6a;
}
```

## Quiet chrome

`--moss-color-ui-accent` controls nav links, buttons, and site controls. It defaults to `var(--moss-color-accent)`, tying navigation color to your content accent. To make the chrome recede while content links keep the accent, set it to a neutral:

```css
:root {
  --moss-color-ui-accent: var(--moss-color-text);
}
```

## Link colour

Links in a page's text rest in the text colour, underlined, and turn to the accent when the pointer is over them or they have focus. `--moss-color-accent` colours the hover and focus, not the resting link. To accent the resting links, set `--moss-link-color`; set `--moss-link-hover-color` too, or the hover and focus colour stays `--moss-color-accent` and a link already in that colour shows no change:

```css
:root {
  --moss-link-color: var(--moss-color-accent);
  --moss-link-hover-color: var(--moss-color-accent-hover);
}
```

## Scrollbars

moss leaves scrollbar visibility and appearance to the browser and the reader’s operating system, including on vertical pages and nested scroll rows. Scrollbars work independently of link previews and other optional scripts.

To keep a vertical reading surface free of a page bar, put this override in your theme. It preserves sideways column navigation and leaves nested scrollbars native:

```css
body[data-typesetting="vertical"] {
  scrollbar-width: none;
}
body[data-typesetting="vertical"]::-webkit-scrollbar {
  display: none;
}
```

## Self-hosted fonts

Drop `.woff2` files in `.moss/theme/fonts/` and reference them from `style.css`:

```css
@font-face {
  font-family: "MyFont";
  src: url("fonts/myfont.woff2") format("woff2");
}
```

For JavaScript, moss sets `window.mossTheme.base` to the `/_moss/theme/` URL before `script.js` runs. Resolve assets against it:

```javascript
const url = new URL("asset.woff2", mossTheme.base);
```

Every `.js` and `.mjs` file in `.moss/theme/` is served from a content-hashed address through an import map in `<head>`, and `script.mjs` also loads as an ES module. So `import { drawFigure } from "./figures.js"` works from `script.mjs`, `import("./figures.js")` works from `script.js`, and an edit to `figures.js` is never served stale. Each script file is published twice, plain and hashed; other files in the theme folder stay unhashed.

## Copy a look from another site

A site's look is more than its stylesheet. Copying another site's `style.css` into yours brings its colours and fonts, but the layout also comes from three other places, so copy those too:

- The whole `.moss/theme/` folder, not just `style.css`: its `script.js`, and its `fonts/` folder with the fonts' licence files.
- The display settings in `.moss/config.toml`, such as `header` under `[site]`, which decides whether the header leads with the site name or with a row of links ([[Folders and pages#Navigation and footer]]).
- Frontmatter on particular pages. The home page's `home: true` and `children: false` decide whether it shows only its own text or also lists every page; a section page's `nav: true` and `weight:` put it in the header nav, in order ([[Page settings#Every field|Frontmatter]]).

A stylesheet can also expect a page's text to have a particular shape. A rule written for `body[data-page="home"] h1 + p` styles a home page whose text is a heading followed by one paragraph, and does nothing to any other. Read the selectors before you copy.

Each of moss's starter sites lists what makes up its look, step by step, in its `.moss/STARTER.md`.

## Where to find every token and class

For the full set:

- [[Theme reference#CSS tokens|CSS tokens]] — every `--moss-*` custom property, grouped by category
- [[Theme reference#Component classes|Component classes]] — every `.moss-*` class name moss emits
- [[Theme reference#HTML structure|HTML structure]] — the DOM skeleton and data attributes
- Run `moss describe --json` for the live values of your installed moss
