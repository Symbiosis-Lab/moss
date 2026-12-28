import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the publish-preflight report at a short desktop height.
 * This is an engine-only claim: jsdom cannot tell whether the Close action is
 * clipped or whether a flex child, rather than the occurrence list, scrolls.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const css = (path: string): string => stripImports(readFileSync(resolve(ROOT, path), 'utf8'));
const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'publish-preflight-modal-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  write: false,
}).outputFiles[0].text;

async function mount(page: Page): Promise<void> {
  await page.setViewportSize({ width: 900, height: 360 });
  await page.setContent('<!doctype html><html><head><meta charset="utf-8"></head><body></body></html>');
  for (const sheet of [
    css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
    css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
    css('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/modal.css'),
    css("node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"),
  ]) await page.addStyleTag({ content: sheet });
  await page.addScriptTag({ content: bundle });
  await page.evaluate(() => (window as unknown as { publishPreflightHarness: { open(): void } }).publishPreflightHarness.open());
}

test('short desktop keeps Close visible and makes occurrence rows the only scrollport', async ({ page }) => {
  await mount(page);

  const geometry = await page.evaluate(() => {
    const modal = document.querySelector<HTMLElement>('.moss-modal--publish-preflight')!;
    const root = document.querySelector<HTMLElement>('.moss-publish-preflight')!;
    const rows = document.querySelector<HTMLElement>('.moss-publish-preflight-rows')!;
    const close = document.querySelector<HTMLElement>('[data-action="close"]')!;
    const viewport = window.innerHeight;
    const modalRect = modal.getBoundingClientRect();
    const closeRect = close.getBoundingClientRect();
    return {
      viewport,
      modal: { top: modalRect.top, bottom: modalRect.bottom, scrollHeight: modal.scrollHeight, clientHeight: modal.clientHeight },
      root: { scrollHeight: root.scrollHeight, clientHeight: root.clientHeight, overflowY: getComputedStyle(root).overflowY },
      rows: { scrollHeight: rows.scrollHeight, clientHeight: rows.clientHeight, overflowY: getComputedStyle(rows).overflowY },
      close: { top: closeRect.top, bottom: closeRect.bottom },
    };
  });

  expect(geometry.modal.top).toBeGreaterThanOrEqual(0);
  expect(geometry.modal.bottom).toBeLessThanOrEqual(geometry.viewport);
  expect(geometry.close.top).toBeGreaterThanOrEqual(0);
  expect(geometry.close.bottom).toBeLessThanOrEqual(geometry.viewport);
  expect(geometry.rows.scrollHeight).toBeGreaterThan(geometry.rows.clientHeight);
  expect(geometry.rows.overflowY).toBe('auto');
  expect(geometry.modal.scrollHeight).toBe(geometry.modal.clientHeight);
  expect(geometry.root.scrollHeight).toBe(geometry.root.clientHeight);
  expect(geometry.root.overflowY).toBe('hidden');
});


test('a source path has a tooltip only while the row cuts it short', async ({ page }) => {
  await mount(page);
  const paths = page.locator('.moss-publish-preflight-path');
  const read = (i: number) => paths.nth(i).evaluate((el) => ({ cut: el.scrollWidth - el.clientWidth > 1, text: el.textContent, tip: el.getAttribute('data-tooltip') }));
  await paths.nth(0).hover();
  expect(await read(0)).toEqual({ cut: false, text: 'notes.md', tip: null });
  await paths.nth(1).hover();
  const long = await read(1);
  expect(long.cut).toBe(true);
  expect(long.tip).toBe(long.text);
});

