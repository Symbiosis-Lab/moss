---
title: The editor
url: editor
uid: c91e6a42
weight: 5
description: "Create pages and write in moss."
translationKey: docs-editor-intro
builds_on: ["[[How moss works]]"]
goes_on_to: ["[[Markdown]]", "[[Page settings]]"]
---

Open a page and type. Press `/` at the start of a line for headings, pictures and other blocks. The preview beside it follows as you write, and when the page is ready, press **Publish**. Each ▶ below plays a step in the editor on this page; just play around, there are no rules to learn first.

<noscript><img width="760" height="420" loading="lazy" src="../../assets/guides/editor-ui-source.png" alt="Open the moss editor demo"></noscript>

![[editing.mp4|loop|100%|Add and edit pages]]

## Write

Select words for the formatting bar, press `/` at the start of a line for headings, pictures and [[Page blocks]], or use the toolbar at the bottom. What you write is saved as plain [[Markdown]].

Drag in pictures, video, audio, notebooks or web pages from your computer, paste a picture, or pick one with the **Media** chip: moss copies it into the folder and adds it to the page. To link a page, type `[[` and choose it. [[Links and embeds]] shows what else a link or an embed can do.

## Find and create pages

The path at the top is also the folder's file tree.

- Click the site's name in the path to open the tree, then click a page to open it. [▶](#scene=tree)<noscript><img width="520" height="520" loading="lazy" src="../../assets/guides/choose-page-source.png" alt="The real moss file tree expanded from the breadcrumb, with The Tyger selected"></noscript>
- Click the new-page button, a page with a plus at the top right, to add a page beside the one you're on. [▶](#scene=create-page)
- Open its **▾** and choose **New Folder**, type a name, and press Return. [▶](#scene=new-folder)
- Or choose a template under **From template** to start a page from it. [▶](#scene=from-template)
- Double-click the tree's bottom edge to fold it away, and again to bring it back. Drag the edge to show more or fewer files. [▶](#scene=collapse-tree)

A new folder is a new section of the site, and a new file is a new page: [[Folders and pages]] has the details.

## Templates

Right-click a page and choose **Save as Template…**, name it and press Return. Do the same on a folder's home page to keep the whole folder as a template. [▶](#scene=save-as-template)

To use one, open the menu beside the new-page button and pick it under **From template**. A page template makes a page; a folder template makes a folder with everything it held. **Manage Templates…** in the same menu renames or deletes them. [▶](#scene=new-from-template)

## A page's settings

The chips above the page are its [[Page settings]]: date, cover, who can see it, and the rest. Click a chip to change it. Click **+**, search for one such as **Cover**, and press Return to add it. moss keeps them as a few lines at the top of the file. [▶](#scene=properties)<noscript><img width="760" height="420" loading="lazy" src="../../assets/guides/editor-ui-source.png" alt="A real moss page showing its breadcrumb, Date property chip, filename-derived title, Markdown body, and bottom toolbar"></noscript>

The big title is the file's name, so changing it renames the file and every link to it follows. When the title on the site should differ from the file's name, add a **Title** property; after that the big title edits the property.

## Versions

Right-click a page, a folder or the site's name and choose **Versions…**. Click **Save a version**, name it if you like, and confirm. moss also saves one every time you publish. Open a version to see what changed, and click **Restore** to bring it back: moss saves where you are first, so a restore can be undone too. [▶](#scene=versions)<noscript><img width="760" height="420" loading="lazy" src="../../assets/guides/editor-ui-source.png" alt="The real moss editor showing a saved version's diff, with Restore ready"></noscript>

## Keyboard shortcuts

| Action | Mac | Windows and Linux |
|---|---|---|
| Bold | ⌘B | Ctrl+B |
| Italic | ⌘I | Ctrl+I |
| Strikethrough | ⌘⇧S | Ctrl+Shift+S |
| Inline code | ⌘⇧` | Ctrl+Shift+` |
| Link | ⌘K | Ctrl+K |

They do what the formatting bar's buttons do. Pressed on text that already has the format, a shortcut takes it off again.
