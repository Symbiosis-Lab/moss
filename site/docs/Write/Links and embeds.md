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

To link to another site, select some words and paste the address over them.[^tab]

## Show it in the page

In moss
: \+ in the margin of an empty line

A `!` in front shows the thing itself: `![[harbour.jpg]]`. The menu writes it for you:

- **Picture or file**: a picture, video, sound or PDF ([[Media and files]]), or a table from a spreadsheet saved as CSV or TSV.[^csv]
- **Page or folder**: all of another page, so you write it once.
- **Part of a page**: one section of another page. Type the page's name and the heading.
- **A folder's pages**: a list of the pages in a folder.
- **Latest from a folder**: only the first three. Change the 3 for more.

For a YouTube, Vimeo or CodePen player, type `![](address)` with the video's address, on a line of its own.

[^tab]: A link to another site opens in a new tab.
[^csv]: Edit the file, and the table follows.

Details: [[Writing syntax]]
