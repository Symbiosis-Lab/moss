---
title: Markdown
url: markdown
uid: c579abc5
order: 6
description: "Plain text with a few symbols."
translationKey: docs-editors
builds_on: ["[[The editor]]"]
goes_on_to: ["[[Links and embeds]]", "[[Page blocks]]"]
---

A page is a plain text file, and a few symbols give the text its shape. That's Markdown. The buttons in [[The editor]] write the symbols for you, and any app that edits plain text can open the file.[^apps]

```markdown
## A heading

Some **bold** words, some *italic* ones, and a [link](https://example.org).

- a list
> a quote
```

Double-click a word and press **Bold**: the stars appear around it. [▶](#scene=format-text)

A blank line starts a new paragraph. The [Markdown Guide](https://www.markdownguide.org/basic-syntax/) has the other symbols.

## What moss adds

- `[^1]` marks a note, and `[^1]: Your words.` on a line of its own is the note. It sits in the margin, or opens at a tap on a phone.
- `[[A page]]` links a page by its name, and `![[photo.jpg]]` shows a file ([[Links and embeds]]).
- `:::` opens and closes a grid, a gallery or another block ([[Page blocks]]).
- A few lines at the top of the file hold the [[Page settings]].

[^apps]: Obsidian or iA Writer, for example. moss's preview follows each time you save.

Details: [[Writing syntax]]
