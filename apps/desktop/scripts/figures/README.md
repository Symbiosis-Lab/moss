# Docs figures

Regenerable product figures for the onboarding docs, in place of hand-recorded
GIFs.

A **figure** is one self-contained `figure-<name>.html`: the rrweb replayer and
a recorded DOM event stream, inlined. No build step, no framework. It drops next
to the docs markdown and embeds through moss's `.html` passthrough (see
`site/Get Started/Reference files & media.md`).

Why a DOM recording and not a video:

- **Real chrome, not a mockup.** It is moss's own DOM and stylesheets, so it
  cannot drift from the product the way a hand-drawn lookalike does.
- **Text is text.** Selectable, searchable, translatable, and legible at any
  zoom. No 4× GIF for a retina screen.
- **One figure, both themes.** The stylesheets come along, so the figure follows
  the reader's `prefers-color-scheme` instead of shipping a light and a dark GIF.
- **Small.** The William Blake structure figure is ~180 KB gzipped, versus
  multi-megabyte screen captures.
- **Regenerable.** The recipe is checked in. When the UI changes, re-run it.

It honours `prefers-reduced-motion`: readers who ask for less motion get the
final state, held, with no loop.

## moss is not one document

This is the fact the whole pipeline is shaped around.

A moss window is a **shell webview**, a **cross-origin iframe** inside it, and
a **native child webview** over it (`list_windows` is
the authority):

| bridge label | document | holds |
|---|---|---|
| `preview` | `apps/desktop/app/index.html` — **the shell** | the chrome: `#moss-titlebar`, `#moss-panel` (control panel), `#moss-webview-divider` — and `#moss-preview-iframe`, a CROSS-ORIGIN iframe showing the built site |
| `action-panel` | `apps/desktop/app/editor/editor.html` | the editor, a native child webview tiled over the shell (`window.add_child`, `crates/moss-desktop/src/editor/panel.rs`) |
| `launcher` | `launcher.html` | hidden once a folder is open |

