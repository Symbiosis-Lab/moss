---
title: Media and files
url: media
uid: bac82b8f
weight: 10
description: "Pictures, video, audio, notebooks and web apps, served from your own site."
translationKey: docs-media
builds_on: ["[[Links and embeds]]"]
goes_on_to: ["[[Page blocks]]"]
---

Drawings, films, songs, scans, notebooks: drop them in the folder, anywhere, and place them on a page with `![](photo.jpg)` or `![[photo.jpg]]` ([[Links and embeds#Embed a file]]). moss gets each one ready for the web and leaves your originals alone.

## Pictures

moss reads `.jpg`, `.jpeg`, `.png`, `.gif`, `.svg`, `.webp` and `.avif`. Each picture is published with a `.webp` copy, its size, and a blurred placeholder, so the page doesn't jump while it loads.

A reader can click a picture, or press Enter on it, to see it full screen, and step through the page's pictures with the arrow keys. That works for any picture with words: a caption or alt text (below). A picture with neither, a picture inside a link, and anything inside `:::{.no-viewer}` stays plain.

Give two files the same name with different endings (`photo.jpg` and `photo.png`) and the build stops and names both, because both would be published as `photo.webp`. Rename one.

## Size and crop

Words after a `|` set how a picture sits in its space:

```markdown
![[photo.jpg|400]]
![[panorama.jpg|contain center]]
![[harbour.jpg|page]]
```

| After the `\|` | What it does |
|---|---|
| `400`, `100%`, `200x150` | Width in pixels or percent; `WxH` sets both. `px` and `vh` work too |
| `body`, `wide`, `page`, `screen` | Lays the picture out at that width, and fetches a larger copy for it; the picture needs its own paragraph |
| `cover`, `contain`, `fill`, `none`, `scale-down` | How it fills its space: `cover` crops (the default), `contain` shows it whole |
| `center`, `top`, `left`, `top-left` and the like | Which part stays in view when it is cropped |
| `focus:20%,62%` | The exact point that stays in view, from the top left |

Each `|` holds one of these: moss reads it as a size, then a crop, then a caption. So `![[photo.jpg|cover top]]` crops, and a size and a crop each take a `|` of their own.

## Captions

A picture on a line of its own, with words, gets a caption:

| You write | Caption | Read aloud as |
|---|---|---|
| `![Morning light, Yangshuo](light.jpg)` | the words | the caption, once |
| `![[light.jpg\|Morning light, Yangshuo]]` | the words | the caption, once |
| `![Two dancers on a pink stage](dancers.jpg)` then `*Photo: Lin*` on the next line | the italic line | the words in brackets |
| `![Two dancers on a pink stage\|](dancers.jpg)` | none | the words in brackets |

The third form is for a credit or a title, when the picture also needs a description. The fourth, with a bare `|` at the end, describes the picture without a caption.

A picture with no words at all is read as decoration, and the build notes it; the note doesn't fail a `--strict` build. A picture that really is decoration, such as a texture, belongs in the theme. A picture inside a link with its own words needs none. For a caption with richer markup, write the `<figure>` yourself. To turn captions off for the whole site, set `implicit_figure = false` under `[site]` in `.moss/config.toml`.

## Video

Drop in a `.mov`, `.mp4`, `.webm`, `.mkv`, `.avi` or `.m4v` and place it like a picture: `![](clip.mov)`. moss makes a web copy in the background, at several sizes so it streams at the speed of each reader's connection, with a still for before it plays. The preview opens at once and the video fills in when it's ready.

- `![[clip.mp4|100%|The harbour at dusk]]`: a caption needs a width before it.
- `![[clip.mp4|loop|100%|The harbour at dusk]]`: `loop` makes a silent, looping clip.
- `![](https://www.youtube.com/watch?v=…)`: a YouTube, Vimeo or CodePen address gives its own player.

## Audio, PDFs and 3D models

An `.mp3` or other sound file gets a player, a PDF gets a viewer, and a `.glb` or `.gltf` model gets a viewer the reader can turn. Each is placed like a picture.

## Notebooks

A Jupyter notebook (`.ipynb`) runs in the reader's browser, with nothing to install and no server. Its runtime is about 20 MB for the reader to download.

## Web pages and apps

A `.html` file is published as it is: an animation, a small app, a page that needs its own markup. `![[folder-to-site.html]]` places it in the page in a 16:9 frame with its own styles and scripts running. A query passes through: `![[chart.html?series=a,b]]`.

Place it this way rather than with a hand-written `<iframe>`: moss keeps the address right wherever the site is published, and a translated copy at `zh-hant/assets/folder-to-site.html` is picked up by Traditional Chinese pages.

## Text from a document

With a plugin that reads PDFs or slides, `![[annual-report.pdf#text]]` puts the document's words into the page, where they can be searched and linked. [[Links and embeds#Text from a file]] has the details.

## Cover images

`cover:` names the picture that stands for a page in lists and cards ([[Page settings#Media]]). A video can be a cover too, as an `.mp4`, `.webm`, `.mov` or `.m4v`.
