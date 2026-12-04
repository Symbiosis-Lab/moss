---
title: Folders and pages
url: folders
uid: d37e0621
order: 2
description: "How files and folders become pages, sections and navigation."
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Page properties]]", "[[Sites in several languages]]", "[[Links and embeds]]"]
translationKey: docs-structure
---

Arrange the folder and you've arranged the site, addresses included.

## Pages and folders

Press the site's name at the top of the editor, right-click a folder, and choose **New Page** or **New Folder**.

The page with a plus <img class="app-ico on-light" src="/assets/app/ico-newpage.light.png" alt="" width="26" height="26"><img class="app-ico on-dark" src="/assets/app/ico-newpage.dark.png" alt="" width="26" height="26">, at the top right of the editor, starts a page in the folder you're looking at. Type its title: that names the page. To start the same kind of page each time, use a [[Templates|template]].

To move a page, drag it onto a folder. [▶](#scene=move-page) You can also right-click it: **Move to…** and **Rename** are in the menu. Links to the page are updated, and if it was already online, its old address forwards to the new one.

## A folder's home page

Open a folder on your site and you see a list of its pages. A home page puts your own words above the list. The top folder's home page is the front of your site.

Right-click a folder and choose **Create home page**. [▶](#scene=create-home-file)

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

## The menu

The pages at the top of your folder are the menu across the top of your site. While none of your folders holds a page, only one named About is.

To add a page from deeper in, press **+** at the end of its properties, choose **Show in Nav**, and press it until it shows ✓. To leave a page out, press it until it shows —. To add a folder, do it on the folder's home page.

**Nav label** gives a page a shorter name in the menu, and **Order** sets its place (a smaller number comes first). **Footer** lists it at the foot of every page.

## Pages not everyone sees

- **Draft** keeps a page in your preview and off the web.
- **Listed**, turned off, keeps a page out of your site's lists and its RSS feed; its link still works.
- **Readers** keeps a page for your subscribers ([[Members-only pages]]).

These are properties too: [[Page properties]] has the rest.

Details: [[Folders and addresses]]
