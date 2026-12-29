// The embed popover's hold-to-peek and its hint. jsdom has no pointer travel, so only a browser can say the
// pointer is never over neither for long enough to close it, and that a plain hover opens nothing.
import { expect, test } from '../../support/browser-test';
import { settle } from './first-paint';
import type { Page } from '@playwright/test';

const open = (page: Page) => page.locator('.moss-popover').count();
const tile = (page: Page, embed: string) => page.locator('.cm-line', { hasText: embed }).locator('.cm-tile');
/** The dismissal arms one timer after the opening press, so that press cannot close it: let that timer run. */
const armed = (page: Page) => page.evaluate(() => new Promise((done) => setTimeout(done)));
const head = (page: Page) => page.evaluate(() => (window as unknown as { __view: { state: { selection: { main: { head: number } } } } }).__view.state.selection.main.head);
const docText = (page: Page) => page.evaluate(() => (window as unknown as { __view: { state: { doc: { toString(): string } } } }).__view.state.doc.toString());
const at = async (page: Page, text: string) => (await docText(page)).indexOf(text);

/** The peek key and the hint each platform names; the harness reads `navigator.platform`. */
const PLATFORMS = [
  { name: 'Mac', platform: 'MacIntel', key: 'Meta', hint: 'Hold ⌘ to preview' },
  { name: 'Windows and Linux', platform: 'Linux x86_64', key: 'Control', hint: 'Hold Ctrl to preview' },
] as const;

/** Where the text of the first line that holds `needle` begins: the line's own inset, where the margin tiles end. */
const textLeft = (page: Page, needle = 'photo.svg') => page.evaluate((n) => {
  const line = [...document.querySelectorAll('.cm-line')].find((l) => l.textContent?.includes(n))!;
  return line.getBoundingClientRect().left + parseFloat(getComputedStyle(line).paddingLeft);
}, needle);

async function load(page: Page, platform = 'MacIntel') {
  // Chromium reads `userAgentData.platform` before `navigator.platform`.
  await page.addInitScript((p) => {
    Object.defineProperty(Navigator.prototype, 'platform', { get: () => p, configurable: true });
    Object.defineProperty(Navigator.prototype, 'userAgentData', { get: () => ({ platform: p }), configurable: true });
  }, platform);
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
}

async function peek(page: Page, key = 'Meta') {
  await load(page, key === 'Meta' ? 'MacIntel' : 'Linux x86_64');
  const line = page.locator('.cm-line', { hasText: '![[logo.png]]' });
  const box = (await line.boundingBox())!;
  await page.keyboard.down(key);
  await page.mouse.move(box.x + 40, box.y + box.height / 2);
  await page.mouse.move(box.x + 44, box.y + box.height / 2);
  await expect(page.locator('.moss-popover[data-mode="peek"]')).toHaveCount(1);
  await page.keyboard.up(key);
  return box;
}

for (const { name, platform, key, hint } of PLATFORMS) {
  test(`${name}: a plain hover opens no popover and rests on a hint that names the key`, async ({ page }) => {
    await load(page, platform);
    const box = (await page.locator('.cm-line', { hasText: '![[logo.png]]' }).boundingBox())!;
    await page.mouse.move(box.x + 40, box.y + box.height / 2);
    await page.mouse.move(box.x + 44, box.y + box.height / 2);
    await expect(page.locator('.moss-tooltip.visible')).toHaveText(hint);
    expect(await open(page)).toBe(0);
    // The key opens the peek and takes the hint down.
    await page.keyboard.down(key);
    await expect(page.locator('.moss-popover[data-mode="peek"]')).toHaveCount(1);
    await expect(page.locator('.moss-tooltip.visible')).toHaveCount(0);
    await page.keyboard.up(key);
  });

  test(`${name}: the other platform's key opens nothing, and the peek closes once the pointer has left the page`, async ({ page }) => {
    await load(page, platform);
    const box = (await page.locator('.cm-line', { hasText: '![[logo.png]]' }).boundingBox())!;
    const other = key === 'Meta' ? 'Control' : 'Meta';
    await page.keyboard.down(other);
    await page.mouse.move(box.x + 40, box.y + box.height / 2);
    await page.mouse.move(box.x + 44, box.y + box.height / 2);
    await page.waitForTimeout(400);
    expect(await open(page)).toBe(0);
    await page.keyboard.up(other);
    await page.keyboard.down(key);
    await page.mouse.move(box.x + 46, box.y + box.height / 2);
    await expect(page.locator('.moss-popover[data-mode="peek"]')).toHaveCount(1);
    await page.keyboard.up(key);
    await page.mouse.move(-20, -20);
    await expect(page.locator('.moss-popover')).toHaveCount(0);
  });
}

