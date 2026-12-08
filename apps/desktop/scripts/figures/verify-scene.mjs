#!/usr/bin/env node
// verify-scene.mjs — gate a scene figure on "does this look like moss".
//
//   node scripts/figures/verify-scene.mjs out/wb-structure.scene.json \
//        out/figure-wb-structure.html [--shot out/verify.png]
//
// preview-figure only asks "did the replayer throw, did an image fail to load";
// a figure with no titlebar, no control panel or the wrong layout passes it.
//
// So this gate asserts the things that were actually broken:
//   1. the shell's chrome is really in the recording (not merely not-erroring)
//   2. every overlay is placed from a known geometry source, not a guess
//   3. overlays land inside the window and do not overlap each other
//   4. every layer renders something
//
// Optionally writes the figure and the app's own native screenshot side by
// side, because the last thing a machine can check is whether it looks right.

import pw from 'playwright'; // CJS entry: named import fails
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const { webkit } = pw;
const run = promisify(execFile);
const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../..');

const argv = process.argv.slice(2);
const shotIdx = argv.indexOf('--shot');
const shotPath = shotIdx >= 0 ? resolve(process.cwd(), argv[shotIdx + 1]) : null;
const [sceneFile, figureFile] = argv.filter((a, i) => !a.startsWith('--') && (shotIdx < 0 || i !== shotIdx + 1));
if (!sceneFile || !figureFile) {
  console.error('usage: verify-scene.mjs <scene.json> <figure.html> [--shot out.png]');
  process.exit(2);
}

const scene = JSON.parse(readFileSync(resolve(process.cwd(), sceneFile), 'utf8'));
const problems = [];
const notes = {};

// ── 1. is moss's chrome actually in the stage recording? ────────────────────
// These are the ids in app/index.html that make the window look like
// moss. Their absence is exactly what "there is no chrome" meant.
const CHROME = ['moss-titlebar', 'moss-panel', 'moss-preview-container', 'moss-webview-divider'];
const stage = scene.panes.find((p) => p.pane === 'stage');
if (!stage) problems.push('scene has no "stage" pane — the shell was not recorded');
else {
  const ids = new Set();
  const walk = (n) => {
    if (n?.attributes?.id) ids.add(n.attributes.id);
    (n?.childNodes ?? []).forEach(walk);
  };
  for (const e of stage.events) if (e.type === 2) walk(e.data.node);
  const found = CHROME.filter((id) => ids.has(id));
  notes.chrome = { found, missing: CHROME.filter((id) => !found.includes(id)) };
  if (!found.length) problems.push(`stage recording contains none of moss's chrome (${CHROME.join(', ')})`);
}

// ── 2 & 3. placement ────────────────────────────────────────────────────────
const { placeOverlays } = await import('./lib/figure.mjs');
let rects = {};
try {
  rects = placeOverlays(scene.geometry, scene.panes);
} catch (e) {
  problems.push(`placement failed: ${e.message}`);
}
notes.placement = rects;

const stageVp = stage?.viewport;
for (const [pane, r] of Object.entries(rects)) {
  if (!r.source) problems.push(`${pane}: placed without recording a geometry source`);
  if (r.w <= 0 || r.h <= 0) problems.push(`${pane}: degenerate rect ${r.w}x${r.h}`);
  if (stageVp && (r.x < 0 || r.y < 0 || r.x + r.w > stageVp.width + 1 || r.y + r.h > stageVp.height + 1)) {
    problems.push(`${pane}: rect ${JSON.stringify(r)} falls outside the ${stageVp.width}x${stageVp.height} window`);
  }
}
const names = Object.keys(rects);
for (let i = 0; i < names.length; i++) {
  for (let j = i + 1; j < names.length; j++) {
    const a = rects[names[i]], b = rects[names[j]];
    const ox = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
    const oy = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
    // The child webviews are tiled, not stacked. Overlap means the geometry is
    // wrong and one pane is covering the other.
    if (ox > 2 && oy > 2) problems.push(`${names[i]} and ${names[j]} overlap by ${ox}x${oy}px — tiled webviews should not`);
  }
}

// ── 4. does every layer render? ─────────────────────────────────────────────
const browser = await webkit.launch();
const page = await browser.newPage({
  viewport: { width: Math.ceil((stageVp?.width ?? 1600) * 0.55) + 80, height: Math.ceil((stageVp?.height ?? 1000) * 0.55) + 140 },
});
const pageErrors = [];
page.on('pageerror', (e) => pageErrors.push(String(e)));
await page.goto(`file://${resolve(process.cwd(), figureFile)}`);
await page.waitForTimeout(3500);

const layers = await page.evaluate(() =>
  [...document.querySelectorAll('.fig-layer')].map((el) => {
    const doc = el.querySelector('iframe')?.contentDocument;
    const imgs = doc ? [...doc.images] : [];
    return {
      pane: el.id.replace(/^lay-/, ''),
      box: `${Math.round(el.getBoundingClientRect().width)}x${Math.round(el.getBoundingClientRect().height)}`,
      nodes: doc ? doc.querySelectorAll('*').length : 0,
      text: doc ? (doc.body?.innerText ?? '').trim().slice(0, 60) : '',
      brokenImages: imgs.filter((i) => i.getAttribute('src') && !i.naturalWidth).length,
    };
  })
);
notes.layers = layers;
if (!layers.length) problems.push('figure has no .fig-layer elements — was it built with --scene?');
for (const l of layers) {
  if (l.nodes < 10) problems.push(`layer "${l.pane}" rendered ${l.nodes} nodes — effectively empty`);
  if (l.brokenImages) problems.push(`layer "${l.pane}" has ${l.brokenImages} broken image(s)`);
}
if (pageErrors.length) problems.push(`page errors: ${pageErrors.join('; ')}`);

// ── side by side with the app's own pixels ──────────────────────────────────
if (shotPath) {
  const figShot = await page.screenshot();
  let native = null;
  try {
    const { stdout } = await run('node', [resolve(REPO, 'scripts/bridge-drive.cjs'), 'raw',
      JSON.stringify({ command: 'capture_native_screenshot', args: { format: 'png', windowLabel: 'main' } })],
      { maxBuffer: 1 << 28 });
    const data = JSON.parse(stdout)?.data;
    if (typeof data === 'string' && data.startsWith('data:')) native = data;
  } catch (e) {
    notes.nativeScreenshot = `unavailable: ${e.message.split('\n')[0]}`;
  }
  const html = `<!doctype html><meta charset=utf-8>
<style>body{margin:0;font:13px system-ui;background:#111;color:#ccc}
h2{font:12px system-ui;margin:8px 12px 4px}img{display:block;max-width:100%;background:#fff}</style>
<h2>figure</h2><img src="data:image/png;base64,${figShot.toString('base64')}">
${native ? `<h2>the app itself (native screenshot)</h2><img src="${native}">` : '<h2>native screenshot unavailable</h2>'}`;
  writeFileSync(shotPath.replace(/\.png$/, '.html'), html);
  writeFileSync(shotPath, figShot);
  notes.wrote = [shotPath, shotPath.replace(/\.png$/, '.html')];
}

await browser.close();

console.log(JSON.stringify({ ok: !problems.length, problems, ...notes }, null, 2));
process.exit(problems.length ? 1 : 0);
