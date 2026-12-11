import { test, expect } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// A player's resize handle is its one interaction, so it must show on hover.
// The handle sits at opacity 0 and the player has its own reveal rule
// (`.cm-media-embed-player:hover`, cm-block-embeds.css) beside the picture's:
// a handle that never appears is a real affordance nobody can find. Only an
// engine can answer it, since opacity comes from a hover cascade jsdom does not
// implement.
const HARNESS = process.env.MOSS_HARNESS_URL ?? ARTICLE_URL;

test('a video player reveals its resize handle on hover, and pressing it takes the accent', async ({ page }) => {
  await page.goto(HARNESS);
  await page.waitForFunction(() => Boolean((window as { __harness?: unknown }).__harness));
  await page.evaluate(
    (d) => (window as { __harness?: { setContent: (t: string) => void } }).__harness!.setContent(d),
    'intro\n\n![[video/clip.mp4]]\n',
  );

  const player = page.locator('.cm-media-embed-player');
  const handle = player.locator('.cm-lp-image-handle');
  await expect(handle).toHaveCount(1);
  await expect(handle).toHaveCSS('opacity', '0');

  await player.hover();
  await expect(handle).toHaveCSS('opacity', '1');

  // Pressing flashes the accent. Resolve the token through the engine rather
  // than string-matching it.
  const resting = await handle.evaluate((el) => getComputedStyle(el).color);
  const accent = await player.evaluate((el) => {
    const probe = document.createElement('span');
    probe.style.color = getComputedStyle(el).getPropertyValue('--moss-color-accent').trim();
    el.appendChild(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  });
  expect(accent, 'the accent differs from the resting ink').not.toBe(resting);
  const box = (await handle.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  try {
    await expect(handle).toHaveCSS('color', accent);
  } finally {
    await page.mouse.up();
  }
});
