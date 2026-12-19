/**
 * The breathing drop: an ink drop held by surface tension, cut through its
 * middle, so the 2D section of the pigment sphere. Each mode is a Legendre
 * shape P_l about its own axis (a degree-l spherical harmonic), so the sum
 * stays within the drop's own modes (Rayleigh 1879; Lamb, Hydrodynamics §275).
 * Mode l rings at omega2 * sqrt(l(l-1)(l+2)/8). Modes about tilted axes break
 * the mirror symmetry an egg and a pear alone would keep. Drawn by the sign-in
 * countdown and by the editor while it closes.
 */

type Vec3 = [number, number, number];

const P: ((z: number) => number)[] = [
  () => 1,
  (z) => z,
  (z) => 0.5 * (3 * z * z - 1),
  (z) => 0.5 * (5 * z * z * z - 3 * z),
  (z) => (35 * z ** 4 - 30 * z * z + 3) / 8,
  (z) => (63 * z ** 5 - 70 * z ** 3 + 15 * z) / 8,
];

const ratio = (l: number) => Math.sqrt((l * (l - 1) * (l + 2)) / 8);

const unit = ([x, y, z]: Vec3): Vec3 => {
  const n = Math.hypot(x, y, z);
  return [x / n, y / n, z / n];
};

const MODES = [
  { l: 2, axis: [0, 0, 1], amp: 0.07, phase: 0 },
  { l: 3, axis: [0, 0, 1], amp: 0.05, phase: 0.7 },
  { l: 2, axis: [0.8, 0.3, 0.5], amp: 0.045, phase: 2.1 },
  { l: 3, axis: [-0.4, 0.9, 0.2], amp: 0.035, phase: 4.0 },
  { l: 4, axis: [0.5, -0.6, 0.6], amp: 0.022, phase: 1.3 },
  { l: 5, axis: [-0.7, -0.2, 0.7], amp: 0.014, phase: 5.2 },
].map((m) => ({ ...m, axis: unit(m.axis as Vec3) }));

/**
 * The outline at time `t` (seconds) as `n` points around a unit drop. The
 * cutting plane turns slowly, as the sphere does; `still` holds one shape and
 * `amp` scales the breathing.
 */
export function outline(t: number, { n = 96, still = false, amp = 1 } = {}): [number, number][] {
  const omega2 = 2.4;
  const a = still ? 0 : 0.35 * t, c = Math.cos(a), s = Math.sin(a);
  // The plane: screen x and y, turned about an axis tilted 20° from y.
  const e1: Vec3 = [c, 0.342 * s, -0.94 * s];
  const e2: Vec3 = [0, 0.94, 0.342];
  const pts: [number, number][] = [];
  for (let i = 0; i < n; i++) {
    const th = (i / n) * Math.PI * 2, ct = Math.cos(th), st = Math.sin(th);
    const d = [0, 1, 2].map((k) => ct * e1[k] + st * e2[k]);
    let r = 1;
    for (const m of MODES) {
      const z = d[0] * m.axis[0] + d[1] * m.axis[1] + d[2] * m.axis[2];
      const swing = still ? Math.sin(m.phase + 1) : Math.sin(omega2 * ratio(m.l) * t + m.phase);
      r += amp * m.amp * swing * P[m.l](z);
    }
    pts.push([r * ct, r * st]);
  }
  return pts;
}

/**
 * The drop at one moment: its edge radius against the start, the ink's
 * opacity at the centre, three quarters out and at the rim, how much it
 * breathes, and the faint ring where the edge first stood (opacity, and the
 * time whose outline it keeps).
 */
export interface Look {
  r: number;
  ink: [number, number, number];
  breath: number;
  ring: number;
  ringAt: number;
}

/** A wet drop that never dries: the editor's. */
export const WET: Look = { r: 1, ink: [0.3, 0.42, 0.62], breath: 1, ring: 0, ringAt: 0 };

/** The share of the countdown the edge holds, while the ink thins and gathers at the rim. */
const HOLD = 0.25;
/** Ink depth (Beer–Lambert, opacity = 1 − e^−depth) at the end of the hold. */
const HELD = [0.18, 0.3, 0.8].map((a) => -Math.log(1 - a));
const alpha = (depth: number) => 1 - Math.exp(-depth);

/**
 * The drop drying on a smooth surface, `u` ∈ [0, 1] of the way to a dot a
 * tenth as wide, over `seconds`. First its edge is pinned: the drop thins, so
 * the middle lightens, and the flow to the pinned edge darkens the rim
 * (Deegan et al. 1997). Then the edge lets go and recedes with the area
 * falling at a steady rate, as a drop evaporating at a fixed angle does; the
 * same ink in less area darkens it to a nearly opaque dot, and the ring it
 * left fades out by the end.
 */
