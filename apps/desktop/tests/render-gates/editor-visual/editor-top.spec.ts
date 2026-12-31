import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { buildSync } from 'esbuild';
import { test, expect, type Page } from '../../support/browser-test';
import { crateDir } from '../../../../../scripts/asset-aliases.mjs';
import { PICTURES_URL } from '../mock-site';

/**
 * With the editor wheeled to its very top, the preview is at its very top. The
 * real editor, the real link between the panes and the real preview bridge run
 * in one page: each of them can hold back the last scroll of a wheel.
 */
const BRIDGE = readFileSync(resolve(crateDir('moss-build'), 'src/ops/serve/js/iframe-bridge.js'), 'utf8');
const LINK = buildSync({
  entryPoints: [resolve(import.meta.dirname, 'harness/editor-link-harness.ts')],
  bundle: true, format: 'iife', platform: 'browser', target: 'safari15', write: false,
}).outputFiles[0].text;

const PARAGRAPHS = Array.from({ length: 60 }, (_, i) => `Paragraph ${i + 1}. ${'morning mast tide lantern barrel ferry net sail '.repeat(5)}`);
const DOC = ['# Tide Mill', ...PARAGRAPHS].join('\n\n');
const PREVIEW = `<!doctype html><meta charset="utf-8"><style>body{font:18px/1.7 sans-serif;margin:120px 24px}</style>
<h1 data-source-line="1">Tide Mill</h1>${PARAGRAPHS.map((p, i) => `<p data-source-line="${3 + 2 * i}">${p}</p>`).join('')}
<script>${BRIDGE.replaceAll('</script', '<\\/script')}</script>`;

async function boot(page: Page): Promise<void> {
  await page.setViewportSize({ width: 1100, height: 800 });
  await page.addInitScript(() => {
    const w = window as unknown as Record<string, unknown>;
    const handlers: Record<string, ((e: { payload: unknown }) => void)[]> = {};
    w.__handlers = handlers;
    w.__sent = 0;
    w.__mockEmit = async (name: string, payload: unknown) => {
      if (name === 'scroll-sync:editor-to-preview') w.__sent = (w.__sent as number) + 1;
      (w.__toShell as ((n: string, p: unknown) => void) | undefined)?.(name, payload);
    };
    w.__mockListen = async (name: string, cb: (e: { payload: unknown }) => void) => {
      (handlers[name] ??= []).push(cb);
      return () => {};
    };
  });
  await page.route('**/preview-frame/', (route) => route.fulfill({ body: PREVIEW, contentType: 'text/html' }));
  await page.goto(PICTURES_URL);
  await page.waitForSelector('.cm-editor');
  await page.addStyleTag({ content: 'body{width:540px!important}#preview{position:fixed;left:540px;top:0;width:560px;height:800px;border:0}' });
  await page.addScriptTag({ content: LINK });
  await page.evaluate(async (doc) => {
    const w = window as unknown as { __harness: { setContent(t: string): void }; connectPreview(f: HTMLIFrameElement): void };
    w.__harness.setContent(doc);
    const frame = document.createElement('iframe');
    frame.id = 'preview';
    frame.src = '/preview-frame/';
    const loaded = new Promise((r) => { frame.onload = r; });
    document.body.append(frame);
    await loaded;
    w.connectPreview(frame);
  }, DOC);
  await page.waitForTimeout(500);
}

const editorTop = (page: Page) => page.evaluate(() => document.querySelector('.cm-scroller')!.scrollTop);
const previewTop = (page: Page) => page.evaluate(() => document.querySelector<HTMLIFrameElement>('#preview')!.contentWindow!.scrollY);

async function wheeledDown(page: Page): Promise<void> {
  await boot(page);
  await page.mouse.move(270, 400);
  await page.mouse.wheel(0, 1500);
  await expect.poll(() => previewTop(page)).toBeGreaterThan(500);
  await page.waitForTimeout(1200); // both panes at rest
}

async function bothAtTop(page: Page): Promise<void> {
  await expect.poll(() => editorTop(page)).toBe(0);
  await expect.poll(() => previewTop(page), { timeout: 4000 }).toBe(0);
  await page.waitForTimeout(800); // and nothing pulls either away again
  expect([await editorTop(page), await previewTop(page)]).toEqual([0, 0]);
}

test('wheeling the editor to its very top brings the preview to its very top', async ({ page }) => {
  await wheeledDown(page);
  // Two turns of the wheel, the second after the first has already been sent.
  await page.evaluate(() => { (window as unknown as { __sent: number }).__sent = 0; });
  await page.mouse.wheel(0, -900);
  await page.waitForFunction(() => (window as unknown as { __sent: number }).__sent > 0);
  await page.mouse.wheel(0, -3000);

  await bothAtTop(page);
});

test('a late report of a scroll no one made in the preview does not hold the editor off its top', async ({ page }) => {
  await wheeledDown(page);
  // It lands after the editor has reached its top and before the editor has said so.
  await page.evaluate(() => {
    const scroller = document.querySelector('.cm-scroller')!;
    const frame = document.querySelector<HTMLIFrameElement>('#preview')!;
    scroller.addEventListener('scroll', function late() {
      if (scroller.scrollTop > 0) return;
      scroller.removeEventListener('scroll', late);
      window.postMessage({ type: 'moss-scroll-position', url: frame.src, line: 19, atTop: false, atBottom: false, hand: false }, '*');
    });
  });
  await page.mouse.wheel(0, -4000);
  await bothAtTop(page);
});
