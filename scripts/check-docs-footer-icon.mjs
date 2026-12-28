#!/usr/bin/env node
// Check the docs footer at desktop and phone widths in the three languages.
// Help and Privacy sit at the start edge, studio links at the end. The GitHub
// icon stays centred beside the studio link and has a 24px minimum hit area.
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const { baseURL, close } = await resolveBaseURL(process.argv[2], { root: process.env.DOCS_BUILD });
const engines = await loadPlaywright();
const engineNames = (process.env.ENGINE || 'chromium,webkit').split(',');
const screenshotDir = process.env.SCREENSHOT_DIR;
const locales = [
  { path: 'docs/', name: 'en', labels: ['Help', 'Privacy'] },
  { path: 'zh-hans/docs/', name: 'zh-hans', labels: ['帮助', '隐私'] },
  { path: 'zh-hant/docs/', name: 'zh-hant', labels: ['幫助', '隱私'] },
];

async function checkFooter(browser, engine, width, { path, name, labels }) {
  const page = await browser.newPage({ viewport: { width, height: 900 } });
  try {
    const where = `${engine} ${width}px ${path}`;
    await page.goto(new URL(path, baseURL).href, { waitUntil: 'domcontentloaded' });
    const footer = page.locator('footer.container');
    const data = await footer.evaluate(el => {
      const row = el.querySelector('.docs-footer-links');
      const left = row.querySelector('.docs-footer-utility');
      const right = row.querySelector('.docs-footer-studio');
      const icon = right.querySelector('.footer-github');
      const studio = right.querySelector('a:not(.footer-github)');
      const box = node => node.getBoundingClientRect();
      const mid = rect => rect.top + rect.height / 2;
      // The footer's own edges: the links' paragraph has no box, since its two groups are cells of the footer's grid.
      const pad = getComputedStyle(el);
      const start = box(el).left + parseFloat(pad.paddingLeft), end = box(el).right - parseFloat(pad.paddingRight);
      const inset = parseFloat(getComputedStyle(icon, '::after').inset) || 0;
      return {
        labels: Array.from(left.querySelectorAll('a'), a => a.textContent.trim()),
        first: row.firstElementChild === left && right.firstElementChild === icon,
        startGap: Math.abs(box(left).left - start),
        endGap: Math.abs(box(right).right - end),
        centerDelta: Math.abs(mid(box(icon)) - mid(box(studio))),
        hitSize: Math.min(box(icon).width, box(icon).height) - 2 * inset,
        overflow: document.documentElement.scrollWidth > innerWidth,
      };
    });
    assert.deepEqual(data.labels, labels, where);
    assert.ok(data.first, where + ' visual and keyboard order should match');
    assert.ok(data.startGap <= 1 && data.endGap <= 1, where + ' groups should align to both edges');
    assert.ok(data.centerDelta <= 1, where + ' icon should centre on the studio link');
    assert.ok(data.hitSize >= 24, where + ' icon needs a 24px target');
    assert.ok(!data.overflow, where + ' the footer must not overflow');
    if (screenshotDir && engine === 'chromium') {
      await footer.screenshot({ path: `${screenshotDir}/footer-${name}-${width}.png` });
    }
  } finally { await page.close(); }
}

try {
  if (screenshotDir) await mkdir(screenshotDir, { recursive: true });
  for (const engine of engineNames) {
    const browser = await engines[engine].launch();
    try {
      for (const width of [1280, 390]) {
        for (const locale of locales) await checkFooter(browser, engine, width, locale);
      }
    } finally { await browser.close(); }
  }
  console.log('check-docs-footer-icon: both link groups and GitHub target verified');
} finally { await close(); }
