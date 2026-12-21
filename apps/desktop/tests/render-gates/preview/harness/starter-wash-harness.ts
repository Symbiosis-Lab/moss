/**
 * Harness for the starter-wash-pigment render gate: the shipped `StarterFrame`, with its real wash driver,
 * recordings and `@symbiosis-lab/moss-watercolor` engine, in a plain page with the app's own stylesheet.
 * Only the native snapshot is stood in for: it paints the poster of whichever guest is active, which is what the
 * frame shows at rest because each guest page here is that poster.
 *
 * During the measured wash, every animation frame is read back and measured against the two prints, composited over
 * the overlay's own background as the screen shows it. The initial one-sided setup leg is only used to create the
 * incoming print and is not sampled.
 */
import { StarterFrame } from "../../../../app/preview/starters/starter-frame";
import { createStarterStore } from "../../../../app/shared/starters/starter-store";
import type { StarterRow } from "../../../../app/shared/starters/starter-row";
import { cssMs } from "../../../../app/preview/starters/css-time";

const POSTERS = ["/poster/0.jpg", "/poster/1.jpg"];
const SAMPLE_W = 120, SAMPLE_H = 110;

const overlay = document.getElementById("moss-preview-overlay")!;
const ground = () => getComputedStyle(overlay).backgroundColor;
const images = POSTERS.map((src) => { const img = new Image(); img.src = src; return img; });
const screenCanvas = document.createElement("canvas");
screenCanvas.width = SAMPLE_W; screenCanvas.height = SAMPLE_H;
const screenContext = screenCanvas.getContext("2d", { willReadFrequently: true })!;
let blend = new Uint8ClampedArray();
let blendSpread = 0;

/** A print as the snapshot takes it: the poster drawn at the frame's width from the top, over the ground. */
function paint(ctx: CanvasRenderingContext2D, w: number, h: number, index: number): void {
  const img = images[index];
  ctx.fillStyle = ground();
  ctx.fillRect(0, 0, w, h);
  ctx.drawImage(img, 0, 0, w, (w * img.naturalHeight) / img.naturalWidth);
}

function pixels(draw: (ctx: CanvasRenderingContext2D) => void): Uint8ClampedArray {
  const c = document.createElement("canvas");
  c.width = SAMPLE_W; c.height = SAMPLE_H;
  const ctx = c.getContext("2d", { willReadFrequently: true })!;
  draw(ctx);
  return ctx.getImageData(0, 0, SAMPLE_W, SAMPLE_H).data;
}

const meanDiff = (a: Uint8ClampedArray, b: Uint8ClampedArray): number => {
  let sum = 0;
  for (let i = 0; i < a.length; i += 4) sum += Math.abs(a[i] - b[i]) + Math.abs(a[i + 1] - b[i + 1]) + Math.abs(a[i + 2] - b[i + 2]);
  return sum / ((a.length / 4) * 3 * 255);
};

/** Spread of luminance (its standard deviation, 0..255): how much a picture shows, whatever it shows. */
const spread = (d: ArrayLike<number>): number => {
  let sum = 0, sq = 0;
  for (let i = 0; i < d.length; i += 4) { const l = 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]; sum += l; sq += l * l; }
  const n = d.length / 4, mean = sum / n;
  return Math.sqrt(Math.max(0, sq / n - mean * mean));
};

export interface Sample {
  /** Time since the canvas mounted, as a share of the leg. */
  t: number;
  /** Mean colour distance, 0..1, of the screen from the even blend of the two prints (the crossfade's middle). */
  fromBlend: number;
  /** The screen's spread of luminance as a share of the even blend's: near 1 keeps the pages' own contrast, near 0
   *  is a blank sheet. */
  contrast: number;
}

const samples: Sample[] = [];
const snapshotIndices: number[] = [];
let mountedAt = 0;
let legMs = 0;
function sample(): void {
  const now = performance.now(); // not the frame's timestamp: the gate swaps in a fake clock mid-run
  const wash = document.querySelector<HTMLCanvasElement>(".moss-starter-wash-canvas");
  if (!wash) mountedAt = 0;
  else {
    if (!mountedAt) {
      mountedAt = now;
      legMs = cssMs(document.querySelector(".moss-starter-frame"), "--moss-starter-wash-ms", NaN);
    }
    screenContext.fillStyle = ground();
    screenContext.fillRect(0, 0, SAMPLE_W, SAMPLE_H);
    screenContext.drawImage(wash, 0, 0, SAMPLE_W, SAMPLE_H);
    const screen = screenContext.getImageData(0, 0, SAMPLE_W, SAMPLE_H).data;
    samples.push({ t: (now - mountedAt) / legMs, fromBlend: meanDiff(screen, blend), contrast: spread(screen) / blendSpread });
  }
  requestAnimationFrame(sample);
}

const store = createStarterStore();
const rows: StarterRow[] = [0, 1].map((i) => ({ id: `s${i}`, name: `s${i}`, line: "", credit: "", available: true, poster_light: null, poster_dark: null }));
const frame = new StarterFrame({
  store,
  previewUrl: async (id) => `${location.origin}/guest/${id.slice(1)}`,
  previewFailed: () => {},
  raise: () => { overlay.classList.add("visible"); return overlay; },
  clear: () => overlay.replaceChildren(),
  onActiveTitle: () => {},
  snapshotRect: async (rect) => {
    const active = document.querySelector<HTMLElement>(".moss-starter-guest[data-state=active]");
    const index = Number(active?.dataset.starterIndex ?? 0);
    snapshotIndices.push(index);
    const c = document.createElement("canvas");
    c.width = Math.round(rect.w * devicePixelRatio); c.height = Math.round(rect.h * devicePixelRatio);
    paint(c.getContext("2d")!, c.width, c.height, index);
    const blob: Blob = await new Promise((done) => c.toBlob((b) => done(b!), "image/png"));
    return blob.arrayBuffer();
  },
});

(window as unknown as { __harness: unknown }).__harness = {
  samples,
  snapshotIndices: () => snapshotIndices,
  beginMeasurement() { mountedAt = 0; samples.length = 0; requestAnimationFrame(sample); },
  async start(previewed: number) {
    await Promise.all(images.map((img) => img.decode()));
    const a = pixels((ctx) => paint(ctx, SAMPLE_W, SAMPLE_H, 0));
    const b = pixels((ctx) => paint(ctx, SAMPLE_W, SAMPLE_H, 1));
    blend = a.map((v, i) => (v + b[i]) / 2);
    blendSpread = spread(blend);
    frame.show(rows, previewed);
    let rev = 0;
    for (const r of rows) store.apply({ id: r.id, rev: ++rev, state: { kind: "ready" } });
  },
  switchTo: (i: number) => frame.switchTo(i),
  washing: () => document.querySelector(".moss-starter-wash-canvas") !== null,
  /** Resolves once frames come steadily again: the driver records prints in idle frames, and a leg that starts
   *  while a slow (software) GPU is still recording spends its first frame finishing them. */
  quiet: () => new Promise<void>((done) => {
    let last = performance.now(), steady = 0;
    const tick = (now: number) => {
      steady = now - last < 40 ? steady + 1 : 0;
      last = now;
      if (steady >= 20) done(); else requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }),
};
