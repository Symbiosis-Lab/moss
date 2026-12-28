#!/usr/bin/env node
// Verifies the <moss-editor-demo>/<moss-demo-marker> pages (site/home/ui/demo) in a real browser, in
// both Chromium and WebKit. Usage:
//   PLAYWRIGHT_MODULE=/path/to/node_modules/playwright/index.mjs node scripts/check-docs-demo.mjs <preview-url>

import { loadPlaywright } from './landing-harness.mjs';
import { travelDurationMs, holdAfterResultMs } from '../site/home/ui/demo/driver.js';
import { string } from '../site/home/ui/demo/strings.js';
import { readFileSync } from 'node:fs';
import { brotliCompressSync, constants as zlibConstants } from 'node:zlib';
import { findMarkdownFiles, findSceneLinks, SITE_DIR } from './check-demo-scenes.mjs';
import { watchAim, readAim, aimFaults } from './docs-demo-aim.mjs';

const input = process.argv[2];
if (!input) {
  console.error('Usage: node scripts/check-docs-demo.mjs <preview-url>');
  process.exit(2);
}
const base = new URL(input);
// The live shell is built on demand and has no captured page in the sitemap.
if (!process.env.DEMO_ONLY) await import('../apps/desktop/scripts/docs-app/check-live-window.mjs');
const playwright = await loadPlaywright();

const assert = (condition, message) => { if (!condition) throw new Error(message); };

// Every built page that links a scene, in every language, found through the built sitemap. Each
// scene link in the Markdown has to be met on one of them, so a page the sitemap misses is red.
async function loadDemoPages() {
  const read = async (path) => {
    const res = await fetch(new URL(path, base));
    assert(res.ok, `check-docs-demo: ${path} answered ${res.status}`);
    return res.text();
  };
  const sitemap = await read('/sitemap.xml');
  const pages = [];
  for (const [, loc] of sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)) {
    const path = new URL(loc, base).pathname;
    if (!/\/docs\//.test(path)) continue;
    const markers = [...(await read(path)).matchAll(/href="#scene=([^"]+)"/g)].map(([, name]) => decodeURIComponent(name));
    if (markers.length) pages.push({ path, markers });
  }
  const written = (await findSceneLinks(await findMarkdownFiles(SITE_DIR))).length;
  const built = pages.reduce((sum, { markers }) => sum + markers.length, 0);
  assert(built === written, `check-docs-demo: the Markdown links ${written} scenes and the built pages carry ${built}`);
  return pages;
}
const DEMO_PAGES = await loadDemoPages();

const sceneCache = new Map();
async function sceneData(name) {
  let cached = sceneCache.get(name);
  if (!cached) {
    cached = fetch(new URL(`home/ui/demo/scenes/${name}.json`, base)).then((res) => res.json());
    sceneCache.set(name, cached);
  }
  return cached;
}

// A generous upper bound on how long a scene can take to reach 'done' (docs/reference/docs-demo.md, "Pace"):
// each of its OWN steps at the slowest travel/dwell/hold the pace table allows, plus a flat
// allowance for typing and for fetch/settle latency. An "after" chain's ancestors play instantly
// (player.js's playChain), so they cost fetch latency only, already covered by the flat slack.
const DWELL_MAX_MS = 600; // docs/reference/docs-demo.md, "Pace": a right-click's dwell, the longer of the two
const PRESS_MS = 150;
async function paceBoundMs(name) {
  const scene = await sceneData(name);
  let total = 15000; // fetch latency, "after"-chain resolution, and a fresh iframe reload of the
  // ~1.7MB framed document + its own editor-ready bootstrap before ANY step plays (every Play
  // is a fresh load — docs/reference/docs-demo.md) — slower in a cold headless browser than the README's own
  // "about a fifth of a second" figure for a warm one, and slower again under WebKit.
  for (const step of scene.steps) {
    if (step.typeInto) { total += 2500; continue; }
    const glides = step.drag ? 2 : 1;
    total += glides * (travelDurationMs(2000) + DWELL_MAX_MS) + PRESS_MS + holdAfterResultMs(step.reveals);
  }
  return total;
}

// A published page reports its visits. The check's own go nowhere: they are not visits, and the
// counter's address may answer 404, which WebKit prints as a console error.
async function openPage(browser, viewport, options = {}) {
  const page = await browser.newPage({ viewport, ...options });
  await page.route(/\/api\/sites\/[^/]+\/beacon/, (route) => route.fulfill({ status: 204, headers: { 'access-control-allow-origin': '*' } }));
  return page;
}

// Navigates and waits for the demo frame's iframe to exist — nothing more. The frame starts
// loading the interface as soon as it connects (see docs/reference/docs-demo.md, "the frame is
// never empty"), but that load is asynchronous, so this helper still returns before it settles.
// Callers that need editor content ready wait for that themselves, via waitEditorReady.
async function gotoDemo(browser, path, viewport) {
  const page = await openPage(browser, viewport);
  await page.goto(new URL(path, base).href, { waitUntil: 'load' });
  await page.waitForSelector('moss-editor-demo iframe');
  return page;
}

// Pairs with gotoDemo for the common shape every check below follows: open a page at a
// path and viewport, run assertions against it, close it — even if an assertion throws.
async function withPage(browser, path, viewport, fn) {
  const page = await gotoDemo(browser, path, viewport);
  try {
    await fn(page);
  } finally {
    await page.close();
  }
}

// For a page that carries no <moss-editor-demo> at all (checkPageEdges' control case).
async function withPlainPage(browser, path, viewport, fn) {
  const page = await openPage(browser, viewport);
  await page.goto(new URL(path, base).href, { waitUntil: 'load' });
  try {
    await fn(page);
  } finally {
    await page.close();
  }
}

async function waitEditorReady(page, timeout = 15000) {
  await page.waitForFunction(() => {
    const frame = document.querySelector('moss-editor-demo iframe');
    return frame?.contentDocument?.documentElement?.dataset.ready === '1';
  }, null, { timeout });
}

const editorText = (page) => page.evaluate(() => document.querySelector('moss-editor-demo iframe').contentWindow.__editor.text);

// A marker's button holds an aria-hidden glyph (▶/■) plus a `.moss-demo-marker__verb-text` span
// carrying the bare "Play"/"Stop" (moss-demo-marker.js), visually hidden but readable off that class.
// The `verb ?? button` fallback is defensive only; every marker has the span today. Every check
// below that cares about Play/Stop reuses this instead of each reimplementing it.
const markerState = (page, name) => page.evaluate((n) => {
  const marker = document.querySelector(`moss-demo-marker[name="${n}"]`);
  const button = marker.querySelector('button');
  const verb = button.querySelector('.moss-demo-marker__verb-text');
  return {
    button: (verb ?? button).textContent,
    status: marker.querySelector('.moss-demo-marker__status').textContent,
  };
}, name);

async function clickMarker(page, name) {
  await page.evaluate((n) => {
    document.querySelector(`moss-demo-marker[name="${n}"]`).scrollIntoView({ block: 'center' });
  }, name);
  await page.waitForTimeout(150);
  await page.evaluate((n) => {
    document.querySelector(`moss-demo-marker[name="${n}"] button`).click();
  }, name);
}

async function pressKeyInEditor(page) {
  const frame = page.frameLocator('moss-editor-demo iframe');
  await frame.locator('.cm-content').click();
  await page.keyboard.type('x');
}

// a. At rest (no scroll, no click) at 1440px: exactly one iframe, the editor is ready, nothing is
// playing (every marker reads Play), and the demo frame itself contains no button — the bar is gone;
// the text is both the list of scenes and the way to start them (docs/reference/docs-demo.md).
async function checkRestState(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    const counts = await page.evaluate(() => ({
      frames: document.querySelectorAll('moss-editor-demo').length,
      iframes: document.querySelectorAll('moss-editor-demo iframe').length,
      frameButtons: document.querySelectorAll('moss-editor-demo button').length,
    }));
    assert(counts.frames === 1 && counts.iframes === 1, `[${engine}] expected exactly one moss-editor-demo/iframe, got ${JSON.stringify(counts)}`);
    assert(counts.frameButtons === 0, `[${engine}] the demo frame itself carries a button; it must have no controls of its own: ${counts.frameButtons}`);

    const tree = await markerState(page, 'tree');
    const properties = await markerState(page, 'properties');
    assert(tree.button === 'Play' && properties.button === 'Play', `[${engine}] a marker reads something other than Play at rest: ${JSON.stringify({ tree, properties })}`);
  });
}

// d. A key press inside the editor during playback stops it, the text is kept, and the button
// returns to Play. "tree" is a two-click scene — its first step's own 500-1000ms pointer glide
// alone (driver.js's PACE.travel*, docs/reference/docs-demo.md "Pace") is already long enough to interrupt
// reliably without slowing anything down or adding a production knob; 200ms lands the keypress
// mid-glide with margin either side, before the dwell/press/hold beats that follow it even start.
async function checkInterruptStopsPlayback(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    await clickMarker(page, 'tree');
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="tree"] .moss-demo-marker__verb-text').textContent === 'Stop', null, { timeout: 5000 });
    await page.waitForTimeout(200);
    await pressKeyInEditor(page);

    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="tree"] .moss-demo-marker__verb-text').textContent === 'Play', null, { timeout: 5000 });
    const textAfter = await editorText(page);
    assert(textAfter.includes('x'), `[${engine}] the interrupting keypress was not recorded: ${JSON.stringify(textAfter)}`);

    await page.waitForTimeout(300);
    const settled = await editorText(page);
    assert(settled === textAfter, `[${engine}] text kept changing after the interrupting keypress (playback did not stop): ${JSON.stringify({ textAfter, settled })}`);
  });
}

// The framed editor's own UI strings follow the page's locale (surfaces/editor.js's `lang` passthrough,
// docs/reference/docs-demo.md item 2): the context menu's "Versions…" row reads in English on the English
// guide and in the app's own zh-hant translation on the zh-hant guide. Found by `data-action`
// (ctx-menu.ts renders each row's own i18n key as this attribute — gestures.md), not by counting
// from the end of the menu, so a menu-order change cannot silently break this. Reads the English
// page's own row text as ground truth rather than typing a translation, and only requires the
// zh-hant row to differ from it and contain CJK characters — so a future retranslation cannot make
// this assert a specific string the app's own dictionary no longer says.
async function readVersionsMenuLabel(browser, path) {
  let label;
  await withPage(browser, path, { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    label = await page.evaluate(() => {
      const doc = document.querySelector('moss-editor-demo iframe').contentDocument;
      const seg = doc.querySelector('.seg.leaf.bc');
      const r = seg.getBoundingClientRect();
      seg.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2, button: 2 }));
      return doc.querySelector('.ctx-menu [data-action="versions"]')?.textContent ?? '';
    });
  });
  return label;
}

async function checkContextMenuFollowsLocale(browser, engine) {
  const en = await readVersionsMenuLabel(browser, '/docs/write/editor/');
  const zhHant = await readVersionsMenuLabel(browser, '/zh-hant/docs/write/editor/');
  assert(en === 'Versions…', `[${engine}] English guide's context-menu versions row reads "${en}", not "Versions…"`);
  assert(zhHant.length > 0 && zhHant !== en && /[一-鿿]/.test(zhHant),
    `[${engine}] zh-hant guide's context-menu versions row did not localize: en="${en}" zh-hant="${zhHant}"`);
}

// en frames a William Blake project, zh-hant a 朱耷 project (task: "different fixture per locale")
// — compared structurally (the open file's own breadcrumb path, non-empty, different between the
// two pages, Latin on en and CJK on zh-hant) rather than against a typed "Blake"/"朱耷" literal, so
// a future retitling of either fixture cannot make this assert stale prose.
async function checkFixturesFrameDifferentProjects(browser, engine) {
  const leafPath = async (path) => {
    let text;
    await withPage(browser, path, { width: 1440, height: 900 }, async (page) => {
      await waitEditorReady(page);
      text = await page.evaluate(() => document.querySelector('moss-editor-demo iframe').contentDocument.querySelector('.seg.leaf.bc')?.dataset.path ?? '');
    });
    return text;
  };
  const en = await leafPath('/docs/write/editor/');
  const zhHant = await leafPath('/zh-hant/docs/write/editor/');
  assert(en.length > 0 && zhHant.length > 0, `[${engine}] one of the two fixtures framed no open file: en="${en}" zh-hant="${zhHant}"`);
  assert(en !== zhHant, `[${engine}] en and zh-hant framed the same open file: "${en}"`);
  assert(!/[一-鿿]/.test(en), `[${engine}] en fixture's open-file path contains CJK characters: "${en}"`);
  assert(/[一-鿿]/.test(zhHant), `[${engine}] zh-hant fixture's open-file path has no CJK characters: "${zhHant}"`);
}

