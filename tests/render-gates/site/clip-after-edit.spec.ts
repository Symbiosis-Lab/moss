/**
 * An edit patches the preview in place. The served clip is a bare `<video>`,
 * the live one stands in the box the site script put around it, and the patch
 * must still take them for the same clip: the element stays and plays on. A
 * clip with another source is a new one, and nothing but the site script
 * starts it. A hero's film has `autoplay` and must not stop when it is wrapped
 * again.
 *
 * Ports: playwright/gate-ports.ts, keys `clip-after-edit:ui` / `clip-after-edit:preview`.
 */
import { test, expect, type Frame } from '../../support/browser-test';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { openShell, useEditServe } from '../../e2e/helpers/edit-serve';
import { syntheticTestClip } from '../../e2e/helpers/scratch-site';

const page = (words: string, clip = 'clip.mp4') => `:::hero\n![[film.mp4]]\n:::\n\n${words}\n\n![[${clip}|loop]]\n`;

const serve = useEditServe('clip-after-edit', (site) => {
  writeFileSync(join(site, 'index.md'), page('First words.'));
  // The clip in the text is longer than a test, so its time only grows unless something resets it.
  const long = syntheticTestClip(640, 360, { seconds: 60 });
  for (const name of ['clip.mp4', 'other.mp4']) writeFileSync(join(site, name), long);
  writeFileSync(join(site, 'film.mp4'), syntheticTestClip(640, 360));
});

// Tall enough that the blocks added above leave the clip on screen: the site script pauses one that is away.
const WINDOW = { width: 1280, height: 1800 };

interface Seen { wrapped: boolean; toggles: number; paused: boolean; kept: boolean; at: number }

function see(preview: Frame, name: string): Promise<Seen> {
  return preview.evaluate((n) => {
    const video = document.querySelector<HTMLVideoElement>(`video[data-loop][src*="${n}"]`)!;
    const wrapper = video.closest('.moss-ambient-video');
    return {
      wrapped: !!wrapper,
      toggles: wrapper?.querySelectorAll('.moss-ambient-toggle').length ?? 0,
      paused: video.paused,
      kept: '__seen' in video,
      at: video.currentTime,
    };
  }, name);
}

/** Wrapped once, and its time moves. */
async function expectPlays(preview: Frame, name: string): Promise<void> {
  await expect.poll(async () => { const { wrapped, toggles, paused } = await see(preview, name); return { wrapped, toggles, paused }; }, { message: name })
    .toEqual({ wrapped: true, toggles: 1, paused: false });
  const { at } = await see(preview, name);
  await expect.poll(async () => (await see(preview, name)).at, { message: `${name}: its time moves` }).not.toBe(at);
}

/** Mark the page and its videos, and count what stops or resets the clip in the text. */
function mark(preview: Frame): Promise<void> {
  return preview.evaluate(() => {
    const stops: string[] = [];
    Object.assign(window, { __loaded: 1, __stops: stops });
    document.querySelectorAll('video[data-loop]').forEach((v) => Object.assign(v, { __seen: 1 }));
    const clip = document.querySelector('video[data-loop][src*="clip.mp4"]')!;
    for (const type of ['pause', 'emptied', 'seeking']) clip.addEventListener(type, () => stops.push(type));
  });
}

async function edit(preview: Frame, text: string, shows: string): Promise<void> {
  writeFileSync(join(serve.site, 'index.md'), text);
  await preview.waitForFunction((w) => document.body.innerText.includes(w), shows, { timeout: 30_000 });
  expect(await preview.evaluate(() => '__loaded' in window), 'patched in place, not reloaded').toBe(true);
}

const EDITS: [what: string, text: string, shows: string][] = [
  ['other words', page('Second words.'), 'Second words'],
  ['a paragraph more', page('Second words.\n\nThird words.'), 'Third words'],
  ['a block more', page('> Fourth words.\n\nSecond words.\n\nThird words.'), 'Fourth words'],
  ['blocks taken out', page('Fifth words.'), 'Fifth words'],
  ['the clip moved above the words', ':::hero\n![[film.mp4]]\n:::\n\n![[clip.mp4|loop]]\n\nSixth words.\n', 'Sixth words'],
];

test('a clip in the text plays on through several edits above it, and a hero film plays after each', async ({ page: browser }) => {
  const { preview } = await openShell(browser, serve, 'First words', WINDOW);
  for (const name of ['clip.mp4', 'film.mp4']) await expectPlays(preview, name);
  await mark(preview);

  for (const [what, text, shows] of EDITS) {
    const before = await see(preview, 'clip.mp4');
    await edit(preview, text, shows);
    const after = await see(preview, 'clip.mp4');
    expect.soft(after.kept, `${what}: the same element`).toBe(true);
    expect.soft(after.at, `${what}: its time is not reset`).toBeGreaterThanOrEqual(before.at);
    for (const name of ['clip.mp4', 'film.mp4']) await expectPlays(preview, name);
  }

  // A rebuild can serve the page before it has looked at the clip again, and says so afterwards.
  const at = await preview.evaluate(() => {
    const clip = document.querySelector<HTMLVideoElement>('video[data-loop][src*="clip.mp4"]')!;
    clip.setAttribute('data-placeholder-src', 'clip.mp4');
    window.postMessage({ type: 'moss-asset-ready', assetType: 'video', path: 'clip.mp4' }, '*');
    return clip.currentTime;
  });
  await expect(preview.locator('video[src*="clip.mp4"]')).not.toHaveAttribute('data-placeholder-src', /./);
  expect((await see(preview, 'clip.mp4')).at, 'its file announced again: its time is not reset').toBeGreaterThanOrEqual(at);
  await expectPlays(preview, 'clip.mp4');
  expect(await preview.evaluate(() => (window as unknown as { __stops: string[] }).__stops), 'nothing stopped or reset the clip').toEqual([]);
});

test('a paused clip stays paused through an edit, and a clip with another source plays', async ({ page: browser }) => {
  const { preview } = await openShell(browser, serve, 'First words', WINDOW);
  await expectPlays(preview, 'clip.mp4');
  await mark(preview);
  await preview.evaluate(() => document.querySelector<HTMLVideoElement>('video[src*="clip.mp4"]')!
    .closest('.moss-ambient-video')!.querySelector<HTMLElement>('.moss-ambient-toggle')!.click());
  const paused = await see(preview, 'clip.mp4');
  expect(paused.paused).toBe(true);

  for (const words of ['Second words', 'Third words']) {
    await edit(preview, page(words), words);
    // Long enough for a clip wired again to have been started.
    await preview.waitForTimeout(500);
    expect(await see(preview, 'clip.mp4'), words).toEqual(paused);
  }

  await edit(preview, page('Fourth words', 'other.mp4'), 'Fourth words');
  await expectPlays(preview, 'other.mp4');
  expect((await see(preview, 'other.mp4')).kept, 'another source is another element').toBe(false);
});
