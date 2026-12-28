// The editor's one popover: an object's panel, anchored to its line. The shell owns what
// every object shares (the anchor, where it sits, Escape, where focus goes, the bottom sheet
// on a narrow screen, one open at a time) and mounts the body the object's kind selects from
// `popoverBodies`. It reads nothing about the objects themselves.

import { EditorView, ViewPlugin, keymap, type ViewUpdate } from '@codemirror/view';
import { Facet, MapMode, Prec, StateEffect, StateField, type Extension } from '@codemirror/state';
import { t } from '../../../../i18n/index';
import { refsResolvedEffect } from '../../../cm-reference-resolver';
import { armOutsideDismiss } from '../../../../shared/ui/dismiss-outside';
import { mountOverlay, visibleWidth } from '../../../../shared/overlay-layer';

/** At or under this width, on a touch screen, a popover and the insert menu are a sheet from the bottom. */
const SHEET_BREAKPOINT = 560;

export interface PopoverBody {
  dom: HTMLElement;
  /** The document changed under the popover, or what it shows was rebuilt elsewhere. */
  refresh?(): void;
  destroy?(): void;
}

/** What a body reads: the target's start in the document now, and whether the popover is pinned. */
export interface PopoverTarget {
  from(): number;
  pinned(): boolean;
}

export type PopoverBodyFactory = (view: EditorView, target: PopoverTarget) => PopoverBody | null;

/** One body per object kind. */
export const popoverBodies = Facet.define<{ kind: string; make: PopoverBodyFactory }, ReadonlyMap<string, PopoverBodyFactory>>({
  combine: (all) => new Map(all.map((b) => [b.kind, b.make])),
});

export interface PopoverSpec {
  /** The object's span; the popover follows it through edits and closes when it, or an end of it, is deleted. */
  from: number;
  to: number;
  kind: string;
  /** `peek` takes no focus and closes when the pointer leaves; `pinned` stays until dismissed. */
  mode: 'peek' | 'pinned';
  title: string;
  /** The kind in words, beside the title. */
  label: string;
  /** Opens the original; the header offers it when given. */
  open?: () => void;
  /** Where the popover hangs from, in viewport pixels; the object's line when absent. */
  anchor?: (view: EditorView) => Anchor;
  /** A press on this does not count as outside a pinned popover. */
  door?: (target: Element) => boolean;
}

interface Shown extends PopoverSpec { key: number }

const show = StateEffect.define<PopoverSpec>();
const hide = StateEffect.define<null>();
const pin = StateEffect.define<null>();
let nextKey = 1;

export const popoverField = StateField.define<Shown | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) {
      if (e.is(show)) value = { ...e.value, key: nextKey++ };
      else if (e.is(hide)) value = null;
      else if (e.is(pin) && value) value = { ...value, mode: 'pinned' };
    }
    if (value && tr.docChanged) {
      const from = tr.changes.mapPos(value.from, 1, MapMode.TrackDel);
      const to = tr.changes.mapPos(value.to, -1, MapMode.TrackDel);
      return from === null || to === null || to <= from ? null : { ...value, from, to };
    }
    return value;
  },
});

/** Opens the popover for `spec`, replacing any open one. False when no body is registered for its kind. */
export function openPopover(view: EditorView, spec: PopoverSpec): boolean {
  if (!view.state.facet(popoverBodies).has(spec.kind)) return false;
  view.dispatch({ effects: show.of(spec) });
  return true;
}

export function closePopover(view: EditorView): void {
  if (view.state.field(popoverField, false)) view.dispatch({ effects: hide.of(null) });
}

export const popoverState = (view: EditorView): Readonly<Shown> | null => view.state.field(popoverField, false) ?? null;

/** The open popover's element, for the doors that watch the pointer over it. */
export const popoverDom = (view: EditorView): HTMLElement | null => view.plugin(shellPlugin)?.dom ?? null;

