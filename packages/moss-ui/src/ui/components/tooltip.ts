/**
 * Tooltip — portal tooltip rendered at document.body level
 *
 * Avoids overflow clipping from ancestor containers by using a single
 * shared tooltip element appended to <body>. Uses event delegation
 * (mouseover/mouseout on document) so dynamically-added elements work
 * without re-initialization.
 *
 * Usage:
 *   <button data-tooltip="Save changes">Save</button>
 *   <button data-tooltip="Muted hint" data-tooltip-style="muted">Info</button>
 *   <button data-tooltip="Bold" data-tooltip-kbd="⌘B">B</button>
 *
 * Call initTooltips() once at startup, destroyTooltips() on teardown.
 */

import { mountOverlay, OVERLAY_SIDES, placeOverlay, type OverlaySide, type PlacedOverlay } from "../shared/overlay-layer";
import { zTier } from "../shared/z-tier";
import { kbdChipText } from "../utils/kbd-label";

/** The tier a trigger already sits at, read off the live cascade rather than
 * a parallel table: tokens.css's --z-* scale is the one registry, and every
 * surface that participates already sets its own z-index from it, so this
 * only ever reads that, never restates it. */
function ambientTier(el: Element): number {
  let node: Element | null = el;
  while (node && node !== document.documentElement) {
    const z = getComputedStyle(node).zIndex;
    if (z !== "auto") {
      const n = parseInt(z, 10);
      if (!Number.isNaN(n)) return n;
    }
    node = node.parentElement;
  }
  return 0;
}

/** Stable id assigned to the singleton tooltipEl at creation time. */
const TOOLTIP_ID = "moss-tooltip-singleton";

let tooltipEl: HTMLDivElement | null = null;
let currentTrigger: Element | null = null;
let placement: PlacedOverlay | null = null;

/**
 * How many surfaces currently own the screen. `show()` is inert while this is
 * above zero — see `suppressTooltips`.
 */
/**
 * Surfaces currently on screen, each with the elements it paints over the
 * page. A Set rather than a counter: a release must be idempotent AND must
 * speak only for its own surface, and both fall out of `delete` for free.
 * A counter cannot say either — `destroyTooltips()` resetting it to zero
 * while a surface still held one would hand that surface's debt to whoever
 * released next.
 */
const suppressors = new Set<{ root: readonly Element[]; tier: number }>();

/**
 * Whether `trigger` sits inside a surface that is currently up. Triggers
 * INSIDE the covering surface keep their tooltips — the surface is not
 * covering them. A trigger OUTSIDE it is still spared when its own ambient
 * tier already outranks the surface's (see `suppressTooltips`): a toast's own
 * tier (200) already exceeds a modal's (51), so no call site needs to exempt
 * toasts by name.
 */
function suppressed(trigger: Element): boolean {
  const triggerTier = ambientTier(trigger);
  for (const s of suppressors) {
    if (s.root.some((el) => el === trigger || el.contains(trigger))) continue;
    if (triggerTier > s.tier) continue; // '>' not '>=' — see tooltip.test.ts, the zero-tier tie must stay suppressed
    return true;
  }
  return false;
}

// Watches the shown trigger's `data-tooltip` attribute so text that changes
// WHILE the pointer stays put (a live progress percentage, a streaming
// status line) doesn't freeze at whatever it read on mouseover.
let attrObserver: MutationObserver | null = null;

// Store handler references so we can removeEventListener on destroy
let handleMouseOver: ((e: Event) => void) | null = null;
let handleMouseOut: ((e: Event) => void) | null = null;
let handleFocusIn: ((e: Event) => void) | null = null;
let handleFocusOut: ((e: Event) => void) | null = null;
let handleDismiss: (() => void) | null = null;
let handleKeyDown: ((e: Event) => void) | null = null;

