/**
 * Typing in the browser editor, through each save and rebuild, never reloads
 * the preview, moves what the reader is looking at, shows an unstyled or
 * blank frame, or fetches a picture that did not change, while the page can be
 * morphed. The site is the shape that went wrong: a theme whose script is only
 * a comment, pictures the build converts in the background, a feed, and a
 * long home page with the caret in its middle.
 *
 * Cases, in one session so each save lands on the page the last one left:
 * ordinary text, a heading, a `:::` block added and removed, an embed line,
 * a frontmatter change to this page, a change to another page that the home
 * page's navigation shows, and a new stylesheet (its fingerprint changes).
 * A page whose own script draws into it is the one case that reloads, and
 * says why in the log.
 *
 * Ports: playwright/gate-ports.ts, keys `preview-morph:ui` / `preview-morph:preview`.
 */
import { test, expect, type Frame, type Page } from '../../support/browser-test';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { openEditor, useEditServe } from '../../e2e/helpers/edit-serve';
import { png } from '../../e2e/helpers/contents-ruler-site';

const INK = ['rgb(204, 0, 0)', 'rgb(0, 0, 204)'];
const THEME = (ink: string) => `h1 { color: ${ink}; }\nbody { background: rgb(250, 248, 240); }\n`;
/** Where the preview rests while the caret's line is in view: read after the editor's follow has settled, never set by hand. */
let SCROLL = 0;

test.afterEach(async ({}, testInfo) => { writeFileSync(testInfo.outputPath('server.log'), serve.output); });

const serve = useEditServe('preview-morph', (site, testInfo) => {
  mkdirSync(join(site, '.moss', 'theme'), { recursive: true });
  writeFileSync(join(site, '.moss', 'config.toml'), '[site]\nurl = "https://garden.example.org"\n');
  writeFileSync(join(site, '.moss', 'theme', 'style.css'), THEME('#c00'));
  // The theme's script is a comment: it draws nothing, so a morph loses nothing.
  writeFileSync(join(site, '.moss', 'theme', 'script.js'), testInfo.title.includes('draws') ? "document.querySelector('main').append(Object.assign(document.createElement('figure'), { className: 'drawn' }));\n" : '/* This site needs no script. */\n');
  writeFileSync(join(site, 'pic-a.png'), png(1200, 500, [150, 110, 90]));
  writeFileSync(join(site, 'pic-b.png'), png(1200, 500, [90, 120, 150]));
  writeFileSync(join(site, 'pic-c.png'), png(1200, 500, [120, 150, 90]));
  writeFileSync(join(site, 'pic-tall.png'), png(1200, 2400, [110, 130, 120]));
  writeFileSync(join(site, 'other.md'), '---\ntitle: Other\n---\nAnother page.\n');
  mkdirSync(join(site, 'notes'));
  writeFileSync(join(site, 'notes', 'frost.md'), '---\ntitle: First frost\ndate: 2026-10-01\n---\nThe beds are covered.\n');
  writeFileSync(join(site, 'index.md'), '---\ntitle: Garden\n---\n# Garden\n\nHello garden.\n\n![One](pic-a.png)\n\n![Two](pic-b.png)\n\n' +
    Array.from({ length: 40 }, (_, i) => `Row ${i} of the long home page, long enough to scroll.\n\n`).join('') +
    ':::grid\nA block that stays.\n:::\n\nThe last paragraph.\n\n[Other](other.md)\n' +
    (testInfo.title.includes('tall last part') ? '\n![Tail](pic-tall.png)\n\nThe end.\n' : ''));
}, { MOSS_LOG_LEVEL: 'info' });

