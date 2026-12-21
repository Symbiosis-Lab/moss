#!/usr/bin/env node
// Check the actual reading paths in a built site, without help from search or site chrome.
// Usage: node scripts/check-docs-reading-paths.mjs [url], or set DOCS_BUILD to a compiled site.
import assert from 'node:assert/strict';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const fronts = ['/docs/', '/zh-hans/docs/', '/zh-hant/docs/'];
const { baseURL, close } = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });
let browser;
try {
  const { chromium } = await loadPlaywright();
  browser = await chromium.launch();
  const page = await browser.newPage();
  const sitemap = await page.goto(new URL('sitemap.xml', baseURL).href);
  assert.equal(sitemap.status(), 200, 'the docs need their built sitemap');
  const pages = new Map(await page.evaluate(async (fronts) => {
    const parser = new DOMParser();
    const sitePath = (href, base) => new URL(href, base).pathname.replace(/\/index\.html$/, '/').replace(/\/?$/, '/');
    const listings = parser.parseFromString(await (await fetch(location.href)).text(), 'application/xml');
    const paths = Array.from(listings.querySelectorAll('loc'), el => sitePath(el.textContent, location.href))
      .filter(p => fronts.some(root => p.startsWith(root)));
    const pages = [];
    // Don't ask the host (or the local file server) for the entire site in one burst.
    for (let i = 0; i < paths.length; i += 8) {
      const batch = await Promise.all(paths.slice(i, i + 8).map(async path => {
        const url = new URL(path, location.href);
        const res = await fetch(url);
        if (!res.ok) throw Error(`${path} in the sitemap answered ${res.status}`);
        const doc = parser.parseFromString(await res.text(), 'text/html');
        const links = selector => Array.from(doc.querySelectorAll(selector), a => new URL(a.getAttribute('href'), url))
          .filter(target => target.origin === url.origin).map(target => sitePath(target.href, url));
        const card = '.moss-field-end[data-field="goes_on_to"]';
        return [path, {
          related: links(`${card} a[href]`),
          arrows: links('.moss-series-nav a[rel="prev"], .moss-series-nav a[rel="next"]'),
          reading: links('main article a[href], main .moss-field-end a[href], .moss-series-nav a[href]'),
        }];
      }));
      pages.push(...batch);
    }
    return pages;
  }, fronts));

  const errors = [];
  for (const [path, { related, arrows }] of pages) {
    for (const target of new Set(related)) {
      if (arrows.includes(target)) errors.push(`${path} has ${target} in both reading paths`);
    }
  }
  for (const front of fronts) {
    assert.ok(pages.has(front), `missing docs front ${front}`);
    const visited = new Set([front]);
    const pending = [front];
    while (pending.length > 0) {
      for (const target of pages.get(pending.pop()).reading) {
        if (!target.startsWith(front) || !pages.has(target) || visited.has(target)) continue;
        visited.add(target);
        pending.push(target);
      }
    }
    const missing = [...pages.keys()].filter(path => path.startsWith(front) && !visited.has(path));
    for (const path of missing) errors.push(`${path} is not reachable from ${front}`);
    console.log(`${front} ${visited.size} reachable pages`);
  }
  assert.deepEqual(errors, [], errors.join('\n'));
  console.log('check-docs-reading-paths: no overlapping destinations or unreachable pages');
} finally {
  await browser?.close();
  await close();
}
