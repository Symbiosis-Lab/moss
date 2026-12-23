#!/usr/bin/env node
// capture-scene.mjs — record a moss window as moss actually composes it.
//
//   ./scripts/moss-claude.sh /path/to/site
//   node scripts/figures/collector.mjs 9777 /tmp/moss-figures.jsonl &
//   node scripts/figures/capture-scene.mjs scripts/figures/scenes/<name>.mjs
//
// ## What a moss window actually is
//
// Not one document, and not quite what the docs suggest either. Probed live on Linux;
// verify on macOS before trusting the labels there:
//
//   - webview "preview"       = the SHELL, app/index.html. Owns the
//     chrome: #moss-titlebar, #moss-panel, #moss-fake-scrollbar, and
//     #moss-preview-iframe — a CROSS-ORIGIN iframe showing the built site.
//   - webview "action-panel"  = the editor, a native child webview.
//   - there is no webview labelled "main".
//
// rrweb records one document and cannot cross the iframe's origin boundary, so
// the site inside the shell records as an empty <iframe>. The site pane is
// therefore captured OUT OF PROCESS: a Playwright WebKit page pointed at the
// same preview server, viewport-matched to the iframe's rect, driven through
// the same pages in the same beats. Both recorders stamp events with Date.now()
// on the same machine, so the streams share a wall clock by construction.
//
// The scene records the shell's own geometry (#moss-preview-iframe rect et al.)
// and the composer places every layer from it. The layout is moss's, not ours.
//
// ## Platform limits (Linux dev box)
//
// - execute_js is write-only (collector.mjs) — hence the push channel.
// - The editor-open composition does not exist here: opening the editor
//   collapses the shell to 1440x1 and the editor takes the whole window.
//   Editor-and-preview-side-by-side figures MUST be authored on macOS.

import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { compressIdleShared, alignStreams, applyRewrites, viewportOf, rrwebDist } from './lib/figure.mjs';

const run = promisify(execFile);
const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../..');
const OUT = process.env.FIGURES_OUT ?? resolve(HERE, 'out');
const COLLECTOR = process.env.FIGURES_COLLECTOR ?? 'http://127.0.0.1:9777';
const JSONL = process.env.FIGURES_JSONL ?? '/tmp/moss-figures.jsonl';

const recipeArg = process.argv[2];
if (!recipeArg) { console.error('usage: capture-scene.mjs <scene.mjs>'); process.exit(2); }
const scene = (await import(resolve(process.cwd(), recipeArg))).default;
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Append-only shared collector file: every payload carries a run id, or a
// re-run sweeps in the previous run's events.
const RUN = `${scene.name}-${process.pid}-${Date.now()}`;

const bridge = (args) =>
  run('node', [resolve(REPO, 'scripts/bridge-drive.cjs'), ...args], { timeout: 30000, maxBuffer: 1 << 26 });
const js = (script, win) => bridge(['execute_js', script, win]).catch(() => {});
const invoke = (command, args = {}, win) =>
  js(`window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`, win);

const post = (objExpr) =>
  `fetch(${JSON.stringify(COLLECTOR)},{method:'POST',body:JSON.stringify(Object.assign({figure:${JSON.stringify(scene.name)},run:${JSON.stringify(RUN)}},${objExpr}))})`;

const readRun = () => {
  const rows = [];
  if (!existsSync(JSONL)) return rows;
  for (const line of readFileSync(JSONL, 'utf8').split('\n')) {
    if (!line.trim()) continue;
    const d = JSON.parse(line);
    if (d.figure === scene.name && d.run === RUN) rows.push(d);
  }
  return rows;
};

const webviewPanes = [
  { pane: 'stage', window: scene.stage.window, hide: scene.stage.hide ?? [] },
  ...(scene.overlays ?? []).filter((o) => o.window).map((o) => ({ pane: o.pane, window: o.window, hide: o.hide ?? [], label: o.label })),
];
const httpPanes = (scene.overlays ?? []).filter((o) => o.url);

