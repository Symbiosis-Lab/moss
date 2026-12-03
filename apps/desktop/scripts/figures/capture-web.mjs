#!/usr/bin/env node
// capture-web.mjs — record any page moss serves over HTTP: the built site from
// the preview server, or the editor render-gate harness.
//
//   node scripts/figures/capture-web.mjs scripts/figures/recipes/<name>.mjs [--dirty]
//
// Uses WebKit, the engine closest to the macOS webview. --dirty skips the
// `hide` stage so a before/after comparison can be produced from one recipe.
//
// Writes <out>/<name>.events.json for compose.mjs / build-figure.mjs to consume.

import { webkit } from 'playwright';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { rrwebDist, compressIdle, applyRewrites } from './lib/figure.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const OUT = process.env.FIGURES_OUT ?? resolve(HERE, 'out');
const RRWEB = readFileSync(resolve(rrwebDist(), 'rrweb.umd.min.cjs'), 'utf8');

const argv = process.argv.slice(2);
const dirty = argv.includes('--dirty');
const recipeArg = argv.find((a) => !a.startsWith('--'));
if (!recipeArg) {
  console.error('usage: capture-web.mjs <recipe.mjs> [--dirty]');
  process.exit(2);
}
const recipe = (await import(resolve(process.cwd(), recipeArg))).default;
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const browser = await webkit.launch();
const page = await browser.newPage({ viewport: recipe.viewport, deviceScaleFactor: 2 });
const errors = [];
page.on('pageerror', (e) => errors.push(String(e)));

await page.goto(recipe.url);
if (recipe.ready) await page.waitForSelector(recipe.ready);
await sleep(400);

// ── dress + arm ─────────────────────────────────────────────────────────────
// Hide chrome BEFORE recording, so it never enters the snapshot: nothing to
// leak at a later beat, and the layout reflows instead of leaving a hole.
//
// A full page navigation tears down the injected recorder, so this whole step
// re-runs after every navigating beat. rrweb tolerates several full snapshots
// in one stream — the replayer plays them in sequence — which is exactly what
// a "navigate through the site" figure is.
const hidden = new Set();
async function arm() {
  if (!dirty && recipe.hide?.length) {
    const selectors = recipe.hide.map((h) => (Array.isArray(h) ? h[0] : h));
    const found = await page.evaluate((sels) => {
      const present = sels.filter((s) => document.querySelector(s));
      const style = document.createElement('style');
      style.textContent = sels.map((s) => `${s}{display:none!important}`).join('\n');
      document.head.appendChild(style);
      return present;
    }, selectors);
    found.forEach((s) => hidden.add(s));
    const missing = selectors.filter((s) => !found.includes(s));
    // A selector matching nothing is a silent failure: the figure ships the
    // clutter and nobody notices until it is published.
    if (missing.length) throw new Error(`hide selectors matched nothing: ${missing.join(', ')}`);
    await sleep(200);
  }
  await page.addScriptTag({ content: RRWEB });
  await page.evaluate((inlineImages) => {
    window.__ev = [];
    window.rrweb.record({
      emit: (e) => window.__ev.push(e),
      inlineStylesheet: true, // required: replay runs from file://, not the origin
      // Off by default. Inlining base64 images is fine for a chrome-only figure
      // but catastrophic for a content site: the William Blake plates took one
      // figure from ~400 KB to 7 MB. Use rewriteOrigin + copied assets instead.
      inlineImages,
      collectFonts: true,
      recordCanvas: false,
    });
  }, recipe.inlineImages === true);
  await sleep(200);
}

const collected = [];
async function drain() {
  const batch = await page.evaluate(() => {
    const e = window.__ev || [];
    window.__ev = [];
    return e;
  }).catch(() => []);
  collected.push(...batch);
}

await arm();

// ── beats + fit guard ───────────────────────────────────────────────────────
const clipped = [];
for (const b of recipe.beats) {
  await b.run(page);
  // Did that beat navigate? Then the recorder went with the old document.
  const alive = await page.evaluate(() => !!window.__ev).catch(() => false);
  if (!alive) await arm();
  await sleep(b.hold ?? 1000);

  const overflow = await page.evaluate((sels) => {
    const vw = document.documentElement.clientWidth;
    const vh = document.documentElement.clientHeight;
    const bad = [];
    for (const sel of sels) {
      for (const el of document.querySelectorAll(sel)) {
        const r = el.getBoundingClientRect();
        if (r.width === 0 && r.height === 0) continue;
        // Two distinct ways a figure loses its payload: the element runs past
        // the viewport edge, or it fits but clips its own content inside an
        // overflow:hidden/auto box. The second is invisible to a viewport check.
        const past = { right: Math.round(r.right - vw), left: Math.round(-r.left), bottom: Math.round(r.bottom - vh) };
        if (past.right > 1 || past.left > 1 || past.bottom > 1) bad.push({ sel, kind: 'past-viewport', ...past });
        const inner = Math.round(el.scrollWidth - el.clientWidth);
        if (inner > 1) bad.push({ sel, kind: 'content-clipped', overflowPx: inner });
      }
    }
    return bad;
  }, recipe.mustFit ?? []);
  if (overflow.length) clipped.push({ beat: b.label, overflow });
  // Pull this beat's events out before the next one can navigate away with them.
  await drain();
}

await drain();
const raw = collected;
await page.screenshot({ path: `${OUT}/${recipe.name}${dirty ? '-dirty' : ''}.live.png` });
await browser.close();

if (!raw.length) throw new Error('no events captured — did the recorder fail to arm?');

if (clipped.length && recipe.strict !== false) {
  console.error(JSON.stringify({ clipped }, null, 2));
  throw new Error(`figure "${recipe.name}" is clipped — widen recipe.viewport or drop a beat`);
}

const { events, squeezedMs } = compressIdle(raw, recipe.maxGapMs ?? 700);

// Asset externalisation — see applyRewrites in lib/figure.mjs.
const { serialised, rewrites, custom } = applyRewrites(JSON.stringify(events), recipe);

const file = `${OUT}/${recipe.name}${dirty ? '-dirty' : ''}.events.json`;
writeFileSync(file, serialised);

console.log(JSON.stringify({
  wrote: file, dirty, url: recipe.url, hidden: [...hidden], clipped, rewrites, customRewrite: custom,
  fullSnapshots: events.filter((e) => e.type === 2).length,
  events: events.length, squeezedMs,
  durationMs: events.at(-1).timestamp - events[0].timestamp,
  pageErrors: errors,
}, null, 2));
