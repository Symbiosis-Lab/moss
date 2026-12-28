---
title: Transclusion
url: transclusion
uid: "671c02a1"
order: 13
description: "Reuse text and files across pages without copying them."
translationKey: docs-transclusion
builds_on: ["[[Links and embeds]]"]
---

Transclusion lets your home page and visit page share the same opening hours. Edit the hours once and moss updates both pages on the next build.

## Write the hours once

Write this paragraph on a page named `Opening hours example`. The name `^hours` identifies the paragraph even if the hours change.

```markdown
Open Thursday to Sunday, 11 am to 5 pm. ^hours
```

To place it on another page, type `![[Opening hours example#^hours]]` on a line of its own. These two examples draw from the same paragraph.

:::grid 2
**Home page**

![[Opening hours example#^hours]]

+++

**Visit page**

![[Opening hours example#^hours]]
:::

## Choose how much to show

- `![[Visit]]` shows the whole page.
- `![[Visit#Getting here]]` shows one section.
- `![[Visit#^hours]]` shows one named paragraph.

In the editor, press **+** at the side of an empty line. Choose **Page or folder** for a whole page or **Part of a page** for a section, then fill in the page name or heading. For the exact syntax, see [[Writing syntax#Embed part of a page]].

### Use a source without a page

To embed a file without giving it a public address, choose **+ › Partial › ✓** in its properties. Its text remains visible wherever you embed it.

## It isn't just text

`![[events.csv]]` shows a table. A picture or PDF gets its own viewer, and a Jupyter notebook can run in the reader's browser. See [[Media and files]] for what moss can show. If moss doesn't know how to draw a file, it shows a link to the file instead.

A plugin can turn another file type into named pieces you can reuse. If it provides a fragment called `summary` from `program.xml`, write `![[program.xml#summary]]` to show that fragment. See [[Plugin reference#Derivations]] for how plugins provide them.
