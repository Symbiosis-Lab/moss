import { test, expect, type Page } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: a picture's popover carries the width handle where the author's width changes the page and the
 * crop area where the page crops the picture, nothing else; a tool that does not apply is absent, not greyed.
 * Real editor, real stylesheet, real pointer events; Chromium and WebKit, at a desktop and a phone width.
 */
const DOC = [
  'Intro.',
  '',
  '![[a.png|50%]]',
  '',
  ':::grid 2',
  '![[b.png]]',
  '+++',
  'Cell.',
  ':::',
  '',
  ':::hero {image="c.png"}',
  '# Title',
  ':::',
  '',
  ':::gallery',
  '![gallery alt](d.png)',
  ':::',
  '',
  '[![[e.png|alt]]](/about/)',
  '',
].join('\n');

const FRAMES: Record<string, { label: string; ratio: number }[]> = {
  'a.png': [],
  'b.png': [{ label: 'grid_cell', ratio: 1 }],
  'c.png': [{ label: 'hero_desktop', ratio: 2.38 }, { label: 'hero_phone', ratio: 1.35 }],
  'd.png': [{ label: 'grid_cell', ratio: 1 }],
  'e.png': [],
};
// The engine's width writer: the line with its `|NN%` part replaced, or taken off.
const withWidth = (md: string, width: string | null) => md.replace(/\|\d+%/, '').replace(/(\]\])$/, width ? `|${width}$1` : '$1');
const STUBS = {
  set_image_width: (body: Record<string, unknown>) => withWidth(String(body.imageMd ?? body.image_md), (body.width as string | null) ?? null),
  page_facts: () => ({ position: 'page', auto: {}, unread: [], pictures: Object.entries(FRAMES).map(([src, frames]) => ({ src, image_ratio: 1.78, frames })) }),
  frame_area: (body: Record<string, unknown>) => ((body.frameRatios ?? body.frame_ratios ?? []) as number[]).map(() => ({ x: 10, y: 20, cut: false })),
};

const SIZES = [{ width: 1280, height: 800 }, { width: 390, height: 800 }];
const doc = (page: Page) => page.evaluate(() => window.__view.state.doc.toString());
const lineOf = (page: Page, needle: string) => page.evaluate((n) => { const d = window.__view.state.doc; for (let i = 1; i <= d.lines; i++) if (d.line(i).text.includes(n)) return d.line(i).text; return ''; }, needle);
const caretTo = (page: Page, needle: string) => page.evaluate((n) => { const v = window.__view; const at = v.state.doc.toString().indexOf(n); v.dispatch({ selection: { anchor: at + 2 } }); v.focus(); }, needle);
const open = async (page: Page, needle: string) => { await caretTo(page, needle); await page.keyboard.press('ControlOrMeta+Shift+Y');
  await expect(page.locator('.moss-popover')).toBeVisible();
  // Playwright counts opacity 0 as visible, and the card is placed a frame later: a handle measured before that is somewhere else.
  await expect(page.locator('.moss-popover')).toHaveCSS('opacity', '1');
};
const tools = (page: Page) => ({ handle: page.locator('.moss-popover .moss-resize-handle'), crop: page.locator('.moss-popover .moss-picture-stage[role="slider"]'), stage: page.locator('.moss-popover .moss-picture-stage') });