/** The screen and its pointer decide, not the frame: a narrow pane or frame with a mouse keeps its dropdowns. */
export const narrow = (view: EditorView): boolean => {
  const win = view.dom.ownerDocument.defaultView;
  const query = `(max-width: ${SHEET_BREAKPOINT}px) and (pointer: coarse)`;
  try {
    return !!win?.top?.matchMedia(query).matches;
  } catch {
    return !!win?.matchMedia?.(query).matches;
  }
};

const GAP = 8;
const MIN_HEIGHT = 120;

export type Anchor = { left: number; top: number; bottom: number };

/**
 * Where a card hangs from: the left edge of the text, and the rows the object takes, from the one it starts on to the
 * one it ends on. The rows, not the whole wrapped line, so a paragraph taller than the pane still has room beside the object.
 */
function embedAnchor(view: EditorView, from: number, to: number): Anchor {
  const line = view.lineBlockAt(from);
  // An end of the embed can be a point (its margin tile or hidden brackets): the nearest position inside it with a height is the row.
  const rowAt = (start: number, step: 1 | -1): { top: number; bottom: number } | null => {
    try {
      for (let pos = start, n = 0; n <= 4 && pos >= line.from && pos <= line.to; pos += step, n++) {
        const c = view.coordsAtPos(pos, step);
        if (c && c.bottom - c.top > 4) return c;
      }
    } catch { /* mid-update: the layout cannot be read; the line stands in until the measure that follows */ }
    return null;
  };
  const first = rowAt(from, 1), last = rowAt(Math.max(from, to), -1) ?? first;
  const lineTop = view.documentTop + line.top, lineBottom = view.documentTop + line.bottom;
  // A row at the line's own edge takes the edge, with its padding, so the card touches the line; a row inside a tall wrapped line keeps its own.
  const edgeTop = first && first.top - lineTop > first.bottom - first.top ? first.top : lineTop;
  const edgeBottom = last && lineBottom - last.bottom > last.bottom - last.top ? last.bottom : lineBottom;
  // The inset is on the line, not on the content: the text begins there, and the margin before it holds the tiles.
  let lineDom: Element = view.contentDOM;
  try {
    const node = view.domAtPos(Math.min(from, view.state.doc.length)).node;
    lineDom = (node instanceof Element ? node : node.parentElement)?.closest('.cm-line') ?? view.contentDOM.querySelector('.cm-line') ?? view.contentDOM;
  } catch { /* mid-update: the first line's inset is the same one */ lineDom = view.contentDOM.querySelector('.cm-line') ?? view.contentDOM; }
  const inset = parseFloat(getComputedStyle(lineDom).paddingLeft) || 0;
  return { left: lineDom.getBoundingClientRect().left + inset, top: edgeTop, bottom: edgeBottom };
}

class Shell {
  dom: HTMLElement | null = null;
  private shown: Shown | null = null;
  private body: PopoverBody | null = null;
  private sheetHeight = 0;
  // Which side of its row the card hangs on, kept while the row stays where it is: a card that grows (its picture loads, then its frames) must not hop to the other side under a pointer on its way to the picture.
  private side: { up: boolean; row: string } | null = null;
  private opened = 0;
  private resize: ResizeObserver | null = null;
  private readonly onScroll = () => this.place();
  private disarm: (() => void) | null = null;

  constructor(private view: EditorView) {
    view.scrollDOM.addEventListener('scroll', this.onScroll);
    view.dom.ownerDocument.defaultView?.addEventListener('resize', this.onScroll);
  }

  update(u: ViewUpdate): void {
    const next = u.state.field(popoverField);
    if (next?.key !== this.shown?.key) {
      this.teardown();
      this.shown = next;
      if (next) this.build(next);
    } else if (next && this.shown) {
      const modeChanged = next.mode !== this.shown.mode;
      this.shown = next;
      if (modeChanged) this.mark(next);
      if (u.docChanged || u.transactions.some((tr) => tr.effects.some((e) => e.is(refsResolvedEffect)))) this.body?.refresh?.();
    }
    // The row is read from the layout, which an update forbids: the card is placed once that is done, never from a guess.
    if (this.shown) {
      this.view.requestMeasure({
        key: this,
        read: () => this.shown && embedAnchor(this.view, this.shown.from, this.shown.to),
        write: (a) => { if (a) this.place(a); if (this.dom) this.dom.style.opacity = ''; },
      });
    }
  }

