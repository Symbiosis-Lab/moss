import { expect, type Page } from "@playwright/test";

/**
 * Until the page renders frames again. WebKit draws a large canvas bake (the
 * places explorer's world map, its tiles after a fly-in) on its GPU process and
 * renders no frame until the bake lands: a few seconds at a device scale of 1,
 * about ten at 2. A click made inside that window waits for a stable frame that
 * never comes, and a screenshot catches canvases that have not drawn yet.
 */
export async function untilRendering(page: Page): Promise<void> {
  await expect
    .poll(
      () =>
        page.evaluate(
          () =>
            new Promise<boolean>((resolve) => {
              let frames = 0;
              const tick = (): void => {
                if (++frames === 3) resolve(true);
                else requestAnimationFrame(tick);
              };
              requestAnimationFrame(tick);
              setTimeout(() => resolve(false), 500);
            }),
        ),
      { timeout: 30000, intervals: [0] },
    )
    .toBe(true);
}

/**
 * Until the world map's canvas, wider than `previous` px, is on screen; returns
 * its width. A zoom that needs a sharper map replaces the canvas a moment after
 * the gesture, and WebKit renders no frame while it draws: pass the width from
 * before the gesture to wait for that too.
 */
export async function worldDrawn(page: Page, previous = 0): Promise<number> {
  const surface = page.locator("canvas.moss-places-world-surface");
  const width = async (): Promise<number> => ((await surface.count()) === 1 ? surface.evaluate((el) => (el as HTMLCanvasElement).width) : 0);
  await expect.poll(width, { timeout: 20000 }).toBeGreaterThan(previous);
  await untilRendering(page);
  return width();
}