/**
 * A tooltip closes with the surface it was opened from. Owners hide in ways
 * no event reports: a class fading a bar to opacity 0 under a resting
 * pointer, a re-render removing the trigger. So while a tooltip shows, each
 * frame looks at its trigger, and the tooltip goes when the trigger is
 * detached, or stops being painted or live after having been both: a trigger
 * caught mid-entrance at opacity 0 is not a closing owner.
 */
let ownerWatch = 0;

function triggerLive(trigger: Element): boolean {
  if (trigger.getClientRects().length === 0) return false;
  if (getComputedStyle(trigger).pointerEvents === "none") return false;
  const check = (trigger as Element & { checkVisibility?: (o: object) => boolean }).checkVisibility;
  return check ? check.call(trigger, { opacityProperty: true, visibilityProperty: true }) : true;
}

function watchOwner(trigger: Element) {
  cancelAnimationFrame(ownerWatch);
  let seenLive = false;
  const tick = () => {
    if (currentTrigger !== trigger) return;
    const live = trigger.isConnected && triggerLive(trigger);
    if (!trigger.isConnected || (seenLive && !live)) { hide(); return; }
    seenLive ||= live;
    ownerWatch = requestAnimationFrame(tick);
  };
  ownerWatch = requestAnimationFrame(tick);
}

function hide() {
  cancelAnimationFrame(ownerWatch);
  if (tooltipEl) {
    tooltipEl.classList.remove("visible", "muted", ...OVERLAY_SIDES.map((side) => `arrow-${side}`));
  }
  // Remove aria-describedby from the previous trigger on hide/retarget.
  if (currentTrigger) {
    currentTrigger.removeAttribute("aria-describedby");
  }
  currentTrigger = null;
  placement?.stop();
  placement = null;
  attrObserver?.disconnect();
}

/** Paint the trigger's text (and optional `data-tooltip-kbd` shortcut chip)
 * into the tooltip. The plain path stays textContent — the chip is built as a
 * DOM node, never via innerHTML, so attribute text is inert either way. */
function renderContent(trigger: Element, text: string) {
  if (!tooltipEl) return;
  tooltipEl.textContent = text;
  const kbd = trigger.getAttribute("data-tooltip-kbd");
  if (kbd) {
    const chip = document.createElement("kbd");
    chip.className = "moss-tooltip-kbd";
    chip.textContent = kbdChipText(kbd);
    tooltipEl.appendChild(chip);
  }
}

/** Re-read `data-tooltip`/`data-tooltip-kbd` from the currently-shown trigger
 * and repaint in place, without moving or re-showing the tooltip. */
function refreshText(trigger: Element) {
  if (!tooltipEl) return;
  const text = trigger.getAttribute("data-tooltip");
  if (!text) {
    hide();
    return;
  }
  renderContent(trigger, text);
}

function show(trigger: Element) {
  if (!tooltipEl || suppressed(trigger)) return;

  const text = trigger.getAttribute("data-tooltip");
  if (!text) return;

  // If retargeting from one trigger to another, remove aria-describedby from
  // the previous trigger before setting currentTrigger to the new one.
  if (currentTrigger && currentTrigger !== trigger) {
    currentTrigger.removeAttribute("aria-describedby");
  }

  currentTrigger = trigger;
  renderContent(trigger, text);

  // Set aria-describedby on the trigger pointing to the stable singleton id.
  trigger.setAttribute("aria-describedby", TOOLTIP_ID);

  // Style variant
  const style = trigger.getAttribute("data-tooltip-style");
  tooltipEl.classList.toggle("muted", style === "muted");

  // Read-through elevation: paint above whatever the trigger's own ancestry
  // already sits at, so a tooltip whose trigger lives inside a toast/overlay
  // still outranks that surface instead of being buried under its fixed
  // --z-popup floor.
  tooltipEl.style.zIndex = String(Math.max(zTier("--z-popup", 100), ambientTier(trigger) + 1));
  tooltipEl.classList.add("visible");

  // Preferred side from the data attribute, default LEFT.
  const el = tooltipEl;
  placement?.stop();
  placement = placeOverlay(
    el,
    () => trigger.getBoundingClientRect(),
    OVERLAY_SIDES.find((side) => side === trigger.getAttribute("data-tooltip-position")) ?? "left",
    {
      onPlaced: (position) => {
        el.style.setProperty("--moss-tooltip-arrow", `${position.arrowOffset}px`);
        el.classList.remove(...OVERLAY_SIDES.map((side) => `arrow-${side}`));
        if (position.arrowSide) el.classList.add(`arrow-${position.arrowSide}`);
      },
    }
  );

  attrObserver?.disconnect();
  attrObserver = new MutationObserver(() => refreshText(trigger));
  attrObserver.observe(trigger, { attributes: true, attributeFilter: ["data-tooltip", "data-tooltip-kbd"] });
  watchOwner(trigger);
}

