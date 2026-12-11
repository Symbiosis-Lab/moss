import { test, expect } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// The test-harness boots the REAL `CmEditor` (full markdown stack: shortcode
// grammar + block extension + styling) when given a mock `?source=`, and
// exposes `window.__harness = { view, setContent }` once CM6 is mounted (see
// editor-main.ts). Override the URL via MOSS_HARNESS_URL; the default is a
// path relative to this config's baseURL, with a mock markdown source.
//
// The glitch-on-edit-above cases this file used to cover (an open fence or
// `+++` divider leaking as raw text once a caret-driven reveal predicate
// disagreed with the tree) cannot recur: fence characters are ordinary text,
// always visible, never hidden and revealed near the caret. What survives
// here is the one case that is not about hide/reveal at all — the deprecated
// `---` divider's visible nudge toward `+++`.
const HARNESS = process.env.MOSS_HARNESS_URL ?? ARTICLE_URL;

// The deprecated `---` cell divider. A jsdom test can prove the decoration is
// built; only a real engine can prove the author can SEE it. Sitting inside a
// grid body, the note shares a line with whatever the editor makes of `---`
// (a rule, or a setext heading marker) — so its visibility is exactly the kind
// of claim that a green decoration test would not have caught.
const LEGACY_DIVIDER_GRID = [
  'prose above',
  '',
  ':::grid 2',
  'left',
  '---',
  'right',
  ':::',
  '',
  'prose below',
  '',
].join('\n');

test('deprecated `---` divider shows a visible note naming +++', async ({ page }) => {
  await page.goto(HARNESS);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  await page.evaluate((src) => { (window as any).__harness.setContent(src); }, LEGACY_DIVIDER_GRID);

  const hint = page.locator('.cm-sc-legacy-hint');
  await expect(hint).toHaveCount(1);
  await expect(hint).toBeVisible();
  // It must say what to type, not merely that something is wrong.
  await expect(hint).toContainText('+++');
  const box = await hint.boundingBox();
  expect(box!.width).toBeGreaterThan(10);
  expect(box!.height).toBeGreaterThan(5);

  // The line is marked, and NOT dressed as a correct `+++` divider.
  expect(await page.locator('.cm-sc-line-legacy-divider').count()).toBe(1);
  expect(await page.locator('.cm-sc-line-divider').count()).toBe(0);

  // The note follows the cursor into the block — editing is when it is useful.
  await page.evaluate(() => {
    const view = (window as any).__harness.view;
    view.dispatch({ selection: { anchor: view.state.doc.toString().indexOf('left') } });
  });
  await expect(page.locator('.cm-sc-legacy-hint')).toBeVisible();
});
