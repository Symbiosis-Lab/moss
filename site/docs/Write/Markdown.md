---
title: Markdown
url: markdown
uid: c579abc5
weight: 6
description: "Plain text with a few symbols."
translationKey: docs-editors
---

Markdown is plain text plus a few symbols: `#` makes a heading, `**` makes bold, `-` makes a list. moss reads standard Markdown (CommonMark and GitHub-flavored), and on top of that supports Obsidian-style [[Links and embeds|wikilinks and embeds]], [[Page blocks|shortcodes]], and callouts.

Because it's plain text, you can write in any editor, and your files always stay on your own computer.

## Basic syntax

Try the syntax in the real editor above — just type into it directly. [▶](#scene=)

For a full syntax reference, see the [Markdown cheat sheet](https://www.markdownguide.org/basic-syntax/) or [Obsidian's basic formatting syntax](https://help.obsidian.md/syntax).

## Line breaks and paragraphs

In Markdown, starting a new line renders as just a single space after the previous line. To start a new paragraph, leave a blank line between the two.

When laying out poetry and similar forms, to break to a new line without a blank line between, add two spaces at the end of the previous line.

## moss's extensions

Beyond standard Markdown, moss recognizes a few more notations, each with its own page:

- **[[Links and embeds|Wikilinks & embeds]]** — link to and embed other pages and media with `[[double brackets]]`.
- **[[Page blocks|Shortcodes]]** — create multi-column layouts, galleries, large images, and more with `:::` fences.
- **[[Page settings|Frontmatter]]** — set title, date, visibility, and other properties in YAML at the top of a file.

## What to write with

moss ships with a WYSIWYG Markdown editor — right-click a folder and choose **Publish** to get started. You can also use any editor you like, such as [Obsidian](https://obsidian.md/), iA Writer, Typora, or VS Code. moss watches the folder and updates the preview the moment you save.

## Choosing the right block

Once your folder is a site, writing is the work: shaping each page and how pages connect. This section covers everything you do in your Markdown.

Control each page with [[Page settings#Every field]] — title, date, visibility, and more. See how [[Folders and pages|files, folders, and URLs]] fit together. Connect pages with [[Links and embeds|wikilinks and embeds]], shape the site's [[Folders and pages#Navigation and footer|navigation and footer]], call out content with [[Page blocks#Callouts in full]], and add layouts with [Shortcodes](/docs/write/blocks/) — grids, galleries, hero images. Your [[Media and files]] is tidied for the web for you, and a site can be [[Sites in several languages]]. Write in the [[The editor#Keyboard shortcuts|built-in editor]] or any Markdown editor you like.

### Choosing the right primitive

When a page needs a specific visual treatment, try in this order:

1. **Plain markdown + CSS selector.** Use `## Mission`, `> quote`, `*byline*`, `- item`. Let the theme select the resulting HTML. Zero new vocabulary.
2. **A moss-native shortcode.** `:::grid N`, `::::buttons`, `:::hero`, `:::gallery`, `> [!pending]`. These emit well-known class names that the default theme already styles. See [Shortcodes](/docs/write/blocks/).
3. **Named-class fenced div.** `::: {.class}` attaches a CSS class to a region without introducing a new shortcode. Pair with a CSS rule in `.moss/theme/style.css`. See [Shortcodes](/docs/write/blocks/#named-class-fenced-divs).
4. **Custom shortcode.** Rare; only when you need new behavior the parser doesn't already support.

#### Special cases

| Goal | Primitive |
|------|-----------|
| Deck / subtitle / lead paragraph after a title | `> blockquote` immediately after `# H1`, styled via `h1 + blockquote` |
| Identity line / tagline under the title | `::: {.tagline}` fenced div after the H1 |
| Kicker / eyebrow before the title | `::: {.eyebrow}` fenced div before the H1 |
| Pull quote inside a section | `> quote` styled differently from callouts via `h2 ~ blockquote` |
| Clickable compound card in a grid | Wrap cell content in `[…](/url)`; moss emits one `<a>` with block children |
| Repeated block across pages | Extract as a partial (`listed: false, nav: false, children: false`), transclude via `![[partial-name]]` |
| Placeholder / in-progress section | `> [!pending] Title` callout |

#### Markdown attributes that do NOT work

These Pandoc-style attribute syntaxes are **not** supported by moss:

- `# Title {.class}`: heading attributes
- `paragraph\n{.class}`: paragraph attributes
- `---\n{.section-divider}`: hr attributes

Use `::: {.class}` fenced divs or CSS element selectors instead.