test('the removed-address modal lays out one row per cause with both buttons visible', async ({ page }, info) => {
  await mount(page);
  await page.setViewportSize({ width: 900, height: 600 });
  await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
  await page.evaluate(() =>
    (window as unknown as { publishPreflightHarness: { openRemoved(l: string): void } }).publishPreflightHarness.openRemoved('zh-hans'));

  const geometry = await page.evaluate(() => {
    const modal = document.querySelector<HTMLElement>('.moss-modal--publish-preflight.visible')!;
    const rows = [...document.querySelectorAll<HTMLElement>('.moss-publish-preflight-row')];
    const cancel = document.querySelector<HTMLElement>('[data-action="cancel"]')!.getBoundingClientRect();
    const go = document.querySelector<HTMLElement>('[data-action="publish-anyway"]')!.getBoundingClientRect();
    const modalRect = modal.getBoundingClientRect();
    return {
      viewport: { w: window.innerWidth, h: window.innerHeight },
      modal: { top: modalRect.top, bottom: modalRect.bottom, left: modalRect.left, right: modalRect.right },
      rows: rows.map((r) => ({
        reference: r.querySelector('code')!.textContent,
        cause: r.querySelector('.moss-publish-preflight-cause')!.textContent,
        mono: getComputedStyle(r.querySelector('code')!).fontFamily,
      })),
      cancel: { left: cancel.left, right: cancel.right, top: cancel.top, bottom: cancel.bottom },
      go: { left: go.left, right: go.right, top: go.top, bottom: go.bottom },
      title: document.querySelector('.moss-modal-title')!.textContent,
    };
  });

  // removed-address-modal.test.ts pins the wording; here the title only proves the zh-hans locale took.
  expect(geometry.title).toMatch(/\p{Script=Han}/u);
  expect(geometry.rows.map((r) => r.reference)).toEqual([
    'www.example.com/essay/',
    'www.example.com/blog/old-post/',
    'www.example.com/notes.html',
  ]);
  for (const row of geometry.rows) {
    expect(row.cause).toBeTruthy();
    expect(row.mono).toMatch(/mono|Menlo|Courier/i);
  }
  expect(geometry.modal.top).toBeGreaterThanOrEqual(0);
  expect(geometry.modal.bottom).toBeLessThanOrEqual(geometry.viewport.h);
  // Cancel sits left of the primary action, on the same line, both inside the modal.
  expect(geometry.cancel.right).toBeLessThanOrEqual(geometry.go.left);
  expect(Math.abs((geometry.cancel.top + geometry.cancel.bottom) / 2 - (geometry.go.top + geometry.go.bottom) / 2)).toBeLessThan(1);
  expect(geometry.go.right).toBeLessThanOrEqual(geometry.modal.right);
  expect(geometry.go.bottom).toBeLessThanOrEqual(geometry.modal.bottom);

  await page.screenshot({ path: info.outputPath(`removed-address-modal-zh-hans-${info.project.name}.png`) });
});

test('a long redirect destination wraps in full instead of being cut off', async ({ page }, info) => {
  await mount(page);
  await page.setViewportSize({ width: 900, height: 700 });
  await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
  await page.evaluate(() =>
    (window as unknown as { publishPreflightHarness: { openRemoved(l: string, n: number, long: boolean): void } }).publishPreflightHarness.openRemoved('zh-hans', 3, true));

  const g = await page.evaluate(() => {
    const cause = document.querySelectorAll<HTMLElement>('.moss-publish-preflight-cause')[1]!;
    const row = cause.closest<HTMLElement>('.moss-publish-preflight-row')!;
    const line = parseFloat(getComputedStyle(cause).lineHeight) || 16;
    return {
      clipped: cause.scrollWidth > cause.clientWidth,
      lines: cause.getBoundingClientRect().height / line,
      overflowsRow: cause.getBoundingClientRect().right > row.getBoundingClientRect().right,
      text: cause.textContent,
    };
  });
  // The whole destination is in the DOM text, and it is laid out inside the row over several lines.
  expect(g.text).toContain('/' + 'writing/archive/a-very-long-new-address-with-many-segments/'.repeat(3));
  expect(g.clipped).toBe(false);
  expect(g.overflowsRow).toBe(false);
  expect(g.lines).toBeGreaterThan(1.5);

  await page.screenshot({ path: info.outputPath(`removed-address-modal-long-destination-${info.project.name}.png`) });
});

