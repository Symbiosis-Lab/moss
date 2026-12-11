import { test, expect } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// The inline picture lists the rungs the build holds as a srcset and says the
// width it is drawn at in `sizes`; which rung loads is the engine's choice, so
// only a real engine can show it. A 4000x3000 photo is drawn at the height
// cap's width (400 * 4/3 ≈ 533px): a 1x screen needs 533 device pixels and
// takes the 800 rung, a 2x screen needs 1066 and takes the 1600 rung. The
// original is never a candidate. The harness mock reports rungs for a
// `built-` image.

for (const [dpr, rung] of [[1, 800], [2, 1600]] as const) {
  test.describe(`at ${dpr}x`, () => {
    test.use({ deviceScaleFactor: dpr, viewport: { width: 1200, height: 900 } });

    test(`a built photo loads the ${rung} rung`, async ({ page }) => {
      await page.goto(ARTICLE_URL);
      await page.waitForFunction(() => Boolean((window as unknown as { __harness?: unknown }).__harness));
      await page.evaluate(() =>
        (window as unknown as { __harness: { setContent: (t: string) => void } }).__harness.setContent(
          '导言\n\n![[built-photo.jpg]]\n\n正文段落。\n',
        ),
      );
      const img = page.locator('img.cm-lp-image');
      await expect(img).toBeAttached({ timeout: 5000 });
      expect(await img.getAttribute('srcset')).not.toMatch(/original/);
      await expect.poll(() => img.evaluate((el: HTMLImageElement) => el.currentSrc)).toMatch(new RegExp(`\\?w=${rung}$`));
    });
  });
}

test('an image the build has not laddered loads its source URL, with no srcset', async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as unknown as { __harness?: unknown }).__harness));
  await page.evaluate(() =>
    (window as unknown as { __harness: { setContent: (t: string) => void } }).__harness.setContent('导言\n\n![[photo.jpg]]\n'),
  );
  const img = page.locator('img.cm-lp-image');
  await expect(img).toBeAttached({ timeout: 5000 });
  expect(await img.getAttribute('srcset')).toBeNull();
  expect(await img.getAttribute('src')).toMatch(/\/assets\/photo\.jpg$/);
});