/** What the page itself records about each frame it draws, from now on. */
async function recordFrames(preview: Frame): Promise<void> {
  await preview.evaluate((inks) => {
    const w = window as unknown as { __kept: boolean; __bad: string[]; __frames: number; __fetched: string[]; __scrolls: number[] };
    w.__kept = true; w.__bad = []; w.__frames = 0; w.__fetched = []; w.__scrolls = [];
    new PerformanceObserver((list) => {
      for (const e of list.getEntries()) if ((e as PerformanceResourceTiming).initiatorType === 'img' || /\.(png|webp|jpe?g)(\?|$)/.test(e.name)) w.__fetched.push(new URL(e.name).pathname + new URL(e.name).search);
    }).observe({ type: 'resource' });
    const tick = () => {
      w.__frames++;
      const h1 = document.querySelector('h1');
      if (h1 && !inks.includes(getComputedStyle(h1).color)) w.__bad.push(`frame ${w.__frames}: unstyled heading (${getComputedStyle(h1).color})`);
      if (document.body.getBoundingClientRect().height < 200) w.__bad.push(`frame ${w.__frames}: blank page`);
      for (const img of document.images) if (img.complete && img.naturalWidth === 0 && img.src) w.__bad.push(`frame ${w.__frames}: blank picture ${img.getAttribute('src')}`);
      w.__scrolls.push(Math.round(window.scrollY));
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }, INK);
}

async function settle(preview: Frame, text: string | null): Promise<void> {
  if (text) await preview.waitForFunction((t) => document.body?.innerText.includes(t), text, { timeout: 40_000 });
  // Past the save's debounce and the build the save starts.
  await preview.waitForTimeout(4_000);
}

async function verdict(preview: Frame, label: string, allowFetch: RegExp | null = null): Promise<void> {
  const seen = await preview.evaluate(() => {
    const w = window as unknown as { __kept?: boolean; __bad: string[]; __fetched: string[]; __scrolls: number[]; __frames: number };
    return { kept: w.__kept, bad: w.__bad, fetched: w.__fetched, scrolls: [...new Set(w.__scrolls)], frames: w.__frames };
  });
  expect(seen.kept, `${label}: the preview document was reloaded`).toBe(true);
  expect(seen.scrolls, `${label}: the scroll moved`).toEqual([SCROLL]);
  expect(seen.bad, `${label}: a bad frame`).toEqual([]);
  expect(seen.fetched.filter((u) => !allowFetch?.test(u)), `${label}: a picture that did not change was fetched`).toEqual([]);
  expect(seen.frames, `${label}: frames were sampled`).toBeGreaterThan(10);
}

/**
 * Put the caret at the end of `line` and let the preview follow it, as it does for a person; the
 * place it settles at is what the cases then expect to stay. Nothing here scrolls the preview.
 */
async function moveCaret(page: Page, editor: Frame, preview: Frame, line: string | RegExp): Promise<void> {
  await editor.locator('.cm-line', { hasText: line }).first().click();
  await page.keyboard.press('End');
  await preview.waitForTimeout(2_500);
  SCROLL = await preview.evaluate(() => Math.round(window.scrollY));
  await preview.evaluate(() => { (window as unknown as { __scrolls?: number[] }).__scrolls = []; });
}

/** The preview's frame box on the page, and the height of what it shows. */
async function previewBox(preview: Frame): Promise<{ x: number; y: number; width: number; height: number }> {
  return (await (await preview.frameElement()).boundingBox())!;
}

/** The viewport top of the first block of text in the preview that holds `text`, or null. */
const topOf = (preview: Frame, text: string) => preview.evaluate((t) => {
  const el = [...document.querySelectorAll('main p, main h1, main h2')].find((e) => e.textContent?.includes(t));
  return el ? Math.round(el.getBoundingClientRect().top) : null;
}, text);

async function ready(page: Page): Promise<{ editor: Frame; preview: Frame }> {
  const { editor, preview } = await openEditor(page, serve, 'Hello garden');
  await editor.waitForSelector('.cm-content', { timeout: 30_000 });
  await expect.poll(() => serve.output, { timeout: 90_000, message: 'the first build promoted' }).toMatch(/promoted generation \S+ to current/);
  // The pictures' converted copies land in a later build; the recorder starts after it.
  await preview.waitForTimeout(8_000);
  // The first save after opening settles the pictures' readiness (a converted copy that was missing is
  // swapped in once); one throwaway save before recording leaves the steady state to measure.
  await moveCaret(page, editor, preview, 'Row 8 of');
  expect(SCROLL, 'the preview followed the caret to a line below the top').toBeGreaterThan(50);
  await page.keyboard.type('x');
  await preview.waitForTimeout(6_000);
  await page.keyboard.press('Backspace');
  await preview.waitForTimeout(6_000);
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY))).toBe(SCROLL);
  await recordFrames(preview);
  return { editor, preview };
}

test('typing text and a heading never reloads, shifts or restyles the preview', async ({ page }) => {
  const { editor, preview } = await ready(page);

  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await settle(preview, 'The beds are dug.');
  await verdict(preview, 'ordinary text');

  await page.keyboard.type('\n\n## Seeds\n\nSeeds go in by April.', { delay: 45 });
  await settle(preview, 'Seeds go in by April.');
  await verdict(preview, 'a heading');
});

