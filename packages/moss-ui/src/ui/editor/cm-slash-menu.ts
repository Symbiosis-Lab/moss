/**
 * The insert menu for shortcode and block command insertion.
 * A `/` typed on an empty line, the margin `+` (cm/insert-plus.ts) and the
 * insert shortcut all put the same pending `/` on the line (cm/pending-insert.ts):
 * the letters typed next filter the menu, nothing reaches the file while it is
 * pending, and choosing a row replaces the whole `/query` with the row's insert.
 * A `/` anywhere else is plain text.
 *
 * Architecture notes:
 * - coordsAtPos() MUST NOT be called inside ViewPlugin.update() — throws
 *   "Reading the editor layout isn't allowed during an update". Use requestMeasure().
 * - Menu DOM uses position:fixed (editor container has overflow:auto — clips absolute).
 * - ViewPlugin constructor reads from view.state directly (ViewUpdate private constructor).
 */

// popup-dismiss: closes when the pending range ends (Escape, the caret leaving, a key that cannot belong to a name) and on editor blur (slashBlurHandler); never anchored away from the text.
import { EditorView, ViewPlugin, ViewUpdate, keymap } from '@codemirror/view';
import { Extension, Facet, Prec, StateEffect, StateField, type EditorState } from '@codemirror/state';
import { collectShortcodeBlocks, flattenBlocks, shortcodeBlockField } from '@symbiosis-lab/moss-syntax/cm6';
import {
  SLASH_CATALOG, applyShortcodeTemplate, menuMeta, specLabel,
  type SlashCommandSpec,
} from './cm-shortcode-catalog.js';
import { beginPending, cancelPending, commitPending, pendingInsertExtension, pendingKept, pendingOf, pendingQuery } from './cm/pending-insert.js';
import { narrow } from './cm/embed/popover/popover-shell.js';
import { insertAllowed } from './cm/fence-insert.js';
import { mediaHooksFacet, pickAndInsert } from './cm/media-insert.js';
import { suppressTooltips } from "../components/tooltip";
import { t } from "../i18n/index";
import { INSERT_KEY } from "../utils/kbd-label";
import { onMossSignal } from "../utils/moss-events";

// ── State ───────────────────────────────────────────────────────────────

export interface SlashMenuState {
  active: boolean;
  selectedIndex: number;
}

const CLOSED: SlashMenuState = { active: false, selectedIndex: 0 };

// Exported for unit tests (activating the menu state in a test view).
export const setSlashMenu = StateEffect.define<SlashMenuState>();

// Exported for unit tests (asserting active state after close).
export const slashMenuField = StateField.define<SlashMenuState>({
  create: () => CLOSED,
  update(val, tr) {
    for (const e of tr.effects) {
      if (e.is(setSlashMenu)) return e.value;
    }
    return val;
  },
});

// ── Helpers ─────────────────────────────────────────────────────────────

/** The innermost block named `name` whose body holds `pos`, for the entries that only make sense there. */
function insideBlock(state: EditorState, pos: number, name: string): boolean {
  if (!state.field(shortcodeBlockField, false)) return false;
  return flattenBlocks(collectShortcodeBlocks(state)).some(
    (b) => b.name === name && pos > state.doc.lineAt(b.from).to && pos <= b.closeFrom,
  );
}

/** 0 when a term starts with the query, 1 when it holds it, null when nothing does. */
function matchRank(spec: SlashCommandSpec, q: string): number | null {
  const terms = [spec.name, specLabel(spec), ...menuMeta(spec).aliases].map((w) => w.toLowerCase());
  if (terms.some((w) => w.startsWith(q))) return 0;
  return terms.some((w) => w.includes(q)) ? 1 : null;
}

/** Whether the page being edited is its folder's home, the tree's own election: there `![[./]]` lists that folder. Read live, as the open file changes. */
export const ownFolderPage = Facet.define<() => boolean, () => boolean>({ combine: (all) => () => all.some((f) => f()) });

