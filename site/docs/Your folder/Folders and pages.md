---
title: Folders and pages
url: folders
uid: d37e0621
order: 3
description: "How files and folders become pages, sections and navigation."
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[The editor]]", "[[Links and embeds]]"]
translationKey: docs-structure
cover: false
---

Each Markdown file becomes a page. A folder becomes a section. Put your posts in a folder called `News` and moss lists them together on the News page.

## Pages and folders

Press the site's name at the top of the editor, right-click a folder, and choose **New Folder**.

Press the page with a plus <img class="app-ico on-light" src="/assets/app/ico-newpage.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-newpage.dark.png" alt="" width="26" height="26"> at the top right to add a page to the current folder. Type a title to name it. To reuse a layout, choose a [[Templates|template]].

Drag a page into a folder to move it. Right-click and choose **Rename** to rename it. moss updates links. For a published page, choose **Redirect** on your next publish to keep the old address working.

## A folder's home page

A folder lists its pages. Its home page appears above the list.

Right-click the folder and choose **Create home page**.

## Your newest posts on the front page

Open the front page, press **+** in the margin of an empty line, and choose **Latest from a folder**. Type your folder's name in place of `News`. It lists three pages: change the 3 for more.

Give each post a **Date**. The newest comes first.

Below your own words, the front page also lists what's in all your folders. To show only the latest, press **+** at the end of its properties, choose **Children**, then **Off**.

## How a folder shows its pages

On the folder's home page, press **+** at the end of the properties and choose **Child Layout**. Here is one folder as **summary**:

::: {.layout-demo}
![[Pictures/|style:summary]]
:::

The same folder as **grid**:

::: {.layout-demo}
![[Pictures/|style:grid]]
:::

- **list**: titles and dates only.
- **lead**: the first page large, the others small below it.
- **stream**: every page whole, one after another.

## Places on a map

moss can put your pages on a map. Name where a page takes place in **Location**, and give each place its coordinates once ([[Configuration#Places on a map|setup]]). Each place then gets a page with a map of its own.

## The menu

Top-level pages appear in the site menu. Until a subfolder contains a page, only **About** appears by default.

To add a page from deeper in, press **+** at the end of its properties, choose **Show in Nav**, and press it until it shows ✓. To leave a page out, press it until it shows —. To add a folder, do it on the folder's home page.

**Nav label** gives a page a shorter name in the menu, and **Order** sets its place (a smaller number comes first). **Footer** lists it at the foot of every page.

## Pages not everyone sees

- **Draft** keeps a page in your preview and off the web.
- Turn off **Listed** to hide a page from lists and the RSS feed. Anyone with the link can still read it.
- To choose who can read a page, see [[Members-only pages]].

See [[The editor#Title and settings|Page properties]] for other settings.

[[Working together]] · [[Sites in several languages]] · [[Folders and addresses]]