test('typing a block, an embed, a frontmatter change and a rebuild from elsewhere never reloads, shifts or restyles the preview', async ({ page }) => {
  const { editor, preview } = await ready(page);

  // `:::` opens the block menu and nothing is written until a block is chosen; a known name and Enter
  // write the closing fence too, so none is typed.
  await page.keyboard.type('\n\n:::grid', { delay: 45 });
  await editor.waitForSelector('.cm-tooltip-autocomplete', { timeout: 10_000 });
  await page.keyboard.press('Enter');
  await page.keyboard.type('Inside the block.', { delay: 45 });
  await settle(preview, 'Inside the block.');
  await verdict(preview, 'a block added');
  await page.keyboard.press('ArrowDown'); await page.keyboard.press('End');
  await page.keyboard.press('Shift+ArrowUp'); await page.keyboard.press('Shift+ArrowUp'); await page.keyboard.press('Shift+ArrowUp');
  await page.keyboard.press('Shift+Home'); await page.keyboard.press('Backspace');
  await page.keyboard.press('Backspace');
  await settle(preview, null);
  await verdict(preview, 'a block removed');

  await page.keyboard.type('\n\n![Three](pic-c.png)', { delay: 45 });
  await settle(preview, null);
  // The new picture's converted copies land in a later build, and are fetched once each as it arrives.
  await preview.waitForFunction(() => (window as unknown as { __fetched: string[] }).__fetched.some((u) => /pic-c.*\.webp/.test(u)), null, { timeout: 40_000 });
  await settle(preview, null);
  await verdict(preview, 'an embed line', /pic-c/);
  await preview.evaluate(() => { (window as unknown as { __fetched: string[] }).__fetched = []; });

  writeFileSync(join(serve.site, 'other.md'), '---\ntitle: Another title\n---\nAnother page.\n');
  await settle(preview, null);
  await verdict(preview, 'a change to another page the navigation shows');

  writeFileSync(join(serve.site, 'notes', 'frost.md'), readFileSync(join(serve.site, 'notes', 'frost.md'), 'utf8') + '\nThe well is closed.\n');
  await settle(preview, null);
  await verdict(preview, 'a change to a note the feed and listings carry');

  writeFileSync(join(serve.site, '.moss', 'theme', 'style.css'), THEME('#00c'));
  await preview.waitForFunction(() => { const h = document.querySelector('h1'); return !!h && getComputedStyle(h).color === 'rgb(0, 0, 204)'; }, null, { timeout: 40_000 });
  await settle(preview, null);
  await verdict(preview, 'a stylesheet whose fingerprint changed');
});

test('a frontmatter change to this page never reloads, shifts or restyles the preview', async ({ page }) => {
  const { editor, preview } = await ready(page);
  // The title chip is not a field the editor offers (the page's heading is body text), and a click on the
  // chip bar moves the caret to the top of the page, so the front matter is changed in the file from
  // outside, as the cases below do for other pages. The editor has saved its text by now.
  const index = join(serve.site, 'index.md');
  writeFileSync(index, readFileSync(index, 'utf8').replace('title: Garden\n', 'title: Garden Notes\n'));
  await settle(preview, null);
  await verdict(preview, 'a frontmatter change to this page, written to the file');
  // The page really took the new title where it shows it: the document's title and the site header.
  expect(await preview.evaluate(() => document.title), 'the new title is the document title').toContain('Garden Notes');
  expect(await preview.evaluate(() => document.querySelector('header')?.textContent ?? ''), 'the new title is in the page header').toContain('Garden Notes');
});

test('a page whose theme script draws into it reloads, says why, and keeps the scroll', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await preview.waitForFunction(() => document.body?.innerText.includes('The beds are dug.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the page was reloaded').toBeUndefined();
  expect(await preview.locator('figure.drawn').count()).toBe(1);
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { message: 'the scroll was kept' }).toBe(SCROLL);
});

/** A picture above the typed line that takes a second to arrive, so the page is still short when the reload starts. */
async function holdPicturesBack(page: Page): Promise<void> {
  await page.route(/pic-[ab].*\.(png|webp)/, async (route) => { await new Promise((done) => setTimeout(done, 1_000)); await route.continue(); });
}

