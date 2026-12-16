import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Every floating box stays inside the window. The case that earned this gate:
 * hovering LinkedIn on the publish rail, pinned to the window's right edge, the
 * tooltip ran under the rail and off the window ("Linkedin · not included in
 * the next publis…"). The rail repaints a channel's words whenever its state
 * changes, and a tooltip already up took the longer words without being placed
 * again, so it grew rightward from where the shorter words had put it.
 *
 *   npx playwright test -c playwright/overlay-edge.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);
const stripImports = (s: string): string => s.replace(/@import\s+['"][^'"]*['"];/g, '');
const sheets = [
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tooltip.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/ctx-menu.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/toast.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/style.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/editor/cm/embed/popover/popover.css',
  'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css',
  'node_modules/@symbiosis-lab/moss-ui/src/browser/browser.css',
].map((p) => stripImports(readFileSync(resolve(ROOT, p), 'utf8')));

const bundle = (entry: string): string => buildSync({
  entryPoints: [resolve(HERE, 'harness', entry)],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  loader: { '.css': 'empty' },
  alias: {
    '@tauri-apps/api/core': STUB('rail-edge-core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;
const railBundle = bundle('overlay-edge-harness.ts');
const menusBundle = bundle('overlay-edge-menus-harness.ts');

/** The default window and the narrow one. */
const SIZES = [
  { name: 'default', width: 1280, height: 800 },
  { name: 'narrow', width: 390, height: 844 },
];

async function mount(page: Page, size: { width: number; height: number }, script: string): Promise<void> {
  await page.setViewportSize(size);
  await page.setContent('<!doctype html><html data-theme="light" data-chrome-theme="light"><head><meta charset="utf-8"></head><body></body></html>');
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: script });
}

/** Opens one of the menus harness's boxes by the bottom-right corner of the visible page. */
async function openAtCorner(page: Page, opener: string): Promise<void> {
  await page.evaluate((name) => {
    const open = (globalThis as unknown as Record<string, (x: number, y: number) => void>)[name]!;
    open(document.body.clientWidth - 20, window.innerHeight - 20);
  }, opener);
}

/** Fails unless the box `selector` names lies wholly inside the visible page: `body` is narrower than the webview while the editor is open beside it. */
async function expectInside(page: Page, selector: string): Promise<void> {
  // A size change is answered before the next paint, so judge a painted frame.
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  // A sheet slides up from below the window, so judge where it comes to rest.
  await page.locator(selector).evaluate((el) => Promise.all(el.getAnimations().map((a) => a.finished)));
  const b = await page.locator(selector).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, vw: document.body.clientWidth, vh: window.innerHeight };
  });
  expect(b.left, `${selector} left`).toBeGreaterThanOrEqual(0);
  expect(b.top, `${selector} top`).toBeGreaterThanOrEqual(0);
  expect(b.right, `${selector} right`).toBeLessThanOrEqual(b.vw);
  expect(b.bottom, `${selector} bottom`).toBeLessThanOrEqual(b.vh);
}

