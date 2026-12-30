/**
 * An edit patches the preview in place, and the patch puts the served clip
 * where the site script had wrapped and started one. The new clip must play:
 * a clip in the text has no `autoplay`, so nothing but the script starts it.
 * A hero's film has `autoplay` and must not stop when it is wrapped again.
 *
 * Ports: playwright/gate-ports.ts, keys `clip-after-edit:ui` / `clip-after-edit:preview`.
 */
import { test, expect, type Frame } from '../../support/browser-test';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { openShell, useEditServe } from '../../e2e/helpers/edit-serve';
import { syntheticTestClip } from '../../e2e/helpers/scratch-site';

const page = (words: string) => `:::hero\n![[film.mp4]]\n:::\n\n${words}\n\n![[clip.mp4|loop]]\n`;

const serve = useEditServe('clip-after-edit', (site) => {
  writeFileSync(join(site, 'index.md'), page('First words.'));
  for (const name of ['film.mp4', 'clip.mp4']) writeFileSync(join(site, name), syntheticTestClip(640, 360));
});

interface Seen { wrapped: boolean; toggles: number; paused: boolean; old: boolean; at: number }

function see(preview: Frame, name: string): Promise<Seen> {
  return preview.evaluate((n) => {
    const video = document.querySelector<HTMLVideoElement>(`video[data-loop][src*="${n}"]`)!;
    const wrapper = video.closest('.moss-ambient-video');
    return {
      wrapped: !!wrapper,
      toggles: wrapper?.querySelectorAll('.moss-ambient-toggle').length ?? 0,
      paused: video.paused,
      old: '__seen' in video,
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

test('a clip in the text and a hero film play on after an edit', async ({ page: browser }) => {
  const { preview } = await openShell(browser, serve, 'First words', { width: 1280, height: 1000 });
  for (const name of ['clip.mp4', 'film.mp4']) await expectPlays(preview, name);
  await preview.evaluate(() => {
    (window as unknown as Record<string, unknown>).__loaded = 1;
    document.querySelectorAll('video[data-loop]').forEach((v) => Object.assign(v, { __seen: 1 }));
  });

  for (const words of ['Second words.', 'Third words.']) {
    writeFileSync(join(serve.site, 'index.md'), page(words));
    await preview.waitForFunction((w) => document.body.innerText.includes(w), words, { timeout: 30_000 });
    expect(await preview.evaluate(() => '__loaded' in window), 'patched in place, not reloaded').toBe(true);
    for (const name of ['clip.mp4', 'film.mp4']) {
      await expectPlays(preview, name);
      expect((await see(preview, name)).old, `${name}: the patch puts in a new element, so each is wired once`).toBe(false);
    }
  }
});