// The "versions" scene's own diff view — reached mid-playback, at its "open a version" step —
// shows the OPEN piece's real text, not a fabricated string: captures the live document's text
// before playing, then asserts the version-detail view (mid-scene) contains a snippet of it.
async function checkVersionsDiffShowsOwnText(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    const liveText = await editorText(page);
    await clickMarker(page, 'versions');
    await page.waitForFunction(() => {
      const doc = document.querySelector('moss-editor-demo iframe').contentDocument;
      return (doc?.querySelector('.moss-versions__source')?.textContent ?? '').trim().length > 0;
    }, null, { timeout: await paceBoundMs('versions') });
    const diffText = await page.evaluate(() => document.querySelector('moss-editor-demo iframe').contentDocument.querySelector('.moss-versions__source').textContent);
    assert(diffText.includes(liveText.slice(0, 40)), `[${engine}] the versions scene's diff did not show the open piece's own text: diff="${diffText.slice(0, 80)}" live="${liveText.slice(0, 80)}"`);
    // Let the scene finish so a later check never inherits an in-flight "versions" playback.
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="versions"] .moss-demo-marker__verb-text').textContent === 'Play', null, { timeout: await paceBoundMs('versions') });
  });
}

// The right-click look (docs/reference/docs-demo.md, "The pointer"): the pointer dot must read solid through
// the whole glide and dwell that precede a right-click's press, and switch to the hollow dotted
// look only once the press itself lands — never earlier, and never not at all. Regression guard
// for a bug where `press()`'s own animation cleanup cancelled the CSS `moss-demo-hollow` keyframe
// the instant it started (it and the dip/ring Web Animations API animations all showed up in the
// same `element.getAnimations()` sweep), so the hollow look never rendered a single frame — found
// by sampling this same computed style every ~30ms against a real build. "versions"'s
// first step is a `context` (right-click) with a 600ms dwell and a long (reveals: 10) hold, wide
// enough to sample several points on each side of the press reliably.
async function checkRightClickHollowTiming(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    const samples = await page.evaluate(() => new Promise((resolve) => {
      const dot = document.querySelector('.moss-demo__pointer-dot');
      const pointer = document.querySelector('.moss-demo__pointer');
      const out = [];
      const timer = setInterval(() => {
        out.push({ button: pointer.dataset.button ?? null, borderStyle: getComputedStyle(dot).borderStyle });
      }, 30);
      document.querySelector('moss-demo-marker[name="versions"] button').click();
      setTimeout(() => { clearInterval(timer); resolve(out); }, 2200);
    }));
    const pressIndex = samples.findIndex((s) => s.button === 'right');
    assert(pressIndex > 0, `[${engine}] never observed the right-click press (data-button="right") while sampling: ${JSON.stringify(samples)}`);
    const beforePress = samples.slice(0, pressIndex);
    assert(beforePress.every((s) => s.borderStyle === 'solid'),
      `[${engine}] the hollow look appeared before the press, during glide/dwell: ${JSON.stringify(beforePress)}`);
    const atOrAfterPress = samples.slice(pressIndex);
    assert(atOrAfterPress.some((s) => s.borderStyle === 'dotted'),
      `[${engine}] the hollow look never appeared after the right-click press: ${JSON.stringify(atOrAfterPress)}`);
  });
}

// e. A load whose own scene-JSON fetch is still pending when a second, different scene is
// explicitly requested must not be able to claw back state once that stale fetch resolves — nor
// navigate the shared iframe again after a newer load has already finished (docs/reference/docs-demo.md, "One
// load at a time"). Every Play loads the same address, so the iframe's `src` can't say whether it
// navigated again. A real navigation always replaces `contentWindow` with a fresh object
// regardless of whether the URL changed, so this stamps a marker on the window once "tree" settles
// and checks it is still there.
async function checkSecondLoadDoesNotNavigate(browser, engine) {
  const page = await openPage(browser, { width: 1440, height: 900 });
  try {
    await page.goto(new URL('/docs/write/editor/', base).href, { waitUntil: 'load' });
    await page.waitForSelector('moss-editor-demo iframe');
    await waitEditorReady(page); // let the connect-time load settle first

    let releaseA;
    const aHeld = new Promise((resolve) => { releaseA = resolve; });
    await page.route('**/ui/demo/scenes/properties.json', async (route) => {
      await aHeld;
      await route.fulfill({
        contentType: 'application/json',
        body: JSON.stringify({ steps: [{ click: 'properties.add' }, { typeInto: { target: 'properties.search', text: 'cover' } }] }),
      });
    });

    await clickMarker(page, 'properties');
    await page.waitForFunction(() => {
      const demo = document.querySelector('moss-editor-demo');
      return demo.phase === 'loading' && demo.load?.name === 'properties';
    }, null, { timeout: 5000 });

    // "tree" is a second, explicit request while "properties"'s own fetch is still held — it
    // supersedes "properties" and plays out on its own fresh navigation before that stale fetch
    // ever resolves.
    await clickMarker(page, 'tree');
    await page.waitForFunction(() => document.querySelector('moss-editor-demo').phase === 'done', null, { timeout: await paceBoundMs('tree') });
    await page.evaluate(() => { document.querySelector('moss-editor-demo iframe').contentWindow.__mossNoRenavigateProbe = true; });

    releaseA();
    // Let the released, superseded fetch and whatever it does to the demo frame's state actually
    // finish before asserting — this is the window in which an unguarded continuation clobbers
    // state the newer load already settled.
    await page.waitForTimeout(1500);

    const stillSameWindow = await page.evaluate(() => document.querySelector('moss-editor-demo iframe').contentWindow.__mossNoRenavigateProbe === true);
    assert(stillSameWindow, `[${engine}] the superseded "properties" load navigated the shared iframe again once released`);

    const load = await page.evaluate(() => {
      const demo = document.querySelector('moss-editor-demo');
      const step = demo.load?.chain?.at(-1).scene.steps[0];
      return { name: demo.load?.name, phase: demo.phase, step: step?.click ?? step?.context };
    });
    assert(load.name === 'tree' && load.step === 'tree.breadcrumb', `[${engine}] the superseded "properties" load clobbered the current load's scene data once it resolved: ${JSON.stringify(load)}`);
    const treeState = await markerState(page, 'tree');
    assert(treeState.button === 'Play', `[${engine}] "tree" did not settle back to Play: ${JSON.stringify(treeState)}`);
  } finally {
    await page.close();
  }
}

// f. A failed scene load shows the failure line on its own marker and leaves the button reading
// Play so the reader can retry; retrying actually refetches (loadSceneData evicts a rejected
// fetch from its cache instead of caching the failure forever) rather than replaying the same
// rejection.
async function checkLoadFailureRetries(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    let requestCount = 0;
    await page.route('**/ui/demo/scenes/properties.json', (route) => {
      requestCount += 1;
      if (requestCount === 1) route.fulfill({ status: 500, contentType: 'text/plain', body: 'boom' });
      else route.continue();
    });

    await clickMarker(page, 'properties');
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="properties"] .moss-demo-marker__status')?.textContent?.length > 0, null, { timeout: 15000 });
    const failed = await markerState(page, 'properties');
    assert(failed.status === 'The interactive editor could not load', `[${engine}] failed load did not show the failure line: ${JSON.stringify(failed)}`);
    assert(failed.button === 'Play', `[${engine}] error state does not read Play: ${JSON.stringify(failed)}`);

    await page.evaluate(() => document.querySelector('moss-demo-marker[name="properties"] button').click());
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="properties"] .moss-demo-marker__status')?.textContent === '', null, { timeout: 15000 });
    // A full iframe reload (the retry's fixture wasn't applied on the failed attempt) plus the
    // animated steps' own pace — a real machine running other sessions' browsers alongside this
    // one needs real margin over a tight ceiling.
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="properties"] .moss-demo-marker__verb-text').textContent === 'Play', null, { timeout: await paceBoundMs('properties') });
    assert(requestCount === 2, `[${engine}] retry did not issue a fresh request (evicted-cache fix): saw ${requestCount} request(s)`);
  });
}

// g. Theme follows the page; toolbar appears on focus and fits; sticky never overlaps prose;
// pinned fits a 1440×800 viewport; at 390px no horizontal overflow and the demo frame follows
// the first paragraph.

// The frame takes the right half of the article from 1100 px, right after the title.
async function checkTakesTheRightHalf(browser, engine) {
  for (const width of [1100, 1440]) await withPage(browser, '/docs/write/editor/', { width, height: 900 }, async (page) => {
    const at = await page.evaluate(() => {
      const article = document.querySelector('article');
      const box = article.getBoundingClientRect();
      const { paddingLeft, paddingRight } = getComputedStyle(article);
      const demo = document.querySelector('moss-editor-demo');
      const { left, right } = demo.getBoundingClientRect();
      return { after: demo.previousElementSibling?.tagName, left, right, textLeft: box.left + parseFloat(paddingLeft), textRight: box.right - parseFloat(paddingRight) };
    });
    assert(at.after === 'H1', `[${engine}] the demo frame does not follow the title at ${width}px: ${JSON.stringify(at)}`);
    assert(Math.abs(at.right - at.textRight) <= 1 && Math.abs(at.left - (at.textLeft + at.textRight) / 2) <= 1,
      `[${engine}] the demo frame is not the article's right half at ${width}px: ${JSON.stringify(at)}`);
  });
}

async function checkStickyLayout(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    const { scrollHeight, start, inset, room } = await page.evaluate(() => {
      const demo = document.querySelector('moss-editor-demo');
      const { top, height } = demo.getBoundingClientRect();
      const style = getComputedStyle(demo);
      return {
        scrollHeight: document.querySelector('article').getBoundingClientRect().bottom + window.scrollY,
        start: top + window.scrollY,
        inset: parseFloat(style.top),
        room: height + parseFloat(style.marginBottom),
      };
    });
    let pinned = 0;
    for (const frac of [0, 0.1, 0.25, 0.4, 0.55, 0.7]) {
      await page.evaluate((y) => window.scrollTo(0, y), Math.floor(scrollHeight * frac));
      await page.waitForTimeout(80);
      const rect = await page.evaluate(() => document.querySelector('moss-editor-demo').getBoundingClientRect());
      assert(rect.right <= 1440 + 1, `[${engine}] demo frame overflowed the viewport at ${frac}: ${JSON.stringify(rect)}`);
      assert(rect.top >= -1 && rect.bottom <= 900 + 1, `[${engine}] demo frame left the viewport vertically at ${frac} (sticky not holding): ${JSON.stringify(rect)}`);
      // Where a sticky frame belongs: at its own place, then at the inset, then at the article's end.
      const y = await page.evaluate(() => window.scrollY);
      const want = Math.min(Math.max(start - y, inset), scrollHeight - y - room);
      assert(Math.abs(rect.top - want) < 1, `[${engine}] demo frame is at ${rect.top}, not ${want}, at scroll fraction ${frac} (not actually sticky)`);
      if (want === inset) pinned += 1;
      const overlap = await page.evaluate((demoRect) => [...document.querySelectorAll('article > :not(moss-editor-demo)')].some((el) => {
        const r = el.getBoundingClientRect();
        return r.left < demoRect.right && r.right > demoRect.left && r.top < demoRect.bottom && r.bottom > demoRect.top;
      }), rect);
      assert(!overlap, `[${engine}] prose overlaps the demo frame at scroll fraction ${frac}`);
    }
    assert(pinned >= 4, `[${engine}] the demo frame is pinned at only ${pinned} of 6 scroll positions`);
  });

  // A shorter viewport (1440×800): the pinned demo frame must still fit, top offset present and
  // bottom not cut off, not just the taller 900px case above. Scrolls by a fraction of the page's
  // own scrollable range, the same way the 900px case above does, rather than a hard-coded pixel
  // offset — a fixed 2000px landed past the article's sticky range once the page got shorter (the
  // demo frame's top read -46 in WebKit), so this recomputes the fraction against whatever height the
  // page actually has. 0.4 sits in the middle of the 900px case's own confirmed "stuck" range
  // (0.25-0.7), which is unambiguously pinned in both engines.
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 800 }, async (page) => {
    const scrollHeight = await page.evaluate(() => document.querySelector('article').getBoundingClientRect().height + document.querySelector('article').getBoundingClientRect().top + window.scrollY);
    await page.evaluate((y) => window.scrollTo(0, y), Math.floor(scrollHeight * 0.4));
    await page.waitForTimeout(150);
    const rect = await page.evaluate(() => document.querySelector('moss-editor-demo').getBoundingClientRect());
    assert(rect.top > 0, `[${engine}] pinned demo frame has no top offset at 1440×800: ${JSON.stringify(rect)}`);
    assert(rect.bottom <= 800 + 1, `[${engine}] pinned demo frame's bottom is cut off at 1440×800: ${JSON.stringify(rect)}`);
  });
}