test('a peek takes no focus and stays on its line with Cmd released', async ({ page }) => {
  await peek(page);
  expect(await page.evaluate(() => document.activeElement?.closest('.moss-popover') ?? null)).toBeNull();
  await page.waitForTimeout(600);
  expect(await open(page)).toBe(1);
});

test('crossing from the line to the popover on a slow diagonal never closes it', async ({ page }) => {
  // On the page's own clock each step rests longer than the grace, however fast the machine: a gap on the way closes it.
  await page.clock.install();
  const line = await peek(page);
  await page.clock.pauseAt(await page.evaluate(() => Date.now() + 60_000));
  const pop = (await page.locator('.moss-popover').boundingBox())!;
  const from = { x: line.x + 10, y: line.y + 2 };
  const to = { x: pop.x + pop.width - 20, y: pop.y + pop.height - 20 };
  const steps = 30;
  for (let i = 1; i <= steps; i++) {
    await page.mouse.move(from.x + ((to.x - from.x) * i) / steps, from.y + ((to.y - from.y) * i) / steps);
    await page.clock.runFor(300);
    expect(await open(page), `step ${i}`).toBe(1);
  }
  await page.clock.runFor(600);
  expect(await open(page)).toBe(1);
  await page.mouse.move(pop.x + pop.width + 200, pop.y + pop.height + 100, { steps: 5 });
  await page.clock.runFor(600);
  await expect(page.locator('.moss-popover')).toHaveCount(0);
});

