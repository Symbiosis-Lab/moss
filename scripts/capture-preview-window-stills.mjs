#!/usr/bin/env node
// Re-shoots the stills of "How moss works" that show the moss window with the page preview and no
// editor (site/assets/app/preview-window.<lang>.<theme>.webp), from the live window demo, so each
// follows the page's language and theme. Usage:
//   node scripts/capture-preview-window-stills.mjs [<preview-url>]   (default: builds site/ with MOSS_BIN)
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { loadPlaywright, resolveBaseURL } from './landing-harness.mjs';

const OUT = new URL('../site/assets/app/', import.meta.url).pathname;
const WIDTH = 460;
const HEIGHT = 400;
const TITLEBAR = 48;
const RAIL = 48;

const { baseURL, close } = await resolveBaseURL(process.argv[2]);
const { chromium } = await loadPlaywright();
const browser = await chromium.launch();
const scratch = mkdtempSync(join(tmpdir(), 'preview-window-'));
try {
  for (const lang of ['en', 'zh-hans', 'zh-hant']) {
    for (const scheme of ['light', 'dark']) {
      const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, deviceScaleFactor: 2, colorScheme: scheme });
      const page = await context.newPage();
      // A scene with no steps loads the window and leaves the folder's first page showing.
      await page.route('**/demo/scenes/*.json', (route) => route.fulfill({ json: { surface: 'window', steps: [] } }));
      await page.goto(new URL(`${lang === 'en' ? '' : `${lang}/`}docs/your-folder/how-moss-works/`, baseURL).href, { waitUntil: 'networkidle' });
      const shell = page.locator('moss-window-demo iframe').first();
      await shell.scrollIntoViewIfNeeded();
      await page.waitForFunction(() => document.querySelector('moss-window-demo')?.hasAttribute('data-live'));
      // Shrunk to a still's size, then the editor pane out of the way and the page filling the rest.
      await shell.evaluate(async (frame, [width, height, titlebar, rail]) => {
        const win = frame.contentWindow;
        const { editorFrame, previewFrame } = win.__docsWindow;
        const frames = () => new Promise((resolve) => win.requestAnimationFrame(() => win.requestAnimationFrame(resolve)));
        Object.assign(frame.style, { width: `${width}px`, height: `${height}px` });
        await frames();
        const { body } = win.document;
        body.classList.remove('docs-window-stacked');
        editorFrame.style.display = 'none';
        for (const hidden of body.querySelectorAll('.moss-webview-divider, .moss-titlebar-traffic-light-space')) hidden.style.display = 'none';
        Object.assign(previewFrame.style, { left: '0', top: `${titlebar}px`, width: `${width - rail}px`, height: `${height - titlebar}px` });
        previewFrame.contentDocument.querySelector('iframe')?.contentWindow.scrollTo(0, 0);
        await win.document.fonts.ready;
        await frames();
      }, [WIDTH, HEIGHT, TITLEBAR, RAIL]);
      const png = join(scratch, `${lang}.${scheme}.png`);
      await shell.screenshot({ path: png });
      execFileSync('cwebp', ['-quiet', '-q', '85', png, '-o', join(OUT, `preview-window.${lang}.${scheme}.webp`)]);
      await context.close();
    }
  }
} finally {
  await browser.close();
  await close();
  rmSync(scratch, { recursive: true, force: true });
}
