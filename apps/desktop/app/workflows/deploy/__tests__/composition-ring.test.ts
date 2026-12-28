/**
 * CompositionRing — the resting ring around the publish button. jsdom has no
 * layout engine, so these are attribute assertions only. Proportionality of
 * `splitCircle` itself is already covered by ring-geometry.test.ts; the claim
 * here is that CompositionRing renders that split's output faithfully into
 * real `stroke-dasharray` attributes on the arcs it draws.
 */
import { describe, test, expect, beforeEach } from "vitest";
import { CompositionRing, type CompositionCounts } from "../composition-ring";
import { RING_R, RING_CIRCUMFERENCE, HAIRLINE_R, HAIRLINE_STROKE, RING_STROKE } from "../ring-geometry";

function counts(overrides: Partial<CompositionCounts> = {}): CompositionCounts {
  return {
    classified: true,
    added: 0,
    edited: 0,
    deleted: 0,
    restyled: 0,
    flatUpload: 0,
    flatRemove: 0,
    assets: 0,
    removedAssets: 0,
    removedAddresses: 0,
    ...overrides,
  };
}

function dashLength(el: SVGCircleElement): number {
  const raw = el.getAttribute("stroke-dasharray")!;
  return parseFloat(raw.split(/\s+/)[0]!);
}

