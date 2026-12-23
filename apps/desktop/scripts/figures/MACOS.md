# Authoring figures on macOS

The pipeline is proven end to end on Linux with the one composition Linux has
(chrome + site, editor closed — see `sample/`). The figure the docs actually
want — **editor beside preview, one moss window** — only composes on macOS,
so this is the runbook for a Mac session. It is written to be handed to an
agent: every step has a check, and every known platform difference is flagged
where it bites.

## 0. One-time setup

```sh
pnpm install
pnpm exec playwright install webkit
pnpm add -Dw rrweb           # or: export RRWEB_DIST=<dir with rrweb.umd.min.cjs>
```

## 1. Start the stack

```sh
./scripts/moss-claude.sh /path/to/william-blake
# ^ prints a state file path; note mcp_port + preview_port from it
node scripts/figures/collector.mjs 9777 /tmp/moss-figures.jsonl &
```

The collector is still required on macOS — it hosts the rrweb bundle (266 KB is
too much to eval over the bridge socket). What macOS *adds* is that
`execute_js` returns values, so ad-hoc probes print inline instead of
round-tripping the collector.

**Check:** `node scripts/bridge-drive.cjs raw '{"command":"list_windows","args":{}}'`

## 2. Verify the window model — DO NOT SKIP

The scene recipes encode facts probed on Linux. Each one must be
re-checked on macOS before the first capture, because every one of them is
plausibly platform-dependent:

| Linux fact | how to check on macOS |
|---|---|
| Webview labels are `action-panel`, `preview`, `launcher`; the SHELL is labelled `preview`; there is no `main` | `list_windows` above |
| The site lives in a cross-origin iframe `#moss-preview-iframe` inside the shell | probe below: `iframe` rect non-null |
| Editor open collapses the shell to width×1 (side-by-side does not exist) | probe below with editor open — on macOS expect a REAL divider: shell stays full-size, `--action-panel-width` > 0, `previewContainer`/`iframe` rects shrink to the right portion |
| Editor media URLs are `moss-source://localhost/...` | on macOS expect `asset://localhost/...` — the recipes' rewrite matches both |

Probe (macOS: the result prints inline — `data` is NOT null there):

```sh
node scripts/bridge-drive.cjs execute_js '(function(){
  function r(s){var e=document.querySelector(s);if(!e)return null;var b=e.getBoundingClientRect();
    return {x:Math.round(b.x),y:Math.round(b.y),w:Math.round(b.width),h:Math.round(b.height)};}
  return JSON.stringify({inner:{w:innerWidth,h:innerHeight},
    apw:getComputedStyle(document.documentElement).getPropertyValue("--action-panel-width"),
    titlebar:r("#moss-titlebar"),panel:r("#moss-panel"),divider:r("#moss-webview-divider"),
    container:r("#moss-preview-container"),iframe:r("#moss-preview-iframe")});
})()' preview
```

Run it twice: once editor-closed, once after opening a file in the editor
(right-click a file → open, or `open_editor` via the bridge). The second run is
the geometry the docs figure needs.

## 3. Smoke-test with the known-good scene

Before authoring anything new, reproduce the Linux result:

```sh
export MOSS_PREVIEW_PORT=<preview_port from step 1>
node scripts/figures/capture-scene.mjs scripts/figures/scenes/wb-site-in-app.mjs
node scripts/figures/build-figure.mjs wb-site-in-app \
  --scene scripts/figures/out/wb-site-in-app.scene.json \
  --scale 0.55 --caption "The published site, inside moss."
cp -r /path/to/william-blake/.moss/build/staging/{assets,_moss} scripts/figures/out/
node scripts/figures/verify-scene.mjs scripts/figures/out/wb-site-in-app.scene.json \
  scripts/figures/out/figure-wb-site-in-app.html --shot scripts/figures/out/verify.png
open scripts/figures/out/figure-wb-site-in-app.html
```

`verify.html` (written next to `verify.png`) shows the figure beside the app's
own native screenshot — on macOS `capture_native_screenshot` actually works, so
this comparison is real for the first time. Eyeball it.

## 4. Author the docs figure: editor + preview in one window

Copy `scenes/wb-site-in-app.mjs` to `scenes/wb-editor-and-preview.mjs` and make
these changes:

1. **Open the editor before the beats**, either in a setup beat or by hand
   before the run:
   `invoke('open_editor', {sourcePath: '<abs path>.md', isRoot:false, dirPath:null, dirName:null}, 'action-panel')`
2. **Add the editor overlay** (a webview pane, recorded over the bridge):
   ```js
   overlays: [
     { pane: 'editor', window: 'action-panel', label: 'editor',
       hide: [['.insert-bar', 'block toolbar is a separate lesson']] },
     { pane: 'site', url: site('/'), ready: 'body', placeAt: 'iframe', label: 'published site' },
   ],
   ```
   `placeOverlays` will position the editor from its own screen origin, or from
   the shell's `--action-panel-width` inset if per-webview origins are equal —
   both paths are unit-tested; whichever fires is recorded in the scene JSON
   (`source:` field). If it throws, the geometry probe output from step 2 is
   what to read first.
3. **Beats drive both sides of the story**: `open_editor` a deeper file, then
   `goto()` the page it publishes. The editor pane, shell URL readout and site
   pane all move on one clock — that synchronisation is structural, not luck.
4. The editor's media rewrite (`asset://` family → `./assets/<slug>/`) is
   already in the old recipe `recipes/wb-editor-structure.mjs` — copy the
   `rewrite` chain from there and keep the site-origin swap from the scene.

Then the same build → verify → eyeball loop as step 3.

## 5. What "done" looks like

- `verify-scene` green, and `verify.html` matches the native screenshot to the
  eye (glass blur will differ — rrweb cannot replay `backdrop-filter` across
  layers; translucency without blur is the accepted gap).
- Both themes: open the figure with the OS in light and dark mode.
- `prefers-reduced-motion`: figure holds its final state instead of looping.
- Stills refreshed: `node scripts/figures/preview-figure.mjs out/figure-<name>.html sample/<name> --jpeg`
- The figure + its `assets/`/`_moss/` sidecars drop next to the docs markdown
  (`site/Get Started/`) and embed via the `.html` passthrough. Budget ~180 KB
  gzipped for the figure itself.

## Known platform differences, in one place

- **Strings**: `t('tree.reveal')` says "Reveal in Finder" only on macOS, and other strings take `@mac` / `@win` variants too; the Services menu is "Preview Website". Linux-recorded figures ship wrong words, which is why the docs figures are authored on the Mac.
- **Fonts**: `-apple-system` → SF on macOS. The Linux stills in `sample/` are
  DejaVu-flavoured; expect the Mac output to look better, not different in
  layout.
- **Asset protocol**: `asset://localhost` (macOS) vs `moss-source://localhost`
  (Linux). Recipes match the family.
- **`execute_js` return values**: macOS yes, Linux no. Nothing in the pipeline
  depends on them, but probes are nicer.
- **`capture_native_screenshot`**: works on macOS (WebviewWindow); on Linux all
  moss surfaces are standalone Webviews and it refuses.
