// A manual editor test document, plus a trailing block: real GFM tasks (the original's two
// "task" lines are plain list text, so without them the `[ ]` brackets would go
// unexercised), a link whose URL is long enough to wrap, CriticMarkup comments,
// an empty bullet and an empty quote line (a hung marker alone on its line is
// what a reader types before the first word).
export const CARET_MOTION_FIXTURE = `---
uid: 00000001
date: 2026-10-03
title: Editor test
tags:
- test
- editor
---

# Heading one

## Heading two

### Heading three

A paragraph with **bold**, *italic*, ~~strike~~, \`inline code\`, and ==highlight==. 中文段落：**粗体**和*斜体*混排。

A [markdown link](https://example.com) and a [link inside **bold text**](other-page.md), a wikilink [[other-page]], one with a heading [[other-page#A section]], and an autolink <https://example.com>. Not links: [text][ref], arr[0], [text]().

- A bullet item
- Another with a [link](https://moss.host)
  - A nested item
1. Numbered one
2. Numbered two

- An open task
A done task

> A blockquote with *emphasis*.

> [!note] A callout
> Body of the callout.

Inline image in a paragraph: ![[images/logo.png]] and text after it.

![[images/logo.png]]

![Alt text](images/logo.png)

---

A sentence with a footnote.[^1] And a second one.[^long]

| Column A | Column B |
|----------|----------|
| one      | two      |
| three    | four     |

\`\`\`js
const x = 1; // a fenced code block
\`\`\`

$$
E = mc^2
$$

Inline math $a^2 + b^2$.

[^1]: The first footnote.
[^long]: A longer footnote with a [link](https://example.com).
` +
  `
- [ ] A real open task
- [x] A real done task

A long link: [docs](https://example.com/a/very/long/path/that/keeps/going/and/going/until/it/must/wrap/at/any/character/to/stay/inside/the/text/column).

A span {==comment text==}{>>the note<<} and a lone {>>note<<} here.

- 

> 
`;
