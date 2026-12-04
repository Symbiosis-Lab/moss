---
title: Links and embeds
url: links
uid: 252bd472
order: 8
description: "Link a page, or show a file, by its name."
translationKey: docs-author-links
builds_on: ["[[Markdown]]"]
goes_on_to: ["[[Media and files]]", "[[Page blocks]]"]
---

Link to anything in your folder, or show it inside a page, by its name.

## Link

To link to a page, type `[[` and pick it from the list. The link follows the page when you move or rename it.

- `[[Folders and pages|your own words]]` shows your words instead of the page's name.
- `[[Folders and pages#The menu]]` goes to one heading on the page.

To link to another site, select some words and paste the address over them.

## Show a picture or file

On an empty line, press **+** in the margin and choose **Picture or file**: a picture, video or sound ([[Media and files]]). Drag in a PDF, or a spreadsheet saved as CSV or TSV, which becomes a table. To type it yourself: <code class="whole">!&#91;&#91;harbour.jpg]]</code>.

For a YouTube, Vimeo or CodePen player, type `![](address)` with the video's address, on a line of its own.

## Show the same text on several pages

Write your opening hours or a short biography on one page, and show it on others. Change it there, and it changes everywhere.

On an empty line of the other page, press **+** in the margin and choose:

- **Page or folder**, for a whole page. Pick it from the list.
- **Part of a page**, for one section. Type the page's name and the heading: `![[Visit us#Winter hours]]`.

For one paragraph, type a space, `^` and a name in plain letters, without spaces, at its end. Readers don't see the name. [[Analytics]] has a sentence that ends with `^skipped`, and [[Privacy]] shows it too, from this line:

:::grid 2 {.sc-demo}
```markdown
![[Analytics#^skipped]]
```
+++
![[Analytics#^skipped]]
:::

### Text with no page of its own

Give it a page all the same. Press **+** at the end of the page's properties, choose **Partial**, and press it until it shows ✓. The page then has no address and is in none of your lists. It shows only where you place it.

## List a folder's pages

On an empty line, press **+** in the margin and choose **A folder's pages** for all of them, or **Latest from a folder** for the newest three ([[Folders and pages#Your newest posts on the front page|on your front page]], for example).

Details: [[Writing syntax]]
