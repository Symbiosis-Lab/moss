/**
 * ShipRing — a progress ring that ENCIRCLES the Ship button, filling
 * one segment per channel as each ships. It shows *channel* progress, never a
 * recipient count, so it can never read as a send trigger (the in-room
 * `Send → N` is the only irreversible control). Each segment is colored by its
 * own outcome: green (sent), red (failed), muted (skipped). A failed channel
 * does NOT paint the whole ring red — only its own arc notch.
 *
 * The ring is an absolutely-positioned SVG child of the Ship button
 * (`.moss-publish-button`, which has no `overflow:hidden`), so it renders
 * around the button regardless of the button's fixed positioning.
 */

import {
  RING_R as R,
  RING_STROKE,
  RING_CIRCUMFERENCE as CIRCUMFERENCE,
  arcGap,
} from "./ring-geometry";
import { andList, t, channelName } from "@symbiosis-lab/moss-ui/ui/i18n/index";
import { removeToastById, showToast } from "@symbiosis-lab/moss-ui/ui/shared/ui/toast/toast-manager";

const SVG_NS = "http://www.w3.org/2000/svg";

function stepName(key: string): string {
  if (key === "site") return t("publish_receipt.row_website");
  return placeName(key);
}

/** A place's name, as its row says it: the rail holds the published name a plugin moss does not ship needs, having no string. */
export function placeName(id: string): string {
  if (id === "email") return t("publish_receipt.row_newsletter");
  const rail = typeof window === "undefined" ? undefined : window.mossPublicationManager;
  return rail ? rail.getPluginDisplayName(id) : channelName(id, null);
}

let stepLine: HTMLElement | null = null;
let stepWords = "";
let stepFill: ReturnType<typeof setTimeout> | null = null;

/**
 * Say one step in words through the toast container, the one polite live
 * region every window already has, so the ring and the sheet stay silent.
 * The line is emptied first and filled a tick later, so a repeated sentence
 * is still spoken; lines said in the same tick are spoken together.
 */
export function announceStep(text: string): void {
  if (typeof document === "undefined") return;
  const region = document.getElementById("moss-toast-container");
  if (!region) return;
  if (!stepLine?.isConnected) {
    if (stepFill) clearTimeout(stepFill);
    stepFill = null;
    stepWords = "";
    stepLine = document.createElement("span");
    stepLine.className = "visually-hidden";
    region.appendChild(stepLine);
  }
  const line = stepLine;
  stepWords = stepWords ? `${stepWords} ${text}` : text;
  if (stepFill) return;
  line.textContent = "";
  stepFill = setTimeout(() => {
    line.textContent = stepWords;
    stepWords = "";
    stepFill = null;
  }, 0);
}

/** What a network's send did for this post, said once. */
export function announceCopy(channel: string, outcome: SegmentOutcome): void {
  const name = stepName(channel);
  if (outcome === "sent") announceStep(t("publish_run.posted_on", { name }));
  else if (outcome === "failed" || outcome === "unreachable") announceStep(t("publish_run.copy_refused", { name }));
}

/**
 * Per-segment outcome. `"unreachable"` (publish = verified live) is the website channel's amber verdict: the upload
 * succeeded but the site never answered — service state, not a send failure,
 * so it gets the lamp vocabulary's warning amber rather than failure red.
 */
export type SegmentOutcome =
  | "sent"
  | "failed"
  | "skipped"
  | "unreachable"
  | "pending";

/** How long a settled ring stays on screen before the button returns to rest. */
export const RING_DRAIN_MS = 1200;

export class ShipRing {
  private readonly host: HTMLElement;
  private svg: SVGSVGElement | null = null;
  private total = 0;
  private done = 0;
  /** Recorded outcome per segment index (sparse — only filled slots). */
  private outcomes: SegmentOutcome[] = [];
  /** Live segment arc elements, one per channel. */
  private segmentEls: SVGCircleElement[] = [];
  /** The aria progressbar (the SVG stays decorative). Deliberately carries NO
   * visible text: the ring itself is the visible progress. */
  private captionEl: HTMLElement | null = null;
  /**
   * The segment pulsing while its step is checked (the verification window's
   * only ring-level tell), or -1. Set by `markChecking()` when the upload lands;
   * cleared when that segment settles, so the pulse never outlives its verdict.
   */
  private checkingAt = -1;
  /** Each segment's step (`site`, `email`, a channel id), for `settle`; empty when positional. */
  private keys: string[] = [];

