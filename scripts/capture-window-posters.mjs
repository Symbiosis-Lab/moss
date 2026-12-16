#!/usr/bin/env node
// Re-shoots the poster of the window demo on How moss works (site/assets/app/write-and-preview.<lang>.png), the picture
// that lies over the window until it is live, from the live window's first frame, so the picture is what the demo turns
// into. A scene with no steps loads the window and leaves the folder's first page showing.
// Usage: MOSS_BIN=target/debug/moss-cli node scripts/capture-window-posters.mjs [<preview-url>]   (default: builds site/)
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const OUT = new URL('../site/assets/app/', import.meta.url).pathname;
const PAGES = { en: 'docs/your-folder/how-moss-works/', 'zh-hans': 'zh-hans/docs/your-folder/how-moss-works/', 'zh-hant': 'zh-hant/docs/your-folder/how-moss-works/' };
const { baseURL, close } = await resolveBaseURL(process.argv[2]);
const { chromium } = await loadPlaywright();
const browser = await chromium.launch();
try {
  for (const [lang, path] of Object.entries(PAGES)) {
    // 75vh of the viewport is the window's height, 560 px here: the poster's own.
    const context = await browser.newContext({ viewport: { width: 1440, height: 747 }, deviceScaleFactor: 1, colorScheme: 'light' });
    const page = await context.newPage();
    await page.route('**/demo/scenes/*.json', (route) => route.fulfill({ json: { surface: 'window', steps: [] } }));
    await page.goto(new URL(path, baseURL).href, { waitUntil: 'networkidle' });
    const demo = page.locator('moss-window-demo');
    await demo.scrollIntoViewIfNeeded();
    await page.waitForFunction(() => document.querySelector('moss-window-demo')?.hasAttribute('data-live'));
    await page.waitForTimeout(1500);
    await demo.screenshot({ path: `${OUT}write-and-preview${lang === 'en' ? '' : `.${lang}`}.png` });
    await context.close();
  }
} finally {
  await browser.close();
  await close();
}
