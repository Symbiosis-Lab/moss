/**
 * The drop drawn over the page in the browser panel while moss closes it or
 * hands it to the next channel. Not imported: `scripts/build-panel-drop.mjs`
 * bundles it into the script Rust evaluates in the panel
 * (`../../crates/moss-desktop/src/plugins/runtime/browser/transition.rs`), which wraps it in a
 * function of `__mossDrop`. Rust holds the clock; this only draws the drying
 * and holds the dot until the page goes. Inside a closed shadow root, so the
 * page's styles and scripts never reach it.
 */

import { breathe, dry, reduced, srgb } from './breathing-drop';
import { dropCover } from './drop-cover';

interface Options {
  /** Milliseconds to the dot. */
  ms: number;
  /** Milliseconds already dried: a page that committed during the drop resumes it. */
  from?: number;
  /** The line under the drop; `{n}` is the seconds left. */
  words?: string | null;
  said?: string | null;
}

declare const __mossDrop: Options;

const TAG = 'moss-panel-drop';
/** Set on the host, above anything the page stacks. A literal: the page's cascade
 * could set a custom property, and `all:initial` does not reset those, so the
 * cover's own `var(--z-modal)` only orders it inside the host. */
const TOP = 2 ** 31 - 1;

/** The page's own paper, so the drop reads as ink on this page whatever moss's theme. */
function paperOf(): string {
  for (const el of [document.body, document.documentElement]) {
    const c = el && getComputedStyle(el).backgroundColor;
    if (c && c !== 'transparent' && !/,\s*0\)$/.test(c)) return c;
  }
  return 'rgb(255, 255, 255)';
}

const { ms, from = 0, words: line, said } = __mossDrop;
const asked = performance.now();

function draw(): void {
  document.querySelector(TAG)?.remove();
  // The cover takes the pointer; this takes the keyboard, so Enter acts on nothing going.
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  const paper = paperOf();
  const [r, g, b] = srgb(paper).split(',').map(Number);
  const light = 0.2126 * r + 0.7152 * g + 0.0722 * b > 128;
  const host = document.createElement(TAG);
  host.style.cssText = `all:initial !important;position:fixed !important;inset:0 !important;z-index:${TOP} !important;`;
  const cover = dropCover({ ink: light ? '#1f1f1f' : '#e6e6e6', paper });
  host.attachShadow({ mode: 'closed' }).append(cover.el);
  document.documentElement.append(host);
  if (said) requestAnimationFrame(() => { cover.said.textContent = said; });

  const seconds = Math.ceil(ms / 1000);
  // From when Rust asked, not from the first frame, which comes late on a busy machine.
  breathe(cover.canvas, cover.words, () => {
    const at = from + performance.now() - asked;
    if (line) cover.words.textContent = line.replace('{n}', String(Math.max(1, Math.ceil(seconds - at / 1000))));
    const u = Math.min(1, at / ms);
    // Reduced motion steps the drying once a second.
    return dry(reduced() ? Math.floor(u * seconds) / seconds : u, ms / 1000);
  });
}

// Drawn at a native commit, the new document may have no body yet to take its paper from.
if (document.body) draw();
else document.addEventListener('DOMContentLoaded', draw, { once: true });