for (const size of SIZES) {
  test.describe(`at ${size.width}px`, () => {
    test.beforeEach(async ({ page }) => {
      // The reference resolver answers after a short batch; a key pressed before then finds nothing to open.
      const answered = page.waitForResponse((r) => r.url().includes('editor_resolve_references'));
      await mountCaretMotion(page, DOC, size, undefined, STUBS);
      await answered;
      await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
    });

    test('a picture in the text has the width handle, and no crop tool where no frame crops it', async ({ page }) => {
      await open(page, '![[a.png');
      const t = tools(page);
      await expect(t.handle).toHaveCount(1);
      await expect(t.crop).toHaveCount(0);
      await expect(t.stage.locator('img')).toHaveCount(1);
    });

    test('dragging the handle writes the width, as one undo step', async ({ page }) => {
      await open(page, '![[a.png');
      const box = (await tools(page).handle.boundingBox())!;
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width / 2 - 140, box.y + box.height / 2, { steps: 4 });
      await page.mouse.up();
      await expect.poll(() => lineOf(page, 'a.png')).toMatch(/^!\[\[a\.png\|(?!50%)\d+%\]\]$/);
      await undo(page);
      await expect.poll(() => lineOf(page, 'a.png')).toBe('![[a.png|50%]]');
    });

    const undo = async (page: Page) => { await page.evaluate(() => window.__view.focus()); await page.keyboard.press('ControlOrMeta+z'); };

    // A browser cancels a gesture it takes over (a touch that turns into a scroll) and reports the pointer at 0,0.
    for (const cancelAt of ['the origin', 'where the pointer last was'] as const) {
      test(`a drag on the handle that is cancelled at ${cancelAt} writes nothing and puts the width back`, async ({ page }) => {
        await open(page, '![[a.png');
        const box = (await tools(page).handle.boundingBox())!;
        const from = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
        const widthOf = () => page.locator('.moss-popover .moss-popover-width-box').evaluate((e) => (e as HTMLElement).style.width);
        expect(await widthOf()).toBe('50%');
        await page.mouse.move(from.x, from.y);
        await page.mouse.down();
        await page.mouse.move(from.x - 60, from.y, { steps: 4 });
        expect(await widthOf()).not.toBe('50%');
        const at = cancelAt === 'the origin' ? { x: 0, y: 0 } : { x: from.x - 60, y: from.y };
        await page.evaluate((p) => window.dispatchEvent(new PointerEvent('pointercancel', { clientX: p.x, clientY: p.y, bubbles: true })), at);
        expect(await widthOf()).toBe('50%');
        // A write goes through the engine and lands a moment later; give one the time to show.
        await page.waitForTimeout(400);
        expect(await lineOf(page, 'a.png')).toBe('![[a.png|50%]]');
        await page.mouse.up();
        await page.waitForTimeout(400);
        expect(await lineOf(page, 'a.png')).toBe('![[a.png|50%]]');
        // The next drag works as usual, and one undo takes it back to where the cancelled one started.
        await page.mouse.move(from.x, from.y);
        await page.mouse.down();
        await page.mouse.move(from.x - 60, from.y, { steps: 4 });
        await page.mouse.up();
        await expect.poll(() => lineOf(page, 'a.png')).toMatch(/^!\[\[a\.png\|(?!50%)\d+%\]\]$/);
        await undo(page);
        await expect.poll(() => lineOf(page, 'a.png')).toBe('![[a.png|50%]]');
      });
    }

    test('a double press on the handle resets the width, as one undo step', async ({ page }) => {
      await open(page, '![[a.png');
      const box = (await tools(page).handle.boundingBox())!;
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      for (let i = 0; i < 2; i++) { await page.mouse.down(); await page.mouse.up(); }
      await expect.poll(() => lineOf(page, 'a.png')).toBe('![[a.png]]');
      await undo(page);
      await expect.poll(() => lineOf(page, 'a.png')).toBe('![[a.png|50%]]');
    });

    test('a picture in a grid cell has both tools, and a drag on the picture writes the area', async ({ page }) => {
      await open(page, '![[b.png');
      const t = tools(page);
      await expect(t.handle).toHaveCount(1);
      await expect(t.crop).toHaveCount(1);
      const box = (await t.stage.boundingBox())!;
      await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.2);
      await page.mouse.down();
      await page.mouse.move(box.x + box.width * 0.6, box.y + box.height * 0.7, { steps: 4 });
      await page.mouse.up();
      await expect.poll(() => lineOf(page, 'b.png')).toMatch(/^!\[\[b\.png\|focus:\d+%,\d+%,\d+%,\d+%\]\]$/);
    });

    test("a hero's file name opens the popover under ⌘-hover, with the crop and no handle", async ({ page }) => {
      const at = await page.evaluate(() => { const v = window.__view; const p = v.state.doc.toString().indexOf('c.png') + 1; const c = v.coordsAtPos(p)!; return { x: c.left + 2, y: (c.top + c.bottom) / 2 }; });
      await page.mouse.move(at.x, at.y);
      await page.keyboard.down('ControlOrMeta');
      await page.mouse.move(at.x + 1, at.y);
      await expect(page.locator('.moss-popover')).toBeVisible();
      const t = tools(page);
      await expect(t.crop).toHaveCount(1);
      await expect(t.handle).toHaveCount(0);
      await page.keyboard.up('ControlOrMeta');
    });

    test('a picture of a gallery fence with its words in the brackets has neither tool, and still shows the picture', async ({ page }) => {
      await open(page, '![gallery alt]');
      const t = tools(page);
      await expect(t.handle).toHaveCount(0);
      await expect(t.crop).toHaveCount(0);
      await expect(t.stage.locator('img')).toHaveCount(1);
    });

    test('a linked picture opens under ⌘-hover', async ({ page }) => {
      const at = await page.evaluate(() => { const v = window.__view; const p = v.state.doc.toString().indexOf('e.png') + 1; const c = v.coordsAtPos(p)!; return { x: c.left + 2, y: (c.top + c.bottom) / 2 }; });
      await page.mouse.move(at.x, at.y);
      await page.keyboard.down('ControlOrMeta');
      await page.mouse.move(at.x + 1, at.y);
      await expect(page.locator('.moss-popover')).toBeVisible();
      await expect(tools(page).handle).toHaveCount(0);
      await page.keyboard.up('ControlOrMeta');
    });
  });
}