/** Shows `text` on `trigger` now, as a hover on an element carrying `data-tooltip` would, for a caller that decides when (a rest, a held key). */
export function showTooltipOn(trigger: Element, text: string, position: OverlaySide = "top"): void {
  trigger.setAttribute("data-tooltip", text);
  trigger.setAttribute("data-tooltip-position", position);
  show(trigger);
}

/** Takes the tooltip down from `trigger` and clears what `showTooltipOn` wrote there. */
export function hideTooltipOn(trigger: Element): void {
  trigger.removeAttribute("data-tooltip");
  trigger.removeAttribute("data-tooltip-position");
  if (currentTrigger === trigger) hide();
}

/**
 * Hold tooltips off while `root` covers the page, hiding any tooltip already
 * up outside it. Returns the release, which is idempotent.
 *
 * Scoped, not global: a tooltip on a trigger INSIDE the surface is not being
 * covered by it, and muting those deletes shipped behaviour. `copy-button.ts`
 * in icon-only mode carries its whole visible name in `data-tooltip`
 * (`aria-label` is screen-reader-only by that file's own note), and delivers
 * its "Copied" acknowledgement by swapping the attribute and letting the
 * live-refresh observer repaint the showing pill. Both ship inside
 * two modals via `createCodeWithCopy`, and a global mute would leave that
 * button nameless and its ack unpainted. The settings modal is thick with the
 * same pattern — a glyph-only catalog tab, the 8px deploy dot, the plugin
 * install progress that has no other home.
 *
 * There is deliberately no "a press hides the tooltip" rule to go with this,
 * standard though that is elsewhere: it would delete that same ack. A surface that opens on a press therefore needs its own
 * call here — it gets no dismissal for free.
 *
 * Why yield at all: a tooltip is the least important thing on screen, and the
 * z-scale sorts it against these surfaces inconsistently in both directions —
 * `.ctx-menu` (`--z-toast` + 50) and the `.pop`/`.omenu`/`.dropdown` tier
 * (`--z-overlay`) bury a `--z-popup` tooltip, while modal content
 * (`--z-modal` + 1) ends up under one. Raising the tooltip above them would
 * answer "the hint is behind the menu" by putting the hint in front of the
 * menu.
 */
export function suppressTooltips(root: Element | readonly Element[]): () => void {
  const roots = Array.isArray(root) ? root : [root as Element];
  // The surface's own ambient tier, read once at arm time — this is what lets
  // `suppressed()` spare a trigger that already outranks the surface (a
  // toast's tooltip staying up while an unrelated modal opens) without a
  // per-surface exemption list.
  const token = { root: roots, tier: Math.max(0, ...roots.map(ambientTier)) };
  suppressors.add(token);
  // Only the tooltip this surface actually covers goes; one on a trigger
  // inside it stays up.
  if (currentTrigger && suppressed(currentTrigger)) hide();
  return () => {
    suppressors.delete(token);
  };
}

