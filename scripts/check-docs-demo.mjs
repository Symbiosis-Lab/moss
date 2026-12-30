#!/usr/bin/env node
// Verifies the <moss-editor-demo>/<moss-demo-marker> pages (site/home/ui/demo) in a real browser, in
// both Chromium and WebKit. Usage:
//   PLAYWRIGHT_MODULE=/path/to/node_modules/playwright/index.mjs node scripts/check-docs-demo.mjs <preview-url>

import { loadPlaywright } from './landing-harness.mjs';
import { travelDurationMs, holdAfterResultMs } from '../site/home/ui/demo/driver.js';
import { string } from '../site/home/ui/demo/strings.js';
import { readFileSync } from 'node:fs';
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

// Pages opened without service workers.
const neverIsolated = new WeakSet();

// A published page reports its visits. The check's own go nowhere: they are not visits, and the
// counter's address may answer 404, which WebKit prints as a console error.
async function openPage(browser, viewport, options = {}) {
  const page = await browser.newPage({ viewport, ...options });
  if (options.serviceWorkers === 'block') neverIsolated.add(page);
  await page.route(/\/api\/sites\/[^/]+\/beacon/, (route) => route.fulfill({ status: 204, headers: { 'access-control-allow-origin': '*' } }));
  return page;
}

const PANEL = 'moss-editor-demo, moss-analytics-demo';
const BESIDE = '/docs/data-and-privacy/analytics/'; // the page whose panel stands beside the text

// Navigates and waits for the demo frame's iframe to exist — nothing more. The frame starts
// loading the interface as soon as it connects (see docs/reference/docs-demo.md, "the frame is
// never empty"), but that load is asynchronous, so this helper still returns before it settles.
// Callers that need editor content ready wait for that themselves, via waitEditorReady.
async function gotoDemo(browser, path, viewport, options) {
  const page = await openPage(browser, viewport, options);
  await page.goto(new URL(path, base).href, { waitUntil: 'load' });
  await page.waitForSelector(`:is(${PANEL}) iframe`);
  return page;
}

// Pairs with gotoDemo for the common shape every check below follows: open a page at a
// path and viewport, run assertions against it, close it — even if an assertion throws.
async function withPage(browser, path, viewport, fn, options) {
  const page = await gotoDemo(browser, path, viewport, options);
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

// The iframe is lazy, and WebKit starts it only once it is near the viewport.
// A page with a live window reloads itself once to become isolated, which replaces the panel.
// Without service workers that reload never comes.
async function waitEditorReady(page, timeout = 15000) {
  if (!neverIsolated.has(page)) {
    await page.waitForFunction((panel) => document.querySelector(`:is(${panel}) iframe`)
      && (crossOriginIsolated || !document.querySelector('figure[data-phase="loading"]')), PANEL, { timeout });
  }
  await page.locator(PANEL).scrollIntoViewIfNeeded();
  await page.waitForFunction((panel) => {
    const frame = document.querySelector(`:is(${panel}) iframe`);
    return frame?.contentDocument?.documentElement?.dataset.ready === '1';
  }, PANEL, { timeout });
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

    const versions = await markerState(page, 'versions');
    assert(versions.button === 'Play', `[${engine}] a marker reads something other than Play at rest: ${JSON.stringify({ versions })}`);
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
    await clickMarker(page, 'versions');
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="versions"] .moss-demo-marker__verb-text').textContent === 'Stop', null, { timeout: 5000 });
    await page.waitForTimeout(200);
    await pressKeyInEditor(page);

    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="versions"] .moss-demo-marker__verb-text').textContent === 'Play', null, { timeout: 5000 });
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
    // The version is the page without its first block, so the second block is what both hold.
    const second = liveText.split(/\n\s*\n/)[1] ?? '';
    assert(second.length > 10 && diffText.includes(second.slice(0, 30)), `[${engine}] the versions scene's diff did not show the open piece's own text: diff="${diffText.slice(0, 80)}" live="${liveText.slice(0, 80)}"`);
    // Let the scene finish so a later check never inherits an in-flight "versions" playback.
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="versions"] .moss-demo-marker__verb-text').textContent === 'Play', null, { timeout: await paceBoundMs('versions') });
  });
}