/** Whether the bottom bar, which carries Heading and Quote, is in this editor; where it is not, Heading stays on the first screen. */
export const formatBarPresent = Facet.define<boolean, boolean>({ combine: (all) => all.some(Boolean) });

/** Rows on the first screen, context rows included. */
const FIRST_SCREEN = 7;
/** Context rows at most. */
const CONTEXT_ROWS = 2;

/**
 * What the menu lists. An empty query shows the first screen: the rows that
 * belong where the caret is (a grid's cell, a button group's button, a folder page's
 * own listing; a gallery's picture is already the first fixed row), then the fixed few, no more than seven in
 * all. A query lists matches on name, label and aliases, best first, over every
 * row the caret's place allows.
 */
export function menuRows(state: EditorState, query: string, at = state.selection.main.head): SlashCommandSpec[] {
  const folder = state.facet(ownFolderPage)();
  const offered = SLASH_CATALOG.filter((s) => {
    const within = menuMeta(s).within;
    return !within || (within === 'folder' ? folder : insideBlock(state, at, within));
  });
  const q = query.toLowerCase();
  if (q) {
    return offered
      .map((spec) => ({ spec, rank: matchRank(spec, q) }))
      .filter((m): m is { spec: SlashCommandSpec; rank: number } => m.rank !== null)
      .sort((a, b) => a.rank - b.rank)
      .map(({ spec }) => spec);
  }
  const bar = state.facet(formatBarPresent);
  const lead = offered.filter((s) => menuMeta(s).within).slice(0, CONTEXT_ROWS);
  const first = offered
    .filter((s) => !lead.includes(s) && menuMeta(s).first !== undefined && !(bar && menuMeta(s).inBar))
    .sort((a, b) => menuMeta(a).first! - menuMeta(b).first!);
  return [...lead, ...first].slice(0, FIRST_SCREEN);
}


/**
 * Insert the selected command in place of the pending filter, through the
 * path the row already uses:
 * - picker row: the host's picker, then what it returns
 * - shortcode: applyShortcodeTemplate (snippet with tab stops)
 * - block command: spec.apply() (plain dispatch, no Tab-stop conflicts)
 * Exported for unit tests.
 */
export function applyInsert(view: EditorView, spec: SlashCommandSpec): Promise<void> | void {
  view.dispatch({ effects: setSlashMenu.of(CLOSED) });
  const picker = menuMeta(spec)?.picker;
  const hooks = view.state.facet(mediaHooksFacet);
  // A picker row writes nothing until the pick: the new line's newline goes in with the embed.
  commitPending(view, picker && hooks ? '' : pendingKept(view.state));
  const at = view.state.selection.main.head;
  if (picker && hooks) {
    view.focus();
    return pickAndInsert(view, picker, hooks).catch((err) => console.error('media pick failed', err));
  }
  if (spec.kind === 'block') {
    spec.apply(view, at, at);
  } else {
    applyShortcodeTemplate(view, spec, at, at, { fencePrefix: true });
  }
  view.focus();
}

/** Closes the menu without a choice: the typed words stay as plain text, and nothing is left when none were typed. */
export function closeInsertMenu(view: EditorView): void {
  view.dispatch({ effects: setSlashMenu.of(CLOSED) });
  cancelPending(view);
}

// ── ViewPlugin ──────────────────────────────────────────────────────────

/** The bottom of the screen a software keyboard covers. */
const keyboardHeight = (): number => {
  const vv = window.visualViewport;
  return vv ? Math.max(0, Math.round(window.innerHeight - vv.offsetTop - vv.height)) : 0;
};

class SlashMenuPlugin {
  private dom: HTMLElement | null = null;
  /** How much of the editor's bottom the sheet and the keyboard under it cover. */
  covered = 0;
  private readonly onViewport = () => { if (this.dom) this.scheduleMeasure(); };