function luminance(rgbString) {
  const [r, g, b] = rgbString.match(/[\d.]+/g).map(Number);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

async function checkThemeFollowsPage(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);

    // A fresh session can start on 'sunlight' (this site's own script.js, "Sunlight is the
    // default first-visit experience") rather than 'light'/'dark', and window.toggleTheme()
    // (crates/moss-build/src/js-src/site/theme.ts) only ever flips exactly between those two —
    // from 'sunlight' one call lands on 'dark', not 'light'. Loop rather than assume a single
    // call suffices, so this still converges regardless of the page's starting theme.
    await page.evaluate(async () => {
      for (let guard = 0; document.documentElement.dataset.theme !== 'light' && guard < 3; guard++) window.toggleTheme();
    });
    await page.waitForFunction(() => document.documentElement.dataset.theme === 'light');
    await page.waitForFunction(() => document.querySelector('moss-editor-demo iframe').contentDocument.documentElement.dataset.theme === 'light');
    const lightBg = await page.evaluate(() => getComputedStyle(document.querySelector('moss-editor-demo iframe').contentDocument.body).backgroundColor);

    await page.evaluate(() => window.toggleTheme());
    await page.waitForFunction(() => document.documentElement.dataset.theme === 'dark');
    await page.waitForFunction(() => document.querySelector('moss-editor-demo iframe').contentDocument.documentElement.dataset.theme === 'dark');
    const darkState = await page.evaluate(() => {
      const doc = document.querySelector('moss-editor-demo iframe').contentDocument;
      return { theme: doc.documentElement.dataset.theme, chromeTheme: doc.documentElement.dataset.chromeTheme, bg: getComputedStyle(doc.body).backgroundColor };
    });
    assert(darkState.theme === 'dark' && darkState.chromeTheme === 'dark', `[${engine}] iframe did not pick up the page's dark theme: ${JSON.stringify(darkState)}`);
    assert(luminance(darkState.bg) < luminance(lightBg), `[${engine}] iframe body did not darken: light=${lightBg} dark=${darkState.bg}`);

    await page.evaluate(() => window.toggleTheme());
    await page.waitForFunction(() => document.querySelector('moss-editor-demo iframe').contentDocument.documentElement.dataset.theme === 'light');
    const backToLightBg = await page.evaluate(() => getComputedStyle(document.querySelector('moss-editor-demo iframe').contentDocument.body).backgroundColor);
    assert(luminance(backToLightBg) > luminance(darkState.bg), `[${engine}] iframe did not flip back to light: dark=${darkState.bg} backToLight=${backToLightBg}`);
  });
}

// The editor's toolbar shows only once the editor has focus. Once shown, it must not be
// clipped by the demo frame's box.
async function checkToolbarShowsOnFocusAndFits(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    const frame = page.frameLocator('moss-editor-demo iframe');
    const beforeFocus = await page.evaluate(() => document.querySelector('moss-editor-demo iframe').contentDocument.querySelector('.insert-bar')?.classList.contains('visible'));
    assert(!beforeFocus, `[${engine}] toolbar is already visible before the editor has focus — the trigger is no longer focus`);

    await frame.locator('.cm-content').click();
    await page.waitForFunction(() => document.querySelector('moss-editor-demo iframe').contentDocument.querySelector('.insert-bar.visible'), null, { timeout: 5000 });

    const iframeRect = await page.evaluate(() => document.querySelector('moss-editor-demo iframe').getBoundingClientRect());
    const barRect = await page.evaluate(() => {
      const r = document.querySelector('moss-editor-demo iframe').contentDocument.querySelector('.insert-bar').getBoundingClientRect();
      return { top: r.top, bottom: r.bottom, left: r.left, right: r.right };
    });
    assert(
      barRect.top >= 0 && barRect.bottom <= iframeRect.height + 1 && barRect.left >= 0 && barRect.right <= iframeRect.width + 1,
      `[${engine}] toolbar is clipped by the demo frame's box: iframe=${JSON.stringify(iframeRect)} bar(iframe-local)=${JSON.stringify(barRect)}`,
    );
  });
}

async function checkNarrow(browser, engine) {
  for (const width of [390, 1099]) await withPage(browser, '/docs/write/editor/', { width, height: 844 }, async (page) => {
    const result = await page.evaluate(() => {
      const demo = document.querySelector('moss-editor-demo');
      const firstParagraph = document.querySelector('article p');
      return {
        overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        position: getComputedStyle(demo).position,
        demoTop: demo.getBoundingClientRect().top,
        pTop: firstParagraph ? firstParagraph.getBoundingClientRect().top : null,
        pText: firstParagraph ? firstParagraph.textContent.trim() : '',
        pBottom: firstParagraph ? firstParagraph.getBoundingClientRect().bottom : null,
        viewportHeight: window.innerHeight,
      };
    });
    assert(result.overflow <= 0, `[${engine}] page overflows horizontally at ${width}px: ${result.overflow}px`);
    assert(result.position !== 'sticky', `[${engine}] demo frame is sticky at ${width}px, expected inline: ${result.position}`);
    assert(result.pTop !== null && result.pTop < result.demoTop, `[${engine}] the opening paragraph does not precede the demo frame at ${width}px: ${JSON.stringify(result)}`);
    assert(result.pText.length > 0 && result.pBottom > 0 && result.pTop < result.viewportHeight,
      `[${engine}] the first viewport at ${width}px shows no prose before the demo frame: ${JSON.stringify(result)}`);
  });
}

// A docs page whose demo window takes the right half leaves the text too little margin for a
// section title beside it at 1440: the contents ruler stays up there, and its titles open over the
// text on the page's colour, so the page keeps a contents list at rest.
async function checkContentsRulerBesideDemo(browser, engine) {
  await withPlainPage(browser, '/docs/your-folder/folders/', { width: 1440, height: 900 }, async (page) => {
    await page.evaluate(() => {
      const second = document.querySelectorAll('main h2[id]')[1];
      window.scrollTo(0, second.getBoundingClientRect().top + window.scrollY - 200);
    });
    await page.waitForTimeout(300);
    const dash = page.locator('.moss-contents-ruler a').first();
    assert(await dash.isVisible(), `[${engine}] no contents ruler on the folders page at 1440`);
    await dash.hover();
    await page.waitForTimeout(300);
    const r = await page.evaluate(() => {
      const nav = document.querySelector('.moss-contents-ruler');
      const label = nav.querySelector('.moss-contents-ruler-label');
      const box = label.getBoundingClientRect();
      const style = getComputedStyle(label);
      return {
        ruler: document.querySelector('body > header')?.dataset.ruler,
        over: nav.hasAttribute('data-over'),
        dashes: [...nav.querySelectorAll('.moss-contents-ruler-dash')].map((d) => Math.round(d.getBoundingClientRect().width)),
        opacity: style.opacity,
        background: style.backgroundColor,
        width: box.width,
        textLeft: document.querySelector('main h2[id]').getBoundingClientRect().left,
        right: box.right,
      };
    });
    assert(r.ruler === 'on', `[${engine}] header reads data-ruler=${r.ruler}, expected on: ${JSON.stringify(r)}`);
    assert(r.dashes.length >= 2 && r.dashes.every((w) => w > 0), `[${engine}] ruler dashes have no width: ${JSON.stringify(r)}`);
    assert(r.over && r.right > r.textLeft, `[${engine}] the title should open over the text: ${JSON.stringify(r)}`);
    assert(r.opacity === '1' && !/rgba\(.*, 0\)|transparent/.test(r.background) && r.width >= 96,
      `[${engine}] the open title is not legible over the text: ${JSON.stringify(r)}`);
  });
}

// h. A page with a demo frame is as wide as any other docs page, and the header, the article
// and the page turn share their left and right edges on both. The footer has no edges to share:
// its mark and its line stand centred under the article.
async function checkPageEdges(browser, engine) {
  const edges = (page) => page.evaluate(() => {
    const box = (el) => { const { left, right } = el.getBoundingClientRect(); return { left, right }; };
    return {
      parts: Object.fromEntries(Object.entries({ article: 'article', header: 'nav.main-nav', pageTurn: 'nav.moss-series-nav' })
        .map(([part, selector]) => [part, box(document.querySelector(selector))])),
      footer: [...document.querySelectorAll('footer.container > *')].map(box).filter(({ left, right }) => right > left),
    };
  });
  const read = {};
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => { read.demo = await edges(page); });
  await withPlainPage(browser, '/docs/your-folder/how-moss-works/', { width: 1440, height: 900 }, async (page) => { read.plain = await edges(page); });
  const want = read.plain.parts.article;
  for (const { parts, footer } of Object.values(read)) {
    for (const [part, { left, right }] of Object.entries(parts)) {
      assert(Math.abs(left - want.left) <= 1 && Math.abs(right - want.right) <= 1,
        `[${engine}] the ${part} does not have the docs page's edges: ${JSON.stringify(read)}`);
    }
    assert(footer.length > 0 && footer.every(({ left, right }) => Math.abs(left + right - want.left - want.right) <= 2),
      `[${engine}] the footer is not centred under the article: ${JSON.stringify(read)}`);
  }
}

// j. "Pressing Play moves nothing" (docs/reference/docs-demo.md) on the wide layout: scrollY, the opening
// paragraph, the demo frame, and the pressed button's own rect must not move by more than 1px at any
// point across the WHOLE scene, not just before/after — a mid-scene jump (a superseded
// scrollIntoView, a reflow from a result appearing) would otherwise slip between two snapshots.
// Sampled roughly every 100ms from the moment Play is pressed for `durationMs`, comfortably past the
// scene's own worst-case length under driver.js's Pace table.
//
// Sampling happens inside a requestAnimationFrame loop, not a setInterval — deliberately, not just
// for convenience. WebKit's own "focus a field inside an iframe" cross-frame reveal (demo-frame.js's
// WebKit backstop comment) briefly writes an out-of-place window.scrollY on the HOST page, which
// demo-frame.js's own scroll guard (a 'scroll' listener plus a per-frame poll) corrects before the
// next paint — confirmed by instrumenting that guard directly: across a captured failing run it read
// the correct scrollY on every single one of its ~750 rAF checks, never once observing the wrong
// value a parallel setInterval sampler caught at the same moment. setInterval fires on its own timer,
// independent of the render pipeline, so it can happen to land inside that pre-paint window and read
// a value nothing ever painted; requestAnimationFrame callbacks run at the point the render pipeline
// itself visits, so they see what a reader actually would. Proven both ways against this file's own
// unmodified guard: 8/8 clean here with the guard active, 3/3 caught here with it deliberately
// disabled (site/home/ui/demo/demo-frame.js's onWindowScroll/guardScrollFrame, temporarily gutted to their
// no-op halves) — this loop is not blind to a real, uncorrected jump, only to one already fixed
// before it rendered.
function measureStillness(page, name, durationMs) {
  return page.evaluate(({ n, duration }) => new Promise((resolve) => {
    function snap() {
      const marker = document.querySelector(`moss-demo-marker[name="${n}"]`);
      const button = marker.querySelector('button');
      const firstP = document.querySelector('article p');
      const demo = document.querySelector('moss-editor-demo');
      const pos = (el) => { const r = el.getBoundingClientRect(); return { top: r.top, left: r.left }; };
      return { scrollY: window.scrollY, firstP: pos(firstP), demo: pos(demo), button: pos(button) };
    }
    const base = snap();
    const samples = [base];
    const start = performance.now();
    document.querySelector(`moss-demo-marker[name="${n}"] button`).click();
    let lastSampleAt = start;
    function tick() {
      const now = performance.now();
      if (now - lastSampleAt >= 100) {
        lastSampleAt = now;
        samples.push(snap());
      }
      if (now - start > duration) {
        // Largest top/left drift from the baseline snapshot, across every sample — a rect "moving"
        // means either coordinate changing, so both are checked and the worse one kept.
        const maxDelta = (pick) => Math.max(...samples.map((s) => {
          const a = pick(s);
          const b = pick(base);
          return Math.max(Math.abs(a.top - b.top), Math.abs(a.left - b.left));
        }));
        resolve({
          maxScrollDelta: Math.max(...samples.map((s) => Math.abs(s.scrollY - base.scrollY))),
          maxFirstPDelta: maxDelta((s) => s.firstP),
          maxDemoDelta: maxDelta((s) => s.demo),
          maxButtonDelta: maxDelta((s) => s.button),
          sampleCount: samples.length,
        });
        return;
      }
      requestAnimationFrame(tick);
    }
    requestAnimationFrame(tick);
  }), { n: name, duration: durationMs });
}

