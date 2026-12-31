---
title: Folders and addresses
url: addresses
uid: 5d93a1b7
order: 3
description: "Folder pages, addresses and redirects."
translationKey: docs-reference-addresses
builds_on: ["[[Folders and pages]]"]
---

By default, a page’s address follows its path in your site folder. Moving a file can change its address.

## Folders become addresses

```
work/
├── index.md            →  /work/
├── farewell.md         →  /work/farewell/
└── orchard/
    ├── index.md        →  /work/orchard/
    └── gallery.md      →  /work/orchard/gallery/
about.md                →  /about/
index.md                →  /
```

## Folder pages

`index.md` is the home page of its folder. ^folder-page

To add a language, make a folder with its language code, such as `fr/`. Give translations the same `translationKey`. See [[Sites in several languages]].

## Choosing an address

To keep an address when you move the file, set `url` on the page.

```yaml
---
title: Hello World
url: /blog/2024/hello/
---
```

Add a redirect in [[Configuration]] to keep the old address working.