/** Create the singleton tooltip element and attach event listeners. */
export function initTooltips(): void {
  // Idempotent — don't create duplicates
  if (tooltipEl) return;

  tooltipEl = document.createElement("div");
  tooltipEl.className = "moss-tooltip";
  // Whatever the page's styles do, a label drawn over a control never takes its clicks.
  tooltipEl.style.pointerEvents = "none";
  // Assign a stable id so aria-describedby can reference it.
  tooltipEl.id = TOOLTIP_ID;
  mountOverlay(tooltipEl);

  handleMouseOver = (e: Event) => {
    const target = (e as MouseEvent).target;
    if (!(target instanceof Element)) return;

    const trigger = target.closest("[data-tooltip]");
    if (!trigger) return;

    show(trigger);
  };

  handleMouseOut = (e: Event) => {
    if (!currentTrigger) return;

    const related = (e as MouseEvent).relatedTarget;

    // If pointer moved to a child of the current trigger, keep showing
    if (
      related instanceof Node &&
      currentTrigger.contains(related)
    ) {
      return;
    }

    hide();
  };

  // Mirror mouseover/mouseout with focusin/focusout for keyboard accessibility.
  // Only keyboard focus (:focus-visible) shows it: a modal that moves focus
  // into itself after a click must not pop its first control's tooltip.
  handleFocusIn = (e: Event) => {
    const target = (e as FocusEvent).target;
    if (!(target instanceof Element)) return;
    if (!target.matches(":focus-visible")) return;

    const trigger = target.closest("[data-tooltip]");
    if (!trigger) return;

    show(trigger);
  };

  handleFocusOut = (e: Event) => {
    if (!currentTrigger) return;
    hide();
  };

  // Escape dismisses the tooltip (keyboard accessibility).
  handleKeyDown = (e: Event) => {
    if ((e as KeyboardEvent).key === "Escape") {
      hide();
    }
  };

  handleDismiss = () => hide();

  document.addEventListener("mouseover", handleMouseOver, true);
  document.addEventListener("mouseout", handleMouseOut, true);
  document.addEventListener("focusin", handleFocusIn, true);
  document.addEventListener("focusout", handleFocusOut, true);
  document.addEventListener("keydown", handleKeyDown, true);
  document.addEventListener("scroll", handleDismiss, true);
  window.addEventListener("resize", handleDismiss);
}

/** Remove tooltip element and detach all event listeners. */
export function destroyTooltips(): void {
  if (tooltipEl && tooltipEl.parentNode) {
    tooltipEl.parentNode.removeChild(tooltipEl);
  }
  // Remove aria-describedby from any trigger that still has it.
  if (currentTrigger) {
    currentTrigger.removeAttribute("aria-describedby");
  }
  tooltipEl = null;
  currentTrigger = null;
  placement?.stop();
  placement = null;
  attrObserver?.disconnect();
  attrObserver = null;

  if (handleMouseOver) {
    document.removeEventListener("mouseover", handleMouseOver, true);
    handleMouseOver = null;
  }
  if (handleMouseOut) {
    document.removeEventListener("mouseout", handleMouseOut, true);
    handleMouseOut = null;
  }
  if (handleFocusIn) {
    document.removeEventListener("focusin", handleFocusIn, true);
    handleFocusIn = null;
  }
  if (handleFocusOut) {
    document.removeEventListener("focusout", handleFocusOut, true);
    handleFocusOut = null;
  }
  if (handleKeyDown) {
    document.removeEventListener("keydown", handleKeyDown, true);
    handleKeyDown = null;
  }
  if (handleDismiss) {
    document.removeEventListener("scroll", handleDismiss, true);
    window.removeEventListener("resize", handleDismiss);
    handleDismiss = null;
  }
  // Teardown of the whole system: a surface that outlives it must not hold
  // the next init hostage. Its release stays safe — deleting a token twice
  // is a no-op, and it can no longer speak for a surface it does not own.
  suppressors.clear();
}
