---
title: Writing syntax
url: syntax
uid: 29a0b0cf
order: 2
description: "Markdown, links, embeds, media and every block, with the options each takes."
translationKey: docs-reference-syntax
builds_on: ["[[Markdown]]", "[[Page blocks]]"]
cover: false
---

What a page's text may contain, in the order it is looked up: Markdown, links and embeds, media, blocks, the members-only marker, channel settings, and the rule for what a page may carry. Page properties are in [[Page properties reference]]. An agent: `moss guide authoring`.

## Markdown

moss reads standard Markdown (CommonMark, with GitHub's tables and strikethrough).

| Type | To get |
|---|---|
| `# Title`, `## Section` | headings |
| `**bold**`, `*italic*` | **bold**, *italic* |
| `- item` or `1. item` | a list |
| `> words` | a quote |
| `[words](https://example.org)` | a link |
| `![A sunset](sunset.jpg)` | a picture |

### Lines and paragraphs

A blank line starts a new paragraph. A single line break inside a paragraph reads as a space. For a poem, where each line should stay a line, end it with two spaces.

### Notes

Put `[^1]` where a note belongs, and the note itself on a line of its own:

```markdown
The parish agrees[^1].

[^1]: The parish register, 1958.
```

On a wide screen moss sets each note in the margin beside its line. On a phone, tapping the number lifts the note from the bottom of the screen.

### What moss adds

- [Links and embeds](#links-and-embeds): `[[a page]]` links a page by its name, and `![[a picture]]` places a file.
- [Blocks](#blocks): grids, galleries, buttons and callouts, written between `:::` lines.
- [[Page properties reference]]: a few lines at the top of a file for the date, a cover and where the page shows.

### Writing in other apps

Any editor works: Obsidian, iA Writer, Typora, VS Code. The preview updates on save.

### Keyboard shortcuts

| Action | Mac | Windows and Linux |
|---|---|---|
| Bold | ⌘B | Ctrl+B |
| Italic | ⌘I | Ctrl+I |
| Strikethrough | ⌘⇧S | Ctrl+Shift+S |
| Inline code | ⌘⇧` | Ctrl+Shift+` |
| Link | ⌘K | Ctrl+K |

A shortcut on text that has the format takes it off. ⌘K on a link or a colour opens that item's card instead.

### Page properties in the file

moss keeps the chips above a page as a few lines at the top of the file ([[Page properties reference]]). The big title is the file's name; adding a **Title** property makes the big title edit the property instead.

## Links and embeds

Link a page by its name: `[[About]]`. Place a file by its name: `![[sunset.jpg]]`. moss finds it wherever it is in the folder, and keeps the link right when the file moves or the site is published somewhere new. In the editor, type `[[` and pick from the list.

Plain Markdown works too, `[About](about.md)` and `![](photos/sunset.jpg)`, with the path written from the page.

### Link to a page

```markdown
Read [[Folders and pages]] first.
Read [[Folders and pages|how folders become pages]] first.
Read [[Folders and addresses#Choosing an address]] for addresses.
Read [[Folders and addresses#^folder-page]] for one paragraph.
```

After a `|` come the words the reader sees. After a `#` comes a heading on that page, or `^` and the name of a paragraph (below). A link to another site, `[Example](https://example.org)`, opens in a new tab.

#### Which page a name finds

Use a page's name when it is unique. If two pages are called `Hours.md`, add enough of the folder path to tell them apart. The same rule applies when you embed a page.

| Link | Page |
| --- | --- |
| `[[Hours]]` | The only page named Hours in the site |
| `[[Library/Hours]]` | The only Hours page directly inside a folder named Library |
| `[[./Hours]]` | Hours in the current page's folder |
| `[[../Hours]]` | Hours one folder up |
| `[[/Library/Hours]]` | Hours inside Library at the site root |

You can include the `.md` ending. A path starting with `./`, `../` or `/` looks only there. If the file is missing, moss leaves the reference unresolved. If a short name matches several pages, moss uses the nearest one and tells you which. If no page has the folders you wrote, moss uses the nearest page with that name and tells you its path and any others.

### Embed a file

A `!` before a link places the thing itself in the page instead of a link to it:

```markdown
![](photos/sunset.jpg)
![[sunset.jpg]]
```

In the Markdown one, the path is written from the page and a space is `%20` (`![](my%20photo.jpg)`); if nothing is there, moss looks from the site's top, then for the nearest file with that name. The wikilink needs only the name.

Both work for every kind of file: pictures, video, audio, PDFs, 3D models, web pages, notebooks and data files ([[Writing syntax#Media and files|Media and files]]), a YouTube, Vimeo or CodePen address, and pages and folders (below). The words in the Markdown brackets do what the words after the `|` do: `![400](sunset.jpg)` is `![[sunset.jpg|400]]`, and `![limit:2](journal/)` is `![[journal/|limit:2]]`.

Three things only the wikilink does:

- `![[https://example.org/page]]` frames another site's page; `![](https://example.org/page)` treats the address as a picture.
- `![[photo.jpg|cover]]` crops the picture; `![cover](photo.jpg)` captions it "cover", since the word is also a caption.
- A reference-style `![words][ref]` pointing at a page or folder stays a picture.

### Embed part of a page

```markdown
![[Media and files]]
![[Folders and addresses#Choosing an address]]
![[Folders and addresses#^folder-page]]
```

The first places a whole page, the second everything under one heading, the third one paragraph. To name a paragraph, end it with a space, `^` and a name of letters, digits and hyphens. End a list item the same way to name that item, or put `^name` on its own line right after a list, quote, callout or table to name all of it:

```markdown
moss turns a folder of files into a website. ^intro

- Thursday to Sunday
- 11 am to 5 pm

^hours
```

The name becomes the block's id, so `/page/#intro` goes to it, `[[page#^intro]]` links to it and `![[page#^hours]]` places the whole list. Don't reuse a heading's id on the same page: the build keeps the first and reports the second. The name stays when you reword the paragraph or the heading above it. A page that would end up embedding itself is stopped before it loops.

A piece that only appears inside other pages, such as a repeated sign-off, can be a page of its own with `partial: true` ([[Page properties reference#Advanced]]).

### Tables from a data file

A `.csv` or `.tsv` in the folder places as a table, its first line as the header: `![[books.csv]]`. The file stays a sheet anyone can open in a spreadsheet, and the next build shows each change.

- `![[books.csv|style:list]]` draws one line per row instead: the `title` cell, linked to the row's `link` cell, then its `description`.
- `![[books.csv|style:list,where:shelf=Poetry]]` keeps only the rows whose `shelf` is `Poetry`, so one file can feed a page section by section.

### Folder listings

A name ending in `/` lists a folder's pages as cards, right where you write it:

```markdown
## Recent journal

![[journal/|limit:5]]
```

The cards follow the folder's own order ([[Page properties reference#Sort]]): newest first for dated entries, A to Z for the rest. After the `|`, separated by commas:

| Option | What it does |
|---|---|
| `limit:5` | At most five |
| `more:archive` | Where the "More →" link goes when some are left out (the folder, unless set); `more:none` draws none |
| `sort:date`, `sort:date-asc`, `sort:order`, `sort:title` | Another order, here only |
| `style:list`, `summary`, `lead`, `grid`, `stream` | Another look, as `children_style` ([[Page properties reference#Children]]) |
| `when:upcoming`, `when:past` | Only events still to come, or past |
| `depth:all` | Pages in every folder beneath it, not only its own (`depth:direct` is its own only) |
| `group:stage`, `group:year`, `group:upcoming`, `group:none` | Group cards by property, year or upcoming events, or omit headings. Use `group:property:year` for a property named `year`. |
| `covers:only` | Only pages with a picture |
| `pictures:3` | A strip of the page's own pictures, 2 to 12, in a `summary` row |
| `motion:marquee` | With `pictures`, the strip slides sideways in a loop |
| `repeat:none` | Leaves out pages a list earlier on the same page already shows |

A path starting with `/` counts from the site's top, so `![[/journal/]]` reads the same from any page; any other path starts from the page's own folder. A misspelt option is skipped, and the build names it.

To make a page that is only another folder's list, set `children: "[[journal]]"` in its settings instead. Use the listing here when the page has other writing around it, or more than one list.

### Text from a file

Some plugins read a kind of file, such as a PDF or a slide deck, and hand back its words:

```markdown
![[annual-report.pdf#text]]
```

The words appear in the page as ordinary text, so they can be searched and linked. While moss is still reading the file the page shows a placeholder, and if the file can't be read the page says so; the build carries on. Anything in the words that looks like HTML or `[[links]]` is shown as written, since someone else wrote the file.

To give every file in a folder its own page, run `moss import reports/ --allow-plugins` (`--recursive` for the folders inside too). moss writes a short page beside each file, `annual-report.md` next to `annual-report.pdf`, that places the file and takes its title and description from it. It never overwrites a page you have, and skips a file another page already places. `moss import --status` lists each folder and any file the plugin couldn't read, with why. To keep the words and drop the file, `moss expand reports/annual-report.md` replaces each line that only places a file with its words.

### Maps

`style:map` places a map in the writing, with the same width, alignment and caption as a picture:

```markdown
![[#|style:map|align-right 50%|Places in this article]]
![[Travel diary|style:map|wide]]
![[/places/kyoto/|style:map|align-left 40%|Kyoto]]
![[/places/|style:map|wide]]
```

`#` is the page you're on, and a page's name maps the places in its `location:` ([[Page properties reference#Places]]); neither places the page's words. A place's address ending in `/` maps that place, and `/places/` maps the whole site, so a home page can show everywhere. On any page but the places page itself, that whole-site map opens the explorer, with a still map until it loads. If the home page has that map and the places page is also in the navigation, the build notes it once; nothing is removed.

A map of the page you're on takes the place of its automatic one. `map:` on a page and `locator` under `[site]` only turn the automatic maps on and off, never the ones you place. A page that can't be found, or has no places with coordinates, shows that the map is unavailable.

#### Detail layers

A map can show a historical atlas or today's streets under your places. Declare the layer in `.moss/config.toml`, and the build draws a historical one from scans kept in your folder, so the published site needs no map service. [[Configuration#Map layers]] has the settings, the files each scan needs and how to fetch them.

## Media and files

Drawings, films, songs, scans, notebooks: drop them in the folder, anywhere, and place them on a page with `![](photo.jpg)` or `![[photo.jpg]]` ([[Writing syntax#Embed a file]]). moss prepares each for the web; originals stay as they are.

### Pictures

moss reads `.jpg`, `.jpeg`, `.png`, `.gif`, `.svg`, `.webp` and `.avif`. Each picture is published with a `.webp` copy, its size, and a blurred placeholder, so the page doesn't jump while it loads.

A reader can click a picture, or press Enter on it, to see it full screen, and step through the page's pictures with the arrow keys. That works for any picture with words: a caption or alt text (below). A picture with neither, a picture inside a link, and anything inside `:::{.no-viewer}` stays plain.

Give two files the same name with different endings (`photo.jpg` and `photo.png`) and the build stops and names both, because both would be published as `photo.webp`. Rename one.

### Size and crop

Words after a `|` set how a picture sits in its space:

```markdown
![[photo.jpg|400]]
![[panorama.jpg|contain center]]
![[harbour.jpg|page]]
```

| After the `\|` | What it does |
|---|---|
| `400`, `100%`, `200x150` | Width in pixels or percent; `WxH` sets both. `px` and `vh` work too |
| `body`, `wide`, `page`, `screen` | Lays the picture out at that width, and fetches a larger copy for it; the picture needs its own paragraph |
| `cover`, `contain`, `fill`, `none`, `scale-down` | How it fills its space: `cover` crops (the default), `contain` shows it whole |
| `center`, `top`, `left`, `top-left` and the like | Which part stays in view when it is cropped |
| `focus:20%,62%` | The exact point that stays in view, from the top left |

Each `|` holds one of these: moss reads it as a size, then a crop, then a caption. So `![[photo.jpg|cover top]]` crops, and a size and a crop each take a `|` of their own.

### Captions

A picture on a line of its own, with words, gets a caption:

| You write | Caption | Read aloud as |
|---|---|---|
| `![Morning light, Yangshuo](light.jpg)` | the words | the caption, once |
| `![[light.jpg\|Morning light, Yangshuo]]` | the words | the caption, once |
| `![Two dancers on a pink stage](dancers.jpg)` then `*Photo: Lin*` on the next line | the italic line | the words in brackets |
| `![Two dancers on a pink stage\|](dancers.jpg)` | none | the words in brackets |

The third form is for a credit or a title, when the picture also needs a description. The fourth, with a bare `|` at the end, describes the picture without a caption.

A picture with no words at all is read as decoration, and the build notes it; the note doesn't fail a `--strict` build. A picture that really is decoration, such as a texture, belongs in the theme. A picture inside a link with its own words needs none. For a caption with richer markup, write the `<figure>` yourself. To turn captions off for the whole site, set `implicit_figure = false` under `[site]` in `.moss/config.toml`.

### Video

Drop in a `.mov`, `.mp4`, `.webm` or `.m4v` and place it like a picture: `![](clip.mov)`. moss makes a web copy in the background, at several sizes so it streams at the speed of each reader's connection, with a still for before it plays. The preview opens at once and the video fills in when it's ready.

- `![[clip.mp4|100%|The harbour at dusk]]`: a caption needs a width before it.
- `![[clip.mp4|loop|100%|The harbour at dusk]]`: `loop` makes a silent, looping clip.
- `![](https://www.youtube.com/watch?v=…)`: a YouTube, Vimeo or CodePen address gives its own player.

### Audio, PDFs and 3D models

An `.mp3` or other sound file gets a player, a PDF gets a viewer, and a `.glb` or `.gltf` model gets a viewer the reader can turn. Each is placed like a picture.

### Notebooks

A Jupyter notebook (`.ipynb`) runs in the reader's browser, with nothing to install. The browser downloads Python from jsDelivr (`cdn.jsdelivr.net`).

### Web pages and apps

A `.html` file is published as it is: an animation, a small app, a page that needs its own markup. `![[folder-to-site.html]]` places it in the page in a 16:9 frame with its own styles and scripts running. A query passes through: `![[chart.html?series=a,b]]`.

Place it this way rather than with a hand-written `<iframe>`: moss keeps the address right wherever the site is published, and a translated copy at `zh-hant/assets/folder-to-site.html` is picked up by Traditional Chinese pages.

### Text from a document

With a plugin that reads PDFs or slides, `![[annual-report.pdf#text]]` puts the document's words into the page, where they can be searched and linked. [[Writing syntax#Text from a file]] has the details.

### Cover images

`cover:` names the picture that stands for a page in lists and cards ([[Page properties reference#Media]]). A video can be a cover too, as an `.mp4`, `.webm`, `.mov` or `.m4v`.

## Blocks

### How a block is written

A line such as `:::grid 2` opens a block, and a line of just `:::` closes the last one opened. Blocks can sit inside each other, and every closer can be a plain `:::`; more colons are fine if you like the look.

```markdown
:::grid 2 2:3 {.hero-split}
# Pitch deck

::::buttons {.inverted}
[Download PDF](https://example.com/deck.pdf)
[Request intro](mailto:hi@example.com)
::::
+++
Contact info
:::
```

- `+++` on a line of its own starts the next cell of a grid. `---` stays what it is in Markdown, a line across the page.
- Options go in the `{…}` at the end of the opening line, such as `{scroll label="Related articles"}`. Write any explanation above or below the block.
- A block left open, or a `:::` with nothing to close, is a build warning naming the line, and fails `--strict`.

### Grid

`:::grid 2` sets what's inside in two columns, with `+++` between cells. A cell holds any Markdown: words, pictures, links, cards.

:::grid 2 {.sc-demo}
```markdown
:::grid 2
Harbor Lights & the Night Crossing

How do we keep every landing lit in winter?
+++
Shoreline Walks

How can the dunes withstand storms, tides, and visitors?
:::
```
+++
::::grid 2
Harbor Lights & the Night Crossing

How do we keep every landing lit in winter?
+++
Shoreline Walks

How can the dunes withstand storms, tides, and visitors?
::::
:::

On a phone the columns stack.

#### Column widths

A ratio after the count sets each column's share, with one number per column:

:::grid 2 {.sc-demo}
```markdown
:::grid 2 1:2
**Mira Vale**, Head Keeper

Mira combines tide records and harbor soundings to chart where the channel is moving.
+++
**Tom Reyes**, Assistant Keeper

Tom looks after the lamps on the north shore and keeps the log of every ship that passes at night.
:::
```
+++
::::grid 2 1:2
**Mira Vale**, Head Keeper

Mira combines tide records and harbor soundings to chart where the channel is moving.
+++
**Tom Reyes**, Assistant Keeper

Tom looks after the lamps on the north shore and keeps the log of every ship that passes at night.
::::
:::

The count can also be written `{per-line=2}`, to sit beside other options. "Per line" follows the way the text runs, so on a page set in vertical columns the cards stack downward. `{mid=2}` changes the count between 48rem and 64rem wide: `:::grid 3 {mid=2}` is three columns on a wide screen and two on a tablet. The older `cols=` still works.

#### Scrolling row

`scroll` keeps the cards on one line, with a little of the next card showing so readers know to drag sideways. The count is then how many fit in view at once.

:::grid 2 {.sc-demo}
```markdown
:::grid 3 {scroll label="Related articles"}
Harbor Lights & the Night Crossing
+++
Shoreline Walks
+++
Tide Tables
+++
Boat Repair
:::
```
+++
::::grid 3 {scroll label="Related articles"}
Harbor Lights & the Night Crossing
+++
Shoreline Walks
+++
Tide Tables
+++
Boat Repair
::::
:::

For "more like this" rows; use a plain grid when every card must show. A row that already fits stays an ordinary grid until the screen gets narrow.

`label` names the row for screen readers; without it, the row takes the name of the heading above. On a vertical page the row scrolls downward.

#### Collage

`collage` shows a handful of highlights: the first cell is the lead picture, and the others are smaller tiles of pictures or quotes. It takes no column count.

```markdown
:::grid {collage}
![Lead picture|focus:40%,30%](a.jpg)
*__The harbour__ 1890 · City Museum · Public domain*
+++
[![Second](b.jpg)](/works/second/)
*__Second__ 1902 · Public domain*
+++
> Communication is health; communication is truth.

*[Source, 1924](https://example.org/essays/)*
+++
![Title page|contain](c.jpg)
*__Title page__ 1855*
:::
```

On a phone the lead runs full width and the pictures sit three to a row. Pictures are cropped to their tile; `focus:` and `contain` work as they do anywhere ([[Writing syntax#Size and crop]]).

- The italic line under a picture is its credit. Bold at its start is the work's title, set above the smaller facts. The credit slides up when the tile is hovered or focused, and tapping a picture opens it full screen with the whole credit.
- A quote with one italic line under it is a quote tile, the line its source; it is never cut off. A quote in Chinese or Japanese is set in the site's Han face, with no markup needed.
- A collage takes 3 to 9 cells; any other count is a build warning and a plain grid.

For a set of photos to page through, use a [[#Gallery]]; for cards, a plain grid.

#### Equal rows

`rows=equal` lines up the parts of cards across a row: if one card's picture is taller, the titles under all of them still start at the same height, and so do the words under the titles.

```markdown
:::grid 3 {rows=equal}
![Lighthouse](a.jpg)

### The lighthouse

A short line.
+++
![Ferry](b.jpg)

### The ferry that crossed at night

A longer text that takes three lines where the others take one.
+++
### A card with no picture

Some text.
:::
```

Each picture, heading, paragraph or list in a card counts as one part. A card wrapped in one `::: {.work}` or a raw HTML element is a single part, so leave the wrapper off. To change the number of columns at a width, use `mid=`, not a theme rule: moss spaces the rows by the columns it wrote.

#### What a cell can hold

Any Markdown. A few things become cards by themselves:

- `[[a page]]` or `[[a folder]]` alone in a cell becomes a card with its picture, title, and date or number of pages.
- A picture, `![](photo.jpg)` or `![[photo.jpg]]`, fills the cell's width.
- A web address alone on a line becomes a link.

A cell that is only one link becomes one card you can click anywhere. A link to another site shows its domain, with its icon when moss has one, and opens in a new tab. Your own words in the link are its title:

:::grid 2 {.sc-demo}
```markdown
:::grid 3
[MDN](https://developer.mozilla.org)
+++
[Rust](https://rust-lang.org)

A memory-safe systems language.
+++
[GitHub](https://github.com)
:::
```
+++
::::grid 3
[MDN](https://developer.mozilla.org)
+++
[Rust](https://rust-lang.org)

A memory-safe systems language.
+++
[GitHub](https://github.com)
::::
:::

A picture, heading and words can all go inside one link, and moss makes one card of them. A picture you put there is always the card's picture, never replaced by one moss finds:

```markdown
[![[cover.jpg]] ## Title

Short description](/target)
```

A link to a folder becomes a folder card with its picture, title and number of pages:

:::grid 2 {.sc-demo}
```markdown
:::grid 3
[[/docs/index]]
+++
[Writing](/docs/write/markdown/)
+++
[Reference](/docs/reference/)
:::
```
+++
::::grid 3
[[/docs/index]]
+++
[Writing](/docs/write/markdown/)
+++
[Reference](/docs/reference/)
::::
:::

`.no-cards` keeps them plain links, for a grid used as navigation:

:::grid 2 {.sc-demo}
```markdown
:::grid 3 {.no-cards}
[[/docs/index]]
+++
[Writing](/docs/write/markdown/)
+++
[Reference](/docs/reference/)
:::
```
+++
::::grid 3 {.no-cards}
[[/docs/index]]
+++
[Writing](/docs/write/markdown/)
+++
[Reference](/docs/reference/)
::::
:::

A cell with two links, or words and a link, stays an ordinary cell, so cards and other cells can share a grid. A link to a page that doesn't exist yet is a plain card with no picture. The classes for each kind of card are in [[Theme reference#Component classes]].

#### A wide column beside a narrow one

```markdown
:::grid 2 2:1
Main content area: headings, paragraphs, images, anything.
+++
Sidebar with call-outs or metadata.
:::
```

On a phone the two cells stack.

#### Styling hooks

| Token | Sets |
|---|---|
| `--moss-grid-scroll-peek` | How much of the next card shows in a scrolling row (`2.5rem` by default) |
| `--moss-collage-gap` | The space between collage tiles |
| `--moss-collage-lead` | The collage lead's column |
| `--moss-grid-part-gap` | The space between the parts of a card with `rows=equal` (10px) |
| `--moss-grid-card-gap` | The space between cards |

The classes for each kind of card are in [[Theme reference#Component classes]].

### Hero

`:::hero` is a wide opening band that runs edge to edge, whatever the page's width. Its first line is its picture, written like any other picture; everything after it sits on top.

:::grid 2 {.sc-demo}
```markdown
:::hero
# Welcome to my site
A personal corner of the web.
:::
```
+++
::::hero
# Welcome to my site
A personal corner of the web.
::::
:::

With a picture behind:

:::grid 2 {.sc-demo}
```markdown
:::hero
![[/assets/animations/editing.png]]
# Welcome to my site
A personal corner of the web.
:::
```
+++
::::hero
![[/assets/animations/editing.png]]
# Welcome to my site
A personal corner of the web.
::::
:::

The picture takes the same crop words as any picture ([[Writing syntax#Size and crop]]):

:::grid 2 {.sc-demo}
```markdown
:::hero
![[/assets/animations/new folder.png|contain top]]
:::
```
+++
::::hero
![[/assets/animations/new folder.png|contain top]]
::::
:::

:::grid 2 {.sc-demo}
```markdown
:::hero
![[/assets/animations/first time publish.png]]
# Our work
A reading room open to the whole harbor.
:::
```
+++
::::hero
![[/assets/animations/first time publish.png]]
# Our work
A reading room open to the whole harbor.
::::
:::

A Markdown picture works on that line too: `![](assets/animations/first%20time%20publish.png)`, with `%20` for each space. A second picture directly under the first is another slide, so a picture that belongs to the words comes after some words.

Options go in the `{…}` on the opening line:

| Option | What it does |
|---|---|
| `dark=` | The picture dark mode shows in place of the first line's |
| `image=` | The picture written on the opening line instead of as the first line; moss reads both and builds the same page |
| `alt="…"` | The picture's description, for screen readers |
| `caption="…"` | The picture's credit, set below the hero |
| `align=top`, `end`, `center` | Where the words sit |
| `panel=auto`, `none`, `always` | Whether the words sit on a tinted panel |
| `fade=top` | A closing picture rises out of the page colour |
| `max-height=` | Caps the height, as `clamp(440px, 50vw, 680px)` |
| `header=over` | On the hero that opens the page, lays the site header over it |
| `mobile=overlay` | Keeps the words over a taller cropped picture on a phone |
| `from="work/\|when:upcoming"` | Shows the first page of a folder listing, with this hero as the fallback when the list is empty |

`wide`, `page` and `screen` widen the band as they do a picture.

### Gallery

Two or more pictures in a paragraph of their own are already a gallery: they line up in rows that fill the width, each keeping its shape. A picture with one italic line under it takes that line as its caption, and each opens full screen ([[Writing syntax#Pictures]]).

`:::gallery` is for an even grid instead, one picture per line (`:::gallery rows` is the same rows as a plain paragraph).

:::grid 2 {.sc-demo}
```markdown
:::gallery
![](/assets/animations/new folder.png)
![](/assets/animations/editing.png)
![](/assets/animations/first time publish.png)
:::
```
+++
::::gallery
![](/assets/animations/new folder.png)
![](/assets/animations/editing.png)
![](/assets/animations/first time publish.png)
::::
:::

A number sets the columns:

:::grid 2 {.sc-demo}
```markdown
:::gallery 3
![](/assets/animations/new folder.png)
![](/assets/animations/editing.png)
![](/assets/animations/first time publish.png)
:::
```
+++
::::gallery 3
![](/assets/animations/new folder.png)
![](/assets/animations/editing.png)
![](/assets/animations/first time publish.png)
::::
:::

As with a grid, `{per-line=3}` is the same count written as an option.

### Buttons

`:::buttons` turns links into a row of buttons, one link per line. The first is the main button and the rest are quieter; to change which leads, change the order.

:::grid 2 {.sc-demo}
```markdown
:::buttons
[Download](https://example.com/download)
[View source](https://github.com/example)
:::
```
+++
::::buttons
[Download](https://example.com/download)
[View source](https://github.com/example)
::::
:::

`{.inverted}` gives light buttons for a dark background:

:::grid 2 {.sc-demo}
```markdown
:::buttons {.inverted}
[Primary action](https://example.com/action)
[Secondary](https://example.com/secondary)
:::
```
+++
::::buttons {.inverted}
[Primary action](https://example.com/action)
[Secondary](https://example.com/secondary)
::::
:::

A line that isn't a link is left out, and the build names it.

### Callouts

A quote that starts with `[!note]` becomes a callout: a box set apart from the writing.

:::grid 2 {.sc-demo}
```markdown
> [!note] Note
> Something you want readers to pay attention to.
```
+++
> [!note] Note
> Something you want readers to pay attention to.
:::

The word in the brackets is the kind; words after it are the title, and without them the kind is the title ("Note"). A callout can hold several paragraphs, with a `>` on the empty lines between them, and any Markdown, other callouts included.

The kinds are Obsidian's: `note`, `abstract`, `info`, `todo`, `tip`, `success`, `question`, `warning`, `failure`, `danger`, `bug`, `example` and `quote`, with Obsidian's other spellings (`caution` is `warning`, `important` is `tip`). `pending` is a `todo`, for a part you'll fill in later:

```markdown
> [!pending] Trailer video
> Add when the cut is ready.
```

Any other word leaves a plain quote.

#### Styling hooks

Each callout is marked with its kind in `data-type`, so a theme can restyle one:

```css
.callout[data-type="warning"] { border-left: 4px solid var(--moss-color-accent); }
```

### Bands and anchors

A bare `:::` fence with an attribute block wraps part of a page in a `<div>`. Everything inside is ordinary Markdown.

#### Full-width bands

A width word, `wide`, `page` or `screen` (`full` is `screen`), widens the block as it widens a picture, and writes `data-width` on it. The writing inside stays at reading width, centred:

```markdown
::: {screen}
A statement that sits on a full-width background.
:::
```

##### Styling hooks

The theme can paint every band at once:

```css
article.container > div[data-width="screen"]:not([class]) { background: #f3ead8; padding-block: 2rem; }
```

`:not([class])` leaves out a `:::grid {screen}`, which writes the same attribute. On a phone a band is as wide as the text. A band widens only when it sits directly in the page, not inside another block, and a wide grid or picture inside it stays at reading width.

#### Anchors

`::: {#members}` gives the block an id a link can reach, as `[[Page#members]]`.

### Form

A form is a list in the page: each item is a field.

```markdown
:::form {#enquiry next=/thanks/ button="Ask"}
- Your name * {autocomplete=name}
- Email * {type=email}
- Session * {type=radio}
  - Portrait
  - Family
- Anything we should know {type=textarea}
:::
```

A `*` makes a field required. `{type=…}` sets what it takes: `text` (the default), `email`, `tel`, `textarea`, `select`, `radio`, `checkbox` or `date`, and a nested list gives the choices. `#enquiry` names the form, `next=` is the page readers land on after sending, and `button=` is the button's words. The options beyond these are in the guide for agents: `moss guide`.

### Subscribe

`:::subscribe` places the newsletter sign-up form where it is written; a site's footer can carry one too.

```markdown
:::subscribe {button="Join" placeholder="you@example.org"}
:::
```

It takes three options and no others: `button=` for the submit label, `placeholder=` for the field's hint, and `members="subscribers"` or `members="paid"`, which puts a line saying who the post is for above the form in the site's language (a members page gets it automatically). The email field has no visible label and no option for one; put the words in the paragraph directly above the block. When that paragraph is at most 120 characters (not a heading), a screen reader names the field from it followed by "Email address"; with anything else above, or inside a grid cell, the name is "Email address" alone.

The form appears on a site not yet published only when moss serves it (`moss build --serve` or the desktop preview); opened from disk it is hidden. It needs a site on moss's service: a site that publishes with a deploy plugin gets the form only when the folder has a site on moss's service, and the build says so when it has none. After a sign-up the form shows "Check your email." until the reader types again; the mailed link subscribes the address (or says it already is) and signs that browser in. The form then shows a check and "Subscribed", the page root carries `data-moss-subscribed`, and `document` receives a `moss:subscribed` event (`event.detail.subscribed`). There is no sign-out; unsubscribing from any newsletter email ends it. For a sign-up on another service, write a `:::buttons` block holding one link to it.

### Recent

`:::recent` lists recent posts, but only in the email (newsletter) build. On a web page its body is read as ordinary Markdown and no list is drawn, so give it a fallback body; to list posts on a web page use a [[#Folder listings]]. The email list's classes are in [[Theme reference#Component classes]].


## Members-only pages

### Members-only: the page setting

```yaml
---
title: Studio notes
members: subscribers
---
```

Readers open members-only pages by subscribing, and unsubscribing closes them again. The page keeps one address for everyone.

### Members-only: a public opening

Put `<!--members-only-->` where the members' part begins. Without it, none of the text is public.

### Members-only: a whole folder

Set it once on the folder's home page:

```yaml
---
title: Studio
cascade:
  members: subscribers
---
```

A page inside that sets `members: public` is open to everyone. The setting also takes `paid`.

## Channels

### Channels: a whole folder at once

To send every post in a folder to the same networks, write the list once on the folder's home page:

```yaml
---
title: Notes
cascade:
  syndicate: [bluesky, mastodon]
---
```

A post's own `syndicate:` replaces its folder's list, and `syndicate: false` keeps a post to the site. Posts that were online before a network was named aren't sent. moss sends at most ten new posts per network each time you publish, and the rest go next time.

### Channels: Bluesky threads

On Bluesky, moss sends a short post whole, a longer one as a thread where it's split with `---`, or else the title, the page's description and its link. It can also make the domain the Bluesky handle. Sign-in uses the handle and an app password.

**Matters** works differently: a short post goes as a moment, and an article becomes a draft that opens in the browser to publish there. Once it's up, moss adds the link back to the site.

## The authoring surface: no classes of your own

moss still reads `::: {.tagline}` and writes `<div class="tagline">`, so pages brought in from elsewhere build. But a class only means something to one stylesheet: someone reading the page cannot tell what it does, and it breaks without a warning when the theme changes. Write the layout with what moss documents instead: `:::grid 3` for three in a row, `:::grid 2 1:2` for a narrow and a wide column, a width word for a band, a page setting for a fact about the page. Many looks need no markup at all (`moss guide`, topic `styling`):

| For | Write |
|---|---|
| A line under the title | a `> quote` right after the `# Title` |
| A placeholder for later | `> [!pending] Title` |

When none of those says what the page needs, that is a gap in moss to report, not a class to add. `moss doctor --surface` lists every class a site's pages still carry. A heading, paragraph or line takes no class either (`# Title {.class}` is read as words).
