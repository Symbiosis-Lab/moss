#!/usr/bin/env node
// Redraws site/home/stills: the plates a phone scatters, as the homepage shows them before its
// scripts have. Run it against a served build of the site after changing the plates or their
// scatter. The box is #still's in home/opening.css.
//
//   node scripts/build-landing-stills.mjs <url>
import { mkdir, writeFile } from 'node:fs/promises';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const { chromium } = await loadPlaywright();
const { baseURL, close } = await resolveBaseURL(process.argv[2]);
const out = new URL('../site/home/stills/', import.meta.url);
const BOX = { x: -120, y: -100, width: 640, height: 820 };
await mkdir(out, { recursive: true });
const browser = await chromium.launch();
try {
  for (const [name, path] of [['blake', ''], ['zhuda', 'zh-hans/']]) {
    const page = await browser.newPage({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true });
    await page.goto(new URL(path, baseURL).href);
    await page.waitForFunction(() => window.__state?.().ready && !document.querySelector('#still'));
    await page.addStyleTag({ content: 'html, body { background: transparent !important; } body * { visibility: hidden !important; } body::before { display: none; } .plate, .plate * { visibility: visible !important; } .plate img { transition: none; }' });
    const clip = await page.evaluate((box) => {
      const cell = document.querySelector('#cell').getBoundingClientRect(), s = cell.width / 660;
      return { x: cell.x + box.x * s, y: cell.y + box.y * s, width: box.width * s, height: box.height * s };
    }, BOX);
    const png = await page.screenshot({ clip, omitBackground: true });
    const webp = await page.evaluate(async (data) => {
      const image = new Image(); image.src = `data:image/png;base64,${data}`; await image.decode();
      const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
      canvas.getContext('2d').drawImage(image, 0, 0);
      return canvas.toDataURL('image/webp', .72).split(',')[1];
    }, png.toString('base64'));
    await writeFile(new URL(`${name}.webp`, out), Buffer.from(webp, 'base64'));
    console.log(name, Buffer.from(webp, 'base64').length, 'bytes');
    await page.close();
  }
} finally { await browser.close(); await close(); }
