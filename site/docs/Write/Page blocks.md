---
title: Page blocks
url: blocks
uid: 6a6b0506
weight: 9
description: "Heroes, grids, galleries, buttons and callouts."
translationKey: docs-author-shortcodes-index
builds_on: ["[[Markdown]]"]
goes_on_to: ["[[Media and files]]", "[[Themes]]"]
cover: false
---

Columns, a big opening picture, a row of buttons: things plain Markdown can't lay out. Write them between `:::` lines, or pick them from the `/` menu in the editor. Each one comes with moss's own class names, and every theme already styles them. On each example below, the left side is what you write and the right side is what readers see.

## How a block is written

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

## Grid

`:::grid 2` sets what's inside in two columns, with `+++` between cells. A cell holds any Markdown: words, pictures, links, cards.

:::grid 2 {.sc-demo}
```markdown
:::grid 2
Urban Heat & Environmental Justice

How do we mitigate heat disparities in cities?
+++
Ecosystem Resilience

How can ecosystems withstand droughts, fires, and floods?
:::
```
+++
::::grid 2
Urban Heat & Environmental Justice

How do we mitigate heat disparities in cities?
+++
Ecosystem Resilience

How can ecosystems withstand droughts, fires, and floods?
::::
:::

On a phone the columns stack.

### Column widths

A ratio after the count sets each column's share, with one number per column:

:::grid 2 {.sc-demo}
```markdown
:::grid 2 1:2
**Yi Yin**, Principal Investigator

Yi combines satellite data and inverse modeling to quantify greenhouse gas emissions.
+++
**Xinlei Liu**, Postdoctoral Researcher

Xinlei focuses on emissions from wildfires and combines field observations with statistical approaches.
:::
```
+++
::::grid 2 1:2
**Yi Yin**, Principal Investigator

Yi combines satellite data and inverse modeling to quantify greenhouse gas emissions.
+++
**Xinlei Liu**, Postdoctoral Researcher

Xinlei focuses on emissions from wildfires and combines field observations with statistical approaches.
::::
:::

The count can also be written `{per-line=2}`, to sit beside other options. "Per line" follows the way the text runs, so on a page set in vertical columns the cards stack downward. `{mid=2}` changes the count between 48rem and 64rem wide: `:::grid 3 {mid=2}` is three columns on a wide screen and two on a tablet. The older `cols=` still works.

### Scrolling row

`scroll` keeps the cards on one line, with a little of the next card showing so readers know to drag sideways. The count is then how many fit in view at once.

:::grid 2 {.sc-demo}
```markdown
:::grid 3 {scroll label="Related articles"}
Urban Heat & Environmental Justice
+++
Ecosystem Resilience
+++
Emissions Modeling
+++
Wildfire Recovery
:::
```
+++
::::grid 3 {scroll label="Related articles"}
Urban Heat & Environmental Justice
+++
Ecosystem Resilience
+++
Emissions Modeling
+++
Wildfire Recovery
::::
:::

It suits "more like this" rows. When every card must be seen at once, use a plain grid. A row that already fits stays an ordinary grid until the screen gets narrow.

`label` names the row for screen readers; without it, the row takes the name of the heading above. `--moss-grid-scroll-peek` in the theme sets how much of the next card shows (`2.5rem` by default). On a vertical page the row scrolls downward.

### Collage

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

moss works out the rows and each tile's width from what the cells hold. On a phone the lead runs full width and the pictures sit three to a row. Pictures are cropped to their tile; `focus:` and `contain` work as they do anywhere ([[Media and files#Size and crop]]).

- The italic line under a picture is its credit. Bold at its start is the work's title, set above the smaller facts. The credit slides up when the tile is hovered or focused, and tapping a picture opens it full screen with the whole credit.
- A quote with one italic line under it is a quote tile, the line its source; it is never cut off. A quote in Chinese or Japanese is set in the site's Han face, with no markup needed.
- A collage takes 3 to 9 cells; any other count is a build warning and a plain grid.

`--moss-collage-gap` sets the space between tiles and `--moss-collage-lead` the lead's column. For a set of photos to page through, use a [[#Gallery]]; for cards, a plain grid.

### Equal rows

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

Each picture, heading, paragraph or list in a card counts as one part. A card wrapped in one `::: {.work}` or a raw HTML element is a single part, so leave the wrapper off. `--moss-grid-part-gap` sets the space between parts (10px) and `--moss-grid-card-gap` the space between cards. To change the number of columns at a width, use `mid=`, not a theme rule: moss spaces the rows by the columns it wrote.