test('Mod-Shift-y opens the popover of the embed at the caret, and Escape closes it', async ({ page }) => {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  await page.locator('.cm-line', { hasText: '![[paper.pdf]]' }).click();
  await page.keyboard.press('ControlOrMeta+Shift+y');
  await expect(page.locator('.moss-popover[data-mode="pinned"]')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(page.locator('.moss-popover')).toHaveCount(0);
  await expect(page.locator('.cm-content')).toBeFocused();
});

test('a page embed shows its own blocks as built, runs nothing, follows no link and redraws after a rebuild', async ({ page }) => {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  await page.locator('.cm-line', { hasText: '![[note]]' }).click();
  await page.keyboard.press('ControlOrMeta+Shift+y');
  let windows = 0;
  page.context().on('page', () => windows++);
  const shown = page.frameLocator('.moss-popover-page');
  await expect(shown.locator('body')).toContainText('Embedded note');
  await expect(shown.locator('body')).not.toContainText('Host only');
  expect(await shown.locator('section p').evaluate((el) => getComputedStyle(el).color), "the page's :root and ancestor rules apply").toBe('rgb(1, 2, 3)');
  expect((await page.locator('.moss-popover-page').boundingBox())!.height, 'the frame is as tall as what it shows').toBeGreaterThanOrEqual(120);
  await shown.locator('#run').click();
  await shown.locator('#go').click();
  await shown.locator('#self').click();
  await page.waitForTimeout(500);
  await expect(shown.locator('body'), 'no link was followed').toContainText('Embedded note');
  expect(windows, 'no window opened').toBe(0);
  expect(new URL(page.url()).pathname).toBe('/playwright/fixtures/embed-popover/harness.html');
  expect(await page.evaluate(() => (window as unknown as { __ran?: string }).__ran ?? null), 'no script, handler or javascript: link ran').toBeNull();
  await page.evaluate(() => (window as unknown as { __rebuild(t: string): void }).__rebuild('After the rebuild'));
  await expect(shown.locator('body')).toContainText('After the rebuild');
});

// Drawing is pointer travel on a real picture: jsdom has no layout, so only a browser can say the
// area lands where the pointer went, and that the line is written once, on release.
test('dragging on a picture draws the area, marks the frame that cuts it, and writes the line on release', async ({ page }) => {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  await page.locator('.cm-line', { hasText: '![[photo.svg]]' }).click();
  await page.keyboard.press('ControlOrMeta+Shift+Y');
  const stage = page.locator('.moss-picture-stage');
  await expect(stage).toBeVisible();
  await expect(page.locator('.moss-picture-frame')).toHaveCount(2);
  const box = (await stage.boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.1, box.y + box.height * 0.2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.8, box.y + box.height * 0.6, { steps: 4 });
  await expect(page.locator('.moss-picture-frame[data-frame="grid_cell"]')).toHaveAttribute('data-cut', 'true');
  await expect(page.locator('.moss-picture-frame[data-frame="hero_desktop"]')).not.toHaveAttribute('data-cut', 'true');
  await expect(page.locator('.cm-line', { hasText: '![[photo.svg' })).not.toContainText('focus:');
  await page.mouse.up();
  await expect(page.locator('.cm-line', { hasText: '![[photo.svg' })).toContainText(/focus:\d+%,\d+%,\d+%,\d+%/);
});

// A tool that does nothing is not shown: `hidden` must hold against the stylesheet's own display.
test('a picture no frame crops has no crop tool on show: no checkbox, no frames, no area', async ({ page }) => {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  await page.locator('.cm-line', { hasText: '![[solo.svg]]' }).click();
  await page.keyboard.press('ControlOrMeta+Shift+Y');
  await expect(page.locator('.moss-picture-stage')).toBeVisible();
  await page.waitForTimeout(300);
  await expect(page.locator('.moss-picture-stage')).not.toHaveAttribute('role', 'slider');
  for (const part of ['.moss-picture-whole-label', '.moss-picture-frames', '.moss-picture-area', '.moss-picture-point']) {
    await expect(page.locator(part), part).toBeHidden();
  }
});

// The engine lists the pictures of the last build, one behind an edit: a hero typed a moment ago has no frame until
// that build lands, and the card that is already open must take the frame then, not keep its answer from opening.
test('a card opened before the build lands offers the crop once it has', async ({ page }) => {
  await page.goto('/playwright/fixtures/embed-popover/harness.html');
  await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
  await page.locator('.cm-line', { hasText: '![[solo.svg]]' }).click();
  await page.keyboard.press('ControlOrMeta+Shift+Y');
  await expect(page.locator('.moss-picture-stage')).toBeVisible();
  await page.waitForTimeout(200);
  await expect(page.locator('.moss-picture-stage')).not.toHaveAttribute('role', 'slider');
  await page.evaluate(() => (window as unknown as { __finishBuild(): void }).__finishBuild());
  await expect(page.locator('.moss-picture-stage')).toHaveAttribute('role', 'slider');
  await expect(page.locator('.moss-picture-frame')).toHaveCount(1);
  await expect(page.locator('.moss-picture-whole-label')).toBeVisible();
  const box = (await page.locator('.moss-picture-stage').boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.7, box.y + box.height * 0.8, { steps: 4 });
  await page.mouse.up();
  await expect(page.locator('.cm-line', { hasText: '![[solo.svg' })).toContainText(/focus:\d+%,\d+%,\d+%,\d+%/);
});

test.describe('a pinned popover closes on any press outside it, and on Escape', () => {
  const pin = async (page: Page, which = '![[logo.png]]') => {
    await load(page);
    await page.locator('.cm-line', { hasText: which }).click();
    await page.keyboard.press('Meta+Shift+y');
    await expect(page.locator('.moss-popover[data-mode="pinned"]')).toHaveCount(1);
    await armed(page);
  };

  test('the text (the caret lands there), the margin and the rest of the page', async ({ page }) => {
    await pin(page);
    // Above the embed: the popover hangs below it and covers the lines after.
    const intro = page.locator('.cm-line', { hasText: 'Intro.' });
    await intro.click({ position: { x: 5, y: 5 } });
    await expect(page.locator('.moss-popover')).toHaveCount(0);
    expect(await head(page), 'the closing press placed the caret on the line it landed on').toBe(await at(page, 'Intro.'));
    await expect(page.locator('.cm-content')).toBeFocused();
    await pin(page);
    await page.mouse.click(10, 300);
    await expect(page.locator('.moss-popover')).toHaveCount(0);
  });

  test('the preview, a frame of its own that sends no press to this page', async ({ page }) => {
    await pin(page);
    await page.locator('#preview').click();
    await expect(page.locator('.moss-popover')).toHaveCount(0);
  });

  test('a press inside it, and a handle dragged out past its edge, keep it; Escape closes it', async ({ page }) => {
    await pin(page, '![[paper.pdf]]');
    const pop = page.locator('.moss-popover');
    await pop.locator('.moss-popover-title').click();
    await expect(pop).toHaveCount(1);
    const handle = (await pop.locator('.moss-resize-handle').boundingBox())!;
    await page.mouse.move(handle.x + 2, handle.y + 2);
    await page.mouse.down();
    await page.mouse.move(handle.x - 300, handle.y + 2, { steps: 5 });
    await page.mouse.up();
    await expect(pop).toHaveCount(1);
    await page.keyboard.press('Escape');
    await expect(pop).toHaveCount(0);
  });

  test('a change made in it is kept, and the press that closes it leaves the text as written', async ({ page }) => {
    await pin(page, '![[paper.pdf]]');
    const handle = (await page.locator('.moss-popover .moss-resize-handle').boundingBox())!;
    await page.mouse.move(handle.x + 2, handle.y + 2);
    await page.mouse.down();
    await page.mouse.move(handle.x - 60, handle.y + 2, { steps: 5 });
    await page.mouse.up();
    await expect.poll(() => docText(page)).toMatch(/!\[\[paper\.pdf\|[^\]]+\]\]/);
    const written = await docText(page);
    await page.locator('.cm-line', { hasText: 'Intro.' }).click({ position: { x: 5, y: 5 } });
    await expect(page.locator('.moss-popover')).toHaveCount(0);
    expect(await docText(page)).toBe(written);
  });

  test('the window losing focus closes it', async ({ page }) => {
    await pin(page);
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(page.locator('.moss-popover')).toHaveCount(0);
  });
});

