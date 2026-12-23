/**
 * Prints taken from inside the guest page. The preview bridge (moss-build's `capture/responder.ts`) answers
 * `{type:"moss-capture-request", id}` with `{type:"moss-capture-response", id, ok, width, height, bitmap}`: a
 * clean bitmap of the page's viewport at its current scroll, one pixel per CSS px. It works for a guest
 * that is hidden or behind another, which the native snapshot of the composited frame cannot see; a
 * guest that has not advertised `capture: true` in its `moss-navigation` is never asked.
 */

import { MOBILE_VIEWPORT, designViewport } from "../../shared/starters/grid-layout";
import { debug } from "@symbiosis-lab/moss-ui/ui/log";
import type { PrintCache } from "./watercolor/prints";
import type { Guest } from "./starter-guest";
import { paintPagePrint, requestPageBitmap } from "./page-capture";

/** How long a guest must have been silent before a print is taken of it in the background (its quiet reveal is 250ms plus the poster fade). */
const QUIET_MS = 450;
/** Where a background capture waits when another guest's is still running. */
const BUSY_RETRY_MS = 100;

export interface FrameGeometry {
  frameW: number;
  frameH: number;
  border: number;
  borderColor: string;
  /** The width the guest is laid out at (1600, or 390 in the phone): what its bitmap must be. */
  designW: number;
}

/** The frame's border box and the border drawn around it, or null before the frame exists. */
export function frameGeometry(frame: HTMLElement | null, layout: { frameWidth: number; frameHeight: number } | null, mobile: boolean): FrameGeometry | null {
  if (!frame || !layout) return null;
  const style = getComputedStyle(frame);
  const border = parseFloat(style.borderTopWidth) || 0;
  const innerW = frame.clientWidth || layout.frameWidth - 2 * border;
  const innerH = frame.clientHeight || layout.frameHeight - 2 * border;
  const designW = designViewport(innerW, innerH, mobile ? MOBILE_VIEWPORT.width : undefined).width;
  return { frameW: layout.frameWidth, frameH: layout.frameHeight, border, borderColor: style.borderTopColor, designW };
}

export interface InPagePrintsHost {
  guest(index: number): Guest | undefined;
  cache(): PrintCache;
  key(): string;
  geometry(): FrameGeometry | null;
  /** False where no leg can run, so no print is worth the guest's time. */
  wanted(): boolean;
  /** A print was stored. */
  changed(): void;
}

/**
 * Takes the in-page print of a guest and stores it in the print cache under the current key: on demand
 * for a leg that finds a guest without one, and in the background once a guest has been quiet, so the
 * print is there before the next hover. One request per guest at a time; background ones also one at a
 * time overall.
 */
export class InPagePrints {
  private readonly flights = new Map<number, Promise<HTMLCanvasElement | null>>();
  private readonly timers = new Map<number, ReturnType<typeof setTimeout>>();
  private background = 0;

  constructor(private readonly host: InPagePrintsHost) {}

  /** The guest's in-page print, fresh for the current key, or null (it cannot, or did not, answer in time). */
  take(index: number): Promise<HTMLCanvasElement | null> {
    const guest = this.host.guest(index);
    if (!guest?.capture || !guest.painted || !this.host.wanted()) return Promise.resolve(null);
    const flying = this.flights.get(index);
    if (flying) return flying;
    const flight = this.run(index, guest).finally(() => this.flights.delete(index));
    this.flights.set(index, flight);
    return flight;
  }

  /** Takes the guest's print once it has been quiet for a while; every call restarts the wait. */
  queue(index: number): void {
    clearTimeout(this.timers.get(index));
    this.timers.set(index, setTimeout(() => this.fire(index), QUIET_MS));
  }

  /** Forgets every timer and request: the picker closed or reopened. */
  reset(): void {
    for (const timer of this.timers.values()) clearTimeout(timer);
    this.timers.clear();
    this.flights.clear();
    this.background = 0;
  }

  private fire(index: number): void {
    this.timers.delete(index);
    if (this.host.cache().fresh(index, this.host.key())) return;
    if (this.background > 0) { this.timers.set(index, setTimeout(() => this.fire(index), BUSY_RETRY_MS)); return; }
    this.background++;
    void this.take(index).finally(() => { this.background = Math.max(0, this.background - 1); });
  }

  private async run(index: number, guest: Guest): Promise<HTMLCanvasElement | null> {
    const { host } = this;
    const cache = host.cache();
    const key = host.key();
    const token = cache.begin(index);
    const page = await requestPageBitmap(guest.iframe);
    if (!page.ok) { void debug(`starter in-page capture of guest ${index} failed: ${page.error}`); return null; }
    const geo = host.geometry();
    // Dropped if the picker moved on, the frame's size, theme or device changed, or the page was not laid out at the design width (a resize it has not caught up with).
    if (host.guest(index) !== guest || cache !== host.cache() || key !== host.key() || !geo || Math.abs(page.width - geo.designW) > 1) {
      page.bitmap.close();
      return null;
    }
    const canvas = paintPagePrint(page.bitmap, geo.frameW, geo.frameH, geo.border, geo.borderColor);
    page.bitmap.close();
    cache.adopt(index, key, canvas, "in-page capture", token);
    host.changed();
    return cache.fresh(index, key);
  }
}
