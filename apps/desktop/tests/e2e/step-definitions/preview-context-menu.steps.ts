/**
 * Preview context-menu dismissal.
 *
 * The gestures here are REAL WebDriver pointer/key actions inside the preview
 * iframe, not `dispatchEvent` from `browser.execute`. That is the whole point:
 * a synthesized event carries no focus, and the defect this guards is exactly
 * that focus had already moved into the iframe when the menu opened, so the
 * shell window had no blur left to fire. Dispatching would pass against the
 * broken build for the wrong reason.
 */

import { When, Then } from '@wdio/cucumber-framework';
import { expect } from '@wdio/globals';

/** Where in the preview to press: a point in the page body, away from the
 *  chrome the shell draws over the iframe's edges and away from any link. */
async function previewPoint(): Promise<{ x: number; y: number }> {
  const rect = await browser.execute(() => {
    const el = document.getElementById('moss-preview-iframe') as HTMLIFrameElement;
    const r = el.getBoundingClientRect();
    return { left: r.left, top: r.top, width: r.width, height: r.height };
  });
  return {
    x: Math.round(rect.left + rect.width / 2),
    y: Math.round(rect.top + rect.height * 0.75),
  };
}

async function pressInPreview(button: 'left' | 'right'): Promise<void> {
  const { x, y } = await previewPoint();
  await browser
    .action('pointer')
    .move({ x, y })
    .down({ button: button === 'right' ? 2 : 0 })
    .up({ button: button === 'right' ? 2 : 0 })
    .perform();
  await browser.pause(400); // the menu opens after an async published-URL read
}

When('I right-click inside the preview', async function () {
  await pressInPreview('right');
});

When('I click inside the preview', async function () {
  await pressInPreview('left');
});

When('I press Escape inside the preview', async function () {
  // Focus is in the iframe after the right-click, so the keystroke lands in
  // the previewed document — which is what the bridge forwards up.
  await browser.keys(['Escape']);
  await browser.pause(300);
});

Then('the preview context menu should be visible', async function () {
  await browser.waitUntil(
    async () => await browser.$('.ctx-menu').isExisting(),
    { timeout: 5000, timeoutMsg: 'The preview right-click menu never appeared' },
  );
});

Then('the preview context menu should be gone', async function () {
  await browser.waitUntil(
    async () => !(await browser.$('.ctx-menu').isExisting()),
    { timeout: 5000, timeoutMsg: 'The preview right-click menu is still on screen' },
  );
  expect(await browser.$('.ctx-menu').isExisting()).toBe(false);
});
