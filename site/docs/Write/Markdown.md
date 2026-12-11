---
title: Markdown
url: markdown
uid: c579abc5
order: 6
description: "Plain text with a few symbols."
translationKey: docs-editors
builds_on: ["[[The editor]]"]
goes_on_to: ["[[Links and embeds]]", "[[Page blocks]]"]
cover: false
---

A page is a plain text file, and a few symbols give the text its shape. That's Markdown. The buttons in [[The editor]] write the symbols for you, and any app that edits plain text, such as Obsidian, can open the file.

```markdown
## A heading

Some **bold** words, some *italic* ones, and a [link](https://example.org).

- a list
> a quote
```

Double-click a word and press **Bold**: the stars appear around it. [▶](#scene=format-text)

A blank line starts a new paragraph. The [Markdown Guide](https://www.markdownguide.org/basic-syntax/) has the other symbols.

## What moss adds

- `[[A page]]` links a page by its name, and `![[photo.jpg]]` shows a file ([[Links and embeds]]). To reuse text from another page instead, see [[Transclusion]].
- `:::` opens and closes a grid, a gallery or another block ([[Page blocks]]).
- **Code Block** and **Math Block** are in the list that **+** opens on an empty line, and **Inline Math** puts a formula in a sentence. A code block marked `mermaid` becomes a diagram.
- A few lines at the top of the file hold the [[Page properties]].

## Footnotes

Put a source or an aside in a footnote when most readers can skip it. Type `[^1]` where it belongs, and `[^1]: Your words.` on a line of its own.[^names]

The note stands in the margin beside its line. Where there is no room for it, as on a phone, it opens when you press the number.

[^names]: A word works as well as a number, as in `[^harbour]`. Readers see numbers either way, in the order the notes come, so you can add one in the middle and leave the rest.

## Write in Obsidian

See [[Other editors#Write in Obsidian|how to write in Obsidian]].

Details: [[Writing syntax]]