  constructor(button: HTMLElement) {
    this.host = button;
  }

  /** Begin a ship of `total` channels (>=1). Resets progress. */
  setSegments(total: number, keys: string[] = []): void {
    if (this.drainTimer) clearTimeout(this.drainTimer);
    this.drainTimer = null;
    this.total = Math.max(1, total);
    this.keys = keys;
    this.done = 0;
    this.checkingAt = -1;
    this.outcomes = new Array(this.total).fill("pending");
    this.ensureRing();
    this.render();
  }

  /** Settle every step still pending, as when the run stops short. */
  settleRest(state: "sent" | "failed" | "skipped" | "unreachable"): void {
    this.outcomes.forEach((o, i) => { if (o === "pending") this.settleAt(i, state); });
  }

  /** Settle one step's segment, in whatever order the steps answer; once only. */
  settle(key: string, state: "sent" | "failed" | "skipped" | "unreachable"): void {
    this.settleAt(this.keys.indexOf(key), state);
  }

  private settleAt(i: number, state: "sent" | "failed" | "skipped" | "unreachable"): void {
    if (i >= 0 && i < this.total && this.outcomes[i] === "pending") {
      this.outcomes[i] = state;
      this.done = this.done + 1;
      if (i === this.checkingAt) this.checkingAt = -1;
    }
    this.render();
  }

  /**
   * Pulse a step's segment while it is checked (a key), or the first pending
   * one, without settling it. Its eventual settle (live → "sent", unreachable
   * → "unreachable") or a reset clears the pulse.
   */
  markChecking(key?: string): void {
    this.checkingAt = key === undefined ? this.outcomes.indexOf("pending") : this.keys.indexOf(key);
    this.render();
  }

  /** Whether every segment has been accounted for. */
  isComplete(): boolean {
    return this.total > 0 && this.done >= this.total;
  }

  private drainTimer: ReturnType<typeof setTimeout> | null = null;

  /** Run `then` once the settled ring has drained, unless a new ship begins first. */
  afterDrain(then: () => void): void {
    this.drainTimer = setTimeout(() => {
      this.drainTimer = null;
      then();
    }, RING_DRAIN_MS);
  }

  /** Remove the ring + return the button to idle. */
  reset(): void {
    this.total = 0;
    this.done = 0;
    this.checkingAt = -1;
    this.keys = [];
    this.outcomes = [];
    this.segmentEls = [];
    this.svg?.remove();
    this.svg = null;
    this.captionEl?.remove();
    this.captionEl = null;
    this.host.classList.remove("shipping");
  }

  private ensureRing(): void {
    if (this.svg) {
      // Remove old segment elements — segment count may have changed.
      for (const el of this.segmentEls) el.remove();
      this.segmentEls = [];
    } else {
      this.host.classList.add("shipping");
      const svg = document.createElementNS(SVG_NS, "svg");
      svg.setAttribute("class", "moss-ship-ring");
      svg.setAttribute("viewBox", "0 0 44 44");
      svg.setAttribute("aria-hidden", "true");

      const track = document.createElementNS(SVG_NS, "circle");
      track.setAttribute("class", "moss-ship-ring__track");
      setCircleGeom(track);

      svg.appendChild(track);
      this.host.appendChild(svg);
      this.svg = svg;

      // Empty span carrying the aria progressbar — the SVG stays decorative
      // (aria-hidden). It renders no visible text (see captionEl docstring).
      const caption = document.createElement("span");
      caption.className = "moss-ship-ring__caption";
      caption.setAttribute("role", "progressbar");
      caption.setAttribute("aria-valuemin", "0");
      caption.setAttribute("aria-label", t("changeset.publishing"));
      this.host.appendChild(caption);
      this.captionEl = caption;
    }

    // Create one arc element per channel.
    //
    // A single-channel ship is a CLOSED ring: with no neighbour there is
    // nothing to clear, and notching a lone segment just looks like damage.
    // Beyond one, each arc gives back the round caps' overhang (arcGap) so the
    // legs are actually separable — at the old flat 1.5 they rendered touching,
    // which defeated the point of segmenting by channel at all.
    const n = this.total;
    const segArc =
      n === 1 ? CIRCUMFERENCE : Math.max(0.01, CIRCUMFERENCE / n - arcGap());
    const gap = CIRCUMFERENCE - segArc; // dasharray = [arc, rest]

    for (let i = 0; i < n; i++) {
      const seg = document.createElementNS(SVG_NS, "circle");
      seg.setAttribute("class", "moss-ship-ring__segment");
      seg.setAttribute("cx", "22");
      seg.setAttribute("cy", "22");
      seg.setAttribute("r", String(R));
      seg.setAttribute("fill", "none");
      seg.setAttribute("stroke-width", String(RING_STROKE));
      // Position the arc: start at 12 o'clock (-90°) plus the segment's offset.
      const angleDeg = -90 + (360 * i) / n;
      seg.setAttribute("transform", `rotate(${angleDeg} 22 22)`);
      // Draw the arc (segArc), then a gap for the rest of the circle.
      seg.setAttribute("stroke-dasharray", `${segArc} ${gap}`);
      seg.setAttribute("stroke-dashoffset", "0");
      // Round caps on every arc. arcGap() already pays for their overhang,
      // so this softens the ends without closing the gap.
      seg.setAttribute("stroke-linecap", "round");
      this.svg!.appendChild(seg);
      this.segmentEls.push(seg);
    }
  }

