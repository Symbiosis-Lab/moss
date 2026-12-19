/**
 * ChannelIcon — a presentational primitive: glyph + optional corner badge.
 *
 * Owns: DOM structure, badge SVGs, corner positioning.
 * Does not own: click behavior, tooltips, domain semantics. Wrap in a
 * `<button>` with whatever click/tooltip behavior the caller needs.
 *
 * Callers translate their own state (plugin lifecycle, deploy state, …) into
 * the badge prop at the boundary; ChannelIcon stays oblivious to what the
 * states mean.
 */

/**
 * The disc's hue. Absent = success green. `attention` repaints it amber on the
 * same node, so a pose and a hue each change on paint properties alone.
 */
export type ChannelIconTone = "attention";

export type ChannelIconBadge =
  | { kind: "spinner"; dim?: boolean } // dim:true → queued (opacity .45, pulse); false/absent → sending
  // The rest are ONE persistent element posed by CSS, so a state change is a
  // repaint, not a node swap. The install lifecycle lives in
  // `components/install-ring.ts`, on top of `shared/icon-morph.ts`.
  | { kind: "circle"; tone?: ChannelIconTone } // outline ring
  | { kind: "dot"; tone?: ChannelIconTone }    // filled disc
  | { kind: "check" }                          // a bare check, no disc
  | { kind: "bang" };                          // amber disc with "!"

export interface ChannelIconProps {
  /** Inline SVG markup for the main glyph. If null/invalid, falls back to a letter. */
  iconSvg: string | null;
  /** Letter used when `iconSvg` is missing. */
  fallbackLetter?: string;
  /** Optional corner badge. Omit for no badge. */
  badge?: ChannelIconBadge;
}

export function createChannelIcon(props: ChannelIconProps): HTMLElement {
  const root = document.createElement("div");
  root.className = "channel-icon";

  root.appendChild(renderGlyph(props.iconSvg, props.fallbackLetter ?? "?"));

  if (props.badge) {
    root.appendChild(renderBadge(props.badge));
  }

  return root;
}

/**
 * Update an existing ChannelIcon's badge in place.
 * Pass `undefined` to remove it.
 */
export function updateChannelIconBadge(
  root: HTMLElement,
  badge: ChannelIconBadge | undefined,
): void {
  const existing = root.querySelector(".channel-icon-badge");
  // Morph family → keep the node and flip its pose in place; replacing it
  // would jump-cut.
  if (
    existing instanceof HTMLElement &&
    badge &&
    existing.classList.contains("channel-icon-badge--morph") &&
    isMorphKind(badge.kind)
  ) {
    applyMorphShape(existing, badge.kind, toneOf(badge));
    return;
  }
  // Same kind → keep the node. Replacing it restarts CSS animations from 0,
  // so a spinner updated on every progress tick never completes a rotation
  // (it reads as stuck). Badge markup is static per kind; only the queued
  // dim state can differ, so reconcile that in place.
  if (existing && badge && existing.classList.contains(`channel-icon-badge--${badge.kind}`)) {
    existing.classList.toggle("is-queued", badge.kind === "spinner" && badge.dim === true);
    return;
  }
  if (existing) existing.remove();
  if (badge) root.appendChild(renderBadge(badge));
}

function renderGlyph(iconSvg: string | null, fallbackLetter: string): HTMLElement {
  const wrapper = document.createElement("div");
  wrapper.className = "channel-icon-glyph";

  if (iconSvg && isValidSvg(iconSvg)) {
    // Strip fixed dimensions from the markup, not the live element: WebKit
    // logs `Invalid value for <svg> attribute width=""` when an SVG geometry
    // attribute is removed after parsing (the empty re-parse fails).
    wrapper.innerHTML = stripRootSvgDimensions(iconSvg);
    const svg = wrapper.querySelector("svg");
    if (svg) {
      svg.classList.add("channel-icon-svg");
    }
    return wrapper;
  }

  const fallback = document.createElement("span");
  fallback.className = "channel-icon-fallback";
  fallback.textContent = fallbackLetter.charAt(0).toUpperCase();
  wrapper.appendChild(fallback);
  return wrapper;
}

function renderBadge(badge: ChannelIconBadge): HTMLElement {
  const el = document.createElement("div");
  el.className = `channel-icon-badge channel-icon-badge--${badge.kind}`;

  switch (badge.kind) {
    case "spinner":
      el.innerHTML = spinnerSvg();
      // queued = dim/pulsing spinner; add class so CSS can reduce opacity
      if (badge.dim) el.classList.add("is-queued");
      break;
    case "circle":
    case "dot":
    case "check":
    case "bang":
      el.classList.add("channel-icon-badge--morph");
      el.innerHTML = morphSvg();
      applyMorphShape(el, badge.kind, toneOf(badge));
      break;
  }

  return el;
}

function isValidSvg(content: string): boolean {
  const trimmed = content.trim();
  return trimmed.startsWith("<svg") || trimmed.includes("<svg");
}

/**
 * Remove width/height from the root `<svg>` tag so CSS sizes the glyph.
 * Nested shapes (`<rect width=…>`) keep theirs — only the first svg open-tag
 * is rewritten.
 */
function stripRootSvgDimensions(markup: string): string {
  return markup.replace(/<svg\b[^>]*>/i, (tag) =>
    tag.replace(/\s+(?:width|height)\s*=\s*("[^"]*"|'[^']*'|[^\s>/]+)/gi, ""),
  );
}

function spinnerSvg(): string {
  return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="channel-icon-spinner"><path d="M21 12a9 9 0 1 1-6.219-8.56"/></svg>`;
}

// --- The lamp badge ---------------------------------------------------------
//
// A disc, a check (with a wider stroke under it in the plate's colour, which
// keeps a line logo from running through it) and a "!". The skeleton carries
// geometry only: every paint, and which part a pose shows, is the host
// stylesheet's under `.channel-icon-badge--morph`, keyed on `data-shape`. The
// "!" is inked by `--icon-morph-ink`, which follows the disc's colour so it
// clears the 3:1 floor for non-text graphics.

type MorphKind = "circle" | "dot" | "check" | "bang";
const MORPH_KINDS: readonly MorphKind[] = ["circle", "dot", "check", "bang"];

function isMorphKind(kind: ChannelIconBadge["kind"]): kind is MorphKind {
  return (MORPH_KINDS as readonly string[]).includes(kind);
}

function toneOf(badge: ChannelIconBadge): ChannelIconTone | undefined {
  if (badge.kind === "bang") return "attention";
  return "tone" in badge ? badge.tone : undefined;
}

const CHECK = "M20 6 9 17l-5-5";

function morphSvg(): string {
  return `<svg viewBox="0 0 24 24"><circle class="icon-morph-disc" cx="12" cy="12" r="10"/><path class="icon-morph-cut" d="${CHECK}"/><path class="icon-morph-check" d="${CHECK}"/><path class="icon-morph-bang" d="M12 6.5v6.5M12 17.5v.01"/></svg>`;
}

/** Pose an existing lamp badge in place — the node is never replaced. */
function applyMorphShape(el: HTMLElement, kind: MorphKind, tone?: ChannelIconTone): void {
  for (const k of MORPH_KINDS) {
    el.classList.toggle(`channel-icon-badge--${k}`, k === kind);
  }
  // A class rather than a pose, so it survives every shape flip.
  el.classList.toggle("channel-icon-badge--attention", tone === "attention");
  el.dataset.shape = kind;
}
