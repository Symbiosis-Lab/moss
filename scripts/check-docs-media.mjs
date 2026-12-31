#!/usr/bin/env node
// Visit every page of the docs' guide sections in all four languages and report on every image,
// video, iframe, and embedded <moss-ui-demo> demo: whether it loaded, what size
// it rendered at, and whether the page's console/network surfaced anything.
// Run against plain compiled output as well as the deployed site, and in both
// chromium and webkit — a static-server 200 does not prove the browser painted it.
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

// Same as every other check: no URL serves the local build instead of
// requiring one. One or more URLs still run against exactly what was
// passed, unchanged — this script's own reason to take several at once
// (plain compiled output as well as the deployed site) is a second base to
// add, not a replacement for the harness's default.
const noArgs = process.argv.length <= 2;
const { baseURL, close } = noArgs ? await resolveBaseURL() : { baseURL: null, close: async () => {} };
const bases = (noArgs ? [baseURL] : process.argv.slice(2)).map(arg => new URL(arg));
const engines = await loadPlaywright();
const engineNames = (process.env.ENGINE || 'chromium,webkit').split(',');
// How long a playing video gets to climb its ladder: a few segments from a local server.
const VIDEO_CLIMB_BOUND_MS = 20000;
// How long a picture on screen gets to load.
const IMAGE_LOAD_BOUND_MS = 10000;

// Each locale's docs section roots. Pages inside are discovered by
// walking moss's own generated series-nav (prev/next), not hardcoded here,
// so a page added or removed from the collection is picked up automatically.
const roots = ['', '/de', '/zh-hans', '/zh-hant'].flatMap((locale) => ['your-folder', 'write', 'on-the-web', 'your-readers', 'make-it-yours', 'data-and-privacy'].map((section) => `${locale}/docs/${section}/`));

const attr = (tag, name) => tag.match(new RegExp(`\\b${name}\\s*=\\s*["']([^"']*)["']`, 'i'))?.[1];
const tagsWithClass = (html, cls) => [...html.matchAll(/<a\b[^>]*>/gi)].filter(t => (attr(t[0], 'class') || '').includes(cls)).map(t => t[0]);

