#!/usr/bin/env node
// preview-figure.mjs — screenshot a built figure at several points on its
// timeline, so a figure can be checked without a human watching it loop.
//
//   node scripts/figures/preview-figure.mjs out/figure-wb-structure.html [out-prefix] [--jpeg]
//
// --jpeg writes 1× JPEGs instead of 2× PNGs: an eighth the bytes, which is what
// makes the stills small enough to check in.
//
// Catches the failures that a successful build says nothing about: an image
// that resolved to nothing, a pane cropped through its own content, a replayer
// that threw. Reports pane geometry and page errors alongside the stills.

import pw from 'playwright'; // CJS entry: named import fails
import { resolve, dirname, basename } from 'node:path';
import { mkdirSync } from 'node:fs';

const { webkit } = pw;
const argv = process.argv.slice(2);
const jpeg = argv.includes('--jpeg');
const [file, outArg] = argv.filter((a) => !a.startsWith('--'));
if (!file) {
  console.error('usage: preview-figure.mjs <figure.html> [out-prefix]');
  process.exit(2);
}
const abs = resolve(process.cwd(), file);
const prefix = resolve(process.cwd(), outArg ?? `${dirname(abs)}/preview-${basename(abs, '.html')}`);
mkdirSync(dirname(prefix), { recursive: true });

const browser = await webkit.launch();
const page = await browser.newPage({ viewport: { width: 1400, height: 700 }, deviceScaleFactor: jpeg ? 1 : 2 });
const errs = [];
page.on('pageerror', (e) => errs.push(String(e)));
await page.goto(`file://${abs}`);

const shots = [];
for (const t of [0, 1, 2, 3]) {
  await page.waitForTimeout(t === 0 ? 900 : 1400);
  const f = `${prefix}-${t}.${jpeg ? 'jpg' : 'png'}`;
  await page.screenshot({ path: f, ...(jpeg ? { type: 'jpeg', quality: 82 } : {}) });
  shots.push(f);
}

const panes = await page.evaluate(() =>
  [...document.querySelectorAll('.fig-pane')].map((el) => {
    const doc = el.querySelector('iframe')?.contentDocument;
    const imgs = doc ? [...doc.images] : [];
    return {
      box: `${Math.round(el.getBoundingClientRect().width)}x${Math.round(el.getBoundingClientRect().height)}`,
      images: imgs.length,
      // naturalWidth 0 with a src set means the URL resolved to nothing — the
      // single most likely way a rewritten figure ships broken.
      brokenImages: imgs.filter((i) => i.getAttribute('src') && !i.naturalWidth).map((i) => i.getAttribute('src')),
    };
  })
);

await browser.close();
console.log(JSON.stringify({ shots, panes, pageErrors: errs }, null, 2));
if (errs.length || panes.some((p) => p.brokenImages.length)) process.exit(1);