test('at the short desktop height Publish anyway stays inside the viewport', async ({ page }) => {
  await mount(page);
  await page.evaluate(() => {
    const harness = (window as unknown as { publishPreflightHarness: { openRemoved(l: string, n: number): void } }).publishPreflightHarness;
    harness.openRemoved('en', 3);
  });
  const go = await page.evaluate(() => {
    const r = document.querySelector<HTMLElement>('[data-action="publish-anyway"]')!.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, viewport: window.innerHeight };
  });
  // `mount` sets the 900x360 short desktop.
  expect(go.top).toBeGreaterThanOrEqual(0);
  expect(go.bottom).toBeLessThanOrEqual(go.viewport);
});

test('a members-only page that would become public is worded as opened, and the lost page keeps its words', async ({ page }, info) => {
  await mount(page);
  await page.setViewportSize({ width: 900, height: 600 });
  await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
  const read = () => page.evaluate(() => ({
    title: document.querySelector('.moss-modal--publish-preflight.visible .moss-modal-title')!.textContent,
    body: document.querySelector('.moss-modal--publish-preflight.visible .moss-modal-body')?.textContent ?? null,
    items: [...document.querySelectorAll<HTMLElement>('.moss-modal--publish-preflight.visible .moss-publish-preflight-rows > li')].map((li) => ({
      reference: li.querySelector('code')?.textContent ?? null,
      // A row's cause line, or the whole text of the second section's heading.
      text: li.querySelector('code') ? li.querySelector('.moss-publish-preflight-cause')?.textContent ?? null : li.textContent,
      shown: li.getBoundingClientRect().height > 0,
    })),
    go: (() => {
      const r = document.querySelector<HTMLElement>('.moss-modal--publish-preflight.visible [data-action="publish-anyway"]')!.getBoundingClientRect();
      return { top: r.top, bottom: r.bottom, viewport: window.innerHeight };
    })(),
  }));

  await page.evaluate(() =>
    (window as unknown as { publishPreflightHarness: { openOpened(): void } }).publishPreflightHarness.openOpened());
  const opened = await read();
  expect(opened.title).toBe('After this publish, 1 address for members only will be open to everyone.');
  expect(opened.body).toBe('To keep it for members, set members on the page, or under cascade on its folder home page.');
  expect(opened.items).toEqual([
    { reference: 'www.example.com/letters/', text: null, shown: true },
    { reference: null, text: '1 page will go offline', shown: true },
    { reference: 'www.example.com/essay/', text: 'No longer published', shown: true },
  ]);
  expect(opened.go.top).toBeGreaterThanOrEqual(0);
  expect(opened.go.bottom).toBeLessThanOrEqual(opened.go.viewport);
  await page.screenshot({ path: info.outputPath(`removed-address-modal-opened-${info.project.name}.png`) });

  // Without an opened address the lost pages lead, with no body under the title.
  await page.evaluate(() =>
    (window as unknown as { publishPreflightHarness: { openRemoved(l: string, n: number): void } }).publishPreflightHarness.openRemoved('en', 1));
  const lost = await read();
  expect(lost.title).toBe('1 page will go offline');
  expect(lost.body).toBeNull();
  expect(lost.items).toEqual([{ reference: 'www.example.com/essay/', text: 'No longer published', shown: true }]);
});

