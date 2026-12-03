// Time the preview's morph for each before/after page pair the incremental
// oracle saved (`crates/moss-build/tests/incremental_site_oracle.rs`,
// `MOSS_ORACLE_OUT`), in WebKit and Chromium.
//
//   node scripts/bench/morph-bench.mjs <oracle out dir> <stagings.json> [repeat]
//
// stagings.json maps each oracle site folder name to a built staging tree of that
// site (a scratch copy, never a live folder), which serves the page's assets.
// MORPH_BENCH_KEYED=<keyed-patch IIFE> also times the keyed block patch and
// checks it: changed blocks equal their new served markup, unchanged blocks and
// everything outside the blocks are left as the live page had them.
//
// For each site and case, the edited page's previous HTML is served at its own
// route from that site's built staging tree (so its CSS, fonts and images
// load), then the rebuilt HTML is applied exactly as the bridge applies it:
// Idiomorph on <head> and <body> separately, innerHTML style, from inert
// fragments. Measured: the morph itself, the style+layout it forces, the
// elements idiomorph added and removed, and, for comparison, a morph of only
// the smallest element subtree whose markup changed.
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';

const require = createRequire(new URL('../../package.json', import.meta.url));
const { chromium, webkit } = require('playwright');
const IDIOMORPH = fs.readFileSync(require.resolve('idiomorph/dist/idiomorph.js'), 'utf8');
const KEYED = process.env.MORPH_BENCH_KEYED ? fs.readFileSync(process.env.MORPH_BENCH_KEYED, 'utf8') : null;

const [outDir, stagingJson, repeatArg] = process.argv.slice(2);
const stagings = JSON.parse(fs.readFileSync(stagingJson, 'utf8'));
const REPEAT = Number(repeatArg || 10);

const TYPES = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.mjs': 'text/javascript', '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp', '.woff2': 'font/woff2', '.woff': 'font/woff', '.json': 'application/json', '.gif': 'image/gif', '.avif': 'image/avif' };