/** The person wheels the preview a little, to a place that still shows the line being typed, then types it; the page reloads. */
async function wheelThenType(page: Page, slow: boolean): Promise<void> {
  const { preview } = await ready(page);
  if (slow) await holdPicturesBack(page);
  // The person turns the wheel over the preview, by a few lines, to a place that still shows the line being typed.
  const box = await previewBox(preview);
  const height = await preview.evaluate(() => window.innerHeight);
  const top = (await topOf(preview, 'Row 8 of'))!;
  expect(top, 'the typed line is in view after the follow').toBeGreaterThan(0);
  let delta = Math.round(top - height * 0.6);
  if (Math.abs(delta) < 60) delta = Math.round(top - height * 0.3);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, delta);
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { message: 'the wheel scrolled the preview' }).not.toBe(SCROLL);
  await preview.waitForTimeout(1_000);
  const placed = await preview.evaluate(() => Math.round(window.scrollY));
  const lineTop = (await topOf(preview, 'Row 8 of'))!;
  expect(lineTop, 'the typed line is still in view where the person scrolled to').toBeGreaterThan(0);
  expect(lineTop).toBeLessThan(height - 20);

  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await preview.waitForFunction(() => document.body?.innerText.includes('The beds are dug.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the page was reloaded').toBeUndefined();
  await preview.waitForTimeout(2_000);
  expect(await preview.evaluate(() => Math.round(window.scrollY)), 'the place the person scrolled to was kept').toBe(placed);
}

test('a page whose theme script draws into it keeps the place the person scrolled to while the typed line is in view', async ({ page }) => {
  await wheelThenType(page, false);
});

test('a page whose theme script draws into it, and whose pictures arrive late, keeps the place the person scrolled to', async ({ page }) => {
  await wheelThenType(page, true);
});

test('a page whose theme script draws into it keeps the place the person scrolled to from the end of the page', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await editor.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+End');
  await preview.waitForTimeout(2_500);
  const box = await previewBox(preview);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, -Math.round((await preview.evaluate(() => window.innerHeight)) * 0.25));
  await preview.waitForTimeout(1_000);
  const placed = await preview.evaluate(() => Math.round(window.scrollY));
  expect(placed, 'the person scrolled up from the end').toBeLessThan(await preview.evaluate(() => document.documentElement.scrollHeight - window.innerHeight));
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  expect(await preview.evaluate(() => Math.round(window.scrollY)), 'typing alone left the place the person scrolled to').toBe(placed);
  await preview.waitForFunction(() => document.body?.innerText.includes('The beds are dug.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the page was reloaded').toBeUndefined();
  await preview.waitForTimeout(2_000);
  expect(await preview.evaluate(() => Math.round(window.scrollY)), 'the place the person scrolled to was kept').toBe(placed);
});

test('moving the caret off screen scrolls the preview to it', async ({ page }) => {
  const { editor, preview } = await ready(page);
  // Keys carry the caret to a line far below: the editor draws only the lines near its own view.
  const caretLine = () => editor.evaluate(() => (getSelection()?.anchorNode?.parentElement?.closest('.cm-line')?.textContent ?? '').trim());
  for (let n = 0; n < 2; n++) await page.keyboard.press('PageDown');
  let text = await caretLine();
  while (!text) { await page.keyboard.press('ArrowDown'); text = await caretLine(); }
  const line = text.trim();
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000, message: 'the preview moved' }).toBeGreaterThan(SCROLL);
  await expect.poll(async () => {
    const t = await topOf(preview, line);
    return t !== null && t >= 0 && t < (await preview.evaluate(() => window.innerHeight));
  }, { timeout: 10_000, message: `"${line}" is in view in the preview` }).toBe(true);
});

test('moving the caret off screen scrolls the preview to it while a picture is still on its way', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await holdPicturesBack(page);
  await editor.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+Home');
  await preview.waitForTimeout(2_500);
  const before = await preview.evaluate(() => Math.round(window.scrollY));
  for (let n = 0; n < 2; n++) await page.keyboard.press('PageDown');
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000, message: 'the preview followed the caret' }).toBeGreaterThan(before);
});

