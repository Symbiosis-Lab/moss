import { describe, test, expect, beforeEach, afterEach, vi } from 'vitest';

import { caught, dry, outline, WET } from '../breathing-drop';

import { countDownSignIn } from '../signin-countdown';

const host = { reached: true, calls: [] as [string, ...unknown[]][] };
const signIn = (panel: number) => countDownSignIn({
  drop: async (look) => { host.calls.push(['drop', panel, look]); return host.reached; },
  close: async () => { host.calls.push(['close', panel]); },
});

const FRAME = 16;

/** Every path the canvas draws, as its points, and the drop's (the ones filled). */
let paths: number[][][] = [];
let drops: number[][][] = [];
let reduce = false;
/** The panel page's drop, whose shadow root the page cannot see but the test can. */
let shadow: ShadowRoot | null = null;

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance', 'setTimeout'] });
  host.calls = [];
  host.reached = true;
  paths = [];
  drops = [];
  reduce = false;
  shadow = null;
  vi.stubGlobal('matchMedia', (q: string) => ({ matches: q.includes('reduce') && reduce }));
  const attach = Element.prototype.attachShadow;
  vi.spyOn(Element.prototype, 'attachShadow').mockImplementation(function (this: Element, init) {
    shadow = attach.call(this, init);
    return shadow;
  });
  const record = (x: number, y: number) => paths.at(-1)!.push([x, y]);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(() => ({
    clearRect() {}, beginPath() { paths.push([]); }, moveTo: record, lineTo: record, closePath() {},
    createRadialGradient: () => ({ addColorStop() {} }), fill() { drops.push(paths.at(-1)!); }, stroke() {},
    fillRect() {}, getImageData: () => ({ data: new Uint8ClampedArray([20, 20, 20, 255]) }),
  }) as unknown as CanvasRenderingContext2D);
});

