# file-tree connector rail — visual harness

Standalone WebKit harness for the editor file-tree's sibling connector rail. It links the **real** `apps/desktop/app/editor/{editor,file-tree}.css`
against a hand-built tree DOM that mirrors what `buildGroup()` emits — `role="group"`
wrappers carrying `--ft-rail-offset`, `.seg` rows with `.chev`/`.dot` icons at
increasing `--ft-offset` depths, a folder·home pair, and a nested expanded folder.

## Open it

Open `index.html` in any WebKit browser (Safari), or render headless:

```bash
npx playwright screenshot --browser webkit --full-page \
  playwright/fixtures/file-tree-connector-rail/index.html /tmp/rail.png
```

`webkit-render.png` is the checked-in reference render (WebKit = the engine
moss's WKWebView uses).

## What it verifies

- The rail sits at the **children's** icon column, **behind** their dots/arrows
  (masked by the icons' opaque background) — "connects without touching".
- The top-level rail starts **below** the breadcrumb hairline and never crosses
  into it.
- A group's rail stays **continuous** behind deeper-nested rows (see the `posts`
  rail passing behind `drafts`/`wip-*` down to `article-two.md`).
- A folder·home pair's children rail follows the shifted column.

This is a static mirror of the DOM, not the live app — the tokens are
representative light-theme values and `--ft-tl` is shrunk for compactness. For
the live check, run `TAURI_DEV_FEATURES=mcp pnpm run dev` and open the editor.