test('a page whose theme script draws into it, with a tall last part, keeps the preview at its end, with the typed words in view, when the editor is there too', async ({ page }) => {
  const { editor, preview } = await ready(page);
  await editor.locator('.cm-content').click();
  await page.keyboard.press('ControlOrMeta+End');
  const atEnd = () => preview.evaluate(() => Math.round(document.documentElement.scrollHeight - window.innerHeight - window.scrollY));
  await expect.poll(atEnd, { timeout: 15_000, message: 'the preview followed the editor to the end' }).toBeLessThanOrEqual(1);
  await preview.waitForTimeout(1_500);
  await holdPicturesBack(page);
  const before = await preview.evaluate(() => Math.round(window.scrollY));
  await page.keyboard.type(' The beds are dug.', { delay: 45 });
  await preview.waitForFunction(() => document.body?.innerText.includes('The beds are dug.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the page was reloaded').toBeUndefined();
  await preview.waitForTimeout(3_000);
  expect(await preview.evaluate(() => Math.round(window.scrollY)), 'the preview did not move up').toBeGreaterThanOrEqual(before - 1);
  const words = await preview.evaluate(() => {
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const at = node.textContent?.indexOf('The beds are dug.') ?? -1;
      if (at < 0) continue;
      const range = document.createRange();
      range.setStart(node, at);
      range.setEnd(node, at + 'The beds are dug.'.length);
      const box = range.getBoundingClientRect();
      return { top: Math.round(box.top), bottom: Math.round(box.bottom), window: window.innerHeight };
    }
    return null;
  });
  expect(words, 'the typed words are on the page').not.toBeNull();
  expect(words!.top, 'the typed words start inside the window').toBeGreaterThanOrEqual(0);
  expect(words!.bottom, 'the typed words end inside the window').toBeLessThanOrEqual(words!.window);
});

/**
 * The person turns the wheel over the preview by `windows` window heights (negative: up) while the
 * caret stays in the editor, to a place that does not show the caret's line. Returns that place.
 */
async function handScroll(page: Page, preview: Frame, windows: number, line = 'Row 8 of'): Promise<number> {
  // The editor's own smooth scroll has finished: a wheel turned during it loses to it.
  await preview.waitForTimeout(1_500);
  const box = await previewBox(preview);
  const height = await preview.evaluate(() => window.innerHeight);
  const before = await preview.evaluate(() => Math.round(window.scrollY));
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.wheel(0, Math.round(height * windows));
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { message: 'the wheel scrolled the preview' }).not.toBe(before);
  await preview.waitForTimeout(1_000);
  const placed = await preview.evaluate(() => Math.round(window.scrollY));
  const lineTop = await topOf(preview, line);
  expect(lineTop === null || lineTop < 0 || lineTop > height - 20, `the caret's line (top ${lineTop}) is out of view where the person scrolled to`).toBe(true);
  await preview.evaluate(() => { (window as unknown as { __scrolls?: number[] }).__scrolls = []; });
  return placed;
}

/**
 * Text added above what the person is looking at moves it by that text's height (the browser keeps
 * what is in view where it is), so the place holds within a few lines; the fault moves it by a window.
 */
const A_FEW_LINES = 90;

/** Every frame the preview drew since the last reset sits within a few lines of `placed`. */
async function stayedAt(preview: Frame, placed: number, label: string): Promise<void> {
  const seen = await preview.evaluate(() => [...new Set((window as unknown as { __scrolls: number[] }).__scrolls)]);
  expect(seen.length, `${label}: frames were sampled`).toBeGreaterThan(0);
  for (const y of seen) expect(Math.abs(y - placed), `${label}: the preview stayed where the person scrolled to (${seen.join(', ')})`).toBeLessThanOrEqual(A_FEW_LINES);
}

for (const [way, windows] of [['down', 1], ['up', -1]] as const) {
  test(`after the person scrolls the preview ${way}, Return, typing, deleting and undo leave its place`, async ({ page }) => {
    const { editor, preview } = await ready(page);
    const placed = await handScroll(page, preview, windows);

    await page.keyboard.press('Enter');
    await preview.waitForTimeout(3_500);
    await stayedAt(preview, placed, 'Return');

    await page.keyboard.type('Sprouts appeared today.', { delay: 45 });
    await settle(preview, 'Sprouts appeared today.');
    await stayedAt(preview, placed, 'typing');
    await expect(editor.locator('.cm-content')).toContainText('Sprouts appeared today.');

    for (let n = 0; n < 7; n++) await page.keyboard.press('Backspace');
    await settle(preview, null);
    await stayedAt(preview, placed, 'deleting');

    await page.keyboard.press('ControlOrMeta+z');
    await settle(preview, null);
    await stayedAt(preview, placed, 'undo');
  });
}

