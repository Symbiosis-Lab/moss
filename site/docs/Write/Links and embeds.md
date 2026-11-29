---
title: Links and embeds
url: links
uid: 252bd472
weight: 8
description: "Link pages and embed files by name, with no paths."
translationKey: docs-author-links
builds_on: ["[[Markdown]]"]
goes_on_to: ["[[Media and files]]", "[[Page blocks]]"]
---

Link a page by its name: `[[About]]`. Place a file by its name: `![[sunset.jpg]]`. moss finds it wherever it is in the folder, and keeps the link right when the file moves or the site is published somewhere new. In the editor, type `[[` and pick from the list.

Plain Markdown works too, `[About](about.md)` and `![](photos/sunset.jpg)`, with the path written from the page. Use whichever you like; they give the same result.

## Link to a page

```markdown
Read [[Folders and pages]] first.
Read [[Folders and pages|how folders become pages]] first.
Read [[Folders and pages#Choosing an address]] for addresses.
Read [[Folders and pages#^folder-page]] for one paragraph.
```

After a `|` come the words the reader sees. After a `#` comes a heading on that page, or `^` and the name of a paragraph (below). A link to another site, `[Example](https://example.org)`, opens in a new tab.

### Which page a name finds

A name is matched against file names, titles and addresses. When more than one could match, moss takes, in order:

1. the exact file name;
2. the file name without its ending;
3. a folder's own page;
4. a page in the same language as the one linking, so `[[footer]]` in `zh-hans/about.md` finds `zh-hans/footer.md`;
5. the page nearest in the folder.

A path such as `[[zh-hans/footer]]` always wins.

## Embed a file

A `!` before a link places the thing itself in the page instead of a link to it:

```markdown
![](photos/sunset.jpg)
![[sunset.jpg]]
```

The two spellings give the same result. In the Markdown one, the path is written from the page and a space is `%20` (`![](my%20photo.jpg)`); if nothing is there, moss looks from the site's top, then for the nearest file with that name. The wikilink needs only the name.

Both work for every kind of file: pictures, video, audio, PDFs, 3D models, web pages, notebooks and data files ([[Media and files]]), a YouTube, Vimeo or CodePen address, and pages and folders (below). The words in the Markdown brackets do what the words after the `|` do: `![400](sunset.jpg)` is `![[sunset.jpg|400]]`, and `![limit:2](journal/)` is `![[journal/|limit:2]]`.

Three things only the wikilink does:

- `![[https://example.org/page]]` frames another site's page; `![](https://example.org/page)` treats the address as a picture.
- `![[photo.jpg|cover]]` crops the picture; `![cover](photo.jpg)` captions it "cover", since the word is also a caption.
- A reference-style `![words][ref]` pointing at a page or folder stays a picture.

## Embed part of a page

```markdown
![[Media and files]]
![[Folders and pages#Choosing an address]]
![[Folders and pages#^folder-page]]
```

The first places a whole page, the second everything under one heading, the third one paragraph. To name a paragraph, end it with `^` and a name:

```markdown
moss turns a folder of files into a website. ^intro
```

Then `[[page#^intro]]` links to it and `![[page#^intro]]` places it. The name stays when you reword the paragraph or the heading above it. A page that would end up embedding itself is stopped before it loops.

A piece that only appears inside other pages, such as a repeated sign-off, can be a page of its own with `partial: true` ([[Page settings#Advanced]]).

## Tables from a data file

A `.csv` or `.tsv` in the folder places as a table, its first line as the header: `![[books.csv]]`. The file stays a sheet anyone can open in a spreadsheet, and the next build shows each change.

- `![[books.csv|style:list]]` draws one line per row instead: the `title` cell, linked to the row's `link` cell, then its `description`.
- `![[books.csv|style:list,where:shelf=Poetry]]` keeps only the rows whose `shelf` is `Poetry`, so one file can feed a page section by section.

## Folder listings

A name ending in `/` lists a folder's pages as cards, right where you write it:

```markdown
## Recent journal

![[journal/|limit:5]]
```

The cards follow the folder's own order ([[Page settings#Sort]]): newest first for dated entries, A to Z for the rest. After the `|`, separated by commas:

| Option | What it does |
|---|---|
| `limit:5` | At most five |
| `more:archive` | Where the "More →" link goes when some are left out (the folder, unless set); `more:none` draws none |
| `sort:date`, `sort:date-asc`, `sort:weight`, `sort:title` | Another order, here only |
| `style:list`, `summary`, `lead`, `grid`, `stream` | Another look, as `children_style` ([[Page settings#Children]]) |
| `when:upcoming`, `when:past` | Only events still to come, or past |

A path starting with `/` counts from the site's top, so `![[/journal/]]` reads the same from any page; any other path starts from the page's own folder. A misspelt option is skipped, and the build names it.

To make a page that is only another folder's list, set `children: "[[journal]]"` in its settings instead. Use the listing here when the page has other writing around it, or more than one list.

## Text from a file

Some plugins read a kind of file, such as a PDF or a slide deck, and hand back its words:

```markdown
![[annual-report.pdf#text]]
```

The words appear in the page as ordinary text, so they can be searched and linked. While moss is still reading the file the page shows a placeholder, and if the file can't be read the page says so; the build carries on. Anything in the words that looks like HTML or `[[links]]` is shown as written, since someone else wrote the file.

To give every file in a folder its own page, run `moss import reports/ --allow-plugins` (`--recursive` for the folders inside too). moss writes a short page beside each file, `annual-report.md` next to `annual-report.pdf`, that places the file and takes its title and description from it. It never overwrites a page you have, and skips a file another page already places. `moss import --status` lists each folder and any file the plugin couldn't read, with why. To keep the words and drop the file, `moss expand reports/annual-report.md` replaces each line that only places a file with its words.

## Maps

`style:map` places a map in the writing, with the same width, alignment and caption as a picture:

```markdown
![[#|style:map|align-right 50%|Places in this article]]
![[Travel diary|style:map|wide]]
![[/places/kyoto/|style:map|align-left 40%|Kyoto]]
![[/places/|style:map|wide]]
```

`#` is the page you're on, and a page's name maps the places in its `location:` ([[Page settings#Places]]); neither places the page's words. A place's address ending in `/` maps that place, and `/places/` maps the whole site, so a home page can show everywhere. On any page but the places page itself, that whole-site map opens the explorer, with a still map until it loads. If the home page has that map and the places page is also in the navigation, the build notes it once; nothing is removed.

A map of the page you're on takes the place of its automatic one. `map:` on a page and `locator` under `[site]` only turn the automatic maps on and off, never the ones you place. A page that can't be found, or has no places with coordinates, shows that the map is unavailable.

### Detail layers

A map can show a historical atlas or today's streets under your places. Declare the layer in `.moss/config.toml`, and the build draws a historical one from scans kept in your folder, so the published site needs no map service. [[Configuration#Map layers]] has the settings, the files each scan needs and how to fetch them.