// The right-click look (docs/reference/docs-demo.md, "The pointer"): the dotted ring must be absent
// through the glide and dwell, and appear once the press lands. "versions" opens with a right-click
// whose dwell and hold are long enough to sample both sides of the press.
async function checkRightClickRingTiming(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    const samples = await page.evaluate(() => new Promise((resolve) => {
      const pointer = document.querySelector('moss-editor-demo .moss-demo__pointer');
      const out = [];
      const timer = setInterval(() => {
        out.push({ button: pointer.dataset.button ?? null, borderStyle: getComputedStyle(pointer, '::before').borderStyle });
      }, 30);
      document.querySelector('moss-demo-marker[name="versions"] button').click();
      setTimeout(() => { clearInterval(timer); resolve(out); }, 2200);
    }));
    const pressIndex = samples.findIndex((s) => s.button === 'right');
    assert(pressIndex > 0, `[${engine}] never observed the right-click press (data-button="right") while sampling: ${JSON.stringify(samples)}`);
    const beforePress = samples.slice(0, pressIndex);
    assert(beforePress.every((s) => s.borderStyle !== 'dotted'),
      `[${engine}] the dotted ring appeared before the press, during glide/dwell: ${JSON.stringify(beforePress)}`);
    const atOrAfterPress = samples.slice(pressIndex);
    assert(atOrAfterPress.some((s) => s.borderStyle === 'dotted'),
      `[${engine}] the dotted ring never appeared after the right-click press: ${JSON.stringify(atOrAfterPress)}`);
  });
}

// f. A failed scene load shows the failure line on its own marker and leaves the button reading
// Play so the reader can retry; retrying actually refetches (loadSceneData evicts a rejected
// fetch from its cache instead of caching the failure forever) rather than replaying the same
// rejection.
async function checkLoadFailureRetries(browser, engine) {
  await withPage(browser, '/docs/write/editor/', { width: 1440, height: 900 }, async (page) => {
    await waitEditorReady(page);
    let requestCount = 0;
    await page.route('**/ui/demo/scenes/versions.json', (route) => {
      requestCount += 1;
      if (requestCount === 1) route.fulfill({ status: 500, contentType: 'text/plain', body: 'boom' });
      else route.continue();
    });

    await clickMarker(page, 'versions');
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="versions"] .moss-demo-marker__status')?.textContent?.length > 0, null, { timeout: 15000 });
    const failed = await markerState(page, 'versions');
    assert(failed.status === 'The interactive editor could not load', `[${engine}] failed load did not show the failure line: ${JSON.stringify(failed)}`);
    assert(failed.button === 'Play', `[${engine}] error state does not read Play: ${JSON.stringify(failed)}`);

    await page.evaluate(() => document.querySelector('moss-demo-marker[name="versions"] button').click());
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="versions"] .moss-demo-marker__status')?.textContent === '', null, { timeout: 15000 });
    // A full iframe reload (the retry's fixture wasn't applied on the failed attempt) plus the
    // animated steps' own pace — a real machine running other sessions' browsers alongside this
    // one needs real margin over a tight ceiling.
    await page.waitForFunction(() => document.querySelector('moss-demo-marker[name="versions"] .moss-demo-marker__verb-text').textContent === 'Play', null, { timeout: await paceBoundMs('versions') });
    assert(requestCount === 2, `[${engine}] retry did not issue a fresh request (evicted-cache fix): saw ${requestCount} request(s)`);
  }, { serviceWorkers: 'block' }); // WebKit does not hand a worker's requests to page.route
}

// A page that leaves while its scene is still loading has its request cut off by the browser. Only a
// page that stays has a failure to report.
async function checkLeavingPageReportsNothing(browser, engine) {
  for (const leaves of [true, false]) {
    const page = await openPage(browser, { width: 1440, height: 900 }, { serviceWorkers: 'block' });
    const reports = [];
    let held;
    const asked = new Promise((resolve) => { held = resolve; });
    page.on('console', (m) => { if (m.text().startsWith('Could not load the moss demo frame')) reports.push(m.text()); });
    await page.route('**/ui/demo/scenes/versions.json', (route) => {
      held();
      if (!leaves) route.abort();
    }, { times: 1 });
    await page.goto(new URL('/docs/write/editor/', base).href, { waitUntil: 'domcontentloaded' });
    await asked;
    if (leaves) {
      await page.reload();
      await waitEditorReady(page);
    } else await page.waitForTimeout(500);
    assert(reports.length === (leaves ? 0 : 1), `[${engine}] a page that ${leaves ? 'left' : 'stayed'} reported ${reports.length} load failures`);
    await page.close();
  }
}

