---
title: Search on your site
url: search
uid: "18aa8936"
weight: 14
description: "A search box on every page, run in the visitor's browser."
builds_on:
  - "[[Hosting]]"
---

Turn on **Search box** in your site's Site settings, or add one line to `.moss/config.toml`, and every page gets a search box at the next build:

```toml
[site]
search = true
```

It's off until you turn it on. These docs use it, so you can try it here.

The search runs in the visitor's browser. moss builds an index of your pages into the site itself, and the browser fetches only the small parts of it a search needs, so there's no search service to sign up for and it works on any host.

Every published page is found, and Chinese text is split into words so a Chinese search finds it too. Drafts, members-only pages and the not-found page are left out. A site that asks search engines to stay away (see [[AI and search engines]]) still keeps its own search whole.
