import { test, expect } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// LIVE verification (real Chromium DOM, real CmEditor + reference resolver +
// live-preview) that the inline editor renders an embedded image directly from
// SOURCE bytes via the `moss-source://` scheme (the editor renders
// source, NOT build output: no `/assets/…` build URL, no preview-server URL).
// jsdom can't build/repaint the CM6 ImageBlockWidget, so this real-browser test
// is the regression guard for the source-image render path.
//
// No `?_t=` cache-bust is asserted on the `AssetReady`
// event: that event path was deliberately removed —
// the bust is now driven by `SourceAssetChanged` and the URL is built from
// source. The bust mechanism (bumpAssetBust → assetBustQuery) is unit-tested in
// asset-bust.test.ts, editor-file-events.test.ts, and cm-reference-resolver.test.ts,
// so this live test focuses on what only a real browser can verify: the widget
// renders an <img> whose src is the moss-source:// source URL.

test('editor renders an embedded image from moss-source:// source', async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as unknown as { __harness?: unknown }).__harness));

  // Render an article embedding an image (the user's `![[...]]` embed shape).
  await page.evaluate(() =>
    (window as unknown as { __harness: { setContent: (t: string) => void } }).__harness.setContent(
      '导言\n\n![[photo.jpg]]\n\n正文段落。\n',
    ),
  );

  const img = page.locator('img.cm-lp-image');
  await expect(img).toBeAttached({ timeout: 5000 });

  // The embed resolves to the SOURCE bytes via the moss-source://
  // protocol — never a build-output `/assets/…` URL or a preview-server URL.
  const src = await img.getAttribute('src');
  expect(src, 'image renders from moss-source:// source').toMatch(
    /^moss-source:\/\/.*\/assets\/photo\.jpg/,
  );
});

// When the watcher detects a source-image change it emits `SourceAssetChanged`
// (../../crates/moss-desktop/src/build/watch.rs source-image pass) — fired even when the
// content-hash gate suppresses a rebuild, so it is the authoritative
// source-change signal for in-place image edits. The editor must REPAINT the
// inline image with a fresh `?_t=` cache-bust (so the browser re-fetches the new
// bytes) — and must NOT leave it detached. This is the real-DOM half of the bust
// mechanism whose pure logic lives in asset-bust.test.ts.
test('editor repaints the image with a fresh ?_t= when SourceAssetChanged fires', async ({ page }) => {
  // Capture the coordinator's 'moss-event' listeners so the test can fire
  // SourceAssetChanged.
  await page.addInitScript(() => {
    const captured: Array<{ event: string; cb: (m: unknown) => void }> = [];
    (window as unknown as { __mockListen: unknown }).__mockListen = async (event: string, cb: (m: unknown) => void) => {
      captured.push({ event, cb });
      return () => {};
    };
    (window as unknown as { __fireMoss: (p: unknown) => void }).__fireMoss = (payload: unknown) => {
      for (const { event, cb } of captured) if (event === 'moss-event') cb({ payload });
    };
  });

  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as unknown as { __harness?: unknown }).__harness));
  await page.evaluate(() =>
    (window as unknown as { __harness: { setContent: (t: string) => void } }).__harness.setContent(
      '导言\n\n![[photo.jpg]]\n\n正文段落。\n',
    ),
  );

  const img = page.locator('img.cm-lp-image');
  await expect(img).toBeAttached({ timeout: 5000 });
  // BEFORE: source URL, no cache-bust yet.
  expect(await img.getAttribute('src')).not.toMatch(/\?_t=/);

  // Fire SourceAssetChanged for that asset (request path, as the watcher emits).
  await page.evaluate(() =>
    (window as unknown as { __fireMoss: (p: unknown) => void }).__fireMoss({
      kind: 'SourceAssetChanged',
      payload: { path: 'assets/photo.jpg' },
    }),
  );

  // AFTER: the image must STILL be attached and repaint with a `?_t=` bust —
  // the resolver re-resolves (not just clears) and folds the bumped token into
  // the moss-source:// source URL.
  await expect(page.locator('img.cm-lp-image')).toHaveAttribute(
    'src',
    /\/assets\/photo\.jpg\?_t=\d+/,
    { timeout: 5000 },
  );
});
