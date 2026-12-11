import { test, expect, type Page } from '../../support/browser-test';
import { PICTURES_URL } from '../mock-site';

// Where a jump from the preview leaves its source line. The preview's
// right-click rows and double click deliver `editor:goto-line`; the person
// then looks for the line in the editor, so it must land in the upper part of
// the editor (the reveal line, a third of the way down below the title), never
// on the bottom edge where CM6's "nearest" scroll used to park it. Only an
// engine can measure this: jsdom has no layout, and CM6 places a line it has
// not rendered yet only after measuring it.
//
// CAPTURE_DIR=<dir> also writes a screenshot of each case, light and dark.

const LONG_LINES = 70;
let DOC = '';
const lineOf: Record<string, number> = {};
{
  const lines: string[] = [];
  for (let i = 1; i <= 140; i++) {
    if (i % 10 === 1) lines.push(`## Section ${i}`, '');
    if (i === 90) {
      lineOf.tall = lines.length + 1;
      lines.push('```text', ...Array.from({ length: LONG_LINES }, (_, k) => `code line ${k + 1}`), '```', '');
    }
    if (i === 60) lineOf.short = lines.length + 1;
    lines.push(`Paragraph ${i}. A paragraph of ordinary length that wraps once or twice in a split editor, so the document is long.`, '');
  }
  lineOf.last = lines.length - 1;
  DOC = lines.join('\n');
}

type Win = {
  __handlers: Record<string, ((e: { payload: unknown }) => void)[]>;
  __harness: {
    view: {
      scrollDOM: HTMLElement;
      documentTop: number;
      state: { doc: { line(n: number): { from: number }; lineAt(pos: number): { number: number } } };
      lineBlockAt(pos: number): { top: number; bottom: number };
      lineBlockAtHeight(h: number): { from: number };
    };
    setContent: (t: string) => void;
  };
};

async function boot(page: Page, theme: 'light' | 'dark' = 'light', cold = false): Promise<void> {
  await page.setViewportSize({ width: 560, height: 800 });
  await page.emulateMedia({ colorScheme: theme });
  await page.addInitScript(() => {
    const w = window as unknown as Record<string, unknown>;
    const handlers: Record<string, ((e: { payload: unknown }) => void)[]> = {};
    w.__handlers = handlers;
    w.__mockEmit = async () => {};
    w.__mockListen = async (name: string, cb: (e: { payload: unknown }) => void) => {
      (handlers[name] ??= []).push(cb);
      return () => {};
    };
  });
  await page.goto(PICTURES_URL);
  await page.waitForSelector('.cm-editor');
  await page.waitForFunction(() => (window as unknown as Win).__handlers['editor:goto-line']?.length > 0);
  await page.evaluate((doc) => (window as unknown as Win).__harness.setContent(doc), DOC);
  if (!cold) await page.waitForTimeout(400);
}

/** Deliver the menu's position exactly as the main window does. */
async function gotoLine(page: Page, line: number): Promise<void> {
  await page.evaluate((n) => {
    for (const cb of (window as unknown as Win).__handlers['editor:goto-line']) cb({ payload: { line: n } });
  }, line);
  // Past the scroll-sync debounces, so a late echo would show.
  await page.waitForTimeout(700);
}

/** The line's top as a fraction of the editor's visible height (0 top, 1 bottom). */
async function fractionOf(page: Page, line: number): Promise<number> {
  return page.evaluate((n) => {
    const v = (window as unknown as Win).__harness.view;
    const top = v.lineBlockAt(v.state.doc.line(n).from).top + v.documentTop - v.scrollDOM.getBoundingClientRect().top;
    return top / v.scrollDOM.clientHeight;
  }, line);
}

async function scrollTo(page: Page, top: number): Promise<void> {
  await page.evaluate((y) => { (window as unknown as Win).__harness.view.scrollDOM.scrollTop = y; }, top);
  await page.waitForTimeout(200);
}

const scrollTop = (page: Page) => page.evaluate(() => (window as unknown as Win).__harness.view.scrollDOM.scrollTop);