async function checkPlayDoesNotShiftPage(browser, engine) {
  // Marker "tree", at the top of the page: a two-step scene, worst case a little over 4s.
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    const tree = await measureStillness(page, 'tree', await paceBoundMs('tree'));
    assert(
      tree.maxScrollDelta <= 1 && tree.maxFirstPDelta <= 1 && tree.maxDemoDelta <= 1 && tree.maxButtonDelta <= 1,
      `[${engine}] Play shifted the page for marker "tree": ${JSON.stringify(tree)}`,
    );
  });

  // Marker "versions", scrolled down into view first (so the demo frame is pinned/sticky — the exact
  // condition that reproduced the ~60px scrollIntoView-vs-sticky jump this check guards against):
  // the longest scene on the page, six steps.
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    await page.evaluate(() => document.querySelector('moss-demo-marker[name="versions"]').scrollIntoView({ block: 'center' }));
    await page.waitForTimeout(150);
    const v = await measureStillness(page, 'versions', await paceBoundMs('versions'));
    assert(
      v.maxScrollDelta <= 1 && v.maxFirstPDelta <= 1 && v.maxDemoDelta <= 1 && v.maxButtonDelta <= 1,
      `[${engine}] Play shifted the page for marker "versions": ${JSON.stringify(v)}`,
    );
  });
}

// The consolidated playback check: every marker on every page in DEMO_PAGES plays to 'done' with
// no load error (its own status line stays empty) and nothing at warning level or above in the
// console, within a pace-derived bound for its own scene. Replaces per-scene assertions about
// what a scene's steps specifically leave behind — docs/reference/docs-demo.md's own module boundary already
// keeps a scene's *effect* out of player.js/demo-frame.js's concern, so this checks only what the
// demo frame contract promises for every scene: it plays, and it settles back to Play.
// Fields moss declares without a label, in the app too. Delete this when they have one.
const UNNAMED_FIELDS = /Missing chip label key: chip\.(color|members|syndicate)\.label/;
async function checkEveryMarkerPlaysToDone(browser, engine) {
  const problems = [];
  // A window, composer, settings or analytics scene plays in its own frame, which the rows below check.
  const editorPages = [];
  for (const { path, markers: all } of DEMO_PAGES) {
    const markers = [];
    for (const name of all) if (((await sceneData(name)).surface ?? 'editor') === 'editor') markers.push(name);
    if (markers.length) editorPages.push({ path, markers });
  }
  for (const { path, markers } of editorPages) for (const width of [1440, 1100, 390]) {
    await withPage(browser, path, { width, height: 900 }, async (page) => {
      // The demo warns on a command it has no answer for, and the editor on a label it lacks.
      const complaints = [];
      page.on('pageerror', (e) => complaints.push(e.message));
      page.on('console', (m) => { if ((m.type() === 'warning' || m.type() === 'error') && !UNNAMED_FIELDS.test(m.text())) complaints.push(`${m.text()} (${m.location().url})`); });
      await page.reload({ waitUntil: 'load' });
      await waitEditorReady(page);
      const playScene = async (name) => {
        await clickMarker(page, name);
        // The marker's own Play/Stop text is localized per page (strings.js) — zh-hant reads
        // "播放"/"停止", not "Play"/"Stop" — so this reads moss-editor-demo's own `phase` property
        // instead of button text: locale-independent, and it is what the button's text already
        // derives from. Waits for 'playing' first, proving the click actually took effect, before
        // waiting for it to leave that phase — the same two-phase shape as the button-text version
        // this replaces, so a click that never registers still fails loudly instead of the first
        // wait passing trivially (the button/phase reads exactly its pre-click state until then).
        await page.waitForFunction((n) => {
          const demo = document.querySelector('moss-editor-demo');
          return demo.load?.name === n && demo.phase === 'playing';
        }, name, { timeout: 5000 });
        const bound = await paceBoundMs(name);
        await page.waitForFunction((n) => {
          const demo = document.querySelector('moss-editor-demo');
          return demo.load?.name === n && demo.phase !== 'playing' && demo.phase !== 'loading';
        }, name, { timeout: bound });
        const phase = await page.evaluate(() => document.querySelector('moss-editor-demo').phase);
        const status = await page.evaluate((n) => document.querySelector(`moss-demo-marker[name="${n}"] .moss-demo-marker__status`)?.textContent ?? '', name);
        assert(phase === 'done', `[${engine}] ${path}: marker "${name}" ended in phase "${phase}", not done`);
        assert(status === '', `[${engine}] ${path}: marker "${name}" reported a load error: "${status}"`);
      };
      for (const name of markers) {
        await playScene(name).catch((e) => complaints.push(e.message));
        if (complaints.length) problems.push(`${path} ${name} at ${width}px: ${[...new Set(complaints.splice(0))].join(' | ')}`);
      }
    });
  }
  assert(problems.length === 0, `[${engine}] ${problems.length} scenes went wrong\n  ${problems.join('\n  ')}`);
}

// ---- The live window (<moss-window-demo>): one test per row of docs/reference/docs-demo-interactions.md.

const WINDOW_SCENE = 'write-and-preview';
const WINDOW_WIDTH = Number(process.env.WINDOW_WIDTH ?? 1280); // `WINDOW_WIDTH=390` runs every row on a phone
// The window is one iframe, the app's shell, holding the editor's iframe and the preview's.
const SHELL_FRAME = 'moss-window-demo iframe';
const editorFrame = (page) => page.frameLocator(SHELL_FRAME).frameLocator('#moss-docs-editor');
const previewFrame = (page) => page.frameLocator(SHELL_FRAME).frameLocator('#moss-preview-iframe');
const WINDOW_LOCALES = ['en', 'zh-hans', 'zh-hant'];

// Runs in the page: the window's parts, each undefined until it has loaded, and the test's `arg`.
function windowParts(arg) {
  const el = document.querySelector('moss-window-demo');
  const shell = el?.querySelector('iframe');
  const shellDoc = shell?.contentDocument;
  const editor = shellDoc?.getElementById('moss-docs-editor');
  const host = shellDoc?.getElementById('moss-preview-iframe');
  const hostDoc = host?.contentDocument;
  const pane = hostDoc?.querySelector('iframe');
  return {
    el, shell, shellDoc, editor, host, hostDoc, pane, arg,
    editorText: editor?.contentWindow?.__editor?.text ?? '',
    paneText: pane?.contentDocument?.body?.innerText ?? '',
  };
}
/** Runs `fn` in the page over windowParts(arg). */
async function inWindow(page, fn, arg) {
  const parts = await page.evaluateHandle(windowParts, arg);
  try {
    return await parts.evaluate(fn);
  } finally {
    await parts.dispose();
  }
}

const windowPath = (locale) => livePath(WINDOW_SCENE, locale);

// The window's state as a reader sees it: what the editor holds, what the preview's page shows.
const windowState = (page) => inWindow(page, ({ el, shell, editor, host, hostDoc, pane, editorText, paneText }) => {
  const note = hostDoc?.querySelector('.note');
  return {
    phase: el.phase,
    live: 'live' in el.dataset,
    shellSrc: shell?.getAttribute('src') ?? null,
    previewSrc: host?.getAttribute('src') ?? null,
    editor: editorText,
    paneText,
    path: hostDoc?.documentElement?.dataset.path ?? null,
    rendered: Number(hostDoc?.documentElement?.dataset.rendered ?? 0),
    note: note && !note.hidden ? note.textContent : '',
    theme: hostDoc?.documentElement?.dataset.theme ?? null,
    paneTheme: pane?.contentDocument?.documentElement?.dataset.theme ?? null,
    editorTheme: editor?.contentDocument?.documentElement?.dataset.theme ?? null,
  };
});

/** Polls `test` over windowParts(arg) until it holds. */
async function waitWindow(page, test, arg, timeout = 30000) {
  for (const end = Date.now() + timeout; ;) {
    const held = await inWindow(page, test, arg);
    if (held) return held;
    if (Date.now() > end) throw new Error(`waitWindow: ${timeout} ms without ${test}`);
    await page.waitForTimeout(100);
  }
}
const windowDone = (page) => waitWindow(page, ({ el }) => el.phase === 'done' && 'live' in el.dataset);

// The editor saves an edit about 800 ms after the last key, and the preview then redraws the page
// the editor has open, over any link a click opened before it. A click in the pane waits that out.
async function previewQuiet(page, quietMs = 1200) {
  let last = (await windowState(page)).rendered;
  for (let since = Date.now(); Date.now() - since < quietMs;) {
    await page.waitForTimeout(150);
    const now = (await windowState(page)).rendered;
    if (now !== last) { last = now; since = Date.now(); }
  }
}

