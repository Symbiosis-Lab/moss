---
title: Media and files
url: media
uid: bac82b8f
order: 10
description: "Pictures, video, audio, notebooks and web apps on your pages."
translationKey: docs-media
builds_on: ["[[Links and embeds]]"]
cover: false
---

Keep pictures, films, songs and scans anywhere in your folder, and place them on your pages. To reuse a passage rather than a file, see [[Transclusion]].

## Place a file

In moss
: \+ in the margin of an empty line › Picture or file

You can also drag a file onto the page or paste a picture. moss copies it into your folder. PDFs, 3D models, notebooks and web pages have to be dragged in.

- **Pictures** are published in a lighter format, and your originals stay as they are. Readers can open one with a caption or a description full screen.
- **Video** is published in several sizes, for fast and slow connections. If moss offers **Download FFmpeg**, accept it: without it, a video is published at full size. For YouTube and Vimeo, see [[Links and embeds]].
- **Audio, PDFs and 3D models** get a player or a viewer.
- **Notebooks** (Jupyter) run in the reader's browser.
- **Web pages**, such as a small app, run in a frame on the page.

## Size and crop

Drag the bottom right corner of a picture in the editor to resize it. Double-click the corner to reset it.

In moss
: Right-click the picture in the preview › Set focus point

A grid or a hero can crop a picture to fit. A dot appears on the picture in the editor: drag it to the part that should stay in view.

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

The picture shown when a link to your site is shared. Name it `cover.jpg` or `cover.png` and put it in your site's top folder, next to the home page. A folder can have its own `cover.jpg` for the pages inside it.

For one page, set its **Cover**, or write `cover: photo.jpg` in its [[Page properties|properties]].

Use a landscape picture, 1200 × 630, JPG or PNG. It doesn't show on the page.

## On the way

<!-- row:visual-editing -->
<ul class="providers">
<li data-state="building"><span class="mark" aria-hidden="true">V</span><span>Visual editing</span><span class="state">Being built</span></li>
</ul>
<!-- /row -->

Details: [[Writing syntax]]
