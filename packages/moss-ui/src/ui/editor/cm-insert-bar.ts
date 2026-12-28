// Persistent editor toolbar — a glass pill at the bottom of the editor,
// present while the editor has focus: the format page (heading, quote, bold,
// italic, strike, code, link, comment). Inserting is the margin `+` and `/`
// (cm/insert-plus.ts, cm-slash-menu.ts).
//
// Stillness over motion: the pill's geometry never moves, and while prose is
// flowing the bar dims instead of leaving (video-player idle-fade). Format
// buttons call cm-format-keys' formatMark, the same engine as ⌘B.

import { EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import type { EditorState, Extension } from '@codemirror/state';
import { formatBarPresent, slashMenuField } from './cm-slash-menu';
import { formatMark, toggleHeading, toggleBlockquote } from './cm-format-keys';
import type { FormatAction } from './selection-toolbar';
import { t, onLocaleChange } from "../i18n/index";
import { editorBand } from './editor-band';

/** Presence = focus: the bar hides while the editor is blurred, read-only, or the insert menu is open. */
export function insertBarVisible(state: EditorState, focused: boolean): boolean {
  if (!focused || state.readOnly) return false;
  return !state.field(slashMenuField, false)?.active;
}

// ── Icons ─────────────────────────────────────────────────────────────────
// 24 viewBox, 2px stroke `currentColor` (render size set by editor.css) —
// provenance per icon checked against Gutenberg/Ghost source SVGs (design
// doc, icon studies).

const SV = (paths: string, sw = 2) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${sw}" stroke-linecap="round" stroke-linejoin="round">${paths}</svg>`;
const SF = (paths: string) =>
  `<svg viewBox="0 0 24 24" fill="currentColor" stroke="none">${paths}</svg>`;

const ICONS: Record<string, string> = {
  h2: SV('<path d="M6 12h12"/><path d="M6 20V4"/><path d="M18 20V4"/>'),
  bq: SF('<path d="M10.7 5.5C7.2 5.9 5 8.4 5 12v6.5h6.5V12H8.2c.2-2.1 1.3-3.3 3.1-3.7z"/><path d="M20.2 5.5c-3.5.4-5.7 2.9-5.7 6.5v6.5H21V12h-3.3c.2-2.1 1.3-3.3 3.1-3.7z"/>'),
  // Format page — the retired ftbar's exact icons (editor.html), unchanged.
  bold: SV('<path d="M6 4h8a4 4 0 014 4 4 4 0 01-4 4H6z"/><path d="M6 12h9a4 4 0 014 4 4 4 0 01-4 4H6z"/>', 2.5),
  italic: SV('<line x1="19" y1="4" x2="10" y2="4"/><line x1="14" y1="20" x2="5" y2="20"/><line x1="15" y1="4" x2="9" y2="20"/>', 2.5),
  strike: SV('<path d="M16 4H9a3 3 0 000 6h6a3 3 0 010 6H8"/><line x1="4" y1="12" x2="20" y2="12"/>', 2.5),
  fmtcode: SV('<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/>'),
  link: SV('<path d="M10 13a5 5 0 007.54.54l3-3a5 5 0 00-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 00-7.54-.54l-3 3a5 5 0 007.07 7.07l1.71-1.71"/>'),
  comment: SV('<path d="M21 11.5a8.38 8.38 0 0 1-8.5 8.5 8.5 8.5 0 0 1-3.8-.9L3 21l1.9-5.7A8.38 8.38 0 0 1 4 11.5 8.5 8.5 0 0 1 12.5 3 8.38 8.38 0 0 1 21 11.5z"/>'),
};

/** `kbd` mirrors the live bindings in cm-format-keys.ts (formatKeysExtension)
 * and cm-comment.ts (obsidian comment keymap) — the buttons dispatch the same
 * engines, so tooltip chips teach the fast path. Rendered in macOS symbol form
 * (⌘/⇧/⌥): there is no shared platform helper in the codebase and macOS is
 * the primary target; CM6's "Mod-" maps to Ctrl elsewhere. Verify against the
 * keymaps before changing a chip — a wrong chip is worse than none. */
export const FORMAT_ACTIONS: readonly { fmt: string; icon: string; kbd: string; labelKey: 'toolbar.bold' | 'toolbar.italic' | 'toolbar.strikethrough' | 'toolbar.code' | 'toolbar.link' | 'toolbar.comment' | 'toolbar.insert_heading' | 'toolbar.insert_quote' }[] = [
  { fmt: 'heading', icon: 'h2', kbd: '⌘⌥2', labelKey: 'toolbar.insert_heading' },   // Mod-Alt-2
  { fmt: 'quote', icon: 'bq', kbd: '⌘⇧9', labelKey: 'toolbar.insert_quote' },       // Mod-Shift-9
  { fmt: 'bold', icon: 'bold', kbd: '⌘B', labelKey: 'toolbar.bold' },               // Mod-b
  { fmt: 'italic', icon: 'italic', kbd: '⌘I', labelKey: 'toolbar.italic' },         // Mod-i
  { fmt: 'strike', icon: 'strike', kbd: '⌘⇧S', labelKey: 'toolbar.strikethrough' }, // Mod-Shift-s
  { fmt: 'code', icon: 'fmtcode', kbd: '⌘~', labelKey: 'toolbar.code' },            // Mod-~
  { fmt: 'link', icon: 'link', kbd: '⌘K', labelKey: 'toolbar.link' },               // Mod-k
  { fmt: 'comment', icon: 'comment', kbd: '⌘⇧M', labelKey: 'toolbar.comment' },     // Mod-Shift-m
];

export interface InsertBarHooks {
  /** Comment action (selection-anchored). */
  onComment?(view: EditorView): void;
}

/** `.insert-bar-page` sits at `left: 5px` inside the pill (editor.css). It is
 * reserved TWICE: the page is inset from the left, and the pill has to end the
 * same distance past the page's right edge or the page hangs out of a box whose
 * `overflow: hidden` then scissors it. */
const PAGE_INSET = 5;

/** Exported for unit tests; production reaches it via insertBarExtension. */
export class InsertBar {
  readonly dom: HTMLElement;

  private pill: HTMLElement;
  private page!: HTMLElement;
  private visible = false;
  private offLocale: () => void;
  private bandObserver: MutationObserver;

  constructor(private view: EditorView, private hooks: InsertBarHooks) {
    this.dom = document.createElement('div');
    this.dom.className = 'insert-bar';
    this.dom.setAttribute('aria-hidden', 'true');
    this.pill = document.createElement('div');
    this.pill.className = 'insert-bar-pill';
    this.dom.appendChild(this.pill);
    this.renderPage();

    // Keep editor focus and caret: no bar interaction may steal them.
    this.dom.addEventListener('mousedown', (e) => e.preventDefault());
    this.dom.addEventListener('click', (e) => this.onClick(e));

    this.offLocale = onLocaleChange(() => this.renderPage());
    // Anchored inside the CM pane, not on document.body: the pane already
    // shrinks by the create-status line's height, so the bar rides that.
    const band = editorBand();
    band.appendChild(this.dom);
    // Constructor-time measuring saw a detached DOM (width 0); measure now.
    this.fitWidth();
    window.addEventListener('resize', this.onResize);
    // The pill's width is an inline pixel value, so it is re-measured whenever
    // the row's other occupant (the doc-state cluster) arrives or leaves.
    this.bandObserver = new MutationObserver(() => this.fitWidth());
    this.bandObserver.observe(band, { childList: true });
  }

  private onResize = () => this.fitWidth();

  private renderPage(): void {
    const formats = FORMAT_ACTIONS.map(({ fmt, icon, kbd, labelKey }) =>
      `<button data-fmt="${fmt}" tabindex="-1" aria-label="${t(labelKey)}" data-tooltip-position="top" data-tooltip="${t(labelKey)}" data-tooltip-kbd="${kbd}">${ICONS[icon]}</button>`
    ).join('');
    this.pill.innerHTML = `<div class="insert-bar-page active">${formats}</div>`;
    this.page = this.pill.firstElementChild as HTMLElement;
    this.fitWidth();
  }

  private onClick(e: MouseEvent): void {
    const fmt = (e.target as HTMLElement).closest('button')?.getAttribute('data-fmt');
    if (!fmt) return;
    if (fmt === 'comment') this.hooks.onComment?.(this.view);
    else if (fmt === 'heading') toggleHeading(this.view);
    else if (fmt === 'quote') toggleBlockquote(this.view);
    else formatMark(this.view, fmt as FormatAction);
  }

  /** Recompute presence from the view. `focusedOverride` exists for tests (jsdom focus is unreliable). */
  sync(focusedOverride?: boolean): void {
    const v = insertBarVisible(this.view.state, focusedOverride ?? this.view.hasFocus);
    if (v === this.visible) return;
    this.visible = v;
    this.dom.classList.toggle('visible', v);
    this.dom.setAttribute('aria-hidden', String(!v));
    if (v) this.fitWidth();
  }

  /** The page is absolutely positioned, so an unset width collapses the pill:
   * fit it on attach and on every show. Layout reads go through requestMeasure
   * (sync() runs inside plugin update()); jsdom measures 0 and keeps width auto. */
  private fitWidth(): void {
    this.view.requestMeasure({
      read: () => {
        // The band is the grid: the pill's column is what is left after the
        // cluster's track (charged at its floor, `--band-cluster-min`, so the
        // two never chase each other) and the two column gaps.
        const band = this.dom.parentElement;
        const cs = band ? getComputedStyle(band) : null;
        // The grid's own width: the band's padding is the text-column inset.
        const host = band && cs
          ? band.clientWidth - (parseFloat(cs.paddingLeft) || 0) - (parseFloat(cs.paddingRight) || 0)
          : 0;
        const gap = cs ? parseFloat(cs.columnGap) || 0 : 0;
        const clusterMin = cs && band!.querySelector('.doc-state-cluster')
          ? parseFloat(cs.getPropertyValue('--band-cluster-min')) || 0
          : 0;
        return { host, avail: Math.max(0, host - 2 * gap - clusterMin), w: this.page.scrollWidth };
      },
      write: ({ host, avail, w }) => {
        if (w <= 0) return;
        const natural = w + 2 * PAGE_INSET;
        this.pill.style.width = `${host > 0 ? Math.min(natural, avail) : natural}px`;
      },
    });
  }

  destroy(): void {
    window.removeEventListener('resize', this.onResize);
    this.bandObserver.disconnect();
    this.offLocale();
    this.dom.remove();
  }
}

export function insertBarExtension(hooks: InsertBarHooks): Extension {
  return [
    formatBarPresent.of(true),
    ViewPlugin.fromClass(
      class {
        bar: InsertBar;
        constructor(view: EditorView) {
          this.bar = new InsertBar(view, hooks);
          this.bar.sync();
        }
        update(_u: ViewUpdate) { this.bar.sync(); }
        destroy() { this.bar.destroy(); }
      },
    ),
  ];
}
