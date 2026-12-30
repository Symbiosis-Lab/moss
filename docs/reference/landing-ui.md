# The moss interface in the site

These files are real moss interface, not drawings of it. Reuse them before drawing a substitute interface. `app-editor.html` is built from `packages/moss-ui`, so never edit it by hand. `shell.html` is a capture of the desktop app from September 2026, and nothing in this repository builds it again.

| File | What it is | Who uses it |
|---|---|---|
| `app-editor.html` | The editor of `packages/moss-ui`, the one the app and the browser show, on a folder in memory (`packages/moss-ui/src/demo/`). `?lang=` picks its language and project: `en` William Blake, `de` the same with its first page in German, `zh-hant` and `zh-hans` 朱耷. `?file=` opens another page of the project, with no comments on it, and `?measure=` narrows the text column in pixels. `window.__editor` types into it at a person's pace (`src/demo/typist.ts`). | The landing page, the documentation demo (`demo/`) and the two fallback stills below |
| `shell.html` | The preview and publish shell | The landing page |
| `mark.svg` | The moss mark the shell draws | `shell.html` only |
| `demo/` | `<moss-editor-demo>` and `<moss-demo-marker>`: the one editor a documentation page shows, and the markers that hand it a scene | Documentation pages with a `#scene=` link; see [docs-demo.md](docs-demo.md) |
| `site/assets/guides/editor-ui-source.png`, `choose-page-source.png` | Stills of `app-editor.html`, shown where JavaScript is off | Meet the editor, in all three languages |

`site/home/ui/capture-manifest.json` records where each came from: `app_editor_source` the last commit that changed the editor in `app-editor.html`, `harvest_commit` and `captured_on` the app's commit and the day of the landing pair.

## Refresh the docs' editor

```bash
npm run docs:demo
```

It builds `app-editor.html` and writes its commit into the manifest, retakes the two stills with `scripts/capture-editor-guide-assets.mjs`, and runs the scene checks that need no browser. Look at the stills before committing them. `node scripts/check-demo-fresh.mjs` says whether a refresh is due.

Then prove the pages a reader gets, against a real build:

```bash
target/debug/moss-cli build site
node scripts/check-docs-demo.mjs http://127.0.0.1:PORT/   # every scene plays, in both engines
node scripts/check-docs-window.mjs http://127.0.0.1:PORT/          # the window on How moss works (ARTICLE=editor: The editor)
node scripts/check-docs-window-controls.mjs http://127.0.0.1:PORT/ # a reader using the window
node scripts/check-docs-links.mjs http://127.0.0.1:PORT/           # the window on Links and embeds
node scripts/check-docs-media.mjs                          # every image, video and demo in the docs' guide sections
```

`check-docs-demo.mjs` needs the build served (`moss-cli build site --serve` prints the address); `check-docs-media.mjs` serves the build itself when given no address. Both load Playwright from `PLAYWRIGHT_MODULE` when it is not installed here.

When a refresh breaks a scene, the app renamed or moved something a scene clicks. The fix is one line in `demo/surfaces/editor.js`, which is the only file that knows the framed document's selectors; the scenes, the stills and the checks all resolve targets through it.

## What these are not

- `shell.html` and `app-editor.html` run against mock data. Neither is proof of filesystem, version-control, publishing or operating-system behavior.
- Interface text in them is the app's own; the landing page supplies its Chinese content separately.
- What the landing page adds to `shell.html` lives in `site/home/landing-shell.js`, which leans on the shell's `window.__shell` and on the app's publish receipt styles; `check-landing-desktop-pace` fails if either changes under it.
- When the app and a capture disagree, the app is right: refresh it, or use text.