export function dry(u: number, seconds: number, dot = 0.1): Look {
  const ringAt = HOLD * seconds;
  if (u < HOLD) {
    const s = u / HOLD;
    const ink = WET.ink.map((a, i) => alpha((1 - s) * -Math.log(1 - a) + s * HELD[i])) as Look['ink'];
    return { r: 1, ink, breath: 1 - 0.5 * s, ring: 0, ringAt };
  }
  const s = Math.min(1, (u - HOLD) / (1 - HOLD));
  const r = Math.sqrt(dot * dot + (1 - dot * dot) * (1 - s));
  const ink = HELD.map((d) => alpha(d / (r * r))) as Look['ink'];
  return { r, ink, breath: 0.5, ring: 0.14 * (1 - s) ** 2, ringAt };
}

/** Where the receding edge catches on the surface: the angle, and the radius it catches at. */
const PINS = [[0.4, 0.82], [1.5, 0.64], [2.4, 0.9], [3.3, 0.5], [4.3, 0.74], [5.3, 0.38]];
const SLIP = 0.07;
const smooth = (x: number) => (x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x));

/**
 * How far past the receding edge the drop still reaches at angle `th` when
 * its edge is at `r`: held at each pin until it has fallen SLIP behind, then
 * let go smoothly.
 */
export function caught(th: number, r: number): number {
  let out = 0;
  for (const [a, at] of PINS) {
    const lag = at - r;
    if (lag <= 0) continue;
    const d = Math.atan2(Math.sin(th - a), Math.cos(th - a)) / 0.32;
    out += lag * (1 - smooth(lag / SLIP - 1)) * Math.exp(-d * d);
  }
  return out;
}

export const reduced = (): boolean => matchMedia('(prefers-reduced-motion: reduce)').matches;

/**
 * The drop as `look` has it, `t` seconds into its breathing, in one gray ink
 * in the text colour.
 */
function draw(canvas: HTMLCanvasElement, ink: string, look: Look, t: number, still: boolean): void {
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const w = canvas.width, c = w / 2, R = w * 0.46;
  const trace = (pts: [number, number][], r: number) => {
    ctx.beginPath();
    pts.forEach(([x, y], i) => {
      const k = r < 1 ? 1 + caught(Math.atan2(y, x), r) / (r * Math.hypot(x, y)) : 1;
      const [px, py] = [c + x * r * k * R, c + y * r * k * R];
      if (i) ctx.lineTo(px, py);
      else ctx.moveTo(px, py);
    });
    ctx.closePath();
  };
  ctx.clearRect(0, 0, w, w);
  ctx.lineWidth = 2.5;
  if (look.ring > 0) {
    trace(outline(look.ringAt, { still, amp: 0.5 }), 1);
    ctx.strokeStyle = `rgba(${ink},${look.ring})`;
    ctx.stroke();
  }
  trace(outline(t, { still, amp: look.breath }), look.r);
  const g = ctx.createRadialGradient(c, c, 0, c, c, R * look.r * 1.08);
  look.ink.forEach((a, i) => g.addColorStop([0, 0.75, 1][i], `rgba(${ink},${a})`));
  ctx.fillStyle = g;
  ctx.fill();
  ctx.strokeStyle = `rgba(${ink},0.35)`;
  ctx.stroke();
}

/** `color` as "r,g,b" in sRGB, whatever space the stylesheet wrote it in. */
export function srgb(color: string): string {
  const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  if (!ctx) return '0,0,0';
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, 1, 1);
  return Array.from(ctx.getImageData(0, 0, 1, 1).data.slice(0, 3)).join(',');
}

/** A drop's canvas, 176 CSS px at the screen's pixel density; the stylesheet sizes it. */
export function dropCanvas(className: string): HTMLCanvasElement {
  const canvas = document.createElement('canvas');
  canvas.className = className;
  canvas.width = canvas.height = 176 * Math.max(1, Math.round(devicePixelRatio || 1));
  canvas.setAttribute('aria-hidden', 'true');
  return canvas;
}

/**
 * Breathe the drop on `canvas`, in the colour `inkOf` has, until stopped.
 * `lookAt(ms)` gives how it looks `ms` after the start. The
 * first shape is drawn at once, before the next frame. Reduced motion holds
 * one shape, and a `steady` drop, whose look never changes, then needs no
 * frames at all.
 */
export function breathe(
  canvas: HTMLCanvasElement,
  inkOf: Element,
  lookAt: (ms: number) => Look,
  { steady = false } = {},
): () => void {
  const ink = srgb(getComputedStyle(inkOf).color);
  const still = reduced();
  let frame = 0, stopped = false;
  const stop = () => { stopped = true; cancelAnimationFrame(frame); };
  const paint = (ms: number) => draw(canvas, ink, lookAt(ms), ms / 1000, still);
  paint(0);
  if (still && steady) return stop;
  let start: number | null = null;
  const step = (now: number) => {
    if (stopped) return;
    start ??= now;
    paint(now - start);
    // A look can end the drop (the countdown closing its page).
    if (!stopped) frame = requestAnimationFrame(step);
  };
  frame = requestAnimationFrame(step);
  return stop;
}
