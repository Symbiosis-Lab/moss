/**
 * The editor while the folder is held (a publish in flight), in the real
 * editor harness and in both engines: the text keeps its place and its
 * colour, nothing covers it, it scrolls and selects but takes no edit, and
 * the insert bar's place says why.
 */
import { test, expect, type Page } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

const HARNESS = process.env.MOSS_HARNESS_URL ?? ARTICLE_URL;

// The action panel's default split (geometry.rs) and its narrowest.
const PANEL = { width: 500, height: 900 };
const NARROW = { width: 390, height: 600 };

async function boot(page: Page, theme: 'light' | 'dark' = 'light'): Promise<void> {
  await page.addInitScript(() => {
    const cbs: Array<(evt: { payload: { sealed: boolean } }) => void> = [];
    (window as any).__mockListen = async (event: string, cb: (evt: unknown) => void) => {
      if (event === 'editor:seal') cbs.push(cb as never);
      return () => {};
    };
    (window as any).__seal = async (sealed: boolean) => {
      for (const cb of cbs) await cb({ payload: { sealed } });
    };
  });
  await page.emulateMedia({ colorScheme: theme });
  await page.goto(HARNESS);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
  await expect(page.locator('.cm-line').first()).toBeVisible();
}

const seal = (page: Page, on: boolean) => page.evaluate((s) => (window as any).__seal(s), on);
const docText = (page: Page) =>
  page.evaluate(() => (window as any).__harness.view.state.doc.toString() as string);
/** What the browser shows: held text is still contenteditable, so it could differ from the state. */
const shownText = (page: Page) => page.locator('.cm-content').innerText();

/** Where the text and its chrome sit, and how the text is painted. */
function layout(page: Page) {
  return page.evaluate(() => {
    const box = (sel: string) => {
      const el = document.querySelector(sel);
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return [r.x, r.y, r.width, r.height].map((n) => Math.round(n * 100) / 100);
    };
    const line = document.querySelector('.cm-line')!;
    let opacity = 1;
    for (let el: Element | null = line; el; el = el.parentElement) {
      opacity *= parseFloat(getComputedStyle(el).opacity);
    }
    return {
      scroller: box('.cm-scroller'),
      content: box('.cm-content'),
      firstLine: box('.cm-line'),
      heading: box('#editor-heading'),
      chips: box('#chip-bar'),
      band: box('.editor-band'),
      scrollTop: document.querySelector('.cm-scroller')!.scrollTop,
      textColor: getComputedStyle(line).color,
      textOpacity: opacity,
    };
  });
}

