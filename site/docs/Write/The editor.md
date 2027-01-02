---
title: The editor
url: editor
uid: c91e6a42
order: 1
description: "Type in plain text and use the bottom toolbar to format your words."
translationKey: docs-editor-intro
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Hosting]]"]
cover: false
---

Write beside the preview to see how your page looks as you type. moss saves each page as a [[Markdown]] file in your folder.

<noscript><img width="760" height="420" loading="lazy" src="../../assets/guides/editor-ui-source.png" alt="Open the moss editor demo"></noscript>

## Write

Type `##` and a space to make a heading. Wrap a word in `**` to make it bold.

Drag `##` to move a section. [▶](#scene=arrange) Link a new page with **+**. [▶](#scene=insert-page)

![[write-and-preview.png|Move a section in the editor and follow a link to a new page.||wide]]

On a blank line, click **+** in the left margin. Choose **Page or folder**, type a name and click **Create page**. Hold ⌘ on Mac or Ctrl on Windows or Linux and click the link to keep writing on the new page.

Double-click a word and press **Bold** in the bar at the bottom.

Select text to format it. **Comment** adds a private note.

Press **+** in the margin of an empty line for lists, pictures and [[Page blocks|blocks]]. Type `[[` to [[Links and embeds|link a page]]. [[Media and files|Drag in a file]], or paste a picture.

Press the `>` beside a quote to make it a **Note**, **Tip**, **Warning**, **Danger** or **Example** callout. To change a grid, gallery or hero, add options in braces at the end of its opening `:::` line, such as `{per-line=4}` for a grid or gallery, or `{wide}`.

## Files and folders

Click the site's name at the top to open your folder's file tree, then click a page to open it.<noscript><img width="520" height="520" loading="lazy" src="../../assets/guides/choose-page-source.png" alt="The real moss file tree expanded from the breadcrumb, with The Tyger selected"></noscript>

Click the page with a plus at the top right to add a page. Choose **New Folder** from the arrow menu to add a section.

Reuse a page with a [[Templates|template]].

## Title and settings

Renaming the page updates its links. Use **Title** to change only the title readers see.

Click a property above the page to change it. Press **+** to add one, or right-click it and choose **Remove setting**.

Set **Date** to order posts or **Draft** to keep a page private. To add a property of your own, press **+**, type its name and choose **New setting**. See [[Page properties reference|all page properties]].

To continue an earlier note, press **+**, choose **In reply to** and enter the earlier page as `[[its name]]`. Both pages then show the whole thread.

## Versions

Right-click a page, folder or site name and choose **Versions…**. Open a version to read it. Press **Restore** to bring it back. [▶](#scene=versions)

To keep the current version, press **Save a version**, give it a name if you like and press **Save**.

moss saves a version each time you publish and before each restore, so you can undo a restore.

## Shortcuts

On Windows and Linux, press Ctrl for ⌘ and Alt for ⌥.

| Button | Shortcut |
|---|---|
| Bold | ⌘B |
| Italic | ⌘I |
| Strikethrough | ⌘⇧S |
| Code | ⌘~ |
| Link | ⌘K |
| Heading | ⌘⌥2 |
| Quote | ⌘⇧9 |
| Comment | ⌘⇧M |
| The **+** menu | ⌘J |

Details: [[Writing syntax]]