/** Screenshot with the target line outlined, so a reader sees which line the jump was for. */
async function capture(page: Page, name: string, line: number): Promise<void> {
  const dir = process.env.CAPTURE_DIR;
  if (!dir) return;
  await page.evaluate((n) => {
    const v = (window as unknown as Win).__harness.view;
    const block = v.lineBlockAt(v.state.doc.line(n).from);
    const mark = document.createElement('div');
    mark.style.cssText = `position:fixed;left:4px;right:4px;top:${block.top + v.documentTop - 3}px;height:${block.bottom - block.top + 6}px;outline:2px solid #e5484d;border-radius:4px;pointer-events:none;z-index:9999`;
    document.body.append(mark);
  }, line);
  await page.screenshot({ path: `${dir}/${name}.png` });
}

const BAND: [number, number] = [0.15, 0.45];

for (const theme of ['light', 'dark'] as const) {
  test.describe(`jump from the preview (${theme})`, () => {
    test('a short block below the fold lands in the upper part', async ({ page }) => {
      await boot(page, theme);
      await gotoLine(page, lineOf.short);
      await capture(page, `short-${theme}`, lineOf.short);
      const f = await fractionOf(page, lineOf.short);
      expect(f).toBeGreaterThan(BAND[0]);
      expect(f).toBeLessThan(BAND[1]);
    });

    test('a block taller than the editor shows its first line in the upper part', async ({ page }) => {
      await boot(page, theme);
      await gotoLine(page, lineOf.tall);
      await capture(page, `tall-${theme}`, lineOf.tall);
      const f = await fractionOf(page, lineOf.tall);
      expect(f).toBeGreaterThan(BAND[0]);
      expect(f).toBeLessThan(BAND[1]);
    });

    test('the last line of the file lands in the upper part', async ({ page }) => {
      await boot(page, theme);
      await gotoLine(page, lineOf.last);
      await capture(page, `last-${theme}`, lineOf.last);
      const f = await fractionOf(page, lineOf.last);
      expect(f).toBeGreaterThan(BAND[0]);
      expect(f).toBeLessThan(BAND[1]);
    });

    test('the first line of the file scrolls to the top, under the title', async ({ page }) => {
      await boot(page, theme);
      await scrollTo(page, 4000);
      await gotoLine(page, 1);
      await capture(page, `first-${theme}`, 1);
      expect(await scrollTop(page)).toBe(0);
    });

    test('a line already in the upper part stays where it is', async ({ page }) => {
      await boot(page, theme);
      await scrollTo(page, 3000);
      const target = await page.evaluate(() => {
        const v = (window as unknown as Win).__harness.view;
        const r = v.scrollDOM.getBoundingClientRect();
        const pos = v.lineBlockAtHeight(r.top + v.scrollDOM.clientHeight * 0.35 - v.documentTop).from;
        return v.state.doc.lineAt(pos).number;
      });
      const before = await scrollTop(page);
      await gotoLine(page, target);
      await capture(page, `visible-upper-${theme}`, target);
      expect(await scrollTop(page)).toBe(before);
    });

    test('a line visible near the bottom edge moves up', async ({ page }) => {
      await boot(page, theme);
      await scrollTo(page, 3000);
      const target = await page.evaluate(() => {
        const v = (window as unknown as Win).__harness.view;
        const r = v.scrollDOM.getBoundingClientRect();
        const pos = v.lineBlockAtHeight(r.top + v.scrollDOM.clientHeight * 0.9 - v.documentTop).from;
        return v.state.doc.lineAt(pos).number;
      });
      await gotoLine(page, target);
      await capture(page, `visible-bottom-${theme}`, target);
      const f = await fractionOf(page, target);
      expect(f).toBeGreaterThan(BAND[0]);
      expect(f).toBeLessThan(BAND[1]);
    });
  });
}

test('a jump delivered as the file loads lands in the upper part', async ({ page }) => {
  await boot(page, 'light', true);
  await gotoLine(page, lineOf.short);
  const f = await fractionOf(page, lineOf.short);
  expect(f).toBeGreaterThan(BAND[0]);
  expect(f).toBeLessThan(BAND[1]);
});
