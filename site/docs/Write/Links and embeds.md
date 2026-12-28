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

Link to a page to send readers there. Embed it to show its contents where they’re reading.

## Link

Type `[[` and choose a page. The link follows it if you move or rename it.

To make a new page, type `[[` and its name, then choose **Create page**. Hold **⌘** on Mac or **Ctrl** on Windows and Linux and click the link to write on that page. [▶](#scene=follow-page)

![[write-and-preview.png|The moss window. The editor on the left holds a poem, and the page preview on the right shows the same page.||wide]]

- `[[Folders and pages|your own words]]` shows your words instead of the page's name.
- `[[Folders and pages#The menu]]` goes to one heading on the page.
- `[[Analytics#^skipped]]` goes to one paragraph you named.

If two pages share a name, write the folder too, as in `[[Library/Hours]]`. For the page in the same folder, write `[[./Hours]]`. Embeds take the same paths.

To link to another site, select some words and paste the address over them.

### Name a paragraph or a list

Give a paragraph a name to link to it or show it on another page. End it with a space and a name like `^about`. Use letters, digits and hyphens. Readers won’t see the name. A link to `/#about` opens that paragraph on your home page.

- `- Tuesday 9–5 ^tuesday` names one item of a list.
- `^hours` on a line of its own, right after a list, a quote, a callout or a table, names all of it.

## Show a picture or file

On an empty line, press **+** in the margin and choose **Picture or file**: a picture, video or sound ([[Media and files]]). Drag in a PDF, or a spreadsheet saved as CSV or TSV, which becomes a table. To type it yourself: <code class="whole">!&#91;&#91;harbour.jpg]]</code>.

To embed YouTube, Vimeo or CodePen, type `![](address)` on its own line. Replace `address` with the link.

## Show the same text on several pages

Use [[Transclusion]] to show the same passage, such as opening hours, on several pages.

### Text with no page of its own

[[Transclusion#Use a source without a page|Embed a source without publishing it separately]].

## List a folder's pages

On an empty line, press **+** in the margin and choose **A folder's pages** for all of them, or **Latest from a folder** for the newest three ([[Folders and pages#Your newest posts on the front page|on your front page]], for example).

Details: [[Writing syntax]]
