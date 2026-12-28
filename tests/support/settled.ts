import type { Locator } from '@playwright/test';

/**
 * Resolves once no transition or animation on `target` is still to finish, one it has not drawn yet included. A fixed
 * wait can end before a slow machine draws the first frame. An endless animation never finishes: ask for the element that
 * comes to rest.
 */
export const animationsDone = (target: Locator, options: GetAnimationsOptions = {}): Promise<void> =>
  target.evaluate(async (el, opts) => {
    for (;;) {
      const moving = el.getAnimations(opts).filter((a) => a.playState !== 'finished');
      if (!moving.length) return;
      // A cancelled animation rejects; what replaced it is in the next round.
      await Promise.allSettled(moving.map((a) => a.finished));
    }
  }, options);
