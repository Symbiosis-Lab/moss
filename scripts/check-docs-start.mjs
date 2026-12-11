#!/usr/bin/env node
// Check the first four steps against a staging URL or a compiled site directory.
// Usage: node scripts/check-docs-start.mjs [url], or DOCS_BUILD=<dir> node scripts/check-docs-start.mjs
import assert from 'node:assert/strict';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const fronts = ['docs/', 'zh-hans/docs/', 'zh-hant/docs/'];
const destinations = [
  ['your-folder/import/', 'your-folder/starter-folders/', 'your-folder/start-from-scratch/'],
  ['write/markdown/', 'write/editor/', 'write/other-editors/', 'write/blocks/', 'write/media/'],
  ['on-the-web/hosting/', 'on-the-web/address/'],
  ['your-readers/subscribers/', 'your-readers/channels/'],
];
const { baseURL, close } = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });
const playwright = await loadPlaywright();

async function checkFront(browser, engine, front, width) {
  const where = `${engine} ${width} ${front}`;
  const page = await browser.newPage({ viewport: { width, height: 900 } });
  try {
    const url = new URL(front, baseURL);
    await page.route('**/*', route => new URL(route.request().url()).origin === url.origin ? route.continue() : route.abort());
    const response = await page.goto(url.href, { waitUntil: 'domcontentloaded' });
    assert.equal(response.status(), 200, where);
    const steps = page.locator('article > .docs-start-steps > .docs-start-step');
    assert.equal(await steps.count(), 4, where);
    const glyph = steps.nth(1).locator('svg.app-insert-plus');
    assert.equal(await glyph.locator('path').getAttribute('d'), 'M12 5v14M5 12h14', where);
    const contentWidth = await page.evaluate(() => document.documentElement.scrollWidth);
    assert.ok(contentWidth <= width, `${where} overflows by ${contentWidth - width}px`);
    const columns = await page.locator('.docs-start-steps').evaluate(el => getComputedStyle(el).gridTemplateColumns.split(' ').length);
    assert.equal(columns, width >= 900 ? 4 : width >= 480 ? 2 : 1, where);

    const titles = new Set();
    for (const [index, routes] of destinations.entries()) {
      const links = steps.nth(index).locator('p a.wikilink');
      assert.equal(await links.count(), routes.length, `${where} step ${index + 1}`);
      for (const [i, path] of routes.entries()) {
        const link = links.nth(i);
        const dest = new URL(await link.getAttribute('href'), url);
        assert.equal(dest.pathname, '/' + front + path, where);
        if (width < 480) await link.focus();
        else await link.hover();
        await page.waitForFunction(el => {
          const target = el.getAttribute('aria-describedby');
          return !!target && document.getElementById(target)?.classList.contains('visible');
        }, await link.elementHandle(), { timeout: 4000 });
        const card = page.locator('.moss-preview-popup.visible');
        const title = await card.locator('.moss-preview-title').innerText();
        assert.ok(title.trim() && !titles.has(title), `${where} duplicate or empty preview at ${path}`);
        titles.add(title);
        assert.ok(await card.locator('.moss-preview-desc, .moss-preview-text').first().innerText(), `${where} empty preview at ${path}`);
        await page.keyboard.press('Escape');
        assert.equal(await card.count(), 0, `${where} Escape should close the popover`);
        // Check the actual served page and anchored sections once per engine and language.
        if (width >= 900) {
          const target = await page.request.get(dest.href);
          assert.equal(target.status(), 200, dest.href);
          if (dest.hash) assert.ok((await target.text()).includes(`id="${decodeURIComponent(dest.hash.slice(1))}"`), dest.href);
        }
      }
    }
    console.log(`${where}: 4 steps, ${titles.size} distinct previews`);
  } finally {
    await page.close();
  }
}

try {
  await Promise.all(['chromium', 'webkit'].map(async engine => {
    const browser = await playwright[engine].launch();
    try {
      for (const front of fronts) {
        for (const width of [390, 1280]) await checkFront(browser, engine, front, width);
      }
    } finally {
      await browser.close();
    }
  }));
} finally {
  await close();
}