// An error page has no media to fail on, so a wrong address must stop the walk.
async function readPage(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url} answered HTTP ${res.status}`);
  return res.text();
}

async function discoverSeries(base, rootPath) {
  // A section's index carries no moss-series-nav, so the walk starts from its
  // cards and follows prev and next from each: the nav is a chain, not a ring,
  // and reaches the pages the index does not list.
  const rootUrl = new URL(rootPath, base);
  const rootHtml = await readPage(rootUrl);
  const article = rootHtml.match(/<article\b[^>]*>[\s\S]*?<\/article>/i)?.[0] || rootHtml;
  const queue = [...new Set(tagsWithClass(article, 'moss-card').map((tag) => new URL(attr(tag, 'href'), rootUrl).href))];
  if (!queue.length) throw new Error(`${rootUrl} links to no page of its section`);
  const pages = [rootUrl.href];
  const visited = new Set(queue);
  let guard = 0;
  while (queue.length && guard++ < 100) {
    const current = queue.shift();
    pages.push(current);
    const html = await readPage(current);
    const nav = html.match(/<nav class="moss-series-nav">[\s\S]*?<\/nav>/i)?.[0];
    if (!nav) continue;
    for (const cls of ['moss-series-nav-prev', 'moss-series-nav-next']) {
      const tag = tagsWithClass(nav, cls)[0];
      const href = tag && attr(tag, 'href');
      if (!href) continue;
      const neighbor = new URL(href, current).href;
      if (!visited.has(neighbor)) { visited.add(neighbor); queue.push(neighbor); }
    }
  }
  return pages;
}

async function auditPage(page, url) {
  const consoleErrors = [];
  const failedRequests = [];
  const responses = new Map();
  const onConsole = (msg) => { if (msg.type() === 'error') consoleErrors.push(msg.text()); };
  const onPageError = (err) => consoleErrors.push(String(err));
  const onRequestFailed = (req) => failedRequests.push({ url: req.url(), failure: req.failure()?.errorText });
  const onResponse = (res) => responses.set(res.url(), res);
  page.on('console', onConsole);
  page.on('pageerror', onPageError);
  page.on('requestfailed', onRequestFailed);
  page.on('response', onResponse);
  try {
    await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 30000 });
    // Stop at each item so `loading="lazy"` media is asked for, and at a picture
    // until it has loaded or failed: a scroll that moves on can outrun WebKit.
    await page.evaluate(async (bound) => {
      const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
      for (const el of document.querySelectorAll('article img, article video, article iframe, moss-ui-demo')) {
        el.scrollIntoView({ block: 'center', behavior: 'instant' });
        await pause(60);
        if (el.complete !== false || !el.getClientRects().length) continue;
        await Promise.race([pause(bound), new Promise((done) => { for (const settled of ['load', 'error']) el.addEventListener(settled, done, { once: true }); })]);
      }
      window.scrollTo({ top: 0, behavior: 'instant' });
    }, IMAGE_LOAD_BOUND_MS);
    await page.waitForLoadState('networkidle', { timeout: 15000 }).catch(() => {});
    await page.waitForTimeout(500);
    // A ladder opens on the rung its first bandwidth guess affords and climbs
    // only while playing, so a paused click-to-play video reports that guess
    // (in WebKit, narrower than its box). Play each muted until its picture
    // fills its box or the bound runs out; `resize` fires on each rung change.
    await page.evaluate((bound) => Promise.all([...document.querySelectorAll('article video')].map((video) => new Promise((done) => {
      const sharp = () => video.videoWidth >= Math.round(video.getBoundingClientRect().width);
      if (sharp()) return done();
      const finish = () => { clearTimeout(timer); video.removeEventListener('resize', check); done(); };
      const check = () => { if (sharp()) finish(); };
      const timer = setTimeout(finish, bound);
      video.addEventListener('resize', check);
      video.muted = true;
      video.play().catch(() => {});
    }))), VIDEO_CLIMB_BOUND_MS);
    const media = await page.evaluate(() => {
      const visible = (el) => {
        const { width, height } = el.getBoundingClientRect();
        const cs = getComputedStyle(el);
        return width > 0 && height > 0 && cs.visibility !== 'hidden' && Number(cs.opacity) !== 0;
      };
      // Hidden on purpose: the twin for the other color scheme, the still a
      // running demo has replaced, a cover the theme leaves off its cards.
      const standsAside = (el) => {
        const other = ['on-dark', 'on-light'].find((c) => !el.classList.contains(c));
        if (el.matches('.on-dark, .on-light')) return [el.previousElementSibling, el.nextElementSibling].some((twin) => twin?.classList.contains(other) && visible(twin));
        const demo = el.closest('figure')?.querySelector('iframe');
        return el.closest('.moss-card-cover')?.getClientRects().length === 0 || (!!demo && demo !== el && visible(demo));
      };
      const describe = (el) => {
        const rect = el.getBoundingClientRect();
        const cs = getComputedStyle(el);
        const src = el.currentSrc || el.src || el.getAttribute('src') || null;
        return {
          tag: el.tagName.toLowerCase(),
          src,
          loading: el.getAttribute('loading'),
          naturalWidth: 'naturalWidth' in el ? el.naturalWidth : null,
          naturalHeight: 'naturalHeight' in el ? el.naturalHeight : null,
          videoWidth: 'videoWidth' in el ? el.videoWidth : null,
          videoHeight: 'videoHeight' in el ? el.videoHeight : null,
          complete: 'complete' in el ? el.complete : null,
          rect: { width: Math.round(rect.width), height: Math.round(rect.height) },
          display: cs.display,
          visibility: cs.visibility,
          opacity: cs.opacity,
          standsAside: !visible(el) && standsAside(el),
        };
      };
      const nodes = [...document.querySelectorAll('article img, article video, article iframe, moss-ui-demo')];
      return nodes.map(describe);
    });
    for (const item of media) {
      if (!item.src) continue;
      const absolute = new URL(item.src, url).href;
      const res = responses.get(absolute);
      item.httpStatus = res ? res.status() : null;
      item.contentType = res ? res.headers()['content-type'] || null : null;
      const contentLength = res?.headers()['content-length'];
      item.contentLength = contentLength ? Number(contentLength) : null;
    }
    // WebKit fires a spurious "cancelled" requestfailed for a lazy iframe it
    // ends up re-requesting and loading successfully right after (observed on
    // /docs/your-folder/import/, which embeds the same demo twice) — real
    // only if no later response for that same URL ever succeeded.
    const trulyFailed = failedRequests.filter(f => !f.url.includes('/beacon') && responses.get(f.url)?.ok() !== true);
    return { url, media, consoleErrors, failedRequests: trulyFailed };
  } finally {
    page.off('console', onConsole);
    page.off('pageerror', onPageError);
    page.off('requestfailed', onRequestFailed);
    page.off('response', onResponse);
  }
}

// A page with a moss window reloads itself once per browser session, to become
// cross-origin isolated. What was read around that reload is dropped, and a
// second tab in the same session reads the page as it stays.
async function auditSettledPage(context, url) {
  for (let visit = 0; visit < 2; visit++) {
    const page = await context.newPage();
    let navigations = 0;
    page.on('request', (req) => { if (req.isNavigationRequest() && req.frame() === page.mainFrame()) navigations++; });
    try {
      const result = await auditPage(page, url);
      if (navigations === 1) return result;
    } catch (error) {
      if (navigations < 2) throw error;
    } finally {
      await page.close();
    }
  }
  throw new Error(`${url} keeps reloading itself`);
}

const report = { bases: bases.map(String), engines: engineNames, pages: [] };
const failures = [];

// A walkthrough video replaced each screenshot gif. Two things made a video worse than the gif it
// replaced, and neither shows up as a failed request: a rendition narrower than the box it is drawn
// in (an adaptive ladder that stopped at 416 px was played in a 680 px box), and a box of a
// different shape from the picture, which crops it.
const VIDEO_SHAPE_TOLERANCE = 0.02;
// Console errors/failed requests unrelated to media are still recorded in the
// raw report above, but they are not this script's concern and would
// otherwise make it red for a reason that has nothing to do with images,
// video, or iframes. The demo documents make no `/__moss/` request,
// so no failed request of that kind is expected here.
const isMediaRelated = (text) => /\.(gif|png|jpe?g|webp|mp4|webm|mov)\b|\/ui\/|\/assets\/(animations|guides)\//i.test(text);

for (const base of bases) {
  const pageUrls = new Set();
  for (const root of roots) {
    for (const url of await discoverSeries(base, root)) pageUrls.add(url);
  }
  for (const engineName of engineNames) {
    const browser = await engines[engineName].launch();
    const unseen = new Set(roots.map((root) => new URL(root, base).href));
    try {
      for (const url of pageUrls) {
        const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
        try {
          const result = await auditSettledPage(context, url);
          result.engine = engineName;
          report.pages.push(result);
          for (const item of result.media) {
            if (item.standsAside) continue;
            for (const section of unseen) if (url.startsWith(section)) unseen.delete(section);
            const isImg = item.tag === 'img';
            const isVideo = item.tag === 'video';
            const hidden = item.display === 'none' || item.visibility === 'hidden' || Number(item.opacity) === 0;
            if (hidden) {
              failures.push({ engine: engineName, url, src: item.src, tag: item.tag, problem: 'Rendered but not visible (display/visibility/opacity)' });
              continue;
            }
            if (item.rect.width === 0 || item.rect.height === 0) {
              failures.push({ engine: engineName, url, src: item.src, tag: item.tag, problem: `Zero-size render box (${item.rect.width}x${item.rect.height})` });
              continue;
            }
            if (isImg) {
              if (item.httpStatus !== null && item.httpStatus !== 200) failures.push({ engine: engineName, url, src: item.src, problem: `HTTP ${item.httpStatus}` });
              else if (!item.complete || item.naturalWidth === 0 || item.naturalHeight === 0) failures.push({ engine: engineName, url, src: item.src, problem: `Image did not decode (complete=${item.complete}, naturalWidth=${item.naturalWidth}, naturalHeight=${item.naturalHeight})` });
            }
            if (isVideo && (item.videoWidth === 0 || item.videoHeight === 0)) {
              failures.push({ engine: engineName, url, src: item.src, problem: `Video has no decoded frame (videoWidth=${item.videoWidth}, videoHeight=${item.videoHeight})` });
            } else if (isVideo) {
              if (item.videoWidth < item.rect.width) failures.push({ engine: engineName, url, src: item.src, problem: `Video is upscaled: a ${item.videoWidth}px-wide picture drawn ${item.rect.width}px wide` });
              const shape = (item.rect.width / item.rect.height) / (item.videoWidth / item.videoHeight);
              if (Math.abs(shape - 1) > VIDEO_SHAPE_TOLERANCE) failures.push({ engine: engineName, url, src: item.src, problem: `Video is cropped: a ${item.videoWidth}x${item.videoHeight} picture in a ${item.rect.width}x${item.rect.height} box` });
            }
          }
          for (const err of result.consoleErrors) if (isMediaRelated(err)) failures.push({ engine: engineName, url, problem: `Console error: ${err}` });
          for (const req of result.failedRequests) if (isMediaRelated(req.url)) failures.push({ engine: engineName, url, problem: `Failed request: ${req.url} (${req.failure})` });
        } finally {
          await context.close();
        }
      }
    } finally {
      await browser.close();
    }
    for (const url of unseen) failures.push({ engine: engineName, url, problem: 'No media judged in this section: every guide section shows some' });
  }
}

console.log(JSON.stringify({ ...report, failures }, null, 2));
process.exitCode = failures.length ? 1 : 0;
await close();