test('the lost-pages modal fits in every locale, one page and several', async ({ page }, info) => {
  await mount(page);
  await page.setViewportSize({ width: 900, height: 600 });
  const titles = {
    en: ['1 page will go offline', '3 pages will go offline'],
    de: ['1 Seite geht offline', '3 Seiten gehen offline'],
    'zh-hans': ['1 个页面将下线', '3 个页面将下线'],
    'zh-hant': ['1 個頁面將下線', '3 個頁面將下線'],
  };
  for (const locale of ['en', 'de', 'zh-hans', 'zh-hant'] as const) {
    for (const count of [1, 3]) {
      await page.evaluate(([l, n]) => {
        document.documentElement.setAttribute('data-theme', 'light');
        (window as unknown as { publishPreflightHarness: { openRemoved(l: string, n: number): void } })
          .publishPreflightHarness.openRemoved(l as string, n as number);
      }, [locale, count] as const);
      const g = await page.evaluate(() => {
        const modal = document.querySelector<HTMLElement>('.moss-modal--publish-preflight.visible')!;
        const box = (sel: string) => modal.querySelector<HTMLElement>(sel)!.getBoundingClientRect();
        return {
          title: modal.querySelector('.moss-modal-title')!.textContent ?? '',
          rows: modal.querySelectorAll('.moss-publish-preflight-row').length,
          modal: box('.moss-publish-preflight'),
          go: box('[data-action="publish-anyway"]'),
          cancel: box('[data-action="cancel"]'),
          sideways: document.documentElement.scrollWidth > window.innerWidth,
        };
      });
      const where = `${locale} ${count}`;
      expect(g.title, where).toBe(titles[locale][count === 1 ? 0 : 1]);
      expect(g.rows, where).toBe(count);
      expect(g.cancel.right, where).toBeLessThanOrEqual(g.go.left);
      expect(g.go.right, where).toBeLessThanOrEqual(g.modal.right + 0.5);
      expect(g.go.bottom, where).toBeLessThanOrEqual(600);
      expect(g.sideways, where).toBe(false);
      // Dark is for review only: nothing above depends on the theme.
      for (const theme of ['light', 'dark']) {
        await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
        await page.screenshot({ path: info.outputPath(`removed-pages-${locale}-${theme}-${count}-${info.project.name}.png`) });
      }
    }
  }
});

test('the unlinked-folders modal fits in every locale, one folder and several, and puts each row\'s two answers side by side', async ({ page }, info) => {
  await mount(page);
  await page.setViewportSize({ width: 900, height: 600 });
  for (const locale of ['en', 'de', 'zh-hans', 'zh-hant'] as const) {
    for (const count of [1, 3, 9]) {
      await page.evaluate(([l, n]) => {
        document.documentElement.setAttribute('data-theme', 'light');
        (window as unknown as { publishPreflightHarness: { openUnlinked(l: string, n: number): void } })
          .publishPreflightHarness.openUnlinked(l as string, n as number);
      }, [locale, count] as const);
      const g = await page.evaluate(() => {
        const modal = document.querySelector<HTMLElement>('.moss-modal--publish-preflight.visible')!;
        const box = (el: Element) => { const r = el.getBoundingClientRect(); return { left: r.left, right: r.right, top: r.top, bottom: r.bottom }; };
        const one = (sel: string) => box(modal.querySelector(sel)!);
        const rows = [...modal.querySelectorAll('.moss-publish-preflight-row')].map((row) => ({
          row: box(row),
          name: box(row.querySelector('.moss-publish-preflight-reference')!),
          buttons: [...row.querySelectorAll('button')].map(box),
        }));
        return {
          rows,
          modal: one('.moss-publish-preflight'),
          cancel: one('[data-action="cancel"]'),
          go: one('[data-action="publish"]'),
          sideways: document.documentElement.scrollWidth > window.innerWidth,
        };
      });
      const where = `${locale} ${count}`;
      expect(g.rows.length, where).toBe(count);
      expect(g.rows.map((r) => r.buttons.length), where).toEqual(Array(count).fill(2));
      for (const { row, name, buttons } of g.rows) {
        expect(name.right, where).toBeLessThanOrEqual(row.right + 0.5);
        const [show, none] = buttons;
        expect(show.top, where).toBeCloseTo(none.top, 0);
        expect(show.right, where).toBeLessThan(none.left);
        expect(none.right, where).toBeLessThanOrEqual(row.right + 0.5);
      }
      expect(g.cancel.right, where).toBeLessThanOrEqual(g.go.left);
      expect(g.go.right, where).toBeLessThanOrEqual(g.modal.right + 0.5);
      // The dialog cuts off whatever its frame does not hold: the list gives way, never the buttons.
      expect(g.go.bottom, where).toBeLessThanOrEqual(g.modal.bottom + 0.5);
      expect(g.modal.bottom, where).toBeLessThanOrEqual(600);
      expect(g.sideways, where).toBe(false);
      for (const theme of ['light', 'dark']) {
        await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
        await page.screenshot({ path: info.outputPath(`unlinked-${locale}-${theme}-${count}-${info.project.name}.png`) });
      }
    }
  }
});

