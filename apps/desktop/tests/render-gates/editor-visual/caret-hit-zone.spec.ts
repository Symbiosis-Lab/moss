import { test, expect, type Page } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// Regression gate: a click into an empty document places the caret.
//
// CM6 registers its pointer handlers on the contentDOM only. Two layers keep
// the whole pane clickable, and this spec pins the user-visible invariant —
// a click anywhere places the caret — in a real engine (jsdom cannot
// hit-test):
//
//   1. Geometry — `.cm-content` fills the scroller column (`flex: 1 1 auto`
//      in editor.css), so on an empty document there is no bare background
//      between the last line and the bottom chrome.
//   2. The forwarder — CmEditor forwards a mousedown whose target is a
//      background box (container / .cm-editor / .cm-scroller) to
//      posAtCoords → setSelection. Test-engine caveat: chromium and
//      playwright-webkit also rescue such clicks natively (mousedown
//      focus-fixup), so this gate cannot go red on the forwarder alone — it
//      pins the invariant against the engines CI has, while the forwarder
//      covers the engines that lack the heuristic.

async function openEmptyDoc(page: Page) {
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  await page.waitForTimeout(400);
  await page.evaluate(() => (window as any).__harness.setContent(''));
  await page.waitForTimeout(200);
}

test('empty document: .cm-content covers the pane, and clicks anywhere place the caret', async ({ page }) => {
  await openEmptyDoc(page);

  const geo = await page.evaluate(() => {
    const scroller = (document.querySelector('.cm-scroller') as HTMLElement).getBoundingClientRect();
    const content = (document.querySelector('.cm-content') as HTMLElement).getBoundingClientRect();
    return { scrollerBottom: scroller.bottom, contentBottom: content.bottom };
  });
  // No dead band below the last line: the content box reaches the scroller's
  // bottom edge (invariant 1).
  expect(Math.abs(geo.scrollerBottom - geo.contentBottom)).toBeLessThan(2);

  // A click at each band of the pane (below the heading, above the insert
  // bar) focuses the editor. `fraction` spans top-of-body to just above the
  // bottom chrome.
  for (const fraction of [0.35, 0.6, 0.8]) {
    await page.evaluate(() => {
      const v = (window as any).__harness.view;
      v.contentDOM.blur();
    });
    const pt = await page.evaluate((f) => {
      const r = document.getElementById('moss-editor-cm')!.getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + r.height * f };
    }, fraction);
    await page.mouse.click(pt.x, pt.y);
    await page.waitForTimeout(120);
    const after = await page.evaluate(() => {
      const v = (window as any).__harness.view;
      return { focus: v.hasFocus, head: v.state.selection.main.head };
    });
    expect(after.focus, `click at ${fraction} of pane height must focus the editor`).toBe(true);
    expect(after.head).toBe(0); // empty doc — only one valid position
  }
});

test('reopened dead zone (flex regression): a background click still places the caret via the forwarder', async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  await page.waitForTimeout(400);
  // Nearly-empty document with the caret parked at 0 and the editor blurred —
  // so a successful dead-zone click is observable as BOTH focus and movement.
  await page.evaluate(() => {
    const h = (window as any).__harness;
    h.setContent('hello');
    h.view.dispatch({ selection: { anchor: 0 } });
    h.view.contentDOM.blur();
  });
  await page.waitForTimeout(200);

  // Re-create the bug: stop `.cm-content` from filling the column, and drop its
  // tall bottom padding, so the area below the last line is bare `.cm-scroller` again.
  await page.addStyleTag({
    content: '.moss-editor-cm .cm-content { flex: 0 0 auto !important; min-height: 0 !important; padding-bottom: 0 !important; }',
  });
  await page.waitForTimeout(120);

  const probe = await page.evaluate(() => {
    const r = document.getElementById('moss-editor-cm')!.getBoundingClientRect();
    const x = r.left + r.width / 2;
    const y = r.top + r.height * 0.6; // well below the shrunken content
    const el = document.elementFromPoint(x, y) as HTMLElement;
    return { x, y, target: el?.className ?? '' };
  });
  // Sanity: the regression really reopened the dead zone — the click target
  // is NOT the contentDOM.
  expect(probe.target).toContain('cm-scroller');

  await page.mouse.click(probe.x, probe.y);
  await page.waitForTimeout(120);
  const after = await page.evaluate(() => {
    const v = (window as any).__harness.view;
    return { focus: v.hasFocus, head: v.state.selection.main.head };
  });
  // The forwarder (or the engine's own focus-fixup, in engines that have it)
  // maps the point to the nearest position — the end of the document.
  expect(after.focus).toBe(true);
  expect(after.head).toBe(5);
});
