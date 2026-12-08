#!/usr/bin/env node
/**
 * Build a self-contained, clickable prototype of the first-publish surface.
 *
 * Same ingredients as the render gate (`tests/render-gates/app/first-publish-visual.spec.ts`):
 * the REAL `renderPublishForm` bundled with esbuild plus the REAL stylesheets,
 * with the network seams stubbed by `harness/publish-form-harness.ts`. The only
 * addition is a control bar, so a human can drive the phases and watch the
 * morph instead of reading a still.
 *
 * Everything is inlined into ONE html file — no server needed to open it, and
 * nothing to break when it is copied off the box.
 *
 *   node scripts/publish-form-prototype.mjs            # -> target/visual/first-publish/prototype.html
 *   node scripts/publish-form-prototype.mjs --serve    # ...and serve it on :4310
 */

import { buildSync } from "esbuild";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUT_DIR = resolve(ROOT, "target/visual/first-publish");
const OUT = resolve(OUT_DIR, "prototype.html");
const PORT = Number(process.env.PORT || 4310);

// The gate strips @import and loads each sheet explicitly; same here, or the
// inlined style.css would try to fetch its siblings over file://.
const stripImports = (css) => css.replace(/@import\s+['"][^'"]*['"];/g, "");
const css = (p) => stripImports(readFileSync(resolve(ROOT, p), "utf8"));

const bundle = buildSync({
  entryPoints: [resolve(ROOT, "tests/render-gates/app/harness/publish-form-harness.ts")],
  bundle: true,
  format: "iife",
  platform: "browser",
  target: "safari15",
  write: false,
}).outputFiles[0].text;

/** Phase name -> how to reach it from a freshly mounted form. */
const STATES = [
  ["email", "h.setPhase('email')"],
  ["awaiting", "h.setPhase('awaiting')"],
  ["awaiting + advice", "await h.setPhase('awaiting'); h.form.showDisclosure(); h.form.expandDisclosure()"],
  ["expired", "h.showExpired()"],
  ["bounced", "h.showBounced()"],
  ["site", "h.setPhase('site')"],
  ["publishing", "await h.setPhase('site'); h.setPhase('publishing')"],
  ["live", "await h.setPhase('site'); h.setPhase('live')"],
];

const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>moss — first-publish surface</title>
<style>${css("node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css")}</style>
<style>${css("node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css")}</style>
<style>${css("node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css")}</style>
<style>${css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css")}</style>
<style>
  html, body { margin: 0; min-height: 100%; background: var(--moss-color-bg); }
  .proto-bar {
    position: fixed; inset: 0 0 auto 0; z-index: 9999;
    display: flex; flex-wrap: wrap; align-items: center; gap: 6px;
    padding: 10px 14px;
    font: 13px/1.4 system-ui, sans-serif;
    background: var(--moss-color-surface);
    border-bottom: 1px solid var(--moss-border-light);
  }
  .proto-bar button {
    font: inherit; cursor: pointer; padding: 4px 10px; border-radius: 4px;
    border: 1px solid var(--moss-border-medium);
    background: transparent; color: var(--moss-color-text);
  }
  .proto-bar button[aria-pressed="true"] { background: var(--moss-color-text); color: var(--moss-color-bg); }
  .proto-bar .proto-sep { flex: 1 1 auto; }
  .proto-bar .proto-note { color: var(--moss-color-text-secondary); }
</style>
</head>
<body>
<div class="proto-bar" id="proto-bar">
  <strong>Phase:</strong>
  ${STATES.map(([label], i) => `<button data-i="${i}">${label}</button>`).join("\n  ")}
  <span class="proto-sep"></span>
  <button id="proto-theme">Dark</button>
  <span class="proto-note">Phase buttons remount the form, so every morph plays from its real starting state.</span>
</div>
<script>${bundle}</script>
<script>
  const STATES = ${JSON.stringify(STATES)};
  const bar = document.getElementById('proto-bar');

  // The harness mounts on import and keeps module-level state, so re-running it
  // is the only honest way to replay a transition from a clean surface.
  const SRC = document.querySelector('script:not([id])').textContent;
  function remount() {
    document.querySelectorAll('.moss-modal').forEach((n) => n.remove());
    new Function(SRC)();
  }

  async function go(i) {
    remount();
    const h = window.harness;
    await new Function('h', 'return (async () => { ' + STATES[i][1] + ' })()')(h);
    bar.querySelectorAll('button[data-i]').forEach((b) =>
      b.setAttribute('aria-pressed', String(Number(b.dataset.i) === i)));
  }
  bar.querySelectorAll('button[data-i]').forEach((b) =>
    b.addEventListener('click', () => go(Number(b.dataset.i))));

  const themeBtn = document.getElementById('proto-theme');
  themeBtn.addEventListener('click', () => {
    const dark = document.documentElement.getAttribute('data-theme') === 'dark';
    document.documentElement.setAttribute('data-theme', dark ? 'light' : 'dark');
    themeBtn.textContent = dark ? 'Dark' : 'Light';
  });

  go(3); // open on the expired state — the one that prompted this pass
</script>
</body>
</html>
`;

mkdirSync(OUT_DIR, { recursive: true });
writeFileSync(OUT, html);
console.log(`wrote ${OUT} (${(html.length / 1024).toFixed(0)} kB)`);

if (process.argv.includes("--serve")) {
  createServer((_req, res) => {
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    res.end(readFileSync(OUT));
  }).listen(PORT, "127.0.0.1", () => {
    console.log(`serving on http://localhost:${PORT} (VS Code forwards this port automatically)`);
  });
}
