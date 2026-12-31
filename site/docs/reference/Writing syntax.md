---
title: Writing syntax
url: syntax
uid: 29a0b0cf
order: 2
description: "Markdown, embeds, blocks and forms."
translationKey: docs-reference-syntax
builds_on: ["[[Markdown]]", "[[Page blocks]]"]
cover: false
---

You can format text, link pages and add blocks in any text editor. Save the file as Markdown (`.md`) and open the folder in moss to preview it.

## Markdown

```markdown
## Heading

**Bold**, *italic* and [a link](https://example.org).

[[A page]]
![[photo.jpg]]
```

## Links and embeds

### Embed part of a page

These examples show a whole page, a section and a single paragraph. When you edit the source, every copy changes.

```markdown
![[Media and files]]
![[Folders and addresses#Choosing an address]]
![[Folders and addresses#^folder-page]]
```

Use `!` to show the content in place. Omit it to make a link. End a paragraph with a space and `^name` to give it a name.

### Folder listings

A trailing `/` lists a folder’s pages as cards. This list shows up to five.

```markdown
## Recent journal

![[journal/|limit:5]]
```

## Blocks

### Hero

Start a wide banner with `:::hero` and close it with `:::`. Put a picture on the first line inside the block to show text over it.

### Gallery

Put one picture on each line. The number sets the columns.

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

### Form

This form lets visitors request a photo session. After they submit it, they go to `/thanks/`.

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

An asterisk marks a required field. Use `type=date` for dates and a nested list for choices.

## Equations

Write LaTeX between `$` signs inside a sentence, or between `$$` signs on their own lines.

```markdown
Energy is $E = mc^2$.

$$
\int_0^1 x^2 \, dx
$$
```

If two dollar amounts in one paragraph turn into an equation, write each dollar sign as `\$`.

## Members-only pages

### Members-only: a public opening

On a page with `members: subscribers`, put `<!--members-only-->` where the private text begins. Without that marker, the entire body is private.

[[Markdown]] · [[Page blocks]] · [[Transclusion]] · [[Members-only pages]]