### What a cell can hold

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
[[docs/index]]
+++
[Writing](/docs/write/markdown/)
+++
[Reference](/docs/reference/)
:::
```
+++
::::grid 3
[[docs/index]]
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
[[docs/index]]
+++
[Writing](/docs/write/markdown/)
+++
[Reference](/docs/reference/)
:::
```
+++
::::grid 3 {.no-cards}
[[docs/index]]
+++
[Writing](/docs/write/markdown/)
+++
[Reference](/docs/reference/)
::::
:::

A cell with two links, or words and a link, stays an ordinary cell, so cards and other cells can share a grid. A link to a page that doesn't exist yet is a plain card with no picture. The classes for each kind of card are in [[Theme reference#Component classes]].

### A grid shape of your own

When the same layout repeats on several pages, give it a class and set the columns once in the theme:

```markdown
:::grid 2 {.two-col-split}
Main content area: headings, paragraphs, images, anything.
+++
Sidebar with call-outs or metadata.
:::
```

```css
/* .moss/theme/style.css */
.two-col-split { grid-template-columns: 2fr 1fr; gap: 2rem; }
@media (width < 48rem) {
  .two-col-split { grid-template-columns: 1fr; }
}
```

A ratio written in the page, such as `2:1`, is a starting point the class can change: the class's `grid-template-columns` wins, inside `@media` too, with no `!important`. Use a ratio for a one-off and a class for a shape that repeats.

## Hero

`:::hero` is a wide opening band that runs edge to edge, whatever the page's width. Its first line can be a picture; everything after it sits on top.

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
:::hero {image=/assets/animations/editing.png}
# Welcome to my site
A personal corner of the web.
:::
```
+++
::::hero {image=/assets/animations/editing.png}
# Welcome to my site
A personal corner of the web.
::::
:::

The picture can be the first line instead, and takes the same crop words as any picture ([[Media and files#Size and crop]]):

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
Community theatre rooted in lived experience.
:::
```
+++
::::hero
![[/assets/animations/first time publish.png]]
# Our work
Community theatre rooted in lived experience.
::::
:::

A Markdown picture works on that line too: `![](assets/animations/first%20time%20publish.png)`, with `%20` for each space.

## Gallery

Two or more pictures in a paragraph of their own are already a gallery: they line up in rows that fill the width, each keeping its shape. A picture with one italic line under it takes that line as its caption, and each opens full screen ([[Media and files#Pictures]]).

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

## Buttons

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

`{.inverted}` gives light buttons for a dark background, and any other class takes styles from your theme:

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

## Callouts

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

Any other word leaves a plain quote. Each callout is marked with its kind, so a theme can restyle one:

```css
.callout[data-type="warning"] { border-left: 4px solid var(--moss-color-accent); }
```

## Bands and anchors

A bare `:::` fence with an attribute block wraps part of a page in a `<div>`. Everything inside is ordinary Markdown.

### Full-width bands

A width word, `wide`, `page` or `screen` (`full` is `screen`), widens the block as it widens a picture, and writes `data-width` on it. The writing inside stays at reading width, centred, and the theme paints every band at once:

```markdown
::: {screen}
A statement that sits on a full-width background.
:::
```

```css
article.container > div[data-width="screen"]:not([class]) { background: #f3ead8; padding-block: 2rem; }
```

`:not([class])` leaves out a `:::grid {screen}`, which writes the same attribute. On a phone a band is as wide as the text. A band widens only when it sits directly in the page, not inside another block, and a wide grid or picture inside it stays at reading width.

### Anchors

`::: {#veterans}` gives the block an id a link can reach, as `[[Page#veterans]]`.

### No classes of your own

moss still reads `::: {.tagline}` and writes `<div class="tagline">`, so pages brought in from elsewhere build. But a class only means something to one stylesheet: someone reading the page cannot tell what it does, and it breaks without a warning when the theme changes. Write the layout with what moss documents instead: `:::grid 3` for three in a row, `:::grid 2 1:2` for a narrow and a wide column, a width word for a band, a frontmatter field for a fact about the page. Many looks need no markup at all ([[Themes#Four steps, smallest first]]):

| For | Write |
|---|---|
| A line under the title | a `> quote` right after the `# Title` |
| A placeholder for later | `> [!pending] Title` |

When none of those says what the page needs, that is a gap in moss to report, not a class to add. `moss doctor --surface --all` lists every class a site's pages still carry. A heading, paragraph or line takes no class either (`# Title {.class}` is read as words).