test.describe('the margin tile', () => {
  test('Cmd over it peeks, a press pins that peek, and a second press closes it', async ({ page }) => {
    await load(page);
    const box = (await tile(page, '![[logo.png]]').boundingBox())!;
    await page.keyboard.down('Meta');
    await page.mouse.move(box.x + 6, box.y + 6);
    await page.mouse.move(box.x + 12, box.y + 12);
    await expect(page.locator('.moss-popover[data-mode="peek"]')).toHaveCount(1);
    await page.keyboard.up('Meta');
    await page.mouse.down();
    await page.mouse.up();
    await expect(page.locator('.moss-popover[data-mode="pinned"]')).toHaveCount(1);
    await page.mouse.down();
    await page.mouse.up();
    await expect(page.locator('.moss-popover')).toHaveCount(0);
  });

  test('a rest on it, key up, names the key and opens nothing', async ({ page }) => {
    await load(page);
    const box = (await tile(page, '![[logo.png]]').boundingBox())!;
    await page.mouse.move(box.x + 6, box.y + 6);
    await page.mouse.move(box.x + 12, box.y + 12);
    await expect(page.locator('.moss-tooltip.visible')).toHaveText('Hold ⌘ to preview');
    expect(await open(page)).toBe(0);
  });

  test('pressing another tile while one is pinned shows that embed, not both and not none', async ({ page }) => {
    await load(page);
    await tile(page, '![[logo.png]]').click();
    await expect(page.locator('.moss-popover[data-mode="pinned"] .moss-popover-title')).toHaveText('logo.png');
    await tile(page, '![[paper.pdf]]').click();
    await expect(page.locator('.moss-popover')).toHaveCount(1);
    await expect(page.locator('.moss-popover[data-mode="pinned"] .moss-popover-title')).toHaveText('paper.pdf');
    // It is armed afresh: a press outside still closes it.
    await armed(page);
    await page.mouse.click(10, 300);
    await expect(page.locator('.moss-popover')).toHaveCount(0);
  });
});

test('a peek the window loses focus under, with the pointer at rest, closes once the grace has passed', async ({ page }) => {
  // A screenshot chord: the pointer rests on the link, Cmd opens the peek, and the window blurs before Cmd is released here.
  await load(page);
  const box = (await page.locator('.cm-line', { hasText: '![[logo.png]]' }).boundingBox())!;
  await page.mouse.move(box.x + 40, box.y + box.height / 2);
  await page.mouse.move(box.x + 44, box.y + box.height / 2);
  await page.keyboard.down('Meta');
  await expect(page.locator('.moss-popover[data-mode="peek"]')).toHaveCount(1);
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  await expect(page.locator('.moss-popover')).toHaveCount(0);
  await page.keyboard.up('Meta');
});