// What the scene types first, as the preview shows it: its first line, without Markdown's marks.
async function sceneText(locale) {
  const { text } = (await sceneData(WINDOW_SCENE)).steps[0].write;
  return text[locale].trim().split('\n')[0].replace(/^[#>*-]+\s*/, '').replaceAll('*', '');
}

// `hold` keeps the theme's request for the scene back, so the window is built only when the test
// lets go, after it has scrolled away from where the window will be.
async function openWindow(browser, engine, { locale = 'en', width = WINDOW_WIDTH, settle = true, hold = false, context, prepare } = {}) {
  const path = windowPath(locale);
  assert(path, `[${engine}] no built page carries the ${WINDOW_SCENE} scene in ${locale}`);
  const page = await openPage(browser, { width, height: width < 600 ? 800 : 900 }, context);
  if (prepare) await prepare(page);
  let release = () => {};
  if (hold) {
    const gate = new Promise((resolve) => { release = resolve; });
    await page.route(`**/scenes/${WINDOW_SCENE}.json`, async (route) => { await gate; await route.continue(); });
  }
  await page.goto(new URL(path, base).href, { waitUntil: 'load' });
  if (!hold) {
    await page.waitForSelector('moss-window-demo');
    // The window loads only when it nears the viewport, as a reader scrolling to it would bring it.
    await page.evaluate(() => document.querySelector('moss-window-demo').scrollIntoView({ block: 'center' }));
  }
  if (settle) await windowDone(page);
  return { page, path, release };
}

async function withWindow(browser, engine, options, fn) {
  const opened = await openWindow(browser, engine, options);
  try {
    await fn(opened.page, opened);
  } finally {
    await opened.page.close();
  }
}

const marker = (page) => markerState(page, WINDOW_SCENE);
const editorBody = (page) => editorFrame(page).locator('.cm-content');
const paneFrame = (page) => previewFrame(page).frameLocator('iframe');
// The preview's box on the page, as far as the window shows it: on a phone the preview sits under
// the editor and runs past the window's foot.
async function previewBox(page) {
  const shell = await page.locator(SHELL_FRAME).boundingBox();
  const r = await inWindow(page, ({ host }) => host.getBoundingClientRect().toJSON());
  const y = shell.y + r.y;
  return { x: shell.x + r.x, y, width: r.width, height: Math.min(r.height, shell.y + shell.height - y) };
}
// WebKit does not scroll a sandboxed pane to a link for a click, so the test brings it into the middle first.
async function clickInPane(page, selector) {
  await inWindow(page, ({ pane, arg }) => pane.contentDocument.querySelector(arg).scrollIntoView({ block: 'center' }), selector);
  await paneFrame(page).locator(selector).first().click();
}

// Waits for a scene to be mid-typing, so a take-over has something to cut short.
// Mid-scene: the first step's heading is typed and its last line is not yet.
async function midScene(page) {
  const last = (await sceneData(WINDOW_SCENE)).steps[0].write.text.en.trim().split('\n').at(-1);
  await waitWindow(page, ({ el, editorText, arg }) => el.phase === 'playing' && editorText.includes(arg.first) && !editorText.includes(arg.last),
    { first: await sceneText('en'), last }, 30000);
}

async function typeAtEnd(page, text) {
  await editorBody(page).click();
  await page.keyboard.press('ControlOrMeta+End');
  await page.keyboard.type(text, { delay: 10 });
}

// Lighthouse's mobile profile, Slow 4G: 150 ms a round trip, 1.6 Mbps down, the CPU 4x slower.
// Responses share one downlink and are charged at their Brotli size, which is what a deploy sends.
// WebKit has no CPU throttle, so there only the network is slowed.
const SLOW_4G = { rttMs: 150, bytesPerMs: 1638.4 / 8, cpuRate: 4 };
// About 1.4x what both engines took on 2026-12-08 (10-11 s); a heavier window or a later load goes red.
const FIRST_INTERACTION_BUDGET_MS = 15000;
const wireBytes = new Map();
async function throttle(page, engine) {
  if (engine === 'chromium') await (await page.context().newCDPSession(page)).send('Emulation.setCPUThrottlingRate', { rate: SLOW_4G.cpuRate });
  let lineFreeAt = 0;
  await page.route('**/*', async (route) => {
    const url = route.request().url();
    // The beacon has its own stub, an event stream (the preview server's reload) never ends, and a
    // blob: URL (WebKit routes them) never crosses the network.
    if (!url.startsWith('http') || /\/api\/sites\/[^/]+\/beacon/.test(url) || route.request().resourceType() === 'eventsource') return route.fallback();
    const response = await route.fetch();
    const body = await response.body();
    if (!wireBytes.has(url)) wireBytes.set(url, brotliCompressSync(body, { params: { [zlibConstants.BROTLI_PARAM_QUALITY]: 5 } }).length);
    lineFreeAt = Math.max(Date.now() + SLOW_4G.rttMs, lineFreeAt) + wireBytes.get(url) / SLOW_4G.bytesPerMs;
    await new Promise((resolve) => setTimeout(resolve, lineFreeAt - Date.now()));
    await route.fulfill({ response, body });
  });
}

const WINDOW_TESTS = {
  // Half on screen starts it, once.
  async 'window-autoplay'(browser, engine) {
    const { page, release } = await openWindow(browser, engine, { settle: false, hold: true });
    try {
      await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
      release();
      await page.waitForSelector('moss-window-demo');
      await page.waitForTimeout(1500);
      const ratio = await page.evaluate(() => {
        const r = document.querySelector('moss-window-demo').getBoundingClientRect();
        return Math.max(0, Math.min(r.bottom, innerHeight) - Math.max(r.top, 0)) / r.height;
      });
      assert(ratio < 0.5, `[${engine}] the window was ${ratio.toFixed(2)} on screen at the foot of the page; the test needs it away`);
      const before = await windowState(page);
      assert(before.phase === 'loading' && !before.shellSrc, `[${engine}] the window loaded or played while off screen: ${JSON.stringify({ phase: before.phase, src: before.shellSrc })}`);
      await page.evaluate(() => document.querySelector('moss-window-demo').scrollIntoView({ block: 'center' }));
      await windowDone(page);
      assert((await windowState(page)).editor.includes((await sceneText('en')).slice(0, 12)), `[${engine}] the scene did not type once the window was on screen`);
      const typed = (await windowState(page)).editor;
      await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
      await page.waitForTimeout(600);
      await page.evaluate(() => document.querySelector('moss-window-demo').scrollIntoView({ block: 'center' }));
      await page.waitForTimeout(1500);
      const after = await windowState(page);
      assert(after.phase === 'done' && after.editor === typed, `[${engine}] scrolling back replayed the scene: ${after.phase}`);
    } finally {
      await page.close();
    }
  },

  async 'window-typing'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      const want = (await sceneText('en')).slice(0, 12);
      await waitWindow(page, ({ editorText, paneText, arg }) => editorText.includes(arg) && paneText.includes(arg), want, 15000)
        .catch(() => { throw new Error(`[${engine}] the scene's text ("${want}") did not show in both the editor and the preview`); });
    });
  },

  async 'window-replay'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await clickMarker(page, WINDOW_SCENE);
      await page.waitForFunction((n) => document.querySelector(`moss-demo-marker[name="${n}"]`).textContent.includes('Stop'), WINDOW_SCENE, { timeout: 20000 });
      await windowDone(page);
      assert((await marker(page)).button === 'Play', `[${engine}] the marker did not return to Play after the replay`);
      const want = (await sceneText('en')).slice(0, 12);
      await waitWindow(page, ({ editorText, paneText, arg }) => editorText.includes(arg) && paneText.includes(arg), want, 15000)
        .catch(() => { throw new Error(`[${engine}] the replay's text ("${want}") did not show in both the editor and the preview`); });
    });
  },

  async 'window-stop'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await clickMarker(page, WINDOW_SCENE);
      await midScene(page);
      await page.evaluate((n) => document.querySelector(`moss-demo-marker[name="${n}"] button`).click(), WINDOW_SCENE);
      await windowDone(page);
      const stopped = await windowState(page);
      await page.waitForTimeout(800);
      assert((await marker(page)).button === 'Play', `[${engine}] the marker did not read Play after Stop`);
      assert((await windowState(page)).editor === stopped.editor, `[${engine}] the editor kept typing after Stop`);
    });
  },

  async 'window-takeover-editor'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await clickMarker(page, WINDOW_SCENE);
      await midScene(page);
      // The scene keeps the editor scrolled to where it types, so most of `.cm-content` sits above
      // the window; the reader clicks the text they can see, in the editor's scroller.
      await editorFrame(page).locator('.cm-scroller').click();
      await waitWindow(page, ({ el }) => el.phase === 'done', null, 3000)
        .catch(() => { throw new Error(`[${engine}] a click in the editor did not stop the scene`); });
      const held = (await windowState(page)).editor;
      await page.waitForTimeout(800);
      assert((await windowState(page)).editor === held, `[${engine}] the scene typed on after the reader's click`);
    });
  },

  async 'window-takeover-preview'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await clickMarker(page, WINDOW_SCENE);
      await midScene(page);
      // On a phone the preview sits under the editor, below the fold while the ▶ above the window
      // is on screen: the reader scrolls down to it before they can click it.
      await page.evaluate(() => document.querySelector('moss-window-demo').scrollIntoView({ block: 'nearest', behavior: 'instant' }));
      const box = await previewBox(page);
      await page.mouse.click(box.x + box.width - 6, box.y + box.height / 2);
      await waitWindow(page, ({ el }) => el.phase === 'done', null, 3000)
        .catch(() => { throw new Error(`[${engine}] a click in the preview did not stop the scene`); });
    });
  },

  // The save-to-preview wire: what the reader types reaches the page, once for a burst of keys.
  async 'window-reader-typing'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      const word = 'Zqxkwv';
      await page.waitForTimeout(600);
      const { rendered } = await windowState(page);
      await typeAtEnd(page, `\n\n${word}`);
      await waitWindow(page, ({ paneText, arg }) => paneText.includes(arg), word, 5000)
        .catch(() => { throw new Error(`[${engine}] text the reader typed ("${word}") never reached the preview`); });
      const draws = (await windowState(page)).rendered - rendered;
      assert(draws >= 1 && draws < word.length, `[${engine}] ${word.length + 2} keystrokes drew the preview ${draws} times; a burst should draw it once or twice`);
    });
  },

  async 'window-link-inside'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      const url = page.url();
      await previewQuiet(page);
      const first = await windowState(page);
      await clickInPane(page, 'a.breadcrumb-segment');
      await waitWindow(page, ({ hostDoc, arg }) => hostDoc.documentElement.dataset.path !== arg, first.path, 8000)
        .catch(() => { throw new Error(`[${engine}] a link in the preview did not open its page in the pane (still ${first.path})`); });
      assert(page.url() === url, `[${engine}] a link in the preview navigated the docs page to ${page.url()}`);
    });
  },

  async 'window-link-outside'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      const url = page.url();
      await typeAtEnd(page, '\n\n[Away](https://example.com/)');
      await waitWindow(page, ({ pane }) => !!pane?.contentDocument?.querySelector('a[href^="https://example.com"]'), null, 5000);
      await previewQuiet(page);
      const { path } = await windowState(page);
      await clickInPane(page, 'a[href^="https://example.com"]');
      await waitWindow(page, ({ hostDoc }) => !hostDoc.querySelector('.note').hidden, null, 3000)
        .catch(() => { throw new Error(`[${engine}] a link out of the folder showed no note`); });
      const after = await windowState(page);
      assert(after.path === path && page.url() === url, `[${engine}] a link out of the folder moved the pane (${after.path}) or the page (${page.url()})`);
    });
  },

  async 'window-pane-scripts'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await typeAtEnd(page, '\n\n<script>document.documentElement.dataset.ran = "script"</script><img src="x:" onerror="document.documentElement.dataset.ran = \'onerror\'">\n\nAfter the scripts.');
      await waitWindow(page, ({ paneText }) => paneText.includes('After the scripts.'), null, 8000);
      await page.waitForTimeout(500);
      const ran = await inWindow(page, ({ pane }) => pane.contentDocument.documentElement.dataset.ran ?? null);
      assert(ran === null, `[${engine}] a script typed into the page ran in the preview (${ran})`);
    });
  },

  async 'window-theme'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      for (const theme of ['dark', 'light']) {
        await page.evaluate((t) => { document.documentElement.dataset.theme = t; }, theme);
        await waitWindow(page, ({ editor, hostDoc, pane, arg }) => editor.contentDocument.documentElement.dataset.theme === arg
          && hostDoc.documentElement.dataset.theme === arg && pane.contentDocument.documentElement.dataset.theme === arg, theme, 5000)
          .catch(async () => { throw new Error(`[${engine}] the window did not follow the page to ${theme}: ${JSON.stringify(await windowState(page))}`); });
      }
    });
  },

  async 'window-locale'(browser, engine) {
    for (const locale of WINDOW_LOCALES) {
      await withWindow(browser, engine, { locale }, async (page) => {
        const want = (await sceneText(locale)).slice(0, 6);
        await waitWindow(page, ({ editorText, paneText, arg }) => editorText.includes(arg) && paneText.includes(arg), want, 15000)
          .catch(() => { throw new Error(`[${engine}] ${locale}: its scene text ("${want}") did not show in the editor and preview`); });
        const state = await windowState(page);
        assert(locale === 'en' || state.previewSrc.includes(`lang=${locale}`), `[${engine}] ${locale}: the preview loaded ${state.previewSrc}`);
        const labels = await page.evaluate(() => [...document.querySelectorAll('moss-window-demo iframe')].map((f) => f.title));
        assert(locale === 'en' || labels.every((t) => /[一-鿿]/.test(t)), `[${engine}] ${locale}: frame titles are not in that language: ${labels.join(' | ')}`);
      });
    }
  },

  async 'window-hold-load'(browser, engine) {
    const saveData = () => Object.defineProperty(navigator, 'connection', { value: { saveData: true }, configurable: true });
    for (const [name, options] of [['reduced motion', { context: { reducedMotion: 'reduce' } }], ['Save-Data', { prepare: (page) => page.addInitScript(saveData) }]]) {
      const { page } = await openWindow(browser, engine, { ...options, settle: false });
      try {
        await page.evaluate(() => document.querySelector('moss-window-demo').scrollIntoView({ block: 'center' }));
        await page.waitForTimeout(2000);
        const held = await windowState(page);
        assert(!held.shellSrc && held.phase === 'loading', `[${engine}] ${name}: the window loaded before Play: ${JSON.stringify({ phase: held.phase, src: held.shellSrc })}`);
        await clickMarker(page, WINDOW_SCENE);
        await windowDone(page);
        assert((await windowState(page)).editor.includes((await sceneText('en')).slice(0, 12)), `[${engine}] ${name}: Play did not write the scene`);
      } finally {
        await page.close();
      }
    }
  },

  // A real press, as a reader makes it: the still must not cover the marker or take the click.
  async 'window-hold-load-play'(browser, engine) {
    const saveData = () => Object.defineProperty(navigator, 'connection', { value: { saveData: true }, configurable: true });
    for (const [name, options] of [['reduced motion', { context: { reducedMotion: 'reduce' } }], ['Save-Data', { prepare: (page) => page.addInitScript(saveData) }]]) {
      const { page } = await openWindow(browser, engine, { ...options, settle: false });
      try {
        const requested = [];
        page.on('request', (r) => { if (/moss_bindings|app-editor|app-preview/.test(r.url())) requested.push(r.url()); });
        await page.waitForTimeout(1000);
        assert(requested.length === 0 && !(await windowState(page)).live, `[${engine}] ${name}: the window loaded before Play: ${requested.join(' ')}`);
        await page.locator(`moss-demo-marker[name="${WINDOW_SCENE}"] button`).click({ timeout: 5000 })
          .catch((e) => { throw new Error(`[${engine}] ${name}: the Play marker could not be pressed (${e.message.split('\n')[0]})`); });
        await windowDone(page);
        assert(requested.some((u) => /app-editor/.test(u)) && requested.some((u) => /moss_bindings/.test(u)), `[${engine}] ${name}: the editor and engine were not requested after Play`);
      } finally {
        await page.close();
      }
    }
  },

  // Scroll the window on screen at 390 on Slow 4G, then click in the editor and type: the time until
  // the key is in the editor is what a phone reader waits.
  async 'window-first-interaction'(browser, engine) {
    const { page } = await openWindow(browser, engine, { width: 390, settle: false, prepare: (p) => throttle(p, engine) });
    try {
      const started = Date.now();
      await page.evaluate(() => document.querySelector('moss-window-demo').scrollIntoView({ block: 'center' }));
      await waitWindow(page, ({ el, editor }) => el.phase === 'playing' && editor?.contentDocument?.querySelector('.cm-content'), null, 120000);
      await editorBody(page).click({ force: true });
      await page.keyboard.press('ControlOrMeta+End');
      await page.keyboard.type('Q');
      await waitWindow(page, ({ editorText }) => editorText.endsWith('Q'), null, 30000);
      const ms = Date.now() - started;
      console.log(`  [${engine}] first interaction at 390 on Slow 4G: ${ms} ms`);
      assert(ms <= FIRST_INTERACTION_BUDGET_MS, `[${engine}] first interaction took ${ms} ms, over ${FIRST_INTERACTION_BUDGET_MS}`);
    } finally {
      await page.close();
    }
  },
  // The ▶ ends the sentence that introduces the window, in every language, and the window follows it.
  async 'window-marker-inline'(browser, engine) {
    for (const locale of WINDOW_LOCALES) {
      await withWindow(browser, engine, { locale, settle: false }, async (page) => {
        await page.waitForSelector(`moss-demo-marker[name="${WINDOW_SCENE}"]`);
        const at = await page.evaluate((name) => {
          const marker = document.querySelector(`moss-demo-marker[name="${name}"]`);
          const p = marker.closest('p');
          const win = document.querySelector('moss-window-demo');
          return {
            words: p ? p.textContent.replace(marker.textContent, '').trim().length : 0,
            last: p?.lastElementChild === marker,
            windowAfter: !!p && !!(p.compareDocumentPosition(win) & Node.DOCUMENT_POSITION_FOLLOWING),
          };
        }, WINDOW_SCENE);
        assert(at.words > 0 && at.last && at.windowAfter, `[${engine}] ${locale}: the ▶ is not at the end of the sentence above the window: ${JSON.stringify(at)}`);
      });
    }
  },
  async 'window-narrow'(browser, engine) {
    const { page } = await openWindow(browser, engine, { width: 390, settle: false });
    try {
      await waitWindow(page, ({ host }) => Boolean(host));
      const layout = await inWindow(page, ({ shellDoc, editor, host }) => ({
        stacked: host.getBoundingClientRect().top >= editor.getBoundingClientRect().bottom - 1,
        overflow: document.documentElement.scrollWidth - innerWidth,
        inner: shellDoc.documentElement.scrollWidth - shellDoc.documentElement.clientWidth,
      }));
      assert(layout.stacked && layout.overflow <= 1 && layout.inner <= 1, `[${engine}] at 390px the window is not stacked without sideways scroll: ${JSON.stringify(layout)}`);
      await windowDone(page);
      const box = await previewBox(page);
      assert(box.y < 800 && box.y + box.height > 0, `[${engine}] at 390px the preview did not come into view while the scene typed`);
      await waitWindow(page, ({ paneText, arg }) => paneText.includes(arg), (await sceneText('en')).slice(0, 12), 8000)
        .catch(() => { throw new Error(`[${engine}] at 390px the preview does not show the typed text`); });
    } finally {
      await page.close();
    }
  },

  // The shipped divider: a drag moves the split both ways, and the release ends it.
  async 'window-divider-drag'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await page.locator('moss-window-demo').scrollIntoViewIfNeeded();
      const split = () => inWindow(page, ({ shellDoc }) => ({
        editor: Math.round(shellDoc.getElementById('moss-docs-editor').getBoundingClientRect().width),
        divider: shellDoc.getElementById('moss-webview-divider').getBoundingClientRect().toJSON(),
        dragging: shellDoc.body.classList.contains('divider-dragging'),
        stacked: shellDoc.body.classList.contains('docs-window-stacked'),
      }));
      const start = await split();
      if (start.stacked) {
        assert(start.divider.width === 0, `[${engine}] the stacked window still shows the divider`);
        return;
      }
      const drag = async (by) => {
        const shell = await page.locator(SHELL_FRAME).boundingBox();
        const { divider } = await split();
        const x = shell.x + divider.x + divider.width / 2;
        const y = shell.y + shell.height / 2;
        await page.mouse.move(x, y);
        await page.mouse.down();
        for (let i = 1; i <= 12; i++) await page.mouse.move(x + (by * i) / 12, y);
        await page.mouse.up();
        await page.waitForTimeout(300);
        return split();
      };
      const left = await drag(-120);
      assert(Math.abs(left.editor - (start.editor - 120)) <= 2 && !left.dragging, `[${engine}] dragging the divider 120px left: ${JSON.stringify({ from: start.editor, to: left.editor, dragging: left.dragging })}`);
      const right = await drag(200);
      assert(Math.abs(right.editor - (left.editor + 200)) <= 2 && !right.dragging, `[${engine}] dragging the divider 200px right: ${JSON.stringify({ from: left.editor, to: right.editor, dragging: right.dragging })}`);
    });
  },

  // The preview follows the editor's scroll, one way, as in the app: a line far down comes up in the
  // pane, and the editor's end brings the pane to its own end.
  async 'window-scroll-sync'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await page.locator('moss-window-demo').scrollIntoViewIfNeeded();
      const last = 'Paragraph 60 of a long page.';
      await typeAtEnd(page, '\n\n');
      await page.keyboard.insertText(Array.from({ length: 60 }, (_, i) => `Paragraph ${i + 1} of a long page.`).join('\n\n'));
      await waitWindow(page, ({ paneText, arg }) => paneText.includes(arg), last);
      await previewQuiet(page);
      const box = await editorFrame(page).locator('.cm-scroller').boundingBox();
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      const wheel = async (dy) => {
        for (let i = 0; i < 10; i++) await page.mouse.wheel(0, dy / 10);
        await page.waitForTimeout(1500); // the editor waits out the scroll, the pane scrolls smoothly
      };
      const seen = () => inWindow(page, ({ editor, pane }) => {
        const scroller = editor.contentDocument.querySelector('.cm-scroller');
        const top = scroller.getBoundingClientRect().top;
        const line = [...editor.contentDocument.querySelectorAll('.cm-line')]
          .find((l) => l.getBoundingClientRect().top >= top && l.textContent.trim())?.textContent;
        const win = pane.contentWindow;
        const el = line && [...pane.contentDocument.querySelectorAll('p')].find((p) => p.textContent.trim() === line);
        return {
          line,
          at: el ? Math.round(el.getBoundingClientRect().top) : null,
          height: win.innerHeight,
          scrollY: Math.round(win.scrollY),
          end: Math.round(pane.contentDocument.documentElement.scrollHeight - win.innerHeight),
        };
      });
      await page.keyboard.press('ControlOrMeta+Home');
      await page.waitForTimeout(500);
      await wheel(2200); // past the scene's own lines, into the paragraphs
      const mid = await seen();
      assert(mid.line && mid.scrollY > 0 && mid.at !== null && mid.at >= -8 && mid.at <= mid.height * 0.6,
        `[${engine}] scrolling the editor to a line far down: the pane did not bring it up ${JSON.stringify(mid)}`);
      await wheel(40000);
      const end = await seen();
      assert(end.end > 0 && Math.abs(end.scrollY - end.end) <= 2, `[${engine}] scrolling the editor to its end: the pane is not at its own end ${JSON.stringify(end)}`);

      // A link clicked in the pane opens another page there while the editor keeps its file:
      // the editor's scroll no longer moves the pane, as in the app.
      const own = (await windowState(page)).path;
      await clickInPane(page, 'a.breadcrumb-segment');
      await waitWindow(page, ({ hostDoc, arg }) => hostDoc.documentElement.dataset.path !== arg, own, 8000);
      await previewQuiet(page);
      const other = await seen();
      assert(other.end > 0, `[${engine}] the page the link opens is too short to show a stray scroll ${JSON.stringify(other)}`);
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await wheel(-3000);
      await wheel(40000); // the editor at its end asks the pane for its own end
      const after = await seen();
      assert(Math.abs(after.scrollY - other.scrollY) <= 2,
        `[${engine}] the pane shows another page, yet the editor's scroll moved it from ${other.scrollY} to ${after.scrollY}`);
    });
  },

  // A press the stub refuses says so beside the control, inside the window, until the next input.
  async 'window-refusal'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await page.locator('moss-window-demo').scrollIntoViewIfNeeded();
      const publish = page.frameLocator(SHELL_FRAME).locator('.moss-publish-button');
      if (!(await publish.isVisible())) return; // stacked: the window shows no app controls
      await publish.click();
      const note = () => inWindow(page, ({ shellDoc }) => {
        const shown = shellDoc.querySelector('.docs-window-refusal');
        const control = shellDoc.querySelector('.moss-publish-button').getBoundingClientRect();
        const r = shown?.getBoundingClientRect();
        const view = shellDoc.documentElement;
        return shown && {
          text: shown.textContent,
          inside: r.left >= 0 && r.top >= 0 && r.right <= view.clientWidth && r.bottom <= view.clientHeight,
          gap: Math.max(r.top - control.bottom, control.top - r.bottom, r.left - control.right, control.left - r.right),
        };
      });
      const want = string('en', 'refusedPublish');
      const seen = await note();
      assert(seen && seen.text === want && seen.inside && seen.gap <= 12, `[${engine}] pressing Publish: ${JSON.stringify(seen)}`);
      // A refusal no press caused, as a pane's background call posts it, earns no note of its own.
      await editorBody(page).evaluate((el) => el.ownerDocument.defaultView.parent.postMessage({ mossRefusal: { cmd: 'poll', kind: 'in-app' } }, location.origin));
      await page.waitForTimeout(300);
      const notes = await inWindow(page, ({ shellDoc }) => shellDoc.querySelectorAll('.docs-window-refusal').length);
      assert(notes === 1 && (await note())?.text === want, `[${engine}] a background refusal after the press: ${notes} notes, ${JSON.stringify(await note())}`);
      await page.waitForTimeout(3000);
      assert((await note())?.text === want, `[${engine}] the note went before the reader's next input`);
      await editorBody(page).click();
      assert(!(await note()), `[${engine}] the note stayed after a click in the editor`);
    });
  },

  // A pane posts its refusal to the window, which shows the note beside the control inside the pane.
  // The preview sits right of the editor, so only a note placed through the pane's offset lands by it.
  async 'window-refusal-pane'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await page.locator('moss-window-demo').scrollIntoViewIfNeeded();
      if (await inWindow(page, ({ shellDoc }) => shellDoc.body.classList.contains('docs-window-stacked'))) return;
      // A click would land in the page inside; the press goes to the pane's own frame element.
      const control = previewFrame(page).locator('iframe');
      await control.dispatchEvent('pointerdown');
      await control.evaluate((el) => el.ownerDocument.defaultView.parent.postMessage({ mossRefusal: { cmd: 'open_external', kind: 'open-external' } }, location.origin));
      const seen = await waitWindow(page, ({ shellDoc, host, pane }) => {
        const shown = shellDoc.querySelector('.docs-window-refusal');
        if (!shown) return null;
        const outer = host.getBoundingClientRect();
        const c = pane.getBoundingClientRect();
        const r = shown.getBoundingClientRect();
        const top = outer.top + c.top;
        const left = outer.left + c.left;
        const middle = (r.left + r.right) / 2;
        return { text: shown.textContent, gap: Math.max(r.top - (top + c.height), top - r.bottom), over: middle >= left && middle <= left + c.width };
      }, undefined, 5000);
      assert(seen.text === string('en', 'refusedOpenExternal') && seen.gap >= 0 && seen.gap <= 12 && seen.over, `[${engine}] a refusal from the preview pane: ${JSON.stringify(seen)}`);
    });
  },

  async 'window-app-controls'(browser, engine) {
    await withWindow(browser, engine, {}, async (page) => {
      await page.locator('moss-window-demo').scrollIntoViewIfNeeded();
      const shell = page.frameLocator(SHELL_FRAME);
      if (!(await shell.locator('.moss-control-panel').isVisible())) return; // stacked: the window shows no app controls
      const want = string('en', 'onlyInApp');
      for (const selector of ['#moss-settings-button', '.moss-syndication-button-primary', '#moss-add-plugin-button', '#moss-edit-button', '.moss-device-toggle']) {
        await shell.locator(selector).click();
        const seen = await inWindow(page, ({ shellDoc, arg }) => {
          const shown = shellDoc.querySelector('.docs-window-refusal');
          const c = shellDoc.querySelector(arg).getBoundingClientRect();
          const r = shown?.getBoundingClientRect();
          return shown && { text: shown.textContent, gap: Math.max(r.top - c.bottom, c.top - r.bottom, r.left - c.right, c.left - r.right) };
        }, selector);
        assert(seen && seen.text === want && seen.gap <= 12, `[${engine}] pressing ${selector}: ${JSON.stringify(seen)}`);
      }
    });
  },

  // Page blocks tells the reader to choose Grid from the + menu, so the demo's menu must be the app's.
  async 'editor-insert-menu'(browser, engine) {
    const catalog = readFileSync(new URL('../packages/moss-ui/src/ui/editor/cm-shortcode-catalog.ts', import.meta.url), 'utf8');
    const gridLabel = (locale) => catalog.slice(catalog.indexOf(locale === 'en' ? 'en: {' : `'${locale}': {`)).match(/'slash\.grid\.label': '([^']+)'/)[1];
    const pageOf = (locale) => livePath('insert-block', locale);
    for (const locale of ['en', 'zh-hans']) {
      const path = pageOf(locale);
      assert(path, `[${engine}] no ${locale} page carries the insert-block demo`);
      for (const width of [1280, 390]) for (const colorScheme of ['light', 'dark']) {
        // The sheet is for a touch screen: the 390 case is a phone, so it has touch.
        const page = await openPage(browser, { width, height: 900 }, { colorScheme, hasTouch: width === 390 });
        try {
          await page.goto(new URL(path, base).href, { waitUntil: 'load' });
          await page.waitForSelector('moss-editor-demo iframe', { state: 'attached' });
          await page.evaluate(() => document.querySelector('moss-editor-demo').scrollIntoView({ block: 'center' }));
          await waitEditorReady(page, 30000);
          const editor = page.frameLocator('moss-editor-demo iframe');
          await editor.locator('.cm-content').click();
          await page.keyboard.press('ControlOrMeta+End');
          await page.keyboard.press('Enter');
          await page.keyboard.press('Enter');
          await editor.locator('.cm-plus').first().click();
          await editor.locator('.cm-slash-menu').waitFor();
          // The menu is attached a frame before the editor's measure pass places it.
          await editor.locator('.cm-slash-menu[data-placement="sheet"], .cm-slash-menu[style*="top"]').waitFor();
          const seen = await page.evaluate(() => {
            const frame = document.querySelector('moss-editor-demo iframe');
            const f = frame.getBoundingClientRect();
            const menu = frame.contentDocument.querySelector('.cm-slash-menu');
            const m = menu.getBoundingClientRect();
            return {
              sheet: menu.dataset.placement === 'sheet',
              rows: [...frame.contentDocument.querySelectorAll('.cm-slash-menu-item-label')].map((e) => e.textContent),
              inside: m.left >= 0 && m.top >= 0 && m.right <= f.width + 0.5 && m.bottom <= f.height + 0.5,
              frameInView: f.left >= 0 && f.right <= innerWidth + 0.5,
              overflow: document.documentElement.scrollWidth > innerWidth,
            };
          });
          const where = `[${engine}] ${path} at ${width}px ${colorScheme}`;
          assert(seen.rows.includes(gridLabel(locale)), `${where}: the + menu has no ${gridLabel(locale)} row: ${JSON.stringify(seen.rows)}`);
          assert(!seen.rows.some((r) => /Columns|分栏|分欄/.test(r)), `${where}: the + menu still names Columns: ${JSON.stringify(seen.rows)}`);
          assert(seen.rows.length <= 7, `${where}: the + menu opens on ${seen.rows.length} rows, not at most seven`);
          assert(seen.inside && seen.frameInView && !seen.overflow, `${where}: the menu or its frame leaves the page: ${JSON.stringify(seen)}`);
          // The phone sheet is for a phone: at 1280 the frame is narrower than the app's breakpoint, but the screen is not.
          assert(seen.sheet === (width === 390), `${where}: the + menu opens as ${seen.sheet ? 'the phone sheet' : 'a dropdown'}`);
        } finally {
          await page.close();
        }
      }
    }
  },

  // The Plugins page's Settings: its scene walks the gear, App Settings and Preview features back to
  // the catalog, which then lists the preview plugins; adding one asks to trust the folder, and
  // Trust is refused beside the button. Read at each width, theme and language.
  async 'window-plugins-gate'(browser, engine) {
    const SCENE = 'settings-preview-features';
    for (const locale of ['en', 'zh-hans']) for (const width of [1280, 390]) for (const colorScheme of ['light', 'dark']) {
      const path = livePath(SCENE, locale);
      assert(path, `[${engine}] no ${locale} page links ${SCENE}`);
      const page = await openPage(browser, { width, height: 900 }, { colorScheme });
      try {
        const errors = [];
        page.on('pageerror', (e) => errors.push(e.message));
        await page.goto(new URL(path, base).href, { waitUntil: 'load' });
        await page.evaluate((theme) => { document.documentElement.dataset.theme = theme; }, colorScheme);
        await page.waitForSelector('moss-settings-demo iframe', { state: 'attached', timeout: 15000 });
        await page.locator('moss-settings-demo').scrollIntoViewIfNeeded();
        await clickMarker(page, SCENE);
        await page.waitForFunction((n) => { const el = document.querySelector('moss-settings-demo'); return el.load?.name === n && el.phase === 'done'; }, SCENE, { timeout: 60000 });
        const frame = page.frameLocator('moss-settings-demo iframe');
        const seen = await page.evaluate(() => {
          const el = document.querySelector('moss-settings-demo');
          const doc = el.querySelector('iframe').contentDocument;
          const box = el.getBoundingClientRect();
          const article = el.closest('article').getBoundingClientRect();
          return {
            tiles: doc.querySelectorAll('.moss-plugin-catalog-item:not([hidden])').length,
            channels: doc.querySelector('.moss-plugin-catalog-view[data-view="channels"]')?.getAttribute('aria-selected'),
            appSettingsClosed: doc.querySelector('.docs-app-settings-window')?.hidden,
            theme: doc.documentElement.dataset.theme,
            lang: doc.querySelector('.moss-settings-tabs-bridge-label')?.textContent,
            inside: box.left >= article.left - 1 && box.right <= article.right + 1 && box.right <= innerWidth,
            pageScrolls: document.documentElement.scrollWidth > innerWidth,
            modalFits: (() => { const m = doc.querySelector('.moss-modal--settings.visible')?.getBoundingClientRect(); return !!m && m.left >= 0 && m.right <= doc.documentElement.clientWidth && m.bottom <= doc.documentElement.clientHeight; })(),
          };
        });
        const where = `[${engine}] ${locale} ${width} ${colorScheme}`;
        assert(seen.tiles > 4 && seen.channels === 'true' && seen.appSettingsClosed, `${where} the scene did not end on the catalog's channels: ${JSON.stringify(seen)}`);
        assert(seen.theme === colorScheme, `${where} the frame did not follow the page's theme: ${JSON.stringify(seen)}`);
        assert(locale === 'en' ? seen.lang === 'App Settings' : seen.lang !== 'App Settings', `${where} the frame is not in the page's language: ${JSON.stringify(seen)}`);
        assert(seen.inside && !seen.pageScrolls && seen.modalFits, `${where} the frame or its modal overflows: ${JSON.stringify(seen)}`);
        await frame.locator('.moss-plugin-catalog-item[data-plugin-id="mastodon"]').click();
        await frame.locator('.moss-modal--confirm.visible [data-action="confirm"]').click();
        const note = await page.evaluate(() => document.querySelector('moss-settings-demo iframe').contentDocument.querySelector('.docs-window-refusal')?.textContent);
        assert(note === string(locale, 'onlyInApp'), `${where} Trust was not refused beside the button: ${note}`);
        assert(errors.length === 0, `${where} page errors: ${errors.join('; ')}`);
        if (width === 1280 && colorScheme === 'light' && locale === 'en' || width === 390 && colorScheme === 'dark' && locale === 'zh-hans') {
          await frame.locator('.moss-modal--confirm.visible [data-action="cancel"]').click().catch(() => {});
          const dir = process.env.DEMO_SHOTS;
          if (dir) await page.locator('moss-settings-demo').screenshot({ path: `${dir}/plugins-gate-${engine}-${locale}-${width}-${colorScheme}.png` });
        }
      } finally {
        await page.close();
      }
    }
  },
};

