---
title: Markdown
url: markdown
uid: c579abc5
weight: 6
description: "Plain text with a few symbols."
translationKey: docs-editors
builds_on: ["[[The editor]]"]
goes_on_to: ["[[Links and embeds]]", "[[Page blocks]]"]
---

A page in moss is a plain text file, and its writing style is called Markdown: a few symbols give the text its shape. `#` starts a heading, `**` around words makes them bold, `-` starts a list. The editor writes the symbols for you as you type, so you never have to learn them to use it ([[The editor]]).

Try it in the editor here. [▶](#scene=)

```markdown
## A heading

Some **bold** words, some *italic* ones, and a [link](https://example.org).

- a list
> a quote
```

Standard Markdown works, so the [Markdown Guide](https://www.markdownguide.org/basic-syntax/) applies. The files are yours, so any editor can open them: Writing in Obsidian? Make the folder inside your vault, and moss's preview updates as you save ([[How moss works]]).

## What moss adds

A blank line starts a new paragraph. A footnote, written `[^1]`, appears in the margin beside its line on a wide screen, and lifts from the bottom of the screen on a phone. On top of the usual symbols moss adds:

- [[Links and embeds]]: link a page, or show a file, by its name.
- [[Page blocks]]: grids, galleries, buttons and callouts.
- [[Page settings]]: the date, cover and where the page shows.

Details: [[Writing syntax]]
