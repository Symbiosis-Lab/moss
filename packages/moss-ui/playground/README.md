# Browser playground

This folder builds the browser host for the moss editor and preview. The standalone window opens a starter folder, stores edits in browser storage and offers a folder download. An embedding page can request a disposable sample with `?sample=1&lang=en`, `zh-hans` or `zh-hant`. The host has no scene, pointer or playback controls. The embedding page owns interaction and can use [the documentation player](../../../site/home/ui/demo/) as a reference.

For a disposable folder that opens with the editor closed, embed `?sample=folder&lang=en`. Its pages come from `folder.json`, which the build copies into `dist/`. Each language maps relative Markdown file paths to their contents and must include `index.md`. Each embedded window holds its own build in memory. Its preview stays available across worker restarts and disappears when the window closes.

```json
{
  "en": {
    "index.md": "# Garden",
    "Notes.md": "# Notes"
  }
}
```

## Build and check

Install the repository workspace dependencies first. The unit tests run with the rest of moss-ui's (`pnpm test` in `packages/moss-ui`). In this folder, run the following with Node, Bash and Brotli available. The isolated npm manifest keeps the WASI runtime out of normal UI builds.

```sh
npm ci
MOSS_WASM=/absolute/path/to/moss-cli.wasm npm run build
node server.mjs 8080
```

The engine input is a threaded WASI build of moss-cli with support for external packs. Set `MOSS_SRC` to the matching source checkout if it differs from this one. The build verifies each pack against its source digest. The editor comes from `site/home/ui/app-editor.html`, built by `node packages/moss-ui/scripts/build-demo.mjs` at the repository root. The window uses the same shell and divider as the desktop app.

Open [the local playground](http://localhost:8080/docs/playground/). Serve the files in `dist/` together at a directory URL on HTTPS or localhost. Serve the Brotli siblings to clients that accept them. The service worker must have scope over that directory. It supplies isolation headers after one reload for a standalone visit. In a frame the parent must already be cross-origin isolated and allow the same-origin frame to use isolation. Register the playground worker before inserting the frame.

Only use trusted samples on the host origin. Arbitrary author scripts require a separate preview origin.

## Check an installed playground

The window can be newer than the engine beside it. From the repository root, this opens the installed folder in Chromium and WebKit, edits a page and waits for the edit in the rebuilt preview:

```sh
node packages/moss-ui/playground/check-installed.mjs site/docs/playground
```
