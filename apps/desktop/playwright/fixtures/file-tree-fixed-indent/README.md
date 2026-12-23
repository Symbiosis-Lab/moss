# file-tree layout harness — subgrid (current) vs fixed-indent (proposed)

A/B harness comparing the editor file-tree's **current** layout (CSS Grid
`subgrid` shared between a breadcrumb strip and a scrolling tree body) against
the **proposed** fixed-indent model (`indent = depth × W`, decoupled
breadcrumb). It renders both with the real `file-tree.css`, then measures the
two invariants that have regressed repeatedly:

1. **Spine alignment** — breadcrumb-seg[d] chevron x must equal tree-row[d]
   chevron x.
2. **Full-bleed hairline** — the breadcrumb-bottom border must reach both
   panel edges.

## Why this exists — the WebKit discriminator

The alignment bug **only reproduces in WebKit** (Tauri's WKWebView), and **only
once `.nav-body` overflows and shows a vertical scrollbar**. Subgrid on an
element that is *also* an `overflow:auto` scroll container is a known-fragile
case (csswg-drafts #6350; gridbugs #12/#55); WebKit collapses the scrolling
subgrid's column tracks to the depth-0 origin while the non-scrolling
breadcrumb strip keeps correct tracks — so the tree shears left by one indent.

This is why the bug is easy to miss: **every Chromium-based tool
(Playwright MCP, DevTools) renders it correctly.** You must test in WebkKit.

`measure.mjs` runs the page in **both Chromium and WebKit** and prints the
measured deltas, so the discriminator is built into the harness.

## Running

```bash
# from apps/desktop
python3 -m http.server 8767 &
node playwright/fixtures/file-tree-fixed-indent/measure.mjs   # prints both engines
# screenshots: shot-chromium.png / shot-webkit.png (gitignored)
```

Expected result (body scrolling):

| Engine | Model | depth-1 Δ | hairline reaches edge |
|---|---|---|---|
| Chromium | subgrid (before) | 0px | no |
| WebKit | subgrid (before) | **~41px (broken)** | no |
| Chromium | fixed-indent (after) | 0px | yes |
| WebKit | fixed-indent (after) | **0px (fixed)** | yes |

## Faithfulness notes

- BEFORE panel (`index.html` + `mock.js`, using `computeGridTemplate`/`SEG`/`--bc-floor-*`)
  is a **frozen historical bug reproduction** of the old subgrid model.
  Do NOT re-sync it to current `editor.css`/`file-tree.css` — those files have moved to the
  fixed-indent model. The live CSS is exercised by `live-css.html` (the real AFTER guard).
- Models layout only — no Tauri data, no interaction, no vline connectors.
- The scene is pine-garden with Seeds expanded,
  padded with extra siblings so the body overflows (the trigger state).
