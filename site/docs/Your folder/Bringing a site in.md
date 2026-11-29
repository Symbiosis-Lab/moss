---
title: Bringing a site in
url: import
uid: "5a07cf1b"
weight: 3
description: "Move an existing site into a folder."
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Hosting]]", "[[Folders and pages]]"]
translationKey: docs-start-from-matters
---

Your site can come with you. moss copies its pages and pictures into a folder, and from then on the folder is the site. Nothing changes on the old site.

![[folder-to-site.html]]

## From an address

Open an empty folder in moss and choose **URL**. Paste your site's address, and moss copies each page in as a Markdown file, with its title, date, cover and pictures. The preview fills in as pages arrive.

## From an export

Some platforms keep more than their public pages show. Give moss the export file instead, or beside the address:

| From | Give moss | It also brings |
|---|---|---|
| WordPress | the address, then the export (Tools → Export → All content) | drafts, private pages, categories and tags, the menu, old addresses |
| Ghost | the export folder or the All data zip | drafts, tags, which posts were for members, the member list for [[Subscribers]] |
| Douban | the backup zip from the 豆伴 browser extension | notes, reviews and the rest a crawl can't reach |

Keep the export outside the folder you import into. What didn't come across is listed in `.moss/data/import/report.md`.

### On the command line

```
moss import https://studio.example/ my-site --recursive
moss import https://studio.example/ my-site --export studio.WordPress.xml
moss import ghost-export.zip my-journal
```

`--recursive` follows the site's links under that address, up to 200 pages, plus any its sitemap lists. Every option is in [[cli|Command line]].

## From Matters

Open an empty folder and choose **Plugin**, then **Matters**. Log in on the Matters page that opens; after you do, the window waits about twenty seconds, then closes by itself.

moss copies your published posts with their covers, pictures, and comment and like counts. Drafts stay on Matters. Posts go in a folder named **文章** if you write in Chinese, or **articles** otherwise. The first copy takes a while; later ones bring only what's new or changed.

## Publish it

The preview is only on your computer until you [[Hosting|press Publish]]. Press it again any time to bring in newer Matters posts.