// ── 1. geometry first ───────────────────────────────────────────────────────
// The shell's rects size the Playwright viewports, so they are needed BEFORE
// any recorder starts.
const geomJs = (pane, win) => `
(function(){
  function rect(sel){ var e=document.querySelector(sel); if(!e) return null;
    var b=e.getBoundingClientRect(); var cs=getComputedStyle(e);
    return {x:Math.round(b.x),y:Math.round(b.y),w:Math.round(b.width),h:Math.round(b.height),
            visible: cs.display!=='none' && cs.visibility!=='hidden'}; }
  ${post(`{geometry:{pane:${JSON.stringify(pane)},
    inner:{w:innerWidth,h:innerHeight}, screen:{x:window.screenX,y:window.screenY}, dpr:devicePixelRatio,
    rects:{titlebar:rect('#moss-titlebar'),panel:rect('#moss-panel'),panelShadow:rect('#moss-panel-shadow'),
           previewContainer:rect('#moss-preview-container'),iframe:rect('#moss-preview-iframe'),
           divider:rect('#moss-webview-divider')},
    actionPanelWidth:getComputedStyle(document.documentElement).getPropertyValue('--action-panel-width').trim()
  },events:[]}`)};
})()`;
for (const p of webviewPanes) await js(geomJs(p.pane, p.window), p.window);

let geometry = {};
for (let tries = 0; tries < 20; tries++) {
  await sleep(500);
  geometry = {};
  for (const d of readRun()) if (d.geometry) geometry[d.geometry.pane] = d.geometry;
  if (webviewPanes.every((p) => geometry[p.pane])) break;
}
const geoMissing = webviewPanes.filter((p) => !geometry[p.pane]).map((p) => p.pane);
if (geoMissing.length) throw new Error(`no geometry from: ${geoMissing.join(', ')} — bridge unreachable, or wrong window label?`);

// ── 2. arm ──────────────────────────────────────────────────────────────────
const hideCssOf = (hide) =>
  hide.map((h) => (Array.isArray(h) ? h[0] : h)).map((s) => `${s}{display:none!important}`).join('');

const armWebview = (p) => js(`
(function(){
  try { window.__stop && window.__stop(); } catch (e) {}
  window.__ev = [];
  ${hideCssOf(p.hide) ? `if(!document.getElementById('__fig_dress')){var st=document.createElement('style');st.id='__fig_dress';st.textContent=${JSON.stringify(hideCssOf(p.hide))};document.head.appendChild(st);}` : ''}
  function begin(){
    window.__ev=[];
    window.__stop=rrweb.record({
      emit:function(e){window.__ev.push(e)},
      inlineStylesheet:true, inlineImages:${scene.inlineImages === true},
      collectFonts:true, recordCanvas:false
    });
    window.__flush=function(done){
      var b=window.__ev.splice(0,window.__ev.length);
      if(!b.length && !done) return;
      ${post(`{pane:${JSON.stringify(p.pane)},done:!!done,events:b}`)};
    };
    ${post(`{pane:${JSON.stringify(p.pane)},armed:true,events:[]}`)};
  }
  if (window.rrweb && window.rrweb.record) { begin(); return; }
  var s=document.createElement('script');
  s.src=${JSON.stringify(COLLECTOR + '/rrweb.js')};
  s.onload=begin;
  s.onerror=function(){${post(`{pane:${JSON.stringify(p.pane)},error:'rrweb load failed',events:[]}`)}};
  document.head.appendChild(s);
})()`, p.window);

// HTTP panes: Playwright WebKit at the exact rect the shell gives their slot.
const RRWEB_SRC = readFileSync(resolve(rrwebDist(), 'rrweb.umd.min.cjs'), 'utf8');
const pw = httpPanes.length ? (await import('playwright')).default : null;
const browser = pw ? await pw.webkit.launch() : null;
const httpState = new Map(); // pane -> { page, collected, hide }

async function armHttp(state, p) {
  if (p.hide?.length) {
    const css = hideCssOf(p.hide);
    await state.page.evaluate((c) => {
      const st = document.createElement('style');
      st.textContent = c;
      document.head.appendChild(st);
    }, css);
  }
  await state.page.addScriptTag({ content: RRWEB_SRC });
  await state.page.evaluate((inlineImages) => {
    window.__ev = [];
    window.rrweb.record({
      emit: (e) => window.__ev.push(e),
      inlineStylesheet: true, inlineImages, collectFonts: true, recordCanvas: false,
    });
  }, scene.inlineImages === true);
}
async function drainHttp(state) {
  const batch = await state.page.evaluate(() => {
    const e = window.__ev || []; window.__ev = []; return e;
  }).catch(() => []);
  state.collected.push(...batch);
}

for (const p of httpPanes) {
  const slot = geometry.stage.rects?.[p.placeAt];
  if (!slot?.w || !slot?.h) throw new Error(`pane "${p.pane}": shell has no rect for placeAt "${p.placeAt}"`);
  const page = await browser.newPage({
    viewport: { width: slot.w, height: slot.h },
    deviceScaleFactor: geometry.stage.dpr ?? 1,
  });
  const state = { page, collected: [], hide: p.hide ?? [] };
  httpState.set(p.pane, state);
  await page.goto(p.url);
  if (p.ready) await page.waitForSelector(p.ready);
  await sleep(300);
  await armHttp(state, p);
}

