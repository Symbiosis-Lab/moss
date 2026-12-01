/**
 * The insert menu for shortcode and block command insertion.
 * The margin `+` (cm/insert-plus.ts) and the insert shortcut open a floating
 * menu on a provisional '/query' line; selecting inserts the appropriate syntax.
 * Typing '/' does not open it.
 *
 * Architecture notes:
 * - coordsAtPos() MUST NOT be called inside ViewPlugin.update() — throws
 *   "Reading the editor layout isn't allowed during an update". Use requestMeasure().
 * - Menu DOM uses position:fixed (editor container has overflow:auto — clips absolute).
 * - ViewPlugin constructor reads from view.state directly (ViewUpdate private constructor).
 */

// popup-dismiss: closes when the caret leaves the '/' trigger and on editor blur (slashBlurHandler); never anchored away from the text.
import { EditorView, ViewPlugin, ViewUpdate, keymap } from '@codemirror/view';
import { Extension, Facet, Prec, StateEffect, StateField, type EditorState } from '@codemirror/state';
import { collectShortcodeBlocks, flattenBlocks, shortcodeBlockField } from '@symbiosis-lab/moss-syntax/cm6';
import {
  SLASH_CATALOG, applyShortcodeTemplate, menuMeta, specLabel,
  type MenuGroup, type SlashCommandSpec,
} from './cm-shortcode-catalog.js';
import { pendingInsertExtension } from './cm/pending-insert.js';
import { mediaHooksFacet, pickAndInsert } from './cm/media-insert.js';
import { suppressTooltips } from "../components/tooltip";
import { t } from "../i18n/index";
import { INSERT_KEY } from "../utils/kbd-label";
import { onMossSignal } from "../utils/moss-events";

export type SlashContext = { query: string; from: number } | null;

/**
 * Find the last "/" in lineText that is either at index 0 or immediately
 * preceded by whitespace, is before or at cursorInLine, and whose following
 * text up to cursorInLine contains no whitespace.
 *
 * Returns `{ query, from }` where `from` is the line-relative offset of the "/".
 * Returns null if no valid slash position is found.
 */
export function parseSlashContext(lineText: string, cursorInLine: number): SlashContext {
  // Scan backwards from cursor looking for a valid trigger "/"
  for (let i = cursorInLine - 1; i >= 0; i--) {
    if (lineText[i] !== '/') continue;

    // The slash must be at index 0 or preceded by whitespace
    const prevCh = i > 0 ? lineText[i - 1] : '';
    if (i > 0 && !/\s/.test(prevCh)) {
      // mid-word slash (e.g. "http://", "path/to") — keep scanning left
      // but don't return a context for this slash
      continue;
    }

    // The character right after "/" must not be whitespace (e.g. "/ text" is invalid)
    const afterSlash = lineText[i + 1];
    if (afterSlash !== undefined && /\s/.test(afterSlash)) return null;

    // The text from slash+1 to cursor must not contain whitespace (query can't have spaces)
    const query = lineText.slice(i + 1, cursorInLine);
    if (query.includes(' ') || query.includes('\t')) return null;

    return { query, from: i };
  }

  return null;
}

// ── State ───────────────────────────────────────────────────────────────

export interface SlashMenuState {
  active: boolean;
  query: string;
  triggerFrom: number;
  /** Where the opener's insertion starts (a newline before the '/' when it opened a line); closing deletes from here. */
  openedFrom?: number;
  selectedIndex: number;
}

const CLOSED: SlashMenuState = { active: false, query: '', triggerFrom: 0, selectedIndex: 0 };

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

const GROUP_ORDER: readonly MenuGroup[] = ['pages', 'text', 'media', 'layout', 'forms'];