  constructor(private view: EditorView) {
    window.visualViewport?.addEventListener('resize', this.onViewport);
    // Read initial state directly — do NOT call this.update(plainObject)
    // ViewUpdate has a private constructor and cannot be created from plain objects.
    const state = view.state.field(slashMenuField);
    if (state.active) {
      this.renderMenu(state);
      this.scheduleMeasure();
    }
  }

  update(update: ViewUpdate) {
    const prev = update.startState.field(slashMenuField);
    const curr = update.state.field(slashMenuField);

    if (!curr.active) {
      this.hideMenu();
      return;
    }

    // The pending range ends on its own (Escape, the caret leaving, a key that cannot belong to a name): the menu follows.
    // Dispatching from inside update() is a CM6 anti-pattern, so defer it.
    if (!pendingOf(update.state)) {
      queueMicrotask(() => update.view.dispatch({ effects: setSlashMenu.of(CLOSED) }));
      return;
    }

    // No row matches what was typed: it is a sentence, so it ends the insert and stays as ordinary text.
    if (!update.view.composing && menuRows(update.state, pendingQuery(update.state)).length === 0) {
      queueMicrotask(() => closeInsertMenu(update.view));
      return;
    }

    if (curr.selectedIndex !== 0 && pendingQuery(update.state) !== pendingQuery(update.startState)) {
      queueMicrotask(() => update.view.dispatch({ effects: setSlashMenu.of({ ...curr, selectedIndex: 0 }) }));
      return;
    }

    if (prev !== curr || update.docChanged || update.geometryChanged || update.viewportChanged) {
      this.renderMenu(curr);
      this.scheduleMeasure();
    }
  }

  private scheduleMeasure() {
    // coordsAtPos() is safe in requestMeasure's read phase (not in update())
    this.view.requestMeasure({
      read: (view) => {
        const state = view.state.field(slashMenuField);
        if (!state.active) return null;
        const pending = pendingOf(view.state);
        const coords = pending ? view.coordsAtPos(pending.from + pending.open.length) : null;
        if (!coords) return null;
        // Measure the menu's own width HERE (read phase); reading layout in the
        // write phase would force an extra reflow.
        return { coords, menuW: this.dom ? this.dom.offsetWidth : 0 };
      },
      write: (data) => {
        if (!this.dom || !data) return;
        const { coords, menuW } = data;
        const MARGIN = 8;
        if (narrow(this.view)) { this.placeSheet(); return; }
        this.covered = 0;
        delete this.dom.dataset.placement;
        const vh = window.innerHeight;
        const vw = window.innerWidth;
        const spaceBelow = vh - coords.bottom - MARGIN;
        const spaceAbove = coords.top - MARGIN;
        // position:fixed → viewport coordinates. Prefer below the "/"; flip
        // above only when below is cramped AND above has more room. Either way,
        // cap max-height to the chosen gap so the menu stays inside the editor
        // viewport and SCROLLS (overflow-y:auto) instead of being clipped by the
        // window edge. Inline max-height overrides the CSS 60vh fallback.
        const placeAbove = spaceBelow < 180 && spaceAbove > spaceBelow;
        if (placeAbove) {
          this.dom.style.top = 'auto';
          this.dom.style.bottom = `${vh - coords.top + 4}px`;
          this.dom.style.maxHeight = `${Math.max(0, spaceAbove)}px`;
        } else {
          this.dom.style.bottom = 'auto';
          this.dom.style.top = `${coords.bottom + 4}px`;
          this.dom.style.maxHeight = `${Math.max(0, spaceBelow)}px`;
        }
        // Keep the menu within the viewport horizontally too.
        this.dom.style.left = `${Math.max(MARGIN, Math.min(coords.left, vw - menuW - MARGIN))}px`;
        // Keep the arrow-highlighted item visible as the user navigates a list
        // that overflows the capped height.
        this.dom.querySelector<HTMLElement>('.is-active')
          ?.scrollIntoView({ block: 'nearest' });
      },
    });
  }

