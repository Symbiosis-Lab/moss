---
title: Transclusion
url: transclusion
uid: "671c02a1"
order: 13
description: "Reuse text and files across pages without copying them."
translationKey: docs-transclusion
builds_on: ["[[Links and embeds]]"]
---

A **link** takes a reader somewhere else. An **embed** shows the source here. When you reuse the same source without making a copy, that's **transclusion**. Edit the source once, and every place that uses it picks up the change on the next build.

## Write the hours once

Put this paragraph in a page named `Opening hours example`. The `^hours` at the end gives it a name moss can find even if you change the words.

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

If a file is only there to supply text to other pages, give it the **Partial** property. Press **+** at the end of the properties, choose **Partial**, and set it to ✓. The file has no address of its own. The text is still visible wherever you embed it.

## It isn't just text

`![[events.csv]]` shows a table. A picture or PDF gets its own viewer, and a Jupyter notebook can run in the reader's browser. See [[Media and files]] for what moss can show. If moss doesn't know how to draw a file, it shows a link to the file instead.

A plugin can turn another file type into named pieces you can reuse. If it provides a fragment called `summary` from `program.xml`, write `![[program.xml#summary]]` to show that fragment. See [[Plugin reference#Derivations]] for how plugins provide them.

## Where the idea came from

In Project Xanadu, [Ted Nelson](https://staff.washington.edu/tabrooks/528.course/WebReadings/Xanadu.htm) proposed reusing parts of a document while keeping their origin visible, rather than pasting disconnected copies. [MediaWiki templates](https://www.mediawiki.org/wiki/Help:Transclusion) use the idea to keep shared material up to date across pages. [Obsidian](https://obsidian.md/help/embeds) uses the same `!` prefix that moss uses for vault files and notes. moss uses it to draw from your site folder when it builds your site.
