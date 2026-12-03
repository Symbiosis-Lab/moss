import { expect, type Page } from '@playwright/test';

/**
 * The layout-stability check (nothing moves unless the person moves it).
 * Watch every item of a surface across a state change: where each one is on every frame, whether
 * its node was kept or drawn again, and where keyboard focus went. Then say which items moved,
 * which were redrawn, which came or went, and which item now sits under the point that was pressed.
 *
 *   const watch = await watchLayout(page, { items: '[data-plugin-id]', key: 'data-plugin-id' });
 *   await page.locator('[data-plugin-id="mastodon"]').click();
 *   expectStill(await watch.settle({ until: async () => (await status.textContent()) !== 'Adding Mastodon…' }), { resizes: ['mastodon'] });
 *
 * Items are named by an attribute, never by position, so a list that re-sorts shows as items that
 * moved rather than as rows whose text changed. Sampling runs on every animation frame, so an item
 * that leaves and comes back within one watch is caught. It measures boxes: an item faded to
 * nothing in place passes here, and is a painted-state check's job.
 */

export interface Move { key: string; dx: number; dy: number; dw: number; dh: number }
export interface Stability {
  /** Largest movement of each item's box over the whole watch, against where it started. */
  moved: Move[];
  /** Items whose node was replaced: the surface drew them again instead of updating them. */
  redrawn: string[];
  appeared: string[];
  vanished: string[];
  /** The item holding keyboard focus when the watch began and when it ended (null: none). */
  focus: { before: string | null; after: string | null };
}

export interface WatchOptions {
  /** Selector for the items that must keep their place. */
  items: string;
  /** Attribute that names an item across redraws. */
  key: string;
  /** Movement up to this many CSS pixels is rounding, not a move. */
  tolerance?: number;
}

export interface Settle {
  /**
   * The surface's own done signal: its announcement, its outcome on the pressed control. Required,
   * because quiet alone ends too soon: a held pose or a pending timer mutates nothing, and the
   * repaint after it is exactly what the watch is for.
   */
  until: () => Promise<boolean>;
  /** After `until`, how long nothing may move or mutate before the surface counts as at rest. */
  quietMs?: number;
  timeoutMs?: number;
}

export interface Watch { settle(opts: Settle): Promise<Stability> }

type Probe = { quietFor(): number; stop(): Omit<Stability, 'moved'> & { moved: Move[] } };
const probe = (page: Page) => ({
  quietFor: () => page.evaluate(() => (globalThis as unknown as { __mossStability: Probe }).__mossStability.quietFor()),
  stop: () => page.evaluate(() => (globalThis as unknown as { __mossStability: Probe }).__mossStability.stop()),
});

