---
title: Media and files
url: media
uid: bac82b8f
order: 10
description: "Pictures, video, audio, notebooks and web apps on your pages."
translationKey: docs-media
builds_on: ["[[Links and embeds]]"]
goes_on_to: ["[[Page blocks]]"]
---

Keep pictures, films, songs and scans anywhere in your folder, and place them on your pages.

## Place a file

In moss
: + in the margin of an empty line › Picture or file

Or drag a file onto the page, or paste a picture: moss copies it into your folder.[^drag]

- **Pictures** are published in a lighter format, and your originals stay as they are. Readers can open them full screen.[^full]
- **Video** is published in several sizes, for fast and slow connections.[^video] For YouTube and Vimeo, see [[Links and embeds]].
- **Audio, PDFs and 3D models** get a player or a viewer.
- **Notebooks** (Jupyter) run in the reader's browser.[^notebook]
- **Web pages**, such as a small app, run in a frame on the page.

## Size and crop

Drag the bottom right corner of a picture in the editor to resize it. Double-click the corner to reset it.

In moss
: Right-click the picture in the preview › Set focus point

A grid or a hero can crop a picture to fit.[^crop] A dot appears on the picture in the editor: drag it to the part that should stay in view.

## Captions and descriptions

In moss
: Right-click the picture in the preview › Edit description

The cursor goes to the picture's words in the editor. What you write shows under the picture, and a screen reader reads it out.[^hero] It skips a picture with no words.

- **A description only**: end the words with `|`, as in `![Two dancers on a pink stage|](dancers.jpg)`.
- **Both, in different words**: write the description there, and the caption in italics on the next line.

## Cover

In moss
: + after the chips above a page › Cover

The cover is the picture or video that stands for the page in lists. A folder's home page also shows it beside its title. With no cover, lists use the page's first picture.

[^drag]: 3D models, notebooks and web pages aren't offered under **Picture or file**. Drag them in.
[^video]: moss makes them with FFmpeg, a free program. If your computer doesn't have it, moss offers **Download FFmpeg**; until then a video is published at full size.
[^notebook]: The first time is slow: the reader's browser downloads Python, from jsDelivr's servers.
[^full]: Only pictures with a caption or a description open.
[^crop]: **Set focus point** is only in the menu there.
[^hero]: For a hero, write `alt="…"` for the description or `caption="…"` inside the braces on its first line.

Details: [[Writing syntax]]
