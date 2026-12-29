#!/usr/bin/env node
// The docs front's contents, in Chromium and WebKit, in every language: five numbered steps, from
// making a folder to customizing, each with its choices as links in its text and its guides listed
// right below. The steps read left to right, in five columns, two up to 980px and one up to 540px,
// and no guide list holds a reference page. Also the one line for an agent is shown on its page, with
// and without JavaScript. Usage:
//   MOSS_BIN=target/debug/moss-cli node scripts/check-docs-contents.mjs [preview-url]

import { loadPlaywright, resolveBaseURL, trackErrors } from './landing-harness.mjs';

const FRONTS = ['docs/', 'zh-hans/docs/', 'zh-hant/docs/', 'de/docs/'];
const AGENT_PAGES = ['docs/make-it-yours/agents/', 'zh-hans/docs/make-it-yours/agents/', 'zh-hant/docs/make-it-yours/agents/', 'de/docs/make-it-yours/agents/'];
const WIDTHS = [375, 540, 541, 980, 981, 1280];
const columnsAt = (width) => (width > 980 ? 5 : width > 540 ? 2 : 1);

const { baseURL, close } = await resolveBaseURL(process.argv[2]);
const playwright = await loadPlaywright();
const failures = [];

const contents = (page) => page.evaluate(() => {
  const box = (el) => { const r = el.getBoundingClientRect(); return { x: Math.round(r.x), top: Math.round(r.top + scrollY), bottom: Math.round(r.bottom + scrollY) }; };
  return [...document.querySelectorAll('article > .docs-start-steps > .docs-start-step')].map((step) => {
    const [h3, text, list] = ['h3', 'p', 'ul'].map((tag) => step.querySelector(`:scope > ${tag}`));
    const shown = (root) => [...(root?.querySelectorAll('a') ?? [])].filter((a) => a.checkVisibility()).map((a) => new URL(a.href).pathname);
    return { name: h3?.textContent.trim() ?? '', at: box(step), parts: [h3, text, list].map((el) => el && box(el)), choices: shown(text), guides: shown(list) };
  });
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
      const steps = await contents(page);
      const where = `${engine} ${width}px ${front}`;
      const expect = (ok, what) => { if (!ok) failures.push(`${where}: ${what}`); };
      expect(steps.length === 5, `five steps (got ${steps.length})`);
      steps.forEach((step, i) => {
        expect(new RegExp(`^${i + 1}\\s*\\D`).test(step.name), `step ${i + 1} is numbered in its place (got "${step.name}")`);
        expect(step.choices.length > 0, `${step.name}: its choices are links in its text`);
        expect(step.guides.length > 0, `${step.name}: its guides are listed`);
        expect(!step.guides.some((h) => h.includes('/docs/reference/')), `${step.name}: no reference page among its guides`);
        expect(step.parts.every((part, n) => part && (n === 0 || part.top >= step.parts[n - 1].bottom)), `${step.name}: name, text and guides follow each other (${JSON.stringify(step.parts)})`);
      });
      const columns = new Set(steps.map((step) => step.at.x)).size;
      expect(columns === columnsAt(width), `${columnsAt(width)} column(s), got ${columns}`);
      expect(steps.every(({ at }, i) => i === 0 || at.x > steps[i - 1].at.x || at.top > steps[i - 1].at.top), 'the steps read left to right, then down');
      expect(errors.length === 0, `page errors: ${errors.join('; ')}`);
      await page.close();
    }
    await context.close();
  }

  for (const javaScriptEnabled of [true, false]) {
    const context = await browser.newContext({ viewport: { width: 390, height: 900 }, javaScriptEnabled });
    for (const path of AGENT_PAGES) {
      const page = await context.newPage();
      await page.goto(new URL(path, baseURL).href, { waitUntil: 'load' });
      const where = `${engine} ${path}${javaScriptEnabled ? '' : ' (no JS)'}`;
      const expect = (ok, what) => { if (!ok) failures.push(`${where}: ${what}`); };
      const line = page.locator('article p > code').filter({ hasText: 'mosspub.com/start.md' }).first();
      expect(await line.isVisible(), 'the one line is shown');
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
