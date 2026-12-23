import { test, expect, type Page } from '../../support/browser-test';
import { PICTURES, PICTURES_URL } from '../mock-site';

// ── The preview leads; the editor follows until the user works in it ─────────
//
// CM6 fires `scroll` for layout exactly as it does for the user, and before
// this gate every one of those events told the preview where to go. For
// example, a person reads the preview, opens the editor on the page they
// last edited, and the preview jumps — the editor panel grows from collapsed,
// the reflow moves the editor's scrollTop, and the editor pushed the line it had
// been left on into the preview.
//
// jsdom can dispatch a `scroll` but cannot make layout produce one, so the
// half of this that matters — a reflow with no input behind it stays silent —
// only an engine can show. The unit tests in editor-main.test.ts pin the rule;
// this pins that the rule holds against the real scroll events CM6 emits.

let DOC = '';
for (let i = 1; i <= 120; i++) {
  if (i % 10 === 1) DOC += `## Section ${i}\n\n`;
  DOC += `Paragraph ${i}. ${'这是一段比较长的中文文字，用来撑开编辑器的高度并测试滚动同步。'.repeat(3)}\n\n`;
}

// The grow animation, compressed: the panel opens from a sliver to its width.
const GROW = [2, 60, 160, 300, 420, 520];

async function boot(page: Page): Promise<void> {
  await page.setViewportSize({ width: 520, height: 800 });
  await page.addInitScript(() => {
    const w = window as unknown as Record<string, unknown>;
    const emits: { name: string; payload: unknown; width: number }[] = [];
    const handlers: Record<string, ((e: { payload: unknown }) => void)[]> = {};
    w.__emits = emits;
    w.__handlers = handlers;
    w.__mockEmit = async (name: string, payload: unknown) => { emits.push({ name, payload, width: innerWidth }); };
    w.__mockListen = async (name: string, cb: (e: { payload: unknown }) => void) => {
      (handlers[name] ??= []).push(cb);
      return () => {};
    };
  });
  await page.goto(PICTURES_URL);
  await page.waitForSelector('.cm-editor');
  await page.evaluate((doc) => {
    (window as unknown as { __harness: { setContent: (t: string) => void } }).__harness.setContent(doc);
  }, DOC);
  await page.waitForTimeout(500);
}

/** Every editor→preview sync emitted during `act`, once both debounces settle. */
async function syncsDuring(page: Page, act: () => Promise<void>): Promise<unknown[]> {
  await page.evaluate(() => { (window as unknown as { __emits: unknown[] }).__emits.length = 0; });
  await act();
  await page.waitForTimeout(600);
  return page.evaluate(() =>
    (window as unknown as { __emits: { name: string; payload: unknown }[] }).__emits
      .filter((e) => e.name === 'scroll-sync:editor-to-preview')
      .map((e) => e.payload),
  );
}

/** The user scrolls the editor with the wheel, as far as `px`. */
async function wheelEditor(page: Page, px: number): Promise<void> {
  const box = (await page.locator('.cm-scroller').boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, px);
}

async function scrollTop(page: Page): Promise<number> {
  return page.evaluate(() => document.querySelector('.cm-scroller')!.scrollTop);
}

test('the user scrolling the editor moves the preview', async ({ page }) => {
  await boot(page);
  const syncs = await syncsDuring(page, () => wheelEditor(page, 4000));
  expect(syncs.length).toBeGreaterThan(0);
});

test('reopening the editor on the page it last showed leaves the preview where it is', async ({ page }) => {
  await boot(page);
  await wheelEditor(page, 12000);
  await page.waitForTimeout(600);

  const syncs = await syncsDuring(page, async () => {
    // Close (the panel collapses), reopen on the same file (a warm open keeps
    // this CM6 instance and the scroll it was left at), and grow back.
    await page.setViewportSize({ width: 2, height: 800 });
    await page.evaluate((sourcePath) => {
      (window as unknown as { __moss_editor_open: (n: unknown) => void })
        .__moss_editor_open({ sourcePath, isRoot: false, takeover: null });
    }, PICTURES);
    const before = await scrollTop(page);
    for (const width of GROW) {
      await page.setViewportSize({ width, height: 800 });
      await page.waitForTimeout(40);
    }
    // The reflow really did move the scroller — otherwise this proves nothing.
    expect(await scrollTop(page)).not.toBe(before);
  });

  expect(syncs).toEqual([]);
});

test('a click in the preview scrolls the editor without moving the preview back', async ({ page }) => {
  await boot(page);
  await wheelEditor(page, 400);
  await page.waitForTimeout(600);

  const syncs = await syncsDuring(page, async () => {
    const before = await scrollTop(page);
    await page.evaluate(() => {
      const h = (window as unknown as { __handlers: Record<string, ((e: { payload: unknown }) => void)[]> }).__handlers;
      for (const cb of h['editor:reveal-line'] ?? []) cb({ payload: { startLine: 150, endLine: 150 } });
    });
    await page.waitForTimeout(300);
    expect(await scrollTop(page)).not.toBe(before);
  });

  expect(syncs).toEqual([]);
});

// ── Following means going where the preview is ───────────────────────────────

test('an opened editor goes where the preview is, once the panel has finished growing', async ({ page }) => {
  await boot(page);
  const askedAtWidths = () => page.evaluate(() =>
    (window as unknown as { __emits: { name: string; width: number }[] }).__emits
      .filter((e) => e.name === 'scroll-sync:request-preview-position')
      .map((e) => e.width));

  await page.evaluate(() => { (window as unknown as { __emits: unknown[] }).__emits.length = 0; });
  for (const width of GROW) {
    await page.setViewportSize({ width, height: 800 });
    await page.waitForTimeout(40);
  }
  await page.waitForTimeout(400);
  // Asked once the panel stopped growing: a line placed at the centre of a
  // narrower editor is somewhere else once the text re-wraps.
  expect((await askedAtWidths()).at(-1)).toBe(GROW.at(-1));

  // The shell answers with where the preview is; the editor puts that line at
  // its centre, the same fraction the preview reads it at.
  const line = DOC.split('\n').findIndex((l) => l.startsWith('Paragraph 71.')) + 1;
  await page.evaluate((line) => {
    const h = (window as unknown as { __handlers: Record<string, ((e: { payload: unknown }) => void)[]> }).__handlers;
    for (const cb of h['scroll-sync:preview-to-editor'] ?? []) cb({ payload: { type: 'source-line', line, atTop: false, atBottom: false } });
  }, line);
  await page.waitForTimeout(300);
  const offCentre = await page.evaluate(() => {
    const scroller = document.querySelector('.cm-scroller')!.getBoundingClientRect();
    const line = [...document.querySelectorAll('.cm-line')].find((l) => l.textContent?.startsWith('Paragraph 71.'))!;
    return Math.abs(line.getBoundingClientRect().top - (scroller.top + scroller.height / 2));
  });
  expect(offCentre).toBeLessThan(40);
});