  private placeSheet(): void {
    const dom = this.dom!;
    const keyboard = keyboardHeight();
    dom.dataset.placement = 'sheet';
    dom.style.top = dom.style.left = dom.style.maxHeight = '';
    dom.style.bottom = `${keyboard}px`;
    dom.querySelector<HTMLElement>('.is-active')?.scrollIntoView({ block: 'nearest' });
    const covered = keyboard + dom.offsetHeight;
    if (covered === this.covered) return;
    this.covered = covered;
    // The line being typed on stays above the sheet. A measure's write phase may not dispatch.
    requestAnimationFrame(() => {
      if (!this.dom) return;
      this.view.dispatch({ effects: EditorView.scrollIntoView(this.view.state.selection.main.head, { y: 'nearest', yMargin: 8 }) });
    });
  }

  private releaseTooltips: (() => void) | null = null;

  private renderMenu(state: SlashMenuState) {
    const rows = menuRows(this.view.state, pendingQuery(this.view.state));
    if (rows.length === 0) { this.hideMenu(); return; }

    if (!this.dom) {
      this.dom = document.createElement('div');
      this.dom.className = 'cm-slash-menu moss-menu';
      document.body.appendChild(this.dom); // body for fixed positioning
      // `--z-overlay` — above a `--z-popup` tooltip. Opening on a keystroke is
      // no protection: nothing dismisses a tooltip on a keypress but Escape,
      // so one parked under a stationary pointer survives typing "/", and
      // re-crossing any editor-chrome trigger while the menu is up re-fires
      // `mouseover` underneath it.
      this.releaseTooltips = suppressTooltips(this.dom);
    }

    this.dom.innerHTML = '';
    rows.forEach((item, i) => {
      const active = i === state.selectedIndex;
      const el = document.createElement('div');
      el.className = 'cm-slash-menu-item moss-menu-row' + (active ? ' is-active' : '');
      el.dataset.name = item.name;

      const label = document.createElement('span');
      label.className = 'cm-slash-menu-item-label';
      label.textContent = specLabel(item);
      el.append(label);

      // Only the highlighted row shows the syntax it writes.
      if (active) {
        const writes = document.createElement('span');
        writes.className = 'cm-slash-menu-item-writes';
        writes.textContent = menuMeta(item).writes;
        el.append(writes);
      }
      el.addEventListener('mousedown', (e) => {
        e.preventDefault();
        applyInsert(this.view, item);
      });
      this.dom!.appendChild(el);
    });
  }

  private hideMenu() {
    if (this.dom) { this.dom.remove(); this.dom = null; }
    this.covered = 0;
    this.releaseTooltips?.();
    this.releaseTooltips = null;
  }

  destroy() {
    window.visualViewport?.removeEventListener('resize', this.onViewport);
    this.hideMenu();
  }
}

// ── Input handler ───────────────────────────────────────────────────────

/** Puts the pending `/` at `at` (after `lead`, a newline for a new line below) and opens the menu on it. */
function openSlash(view: EditorView, from: number, to: number, lead: string, typed: boolean): boolean {
  const opened = beginPending(view, from, to, lead + '/', '', 'slash', { lead, typed });
  if (opened) view.dispatch({ effects: setSlashMenu.of({ active: true, selectedIndex: 0 }) });
  return opened;
}

/** The insert shortcut and the margin `+`: put the pending `/` on the caret's empty line, or on a new line below a text line; close the menu when open. */
export function toggleInsertMenu(view: EditorView): boolean {
  if (view.state.field(slashMenuField).active) { closeInsertMenu(view); return true; }
  const { head } = view.state.selection.main;
  const line = view.state.doc.lineAt(head);
  if (!insertAllowed(view.state, head)) return true;
  if (line.text.trim() === '') openSlash(view, head, head, '', false);
  else openSlash(view, line.to, line.to, '\n', false);
  return true;
}

/** `/` typed on an empty line opens the menu; typed anywhere else, in code or front matter, or while an input method composes, it is a character. */
const slashTrigger = EditorView.inputHandler.of((view, from, to, text) => {
  if (text !== '/' || view.composing || from !== to) return false;
  const line = view.state.doc.lineAt(from);
  if (line.text.trim() !== '' || !insertAllowed(view.state, from)) return false;
  return openSlash(view, from, to, '', true);
});

