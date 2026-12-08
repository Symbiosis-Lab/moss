/**
 * Print storage. A print is a native
 * snapshot of a guest at rest, and the wash only ever runs between two EXACT
 * prints: the outgoing guest's, captured at its current rest state, and the
 * incoming guest's last-seen capture. Anything else (a poster, a capture
 * that predates a navigation or scroll) would shift the page at one end of
 * the dissolve, so there is no such thing as a substitute print here — a
 * guest without a fresh exact print simply has none, and the switch
 * crossfades.
 */

export interface CoverFitRect {
  sx: number;
  sy: number;
  sWidth: number;
  sHeight: number;
}

/**
 * `object-fit: cover; object-position: top` as source-rect math: the
 * returned rect, drawn into a `destW x destH` box, covers it with no gaps,
 * cropping the sides evenly and the bottom only (never the top) — matching
 * `.moss-starter-guest__poster`'s own CSS (style.css) so a print reads as
 * the same framing the poster/guest already show.
 */
export function coverFitRect(destW: number, destH: number, srcW: number, srcH: number): CoverFitRect {
  if (srcW <= 0 || srcH <= 0 || destW <= 0 || destH <= 0) return { sx: 0, sy: 0, sWidth: srcW, sHeight: srcH };
  const scale = Math.max(destW / srcW, destH / srcH);
  return {
    sx: Math.max(0, (srcW - destW / scale) / 2),
    sy: 0,
    sWidth: Math.min(srcW, destW / scale),
    sHeight: Math.min(srcH, destH / scale),
  };
}

function drawCoverFit(canvas: HTMLCanvasElement, src: CanvasImageSource, srcW: number, srcH: number): void {
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const { sx, sy, sWidth, sHeight } = coverFitRect(canvas.width, canvas.height, srcW, srcH);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  ctx.drawImage(src, sx, sy, sWidth, sHeight, 0, 0, canvas.width, canvas.height);
}

/** What a print canvas was drawn from, for the log line of a failed wash. */
const printSources = new WeakMap<HTMLCanvasElement, string>();

function sourceKind(src: CanvasImageSource): string {
  if (typeof HTMLImageElement !== "undefined" && src instanceof HTMLImageElement) return "poster image";
  if (typeof ImageBitmap !== "undefined" && src instanceof ImageBitmap) return "native snapshot";
  return "canvas";
}

/** One print as the app log should name it: where it came from, its size, and whether the canvas is tainted
 *  (a tainted canvas is what makes WebGL's texImage2D throw a SecurityError). */
export function describePrint(canvas: HTMLCanvasElement): string {
  let tainted: string;
  try {
    canvas.getContext("2d")?.getImageData(0, 0, 1, 1);
    tainted = "clean";
  } catch (e) {
    tainted = (e as { name?: string } | null)?.name ?? "unreadable"; // a DOMException is not always an Error
  }
  return `${printSources.get(canvas) ?? "unknown"} ${canvas.width}x${canvas.height} (${tainted})`;
}

interface CacheEntry {
  key: string;
  canvas: HTMLCanvasElement;
  /** The guest's change count when the capture that made this print STARTED. */
  seq: number;
}

/**
 * One print per guest index, valid for one `key` — the frame's size, theme
 * and device mode joined into a string by the caller. A print drawn under a
 * different key is wrong pixels (another size, palette or layout), so a
 * lookup simply misses and invalidation on resize / theme flip / device
 * toggle needs no event of its own: the key changes and the old entries stop
 * matching. Every `set` mints a NEW canvas, so a changed print is always a
 * changed object — that identity is what `recordings.ts` compares to know a
 * recorded dispersion is stale.
 *
 * Freshness: `invalidate(index)` records that the guest's pixels may have
 * changed (it navigated, it scrolled). A print is fresh only while no change
 * has been recorded since the capture that produced it STARTED — `begin`
 * hands the capture its start count and `set` stores it with the print — so
 * a capture that was already in flight when the change happened lands stale,
 * and only a capture that started after the change clears it.
 */
export class PrintCache {
  private readonly entries = new Map<number, CacheEntry>();
  private readonly changes = new Map<number, number>();

  /** Records that `guestIndex`'s on-screen pixels may no longer match its stored print. */
  invalidate(guestIndex: number): void {
    this.changes.set(guestIndex, (this.changes.get(guestIndex) ?? 0) + 1);
  }

  /** The token a capture of `guestIndex` carries from the moment it starts to its `set`. */
  begin(guestIndex: number): number {
    return this.changes.get(guestIndex) ?? 0;
  }

  /** The exact print for `guestIndex` under `key`, or null — missing, drawn under another key, or stale. */
  fresh(guestIndex: number, key: string): HTMLCanvasElement | null {
    const e = this.entries.get(guestIndex);
    return e && e.key === key && e.seq === (this.changes.get(guestIndex) ?? 0) ? e.canvas : null;
  }

  /** Paints `src` into a fresh `frameW x frameH` canvas, stores it under `key` as the capture `begin()` issued `token` for, and returns it. */
  set(guestIndex: number, key: string, frameW: number, frameH: number, src: CanvasImageSource, srcW: number, srcH: number, token: number): HTMLCanvasElement {
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(frameW));
    canvas.height = Math.max(1, Math.round(frameH));
    drawCoverFit(canvas, src, srcW, srcH);
    printSources.set(canvas, sourceKind(src));
    this.entries.set(guestIndex, { key, canvas, seq: token });
    return canvas;
  }

  /** Stores an already-painted `frameW x frameH` canvas (the in-page capture, which places the page itself) as the print `begin()` issued `token` for. `source` is what the log names it. */
  adopt(guestIndex: number, key: string, canvas: HTMLCanvasElement, source: string, token: number): HTMLCanvasElement {
    printSources.set(canvas, source);
    this.entries.set(guestIndex, { key, canvas, seq: token });
    return canvas;
  }
}
