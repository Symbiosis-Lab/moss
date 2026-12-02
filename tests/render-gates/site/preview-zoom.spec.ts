import { test, expect, type Page } from '../../support/browser-test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';

// The shell's preview iframe at every zoom step, against the production
// stylesheet: whatever the zoom, the page must cover its pane exactly (no band
// left uncovered, nothing pushed past the edge) and lay out at pane / zoom.
// The zoom reaches the stylesheet as `--moss-preview-zoom` on the iframe,
// which is all preview-zoom.ts writes.
function stylesheet(path: string): string {
  return readFileSync(path, 'utf8').replace(/@import "([^";]+)";/g,
    (_, name) => stylesheet(resolve(dirname(path), name)));
}
const css = stylesheet(resolve('packages/moss-ui/src/ui/style.css'));
const STEPS = [0.8, 0.9, 1, 1.1, 1.25, 1.5];
const TITLEBAR = 48;

async function shell(page: Page, { inset, mobile, zoom }: { inset: number; mobile: boolean; zoom: number }) {
  await page.setContent(`<!doctype html><body style="--action-panel-width:${inset}px">
    <div class="moss-app">
      <div class="moss-preview-container${mobile ? ' mobile-mode' : ''}">
        <iframe id="moss-preview-iframe"
          ${zoom === 1 ? '' : `style="--moss-preview-zoom:${zoom}"`}
          srcdoc="<!doctype html><body style='margin:0'>page</body>"></iframe>
      </div>
    </div></body>`);
  await page.addStyleTag({ content: css });
  const iframe = page.locator('#moss-preview-iframe');
  await expect.poll(() => iframe.evaluate(el => (el as HTMLIFrameElement).contentDocument?.readyState)).toBe('complete');
  const pane = (await page.locator('.moss-preview-container').boundingBox())!;
  const drawn = (await iframe.boundingBox())!;
  const viewport = await iframe.evaluate(el => {
    const win = (el as HTMLIFrameElement).contentWindow!;
    return { width: win.innerWidth, height: win.innerHeight };
  });
  return { pane, drawn, viewport };
}

test('the zoomed preview covers its pane at every step', async ({ page }) => {
  for (const size of [{ width: 1280, height: 800 }, { width: 900, height: 1100 }]) {
    await page.setViewportSize(size);
    for (const inset of [0, 160]) {
      for (const zoom of STEPS) {
        await test.step(`${size.width}x${size.height} inset=${inset} zoom=${zoom}`, async () => {
          const { pane, drawn, viewport } = await shell(page, { inset, mobile: false, zoom });
          const want = { x: pane.x + inset, y: pane.y + TITLEBAR, width: pane.width - inset, height: pane.height - TITLEBAR };
          expect(drawn.x).toBeCloseTo(want.x, 0);
          expect(drawn.y).toBeCloseTo(want.y, 0);
          expect(drawn.width).toBeCloseTo(want.width, 0);
          expect(drawn.height).toBeCloseTo(want.height, 0);
          expect(Math.abs(viewport.width - want.width / zoom)).toBeLessThanOrEqual(1);
          expect(Math.abs(viewport.height - want.height / zoom)).toBeLessThanOrEqual(1);
        });
      }
    }
  }
});

test('the zoomed phone frame stays centred and scales about its centre', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 1100 });
  for (const inset of [0, 160]) {
    const flat = await shell(page, { inset, mobile: true, zoom: 1 });
    for (const zoom of STEPS) {
      await test.step(`inset=${inset} zoom=${zoom}`, async () => {
        const { drawn, viewport } = await shell(page, { inset, mobile: true, zoom });
        expect(drawn.x + drawn.width / 2).toBeCloseTo(flat.drawn.x + flat.drawn.width / 2, 0);
        expect(drawn.y + drawn.height / 2).toBeCloseTo(flat.drawn.y + flat.drawn.height / 2, 0);
        expect(drawn.width).toBeCloseTo(flat.drawn.width * zoom, 0);
        expect(drawn.height).toBeCloseTo(flat.drawn.height * zoom, 0);
        expect(viewport).toEqual(flat.viewport);
      });
    }
  }
});