for (const theme of ['light', 'dark'] as const) {
  test(`${theme}: a hold moves nothing, dims nothing and covers nothing`, async ({ page }) => {
    await page.setViewportSize(PANEL);
    await boot(page, theme);
    // Focus the text so the insert bar is up: the note must take its place.
    await page.locator('.cm-line').nth(3).click();
    await expect(page.locator('.insert-bar')).toHaveClass(/visible/);
    // The bar rises 6px as it arrives; measure it at rest.
    await expect
      .poll(() => page.locator('.insert-bar').evaluate((el) => getComputedStyle(el).transform))
      .toMatch(/^(none|matrix\(1, 0, 0, 1, 0, 0\))$/);
    const bar = (await page.locator('.insert-bar-pill').boundingBox())!;
    const before = await layout(page);

    await seal(page, true);
    const note = page.locator('.hold-note');
    await expect(note).toHaveText('Publishing…');
    await expect(note).toHaveAttribute('role', 'status');
    await expect(page.locator('.insert-bar')).not.toHaveClass(/visible/);
    const during = await layout(page);
    expect(during).toEqual(before);
    expect(during.textOpacity).toBe(1);

    // The note sits where the insert bar was: same row, same centre.
    const at = (await note.boundingBox())!;
    expect(Math.abs(at.x + at.width / 2 - (bar.x + bar.width / 2))).toBeLessThanOrEqual(1);
    expect(Math.abs(at.y + at.height / 2 - (bar.y + bar.height / 2))).toBeLessThanOrEqual(1);
    // Its words are the body text's colour, not a muted one.
    const noteColor = await note.evaluate((el) => getComputedStyle(el).color);
    const bodyColor = await page.evaluate(() => {
      const probe = document.createElement('span');
      probe.style.color = 'var(--moss-color-text)';
      document.body.appendChild(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return c;
    });
    expect(noteColor).toBe(bodyColor);

    // Nothing lies over the text: the element under a line's middle is the text.
    const line = (await page.locator('.cm-line').nth(3).boundingBox())!;
    const hit = await page.evaluate(
      ([x, y]) => !!document.elementFromPoint(x, y)?.closest('.cm-content'),
      [line.x + line.width / 2, line.y + line.height / 2],
    );
    expect(hit).toBe(true);
    await page.screenshot({ path: `target/test-tmp/playwright-editor-visual/hold-${theme}.png` });

    await seal(page, false);
    await expect(note).toHaveCount(0);
    expect(await layout(page)).toEqual(before);
  });
}

test('a held editor scrolls and selects, and takes no edit by key, title or dispatch', async ({ page }) => {
  await page.setViewportSize(PANEL);
  await boot(page);
  await page.locator('.cm-line').nth(3).click();
  const text = await docText(page);
  const shown = await shownText(page);
  await seal(page, true);
  await expect(page.locator('.hold-note')).toBeVisible();

  // A key: nothing typed, on screen or in the state, and the note answers.
  await page.keyboard.type('x');
  expect(await docText(page)).toBe(text);
  expect(await shownText(page)).toBe(shown);
  await expect(page.locator('.hold-note')).toHaveClass(/is-pulsing/);

  // A dispatch from code is refused too.
  await page.evaluate(() =>
    (window as any).__harness.view.dispatch({ changes: { from: 0, insert: 'x' } }),
  );
  expect(await docText(page)).toBe(text);

  // The title cannot be typed in, and still selects.
  await expect(page.locator('#editor-heading')).toHaveAttribute('contenteditable', 'false');
  await page.locator('#editor-heading').click({ clickCount: 3 });
  expect((await page.evaluate(() => String(window.getSelection()))).length).toBeGreaterThan(0);
  await page.locator('.cm-line').nth(3).click();

  // Reading is live: a drag across a line of words selects, the wheel scrolls.
  const a = (await page.locator('.cm-line').nth(2).boundingBox())!;
  await page.mouse.move(a.x + 20, a.y + a.height / 2);
  await page.mouse.down();
  await page.mouse.move(a.x + 160, a.y + a.height / 2, { steps: 5 });
  await page.mouse.up();
  expect((await page.evaluate(() => String(window.getSelection()))).length).toBeGreaterThan(0);
  // No caret is drawn in text that takes no typing.
  expect(await page.locator('.cm-cursorLayer').evaluate((el) => getComputedStyle(el).display)).toBe('none');
  // The page is short: a low panel gives the wheel something to scroll.
  await page.setViewportSize({ width: PANEL.width, height: 360 });
  expect(
    await page.locator('.cm-scroller').evaluate((el) => el.scrollHeight - el.clientHeight),
  ).toBeGreaterThan(0);
  // WebKit can take a wheel before its scrolling tree has the new height, so
  // wheel again until the scroller moves; a hold that stopped the wheel never would.
  await expect
    .poll(async () => {
      await page.mouse.wheel(0, 300);
      return page.evaluate(() => document.querySelector('.cm-scroller')!.scrollTop);
    })
    .toBeGreaterThan(0);
  await page.setViewportSize(PANEL);

  // A rename's own short hold ends without lifting the publish's.
  await page.evaluate(() => {
    const d = (window as any).__moss_debug;
    d.setEditorCommitLock(true);
    d.setEditorCommitLock(false);
  });
  await expect(page.locator('.hold-note')).toHaveText('Publishing…');
  await page.keyboard.type('x');
  expect(await docText(page)).toBe(text);
  // Focus stayed in the text through both holds.
  expect(await page.evaluate(() => !!document.activeElement?.closest('.cm-content'))).toBe(true);

  // Released: the same editor types again.
  await seal(page, false);
  await expect(page.locator('#editor-heading')).toHaveAttribute('contenteditable', 'plaintext-only');
  await page.locator('.cm-line').nth(3).click();
  await page.keyboard.type('x');
  expect((await docText(page)).length).toBe(text.length + 1);
});

test('undo waits for the hold to lift and then still works', async ({ page }) => {
  await page.setViewportSize(PANEL);
  await boot(page);
  const text = await docText(page);
  await page.locator('.cm-line').nth(3).click();
  await page.keyboard.type('x');
  const typed = await docText(page);
  expect(typed).not.toBe(text);

  const shown = await shownText(page);
  await seal(page, true);
  await page.keyboard.press('ControlOrMeta+z');
  expect(await docText(page)).toBe(typed);
  expect(await shownText(page)).toBe(shown);

  await seal(page, false);
  await page.locator('.cm-line').nth(3).click();
  await page.keyboard.press('ControlOrMeta+z');
  expect(await docText(page)).toBe(text);
});

test('a pill field open when a publish starts closes, and no key or right-click reaches the frontmatter', async ({ page }) => {
  await page.setViewportSize(PANEL);
  await boot(page);
  const chips = page.locator('#chip-bar .chip:visible');
  await expect(chips.first()).toBeVisible();
  const inField = () => page.evaluate(() => !!document.activeElement?.matches('input, textarea'));
  // Open the first pill whose editor puts the caret in a field.
  let opened = false;
  for (let i = 0; i < (await chips.count()) && !opened; i++) {
    await chips.nth(i).click();
    opened = await expect.poll(inField, { timeout: 1000 }).toBe(true).then(() => true, () => false);
    if (!opened) await page.keyboard.press('Escape');
  }
  expect(opened).toBe(true);
  const pills = await page.locator('#chip-bar').innerText();

  await seal(page, true);
  await expect.poll(inField).toBe(false);
  await page.keyboard.type('zz');
  await page.keyboard.press('Enter');
  await chips.first().click({ button: 'right', force: true });
  await expect(page.locator('.omenu, .pop')).toHaveCount(0);

  await seal(page, false);
  expect(await page.locator('#chip-bar').innerText()).toBe(pills);
});

test("a rename's hold holds the text and names itself, and leaves the title alone", async ({ page }) => {
  await page.setViewportSize(PANEL);
  await boot(page);
  const text = await docText(page);
  await page.evaluate(() => (window as any).__moss_debug.setEditorCommitLock(true));
  await expect(page.locator('.hold-note')).toHaveText('Updating links…');
  await expect(page.locator('#editor-heading')).toHaveAttribute('contenteditable', 'plaintext-only');
  await page.evaluate(() =>
    (window as any).__harness.view.dispatch({ changes: { from: 0, insert: 'x' } }),
  );
  expect(await docText(page)).toBe(text);
  await page.evaluate(() => (window as any).__moss_debug.setEditorCommitLock(false));
  await expect(page.locator('.hold-note')).toHaveCount(0);
});

test('at the narrowest panel the note stays inside the band and clear of undo and redo', async ({ page }) => {
  await page.setViewportSize(NARROW);
  await boot(page);
  // An edit mounts the undo and redo cluster beside the note's column.
  await page.locator('.cm-line').nth(3).click();
  await page.keyboard.type('x');
  await expect(page.locator('.doc-state-cluster')).toBeVisible();
  await seal(page, true);
  const note = (await page.locator('.hold-note').boundingBox())!;
  const band = (await page.locator('.editor-band').boundingBox())!;
  const cluster = (await page.locator('.doc-state-cluster').boundingBox())!;
  expect(note.x).toBeGreaterThanOrEqual(cluster.x + cluster.width);
  expect(note.x + note.width).toBeLessThanOrEqual(band.x + band.width);
  // Undo and redo are unavailable while held, and return after.
  const undo = page.locator('.doc-state-btn[data-i18n-tooltip="editor.undo"]');
  await expect(undo).toBeDisabled();
  await seal(page, false);
  await expect(undo).toBeEnabled();
});

test('with reduced motion the note neither fades in nor pulses', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.setViewportSize(PANEL);
  await boot(page);
  await seal(page, true);
  await page.keyboard.type('x');
  expect(
    await page.locator('.hold-note').evaluate((el) => getComputedStyle(el).animationName),
  ).toBe('none');
});