  /** The doc coordinate where the body's object starts, now. */
  private from = (): number => this.view.state.field(popoverField, false)?.from ?? 0;

  private mark(s: Shown): void {
    if (!this.dom) return;
    this.dom.dataset.mode = s.mode;
    if (s.mode === 'pinned') {
      if (!this.dom.contains(this.dom.ownerDocument.activeElement)) this.dom.focus({ preventScroll: true });
      this.armDismiss(this.dom, s);
    }
  }

  /** A pinned popover closes on any press outside it, a press in the preview, or the window losing focus; a press on its own tile is that tile's to answer. */
  private armDismiss(dom: HTMLElement, s: Shown): void {
    if (this.disarm) return;
    const doc = dom.ownerDocument;
    this.disarm = armOutsideDismiss({
      inside: [dom],
      allow: (el) => !!s.door?.(el),
      covers: [],
      // Focus moving into the popover's own frame is not leaving.
      suppressBlur: () => doc.activeElement?.tagName === 'IFRAME' && dom.contains(doc.activeElement),
      onDismiss: () => { this.disarm = null; closePopover(this.view); },
    });
  }

  private build(s: Shown): void {
    const doc = this.view.dom.ownerDocument;
    const dom = doc.createElement('div');
    dom.className = 'moss-popover';
    dom.setAttribute('role', 'dialog');
    dom.setAttribute('aria-label', s.title);
    dom.tabIndex = -1;
    const head = dom.appendChild(doc.createElement('header'));
    head.className = 'moss-popover-head';
    const title = head.appendChild(doc.createElement('span'));
    title.className = 'moss-popover-title';
    title.textContent = s.title;
    const label = head.appendChild(doc.createElement('span'));
    label.className = 'moss-popover-kind';
    label.textContent = s.label;
    const button = (cls: string, text: string, run: () => void) => {
      const b = head.appendChild(doc.createElement('button'));
      b.type = 'button';
      b.className = `moss-popover-btn ${cls}`;
      b.textContent = text;
      b.addEventListener('click', run);
      return b;
    };
    if (s.open) button('moss-popover-open', t('reference.open'), s.open);
    button('moss-popover-done', t('popover.done'), () => closePopover(this.view));
    const body = dom.appendChild(doc.createElement('div'));
    body.className = 'moss-popover-body';
    this.body = this.view.state.facet(popoverBodies).get(s.kind)?.(this.view, { from: this.from, pinned: () => this.shown?.mode === 'pinned' }) ?? null;
    if (this.body) body.appendChild(this.body.dom);
    dom.addEventListener('pointerdown', () => { if (this.shown?.mode === 'peek') this.view.dispatch({ effects: pin.of(null) }); });
    dom.addEventListener('keydown', (e) => {
      if (e.key !== 'Escape' || e.isComposing) return;
      e.preventDefault();
      e.stopPropagation();
      closePopover(this.view);
    });
    // Unseen, not hidden (a hidden element takes no focus), until its row has been measured.
    dom.style.opacity = '0';
    dom.dataset.placement = narrow(this.view) ? 'sheet' : 'below';
    // A sheet is known without a row: the room for it is made in the next frame, which reads its height.
    mountOverlay(dom);
    this.dom = dom;
    // A picture that loads after the card is placed grows what it holds, which a capped card does not show as a size of its own: place again so it still fits.
    const win = doc.defaultView, RO = win?.ResizeObserver;
    if (RO) { this.resize = new RO(() => win?.requestAnimationFrame(() => this.place())); this.resize.observe(dom); if (this.body) this.resize.observe(this.body.dom); }
    this.mark(s);
    if (narrow(this.view)) this.makeRoom(s);
  }