There is no webview labelled `main`, and the label `preview` names the shell,
not the site — the site lives in the iframe. rrweb records one document and
cannot cross either boundary: **recording the editor gives you an editor
floating in a void**, and recording the shell gives you chrome around an empty
iframe. A scene therefore records the shell over the bridge, the site
out-of-process (Playwright on the same preview server, viewport-matched to the
iframe's rect), and the editor over the bridge — all in one run, on one clock.

Fragments arranged in a flex row would be a hand-built lookalike of moss. A
**scene** records every layer in one run and places each
one at the rect the shell itself reports, so the layout is moss's.

**Platform limit:** on Linux the editor-open composition does not exist —
opening the editor collapses the shell to width×1 and the editor takes the
whole window. Chrome+site scenes work here; editor+preview scenes are authored
on macOS. Runbook: [MACOS.md](MACOS.md).

## Layout

```
scripts/figures/
  lib/figure.mjs      curation, geometry, rewrites, and the HTML emitters
  capture-scene.mjs   record ALL of moss's webviews in one run, on one clock  ← start here
  capture-app.mjs     record a single webview (one document, no chrome)
  capture-web.mjs     record anything served over HTTP (the built site)
  collector.mjs       return channel + rrweb host for the app captures (see "Linux")
  build-figure.mjs    turn captures into a figure (--scene, or side-by-side panes)
  verify-scene.mjs    gate a scene on "does this look like moss"
  preview-figure.mjs  screenshot a built figure, and fail on broken images
  scenes/             whole-window figures: what to drive, in what order
  MACOS.md            runbook for authoring the editor+preview figures on a Mac
  recipes/            single-webview captures
  sample/             checked-in stills of the current output, for review
  out/                generated — gitignored
```

## Prerequisites

```sh
pnpm add -Dw rrweb                     # at the moss repo root; or set RRWEB_DIST
pnpm exec playwright install webkit    # capture-web and preview-figure
```

rrweb is deliberately **not** in `package.json`: figures get regenerated when the
UI changes, not on every build, and there is no reason to put it in everyone's
install. If you would rather not add it at all, point `RRWEB_DIST` at an
unpacked `rrweb` tarball:

```sh
export RRWEB_DIST=/path/to/rrweb/dist   # must contain rrweb.umd.min.cjs
```

A git worktree shares the main checkout's `node_modules`, so `pnpm add` from
inside one wants to relocate the virtual store and refuses. Install from the main
checkout, or use `RRWEB_DIST`.

WebKit is deliberate: it is the engine closest to the macOS webview moss ships.

## Running it

### A whole moss window — `capture-scene.mjs`

The normal case. One run records the shell and both child webviews.

```sh
./scripts/moss-claude.sh /path/to/william-blake
node scripts/figures/collector.mjs 9777 /tmp/moss-figures.jsonl &
MOSS_PREVIEW_PORT=<port> node scripts/figures/capture-scene.mjs scripts/figures/scenes/wb-site-in-app.mjs

node scripts/figures/build-figure.mjs wb-site-in-app --scene out/wb-site-in-app.scene.json \
  --scale 0.55 --caption "The published site, inside moss."
node scripts/figures/verify-scene.mjs out/wb-site-in-app.scene.json \
  out/figure-wb-site-in-app.html --shot out/verify.png
```

Scenes drive the app with its own Tauri commands (`open_editor`) rather than DOM
clicks — fewer selectors to rot, and closer to what the app actually does.

**One run is also what keeps the panes in sync.** Streams captured in separate
runs have nothing tying their timelines together, and they drift:
the editor pane can end up pages behind the site pane. Here every recorder is
armed together and flushed inside a single beat loop, so they share a wall clock
by construction — and `compressIdleShared` decides idle on the *merged* timeline
so curation cannot pull them apart again.

The single-webview scripts below remain for figures that really are one
document, or one thing shown beside another.

### The published site alone — `capture-web.mjs`

The preview server is a plain HTTP server serving a plain website. Playwright
drives it directly; no bridge involved.

```sh
./scripts/moss-claude.sh /path/to/william-blake      # prints a state JSON path
MOSS_PREVIEW_PORT=<preview_port> \
  node scripts/figures/capture-web.mjs scripts/figures/recipes/wb-site-structure.mjs
```

### One webview alone — `capture-app.mjs`

Drives the live app through `tauri-plugin-mcp-bridge` and records a single
webview. Use it for a figure that is genuinely about one document; it cannot
produce a moss window, for the reason at the top of this file.

```sh
./scripts/moss-claude.sh /path/to/william-blake
node scripts/figures/collector.mjs 9777 /tmp/moss-figures.jsonl &
node scripts/figures/capture-app.mjs scripts/figures/recipes/wb-editor-structure.mjs
```

Recipes drive the app with its own Tauri commands (`open_editor`) rather than
DOM clicks — fewer selectors to rot, and it is closer to what the app actually
does.

### Compose

```sh
node scripts/figures/build-figure.mjs wb-structure \
  --caption "Your folder structure is your site." \
  'out/wb-editor-structure.events.json:editor:0.42@1440x920' \
  'out/wb-site-structure.events.json:published site:0.62'
```

Pane spec is `path[:label][:scale][@WxH+X+Y]`. The geometry crops in **recorded**
pixels: an app window is sized for working in, not for a figure, so a short
document otherwise leaves half the pane empty.

### Check it

```sh
node scripts/figures/verify-scene.mjs out/<name>.scene.json out/figure-<name>.html --shot out/verify.png
node scripts/figures/preview-figure.mjs out/figure-<name>.html
```

`preview-figure` screenshots the figure along its loop and fails on a replayer
error or an image that resolved to nothing. That is necessary and nowhere near
sufficient: a figure with no chrome and the wrong layout passes it. **A gate that asks the wrong question is worse than no gate**, because
it reads as approval.

So `verify-scene` asks:

1. moss's chrome ids are really present in the stage recording;
2. every overlay was placed from a named geometry source, not a guess;
3. overlays sit inside the window and do not overlap (tiled webviews must not);
4. every layer rendered something.

With `--shot` it also writes the figure and the app's own
`capture_native_screenshot` into one HTML page, side by side — because the last
question, "does this look right", is still a human's.

## Assets

Recorded streams keep image URLs rather than base64-inlining them —
`inlineImages: true` took one William Blake figure from ~400 KB to 7 MB. So a
figure needs its media alongside it:

```sh
cp -r <built-site>/assets <built-site>/_moss scripts/figures/out/
```

Recipes rewrite their capture-time URLs to match (`lib/figure.mjs`,
`applyRewrites`):

- **site pane** — `rewriteOrigin`, a plain prefix swap off the throwaway
  localhost port.
- **editor pane** — a `rewrite` function, because the editor's custom Tauri
  protocol addresses source folders (`Songs of Experience`) while the built site
  addresses slugs (`songs-of-experience`). Not a prefix swap.

A `rewrite` that matches nothing throws, on the same reasoning as the
hide-selector guard: a silent no-op ships broken images that nobody notices
until it is published.

### One file instead

`build-figure.mjs --standalone` folds the media in as data URIs, preferring the
smallest responsive variant on disk and dropping `srcset`. The result travels
alone — nothing to copy, forget, or half-deploy.

Whether that is a good trade depends entirely on the fodder. Measured on the
William Blake structure figure: 1.1 MB external → **12.5 MB** standalone,
because the site's home page grids 56 illuminated plates and every one of them
is in the recording. Use `--standalone` for figures whose panes are mostly
chrome; keep assets external for anything showing a media-heavy page, or scope
the recipe so the heavy page is not in it.

## Writing a recipe

Four levers, in the order to reach for them:

1. **Fodder** — pick content that is already clean. Every figure here uses the
   William Blake site, the same fixture as the landing-page recordings.
2. **Dress** — `hide: [[selector, why]]` blanks chrome *before* recording, so it
   never enters the snapshot and the layout reflows instead of leaving a hole.
   The `why` is required by convention: a hidden element is an editorial claim
   that it is not this figure's subject.
3. **Focus** — `@WxH+X+Y` at compose time, and `viewport` at capture time.
4. **Curate** — `maxGapMs` squeezes dead air out of the timeline without
   touching event content. Driving an app leaves pauses that read as a stall.

What this is *not*: grey-box wireframing. A figure shows the real UI, simplified
by omission, never by redrawing.

`mustFit: [selector]` fails the capture if an element runs past the viewport or
clips its own content inside a scroll box. Both are invisible to a naive
viewport check, and both quietly cost the figure its payload.

## Composition

A scene composes, but it composes with **moss's** geometry, not ours.
`placeOverlays` (`lib/figure.mjs`) puts each child webview where the compositor
had it, preferring each webview's own screen origin and falling back to the
shell's `#moss-preview-container` rect and `--action-panel-width` inset. It
records which source it used per pane, and throws rather than guess — a figure
that is almost-but-not-quite the app's layout is worse than one that fails to
build.

The older side-by-side mode (pane specs instead of `--scene`) is still there and
still right for a figure that really is two separate things shown together. It is
not right for one app window, which is what it was first misused for.

## Authoring on macOS

**Figures for the docs should be recorded on macOS.** Three independent reasons:

1. **The app ships strings that differ by platform.** `t('tree.reveal')` says "Reveal in Finder" on macOS and "Show in folder" elsewhere, and moss-ui's other `@mac` / `@win` string variants differ the same way; the Services menu item is "Preview Website" (`crates/moss-desktop/Info.plist`). A Linux-recorded figure ships the wrong words.
2. **System font and palette.** `-apple-system` resolves to SF on macOS and to
   whatever the box has on Linux. Typography in the figure is the product's
   typography — it should be the one users see.
3. **Iteration is roughly twice as fast.** The bridge's `execute_js` returns
   values on macOS but not on Linux (see `collector.mjs`), so state can be read
   back inline instead of round-tripping the push collector.

Everything else is identical: same scripts, same recipes, same commands. On
macOS the collector is still required by `capture-app.mjs` as the rrweb host
(266 KB is too much to eval over the socket) — keep running it.

Also check on macOS: the editor's custom asset protocol is spelled
`asset://localhost/...` there and gets an app-specific prefix on Linux. The
editor recipe's `rewrite` matches the family, not one spelling, but if it throws
"matched nothing", that is the first thing to look at.

## Linux notes

Works end to end, which is how the current output was produced. Two things to
know:

- **`execute_js` cannot return a value.** The non-macOS path in
  `tauri-plugin-mcp-bridge` falls back to `webview.eval` and hardcodes
  `data: null`. Hence the push collector: injected code POSTs its events out
  rather than being read back.
- **Headless needs an X server.** `Xvfb :77 -screen 0 1600x1200x24` and
  `DISPLAY=:77`. Start it with `setsid ... & disown` and verify it is up before
  launching the app — a `pgrep` guard can match its own command line and
  silently skip the start.
