/** ShipRing — channel-progress ring around the Ship button. */
import { packageDir } from "../../../../../../scripts/asset-aliases.mjs";
import { describe, test, expect, beforeEach, vi } from "vitest";
import fs from "node:fs";
import path from "node:path";
import { RING_DRAIN_MS, ShipRing, announceStep, announceCopy } from "../ship-ring";

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


describe("ShipRing", () => {
  let button: HTMLElement;
  beforeEach(() => {
    document.body.innerHTML = "";
    button = document.createElement("button");
    button.className = "moss-publish-button";
    document.body.appendChild(button);
  });

  test("setSegments mounts the ring inside the button + marks it shipping", () => {
    const ring = new ShipRing(button);
    expect(button.querySelector(".moss-ship-ring")).toBeNull();
    ring.setSegments(2);
    expect(button.querySelector(".moss-ship-ring")).not.toBeNull();
    expect(button.classList.contains("shipping")).toBe(true);
    // Each channel gets its own segment arc element (pending = no outcome class yet).
    const segments = button.querySelectorAll(".moss-ship-ring__segment");
    expect(segments).toHaveLength(2);
  });

  test("the progressbar's label names the step in its turn", () => {
    const ring = new ShipRing(button);
    ring.setSegments(3, ["site", "email", "bluesky"]);
    const bar = () => button.querySelector('[role="progressbar"]')!.getAttribute("aria-label");
    expect(bar()).toMatch(/ · step 1 of 3: Website$/);
    ring.settle("site", "sent");
    ring.settle("email", "skipped");
    expect(bar()).toMatch(/ · step 3 of 3: Bluesky$/);
    ring.settle("bluesky", "sent");
    expect(bar()).not.toMatch(/step/);
  });

  test("steps are spoken once through the toast container's polite region", () => {
    vi.useFakeTimers();
    try {
      const region = document.createElement("div");
      region.id = "moss-toast-container";
      region.setAttribute("aria-live", "polite");
      document.body.appendChild(region);

      announceStep("Site live.");
      // Emptied now, filled a tick later, so the same sentence twice is still spoken.
      expect(region.textContent).toBe("");
      vi.advanceTimersByTime(0);
      expect(region.textContent).toBe("Site live.");

      announceCopy("bluesky", "sent");
      announceCopy("mastodon", "skipped");
      announceCopy("matters", "failed");
      expect(region.textContent).toBe("");
      vi.advanceTimersByTime(0);
      expect(region.textContent).toBe("Posted on Bluesky. Matters didn't take the copy.");
      expect(region.children).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  test("a plugin moss does not ship is announced by its publisher's name, with no missing-string warning", () => {
    vi.useFakeTimers();
    (window as any).mossPublicationManager = { getPluginDisplayName: (id: string) => (id === "bluesky" ? "Bluesky Social" : id) };
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    try {
      const region = document.createElement("div");
      region.id = "moss-toast-container";
      document.body.appendChild(region);
      announceCopy("bluesky", "sent");
      vi.advanceTimersByTime(0);
      expect(region.textContent).toBe("Posted on Bluesky Social.");
      expect(warn.mock.calls.filter((c) => String(c[0]).includes("Missing channel name key"))).toEqual([]);
    } finally {
      delete (window as any).mossPublicationManager;
      warn.mockRestore();
      vi.useRealTimers();
    }
  });

  test("a drain runs after the settled ring has shown, unless a new ship begins first", () => {
    vi.useFakeTimers();
    try {
      const ring = new ShipRing(button);
      const rested: string[] = [];
      ring.setSegments(1, ["site"]);
      ring.afterDrain(() => rested.push("first"));
      vi.advanceTimersByTime(RING_DRAIN_MS);
      expect(rested).toEqual(["first"]);

      ring.afterDrain(() => rested.push("stale"));
      ring.setSegments(2, ["site", "email"]);
      vi.advanceTimersByTime(RING_DRAIN_MS);
      expect(rested).toEqual(["first"]);
    } finally {
      vi.useRealTimers();
    }
  });

  test("settle records outcome per segment and completes correctly", () => {
    const ring = new ShipRing(button);
    ring.setSegments(2, ["site", "email"]);
    ring.settle("site", "sent");
    expect(ring.isComplete()).toBe(false);
    // First segment is now "sent"
    const segments = button.querySelectorAll<SVGCircleElement>(".moss-ship-ring__segment");
    expect(segments[0]!.classList.contains("moss-ship-ring__segment--sent")).toBe(true);
    expect(segments[1]!.classList.contains("moss-ship-ring__segment--sent")).toBe(false);
    ring.settle("email", "sent");
    expect(ring.isComplete()).toBe(true);
    expect(segments[1]!.classList.contains("moss-ship-ring__segment--sent")).toBe(true);
  });

  test("a failed segment gets a red class (not whole-ring)", () => {
    const ring = new ShipRing(button);
    ring.setSegments(1, ["site"]);
    ring.settle("site", "failed");
    const segments = button.querySelectorAll<SVGCircleElement>(".moss-ship-ring__segment");
    expect(segments[0]!.classList.contains("moss-ship-ring__segment--failed")).toBe(true);
    // The old whole-ring --failed class must NOT be used
    expect(button.querySelector(".moss-ship-ring__fill--failed")).toBeNull();
  });

  test("reset removes the ring + clears shipping", () => {
    const ring = new ShipRing(button);
    ring.setSegments(1);
    ring.reset();
    expect(button.querySelector(".moss-ship-ring")).toBeNull();
    expect(button.querySelector(".moss-ship-ring__caption")).toBeNull();
    expect(button.classList.contains("shipping")).toBe(false);
  });

  test("aria progressbar tracks the settled steps; NO visible step counter", () => {
    // The on-screen "0/1"-style counter was removed — the ring itself is the visible progress. The empty span
    // stays purely as the aria instrument.
    const ring = new ShipRing(button);
    ring.setSegments(3, ["site", "email", "bluesky"]);
    const caption = button.querySelector(".moss-ship-ring__caption")!;
    expect(caption.textContent).toBe("");
    expect(caption.getAttribute("role")).toBe("progressbar");
    expect(caption.getAttribute("aria-valuemin")).toBe("0");
    expect(caption.getAttribute("aria-valuemax")).toBe("3");
    expect(caption.getAttribute("aria-valuenow")).toBe("0");
    expect(caption.getAttribute("aria-label")).not.toBeNull();
    // The ring SVG stays decorative — the caption is the accessible instrument.
    expect(button.querySelector(".moss-ship-ring")!.getAttribute("aria-hidden")).toBe("true");

    ring.settle("site", "sent");
    ring.settle("email", "failed");
    expect(caption.textContent).toBe("");
    expect(caption.getAttribute("aria-valuenow")).toBe("2");
    // Re-arming keeps ONE caption element (no stacking across ships).
    ring.setSegments(2);
    expect(button.querySelectorAll(".moss-ship-ring__caption")).toHaveLength(1);
    expect(caption.getAttribute("aria-valuemax")).toBe("2");
    expect(caption.getAttribute("aria-valuenow")).toBe("0");
  });

  // Per-segment outcome color
  test("per-segment outcome: sent/failed/sent → one red segment, two green", () => {
    const ring = new ShipRing(button);
    ring.setSegments(3, ["site", "email", "bluesky"]);
    ring.settle("site", "sent");
    ring.settle("email", "failed");
    ring.settle("bluesky", "sent");

    // Each channel gets its own segment element
    const segments = button.querySelectorAll<SVGCircleElement>(".moss-ship-ring__segment");
    expect(segments).toHaveLength(3);

    const red = Array.from(segments).filter(s =>
      s.classList.contains("moss-ship-ring__segment--failed")
    );
    const green = Array.from(segments).filter(s =>
      s.classList.contains("moss-ship-ring__segment--sent")
    );
    expect(red).toHaveLength(1);
    expect(green).toHaveLength(2);

    // No whole-ring --failed class should be used anymore
    expect(button.querySelector(".moss-ship-ring__fill--failed")).toBeNull();
  });

  // Publish = verified live
  test("unreachable outcome paints the segment amber, not red", () => {
    const ring = new ShipRing(button);
    ring.setSegments(2, ["site", "bluesky"]);
    ring.settle("site", "unreachable");
    ring.settle("bluesky", "skipped");

    const segments = button.querySelectorAll<SVGCircleElement>(".moss-ship-ring__segment");
    expect(segments[0]!.classList.contains("moss-ship-ring__segment--unreachable")).toBe(true);
    // Service state, not a send failure — never the red class.
    expect(segments[0]!.classList.contains("moss-ship-ring__segment--failed")).toBe(false);
    expect(segments[1]!.classList.contains("moss-ship-ring__segment--skipped")).toBe(true);
    expect(ring.isComplete()).toBe(true);
  });

  test("markChecking pulses the NEXT pending segment; its settle clears it", () => {
    const ring = new ShipRing(button);
    ring.setSegments(3, ["email", "site", "bluesky"]);
    ring.settle("email", "sent"); // website (index 1) is next
    ring.markChecking();

    const segments = button.querySelectorAll<SVGCircleElement>(".moss-ship-ring__segment");
    expect(segments[1]!.classList.contains("moss-ship-ring__segment--checking")).toBe(true);
    // Only the next-pending segment pulses — never a settled or later one.
    expect(segments[0]!.classList.contains("moss-ship-ring__segment--checking")).toBe(false);
    expect(segments[2]!.classList.contains("moss-ship-ring__segment--checking")).toBe(false);

    // The verdict that settles the segment ends the checking window.
    ring.settle("site", "sent");
    expect(segments[1]!.classList.contains("moss-ship-ring__segment--checking")).toBe(false);
    expect(segments[1]!.classList.contains("moss-ship-ring__segment--sent")).toBe(true);
    // The pulse must not leak onto the segment that is next-pending NOW.
    expect(segments[2]!.classList.contains("moss-ship-ring__segment--checking")).toBe(false);
  });

  test("a step settles by its key, out of order, and settleRest fills every step still pending", () => {
    const ring = new ShipRing(button);
    ring.setSegments(3, ["site", "email", "bluesky"]);
    ring.markChecking("site");
    ring.settle("email", "skipped"); // Skip email before the site's Live verdict
    const segments = button.querySelectorAll<SVGCircleElement>(".moss-ship-ring__segment");
    expect(segments[1]!.classList.contains("moss-ship-ring__segment--skipped")).toBe(true);
    expect(segments[0]!.classList.contains("moss-ship-ring__segment--checking")).toBe(true);
    ring.settle("site", "sent");
    expect(segments[0]!.classList.contains("moss-ship-ring__segment--sent")).toBe(true);
    expect(ring.isComplete()).toBe(false);
    ring.settleRest("sent");
    expect(segments[2]!.classList.contains("moss-ship-ring__segment--sent")).toBe(true);
    expect(ring.isComplete()).toBe(true);
    // A step settles once: a late second answer changes nothing.
    ring.settle("email", "sent");
    expect(segments[1]!.classList.contains("moss-ship-ring__segment--skipped")).toBe(true);
  });

  test("markChecking then unreachable verdict lands amber and stops the pulse", () => {
    const ring = new ShipRing(button);
    ring.setSegments(1, ["site"]);
    ring.markChecking();
    const seg = button.querySelector<SVGCircleElement>(".moss-ship-ring__segment")!;
    expect(seg.classList.contains("moss-ship-ring__segment--checking")).toBe(true);

    ring.settle("site", "unreachable");
    expect(seg.classList.contains("moss-ship-ring__segment--checking")).toBe(false);
    expect(seg.classList.contains("moss-ship-ring__segment--unreachable")).toBe(true);
  });

  test("per-segment outcome: skipped segment is neither red nor green", () => {
    const ring = new ShipRing(button);
    ring.setSegments(2, ["site", "bluesky"]);
    ring.settle("site", "sent");
    ring.settle("bluesky", "skipped");

    const segments = button.querySelectorAll<SVGCircleElement>(".moss-ship-ring__segment");
    expect(segments).toHaveLength(2);

    const sent = Array.from(segments).filter(s =>
      s.classList.contains("moss-ship-ring__segment--sent")
    );
    const skipped = Array.from(segments).filter(s =>
      s.classList.contains("moss-ship-ring__segment--skipped")
    );
    expect(sent).toHaveLength(1);
    expect(skipped).toHaveLength(1);
  });
});

// Skipped vs pending CSS opacity distinction
// jsdom has no layout engine, so we read the CSS source directly.
describe("ship-ring CSS: skipped (1.0) vs pending (0.4) opacity", () => {
  const styleCss = fs.readFileSync(
    UI + "/style.css",
    "utf-8",
  );

  function extractOpacity(selector: string): string {
    const escaped = selector.replace(/[-/.*+?^$()|[\]{}\\]/g, "\\$&");
    const re = new RegExp(`${escaped}\\s*\\{([^}]*)\\}`);
    const match = styleCss.match(re);
    if (!match) throw new Error(`No CSS rule found for "${selector}"`);
    const body = match[1];
    const opacityMatch = body.match(/opacity\s*:\s*([^;]+)/);
    if (!opacityMatch) throw new Error(`No opacity in "${selector}"`);
    return opacityMatch[1].trim();
  }

  test(".moss-ship-ring__segment (pending) opacity is < 1", () => {
    const opacity = parseFloat(extractOpacity(".moss-ship-ring__segment"));
    expect(opacity).toBeLessThan(1);
  });

  test(".moss-ship-ring__segment--skipped opacity is 1 (reads as 'decided', distinct from pending)", () => {
    const opacity = parseFloat(extractOpacity(".moss-ship-ring__segment--skipped"));
    expect(opacity).toBe(1);
  });

  test("skipped opacity > pending opacity (perceptual distinction holds)", () => {
    const pending = parseFloat(extractOpacity(".moss-ship-ring__segment"));
    const skipped = parseFloat(extractOpacity(".moss-ship-ring__segment--skipped"));
    expect(skipped).toBeGreaterThan(pending);
  });

  // Publish = verified live: amber classes exist in
  // the stylesheet and carry the lamp vocabulary's warning amber, never red.
  test("--unreachable strokes warning amber (service state, not failure red)", () => {
    const re = /\.moss-ship-ring__segment--unreachable\s*\{([^}]*)\}/;
    const body = styleCss.match(re)?.[1];
    expect(body).toBeDefined();
    expect(body).toContain("--moss-warning-amber");
    expect(body).not.toContain("--moss-error");
  });

  test("--checking pulses (animation) with a prefers-reduced-motion fallback", () => {
    const re = /\.moss-ship-ring__segment--checking\s*\{([^}]*)\}/;
    const body = styleCss.match(re)?.[1];
    expect(body).toBeDefined();
    expect(body).toContain("--moss-warning-amber");
    expect(body).toContain("animation");
    expect(styleCss).toContain("@keyframes moss-ship-ring-checking");
    // The reduced-motion guard stills the pulse for that audience.
    const reduced = styleCss.match(
      /@media \(prefers-reduced-motion: reduce\)\s*\{[^{]*\.moss-ship-ring__segment--checking\s*\{([^}]*)\}/,
    )?.[1];
    expect(reduced).toBeDefined();
    expect(reduced).toContain("animation: none");
  });
});
