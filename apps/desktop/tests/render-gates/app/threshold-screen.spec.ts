/**
 * Render gate: the nested-site threshold screen at its minimum width.
 *
 * The screen's contract is one decision surface that works at 520px in every
 * locale, with the fast lane on the keyboard: the first card (or, when the
 * folder is itself a site, the suggested one) holds focus, so Return commits.
 * jsdom can assert the markup but not the claim:
 * whether Chinese and English copy FIT is a text-metrics question with
 * per-engine answers, and `document.activeElement` after a real render is
 * only meaningful over real layout.
 *
 * The harness (playwright/fixtures/threshold-screen/index.html) mounts the
 * REAL ThresholdScreenSurface over the REAL app stylesheet; nothing is
 * re-declared here.
 *
 *   npx playwright test -c playwright/threshold-screen.config.ts
 */
import { test, expect, type Page } from '../../support/browser-test';

const LOCALES = ['en', 'de', 'zh-hans', 'zh-hant'] as const;

type HarnessWindow = typeof globalThis & {
  __harnessReady?: boolean;
  __thresholdDecisions: { kind: string }[];
  __thresholdScenarios: string[];
  renderThreshold(opts: { state?: string; locale?: string }): void;
};

async function render(page: Page, state: string, locale: string) {
  await page.evaluate(
    ([s, l]) => (window as unknown as HarnessWindow).renderThreshold({ state: s, locale: l }),
    [state, locale] as const,
  );
}

/** No horizontal overflow anywhere: the page has no sideways scroll, and every
 *  piece of the stack sits inside the viewport. */
async function expectFits(page: Page) {
  const metrics = await page.evaluate(() => {
    const doc = document.documentElement;
    const outside: string[] = [];
    for (const el of document.querySelectorAll<HTMLElement>('.moss-threshold__stack, .moss-threshold__stack *')) {
      const r = el.getBoundingClientRect();
      // Half-pixel tolerance for engine rounding.
      if (r.left < -0.5 || r.right > window.innerWidth + 0.5) {
        outside.push(`${el.className || el.tagName}: ${r.left.toFixed(1)}..${r.right.toFixed(1)}`);
      }
    }
    return { scrollWidth: doc.scrollWidth, clientWidth: doc.clientWidth, outside };
  });
  expect(metrics.outside).toEqual([]);
  expect(metrics.scrollWidth).toBeLessThanOrEqual(metrics.clientWidth);
}

test.describe('threshold screen', () => {
  test.beforeEach(async ({ page }) => {
    page.on('pageerror', (err) => console.log('[browser:error]', err.message));
    await page.goto('/playwright/fixtures/threshold-screen/index.html');
    await page.waitForFunction(
      () => (window as unknown as HarnessWindow).__harnessReady === true,
    );
  });

  for (const locale of LOCALES) {
    // 'many' carries an unbroken 69-char Latin site name and 'longroot' puts
    // it in the serif folder heading: where a missing overflow-wrap breaks the
    // 520px claim without CJK ever noticing.
    test(`every state fits with no horizontal overflow — ${locale}`, async ({ page }) => {
      const states = await page.evaluate(() => (window as unknown as HarnessWindow).__thresholdScenarios);
      for (const width of [520, 860]) {
        await page.setViewportSize({ width, height: 660 });
        for (const state of states) {
          await render(page, state, locale);
          await expect(page.locator('.moss-threshold')).toBeVisible();
          await expectFits(page);
        }
      }
    });

    test(`the first card holds focus — ${locale}`, async ({ page }) => {
      for (const state of ['one', 'many', 'late']) {
        await render(page, state, locale);
        await expect(page.locator('[data-threshold-card]').first()).toBeFocused();
      }

      // The suggested card leads and holds focus.
      await render(page, 'which', locale);
      const focused = page.locator('[data-threshold-card][data-threshold-primary]');
      await expect(focused).toBeFocused();
      await expect(focused).toHaveAttribute('data-abs', /潮汐·週報/);
    });
  }

  test('the focus ring of a card is drawn inside the scrolling stack', async ({ page }) => {
    for (const width of [390, 520, 860]) {
      await page.setViewportSize({ width, height: 660 });
      await render(page, 'many', 'en');
      const cards = page.locator('[data-threshold-card]');
      // A key press first: focus moved by script alone may not draw the ring.
      await page.keyboard.press('ArrowDown');
      for (const card of [cards.last(), cards.first()]) {
        await card.focus();
        const past = await card.evaluate((el) => {
          const cs = getComputedStyle(el);
          const reach = parseFloat(cs.outlineOffset) + parseFloat(cs.outlineWidth);
          const ring = el.getBoundingClientRect();
          const stack = el.closest('.moss-threshold__stack')!.getBoundingClientRect();
          return cs.outlineStyle === 'none' ? Infinity : ring.right + reach - stack.right;
        });
        expect(past).toBeLessThanOrEqual(0.5);
      }
    }
  });

  test('Return opens the focused card, never inside the post-render guard', async ({ page }) => {
    const decisions = () =>
      page.evaluate(() => (window as unknown as HarnessWindow).__thresholdDecisions);
    // The guard reads Date: hold it, so a slow machine cannot outlast the window.
    const now = Date.now();
    await page.clock.setFixedTime(now);
    await render(page, 'deep', 'en');
    // Inside RENDER_ENTER_GUARD_MS (250ms) a queued Return must not land on
    // markup the person has not read.
    await page.keyboard.press('Enter');
    expect(await decisions()).toEqual([]);
    await page.clock.setFixedTime(now + 400);
    await page.keyboard.press('Enter');
    expect(await decisions()).toEqual([
      { kind: 'open_nested', abs_path: '/Users/alice/Google Drive/花园/春季目录/潮汐·週報' },
    ]);
  });

  test('a walk still running shows its sites and the footer, and opens none alone', async ({ page }) => {
    await render(page, 'still', 'en');
    await expect(page.locator('[data-threshold-card]')).toHaveCount(2);
    await expect(page.locator('[data-threshold-footer]')).toBeVisible();
    await page.waitForTimeout(400);
    expect(
      await page.evaluate(() => (window as unknown as HarnessWindow).__thresholdDecisions),
    ).toEqual([]);
  });
});
