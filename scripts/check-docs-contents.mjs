#!/usr/bin/env node
// The docs front's contents, in Chromium and WebKit, in all three languages: each group's name sits
// right above its pages, the groups fill the left column and then the right from 900px up and stack
// in one column below, nothing is numbered, and the reference is not listed. Also the one line for an
// agent: its Copy button copies without moving anything, and without JavaScript the line stays and the
// button is gone. Usage:
//   MOSS_BIN=target/debug/moss-cli node scripts/check-docs-contents.mjs [preview-url]

import { loadPlaywright, resolveBaseURL, trackErrors } from './landing-harness.mjs';

const FRONTS = ['docs/', 'zh-hans/docs/', 'zh-hant/docs/'];
const AGENT_PAGES = ['docs/make-it-yours/agents/', 'zh-hans/docs/make-it-yours/agents/', 'zh-hant/docs/make-it-yours/agents/'];
const WIDTHS = [375, 768, 899, 900, 1280];

const { baseURL, close } = await resolveBaseURL(process.argv[2]);
const playwright = await loadPlaywright();
const failures = [];

const contents = (page) => page.evaluate(() => {
  const box = (el) => { const r = el.getBoundingClientRect(); return { x: Math.round(r.x), top: Math.round(r.top + scrollY), bottom: Math.round(r.bottom + scrollY) }; };
  const parts = [...document.querySelectorAll('article > h2')].map((h2) => {
    const grid = h2.nextElementSibling?.matches('.moss-grid') ? h2.nextElementSibling : null;
    const groups = [...(grid?.querySelectorAll(':scope > .moss-grid-card > h3') ?? [])].map((h3) => {
      const list = h3.nextElementSibling;
      return {
        name: h3.textContent.trim(), head: box(h3), list: list?.matches('.moss-cards-container') ? box(list) : null,
        pages: [...(list?.querySelectorAll('.moss-card-title') ?? [])].map((t) => t.textContent.trim()),
      };
    });
    return { name: h2.textContent.trim(), groups };
  });
  const hrefs = [...document.querySelectorAll('article a')].map((a) => new URL(a.href).pathname);
  return { parts, hrefs };
});

for (const engine of ['chromium', 'webkit']) {
  const browser = await playwright[engine].launch();
  for (const width of WIDTHS) {
    const context = await browser.newContext({ viewport: { width, height: 900 } });
    for (const front of FRONTS) {
      const page = await context.newPage();
      const errors = trackErrors(page);
      await page.goto(new URL(front, baseURL).href, { waitUntil: 'load' });
      await page.evaluate(() => document.fonts.ready);
      const { parts, hrefs } = await contents(page);
      const where = `${engine} ${width}px ${front}`;
      const expect = (ok, what) => { if (!ok) failures.push(`${where}: ${what}`); };
      const groups = parts.flatMap((p) => p.groups);
      expect(parts.length === 2 && parts.every((p) => p.groups.length > 0), `two parts, each with its groups in a grid after its heading (got ${parts.map((p) => `${p.name}: ${p.groups.length}`).join(', ')})`);
      expect(groups.length === 6, `six groups (got ${groups.length})`);
      for (const g of groups) {
        expect(g.list && g.pages.length > 0, `${g.name}: its pages follow its name`);
        if (!g.list) continue;
        expect(g.list.x === g.head.x && g.list.top >= g.head.bottom && g.list.top - g.head.bottom <= 24, `${g.name}: name right above its pages (name ${JSON.stringify(g.head)}, pages ${JSON.stringify(g.list)})`);
        expect(![g.name, ...g.pages].some((t) => /^\d/.test(t)), `${g.name}: nothing numbered`);
      }
      const publishing = parts[0]?.groups ?? [];
      const columns = [...new Set(publishing.map((g) => g.head.x))];
      expect(columns.length === (width >= 900 ? 2 : 1), `${width >= 900 ? 'two columns' : 'one column'} (group names at x = ${columns.join(', ')})`);
      // Down the left column first, then the right: in reading order a group is never left of the one before.
      expect(publishing.every((g, i) => i === 0 || g.head.x > publishing[i - 1].head.x || g.head.top > publishing[i - 1].head.top), 'groups fill the left column, then the right');
      expect(!hrefs.some((h) => h.includes('/docs/reference/')), 'the reference is not listed');
      expect(errors.length === 0, `page errors: ${errors.join('; ')}`);
      await page.close();
    }
    await context.close();
  }

  for (const javaScriptEnabled of [true, false]) {
    const context = await browser.newContext({ viewport: { width: 390, height: 900 }, javaScriptEnabled });
    if (engine === 'chromium' && javaScriptEnabled) await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    for (const path of AGENT_PAGES) {
      const page = await context.newPage();
      await page.goto(new URL(path, baseURL).href, { waitUntil: 'load' });
      const where = `${engine} ${path}${javaScriptEnabled ? '' : ' (no JS)'}`;
      const expect = (ok, what) => { if (!ok) failures.push(`${where}: ${what}`); };
      const line = page.locator('article p > code').filter({ hasText: 'mosspub.com/start.md' }).first();
      expect(await line.isVisible(), 'the one line is shown');
      const link = page.locator('article a[href="#copy"]');
      const button = page.locator('article button[data-copy]');
      if (!javaScriptEnabled) {
        expect(await button.count() === 0 && (await link.count() === 0 || !(await link.first().isVisible())), 'no Copy control without JavaScript');
      } else {
        expect(await button.count() === 1 && await link.count() === 0, 'the Copy link became one button');
        if (await button.count() === 1) {
          const before = await button.boundingBox();
          const lineBefore = await line.boundingBox();
          await button.click();
          await page.waitForFunction(() => document.querySelector('article button[data-copy]')?.dataset.copy === 'done', null, { timeout: 2000 }).catch(() => {});
          await page.mouse.move(0, 0);
          await page.waitForTimeout(300); // the press scale's transition
          const after = await button.boundingBox();
          expect(await button.getAttribute('data-copy') === 'done', 'pressing Copy shows the copied word');
          expect(Math.round(before.width) === Math.round(after.width) && Math.round(lineBefore.width) === Math.round((await line.boundingBox()).width), `nothing moves when the label changes (${before.width} -> ${after.width})`);
          if (engine === 'chromium') expect(await page.evaluate(() => navigator.clipboard.readText()) === (await line.textContent()), 'the line is on the clipboard');
          expect(Math.round(after.height) >= 40, `the button is at least 40px tall (${after.height})`);
        }
      }
      await page.close();
    }
    await context.close();
  }
  await browser.close();
}
await close();

if (failures.length) {
  console.error(`check-docs-contents: ${failures.length} failure(s)`);
  for (const f of failures.slice(0, 60)) console.error(`  ${f}`);
  process.exit(1);
}
console.log('check-docs-contents: ok');
