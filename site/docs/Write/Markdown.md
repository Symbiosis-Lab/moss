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

Markdown keeps formatting in a plain text file. [[The editor]] adds symbols for headings, lists and links as you write. You can edit the same file in [[Markdown#Write in Obsidian|another editor]].

```markdown
## A heading

Some **bold** words, some *italic* ones, and a [link](https://example.org).

- a list
> a quote
```

Double-click a word and press **Bold** to put two stars on each side.

A blank line starts a new paragraph. The [Markdown Guide](https://www.markdownguide.org/basic-syntax/) has the other symbols.

## What moss adds

- `[[A page]]` links a page by its name, and `![[photo.jpg]]` shows a file ([[Links and embeds]]). To reuse text from another page instead, see [[Transclusion]].
- `:::` opens and closes a grid, a gallery or another block ([[Page blocks]]).
- **Code Block** and **Math Block** are in the list that **+** opens on an empty line, and **Inline Math** puts a formula in a sentence. A code block marked `mermaid` becomes a diagram.
- A few lines at the top of the file hold the [[The editor#Title and settings|Page properties]].

## Footnotes

Put a source or an aside in a footnote when most readers can skip it. Type `[^1]` where it belongs, and `[^1]: Your words.` on a line of its own.[^names]

Footnotes appear in the margin. On narrow screens, tap the number to read the note.

[^names]: A word works as well as a number, as in `[^harbour]`. Readers see numbers either way, in the order the notes come, so you can add one in the middle and leave the rest.

## Write in Obsidian

Open the same folder in moss and Obsidian. Each time you save a note, moss updates the preview. Open a subfolder to publish just its notes.

<!-- row:obsidian -->
<ul class="providers">
<li data-state="building"><img src="/assets/providers/obsidian.svg" alt="" width="20" height="20"><a href="https://github.com/Symbiosis-Lab/moss/tree/develop/packages/obsidian-moss">moss for Obsidian</a><span class="state">Being built</span></li>
</ul>
<!-- /row -->