afterEach(() => {
  document.querySelector('moss-panel-drop')?.remove();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const run = (ms: number) => vi.advanceTimersByTime(ms);

describe('the countdown after a sign-in', () => {
  test('asks the host to draw the drop over the page in the person\'s words, the seconds left to fill', async () => {
    await signIn(7);
    expect(host.calls[0]).toEqual(['drop', 7, { words: 'Signed in · closing in {n}', said: 'Signed in. Closing in 3 seconds.' }]);
  });

  test('closes the panel it counted down over once the host reaches the dot', async () => {
    await signIn(7);
    expect(host.calls.map(([what, panel]) => [what, panel])).toEqual([['drop', 7], ['close', 7]]);
  });

  test('closes nothing when another page replaced it before the dot', async () => {
    host.reached = false;
    await signIn(7);
    expect(host.calls.map(([what]) => what)).toEqual(['drop']);
  });
});

/** Run the script the host evaluates in the panel page, as `transition.rs` wraps it. */
async function drawOverPage(options: Record<string, unknown>) {
  vi.resetModules();
  (globalThis as { __mossDrop?: unknown }).__mossDrop = { ms: 2700, from: 0, ...options };
  await import('../panel-drop-page');
}
const words = () => shadow?.querySelector('[role="timer"]')?.textContent;

describe('the drop over the panel page', () => {
  test('lies over the page, which stays in view, and counts 3, 2, 1 to the dot', async () => {
    document.body.innerHTML = '<main>Welcome back</main>';
    await drawOverPage({ words: 'Signed in · closing in {n}' });
    const cover = document.querySelector('moss-panel-drop') as HTMLElement;
    expect(cover.style.position).toBe('fixed');
    expect(document.querySelector('main')?.textContent, 'the page is not replaced').toBe('Welcome back');
    expect(shadow?.firstElementChild?.getAttribute('style'), 'no backdrop covers the page').not.toMatch(/(^|;)\s*background:/);
    const seen: string[] = [];
    for (let at = 0; at < 2700; at += FRAME) {
      run(FRAME);
      const w = words()!;
      if (seen.at(-1) !== w) seen.push(w);
    }
    expect(seen).toEqual([3, 2, 1].map((n) => `Signed in · closing in ${n}`));
    run(2000);
    expect(document.querySelector('moss-panel-drop'), 'the dot stays until the page goes').not.toBeNull();
    document.body.innerHTML = '';
  });

  test('a page that committed during the drop resumes it where it had dried to', async () => {
    await drawOverPage({ words: 'closing in {n}', from: 1500 });
    run(FRAME);
    expect(words()).toBe('closing in 2');
    run(800);
    expect(words()).toBe('closing in 1');
  });

  test('counts from when it was asked for, even when the first frame comes late', async () => {
    const raf = globalThis.requestAnimationFrame;
    const late: FrameRequestCallback[] = [];
    globalThis.requestAnimationFrame = (cb) => late.push(cb);
    await drawOverPage({ words: 'closing in {n}' });
    run(1100);
    globalThis.requestAnimationFrame = raf;
    late.forEach((cb) => cb(performance.now()));
    expect(words()).toBe('closing in 2');
  });

  test('takes the keyboard from the page it covers', async () => {
    document.body.innerHTML = '<button>Continue</button>';
    document.querySelector('button')!.focus();
    await drawOverPage({});
    expect(document.activeElement).toBe(document.body);
    document.body.innerHTML = '';
  });

  test('has nothing to press', async () => {
    await drawOverPage({});
    expect(shadow?.querySelector('button')).toBeNull();
  });

  test('a second drop on the same page replaces the first', async () => {
    await drawOverPage({});
    await drawOverPage({});
    expect(document.querySelectorAll('moss-panel-drop')).toHaveLength(1);
  });

  test('with reduced motion the drop holds one shape and takes three sizes', async () => {
    reduce = true;
    await drawOverPage({});
    for (let at = 0; at < 2680; at += FRAME) run(FRAME);
    const radii = new Set(drops.map((p) => Math.hypot(p[0][0] - 88, p[0][1] - 88).toFixed(2)));
    expect(radii.size).toBe(3);
    const shape = (p: number[][]) => p.map(([x, y]) => Math.atan2(y - 88, x - 88).toFixed(3)).join();
    expect(new Set(drops.map(shape)).size).toBe(1);
  });

  test('says once that the sign-in worked, then no ticks', async () => {
    await drawOverPage({ words: 'Signed in · closing in {n}', said: 'Signed in. Closing in 3 seconds.' });
    run(FRAME);
    const said = shadow!.querySelector('[role="status"]')!;
    expect(said.textContent).toBe('Signed in. Closing in 3 seconds.');
    run(2000);
    expect(said.textContent).toBe('Signed in. Closing in 3 seconds.');
  });
});

describe('the drop', () => {
  /** How far the outline is from its nearest mirror image, against every axis through a point or between two. */
  const asymmetry = (p: [number, number][]) => {
    const n = p.length;
    return Math.min(...Array.from({ length: n }, (_, k) => Math.max(...p.map(([x, y], i) => {
      const [mx, my] = p[(k - i + n) % n];
      return Math.abs(Math.hypot(x, y) - Math.hypot(mx, my));
    }))));
  };

  test('is never mirror-symmetric, and the held shape is plainly irregular', () => {
    for (let t = 0; t < 3.2; t += 0.04) expect(asymmetry(outline(t)), `t=${t}`).toBeGreaterThan(0.002);
    expect(asymmetry(outline(0, { still: true }))).toBeGreaterThan(0.02);
  });

  test('held, it keeps one shape whatever the time', () => {
    expect(outline(2.5, { still: true })).toEqual(outline(0, { still: true }));
  });

  test('moves less than 2% of its radius from one frame to the next', () => {
    for (let t = 0; t < 3; t += 1 / 60) {
      const [a, b] = [outline(t), outline(t + 1 / 60)];
      const most = Math.max(...a.map(([x, y], i) => Math.hypot(x - b[i][0], y - b[i][1])));
      expect(most).toBeLessThan(0.02);
    }
  });

  test('starts as the wet drop the editor shows', () => {
    expect(dry(0, 2.7)).toMatchObject({ r: 1, breath: 1, ring: 0 });
    dry(0, 2.7).ink.forEach((a, i) => expect(a).toBeCloseTo(WET.ink[i], 9));
  });

  test('holds its edge while it thins, the middle lightening and the rim darkening', () => {
    const held = dry(0.24, 2.7);
    expect(held.r).toBe(1);
    expect(held.ink[0]).toBeLessThan(WET.ink[0]);
    expect(held.ink[2]).toBeGreaterThan(WET.ink[2]);
  });

  test('then recedes to a nearly opaque dot a tenth as wide, its ring gone', () => {
    const end = dry(1, 2.7);
    expect(end.r).toBeCloseTo(0.1, 9);
    expect(end.ink[0]).toBeGreaterThan(0.95);
    expect(end.ring).toBe(0);
  });

  test('never jumps: the edge and the ink move a little each frame', () => {
    const frames = Array.from({ length: 2700 / FRAME + 1 }, (_, i) => dry(Math.min(1, (i * FRAME) / 2700), 2.7));
    for (let i = 1; i < frames.length; i++) {
      const [a, b] = [frames[i - 1], frames[i]];
      expect(a.r - b.r, `frame ${i}`).toBeGreaterThanOrEqual(0);
      expect(a.r - b.r, `frame ${i}`).toBeLessThan(0.05);
      for (const k of [0, 1, 2]) expect(Math.abs(a.ink[k] - b.ink[k]), `frame ${i}`).toBeLessThan(0.1);
    }
  });

  test('catches on the surface as it recedes, and lets go before the dot', () => {
    expect(caught(1.5, 0.6)).toBeGreaterThan(0.03);
    expect(caught(1.5, 0.64)).toBeLessThan(1e-6);
    for (let th = 0; th < 6.3; th += 0.1) expect(caught(th, 0.1)).toBe(0);
  });
});
