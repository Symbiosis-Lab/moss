---
title: Media and files
url: media
uid: bac82b8f
order: 2
description: "Pictures, video, audio, notebooks and web apps on your pages."
translationKey: docs-media
builds_on: ["[[Links and embeds]]"]
cover: false
---

Readers can play a film, open a PDF or run a notebook on the page. Drag pictures, videos, audio files, notebooks or web pages into the editor. moss copies them into your folder.

## Place a file

In moss
: \+ in the margin of an empty line › Picture or file

You can also paste a picture. For PDFs, 3D models, notebooks and web pages, drag the file in.

- **Pictures** are published in a lighter format, and your originals stay as they are. Readers can open one with a caption or a description full screen. iPhone (HEIC) photos work too; moss converts them on a Mac.
- **Video** is published in several sizes, for fast and slow connections. If moss offers **Download FFmpeg**, accept it: without it, a video is published at full size. For YouTube and Vimeo, see [[Links and embeds]].
- **Audio, PDFs and 3D models** get a player or a viewer.
- **Notebooks** (Jupyter) run in the reader's browser.
- **Web pages**, such as a small app, run in a frame on the page.

## Size and crop

In the editor, click the small picture in the margin. In the window that opens, drag the bottom right corner to resize the picture. Double-click the corner to reset it.

In moss
: Right-click the picture in the preview › Frame picture

A grid or hero may crop a picture. In the window that opens, drag across the part you want to keep in view.

## Captions and descriptions

In moss
: Right-click the picture in the preview › Edit description

The cursor goes to the picture's words in the editor. What you write shows under the picture, and a screen reader reads it out. It skips a picture with no words.

- **A description only**: end the words with `|`, as in `![Two dancers on a pink stage|](dancers.jpg)`.
- **Both, in different words**: do the same, and write the caption in italics on the next line.

## Cover

In moss
: \+ after the chips above a page › Cover

The cover is the picture or video that stands for the page in lists and link previews. A folder's home page also shows it beside its title. With no cover, lists use the page's first picture.

## Link preview picture

To choose the picture people see when they share your site, put `cover.jpg` or `cover.png` beside your home page. A folder can have its own `cover.jpg` for the pages inside it.

For one page, set its **Cover**, or write `cover: photo.jpg` in its [[The editor#Title and settings|properties]].

Use a landscape picture, 1200 × 630, JPG or PNG. It doesn't show on the page.

[[Transclusion|Reuse a passage]] · [[Writing syntax]]
