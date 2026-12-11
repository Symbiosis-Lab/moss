import { test, expect, type Page } from '../../support/browser-test';
import { mountEditorChrome } from './harness/mount';

/**
 * RENDER GATE — a channel waiting for the author says so in the editor's bottom
 * band, right-aligned on a row above the insert-bar pill, and nowhere else.
 *
 * The badge is drawn by the shipped inline-status renderer from a task update;
 * where it lands is grid placement against the pill and the doc-state cluster,
 * which jsdom does not lay out. The whole sentence must show down to the
 * divider's narrowest pane (390px). It must never cover the breadcrumb or the
 * new-page button, must come back when opening another page empties the pane,
 * and its receipt must leave.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts channel-status-band
 */

const DIRECTIVE = 'check and publish the article';

const update = (page: Page, state: object, fade: number | null = null) =>
  page.evaluate(
    ([state, fade]) =>
      window.__chrome.taskUpdate({
        id: '1',
        window_id: 'main',
        scope: 'action_panel',
        kind: 'syndicate',
        tone: 'inline',
        title: 'Open in X',
        fade_after_ms: fade,
        started_at_ms: '0',
        state,
      } as never),
    [state, fade] as const,
  );

const awaiting = (page: Page) => update(page, { state: 'awaiting', directive: DIRECTIVE, action: 'None' });

/** The badge's box against everything it must not touch. */
const boxes = (page: Page) =>
  page.evaluate(() => {
    const r = (s: string) => document.querySelector(s)?.getBoundingClientRect() ?? null;
    return {
      badge: r('.moss-inline-status'),
      home: document.querySelector('.moss-inline-status')?.parentElement?.className ?? null,
      cut: (() => {
        const l = document.querySelector('.moss-inline-status__label') as HTMLElement | null;
        return l ? l.scrollWidth - l.clientWidth : null;
      })(),
      crumbs: r('#nav-bc-strip'),
      navRight: r('#nav-right'),
      pill: r('.insert-bar-pill'),
      cluster: r('.doc-state-cluster'),
      pane: r('#moss-editor-cm'),
    };
  });

type Box = { left: number; right: number; top: number; bottom: number };
const apart = (a: Box, b: Box | null) =>
  !b || a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;

async function open(page: Page, width: number): Promise<void> {
  await page.setViewportSize({ width, height: 800 });
  await mountEditorChrome(page);
  await page.evaluate(() => window.__chrome.mountCluster());
  await awaiting(page);
}

for (const width of [1280, 560, 460, 390]) {
  test(`a waiting channel shows its whole sentence above the pill, clear of the chrome, at ${width}px`, async ({ page }) => {
    await open(page, width);
    const b = await boxes(page);
    expect(b.home).toBe('editor-band-status');
    expect(b.badge).not.toBeNull();
    const badge = b.badge!;
    expect(b.cut).toBe(0);
    for (const other of [b.crumbs, b.navRight, b.pill, b.cluster]) expect(apart(badge, other)).toBe(true);
    expect(badge.left).toBeGreaterThanOrEqual(b.pane!.left);
    expect(badge.right).toBeLessThanOrEqual(b.pane!.right + 0.5);
    expect(badge.bottom).toBeLessThanOrEqual(b.pane!.bottom + 0.5);
  });
}

test('opening another page mid-wait keeps the badge, and the receipt fades', async ({ page }) => {
  await open(page, 560);
  await page.evaluate(() => window.__chrome.switchSurface());
  await expect(page.locator('.editor-band-status .moss-inline-status')).toHaveText(DIRECTIVE);

  await update(page, { state: 'succeeded', receipt: 'Opened in X' }, 300);
  await expect(page.locator('.editor-band-status .moss-inline-status')).toHaveText('Opened in X');
  await expect(page.locator('.moss-inline-status')).toHaveCount(0);
});

for (const colorScheme of ['light', 'dark'] as const) {
  test(`picture: a waiting channel at 1280px, ${colorScheme}`, async ({ page }, info) => {
    await page.emulateMedia({ colorScheme });
    await open(page, 1280);
    // The app sets the theme on the root; the harness has no theme module.
    await page.evaluate((t) => (document.documentElement.dataset.theme = t), colorScheme);
    await page.screenshot({ path: info.outputPath(`channel-status-${colorScheme}.png`) });
  });
}