// A split window's pane is narrow but its pointer is a mouse: the popover is a card that fits the
// pane and hangs under its line, not the phone's bottom sheet.
for (const height of [720, 480]) test.describe(`in a 498 px pane with a mouse, ${height} px tall`, () => {
  test.use({ viewport: { width: 498, height } });

  test('a picture popover is a card under its line, inside the pane, and a click outside closes it', async ({ page }) => {
    // The picture arrives after the card is placed, as a real file does.
    await page.route('**/photo.svg', async (route) => { await new Promise((done) => setTimeout(done, 700)); await route.continue(); });
    await page.goto('/playwright/fixtures/embed-popover/harness.html');
    await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
    const line = page.locator('.cm-line', { hasText: '![[photo.svg' });
    await line.click();
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    const popover = page.locator('.moss-popover[data-mode="pinned"]');
    await expect(popover.locator('.moss-picture-stage')).toBeVisible();
    await expect(popover).not.toHaveAttribute('data-placement', 'sheet');
    await page.waitForFunction(() => (document.querySelector('.moss-picture-img') as HTMLImageElement | null)?.complete === true);
    await page.waitForTimeout(200);
    const box = (await popover.boundingBox())!;
    const text = await textLeft(page);
    const lineBox = (await line.boundingBox())!;
    expect(box.width, 'a card, not the pane').toBeLessThanOrEqual(340);
    expect(box.x, 'a margin on the left').toBeGreaterThanOrEqual(8);
    expect(box.x + box.width, 'a margin on the right').toBeLessThanOrEqual(498 - 8);
    expect(box.x, "never over the margin's tiles").toBeGreaterThanOrEqual(text - 1);
    expect(box.height, 'less than half the pane').toBeLessThan(height / 2);
    expect(box.y + box.height, 'inside the pane').toBeLessThanOrEqual(height);
    expect(box.y >= lineBox.y + lineBox.height - 1 || box.y + box.height <= lineBox.y + 1, 'the line stays visible').toBe(true);
    await page.locator('.cm-line', { hasText: 'Intro.' }).click();
    await expect(page.locator('.moss-popover')).toHaveCount(0);
  });
});