describe("CompositionRing", () => {
  let button: HTMLElement;
  beforeEach(() => {
    document.body.innerHTML = "";
    button = document.createElement("button");
    button.className = "moss-publish-button";
    document.body.appendChild(button);
  });

  // Test 13
  test("arc lengths are the true percentages", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ added: 3, edited: 1, deleted: 2 }));

    const arcs = button.querySelectorAll<SVGCircleElement>(".moss-composition-ring__arc");
    expect(arcs).toHaveLength(3);

    const added = dashLength(Array.from(arcs).find((a) => a.classList.contains("moss-composition-ring__arc--added"))!);
    const edited = dashLength(Array.from(arcs).find((a) => a.classList.contains("moss-composition-ring__arc--edited"))!);
    const deleted = dashLength(Array.from(arcs).find((a) => a.classList.contains("moss-composition-ring__arc--deleted"))!);

    // 3:1:2 counts should survive as the same ratios in drawn arc length,
    // within the float epsilon splitCircle's gap-reservation math leaves.
    expect(added / edited).toBeCloseTo(3 / 1, 1);
    expect(deleted / edited).toBeCloseTo(2 / 1, 1);
  });

  // Test 14
  test("zero-count verbs produce no arc and no gap reserved for them", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ added: 5, edited: 0, deleted: 2 }));

    const arcs = button.querySelectorAll(".moss-composition-ring__arc");
    expect(arcs).toHaveLength(2);
    expect(button.querySelector(".moss-composition-ring__arc--edited")).toBeNull();
  });

  // Test 15
  test("restyled draws a hairline at r=22.6 stroke 1.2, absent from the dasharray split", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ added: 1, restyled: 412 }));

    const arcs = button.querySelectorAll(".moss-composition-ring__arc");
    // Only the one real verb gets an arc — restyled never enters the split.
    expect(arcs).toHaveLength(1);

    const hairline = button.querySelector<SVGCircleElement>(".moss-composition-ring__hairline");
    expect(hairline).not.toBeNull();
    expect(hairline!.getAttribute("r")).toBe(String(HAIRLINE_R));
    expect(hairline!.getAttribute("stroke-width")).toBe(String(HAIRLINE_STROKE));
    expect(hairline!.getAttribute("stroke-dasharray")).toBeNull();

    const arc = arcs[0] as SVGCircleElement;
    expect(arc.getAttribute("r")).toBe(String(RING_R));
    expect(arc.getAttribute("stroke-width")).toBe(String(RING_STROKE));
  });

  test("restyled alone (no other verb) draws only the hairline", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ restyled: 7 }));

    expect(button.querySelectorAll(".moss-composition-ring__arc")).toHaveLength(0);
    expect(button.querySelector(".moss-composition-ring__hairline")).not.toBeNull();
  });

  // Test 16
  test("all-zero removes the svg", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ added: 2 }));
    expect(button.querySelector(".moss-composition-ring")).not.toBeNull();

    ring.set(counts());
    expect(button.querySelector(".moss-composition-ring")).toBeNull();
    expect(button.querySelector(".moss-composition-ring__caption")).toBeNull();
  });

  test("the resting ring carries no number — counts live in the button's tooltip", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ added: 3, edited: 1, deleted: 2 }));
    expect(button.querySelector(".moss-composition-ring__caption")).toBeNull();
    expect(button.textContent).toBe("");

    // Degraded mode invents no number either.
    ring.set(counts({ classified: false, flatUpload: 47 }));
    expect(button.querySelector(".moss-composition-ring__caption")).toBeNull();
    expect(button.textContent).toBe("");
  });

  test("all-zero degraded (classified false, flatUpload 0) draws nothing", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ classified: false, flatUpload: 0 }));
    expect(button.querySelector(".moss-composition-ring")).toBeNull();
  });

  // Test 17
  test("unclassified draws one closed arc and no hairline", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ classified: false, flatUpload: 47, restyled: 99 }));

    const arcs = button.querySelectorAll<SVGCircleElement>(".moss-composition-ring__arc");
    expect(arcs).toHaveLength(1);
    expect(arcs[0]!.classList.contains("moss-composition-ring__arc--neutral")).toBe(true);
    // A lone arc is the full circle — no verbs invented from a partial record.
    expect(dashLength(arcs[0]!)).toBeCloseTo(RING_CIRCUMFERENCE, 6);
    expect(button.querySelector(".moss-composition-ring__hairline")).toBeNull();
    // Never fabricate verbs from restyled either — degraded mode ignores it.
    expect(button.querySelector(".moss-composition-ring__arc--added")).toBeNull();
  });

  test("clear() removes the ring — used at shipStart before ShipRing takes the circle", () => {
    const ring = new CompositionRing(button);
    ring.set(counts({ added: 1 }));
    expect(button.querySelector(".moss-composition-ring")).not.toBeNull();
    ring.clear();
    expect(button.querySelector(".moss-composition-ring")).toBeNull();
  });

  describe("removed public addresses", () => {
    const arcClasses = () =>
      [...button.querySelectorAll(".moss-composition-ring__arc")].map((a) =>
        [...a.classList].find((c) => c.startsWith("moss-composition-ring__arc--")),
      );

    test("a classified set gains one arc, after the verbs", () => {
      new CompositionRing(button).set(counts({ added: 1, edited: 2, removedAddresses: 3 }));
      expect(arcClasses()).toEqual([
        "moss-composition-ring__arc--added",
        "moss-composition-ring__arc--edited",
        "moss-composition-ring__arc--removed",
      ]);
    });

    test("removals alone draw the ring", () => {
      new CompositionRing(button).set(counts({ removedAddresses: 1 }));
      expect(arcClasses()).toEqual(["moss-composition-ring__arc--removed"]);
    });

    test("an unclassified set draws its neutral arc and the removed arc", () => {
      new CompositionRing(button).set(counts({ classified: false, flatUpload: 3, removedAddresses: 1 }));
      expect(arcClasses()).toEqual([
        "moss-composition-ring__arc--neutral",
        "moss-composition-ring__arc--removed",
      ]);
    });

    test("an unclassified set with only removals draws the removed arc", () => {
      new CompositionRing(button).set(counts({ classified: false, removedAddresses: 2 }));
      expect(arcClasses()).toEqual(["moss-composition-ring__arc--removed"]);
    });

    test("none removed: no removed arc", () => {
      new CompositionRing(button).set(counts({ added: 1 }));
      expect(arcClasses()).toEqual(["moss-composition-ring__arc--added"]);
    });
  });
});
