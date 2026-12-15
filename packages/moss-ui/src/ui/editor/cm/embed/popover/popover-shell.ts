// The editor's one popover: an object's panel, anchored to its line. The shell owns what
// every object shares (the anchor, where it sits, Escape, where focus goes, the bottom sheet
// on a narrow screen, one open at a time) and mounts the body the object's kind selects from
// `popoverBodies`. It reads nothing about the objects themselves.

import { EditorView, ViewPlugin, keymap, type ViewUpdate } from '@codemirror/view';
import { Facet, MapMode, Prec, StateEffect, StateField, type Extension } from '@codemirror/state';
import { t } from '../../../../i18n/index';
import { caretRect, mountOverlay, placeOverlay, type PlacedOverlay } from '../../../../shared/overlay-layer';

/** At or under this width a popover, and the insert menu, is a sheet from the bottom of the screen. */
export const SHEET_BREAKPOINT = 560;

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
  anchor?: (view: EditorView) => { left: number; top: number; bottom: number };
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

/** The screen decides, not the frame: an editor framed narrow on a wide screen keeps its dropdowns. */
export const narrow = (view: EditorView): boolean => {
  const win = view.dom.ownerDocument.defaultView;
  const query = `(max-width: ${SHEET_BREAKPOINT}px)`;
  try {
    return !!win?.top?.matchMedia(query).matches;
  } catch {
    return !!win?.matchMedia?.(query).matches;
  }
};

const GAP = 8;

class Shell {
  dom: HTMLElement | null = null;
  private placed: PlacedOverlay | null = null;
  private shown: Shown | null = null;
  private body: PopoverBody | null = null;
  private sheetHeight = 0;
  private opened = 0;
  private readonly onScroll = () => this.place();
  private readonly onOutside = (e: PointerEvent) => {
    const s = this.shown;
    if (!s || s.mode !== 'pinned' || !this.dom) return;
    const el = e.target as Element;
    if (this.dom.contains(el) || s.door?.(el)) return;
    closePopover(this.view);
  };

  constructor(private view: EditorView) {
    view.scrollDOM.addEventListener('scroll', this.onScroll);
    view.dom.ownerDocument.defaultView?.addEventListener('resize', this.onScroll);
    view.dom.ownerDocument.addEventListener('pointerdown', this.onOutside, true);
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
      if (u.docChanged) this.body?.refresh?.();
    }
    if (this.shown) this.place();
  }

  /** The doc coordinate where the body's object starts, now. */
  private from = (): number => this.view.state.field(popoverField, false)?.from ?? 0;

  private mark(s: Shown): void {
    if (!this.dom) return;
    this.dom.dataset.mode = s.mode;
    if (s.mode === 'pinned' && !this.dom.contains(this.dom.ownerDocument.activeElement)) this.dom.focus({ preventScroll: true });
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
    mountOverlay(dom);
    this.dom = dom;
    this.mark(s);
    this.place();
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

  private place(): void {
    const dom = this.dom;
    if (!this.shown || !dom) return;
    if (narrow(this.view)) {
      this.unplace();
      dom.dataset.placement = 'sheet';
      dom.style.left = dom.style.top = '';
      return;
    }
    delete dom.dataset.placement;
    if (this.placed) this.placed.update();
    // Touching the line, with no gap, so a pointer crossing from one to the other is never over neither.
    else this.placed = placeOverlay(dom, this.anchor, 'bottom', { align: 'start', gap: 0 });
  }

  private anchor = (): DOMRect => {
    const s = this.shown!;
    const line = this.view.lineBlockAt(s.from);
    const at = s.anchor?.(this.view) ?? {
      left: this.view.contentDOM.getBoundingClientRect().left + (parseFloat(getComputedStyle(this.view.contentDOM).paddingLeft) || 0),
      top: this.view.documentTop + line.top,
      bottom: this.view.documentTop + line.bottom,
    };
    return caretRect({ ...at, left: at.left - 12 });
  };

  private unplace(): void {
    this.placed?.stop();
    this.placed = null;
  }

  private teardown(): void {
    const wasFocused = !!this.dom && (this.dom.contains(this.dom.ownerDocument.activeElement));
    this.body?.destroy?.();
    this.body = null;
    this.unplace();
    this.dom?.remove();
    this.dom = null;
    this.sheetHeight = 0;
    this.opened++;
    // Focus returns to the text it came from, not to the page behind a closed panel.
    if (wasFocused) this.view.focus();
  }

  destroy(): void {
    this.view.scrollDOM.removeEventListener('scroll', this.onScroll);
    this.view.dom.ownerDocument.defaultView?.removeEventListener('resize', this.onScroll);
    this.view.dom.ownerDocument.removeEventListener('pointerdown', this.onOutside, true);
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