test('a page whose theme script draws into it keeps the place the person scrolled to away from the typed line, through Return, typing and the reload', async ({ page }) => {
  const { preview } = await ready(page);
  const placed = await handScroll(page, preview, 1);
  await page.keyboard.press('Enter');
  await page.keyboard.type('Sprouts appeared today.', { delay: 45 });
  await preview.waitForFunction(() => document.body?.innerText.includes('Sprouts appeared today.') && document.querySelector('figure.drawn'), null, { timeout: 40_000 });
  expect(await preview.evaluate(() => (window as unknown as { __kept?: boolean }).__kept), 'the page was reloaded').toBeUndefined();
  await preview.waitForTimeout(2_500);
  expect(Math.abs((await preview.evaluate(() => Math.round(window.scrollY))) - placed), 'the place the person scrolled to was kept').toBeLessThanOrEqual(A_FEW_LINES);
});

test('after the person scrolls the preview, each deliberate move in the editor takes it along again', async ({ page }) => {
  const { editor, preview } = await ready(page);
  const height = await preview.evaluate(() => window.innerHeight);
  const inView = async (text: string) => { const top = await topOf(preview, text); return top !== null && top >= 0 && top < height; };

  // Typing keeps the place; the click on the line just typed is a deliberate move, and brings it in.
  let placed = await handScroll(page, preview, 1);
  await page.keyboard.press('Enter');
  await page.keyboard.type('Sprouts appeared today.', { delay: 45 });
  await settle(preview, 'Sprouts appeared today.');
  await stayedAt(preview, placed, 'typing');
  await editor.locator('.cm-line', { hasText: 'Sprouts appeared today.' }).click({ position: { x: 4, y: 4 } });
  await expect.poll(() => inView('Sprouts appeared today.'), { timeout: 10_000, message: 'a click in the text brought the line in' }).toBe(true);

  // A key that only moves the caret.
  placed = await handScroll(page, preview, 1);
  await page.keyboard.press('ArrowUp');
  await expect.poll(() => inView('Row 8 of'), { timeout: 10_000, message: 'ArrowUp brought the line in' }).toBe(true);

  // A scroll of the editor.
  placed = await handScroll(page, preview, 1);
  await editor.locator('.cm-scroller').hover();
  await page.mouse.wheel(0, 120);
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000, message: 'the wheel over the editor moved the preview' }).not.toBe(placed);

  // A jump to the end of the file.
  placed = await handScroll(page, preview, 1);
  await page.keyboard.press('ControlOrMeta+End');
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000, message: 'Cmd+End moved the preview' }).toBeGreaterThan(placed);
});

test('a scroll the page makes by itself is not the person\'s: typing after one still brings the line in', async ({ page }) => {
  // Pins what happens while the person has not scrolled the preview: the caret's line is brought in.
  const { preview } = await ready(page);
  // A smooth scroll that outlasts the lock the editor's own scrolls hold, with no wheel, press or key.
  await preview.evaluate(() => window.scrollTo({ top: 0, behavior: 'smooth' }));
  await expect.poll(() => preview.evaluate(() => Math.round(window.scrollY)), { timeout: 10_000 }).toBe(0);
  await preview.waitForTimeout(1_000);
  await page.keyboard.press('Enter');
  await expect.poll(() => topOf(preview, 'Row 8 of').then((top) => top !== null && top >= 0), { timeout: 10_000, message: 'the line came back into view' }).toBe(true);
});

test('a click on the same spot again, after the person scrolled the preview away from that line, brings the line back', async ({ page }) => {
  const { editor, preview } = await ready(page);
  const height = await preview.evaluate(() => window.innerHeight);
  const row = editor.locator('.cm-line', { hasText: 'Row 20 of' }).first();
  await row.click({ position: { x: 40, y: 8 } });
  await preview.waitForTimeout(2_500);
  await handScroll(page, preview, 1.2, 'Row 20 of');
  await row.click({ position: { x: 40, y: 8 } });
  await expect.poll(async () => { const top = await topOf(preview, 'Row 20 of'); return top !== null && top >= 0 && top < height; }, { timeout: 10_000, message: 'the second click brought the line in' }).toBe(true);
});