// The card is placed again on every editor update and every resize of its own: that must not undo
// what a person did in it, and must not shrink it to nothing beside a tall paragraph.
test.describe('a card that is placed again', () => {
  test.use({ viewport: { width: 498, height: 720 } });

  test('keeps the scroll of its body when the document changes under it', async ({ page }) => {
    await page.goto('/playwright/fixtures/embed-popover/harness.html');
    await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
    await page.locator('.cm-line', { hasText: '![[photo.svg' }).click();
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    const body = page.locator('.moss-popover-body');
    await expect(page.locator('.moss-picture-stage')).toBeVisible();
    await page.waitForTimeout(300);
    const scrolled = await body.evaluate((el) => { el.scrollTop = 60; return el.scrollTop; });
    expect(scrolled, 'the body has something to scroll').toBeGreaterThan(20);
    await page.evaluate(() => (window as unknown as { __view: { dispatch(t: unknown): void } }).__view.dispatch({ changes: { from: 0, insert: ' ' } }));
    await page.waitForTimeout(300);
    expect(await body.evaluate((el) => el.scrollTop)).toBe(scrolled);
  });

  // Pictures stay under the height a side is judged by; a built page does not. Its card is small while it loads and tall once it has:
  // an edit must not decide the side afresh.
  test('keeps its side of an embedded page when the page loads and the document changes', async ({ page }) => {
    await page.goto('/playwright/fixtures/embed-popover/harness.html?long=14&embed=note&page=700&delay=1500');
    await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
    const row = await page.evaluate(() => {
      const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view;
      const from = v.state.doc.toString().indexOf('![[note');
      v.focus();
      v.dispatch({ selection: { anchor: from + 3 } });
      // The row sits 330 px above the foot of the window: room for a small card below it, not for a built page.
      window.scrollBy(0, v.coordsAtPos(from, 1)!.top - (innerHeight - 330));
      const c = v.coordsAtPos(from, 1)!;
      return { top: c.top, bottom: c.bottom };
    });
    await page.waitForTimeout(150);
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    const popover = page.locator('.moss-popover[data-mode="pinned"]');
    await expect(popover).toHaveCount(1);
    await expect(popover, 'a small card fits below the row').toHaveAttribute('data-placement', 'below');
    await page.waitForTimeout(300);
    await expect(popover).toHaveAttribute('data-placement', 'below');
    await expect(page.frameLocator('.moss-popover-page').locator('body')).toContainText('Embedded note');
    await expect.poll(() => page.locator('.moss-popover-page').evaluate((el) => el.getBoundingClientRect().height), 'the page has loaded at its full height').toBeGreaterThan(600);
    await page.waitForTimeout(300);
    const room = await page.evaluate((r) => {
      const b = document.querySelector('.moss-popover-body')!;
      return { below: innerHeight - r.bottom - 8, above: r.top - 8, natural: document.querySelector<HTMLElement>('.moss-popover')!.offsetHeight + b.scrollHeight - b.clientHeight };
    }, row);
    test.info().annotations.push({ type: 'room', description: JSON.stringify(room) });
    expect(room.below, 'room for a small card below the row').toBeGreaterThanOrEqual(240);
    expect(room.natural, 'less room below than the built page takes').toBeGreaterThan(room.below);
    expect(room.above, 'more room above than below').toBeGreaterThan(room.below);
    await expect(popover, 'the loaded page leaves the card where it was').toHaveAttribute('data-placement', 'below');
    await page.evaluate(() => { const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view; v.dispatch({ changes: { from: v.state.doc.length, insert: '.' } }); });
    await page.waitForTimeout(300);
    await expect(popover, 'a change to the document keeps the card on its side').toHaveAttribute('data-placement', 'below');
  });

  // Every frame, not a wait: a card that is somewhere else for one frame is a flicker, and a wait never sees it.
  type Frame = { visible: boolean; top: number; height: number; placement: string | undefined };
  const sample = (page: Page) => page.evaluate(() => {
    const w = window as unknown as { __frames: unknown[]; __sampling: boolean };
    w.__frames = [];
    w.__sampling = true;
    const read = () => {
      const el = document.querySelector<HTMLElement>('.moss-popover');
      if (el) {
        const r = el.getBoundingClientRect(), cs = getComputedStyle(el);
        w.__frames.push({ visible: cs.visibility !== 'hidden' && cs.opacity !== '0', top: r.top, height: r.height, placement: el.dataset.placement });
      }
    };
    const channel = new MessageChannel();
    // Twice a frame: as it begins (what an update since the last paint left), and after its animation callbacks, the editor's measure among them (what is painted).
    channel.port1.onmessage = read;
    const loop = () => { if (!w.__sampling) return; read(); channel.port2.postMessage(0); requestAnimationFrame(loop); };
    requestAnimationFrame(loop);
  });
  const frames = async (page: Page) => (await page.evaluate(() => { const w = window as unknown as { __frames: Frame[]; __sampling: boolean }; w.__sampling = false; return w.__frames; })) as Frame[];
  const where = (f: Frame) => `${f.placement} top ${Math.round(f.top)} height ${Math.round(f.height)}`;
  async function readyBeside(page: Page) {
    await page.goto('/playwright/fixtures/embed-popover/harness.html?long=14&embed=note&page=700');
    await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
    await page.evaluate(() => {
      const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view;
      const from = v.state.doc.toString().indexOf('![[note');
      v.focus();
      v.dispatch({ selection: { anchor: from + 3 } });
      // The row sits 330 px above the foot of the window.
      window.scrollBy(0, v.coordsAtPos(from, 1)!.top - (innerHeight - 330));
    });
    await page.waitForTimeout(150);
  }

  test('is shown at the place it settles at, from its first visible frame', async ({ page }) => {
    await readyBeside(page);
    await sample(page);
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    await expect(page.locator('.moss-popover[data-mode="pinned"]')).toHaveCount(1);
    await expect(page.frameLocator('.moss-popover-page').locator('body')).toContainText('Embedded note');
    await page.waitForTimeout(500);
    const seen = (await frames(page)).filter((f) => f.visible);
    const settled = seen[seen.length - 1];
    expect(seen.length, 'the card was shown').toBeGreaterThan(1);
    for (const f of seen) expect(`${f.placement} ${Math.round(f.top)}`, `a frame at (${where(f)}), the card settles at (${where(settled)})`).toBe(`${settled.placement} ${Math.round(settled.top)}`);
  });

  test('does not move for an edit at the end of the document, in any frame', async ({ page }) => {
    await readyBeside(page);
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    await expect(page.frameLocator('.moss-popover-page').locator('body')).toContainText('Embedded note');
    await page.waitForTimeout(500);
    await sample(page);
    for (let i = 0; i < 4; i++) {
      await page.evaluate(() => { const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view; v.dispatch({ changes: { from: v.state.doc.length, insert: '.' } }); });
      await page.waitForTimeout(120);
    }
    const seen = (await frames(page)).filter((f) => f.visible);
    expect(seen.length).toBeGreaterThan(4);
    for (const f of seen) expect(where(f), 'every frame is where the first was').toBe(where(seen[0]));
  });

  test('follows its row when a line is inserted above the embed', async ({ page }) => {
    await readyBeside(page);
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    await expect(page.frameLocator('.moss-popover-page').locator('body')).toContainText('Embedded note');
    await page.waitForTimeout(500);
    // The line moves the row; the card is beside it again, on whichever side the new row gives it, clear of its rows.
    const state = () => page.evaluate(() => {
      const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view;
      const c = v.coordsAtPos(v.state.doc.toString().indexOf('![[note') + 3, 1)!;
      const r = document.querySelector('.moss-popover')!.getBoundingClientRect();
      return { row: c.bottom, cardTop: r.top, beside: (r.top >= c.bottom - 1 && r.top - c.bottom < 30) || (r.bottom <= c.top + 1 && c.top - r.bottom < 30) };
    });
    const before = await state();
    expect(before.beside, 'the card begins beside its row').toBe(true);
    await page.evaluate(() => (window as unknown as { __view: { dispatch(t: unknown): void } }).__view.dispatch({ changes: { from: 0, insert: 'A new first line.\n\n' } }));
    await expect.poll(async () => (await state()).row, 'the line moved the row').not.toBeCloseTo(before.row, 0);
    await expect.poll(async () => (await state()).beside, 'the card has followed it').toBe(true);
    expect((await state()).cardTop, 'the card moved').not.toBeCloseTo(before.cardTop, 0);
  });

  for (const sentences of [9, 14]) test(`has a usable height beside an embed in a ${sentences * 2 * 59}-character paragraph`, async ({ page }) => {
    await page.goto(`/playwright/fixtures/embed-popover/harness.html?long=${sentences}`);
    await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
    const { line, row } = await page.evaluate(() => {
      const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view;
      const from = v.state.doc.toString().indexOf('![[photo.svg');
      v.focus();
      v.dispatch({ selection: { anchor: from + 3 } });
      window.scrollTo(0, 0);
      const c = v.coordsAtPos(from, 1)!;
      return { line: v.lineBlockAt(0).height, row: { top: c.top, bottom: c.bottom } };
    });
    // One case fits the pane; the other is a line taller than the pane, with the picture's row in view.
    if (sentences === 14) expect(line, 'the line is taller than the pane').toBeGreaterThan(720);
    else expect(line, 'the line fits the pane').toBeLessThan(720);
    await page.waitForTimeout(150);
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    const popover = page.locator('.moss-popover[data-mode="pinned"]');
    await expect(popover).toHaveCount(1);
    await page.waitForTimeout(500);
    const box = (await popover.boundingBox())!;
    expect(box.height, `a card, not a sliver (line ${Math.round(line)} px tall)`).toBeGreaterThanOrEqual(200);
    expect(box.y >= row.bottom - 1 || box.y + box.height <= row.top + 1, "the picture's own row stays visible").toBe(true);
    expect(box.y, 'inside the pane at the top').toBeGreaterThanOrEqual(0);
    expect(box.y + box.height, 'inside the pane at the bottom').toBeLessThanOrEqual(720);
  });
});