export async function watchLayout(page: Page, opts: WatchOptions): Promise<Watch> {
  await page.evaluate(({ items, key }) => {
    type Box = { x: number; y: number; w: number; h: number };
    type Seen = { start: Box; node: Element; worst: { dx: number; dy: number; dw: number; dh: number } };
    const seen = new Map<string, Seen>();
    const appeared = new Set<string>();
    const redrawn = new Set<string>();
    let lastChange = performance.now();
    let started = false;
    const focused = (): string | null => document.activeElement?.closest(items)?.getAttribute(key) ?? null;
    const sample = (): Set<string> => {
      const present = new Set<string>();
      for (const el of document.querySelectorAll(items)) {
        const k = el.getAttribute(key);
        if (k === null || present.has(k)) continue;
        present.add(k);
        const r = el.getBoundingClientRect();
        const b: Box = { x: r.x, y: r.y, w: r.width, h: r.height };
        const s = seen.get(k);
        if (!s) {
          seen.set(k, { start: b, node: el, worst: { dx: 0, dy: 0, dw: 0, dh: 0 } });
          if (started) { appeared.add(k); lastChange = performance.now(); }
          continue;
        }
        if (s.node !== el) { redrawn.add(k); s.node = el; lastChange = performance.now(); }
        const d = { dx: b.x - s.start.x, dy: b.y - s.start.y, dw: b.w - s.start.w, dh: b.h - s.start.h };
        for (const f of ['dx', 'dy', 'dw', 'dh'] as const) {
          if (Math.abs(d[f]) > Math.abs(s.worst[f])) { s.worst[f] = d[f]; lastChange = performance.now(); }
        }
      }
      return present;
    };
    // A surface still animating is not at rest, even before any item has moved.
    new MutationObserver(() => (lastChange = performance.now()))
      .observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
    sample();
    started = true;
    const focusBefore = focused();
    let present = new Set(seen.keys());
    let running = true;
    const tick = (): void => {
      if (!running) return;
      present = sample();
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    (globalThis as { __mossStability?: unknown }).__mossStability = {
      quietFor: () => performance.now() - lastChange,
      stop: () => {
        running = false;
        present = sample();
        return {
          moved: [...seen].map(([k, s]) => ({ key: k, ...s.worst })),
          redrawn: [...redrawn],
          appeared: [...appeared],
          vanished: [...seen.keys()].filter((k) => !present.has(k)),
          focus: { before: focusBefore, after: focused() },
        };
      },
    };
  }, { items: opts.items, key: opts.key });

  const tolerance = opts.tolerance ?? 0.5;
  const p = probe(page);
  return {
    async settle({ until, quietMs = 500, timeoutMs = 30_000 }) {
      const deadline = Date.now() + timeoutMs;
      while (!(await until())) {
        if (Date.now() > deadline) { await p.stop(); throw new Error(`settle: the done signal never held in ${timeoutMs} ms`); }
        await page.waitForTimeout(50);
      }
      for (let quiet = await p.quietFor(); quiet < quietMs; quiet = await p.quietFor()) {
        if (Date.now() > deadline) { await p.stop(); throw new Error(`settle: the surface was still changing after ${timeoutMs} ms`); }
        await page.waitForTimeout(Math.min(100, quietMs - quiet));
      }
      const out = await p.stop();
      const big = (m: Move) => [m.dx, m.dy, m.dw, m.dh].some((v) => Math.abs(v) > tolerance);
      return { ...out, moved: out.moved.filter(big) };
    },
  };
}

export interface Allowed {
  /** Items the change is about: they may change size where they stand (a ring, a longer label), never travel. */
  resizes?: string[];
  /** Items the change is expected to add or remove, such as the row a delete removes. */
  appears?: string[];
  vanishes?: string[];
  /** Items that may move, because the person's own drag, reorder or resize moved them. */
  moves?: string[];
  /** Where focus must end when its item is removed (including a retained tombstone): the same control on the next row, else the list. */
  focusTo?: string | null;
}

/**
 * Nothing moved, came or went but what the change was about, and every item was updated in place:
 * a redraw drops focus, hover and the pointer target, so it fails even when every box lands back
 * where it was.
 */
export function expectStill(s: Stability, { resizes = [], appears = [], vanishes = [], moves = [], focusTo }: Allowed = {}): void {
  const tol = 0.5;
  const travelled = s.moved.filter((m) =>
    !moves.includes(m.key) && (!resizes.includes(m.key) || Math.abs(m.dx) > tol || Math.abs(m.dy) > tol));
  expect(travelled, 'items that moved').toEqual([]);
  expect(s.redrawn, 'items drawn again instead of updated in place').toEqual([]);
  expect(s.appeared.filter((k) => !appears.includes(k)), 'items that appeared').toEqual([]);
  expect(s.vanished.filter((k) => !vanishes.includes(k)), 'items that vanished').toEqual([]);
  if (s.focus.before === null) return;
  const gone = s.vanished.includes(s.focus.before);
  if (gone) expect(focusTo, 'a focused item vanished: name where focus goes with `focusTo`').toBeDefined();
  expect(s.focus.after, gone ? 'focus did not move to the next row' : 'keyboard focus left the item it was on')
    .toBe(focusTo !== undefined ? focusTo : s.focus.before);
}

/** The item under the point the person pressed: where a second press would land. */
export async function itemAt(page: Page, at: { x: number; y: number }, items: string, key: string): Promise<string | null> {
  return page.evaluate(({ x, y, items, key }) => document.elementFromPoint(x, y)?.closest(items)?.getAttribute(key) ?? null,
    { ...at, items, key });
}