// The email composer on Subscribers: its scene, its two refused sends, and its fit, per language,
// width and theme.
const COMPOSER_SCENE = 'composer-send';
const COMPOSER_TESTS = {
  async 'composer-send'(browser, engine) {
    const { text } = (await sceneData(COMPOSER_SCENE)).steps[0].write;
    for (const locale of ['en', 'zh-hans']) for (const width of [1280, 390]) for (const colorScheme of ['light', 'dark']) {
      const at = `[${engine}] ${locale} ${width} ${colorScheme}`;
      const path = livePath(COMPOSER_SCENE, locale);
      assert(path, `${at}: no built page carries the ${COMPOSER_SCENE} scene`);
      const page = await openPage(browser, { width, height: 900 }, { colorScheme });
      try {
        await page.goto(new URL(path, base).href, { waitUntil: 'load' });
        const demo = page.locator('moss-composer-demo');
        await demo.scrollIntoViewIfNeeded({ timeout: 15000 });
        await clickMarker(page, COMPOSER_SCENE);
        await page.waitForFunction(() => document.querySelector('moss-composer-demo')?.phase === 'done', null, { timeout: 30000 });
        const frame = page.frameLocator('moss-composer-demo iframe');
        const seen = await page.evaluate(() => {
          const el = document.querySelector('moss-composer-demo');
          const doc = el.querySelector('iframe').contentDocument;
          const r = el.getBoundingClientRect();
          const column = el.parentElement.getBoundingClientRect();
          return {
            send: doc.querySelector('[data-action="send-now"]')?.textContent,
            recap: !!doc.querySelector('.moss-composer__recap'),
            body: doc.querySelector('.moss-composer__body .cm-content')?.textContent,
            fits: r.left >= column.left - 1 && r.right <= column.right + 1 && r.right <= innerWidth,
            pageScrolls: document.documentElement.scrollWidth > innerWidth,
            frameScrolls: doc.documentElement.scrollWidth > doc.documentElement.clientWidth,
            dark: doc.documentElement.dataset.theme === 'dark',
          };
        });
        const typed = text[locale].trim();
        assert(seen.send?.includes('248') && seen.recap && seen.body?.includes(typed), `${at}: the scene did not type and open the recap: ${JSON.stringify(seen)}`);
        assert(seen.fits && !seen.pageScrolls && !seen.frameScrolls, `${at}: the composer overflows: ${JSON.stringify(seen)}`);
        assert(seen.dark === (colorScheme === 'dark'), `${at}: the composer's theme is not the page's`);
        const want = string(locale, 'refusedSend');
        const note = () => page.evaluate(() => {
          const doc = document.querySelector('moss-composer-demo iframe').contentDocument;
          return { note: doc.querySelector('.docs-window-refusal')?.textContent ?? null, leaked: /email_send/.test(doc.body.innerText) };
        });
        await frame.locator('[data-action="recap-send"]').click();
        let after = await note();
        assert(after.note === want && !after.leaked, `${at}: Send now: ${JSON.stringify(after)}`);
        await frame.locator('[data-action="recap-back"]').click();
        await frame.locator('[data-action="send-test"]').click();
        after = await note();
        assert(after.note === want && !after.leaked, `${at}: Send test: ${JSON.stringify(after)}`);
        await frame.locator('.moss-composer__body .cm-content').click();
        await page.keyboard.type('Z');
        const body = await frame.locator('.moss-composer__body .cm-content').textContent();
        assert(body.includes('Z'), `${at}: after the refused sends, typing does not reach the letter`);
      } finally {
        await page.close();
      }
    }
  },
};