// g. Theme follows the page; toolbar appears on focus and fits; sticky never overlaps prose;
// pinned fits a 1440×800 viewport; at 390px no horizontal overflow and the demo frame follows
// the first paragraph.

// The frame takes the right half of the article from 1100 px, right after the title.
async function checkTakesTheRightHalf(browser, engine) {
  for (const width of [1100, 1440]) await withPage(browser, BESIDE, { width, height: 900 }, async (page) => {
    const at = await page.evaluate(() => {
      const article = document.querySelector('article');
      const box = article.getBoundingClientRect();
      const { paddingLeft, paddingRight } = getComputedStyle(article);
      const demo = document.querySelector('moss-analytics-demo');
      const { left, right } = demo.getBoundingClientRect();
      return { after: demo.previousElementSibling?.tagName, left, right, textLeft: box.left + parseFloat(paddingLeft), textRight: box.right - parseFloat(paddingRight) };
    });
    assert(at.after === 'H1', `[${engine}] the demo frame does not follow the title at ${width}px: ${JSON.stringify(at)}`);
    assert(Math.abs(at.right - at.textRight) <= 1 && Math.abs(at.left - (at.textLeft + at.textRight) / 2) <= 1,
      `[${engine}] the demo frame is not the article's right half at ${width}px: ${JSON.stringify(at)}`);
  });
}