type RedirectHarness = { publishPreflightHarness: { openRedirect(folder: boolean, withLost: boolean): void; answerRedirect(): void; continued(): number } };

/** Keyed on the address, since a done redirect removes its button. */
function redirectRow(page: Page, address: string) {
  const row = page.locator('.moss-publish-preflight-row', { has: page.locator('code', { hasText: address }) });
  return { row, button: row.locator('[data-action="redirect"]'), cause: row.locator('.moss-publish-preflight-cause') };
}

test('a folder moved together is one row whose Redirect waits in place, then the modal closes and the publish carries on', async ({ page }, info) => {
  await mount(page);
  await page.setViewportSize({ width: 900, height: 600 });
  await page.evaluate(() => (window as unknown as RedirectHarness).publishPreflightHarness.openRedirect(true, false));
  const { row, button, cause } = redirectRow(page, 'www.example.com/blog/');
  await expect(page.locator('.moss-publish-preflight-row')).toHaveCount(1);
  await expect(row.locator('code')).toHaveText('www.example.com/blog/');
  await expect(cause).toHaveText('3 pages moved to /writing/, and the old links have no redirect');
  await expect(page.locator('[data-action="publish-anyway"]')).toHaveText('Publish anyway');

  const before = await row.boundingBox();
  await button.click();
  // Pressed: the label stays, the button is busy and dimmed, and the row does not move.
  await expect(button).toHaveAttribute('aria-busy', 'true');
  await expect(button).toBeDisabled();
  await expect(button).toHaveText('Redirect');
  expect(await button.evaluate((b) => [getComputedStyle(b).opacity, getComputedStyle(b).cursor])).toEqual(['0.5', 'progress']);
  expect(await row.boundingBox()).toEqual(before);
  await page.screenshot({ path: info.outputPath(`redirect-busy-${info.project.name}.png`) });

  await page.evaluate(() => (window as unknown as RedirectHarness).publishPreflightHarness.answerRedirect());
  await expect(page.locator('.moss-modal--publish-preflight.visible')).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as RedirectHarness).publishPreflightHarness.continued())).toBe(1);
});

test('a redirect beside a lost page keeps "Publish anyway", since the lost page still needs the answer', async ({ page }) => {
  await mount(page);
  await page.setViewportSize({ width: 900, height: 600 });
  await page.evaluate(() => (window as unknown as RedirectHarness).publishPreflightHarness.openRedirect(false, true));
  const { button, cause } = redirectRow(page, 'www.example.com/blog/old-post/');
  await expect(page.locator('.moss-publish-preflight-row')).toHaveCount(2);
  await expect(cause).toHaveText('Moved to /blog/new-post/, and the old link has no redirect');
  await button.click();
  await page.evaluate(() => (window as unknown as RedirectHarness).publishPreflightHarness.answerRedirect());
  await expect(cause).toHaveText('Redirects to /blog/new-post/');
  await expect(page.locator('[data-action="publish-anyway"]')).toHaveText('Publish anyway');
  expect(await page.evaluate(() => (window as unknown as RedirectHarness).publishPreflightHarness.continued())).toBe(0);
});

test('the title takes focus when the dialog opens and draws no ring', async ({ page }) => {
  await mount(page);
  const title = page.locator('.moss-modal-title');
  await expect(title).toBeFocused();
  expect(await title.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe('none');
});