function serve(root) {
  const server = http.createServer((req, res) => {
    let p = decodeURIComponent(new URL(req.url, 'http://x').pathname);
    let file = path.join(root, p);
    if (!file.startsWith(root)) { res.writeHead(403).end(); return; }
    if (fs.existsSync(file) && fs.statSync(file).isDirectory()) file = path.join(file, 'index.html');
    if (!fs.existsSync(file)) { res.writeHead(404).end(); return; }
    res.writeHead(200, { 'content-type': TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream' });
    fs.createReadStream(file).pipe(res);
  });
  return new Promise((r) => server.listen(0, '127.0.0.1', () => r(server)));
}

// Runs in the page. Mirrors the bridge's morph call shape.
function pageBench({ html, beforeHtml, repeat, idiomorph, keyedLib }) {
  // eslint-disable-next-line no-new-func
  if (!window.Idiomorph) new Function(idiomorph + '\nwindow.Idiomorph = Idiomorph;')();
  if (keyedLib && !window.MossKeyed) new Function(keyedLib + '\nwindow.MossKeyed = MossKeyed;')();
  const fragmentOf = (source) => {
    const holder = document.createElement('template');
    const inert = holder.content.ownerDocument;
    for (const node of Array.from(source.childNodes)) holder.content.appendChild(inert.importNode(node, true));
    return holder.content;
  };
  const count = (n) => (n.nodeType === 1 ? 1 + n.querySelectorAll('*').length : 0);
  const morphWhole = (target) => {
    const doc = new DOMParser().parseFromString(target, 'text/html');
    const counts = { added: 0, removed: 0 };
    const callbacks = { afterNodeAdded: (n) => { counts.added += count(n); }, afterNodeRemoved: (n) => { counts.removed += count(n); } };
    const t0 = performance.now();
    window.Idiomorph.morph(document.head, fragmentOf(doc.head), { morphStyle: 'innerHTML', ignoreActiveValue: true, callbacks });
    window.Idiomorph.morph(document.body, fragmentOf(doc.body), { morphStyle: 'innerHTML', ignoreActiveValue: true, restoreFocus: true, callbacks });
    const t1 = performance.now();
    void document.body.offsetHeight;
    const t2 = performance.now();
    return { parse_and_morph_ms: t1 - t0, layout_ms: t2 - t1, ...counts };
  };
  // The smallest element whose markup differs: descend while exactly one child differs.
  const changedPath = (a, b) => {
    const pathIdx = [];
    let x = a, y = b;
    for (;;) {
      const xs = Array.from(x.children), ys = Array.from(y.children);
      if (xs.length !== ys.length) break;
      const diff = xs.map((c, i) => c.outerHTML !== ys[i].outerHTML ? i : -1).filter((i) => i >= 0);
      if (diff.length !== 1) break;
      pathIdx.push(diff[0]);
      x = xs[diff[0]]; y = ys[diff[0]];
    }
    return { pathIdx, tag: x.tagName.toLowerCase() + (x.className ? '.' + String(x.className).split(' ')[0] : ''), elements: count(x), bytes: x.outerHTML.length };
  };
  const at = (root, idx) => idx.reduce((n, i) => n.children[i], root);

  const before = document.documentElement.outerHTML;
  const total = document.querySelectorAll('*').length;
  const afterDoc = new DOMParser().parseFromString(html, 'text/html');
  const sub = changedPath(document.body, afterDoc.body);
  const whole = [], subtree = [];
  let counts = null;
  for (let r = 0; r < repeat; r++) {
    const w = morphWhole(html);
    if (r === 0) counts = { added: w.added, removed: w.removed };
    whole.push(w.parse_and_morph_ms + w.layout_ms);
    morphWhole(before); // back, untimed
    // Subtree only: parse just the changed element's new markup and morph it.
    const t0 = performance.now();
    const fresh = new DOMParser().parseFromString(html, 'text/html');
    const target = at(document.body, sub.pathIdx);
    const source = at(fresh.body, sub.pathIdx);
    window.Idiomorph.morph(target, source.outerHTML, { morphStyle: 'outerHTML', ignoreActiveValue: true });
    void document.body.offsetHeight;
    subtree.push(performance.now() - t0);
    const t1 = performance.now();
    const target2 = at(document.body, sub.pathIdx);
    window.Idiomorph.morph(target2, source.outerHTML, { morphStyle: 'outerHTML', ignoreActiveValue: true });
    void document.body.offsetHeight;
    subtree.push(-(performance.now() - t1)); // patch-only marker (no page parse), stored negative
    morphWhole(before);
  }
  // Keyed patch, as the prototype bridge runs it: the previous served page is
  // already parsed; time = parse the new page + plan + morph the changed blocks.
  const prevServed = new DOMParser().parseFromString(beforeHtml, 'text/html');
  const keyedTimes = [];
  let keyed = { applied: false, blocks: null, equal_to_whole_morph: null, keyed_blocks_on_page: document.querySelectorAll('[data-source-block]').length };
  const topBlocks = (root) => Array.from(root.querySelectorAll('[data-source-block]')).filter((el) => !el.parentElement?.closest('[data-source-block]'));
  const liveChrome = () => { const c = document.documentElement.cloneNode(true); for (const el of topBlocks(c)) el.replaceWith(document.createComment('block')); return c.outerHTML; };
  for (let r = 0; keyedLib && r < repeat; r++) {
    morphWhole(html);
    const wholeResult = document.documentElement.outerHTML;
    morphWhole(before);
    const chromeBefore = liveChrome();
    const liveBlocksBefore = topBlocks(document).map((e) => e.outerHTML);
    const t0 = performance.now();
    const next = new DOMParser().parseFromString(html, 'text/html');
    const plan = window.MossKeyed.planKeyedPatch(prevServed, next);
    const applied = !!plan && window.MossKeyed.applyKeyedPatch(document, prevServed, next, plan,
      (target, markup) => window.Idiomorph.morph(target, markup, { morphStyle: 'outerHTML', ignoreActiveValue: true }));
    void document.body.offsetHeight;
    keyedTimes.push(performance.now() - t0);
    if (r === 0 && applied) {
      const served = topBlocks(next).map((e) => e.outerHTML), live = topBlocks(document).map((e) => e.outerHTML);
      const prior = topBlocks(prevServed).map((e) => e.outerHTML);
      // A changed block now equals its new served markup; an unchanged one is
      // exactly what the live page had (site-script state included).
      keyed.blocks_match_served = served.length === live.length && served.every((h, i) =>
        h !== prior[i] ? live[i] === h : live[i] === liveBlocksBefore[i]);
      keyed.chrome_untouched = liveChrome() === chromeBefore;
    }
    if (r === 0) keyed = { ...keyed, applied, blocks: plan ? plan.changed.length : null,
      equal_to_whole_morph: applied ? document.documentElement.outerHTML === wholeResult : null,
      first_difference: (() => { const k = document.documentElement.outerHTML; if (!applied || k === wholeResult) return null;
        let i = 0; while (i < k.length && k[i] === wholeResult[i]) i++; return { keyed: k.slice(Math.max(0, i - 80), i + 120), whole: wholeResult.slice(Math.max(0, i - 80), i + 120) }; })() };
    morphWhole(before);
  }
  const med = (xs) => { const s = [...xs].sort((a, b) => a - b); return s[Math.floor(s.length / 2)]; };
  const withParse = subtree.filter((x) => x >= 0), patchOnly = subtree.filter((x) => x < 0).map((x) => -x);
  return {
    page_elements: total, html_bytes: html.length, changed_subtree: sub, ...counts,
    whole_ms_median: med(whole), whole_ms_max: Math.max(...whole),
    subtree_with_page_parse_ms_median: med(withParse), subtree_patch_only_ms_median: med(patchOnly),
    keyed_ms_median: keyedLib ? med(keyedTimes) : null, keyed,
  };
}

function* pairs(dir, rel = '') {
  for (const e of fs.readdirSync(path.join(dir, rel), { withFileTypes: true })) {
    const r = path.join(rel, e.name);
    if (e.isDirectory()) yield* pairs(dir, r);
    else if (e.name.endsWith('.before.html')) {
      const after = r.replace(/\.before\.html$/, '.after.html');
      if (fs.existsSync(path.join(dir, after))) yield { before: r, after, route: '/' + r.replace(/\.before\.html$/, '.html').split(path.sep).join('/') };
    }
  }
}

const results = [];
for (const [site, staging] of Object.entries(stagings)) {
  const server = await serve(staging);
  const base = `http://127.0.0.1:${server.address().port}`;
  const siteDir = path.join(outDir, site);
  if (!fs.existsSync(siteDir)) continue;
  for (const kase of fs.readdirSync(siteDir)) {
    const caseDir = path.join(siteDir, kase);
    for (const pair of pairs(caseDir)) {
      // Only the edited page: the one whose HTML grew by the edit word.
      const beforeHtml = fs.readFileSync(path.join(caseDir, pair.before), 'utf8');
      const afterHtml = fs.readFileSync(path.join(caseDir, pair.after), 'utf8');
      for (const [engineName, engine] of [['webkit', webkit], ['chromium', chromium]]) {
        const browser = await engine.launch();
        const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
        await page.route(base + pair.route, (route) => route.fulfill({ body: beforeHtml, contentType: 'text/html' }));
        try {
          await page.goto(base + pair.route, { waitUntil: 'load', timeout: 30000 });
          const r = await page.evaluate(pageBench, { html: afterHtml, beforeHtml, repeat: REPEAT, idiomorph: IDIOMORPH, keyedLib: KEYED });
          results.push({ site, case: kase, route: pair.route, engine: engineName, ...r });
          console.log(site, kase, pair.route, engineName, JSON.stringify(r));
        } catch (e) {
          console.log(site, kase, pair.route, engineName, 'ERROR', e.message.split('\n')[0]);
        }
        await browser.close();
      }
    }
  }
  // Worst case: the site's largest page, one word added to its first paragraph.
  const largest = [];
  (function walk(d) {
    for (const e of fs.readdirSync(d, { withFileTypes: true })) {
      const f = path.join(d, e.name);
      if (e.isDirectory() && !e.name.startsWith('_moss')) walk(f);
      else if (e.name === 'index.html') largest.push([fs.statSync(f).size, f]);
    }
  })(staging);
  largest.sort((a, b) => b[0] - a[0]);
  if (largest.length) {
    const file = largest[0][1];
    const route = '/' + path.relative(staging, file).split(path.sep).join('/');
    const beforeHtml = fs.readFileSync(file, 'utf8');
    const main = Math.max(0, beforeHtml.indexOf('<main'));
    const close = beforeHtml.indexOf('</p>', main);
    if (close > 0) {
      const afterHtml = beforeHtml.slice(0, close) + ' mossedit' + beforeHtml.slice(close);
      for (const [engineName, engine] of [['webkit', webkit], ['chromium', chromium]]) {
        const browser = await engine.launch();
        const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
        try {
          await page.goto(base + route, { waitUntil: 'load', timeout: 30000 });
          const r = await page.evaluate(pageBench, { html: afterHtml, beforeHtml, repeat: REPEAT, idiomorph: IDIOMORPH, keyedLib: KEYED });
          results.push({ site, case: 'largest-page', route, engine: engineName, ...r });
          console.log(site, 'largest-page', route, engineName, JSON.stringify(r));
        } catch (e) {
          console.log(site, 'largest-page', route, engineName, 'ERROR', e.message.split('\n')[0]);
        }
        await browser.close();
      }
    }
  }
  server.close();
}
fs.writeFileSync(path.join(outDir, 'morph.json'), JSON.stringify(results, null, 2));