async function checkStickyLayout(browser, engine) {
  await withPage(browser, BESIDE, { width: 1440, height: 900 }, async (page) => {
    const { scrollHeight, start, inset, room } = await page.evaluate(() => {
      const demo = document.querySelector('moss-analytics-demo');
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
    for (const frac of [0, 0.12, 0.18, 0.24, 0.3, 0.4]) { // pinned for the middle four, then leaving with the article
      await page.evaluate((y) => window.scrollTo(0, y), Math.floor(scrollHeight * frac));
      await page.waitForTimeout(80);
      const rect = await page.evaluate(() => document.querySelector('moss-analytics-demo').getBoundingClientRect());
      assert(rect.right <= 1440 + 1, `[${engine}] demo frame overflowed the viewport at ${frac}: ${JSON.stringify(rect)}`);
      // Where a sticky frame belongs: at its own place, then at the inset, then at the article's end.
      const y = await page.evaluate(() => window.scrollY);
      const want = Math.min(Math.max(start - y, inset), scrollHeight - y - room);
      assert(Math.abs(rect.top - want) < 1, `[${engine}] demo frame is at ${rect.top}, not ${want}, at scroll fraction ${frac} (not actually sticky)`);
      if (want === inset) {
        pinned += 1;
        assert(rect.top >= -1 && rect.bottom <= 900 + 1, `[${engine}] demo frame left the viewport vertically at ${frac} (sticky not holding): ${JSON.stringify(rect)}`);
      }
      const overlap = await page.evaluate((demoRect) => [...document.querySelectorAll('article > :not(moss-analytics-demo)')].some((el) => {
        const r = el.getBoundingClientRect();
        return r.left < demoRect.right && r.right > demoRect.left && r.top < demoRect.bottom && r.bottom > demoRect.top;
      }), rect);
      assert(!overlap, `[${engine}] prose overlaps the demo frame at scroll fraction ${frac}`);
    }
    assert(pinned >= 4, `[${engine}] the demo frame is pinned at only ${pinned} of 6 scroll positions`);
  });

  // A shorter window: the pinned frame must still fit, its top offset present and its bottom not cut off.
  await withPage(browser, BESIDE, { width: 1440, height: 800 }, async (page) => {
    const scrollHeight = await page.evaluate(() => document.querySelector('article').getBoundingClientRect().height + document.querySelector('article').getBoundingClientRect().top + window.scrollY);
    await page.evaluate((y) => window.scrollTo(0, y), Math.floor(scrollHeight * 0.24));
    await page.waitForTimeout(150);
    const rect = await page.evaluate(() => document.querySelector('moss-analytics-demo').getBoundingClientRect());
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
  await withPlainPage(browser, '/docs/on-the-web/hosting/', { width: 1440, height: 900 }, async (page) => { read.plain = await edges(page); });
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
      const demo = document.querySelector('moss-analytics-demo');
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
  // At the top of the page, then with the marker centred and the panel pinned. The window is a short one:
  // at the top the panel reaches below it, which must not make Play scroll.
  for (const pinned of [false, true]) await withPage(browser, BESIDE, { width: 1440, height: 700 }, async (page) => {
    await waitEditorReady(page);
    if (pinned) await page.evaluate(() => document.querySelector('moss-demo-marker').scrollIntoView({ block: 'center' }));
    await page.waitForTimeout(150);
    const drift = await measureStillness(page, 'analytics-map', await paceBoundMs('analytics-map'));
    assert(
      drift.maxScrollDelta <= 1 && drift.maxFirstPDelta <= 1 && drift.maxDemoDelta <= 1 && drift.maxButtonDelta <= 1,
      `[${engine}] Play shifted the page ${pinned ? 'with the panel pinned' : 'from the top'}: ${JSON.stringify(drift)}`,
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
      await waitEditorReady(page); // the page's own reload first: WebKit cancels ours when the two meet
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

// ---- The live Comments and Analytics surfaces: one test per row of docs/reference/docs-demo-interactions.md. Each plays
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

const LIVE_TESTS = {
  // Every scene linked from the docs, in every language and at both widths: each press lands inside the
  // control it names.
  async 'live-aim'(browser, engine) {
    const scenes = [...new Set(DEMO_PAGES.flatMap(({ markers }) => markers))];
    for (const scene of scenes) {
      const { surface = 'editor' } = await sceneData(scene);
      if (surface === 'window') continue; // check-docs-window.mjs and check-docs-links.mjs play these
      const tag = `moss-${surface}-demo`;
      await eachLive(browser, engine, tag, scene, async (page, frame, at) => {
        const faults = aimFaults(await readAim(page));
        assert(!faults.length, `${at} the ${scene} scene: ${faults.join('; ')}`);
      }, { locales: ['en', 'zh-hans', 'zh-hant'], themes: ['light'], before: (page) => watchAim(page, tag) });
    }
  },

  // The scene opens the older version the sample page was given and restores it: what the window shows of
  // the page changes, and the notice names that version's day, never today's.
  async 'editor-versions-restore'(browser, engine) {
    const shown = (page) => page.evaluate(() => {
      const win = document.querySelector('moss-editor-demo iframe').contentWindow;
      return [...win.document.querySelectorAll('.cm-line')].filter((line) => {
        const r = line.getBoundingClientRect();
        return r.bottom > 0 && r.top < win.innerHeight;
      }).map((line) => line.textContent).join('\n');
    });
    await eachLive(browser, engine, 'moss-editor-demo', 'versions', async (page, frame, at, locale, was) => {
      assert(was.length > 0, `${at} the window showed no page before the scene`);
      assert(await shown(page) !== was, `${at} the versions scene restored a version that leaves the window as it was`);
      const notice = await frame.locator('body').innerText();
      assert(/Sep 15|9月 ?15/.test(notice), `${at} the notice does not name the older version's day: ${notice.slice(0, 200)}`);
    }, { locales: ['en', 'zh-hans', 'zh-hant'], themes: ['light'], before: shown });
  },

  // The scene picks 90 days and a country; the reader's own period press redraws, another tab is refused beside it.
  async 'live-analytics-map'(browser, engine) {
    await eachLive(browser, engine, 'moss-analytics-demo', 'analytics-map', async (page, frame, at, locale) => {
      assert(await frame.locator('.moss-filter-chip').count() === 1, `${at} the country the scene pressed shows no filter`);
      assert(await frame.locator('.moss-geo-map path[data-iso2]').count() > 100, `${at} the map is not drawn`);
      await frame.locator('.moss-settings-content .moss-btn--small').first().click();
      await frame.locator('.moss-settings-content .moss-btn--small').first().and(frame.locator('.moss-btn-primary')).waitFor({ timeout: 5000 });
      assert(await frame.locator('.moss-settings-tabs, .moss-settings-tabs-bridge').first().isHidden(), `${at} the settings rail shows beside the Analytics page`);
    });
  },

};

// The spec file is the list: a row without a test, or a test without a row, is red.
const INTERACTIONS_SPEC = new URL('../docs/reference/docs-demo-interactions.md', import.meta.url);
function checkInteractionSpec() {
  const rows = [...readFileSync(INTERACTIONS_SPEC, 'utf8').matchAll(/^\| `((?:editor|live)-[a-z-]+)` \|/gm)].map(([, id]) => id);
  const tests = Object.keys(LIVE_TESTS);
  const problems = [
    ...rows.filter((id) => !tests.includes(id)).map((id) => `the spec row "${id}" has no test`),
    ...tests.filter((id) => !rows.includes(id)).map((id) => `the test "${id}" has no row in the spec`),
    ...rows.filter((id, i) => rows.indexOf(id) !== i).map((id) => `the spec lists "${id}" twice`),
  ];
  assert(problems.length === 0, `docs-demo-interactions.md and its tests disagree: ${problems.join('; ')}`);
}

// On a phone the marker sits below the panel, so Play brings the panel back. The scene waits for that,
// even in a browser that drops the smooth scroll.
async function checkSceneWaitsForItsPanel(browser, engine) {
  await withPage(browser, BESIDE, { width: 390, height: 844 }, async (page) => {
    await waitEditorReady(page);
    await page.evaluate(() => {
      const scroll = Element.prototype.scrollIntoView;
      Element.prototype.scrollIntoView = function (options) { if (options?.behavior !== 'smooth') scroll.call(this, options); };
    });
    await watchAim(page, 'moss-analytics-demo');
    await page.locator('moss-demo-marker button').click();
    await page.waitForFunction(() => document.querySelector('moss-analytics-demo').phase === 'done', null, { timeout: await paceBoundMs('analytics-map') });
    const presses = await readAim(page);
    assert(presses.length > 0, `[${engine}] the scene pressed nothing`);
    assert(!aimFaults(presses).length, `[${engine}] the scene played out of sight: ${aimFaults(presses).join('; ')}`);
  });
  // On a phone held sideways the panel is taller than the screen, so it can only fill the room it has.
  // The page keeps space for its header, so a scroll to the panel leaves it that far down.
  await withPage(browser, BESIDE, { width: 844, height: 340 }, async (page) => {
    await waitEditorReady(page);
    for (const block of ['center', 'start']) {
      const { taller, waited } = await page.evaluate(async (block) => {
        const panel = document.querySelector('moss-analytics-demo');
        panel.scrollIntoView({ block, behavior: 'instant' });
        const start = performance.now();
        await panel.settleView(new AbortController().signal);
        return { taller: panel.offsetHeight > innerHeight, waited: performance.now() - start };
      }, block);
      assert(taller, `[${engine}] the panel fits an 844 x 340 screen, so this shows nothing`);
      assert(waited < 500, `[${engine}] Play waited ${Math.round(waited)} ms for a panel already at its ${block}`);
    }
  });
}

// "How moss works" opens on a still of the moss window (the page's figure, not the live demo). It
// has to follow the reader's colour scheme and language.
const HOW_MOSS_WORKS = { en: '/docs/your-folder/how-moss-works/', 'zh-hans': '/zh-hans/docs/your-folder/how-moss-works/' };

async function withHowMossWorks(browser, lang, viewport, colorScheme, fn) {
  // Without a service worker the page keeps its still: it never reloads itself to become isolated.
  const page = await openPage(browser, viewport, { colorScheme, serviceWorkers: 'block' });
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
  checkRightClickRingTiming,
  checkLoadFailureRetries,
  checkLeavingPageReportsNothing,
  checkTakesTheRightHalf,
  checkStickyLayout,
  checkThemeFollowsPage,
  checkToolbarShowsOnFocusAndFits,
  checkNarrow,
  checkPageEdges,
  checkPlayDoesNotShiftPage,
  checkSceneWaitsForItsPanel,
  checkInteractionSpec,
  checkHowMossWorksWindowIsDark,
  checkHowMossWorksWindowFollowsLanguage,
  ...Object.entries(LIVE_TESTS).map(([id, test]) => Object.defineProperty((browser, engine) => test(browser, engine), 'name', { value: id })),
];
const only = process.env.DEMO_ONLY; // a substring of a check's name, to run a few
const failures = [];
for (const engine of process.env.ENGINE ? [process.env.ENGINE] : ['chromium', 'webkit']) {
  const launcher = playwright[engine];
  for (const check of CHECKS.filter((c) => !only || c.name.includes(only))) {
    await withBrowser(launcher, (browser) => check(browser, engine)).then(
      () => console.log(`ok   [${engine}] ${check.name}`),
      (error) => { failures.push(error); console.error(`FAIL [${engine}] ${check.name}: ${error.message}`); },
    );
  }
}
console.log(failures.length ? `${failures.length} checks failed` : 'all checks passed');
process.exitCode = failures.length ? 1 : 0;
