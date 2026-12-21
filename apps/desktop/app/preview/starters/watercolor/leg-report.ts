/**
 * What a leg actually drew, for the one line it leaves in the app log when it ends. It says whether the wash showed, which the line logged at the start cannot:
 * how many frames the sim drew and when, the position each one drew, the canvas's size and opacity, and how much of the canvas carried pigment once the leg was under way.
 * The frame gaps and positions tell a too-short leg from a stalled clock.
 */

/** The position (as handed to the sim) at which the canvas is read back once. A one-sided leg is clear from 0.5. */
const SAMPLE_AT = 0.3;
const SAMPLE_W = 48;
/** The most frame gaps and positions a line lists; a long run of retargeted legs keeps its first ones. */
const MAX_LISTED = 90;

export interface LegReport {
  /** The sim has just drawn position `p` on `canvas`, in the animation frame stamped `frameMs`. */
  drew(canvas: HTMLCanvasElement, p: number, frameMs: number): void;
  /** The leg's closing line, or null when it drew nothing. */
  line(canvas: HTMLCanvasElement | null): string | null;
}

/** Share of the canvas whose alpha is above 0.1, read back through a small 2D canvas (the sim keeps its drawing buffer). */
function coverage(canvas: HTMLCanvasElement): number | null {
  try {
    const probe = document.createElement("canvas");
    probe.width = SAMPLE_W;
    probe.height = Math.max(1, Math.round((SAMPLE_W * canvas.height) / Math.max(1, canvas.width)));
    const ctx = probe.getContext("2d", { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(canvas, 0, 0, probe.width, probe.height);
    const data = ctx.getImageData(0, 0, probe.width, probe.height).data;
    let covered = 0;
    for (let i = 3; i < data.length; i += 4) if (data[i] > 25) covered++;
    return covered / (data.length / 4);
  } catch {
    return null;
  }
}

const listed = (values: number[], show: (v: number) => string): string =>
  values.slice(0, MAX_LISTED).map(show).join(" ") + (values.length > MAX_LISTED ? " …" : "");

/** `legMs` is the configured length of the run's legs, as the driver read it. */
export function createLegReport(legMs: number): LegReport {
  const mountedAt = performance.now();
  let firstDrawnAt: number | null = null;
  const stamps: number[] = [];
  const positions: number[] = [];
  let pigment: number | null = null;
  return {
    drew(canvas, p, frameMs) {
      firstDrawnAt ??= performance.now();
      stamps.push(frameMs);
      positions.push(p);
      if (pigment === null && p >= SAMPLE_AT) pigment = coverage(canvas);
    },
    line(canvas) {
      if (!stamps.length || !canvas || firstDrawnAt === null) return null;
      const opacity = canvas.isConnected ? getComputedStyle(canvas).opacity : "unmounted";
      const shown = pigment === null ? `not read (ended before p ${SAMPLE_AT})` : `${Math.round(pigment * 100)}% of the canvas at p ${SAMPLE_AT}`;
      const gaps = stamps.slice(1).map((t, i) => t - stamps[i]);
      const span = Math.round(stamps[stamps.length - 1] - stamps[0]);
      const timing = `over ${span} ms of a ${Math.round(legMs)} ms leg, the first ${Math.round(firstDrawnAt - mountedAt)} ms after the canvas mounted; frame gaps (ms) ${listed(gaps, (g) => String(Math.round(g))) || "none"}; p ${listed(positions, (p) => String(+p.toFixed(2)))}`;
      return `${stamps.length} frames drawn ${timing}; canvas ${canvas.width}x${canvas.height} opacity ${opacity}, pigment over ${shown}`;
    },
  };
}