/** The innermost `:::grid` whose body holds `pos`, for the entries that only make sense there. */
function insideGrid(state: EditorState, pos: number): boolean {
  if (!state.field(shortcodeBlockField, false)) return false;
  return flattenBlocks(collectShortcodeBlocks(state)).some(
    (b) => b.name === 'grid' && pos > state.doc.lineAt(b.from).to && pos <= b.closeFrom,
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

export type MenuRow = { group: MenuGroup } | { spec: SlashCommandSpec };

/**
 * What the menu lists. An empty query shows the six-item first screen, then
 * the rest by group; a context entry (a grid's cell, a folder page's own
 * listing) leads where it applies.
 * A query lists matches on name, label and aliases, best first.
 */
export function menuRows(state: EditorState, query: string, at = state.selection.main.head): MenuRow[] {
  const grid = insideGrid(state, at);
  const folder = state.facet(ownFolderPage)();
  const offered = SLASH_CATALOG.filter((s) => {
    const within = menuMeta(s).within;
    return !within || (within === 'grid' ? grid : folder);
  });
  const q = query.toLowerCase();
  if (q) {
    return offered
      .map((spec) => ({ spec, rank: matchRank(spec, q) }))
      .filter((m): m is { spec: SlashCommandSpec; rank: number } => m.rank !== null)
      .sort((a, b) => a.rank - b.rank)
      .map(({ spec }) => ({ spec }));
  }
  const lead = offered.filter((s) => menuMeta(s).within);
  const first = offered.filter((s) => menuMeta(s).first !== undefined).sort((a, b) => menuMeta(a).first! - menuMeta(b).first!);
  const rows: MenuRow[] = [...lead, ...first].map((spec) => ({ spec }));
  for (const group of GROUP_ORDER) {
    const rest = offered.filter((s) => menuMeta(s).group === group && !lead.includes(s) && !first.includes(s));
    if (rest.length) rows.push({ group }, ...rest.map((spec) => ({ spec })));
  }
  return rows;
}

function filteredItems(state: EditorState, query: string): SlashCommandSpec[] {
  return menuRows(state, query).flatMap((r) => ('spec' in r ? [r.spec] : []));
}

/**
 * Insert the selected command through the appropriate path:
 * - shortcode: applyShortcodeTemplate (snippet with tab stops)
 * - block command: spec.apply() (plain dispatch, no Tab-stop conflicts)
 * Exported for unit tests.
 */
export function applyInsert(view: EditorView, spec: SlashCommandSpec, state: SlashMenuState): Promise<void> | void {
  const triggerTo = state.triggerFrom + 1 + state.query.length;
  // Close the menu first.
  view.dispatch({ effects: setSlashMenu.of(CLOSED) });
  const picker = menuMeta(spec)?.picker;
  const hooks = view.state.facet(mediaHooksFacet);
  if (picker && hooks) {
    // The host's picker runs after the trigger text is gone, so the caret sits where the line was.
    view.dispatch({ changes: { from: state.triggerFrom, to: triggerTo, insert: '' } });
    view.focus();
    return pickAndInsert(view, picker, hooks).catch((err) => console.error('media pick failed', err));
  }
  if (spec.kind === 'block') {
    spec.apply(view, state.triggerFrom, triggerTo);
  } else {
    // shortcode: existing snippet path
    applyShortcodeTemplate(view, spec, state.triggerFrom, triggerTo, { fencePrefix: true });
  }
  view.focus();
}

/**
 * Close the menu WITHOUT selecting a command, deleting the provisional "/query"
 * trigger text so an abandoned trigger never lands in the document (and the
 * published site). Guarded: only deletes when the span still begins with "/"
 * (defends against position drift). Used by Escape, blur, and cursor-left-context.
 * Exported for unit tests.
 */
export function removeTriggerAndClose(view: EditorView): void {
  const state = view.state.field(slashMenuField);
  if (!state.active) return;
  const from = state.openedFrom ?? state.triggerFrom;
  const to = Math.min(state.triggerFrom + 1 + state.query.length, view.state.doc.length);
  const startsWithSlash = view.state.doc.sliceString(state.triggerFrom, state.triggerFrom + 1) === '/';
  view.dispatch({
    changes: startsWithSlash ? { from, to, insert: '' } : undefined,
    effects: setSlashMenu.of(CLOSED),
    userEvent: 'delete',
  });
}

// ── ViewPlugin ──────────────────────────────────────────────────────────

class SlashMenuPlugin {
  private dom: HTMLElement | null = null;

  constructor(private view: EditorView) {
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

    // Check if cursor moved away from the slash context
    const line = update.state.doc.lineAt(curr.triggerFrom);
    const cursorInLine = update.state.selection.main.head - line.from;
    const ctx = parseSlashContext(line.text, cursorInLine);
    if (!ctx) {
      // The trigger context is gone. If the cursor merely MOVED away (selection
      // changed, doc unchanged) the "/query" is an abandoned trigger → delete it
      // so it never reaches the published site. If the user TYPED something that
      // invalidated the query (docChanged — e.g. a space), that text is now
      // authored content → keep it, just close.
      const abandoned = !update.docChanged;
      // Defer dispatch out of the update cycle — dispatching synchronously from
      // inside ViewPlugin.update() can cause reentrant update loops (CM6 anti-pattern).
      queueMicrotask(() => {
        if (abandoned) removeTriggerAndClose(update.view);
        else update.view.dispatch({ effects: setSlashMenu.of(CLOSED) });
      });
      return;
    }

    // Update query if cursor advanced
    if (ctx.query !== curr.query) {
      queueMicrotask(() => update.view.dispatch({
        effects: setSlashMenu.of({ ...curr, query: ctx.query, selectedIndex: 0 }),
      }));
      return;
    }

    // Re-render if state or geometry changed
    if (prev !== curr || update.geometryChanged || update.viewportChanged) {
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
        const coords = view.coordsAtPos(state.triggerFrom);
        if (!coords) return null;
        // Measure the menu's own width HERE (read phase); reading layout in the
        // write phase would force an extra reflow.
        return { coords, menuW: this.dom ? this.dom.offsetWidth : 0 };
      },
      write: (data) => {
        if (!this.dom || !data) return;
        const { coords, menuW } = data;
        const MARGIN = 8;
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

  private releaseTooltips: (() => void) | null = null;

  private renderMenu(state: SlashMenuState) {
    const rows = menuRows(this.view.state, state.query);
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
    let i = 0;
    for (const row of rows) {
      if ('group' in row) {
        const grp = document.createElement('div');
        grp.className = 'cm-slash-menu-group';
        grp.textContent = t(`insert.group.${row.group}`);
        this.dom.appendChild(grp);
        continue;
      }
      const item = row.spec;
      const el = document.createElement('div');
      el.className = 'cm-slash-menu-item moss-menu-row' + (i++ === state.selectedIndex ? ' is-active' : '');
      el.dataset.name = item.name;

      const label = document.createElement('span');
      label.className = 'cm-slash-menu-item-label';
      label.textContent = specLabel(item);

      const writes = document.createElement('span');
      writes.className = 'cm-slash-menu-item-writes';
      writes.textContent = menuMeta(item).writes;

      el.append(label, writes);
      el.addEventListener('mousedown', (e) => {
        e.preventDefault();
        applyInsert(this.view, item, state);
      });
      this.dom.appendChild(el);
    }
  }

  private hideMenu() {
    if (this.dom) { this.dom.remove(); this.dom = null; }
    this.releaseTooltips?.();
    this.releaseTooltips = null;
  }

  destroy() { this.hideMenu(); }
}

// ── Input handler ───────────────────────────────────────────────────────

/** Type the '/' at `from` (after `lead`) and open the menu on it: the one way in for the margin `+` and the insert shortcut. */
export function openSlashMenu(view: EditorView, from: number, to = from, lead = ''): void {
  const trigger = from + lead.length;
  view.dispatch({
    changes: { from, to, insert: lead + '/' },
    // Place the caret AFTER the inserted "/". Without an explicit selection,
    // CM6 maps the cursor to BEFORE the insertion (default association -1), so
    // the ViewPlugin computes cursorInLine=0, parseSlashContext returns null,
    // and the menu is closed (as "cursor left the slash") before it can render.
    selection: { anchor: trigger + 1 },
    effects: setSlashMenu.of({ active: true, query: '', triggerFrom: trigger, openedFrom: from, selectedIndex: 0 }),
    userEvent: 'input.type',
  });
}

/** The insert shortcut: opens the menu on the caret's line when it is empty, else on a new line below; closes it when open. */
export function toggleInsertMenu(view: EditorView): boolean {
  if (view.state.field(slashMenuField).active) { removeTriggerAndClose(view); return true; }
  const line = view.state.doc.lineAt(view.state.selection.main.head);
  openSlashMenu(view, line.to, line.to, line.text.trim() === '' ? '' : '\n');
  return true;
}

// ── Keyboard handler ────────────────────────────────────────────────────

/**
 * Menu navigation keys. Implemented as a KEYMAP (not domEventHandlers) and
 * wrapped in Prec.highest by slashMenuExtension() so ArrowUp/Down/Enter beat
 * CM6's default cursor keymap when the menu is showing options. Each `run`
 * returns false when the menu is not showing options, so normal Arrow/Enter/
 * Escape behaviour is preserved. Escape only needs the menu to be active (so a
 * menu showing no matches can still be cancelled + its "/" removed).
 */
function slashKeyHandler(): Extension {
  // The active state IFF the menu is showing options (has items). Returns null
  // otherwise, so the binding falls through to the default keymap.
  const shownState = (view: EditorView): SlashMenuState | null => {
    const state = view.state.field(slashMenuField);
    if (!state.active || filteredItems(view.state, state.query).length === 0) return null;
    return state;
  };
  return keymap.of([
    { key: INSERT_KEY, run: toggleInsertMenu },
    {
      key: 'ArrowDown',
      run: (view) => {
        const state = shownState(view);
        if (!state) return false;
        const items = filteredItems(view.state, state.query);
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
        const selected = filteredItems(view.state, state.query)[state.selectedIndex];
        if (selected) applyInsert(view, selected, state);
        return true;
      },
    },
    {
      key: 'Escape',
      run: (view) => {
        if (!view.state.field(slashMenuField).active) return false;
        removeTriggerAndClose(view);
        return true;
      },
    },
  ]);
}

// ── Blur handler ────────────────────────────────────────────────────────

/**
 * When the editor loses focus while the menu is open (e.g. the user clicks
 * outside the editor), treat it as an abandoned trigger and remove the
 * "/query". Clicking a menu item does NOT blur — the item's mousedown calls
 * preventDefault — so this never fires for a real selection.
 */
function slashBlurHandler(): Extension {
  return EditorView.domEventHandlers({
    blur(_e, view) {
      if (!view.state.field(slashMenuField).active) return false;
      // Defer: mutating the doc synchronously during the blur event is unsafe.
      queueMicrotask(() => removeTriggerAndClose(view));
      return false;
    },
  });
}

export function slashMenuExtension(): Extension {
  return [
    slashMenuField,
    pendingInsertExtension,
    // Prec.highest so ArrowUp/Down/Enter/Escape reach the menu BEFORE CM6's
    // default keymap (registered earlier in the editor's extension array via
    // minimalSetup), which would otherwise move the cursor and dismiss the menu.
    Prec.highest(slashKeyHandler()),
    slashBlurHandler(),
    ViewPlugin.fromClass(SlashMenuPlugin),
  ];
}

/** The app menu's Insert item (`menu:edit-insert`): answered in the focused webview only. */
export function initInsertMenu(run: () => void): () => void {
  const off = onMossSignal('menu:edit-insert', () => { if (document.hasFocus()) run(); });
  return () => { void off.then((fn) => fn()); };
}
