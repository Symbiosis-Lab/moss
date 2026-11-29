---
title: Themes
url: themes
uid: bb01030e
weight: 24
description: "Style a site with CSS and JavaScript, in its own folder."
translationKey: docs-design
builds_on: ["[[How moss works]]", "[[Page blocks]]"]
goes_on_to: ["[[Theme reference]]", "[[When moss changes]]"]
---

moss's own look is ready the day you start. To give a site its own colours, type, spacing or small interactions, put a stylesheet in its theme folder:

```
my-site/
├── .moss/
│   └── theme/
│       ├── style.css
│       └── script.js
├── index.md
└── ...
```

Both files load on every page, with no build step and no setting. Keep a preview open while you work, in the moss app or with `moss build . --serve --watch`: it reloads on each save, and the toggle in the header shows the dark version.

## Your CSS wins over moss's

Write plain CSS. moss's own styles sit in cascade layers and your `style.css` is loaded after them, outside any layer, so a plain rule of yours beats moss's without `!important`. Don't add `@layer` blocks of your own either; they only make the order harder to follow.

## Four steps, smallest first

Each step reaches further than the last. Use the first one that does the job.

**Change a token.** Every component reads its colours, fonts and sizes from `--moss-*` custom properties, so one line restyles the whole site:

```css
:root {
  --moss-color-accent: #2d5a2d;
  --moss-font-body: "Inter", -apple-system, sans-serif;
}
```

**Style what is already there.** Headings, quotes, lists and moss's own components carry stable class names such as `.moss-colophon`. Target them directly:

```css
blockquote {
  border-inline-start: 3px solid var(--moss-color-accent);
}
```

**Name a block.** For something that appears on one page only, give a page block a class and style that:

```markdown
:::grid 3 {.profiles}
...
:::
```

```css
.profiles {
  --moss-grid-image-radius: 50%;
}
```

A component's own properties, like this one, are listed in [[Theme reference#Component properties]].

If the same small block repeats on many pages (a year, a role, a place), it is a fact about each page: declare it as a page setting and moss draws it in place ([[Page settings]]).

**Lay out a whole page differently.** For a front page that is one full-bleed picture, or a section laid out as a poster wall, scope your rules to the attributes moss sets on `<body>`: `body[data-page="home"]` on every front page, `body[data-path^="/work/"]` for everything under `/work/`, `[data-section]` for a folder with its own `color:`. [[Theme reference#Data attributes]] lists every one moss promises to keep.

## Dark mode

moss sets `data-theme="light"` or `"dark"` on `<html>` before the page paints: the visitor's own choice from the toggle, otherwise their system's setting. Write dark colours under it, and one block covers both:

```css
:root[data-theme="dark"] {
  --moss-color-bg: #0f0f0f;
  --moss-color-accent: #6abf6a;
}
```

Skip `@media (prefers-color-scheme: dark)`: it ignores the toggle.

## Quieter navigation

Navigation links, buttons and other site controls use `--moss-color-ui-accent`, which follows `--moss-color-accent` unless you set it. To let the controls recede while links in the text keep the accent:

```css
:root {
  --moss-color-ui-accent: var(--moss-color-text);
}
```

## Link colour

Links in a page's text rest in the text colour, underlined, and take the accent on hover and focus. To show them in the accent all the time, set both the resting and the hover colour, or the hover shows no change:

```css
:root {
  --moss-link-color: var(--moss-color-accent);
  --moss-link-hover-color: var(--moss-color-accent-hover);
}
```

## Fonts and other files

Put fonts, textures and pictures beside `style.css` and refer to them by relative name:

```css
@font-face {
  font-family: "My Font";
  src: url("fonts/my-font.woff2") format("woff2");
}
```

moss publishes the theme folder at `/_moss/theme/`, with fonts and pictures under names that change when the file does, so browsers can cache them and still see your edits. Keep a font's licence file beside it.

## Scripts

`script.js` runs on every page of the published site. Before it runs, moss sets `window.mossTheme.base` to the theme folder's address, so a script finds its own files with:

```js
const url = new URL("figure-data.json", mossTheme.base);
```

To split a script into modules, add `script.mjs`: it loads as a module, and every other `.js` or `.mjs` file in the theme folder can be imported from it by relative name (`import { draw } from "./figures.js"`). An edit to one file changes only that file's address, so a visitor never gets a stale copy.

A page should still read without JavaScript; use scripts for what the page itself needs.

## Pages on a vertical layout

On a page set in vertical type, moss leaves the scrollbar to the browser. To hide the page's own bar while keeping sideways reading:

```css
body[data-typesetting="vertical"] {
  scrollbar-width: none;
}
body[data-typesetting="vertical"]::-webkit-scrollbar {
  display: none;
}
```

## Copy a look from another site

A site's look comes from more than its stylesheet. To bring one over, copy:

- the whole `.moss/theme/` folder: `style.css`, any scripts, and `fonts/` with the licence files;
- the display settings in `.moss/config.toml`, such as `header` under `[site]`, which decides whether the header leads with the site name or with a row of links ([[Configuration]]);
- the page settings its pages rely on, such as which sections sit in the header ([[Page settings]]).

Then read the selectors: a rule written for `body[data-page="home"] h1 + p` expects a front page that opens with a heading and one paragraph, and does nothing to any other.

## Exact names

The [[Theme reference]] lists every token, class, attribute and slot. `moss describe --json` prints the same lists from the moss you have installed, and `moss describe --css <selector>` prints moss's own rules for one selector, which is the quickest way to see what you are overriding.