for (const size of SIZES) {
  test(`rail: LinkedIn's tooltip stays inside the window as its words change under the pointer (${size.name})`, async ({ page }) => {
    await mount(page, size, railBundle);
    const linkedin = page.locator('.moss-syndication-button[data-platform="linkedin"]');
    const tip = page.locator('.moss-tooltip');
    await expect(linkedin).toHaveAttribute('data-tooltip', 'Linkedin · this post · Click to remove');
    await linkedin.hover();
    await expect(tip).toHaveText('Linkedin · this post · Click to remove');
    await expectInside(page, '.moss-tooltip');

    // Taking the channel off the post swaps in the longer words under a pointer
    // that has not moved.
    await linkedin.click();
    await expect(tip).toHaveText('Linkedin · not included in the next publish · Click to include');
    await expectInside(page, '.moss-tooltip');
  });

  test(`an input popover stays inside the window when its error line shows (${size.name})`, async ({ page }) => {
    await mount(page, size, menusBundle);
    await openAtCorner(page, 'openInput');
    await expectInside(page, '.input-popover');
    await page.locator('.pop-input').fill('x');
    await page.locator('.pop-input').press('Enter');
    await expect(page.getByText('does not look right')).toBeVisible();
    await expectInside(page, '.input-popover');
  });

  test(`an editor overlay stays inside the window when its content grows (${size.name})`, async ({ page }) => {
    await mount(page, size, menusBundle);
    await openAtCorner(page, 'openGrowing');
    await expectInside(page, '.growing');
    await page.locator('.growing').evaluate((el) => { el.innerHTML = '<p>One longer line of content</p>'.repeat(5); });
    await expectInside(page, '.growing');
  });

  test(`a block's options stay inside the window when the panel grows (${size.name})`, async ({ page }) => {
    await mount(page, size, menusBundle);
    await openAtCorner(page, 'openBlock');
    await expectInside(page, '.cm-block-options');
    await page.locator('.cm-block-options').evaluate((el) => { el.append(el.firstElementChild!.cloneNode(true), el.firstElementChild!.cloneNode(true)); });
    await expectInside(page, '.cm-block-options');
  });

  for (const [name, opener, selector] of [
    ['comment', 'openComment', '.cm-comment-popover'],
    ['insert menu', 'openInsert', '.cm-slash-menu'],
    ['embed popover', 'openEmbed', '.moss-popover'],
    ['drop hint', 'openDropHint', '.moss-drop-hint'],
  ] as const) {
    test(`the ${name} stays inside the window when its content grows (${size.name})`, async ({ page }) => {
      await mount(page, size, menusBundle);
      await openAtCorner(page, opener);
      await expect(page.locator(selector)).toBeVisible();
      await expectInside(page, selector);
      await page.locator(selector).evaluate((el) => {
        const more = document.createElement('p');
        more.textContent = 'One longer line of content. '.repeat(8);
        el.append(more);
      });
      await expectInside(page, selector);
    });
  }

  test(`a question with a long explanation stays inside the window (${size.name})`, async ({ page }) => {
    await mount(page, size, menusBundle);
    await openAtCorner(page, 'openConfirm');
    await expect(page.locator('.moss-modal--confirm')).toBeVisible();
    await expectInside(page, '.moss-modal--confirm');
  });

  for (const [name, opener, selector] of [
    ['long toast', 'openToast', '.moss-toast'],
    ['device panel', 'openDevicePanel', '.moss-device-panel'],
    ['sign-in cover', 'openLoginFailure', '.moss-login-failure-overlay__inner'],
  ] as const) {
    test(`the ${name} stays inside the window (${size.name})`, async ({ page }) => {
      await mount(page, size, menusBundle);
      await openAtCorner(page, opener);
      await expect(page.locator(selector)).toBeVisible();
      await expectInside(page, selector);
    });
  }

  for (const [name, opener] of [['menu', 'openMenu'], ['dropdown', 'openDropdown']] as const) {
    test(`a ${name} stays inside the window when a row opens a longer list (${size.name})`, async ({ page }) => {
      await mount(page, size, menusBundle);
      await openAtCorner(page, opener);
      await expectInside(page, '.ctx-menu');
      await page.getByText('More').click();
      await expect(page.getByText('number 12')).toBeAttached();
      await expectInside(page, '.ctx-menu');
    });
  }
}

// 890 is the widest inset a 1280 window allows: the preview never goes under 390.
for (const [name, opener, selector] of [
  ['menu', 'openMenu', '.ctx-menu'],
  ['dropdown with a long row', 'openWideRow', '.ctx-menu'],
  ['long toast', 'openToast', '.moss-toast'],
] as const) {
  for (const inset of [480, 890]) {
    test(`a ${name} stays in the visible page while the editor is open beside it (${1280 - inset} wide)`, async ({ page }) => {
      await mount(page, SIZES[0]!, menusBundle);
      await page.evaluate((px) => document.documentElement.style.setProperty('--preview-width-inset', `${px}px`), inset);
      expect(await page.evaluate(() => document.body.clientWidth)).toBe(1280 - inset);
      await openAtCorner(page, opener);
      await expect(page.locator(selector)).toBeVisible();
      await expectInside(page, selector);
    });
  }
}

test('a long toast stays between an open panel and the window edge', async ({ page }) => {
  await mount(page, SIZES[0]!, menusBundle);
  await page.evaluate(() => document.documentElement.style.setProperty('--action-panel-width', '890px'));
  await openAtCorner(page, 'openToast');
  await expectInside(page, '.moss-toast');
  expect(await page.locator('.moss-toast').evaluate((el) => el.getBoundingClientRect().left)).toBeGreaterThanOrEqual(890);
});

test('an embed popover follows its line when the editor scrolls', async ({ page }) => {
  await mount(page, SIZES[0]!, menusBundle);
  await page.evaluate(() => (globalThis as unknown as { openEmbedInScroller(): void }).openEmbedInScroller());
  const popover = page.locator('.moss-popover');
  await expect(popover).toBeVisible();
  // The popover touches its line. The line is judged with it, because the editor may still be measuring itself.
  const line = page.locator('.cm-line', { hasText: '![[a]]' });
  const gap = async () => Math.round(await popover.evaluate((el) => el.getBoundingClientRect().top)
    - await line.evaluate((el) => el.getBoundingClientRect().bottom));
  await expect.poll(gap).toBe(0);
  await page.locator('.cm-scroller').evaluate((el) => { el.scrollTop = 50; });
  await expect.poll(() => page.locator('.cm-scroller').evaluate((el) => el.scrollTop)).toBeGreaterThan(30);
  await expect.poll(gap).toBe(0);
});
