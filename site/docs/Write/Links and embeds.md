---
title: Links and embeds
url: links
uid: 252bd472
order: 8
description: "Link a page, or show a file, by its name."
translationKey: docs-author-links
builds_on: ["[[Markdown]]"]
goes_on_to: ["[[Media and files]]"]
---

Link to anything in your folder, or show it inside a page, by its name.

## Link

To link to a page, type `[[` and pick it from the list. The link follows the page when you move or rename it.

- `[[Folders and pages|your own words]]` shows your words instead of the page's name.
- `[[Folders and pages#The menu]]` goes to one heading on the page.
- `[[Analytics#^skipped]]` goes to one paragraph you named.

If pages share a name, moss uses the nearest one. To choose another, include enough trailing folders to identify one page across the site, as in `[[Library/Hours]]`. If a page has moved out of the folder you wrote, moss still finds the nearest page with that name, and tells you its path. To use the Hours page in this folder, write `[[./Hours]]`. Use `[[../Hours]]` for the folder above or `[[/Hours]]` for the site root. The same paths work in embeds such as `![[./Hours]]`.

To link to another site, select some words and paste the address over them.

### Name a paragraph or a list

To link to a paragraph that has no heading, or to show it on another page, give it a name. At its end, type a space, `^` and a name of plain letters, digits and hyphens. Readers don't see the name. The page's address with `#` and the name goes straight to it: `/#about` takes a menu link to that paragraph on your front page.

- `- Tuesday 9–5 ^tuesday` names one item of a list.
- `^hours` on a line of its own, right after a list, a quote, a callout or a table, names all of it.

Don't give a paragraph the same name as a heading on its page.

## Show a picture or file

On an empty line, press **+** in the margin and choose **Picture or file**: a picture, video or sound ([[Media and files]]). Drag in a PDF, or a spreadsheet saved as CSV or TSV, which becomes a table. To type it yourself: <code class="whole">!&#91;&#91;harbour.jpg]]</code>.

For a YouTube, Vimeo or CodePen player, type `![](address)` with the video's address, on a line of its own.

## Show the same text on several pages

Keep a passage, such as your opening hours, in one place and show it wherever it's needed. [[Transclusion]] shows how to reuse a whole page, one section or one paragraph.

### Text with no page of its own

See [[Transclusion#Use a source without a page|how to keep a source that only appears in other pages]].

## List a folder's pages

On an empty line, press **+** in the margin and choose **A folder's pages** for all of them, or **Latest from a folder** for the newest three ([[Folders and pages#Your newest posts on the front page|on your front page]], for example).

Details: [[Writing syntax]]