// The card's left edge is the text's: never over the margin where the tiles hang, and still inside the window
// when there is no room beside the text.
for (const width of [1280, 498, 420]) test.describe(`in a ${width} px window`, () => {
  test.use({ viewport: { width, height: 720 } });

  test('the card begins where the text of its line begins', async ({ page }) => {
    await load(page);
    await page.locator('.cm-line', { hasText: '![[photo.svg' }).click();
    await page.keyboard.press('Meta+Shift+Y');
    await expect(page.locator('.moss-picture-stage')).toBeVisible();
    await page.waitForTimeout(300);
    const box = (await page.locator('.moss-popover').boundingBox())!;
    const text = await textLeft(page);
    expect(text, 'the harness insets its lines').toBeGreaterThan(50);
    expect(box.x, "never over the margin's tiles").toBeGreaterThanOrEqual(text - 1);
    expect(box.x + box.width, 'inside the window').toBeLessThanOrEqual(width - 8 + 1);
    // With room beside the text the card is flush with it.
    if (box.width + text + 8 <= width) expect(Math.abs(box.x - text), 'flush with the text').toBeLessThanOrEqual(1);
  });
});

// A crop writes its area into the line, which can wrap to a second row: the card hangs below, or above,
// the whole run of rows its embed takes. The row is measured, not the line, so a paragraph taller than the
// pane still has room beside the embed (the 'long' cases above).
test.describe('a picture whose line wraps', () => {
  test.use({ viewport: { width: 498, height: 720 } });

  test('the card clears every row of the embed', async ({ page }) => {
    await page.goto('/playwright/fixtures/embed-popover/harness.html?wrap=16');
    await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
    const rows = await page.evaluate(() => {
      const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view;
      const from = v.state.doc.toString().indexOf('![[photo.svg');
      v.focus();
      v.dispatch({ selection: { anchor: from + 3 } });
      const first = v.coordsAtPos(from, 1)!, last = v.coordsAtPos(v.state.doc.toString().indexOf(']]', from) + 2, -1)!;
      return { top: first.top, bottom: last.bottom };
    });
    expect(rows.bottom - rows.top, 'the line wraps to a second row').toBeGreaterThan(30);
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    await expect(page.locator('.moss-picture-stage')).toBeVisible();
    await page.waitForTimeout(400);
    const box = (await page.locator('.moss-popover').boundingBox())!;
    expect(box.y >= rows.bottom - 1 || box.y + box.height <= rows.top + 1, `the card (${Math.round(box.y)}..${Math.round(box.y + box.height)}) leaves rows ${Math.round(rows.top)}..${Math.round(rows.bottom)} visible`).toBe(true);
  });
});