// ---- The live Comments and Analytics surfaces: one test per `live-` row of the same spec. Each plays
// its scene in every engine at 1280 and 390, light and dark, English and 简体, holds the figure
// inside the page, then hands it to the reader.

const LIVE_LOCALES = ['en', 'zh-hans'];
const livePath = (scene, locale, slug) => DEMO_PAGES.find(({ path, markers }) => markers.includes(scene)
  && (!slug || slug.test(decodeURIComponent(path)))
  && (locale === 'en' ? !/^\/zh-/.test(path) : path.startsWith(`/${locale}/`)))?.path;

/** Plays `scene` in `tag` on each width, theme and language, then runs `reader` on the page with its frame.
 * `slug` narrows the page, `locales` the languages, and `before(page, frame)` runs ahead of the play, its result
 * reaching `reader` last. */
async function eachLive(browser, engine, tag, scene, reader, { slug, locales = LIVE_LOCALES, themes = ['light', 'dark'], before } = {}) {
  for (const locale of locales) for (const width of [1280, 390]) for (const theme of themes) {
    const path = livePath(scene, locale, slug);
    assert(path, `[${engine}] no built page carries the ${scene} scene in ${locale}`);
    const at = `[${engine} ${locale} ${width} ${theme}]`;
    const page = await openPage(browser, { width, height: 900 });
    try {
      await page.goto(new URL(path, base).href, { waitUntil: 'load' });
      await page.waitForSelector(`${tag} iframe`, { state: 'attached', timeout: 15000 });
      await page.locator(tag).scrollIntoViewIfNeeded();
      await page.waitForSelector(`${tag} iframe`, { state: 'visible', timeout: 15000 });
      await page.evaluate(async (want) => {
        for (let guard = 0; document.documentElement.dataset.theme !== want && guard < 3; guard++) window.toggleTheme();
      }, theme);
      await page.locator(tag).scrollIntoViewIfNeeded();
      await page.waitForFunction((t) => document.querySelector(`${t} iframe`)?.contentDocument?.documentElement?.dataset.ready === '1', tag, { timeout: 20000 });
      const was = await before?.(page, page.frameLocator(`${tag} iframe`));
      await page.locator(`moss-demo-marker[name="${scene}"] button`).click();
      await page.waitForFunction(([t, name]) => { const el = document.querySelector(t); return el.phase === 'done' && el.load?.name === name; }, [tag, scene], { timeout: await paceBoundMs(scene) });
      const box = await page.evaluate(([t, want]) => {
        const el = document.querySelector(t);
        const r = el.getBoundingClientRect();
        const inner = el.querySelector('iframe').contentDocument;
        const view = document.documentElement;
        return {
          inside: r.left >= 0 && r.right <= view.clientWidth + 0.5 && r.width > 0,
          pageScroll: view.scrollWidth <= view.clientWidth,
          frameScroll: inner.documentElement.scrollWidth <= inner.documentElement.clientWidth,
          theme: inner.documentElement.dataset.theme === want,
          r: [Math.round(r.left), Math.round(r.width)],
        };
      }, [tag, theme]);
      assert(box.inside && box.pageScroll && box.frameScroll && box.theme, `${at} the figure: ${JSON.stringify(box)}`);
      await reader(page, page.frameLocator(`${tag} iframe`), at, locale, was);
    } finally {
      await page.close();
    }
  }
}