  private render(): void {
    if (this.captionEl) {
      // aria values only — no textContent; screen readers announce progress
      // from the aria values.
      this.captionEl.setAttribute("aria-valuemax", String(this.total));
      this.captionEl.setAttribute("aria-valuenow", String(this.done));
      const current = this.outcomes.indexOf("pending");
      const key = this.keys[current];
      const label = t("changeset.publishing");
      this.captionEl.setAttribute("aria-label", key === undefined ? label : `${label} · step ${current + 1} of ${this.total}: ${stepName(key)}`);
    }
    if (this.segmentEls.length === 0) return;
    for (let i = 0; i < this.total; i++) {
      const el = this.segmentEls[i];
      if (!el) continue;
      const outcome = this.outcomes[i] ?? "pending";
      // Remove all outcome classes then apply the current one.
      el.classList.remove(
        "moss-ship-ring__segment--sent",
        "moss-ship-ring__segment--failed",
        "moss-ship-ring__segment--skipped",
        "moss-ship-ring__segment--unreachable",
        "moss-ship-ring__segment--checking",
      );
      if (outcome !== "pending") {
        el.classList.add(`moss-ship-ring__segment--${outcome}`);
      } else if (i === this.checkingAt) {
        // The verification window: the next-pending (website) segment pulses
        // amber while the liveness check runs.
        el.classList.add("moss-ship-ring__segment--checking");
      }
    }
  }
}

function setCircleGeom(c: SVGCircleElement): void {
  c.setAttribute("cx", "22");
  c.setAttribute("cy", "22");
  c.setAttribute("r", String(R));
  c.setAttribute("fill", "none");
  c.setAttribute("stroke-width", String(RING_STROKE));
  // Start the fill at 12 o'clock.
  c.setAttribute("transform", "rotate(-90 22 22)");
}

const LEFT_NOTICE = "publish-run-left";

let leftNotices = 0;

/** The notice is about a run: it goes with its press, and when another run or folder takes over. One that still fades out does nothing. */
export function dropLeftNotice(): void {
  leftNotices++;
  removeToastById(LEFT_NOTICE);
}

/** After a stop: the places left, by name, and a way on. It goes by itself, but not while `reading`: a click meant for it would close the sheet. */
export function noticeLeft(places: Array<[string, string]>, again: () => void, reading: () => boolean): void {
  if (places.length === 0) return;
  const names = andList(places.map(([, name]) => name));
  const mine = ++leftNotices;
  showToast(
    { what: t(places.length === 1 ? "publish_run.left_one" : "publish_run.left", { name: names, names }), severity: "ShippedDegraded" },
    { id: LEFT_NOTICE, persistent: true, actions: [{ label: t("publish_run.continue"), onClick: () => { if (mine === leftNotices) { dropLeftNotice(); again(); } } }] },
  );
  const leave = () => setTimeout(() => {
    if (mine === leftNotices) reading() ? leave() : dropLeftNotice();
  }, 7000);
  leave();
}
