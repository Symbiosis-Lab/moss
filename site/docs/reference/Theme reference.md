---
title: Theme reference
url: theme
uid: 5a6a0afc
order: 6
description: "Stylesheets, scripts and CSS tokens."
translationKey: docs-reference-theme
builds_on: ["[[Themes]]"]
cover: false
---

To change the look of every page, override the default styles in `.moss/theme/style.css`. moss loads your CSS after its own. Put optional JavaScript in `.moss/theme/script.js`.

## CSS tokens

These two variables set the accent colour and body font. Browsers without Inter use a sans-serif font.

```css
:root {
  --moss-color-accent: #2d5a2d;
  --moss-font-body: "Inter", sans-serif;
}
```

Open the site in moss or run `moss build . --serve` to preview changes.

## Component classes

Run `moss describe --css ".moss-btn"` to see the default rules for a button. Replace `.moss-btn` with another selector to inspect it.

`moss describe --json` lists tokens, classes, attributes and slots for your installed version. For examples, run `moss guide authoring`.

## HTML structure

Each page has a header, a `main` element and a footer. To style one page, select its path, for example `body[data-path="/posts/a/"]`.

## Slots

A slot lets you write a block once and reuse it across pages. Use `footer.md` for the site footer. A page with `slot: before-article-end` adds its contents to every article in its folder and subfolders.