// The title bar's new-page button: the scene plays to done and opens a page the folder did not have.
// What the editor holds is `read`'s; `before` waits for it to exist, the reader waits for it to change.
async function editorChanged(page, read, was) {
  for (const end = Date.now() + 15000; Date.now() < end; await page.waitForTimeout(100)) {
    const now = await read(page).catch(() => null);
    if (now != null && now !== was) return now;
  }
  return null;
}
const newPageTest = (tag, scene, slug, read) => (browser, engine) => eachLive(browser, engine, tag, scene,
  async (page, frame, at, locale, was) => assert(await editorChanged(page, read, was) !== null, `${at} the ${scene} scene opened no new page`),
  { slug, locales: ['en', 'zh-hans', 'zh-hant'], before: (page) => editorChanged(page, read, null) });

const LIVE_TESTS = {
  // Every scene linked from the docs, in every language and at both widths: each press lands inside the
  // control it names, and a step that opens a page leaves the preview on the editor's page.
  async 'live-aim'(browser, engine) {
    const scenes = [...new Set(DEMO_PAGES.flatMap(({ markers }) => markers))];
    for (const scene of scenes) {
      const { surface = 'editor' } = await sceneData(scene);
      const tag = `moss-${surface}-demo`;
      await eachLive(browser, engine, tag, scene, async (page, frame, at) => {
        const faults = aimFaults(await readAim(page));
        assert(!faults.length, `${at} the ${scene} scene: ${faults.join('; ')}`);
      }, { locales: ['en', 'zh-hans', 'zh-hant'], themes: ['light'], before: (page) => watchAim(page, tag) });
    }
  },

  // The scene opens the home page's comments and marks the spam; the reader's Show and Hide act on the list.
  async 'live-comments-moderation'(browser, engine) {
    await eachLive(browser, engine, 'moss-editor-demo', 'moderate-comments', async (page, frame, at) => {
      const rows = frame.locator('.pc-bar[data-open] .pc-row');
      assert(await rows.count() === 3, `${at} the comment list shows ${await rows.count()} comments, not 3`);
      assert(await frame.locator('.pc-row.is-hidden').count() === 1 && await rows.last().evaluate((li) => li.classList.contains('is-hidden')), `${at} the scene's Spam did not hide the last comment`);
      await rows.last().locator('button').click();
      await frame.locator('.pc-row.is-hidden').waitFor({ state: 'detached', timeout: 5000 });
      await rows.first().locator('button').first().click();
      await frame.locator('.pc-row:first-child.is-hidden').waitFor({ timeout: 5000 });
    });
  },

  // The scene picks 90 days and a country; the reader's own period press redraws, another tab is refused beside it.
  async 'live-analytics-map'(browser, engine) {
    await eachLive(browser, engine, 'moss-analytics-demo', 'analytics-map', async (page, frame, at, locale) => {
      assert(await frame.locator('.moss-filter-chip').count() === 1, `${at} the country the scene pressed shows no filter`);
      assert(await frame.locator('.moss-geo-map path[data-iso2]').count() > 100, `${at} the map is not drawn`);
      await frame.locator('.moss-settings-content .moss-btn--small').first().click();
      await frame.locator('.moss-settings-content .moss-btn--small').first().and(frame.locator('.moss-btn-primary')).waitFor({ timeout: 5000 });
      await frame.locator('[role="tab"]').first().click();
      const note = frame.locator('.docs-window-refusal');
      await note.waitFor({ timeout: 5000 });
      assert(await note.textContent() === string(locale, 'onlyInApp'), `${at} the other tab's note reads ${await note.textContent()}`);
    });
  },

  'live-new-page': newPageTest('moss-window-demo', 'new-page', /\/how-moss-works\/|\/青苔如何(运作|運作)\//, (page) => inWindow(page, ({ editor }) => editor?.contentWindow?.__editor?.text ?? null)),
  'live-create-page': newPageTest('moss-editor-demo', 'create-page', /\/start-from-scratch\/|\/从空文件夹开始\/|\/從空資料夾開始\//, editorText),
};

// The spec file is the list: a row without a test, or a test without a row, is red.
const INTERACTIONS_SPEC = new URL('../docs/reference/docs-demo-interactions.md', import.meta.url);
function checkInteractionSpec() {
  const rows = [...readFileSync(INTERACTIONS_SPEC, 'utf8').matchAll(/^\| `((?:window|editor|composer|settings|live)-[a-z-]+)` \|/gm)].map(([, id]) => id);
  const tests = Object.keys({ ...WINDOW_TESTS, ...COMPOSER_TESTS, ...LIVE_TESTS });
  const problems = [
    ...rows.filter((id) => !tests.includes(id)).map((id) => `the spec row "${id}" has no test`),
    ...tests.filter((id) => !rows.includes(id)).map((id) => `the test "${id}" has no row in the spec`),
    ...rows.filter((id, i) => rows.indexOf(id) !== i).map((id) => `the spec lists "${id}" twice`),
  ];
  assert(problems.length === 0, `docs-demo-interactions.md and the window and composer tests disagree: ${problems.join('; ')}`);
}

// "How moss works" opens on a still of the moss window (the page's figure, not the live demo). It
// has to follow the reader's colour scheme and language.
const HOW_MOSS_WORKS = { en: '/docs/your-folder/how-moss-works/', 'zh-hans': '/zh-hans/docs/your-folder/how-moss-works/' };

async function withHowMossWorks(browser, lang, viewport, colorScheme, fn) {
  const page = await openPage(browser, viewport, { colorScheme });
  await page.goto(new URL(HOW_MOSS_WORKS[lang], base).href, { waitUntil: 'load' });
  try {
    await page.locator('figure.is-window').first().scrollIntoViewIfNeeded();
    await fn(page);
  } finally {
    await page.close();
  }
}

// The picture the figure shows right now, as its source and the share of it that is light.
const shownWindowStill = (page) => page.evaluate(async () => {
  const img = [...document.querySelectorAll('figure.is-window img')].find((el) => el.getClientRects().length);
  await img.decode();
  const canvas = document.createElement('canvas');
  canvas.width = img.naturalWidth;
  canvas.height = img.naturalHeight;
  const context = canvas.getContext('2d');
  context.drawImage(img, 0, 0);
  const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
  let light = 0;
  for (let i = 0; i < data.length; i += 4) if ((data[i] + data[i + 1] + data[i + 2]) / 3 > 128) light++;
  return { src: new URL(img.src).pathname, light: light / (data.length / 4) };
});

async function checkHowMossWorksWindowIsDark(browser, engine) {
  await withHowMossWorks(browser, 'en', { width: 1280, height: 900 }, 'dark', async (page) => {
    const { src, light } = await shownWindowStill(page);
    assert(light < 0.15, `[${engine}] under a dark colour scheme the window still ${src} is ${Math.round(light * 100)}% light`);
  });
}

async function checkHowMossWorksWindowFollowsLanguage(browser, engine) {
  await withHowMossWorks(browser, 'zh-hans', { width: 1280, height: 900 }, 'light', async (page) => {
    const { src } = await shownWindowStill(page);
    assert(/\.zh-hans\./.test(src), `[${engine}] the zh-hans window still is ${src}, not a Chinese one`);
  });
}

async function withBrowser(launcher, fn) {
  const browser = await launcher.launch({ headless: true });
  try {
    await fn(browser);
  } finally {
    await browser.close();
  }
}

// Every check runs whatever the ones before it found, so one run names all that is wrong.
const CHECKS = [
  checkRestState,
  checkEveryMarkerPlaysToDone,
  checkInterruptStopsPlayback,
  checkContextMenuFollowsLocale,
  checkFixturesFrameDifferentProjects,
  checkVersionsDiffShowsOwnText,
  checkRightClickHollowTiming,
  checkSecondLoadDoesNotNavigate,
  checkLoadFailureRetries,
  checkTakesTheRightHalf,
  checkStickyLayout,
  checkThemeFollowsPage,
  checkToolbarShowsOnFocusAndFits,
  checkNarrow,
  checkContentsRulerBesideDemo,
  checkPageEdges,
  checkPlayDoesNotShiftPage,
  checkInteractionSpec,
  checkHowMossWorksWindowIsDark,
  checkHowMossWorksWindowFollowsLanguage,
  ...Object.entries({ ...WINDOW_TESTS, ...COMPOSER_TESTS, ...LIVE_TESTS }).map(([id, test]) => Object.defineProperty((browser, engine) => test(browser, engine), 'name', { value: id })),
];
const only = process.env.DEMO_ONLY; // a substring of a check's name, to run a few
const failures = [];
for (const [engine, launcher] of [['chromium', playwright.chromium], ['webkit', playwright.webkit]]) {
  for (const check of CHECKS.filter((c) => !only || c.name.includes(only))) {
    await withBrowser(launcher, (browser) => check(browser, engine)).then(
      () => console.log(`ok   [${engine}] ${check.name}`),
      (error) => { failures.push(error); console.error(`FAIL [${engine}] ${check.name}: ${error.message}`); },
    );
  }
}
console.log(failures.length ? `${failures.length} checks failed` : 'all checks passed');
process.exitCode = failures.length ? 1 : 0;