// On a narrow touch screen the card is a sheet from the bottom, and the editor scrolls the embed's line above it.
test.describe('a sheet on a narrow touch screen', () => {
  test.use({ viewport: { width: 420, height: 720 }, hasTouch: true, isMobile: true });

  test('is a sheet already when the room for it is made', async ({ page }) => {
    // What the card is, as each animation frame's callback begins: the room is made in one of them.
    await page.addInitScript(() => {
      const w = window as unknown as { __reads: { placement?: string; height?: number }[] };
      w.__reads = [];
      const raf = window.requestAnimationFrame.bind(window);
      window.requestAnimationFrame = (cb) => raf((t) => {
        const el = document.querySelector<HTMLElement>('.moss-popover');
        if (el) w.__reads.push({ placement: el.dataset.placement, height: el.offsetHeight });
        cb(t);
      });
    });
    await page.goto('/playwright/fixtures/embed-popover/harness.html?long=14');
    await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
    await page.evaluate(() => {
      const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view;
      const from = v.state.doc.toString().indexOf('![[photo');
      v.focus();
      v.dispatch({ selection: { anchor: from + 3 } });
      window.scrollBy(0, v.coordsAtPos(from, 1)!.top - (innerHeight - 40));
    });
    await page.waitForTimeout(150);
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    const card = page.locator('.moss-popover[data-mode="pinned"]');
    await expect(card).toHaveAttribute('data-placement', 'sheet');
    await expect(page.locator('.moss-picture-stage')).toBeVisible();
    await page.waitForTimeout(300);
    const seen = await page.evaluate(() => (window as unknown as { __reads: { placement?: string; height?: number }[] }).__reads);
    test.info().annotations.push({ type: 'reads', description: JSON.stringify(seen.slice(0, 6)) });
    expect(seen[0].placement, 'the card is a sheet when the first frame begins').toBe('sheet');
  });
});

// Opened from the keyboard while its row is out of the window: the card is still placed, inside the window, and seen.
test.describe('a card opened on a row that is out of the window', () => {
  test.use({ viewport: { width: 498, height: 720 } });

  for (const where of ['above', 'below']) test(`from the keyboard, with the row ${where} the window, is seen inside it`, async ({ page }) => {
    await page.goto('/playwright/fixtures/embed-popover/harness.html?long=14');
    await page.waitForFunction(() => (window as unknown as { __ready?: boolean }).__ready);
    await page.evaluate((side) => {
      const v = (window as unknown as { __view: import('@codemirror/view').EditorView }).__view;
      const from = v.state.doc.toString().indexOf('![[photo');
      v.focus();
      v.dispatch({ selection: { anchor: from + 3 }, scrollIntoView: false });
      const top = v.coordsAtPos(from, 1)!.top;
      window.scrollBy(0, side === 'above' ? top + 400 : top - innerHeight - 400);
    }, where);
    await settle(page);
    await page.keyboard.press('ControlOrMeta+Shift+Y');
    const card = page.locator('.moss-popover[data-mode="pinned"]');
    await expect(card).toHaveCount(1);
    await expect(async () => {
      const seen = await card.evaluate((el) => { const r = el.getBoundingClientRect(); return { opacity: getComputedStyle(el).opacity, top: r.top, bottom: r.bottom, within: innerHeight, focused: el.contains(document.activeElement) }; });
      expect(seen.opacity, 'the card is not left unseen').toBe('1');
      expect(seen.top, 'the card is inside the window').toBeGreaterThanOrEqual(0);
      expect(seen.bottom).toBeLessThanOrEqual(seen.within);
      expect(seen.focused, 'focus is in the card').toBe(true);
    }).toPass({ timeout: 5000 });
  });
});