  /** The sheet covers the bottom of the editor: scroll the object's line above it. */
  private makeRoom(s: Shown): void {
    const token = ++this.opened;
    this.view.dom.ownerDocument.defaultView?.requestAnimationFrame(() => {
      if (token !== this.opened || !this.dom) return;
      this.sheetHeight = this.dom.offsetHeight;
      this.view.dispatch({ effects: EditorView.scrollIntoView(s.from, { y: 'nearest', yMargin: GAP }) });
    });
  }

  margin(): number { return this.shown && this.dom && narrow(this.view) ? this.sheetHeight : 0; }

  private place(measured?: Anchor): void {
    const s = this.shown, dom = this.dom;
    if (!s || !dom) return;
    const sheet = narrow(this.view);
    dom.dataset.placement = sheet ? 'sheet' : 'below';
    if (sheet) { dom.style.left = dom.style.top = dom.style.maxHeight = ''; return; }
    const win = this.view.dom.ownerDocument.defaultView!;
    const a = s.anchor?.(this.view) ?? measured ?? embedAnchor(this.view, s.from, s.to);
    const body = dom.querySelector<HTMLElement>('.moss-popover-body');
    // The cap stays set, so the body keeps its scroll; what the card would be uncapped is what it shows plus what it hides.
    const natural = dom.offsetHeight + (body ? body.scrollHeight - body.clientHeight : 0);
    const w = dom.offsetWidth;
    // Never left of the text: the margin holds the tiles, which must stay visible and clickable.
    const left = Math.max(GAP, Math.min(a.left, visibleWidth() - w - GAP));
    const below = win.innerHeight - a.bottom - GAP, above = a.top - GAP;
    const row = `${Math.round(a.top)}:${Math.round(a.bottom)}:${win.innerHeight}`;
    // Judged by what a card with its picture and frames usually takes, not by what it holds before they arrive.
    const wanted = Math.max(natural, 2 * MIN_HEIGHT);
    if (this.side?.row !== row) this.side = { up: wanted > below && above > below, row };
    const up = this.side.up;
    // A row near an edge leaves little room: the card keeps a usable height and overlaps its row rather than vanish.
    const room = Math.max(MIN_HEIGHT, Math.min(up ? above : below, win.innerHeight * 0.45));
    const h = Math.min(natural, room);
    dom.style.maxHeight = `${h}px`;
    if (up) dom.dataset.placement = 'above';
    // Touching the row, with no gap, so a pointer crossing from one to the other is never over neither.
    const top = Math.max(GAP, Math.min(up ? a.top - h : a.bottom, win.innerHeight - h - GAP));
    dom.style.left = `${left}px`;
    dom.style.top = `${top}px`;
  }

  private teardown(): void {
    this.disarm?.();
    this.disarm = null;
    const wasFocused = !!this.dom && (this.dom.contains(this.dom.ownerDocument.activeElement));
    this.body?.destroy?.();
    this.body = null;
    this.resize?.disconnect();
    this.resize = null;
    this.dom?.remove();
    this.dom = null;
    this.sheetHeight = 0;
    this.side = null;
    this.opened++;
    // Focus returns to the text it came from, not to the page behind a closed panel.
    if (wasFocused) this.view.focus();
  }

  destroy(): void {
    this.view.scrollDOM.removeEventListener('scroll', this.onScroll);
    this.view.dom.ownerDocument.defaultView?.removeEventListener('resize', this.onScroll);
    this.teardown();
  }
}

const shellPlugin = ViewPlugin.fromClass(Shell);

/** Escape closes the open popover; with none open the key goes on to whatever else wants it. */
const escapeKey = Prec.highest(keymap.of([{
  key: 'Escape',
  run: (view) => {
    if (!popoverState(view)) return false;
    closePopover(view);
    return true;
  },
}]));

export function popoverShellExtension(): Extension {
  return [
    popoverField,
    shellPlugin,
    escapeKey,
    EditorView.scrollMargins.of((view) => {
      const bottom = view.plugin(shellPlugin)?.margin() ?? 0;
      return bottom ? { bottom } : null;
    }),
  ];
}