// Arm the webviews together — a serial arm bakes a bridge round-trip of offset
// into the figure.
await Promise.all(webviewPanes.map(armWebview));
await sleep(2500);

// ── 3. beats ────────────────────────────────────────────────────────────────
// After every beat EVERY recorder flushes, so no pane can trail another. An
// HTTP pane that navigated lost its recorder — re-arm it (rrweb tolerates
// several full snapshots in one stream; they replay in sequence).
const pages = Object.fromEntries([...httpState.entries()].map(([k, v]) => [k, v.page]));
const flushAll = (done = false) =>
  Promise.all(webviewPanes.map((p) => js(`window.__flush && window.__flush(${done})`, p.window)));

for (const b of scene.beats) {
  await b.run({ js, invoke, sleep, pages, geometry });
  for (const [pane, state] of httpState) {
    const alive = await state.page.evaluate(() => !!window.__ev).catch(() => false);
    if (!alive) await armHttp(state, httpPanes.find((p) => p.pane === pane));
  }
  await sleep(b.hold ?? 1200);
  await flushAll(false);
  for (const state of httpState.values()) await drainHttp(state);
  await sleep(400);
}
await Promise.all(webviewPanes.map((p) => js(`window.__stop && window.__stop()`, p.window)));
await flushAll(true);
for (const state of httpState.values()) await drainHttp(state);
await sleep(1500);
if (browser) await browser.close();

// ── 4. collect ──────────────────────────────────────────────────────────────
const raw = new Map([...webviewPanes.map((p) => [p.pane, []]), ...[...httpState.keys()].map((k) => [k, []])]);
const armed = new Set([...httpState.keys()]);
const errs = [];
for (const d of readRun()) {
  if (d.geometry) continue;
  if (d.armed) armed.add(d.pane);
  if (d.error) errs.push(`${d.pane}: ${d.error}`);
  if (d.events?.length) raw.get(d.pane)?.push(...d.events);
}
for (const [pane, state] of httpState) raw.get(pane).push(...state.collected);
if (errs.length) throw new Error(errs.join('; '));

const notArmed = webviewPanes.filter((p) => !armed.has(p.pane)).map((p) => `${p.pane} (${p.window})`);
if (notArmed.length) throw new Error(`recorder never armed in: ${notArmed.join(', ')}`);
const empty = [...raw.entries()].filter(([, v]) => !v.length).map(([k]) => k);
if (empty.length) throw new Error(`armed but captured no events: ${empty.join(', ')}`);
for (const list of raw.values()) list.sort((a, b) => a.timestamp - b.timestamp);

// ── 5. curate on the MERGED timeline, align, write ──────────────────────────
const meta = new Map([
  ...webviewPanes.map((p) => [p.pane, { window: p.window, label: p.label ?? '' }]),
  ...httpPanes.map((p) => [p.pane, { url: p.url, placeAt: p.placeAt, label: p.label ?? '' }]),
]);
let streams = [...raw.entries()].map(([pane, events]) => ({ pane, events, ...meta.get(pane) }));
const squeezed = compressIdleShared(streams, scene.maxGapMs ?? 700);
streams = alignStreams(squeezed.streams);

const out = {
  name: scene.name,
  geometry,
  chromeAbove: scene.chromeAbove,
  panes: streams.map((s) => ({
    pane: s.pane, label: s.label, window: s.window, url: s.url, placeAt: s.placeAt,
    startOffsetMs: s.startOffsetMs,
    viewport: viewportOf(s.events),
    events: s.events,
  })),
};

const { serialised, rewrites, custom } = applyRewrites(JSON.stringify(out), scene);
const file = `${OUT}/${scene.name}.scene.json`;
writeFileSync(file, serialised);

console.log(JSON.stringify({
  wrote: file, rewrites, customRewrite: custom, squeezedMs: squeezed.squeezedMs,
  panes: out.panes.map((p) => ({
    pane: p.pane, via: p.window ? `webview:${p.window}` : `http:${p.placeAt}`,
    events: p.events.length, fullSnapshots: p.events.filter((e) => e.type === 2).length,
    viewport: p.viewport, startOffsetMs: p.startOffsetMs,
    durationMs: p.events.at(-1).timestamp - p.events[0].timestamp,
  })),
  shellRects: geometry.stage?.rects,
}, null, 2));
