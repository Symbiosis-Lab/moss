#!/usr/bin/env node
// capture-app.mjs — record a webview of the RUNNING desktop app through the
// mcp bridge. Use this for app chrome (the editor); use capture-web.mjs for
// anything moss serves over HTTP (the built site, the render-gate harnesses).
//
//   ./scripts/moss-claude.sh /path/to/site          # start the app, note mcp_port
//   node scripts/figures/collector.mjs 9777 /tmp/f.jsonl &
//   node scripts/figures/capture-app.mjs scripts/figures/recipes/<name>.mjs
//
// Platform note: on macOS the bridge's execute_js returns values, so a future
// version can read state back inline instead of round-tripping the collector.
// On Linux it cannot (see collector.mjs), which is why everything here is
// fire-and-forget plus a push channel.

import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { compressIdle, applyRewrites } from './lib/figure.mjs';

const run = promisify(execFile);
const HERE = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(HERE, '../..');
const OUT = process.env.FIGURES_OUT ?? resolve(HERE, 'out');
const COLLECTOR = process.env.FIGURES_COLLECTOR ?? 'http://127.0.0.1:9777';
const JSONL = process.env.FIGURES_JSONL ?? '/tmp/moss-figures.jsonl';

const recipeArg = process.argv[2];
if (!recipeArg) { console.error('usage: capture-app.mjs <recipe.mjs>'); process.exit(2); }
const recipe = (await import(resolve(process.cwd(), recipeArg))).default;
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// The collector file is append-only and shared between runs, so every payload
// carries a run id. Without it a re-run sweeps in the previous run's events and
// the timeline shows a minutes-long gap that curation then 'squeezes'.
const RUN = `${recipe.name}-${process.pid}-${Date.now()}`;

const bridge = (args) =>
  run('node', [resolve(REPO, 'scripts/bridge-drive.cjs'), ...args], { timeout: 30000, maxBuffer: 1 << 26 });

const js = (script, label = recipe.window ?? 'action-panel') =>
  bridge(['execute_js', script, label]).catch(() => {});

// Call one of the app's own Tauri commands.
//
// NOT via the bridge's `invoke_tauri`: that only dispatches its own
// `plugin:mcp-bridge|*` commands and rejects everything else with "Unsupported
// Tauri command". So we go through the webview's IPC instead, which means it
// inherits execute_js's platform limit — fire-and-forget on Linux. Fine for
// driving, since we want the side effect, not the return value.
const invoke = (command, args = {}, label = recipe.window ?? 'action-panel') =>
  js(
    `window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`,
    label
  );

// ── arm the recorder ────────────────────────────────────────────────────────
const hideCss = (recipe.hide ?? [])
  .map((h) => (Array.isArray(h) ? h[0] : h))
  .map((s) => `${s}{display:none!important}`)
  .join('');

// Re-entrant on purpose: the webview outlives a capture run, so a guard that
// skips re-arming leaves the NEXT run flushing through a stale recorder while
// never announcing itself. Always tear down and start clean.
await js(`
(function(){
  try { window.__stop && window.__stop(); } catch (e) {}
  window.__ev = [];
  ${hideCss ? `if(!document.getElementById('__fig_dress')){var st=document.createElement('style');st.id='__fig_dress';st.textContent=${JSON.stringify(hideCss)};document.head.appendChild(st);}` : ''}
  function begin(){
    window.__ev=[];
    window.__stop=rrweb.record({
      emit:function(e){window.__ev.push(e)},
      inlineStylesheet:true, inlineImages:${recipe.inlineImages === true},
      collectFonts:true, recordCanvas:false
    });
    window.__flush=function(done){
      var b=window.__ev.splice(0,window.__ev.length);
      if(!b.length && !done) return;
      fetch(${JSON.stringify(COLLECTOR)},{method:'POST',body:JSON.stringify({figure:${JSON.stringify(recipe.name)},run:${JSON.stringify(RUN)},done:!!done,events:b})});
    };
    fetch(${JSON.stringify(COLLECTOR)},{method:'POST',body:JSON.stringify({figure:${JSON.stringify(recipe.name)},run:${JSON.stringify(RUN)},armed:true,events:[]})});
  }
  if (window.rrweb && window.rrweb.record) { begin(); return; }
  var s=document.createElement('script');
  s.src=${JSON.stringify(COLLECTOR + '/rrweb.js')};
  s.onload=begin;
  s.onerror=function(){fetch(${JSON.stringify(COLLECTOR)},{method:'POST',body:JSON.stringify({figure:${JSON.stringify(recipe.name)},run:${JSON.stringify(RUN)},error:'rrweb load failed',events:[]})})};
  document.head.appendChild(s);
})()
`);
await sleep(2500);

// ── beats ───────────────────────────────────────────────────────────────────
for (const b of recipe.beats) {
  await b.run({ js, invoke, sleep });
  await sleep(b.hold ?? 1200);
  await js(`window.__flush && window.__flush(false)`);
  await sleep(500);
}
await js(`window.__stop && window.__stop(); window.__flush && window.__flush(true)`);
await sleep(1500);

// ── collect ─────────────────────────────────────────────────────────────────
if (!existsSync(JSONL)) throw new Error(`collector output missing: ${JSONL} — is collector.mjs running?`);
const raw = [];
let armed = false;
const errs = [];
for (const line of readFileSync(JSONL, 'utf8').split('\n')) {
  if (!line.trim()) continue;
  const d = JSON.parse(line);
  if (d.figure !== recipe.name || d.run !== RUN) continue;
  if (d.armed) armed = true;
  if (d.error) errs.push(d.error);
  if (d.events?.length) raw.push(...d.events);
}
if (errs.length) throw new Error(errs.join('; '));
if (!armed) throw new Error('recorder never armed — collector unreachable from the webview?');
if (!raw.length) throw new Error('armed but captured no events');
raw.sort((a, b) => a.timestamp - b.timestamp);

const { events, squeezedMs } = compressIdle(raw, recipe.maxGapMs ?? 700);

// The editor loads media over `asset://localhost/...`, a protocol that only
// exists inside the running Tauri webview. Left alone every image in the figure
// is a broken-image icon. See applyRewrites in lib/figure.mjs.
const { serialised, rewrites, custom } = applyRewrites(JSON.stringify(events), recipe);

const file = `${OUT}/${recipe.name}.events.json`;
writeFileSync(file, serialised);
console.log(JSON.stringify({
  wrote: file, window: recipe.window ?? "action-panel", rewrites, customRewrite: custom,
  events: events.length, fullSnapshots: events.filter((e) => e.type === 2).length,
  squeezedMs, durationMs: events.at(-1).timestamp - events[0].timestamp,
}, null, 2));
