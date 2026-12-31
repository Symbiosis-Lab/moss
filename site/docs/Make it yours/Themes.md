---
title: Themes
url: themes
uid: bb01030e
order: 1
description: "How the site looks, kept apart from your words."
translationKey: docs-design
builds_on: ["[[How moss works]]", "[[Page blocks]]"]
goes_on_to: ["[[How moss works]]"]
cover: false
---

A theme lets you change the colours, fonts and layout of the whole site without editing each page. [[How moss works#Open a folder|Starter folders]] include a theme.

## Change a colour or a font

In moss
: In the preview, right-click what you want to change › Text colour, Background or Font

The menu shows which rules apply. Changing a rule affects every element that uses it. Click a colour square to pick a colour.

## Vertical text

A page in Chinese or Japanese can be set in columns that run from right to left. Press **+** at the end of its properties, choose **Typesetting**, and set it to **vertical**.

<figure class="app-shot">
<img class="on-light" src="/assets/app/vertical-page.light.png" width="1152" height="960" loading="lazy" alt="A page set in columns from right to left: the title, 湖心亭看雪, then the two paragraphs of a short essay by Zhang Dai.">
<img class="on-dark" src="/assets/app/vertical-page.dark.png" width="1152" height="960" loading="lazy" alt="A page set in columns from right to left: the title, 湖心亭看雪, then the two paragraphs of a short essay by Zhang Dai.">
</figure>

For a new site, choose the **Vertical** starter folder.

## Write a theme

Edit `.moss/theme/style.css` or [[Build with an AI agent|ask an agent]]. You can style one page, the whole site or just dark mode.

[[Theme reference|CSS example]]

[[Plugins]] · [[Templates]]
