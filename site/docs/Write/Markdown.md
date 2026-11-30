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

A page in moss is a plain text file. A few symbols give it shape: `#` starts a heading, `**` around words makes them bold, `-` starts a list. That's Markdown, and the editor writes it for you as you type, so you never have to learn it to use it.

Try it in the editor here. [▶](#scene=)

| Type | To get |
|---|---|
| `# Title`, `## Section` | headings |
| `**bold**`, `*italic*` | **bold**, *italic* |
| `- item` or `1. item` | a list |
| `> words` | a quote |
| `[words](https://example.org)` | a link |
| `![A sunset](sunset.jpg)` | a picture |

moss reads standard Markdown (CommonMark, with GitHub's tables and strikethrough), so the [Markdown Guide](https://www.markdownguide.org/basic-syntax/) and [Obsidian's formatting help](https://help.obsidian.md/syntax) both apply.

## Lines and paragraphs

A blank line starts a new paragraph. A single line break inside a paragraph reads as a space. For a poem, where each line should stay a line, end it with two spaces.

## Notes

Put `[^1]` where a note belongs, and the note itself on a line of its own:

```markdown
The parish agrees[^1].

[^1]: The parish register, 1958.
```

On a wide screen moss sets each note in the margin beside its line. On a phone, tapping the number lifts the note from the bottom of the screen.

## What moss adds

- [[Links and embeds]]: `[[a page]]` links a page by its name, and `![[a picture]]` places a file.
- [[Page blocks]]: grids, galleries, buttons and callouts, written between `:::` lines.
- [[Page settings]]: a few lines at the top of a file for the date, a cover and where the page shows.

## Writing in other apps

The files are yours, so any editor works: Obsidian, iA Writer, Typora, VS Code. Save, and moss's preview updates straight away.
