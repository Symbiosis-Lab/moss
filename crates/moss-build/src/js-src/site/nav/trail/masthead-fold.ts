/**
 * masthead-fold.ts — the masthead breadcrumb folds.
 *
 * It uses `breadcrumb-fold.ts`: middle segments either fit whole or fold whole into
 * a `…` button that names them on hover and opens them on click, and only
 * the last segment (the parent page at the top, the current page in the row)
 * is allowed to ellipsise.
 *
 * `nav.rs` emits the `…` button and its separator only
 * when the trail is deep enough to have a middle (three or more crumbs);
 * everything ships `hidden`, so with JavaScript off the masthead is exactly
 * the shipped CSS ellipsis ladder — that ladder is the no-script base state,
 * not dead code. This module writes `data-fold-managed` on `.nav-left`
 * before its first measurement, which is what switches the middles from
 * "shrink with ellipsis" to "never shrink" (site.css) so the fold can
 * measure their honest widths.
 */

import { applyFold, foldedCrumbs, inlineAvailableExtent } from "./breadcrumb-fold";
import { barPanels } from "./bar-panels";
import { hangPanel, mountTrailPanel } from "./path-menu";
import { teardownStack } from "../teardown";

/** Everything the previous `initMastheadFold()` bound, undone on the next call. */
const stack = teardownStack();

export function initMastheadFold(): void {
  // Undo the previous wiring FIRST and unconditionally — a morph can replace
  // the nav with markup that has no fold controls, and listeners still
  // holding the old nodes would keep that dead subtree alive.
  stack.release();

  const navLeft = document.querySelector<HTMLElement>(".nav-left");
  if (!navLeft) return;
  const navContent = navLeft.closest<HTMLElement>(".nav-content");
  const moreBtn = navLeft.querySelector<HTMLButtonElement>(".moss-breadcrumb-more");
  const moreSep = navLeft.querySelector<HTMLElement>("[data-trail-more-separator]");
  const crumbs = [...navLeft.querySelectorAll<HTMLElement>("[data-trail-crumb]")];
  if (!navContent || crumbs.length < 2) return;

  // The panel is a sibling of `.nav-left`, which clips its own overflow, so it
  // is positioned against `.nav-content`, the frame.
  const panel = document.createElement("div");
  panel.className = "moss-breadcrumb-menu";
  const panels = barPanels(stack, navContent, navLeft, (menu, word) => hangPanel(menu, word, navContent));
  mountTrailPanel(stack, panels, {
    trail: navLeft, after: navLeft, panel, moreBtn, levels: () => foldedCrumbs(crumbs),
  });

  // A trail of one folder ships no `…`: it has no middle to fold.
  if (!moreBtn || !moreSep || crumbs.length < 3) return;
  navLeft.setAttribute("data-fold-managed", "");

  // The current page's crumb is the row's alone (`data-row-word`).
  const header = navLeft.closest("header");
  const shown = (): HTMLElement[] =>
    header?.hasAttribute("data-row") ? crumbs : crumbs.filter((c) => !c.hasAttribute("data-row-word"));

  function layout(): void {
    applyFold({
      trail: navLeft!,
      crumbs: shown(),
      foldName: !!header?.hasAttribute("data-row"),
      moreBtn: moreBtn!,
      moreSep: moreSep!,
      // `.nav-left` takes the row's free space (flex-grow 999) and clips its
      // overflow, so its own box IS the room on offer. applyFold reads this
      // before unhiding anything — unhiding first can bounce `.nav-right`
      // between rows and the measurement would chase a layout that stops
      // existing the moment the fold is re-applied. Under vertical writing
      // the trail's flex row runs top-to-bottom, so the room on offer is a
      // height, not a width — `inlineAvailableExtent` reads whichever one is
      // actually the trail's inline axis.
      available: () => inlineAvailableExtent(navLeft!),
    });
  }

  // The trail resizes with the window, with the font, and with a sibling
  // appearing after a morph. Observing `.nav-left` catches all three —
  // `resize` alone catches only the first.
  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(layout);
    ro.observe(navLeft);
    stack.add(() => ro.disconnect());
  }
  stack.on(window, "resize", layout, { passive: true });
  // Folded from the row's crumbs, the first pass keeps `…` that a pass from
  // the rest's own crumbs drops; the morph reads the rest boxes right after.
  stack.on(document, "moss-header-rest", () => {
    layout();
    layout();
  });
  stack.on(document, "moss-header-row", layout);

  layout();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initMastheadFold);
} else {
  initMastheadFold();
}

// A preview rebuild morphs the page in place rather than reloading it, so the
// nav can be replaced by brand-new nodes none of the listeners above have
// ever seen.
document.addEventListener("moss-morph-patched", initMastheadFold);
