/**
 * CompositionRing — the RESTING ring around the publish button: what will
 * change if you publish right now, drawn BEFORE any publish starts. It shares
 * the ShipRing's circle (see `ring-geometry.ts`'s header) time-multiplexed —
 * `clear()` is called at shipStart so the two never coexist on the button.
 *
 * `restyled` is drawn OUTSIDE the proportional split, at the hairline orbit.
 * Folding it into the split would let it dominate the ring at the common
 * ratio (412 restyled : 1 real edit) and bury the one change the author
 * actually made.
 */

import {
  RING_R,
  RING_STROKE,
  RING_CIRCUMFERENCE,
  HAIRLINE_R,
  HAIRLINE_STROKE,
  splitCircle,
} from "./ring-geometry";

const SVG_NS = "http://www.w3.org/2000/svg";

export interface CompositionCounts {
  classified: boolean;
  added: number;
  edited: number;
  deleted: number;
  restyled: number;
  flatUpload: number;
  /**
   * Degraded mode only: the server's own remove count. Not drawn — the ring
   * shows a single neutral arc when unclassified — but the tooltip must name
   * it, or a publish that deletes pages reports only its uploads.
   */
  flatRemove: number;
  /**
   * Classified mode: new or changed outputs with no page behind them (a
   * published setting, a replaced picture, the feed). Not drawn, like
   * `removedAssets`, but a publish whose only effect is one is not empty.
   */
  assets: number;
  /**
   * Classified mode: outputs that vanished with no page behind them (a dropped
   * image variant, an orphaned OG card). Not drawn — assets never enter the
   * verb split, or 1,847 of them would bury the one real edit — but a publish
   * whose ONLY effect is removals must not report itself as empty.
   */
  removedAssets: number;
  /**
   * Pages the author wrote that the last publish served and
   * this build will not, minus those a page verb already counts
   * (`uncountedRemovals`). Drawn as
   * one arc, in every shape, and named in the tooltip in every shape.
   */
  removedAddresses: number;
}

/** Split order — mirrors the tooltip line in change-set-summary.ts. */
const VERBS = ["added", "edited", "deleted", "removed"] as const;

/**
 * No number is drawn beside this ring. The ring answers "is there anything to publish, and roughly
 * what kind" at a glance, and a digit floating in the corner of the window
 * asks to be read without repaying the attention. The exact counts are one
 * hover away in the button's tooltip, which is where a number belongs.
 */
export class CompositionRing {
  private readonly host: HTMLElement;
  private svg: SVGSVGElement | null = null;

  constructor(button: HTMLElement) {
    this.host = button;
  }

  /** Draw/update. Removes the ring entirely when nothing is pending. */
  set(counts: CompositionCounts): void {
    if (!counts.classified) {
      // Degraded mode: no local record to classify against, so the only
      // honest thing to draw is "something is pending" — never a verb split
      // invented from a partial/stale record.
      const arcs = [
        { verb: "neutral", weight: counts.flatUpload },
        { verb: "removed", weight: counts.removedAddresses },
      ].filter((a) => a.weight > 0);
      if (arcs.length === 0) {
        this.clear();
        return;
      }
      this.paint(arcs, 0);
      return;
    }

    const weighted = VERBS.map((verb) => ({
      verb,
      weight: verb === "removed" ? counts.removedAddresses : counts[verb],
    })).filter((v) => v.weight > 0);
    if (weighted.length === 0 && counts.restyled <= 0) {
      this.clear();
      return;
    }
    this.paint(weighted, counts.restyled);
  }

  /** Tear down — called at shipStart so ShipRing owns the circle. */
  clear(): void {
    this.svg?.remove();
    this.svg = null;
  }

  private paint(weighted: Array<{ verb: string; weight: number }>, restyled: number): void {
    this.clear();

    const svg = document.createElementNS(SVG_NS, "svg");
    svg.setAttribute("class", "moss-composition-ring");
    svg.setAttribute("viewBox", "0 0 44 44");
    svg.setAttribute("aria-hidden", "true");

    if (weighted.length > 0) {
      const parts = splitCircle(weighted.map((v) => v.weight));
      parts.forEach((part, i) => {
        const verb = weighted[i]!.verb;
        const drawn = part.lengthFraction * RING_CIRCUMFERENCE;
        const rest = RING_CIRCUMFERENCE - drawn;
        const angleDeg = -90 + part.startFraction * 360;

        const arc = document.createElementNS(SVG_NS, "circle");
        arc.setAttribute(
          "class",
          `moss-composition-ring__arc moss-composition-ring__arc--${verb}`,
        );
        arc.setAttribute("cx", "22");
        arc.setAttribute("cy", "22");
        arc.setAttribute("r", String(RING_R));
        arc.setAttribute("fill", "none");
        arc.setAttribute("stroke-width", String(RING_STROKE));
        arc.setAttribute("stroke-linecap", "round");
        arc.setAttribute("transform", `rotate(${angleDeg} 22 22)`);
        arc.setAttribute("stroke-dasharray", `${drawn} ${rest}`);
        svg.appendChild(arc);
      });
    }

    if (restyled > 0) {
      const hairline = document.createElementNS(SVG_NS, "circle");
      hairline.setAttribute("class", "moss-composition-ring__hairline");
      hairline.setAttribute("cx", "22");
      hairline.setAttribute("cy", "22");
      hairline.setAttribute("r", String(HAIRLINE_R));
      hairline.setAttribute("fill", "none");
      hairline.setAttribute("stroke-width", String(HAIRLINE_STROKE));
      svg.appendChild(hairline);
    }

    this.host.appendChild(svg);
    this.svg = svg;
  }
}