// ── Keyboard handler ────────────────────────────────────────────────────

/**
 * Menu navigation keys. Implemented as a KEYMAP (not domEventHandlers) and
 * wrapped in Prec.highest by slashMenuExtension() so ArrowUp/Down/Enter beat
 * CM6's default cursor keymap when the menu is showing options. Each `run`
 * returns false when the menu is not showing options, so normal Arrow/Enter/
 * Escape behaviour is preserved. Escape only needs the menu to be active (so a
 * menu showing no matches can still be cancelled).
 */
function slashKeyHandler(): Extension {
  // The active state IFF the menu is showing options (has items). Returns null
  // otherwise, so the binding falls through to the default keymap.
  const shownState = (view: EditorView): SlashMenuState | null => {
    const state = view.state.field(slashMenuField);
    if (!state.active || menuRows(view.state, pendingQuery(view.state)).length === 0) return null;
    return state;
  };
  return keymap.of([
    { key: INSERT_KEY, run: toggleInsertMenu },
    {
      key: 'ArrowDown',
      run: (view) => {
        const state = shownState(view);
        if (!state) return false;
        const items = menuRows(view.state, pendingQuery(view.state));
        view.dispatch({ effects: setSlashMenu.of({
          ...state, selectedIndex: Math.min(state.selectedIndex + 1, items.length - 1),
        }) });
        return true;
      },
    },
    {
      key: 'ArrowUp',
      run: (view) => {
        const state = shownState(view);
        if (!state) return false;
        view.dispatch({ effects: setSlashMenu.of({
          ...state, selectedIndex: Math.max(state.selectedIndex - 1, 0),
        }) });
        return true;
      },
    },
    {
      key: 'Enter',
      run: (view) => {
        const state = shownState(view);
        if (!state) return false;
        const selected = menuRows(view.state, pendingQuery(view.state))[state.selectedIndex];
        if (selected) applyInsert(view, selected);
        return true;
      },
    },
    {
      key: 'Escape',
      run: (view) => {
        if (!view.state.field(slashMenuField).active) return false;
        closeInsertMenu(view);
        return true;
      },
    },
  ]);
}

// ── Blur handler ────────────────────────────────────────────────────────

/**
 * When the editor loses focus while the menu is open (e.g. the user clicks
 * outside the editor), close it, keeping the typed words as text. Clicking a menu item does NOT blur — the item's mousedown calls
 * preventDefault — so this never fires for a real selection.
 */
function slashBlurHandler(): Extension {
  return EditorView.domEventHandlers({
    blur(_e, view) {
      if (!view.state.field(slashMenuField).active) return false;
      // Defer: mutating the doc synchronously during the blur event is unsafe.
      queueMicrotask(() => closeInsertMenu(view));
      return false;
    },
  });
}

const slashMenuPlugin = ViewPlugin.fromClass(SlashMenuPlugin);

export function slashMenuExtension(): Extension {
  return [
    slashMenuField,
    pendingInsertExtension,
    slashTrigger,
    // Prec.highest so ArrowUp/Down/Enter/Escape reach the menu BEFORE CM6's
    // default keymap (registered earlier in the editor's extension array via
    // minimalSetup), which would otherwise move the cursor and dismiss the menu.
    Prec.highest(slashKeyHandler()),
    slashBlurHandler(),
    slashMenuPlugin,
    EditorView.scrollMargins.of((view) => {
      const bottom = view.plugin(slashMenuPlugin)?.covered ?? 0;
      return bottom ? { bottom } : null;
    }),
  ];
}

/** The app menu's Insert item (`menu:edit-insert`): answered in the focused webview only. */
export function initInsertMenu(run: () => void): () => void {
  const off = onMossSignal('menu:edit-insert', () => { if (document.hasFocus()) run(); });
  return () => { void off.then((fn) => fn()); };
}
