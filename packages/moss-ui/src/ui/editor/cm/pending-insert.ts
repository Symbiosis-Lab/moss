// A guided insert that is pending until confirmed: `![[▍]]` drawn grey while the
// person picks a target. It is a marked range of the editor's own document, so
// completion, input methods and selection treat it as text, but it stays out of
// the undo history and out of `committedText`, which saving, the preview and the
// preflight read instead of the raw document (CmEditor.getContent). Leaving
// without a choice drops the syntax and keeps the typed words as plain text.

import { Decoration, EditorView, ViewPlugin, keymap, type ViewUpdate } from '@codemirror/view';
import {
  ChangeSet, EditorState, Facet, Prec, StateEffect, StateField, Transaction,
  type Extension, type Transaction as Tr,
} from '@codemirror/state';
import { completionStatus } from '@codemirror/autocomplete';

export type PendingKind = 'wikilink' | 'slash' | 'fence' | 'setting';

/**
 * What differs between the ranges: the keys that end it, whether `]` at the
 * end confirms, who owns Escape and Enter, and what stays in the file for each
 * of the three ways out: a row chosen (`chosen`), words left (`words`, given
 * the typed query) and nothing typed (`words` with an empty query).
 */
interface KindRule {
  /** Whether typed `text` cannot belong to what the range holds (`before` is the query so far) and so ends it. */
  leaves: (text: string, before: string) => boolean;
  confirms: boolean;
  ownsKeys: boolean;
  chosen: (p: Pending) => string;
  words: (p: Pending, query: string) => string;
}
const KINDS: Record<PendingKind, KindRule> = {
  wikilink: { leaves: (text) => BRACKETS.test(text), confirms: true, ownsKeys: true, chosen: () => '', words: (_p, query) => query },
  // The `/` is kept with words, and alone only when the person typed it; the newline a `+` press added stays only for a chosen row.
  slash: {
    leaves: (text) => BRACKETS.test(text), confirms: false, ownsKeys: false,
    chosen: (p) => p.lead,
    words: (p, query) => (query ? p.open + query : p.typed ? '/' : ''),
  },
  // `:::` and the name and settings after it: leaving drops the colons and keeps the words. The first word is a name, so only a name's characters continue it; the settings after a space are free text.
  fence: {
    leaves: (text, before) => text.includes('\n') || (!/\s/.test(before) && !/^[\w:-]$|^ $/.test(text)),
    confirms: false, ownsKeys: false, chosen: () => '', words: (_p, query) => query.replace(/^:+/, ''),
  },
  // A setting being added to a fence: ` key`, kept with its space when left.
  setting: {
    leaves: (text) => !/^[a-z-]$/.test(text), confirms: false, ownsKeys: false,
    chosen: () => '', words: (p, query) => p.open + query,
  },
};
const BRACKETS = /[[\]\n]/;

export interface Pending {
  /** Names this insert for as long as it lasts, wherever other writers move it. */
  id: number;
  from: number;
  to: number;
  open: string;
  close: string;
  kind: PendingKind;
  /** The newline a `slash` range added ahead of its `/` (the menu opened from a text line); part of `open`. */
  lead: string;
  /** Whether the person typed the `/`, rather than a `+` or the shortcut writing it. */
  typed: boolean;
}

/** What stays in the file when a row is chosen: a new line's newline, else nothing. */
export function pendingKept(state: EditorState): string {
  const p = pendingOf(state);
  return p ? KINDS[p.kind].chosen(p) : '';
}

/** What the Create row asks for: a page or a folder named by the typed path. */
export interface PendingCreateRequest { kind: 'page' | 'folder'; target: string }
export type PendingCreateHook = (view: EditorView, request: PendingCreateRequest) => void;

/** The host's create action; the Create rows are offered only where one is installed. */
export const pendingCreateHook = Facet.define<PendingCreateHook, PendingCreateHook | null>({
  combine: (all) => all[0] ?? null,
});

/** The folder the host's create puts a new entry in (project-relative, '' the site folder), or null when unknown. */
export const pendingCreateDestination = Facet.define<() => Promise<string | null>, (() => Promise<string | null>) | null>({
  combine: (all) => all[0] ?? null,
});

/**
 * The hook for a host whose `create` makes the entry for the open page and
 * returns its reference. One choice makes one entry: a second choice for the
 * same insert while the first is in flight does nothing. The confirmed
 * reference replaces the insert unless the person has left it meanwhile.
 */
export function pendingCreateFrom(
  create: (name: string, kind: PendingCreateRequest['kind']) => Promise<string | null | void>,
): PendingCreateHook {
  const inFlight = new Set<number>();
  return (view, { kind, target }) => {
    const id = pendingOf(view.state)?.id;
    if (id === undefined || inFlight.has(id)) return;
    inFlight.add(id);
    const path = target.replace(/\/+$/, '');
    const answered = create(path.slice(path.lastIndexOf('/') + 1), kind)
      .then((reference) => { if (reference && pendingOf(view.state)?.id === id) commitPending(view, reference); })
      .finally(() => inFlight.delete(id));
    const settled: Promise<void> = answered.then(() => {}, () => {}).then(() => {
      if (creating.get(view) === settled) creating.delete(view);
    });
    creating.set(view, settled);
  };
}

const creating = new WeakMap<EditorView, Promise<void>>();

/**
 * While a create chosen for this editor's insert is in flight: resolves once it
 * has answered and its link is in, or after `ms` if it never does, so leaving
 * the page does not end the insert under a link about to arrive. Else null.
 */
export function pendingCreateAnswered(view: EditorView, ms = 5000): Promise<void> | null {
  const answered = creating.get(view);
  if (!answered) return null;
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, ms);
    void answered.then(() => { clearTimeout(timer); resolve(); });
  });
}

let lastPendingId = 0;
const setPending = StateEffect.define<Pending | null>();
const OUTSIDE_HISTORY = Transaction.addToHistory.of(false);

export const pendingField = StateField.define<Pending | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setPending)) return e.value;
    if (!value || !tr.docChanged) return value;
    // Without a closing delimiter, text typed at the end belongs to the range; an outside change there stays outside it.
    const typing = tr.isUserEvent('input.type') || tr.isUserEvent('input.paste');
    const from = tr.changes.mapPos(value.from, 1);
    const to = Math.max(from, tr.changes.mapPos(value.to, value.close || !typing ? -1 : 1));
    const intact = to - from >= value.open.length + value.close.length
      && tr.state.sliceDoc(from, from + value.open.length) === value.open
      && tr.state.sliceDoc(to - value.close.length, to) === value.close;
    return intact ? { ...value, from, to } : null;
  },
  provide: (f) => EditorView.decorations.compute([f], (state) => {
    const p = state.field(f);
    return p && p.to > p.from ? Decoration.set([Decoration.mark({ class: 'cm-pending-insert' }).range(p.from, p.to)]) : Decoration.none;
  }),
});

export function pendingOf(state: EditorState): Pending | null {
  return state.field(pendingField, false) ?? null;
}

/** What the person has typed between the brackets. */
export function pendingQuery(state: EditorState): string {
  const p = pendingOf(state);
  return p ? state.sliceDoc(p.from + p.open.length, p.to - p.close.length) : '';
}

/** The document as the file should hold it: without the pending range. */
export function committedText(state: EditorState): string {
  const p = pendingOf(state);
  return p ? state.sliceDoc(0, p.from) + state.sliceDoc(p.to) : state.doc.toString();
}

/** A position in the committed text, as a position in the document: after the pending range when it lies beyond its start. */
function docPos(state: EditorState, pos: number, end: boolean): number {
  const p = pendingOf(state);
  return p && (end ? pos > p.from : pos >= p.from) ? pos + p.to - p.from : pos;
}

export function committedRangeToDoc(state: EditorState, r: { from: number; to: number }): { from: number; to: number } {
  const from = docPos(state, r.from, false);
  return { from, to: r.to === r.from ? from : docPos(state, r.to, true) };
}

/** Changes written against the committed text, rewritten for the document: a change spanning the pending range is split around it. */
export function committedChangesToDoc(state: EditorState, changes: ChangeSet): ChangeSet {
  const p = pendingOf(state);
  if (!p) return changes;
  const len = p.to - p.from;
  const specs: { from: number; to: number; insert: string }[] = [];
  changes.iterChanges((fromA, toA, _fromB, _toB, inserted) => {
    const insert = inserted.toString();
    if (toA <= p.from) specs.push({ from: fromA, to: toA, insert });
    else if (fromA >= p.from) specs.push({ from: fromA + len, to: toA + len, insert });
    else {
      specs.push({ from: fromA, to: p.from, insert });
      specs.push({ from: p.to, to: toA + len, insert: '' });
    }
  });
  return ChangeSet.of(specs, state.doc.length);
}

/** Replaces `[from, to)` with `open + close` and puts the caret between them. A pending insert already open is cancelled first. */
export function beginPending(
  view: EditorView, from: number, to: number, open: string, close: string, kind: PendingKind = 'wikilink',
  { lead = '', typed = false }: Partial<Pick<Pending, 'lead' | 'typed'>> = {},
): boolean {
  if (view.state.field(pendingField, false) === undefined) return false;
  const trs: Tr[] = [];
  let state = view.state;
  if (pendingOf(state)) {
    trs.push(...cancelTrs(state));
    state = trs[trs.length - 1].state;
    for (const t of trs) { from = t.changes.mapPos(from, 1); to = t.changes.mapPos(to, 1); }
  }
  trs.push(state.update({
    changes: { from, to, insert: open + close },
    selection: { anchor: from + open.length },
    effects: setPending.of({ id: ++lastPendingId, from, to: from + open.length + close.length, open, close, kind, lead, typed }),
    annotations: [OUTSIDE_HISTORY],
    userEvent: 'input.type',
  }));
  view.dispatch(trs);
  return true;
}

/** The transactions that drop the syntax (outside the history) and put the typed words back as ordinary text (inside it, as commit does); with `drop`, nothing is put back. */
function cancelTrs(state: EditorState, drop = false): Tr[] {
  const p = pendingOf(state)!;
  const words = drop ? '' : KINDS[p.kind].words(p, pendingQuery(state));
  const removed = state.update({
    changes: { from: p.from, to: p.to },
    selection: { anchor: p.from },
    effects: setPending.of(null),
    annotations: [OUTSIDE_HISTORY],
  });
  if (!words) return [removed];
  return [removed, removed.state.update({
    changes: { from: p.from, insert: words },
    selection: { anchor: p.from + words.length },
    userEvent: 'input.complete',
  })];
}

/** Drops the syntax and keeps the typed words as plain text (nothing if empty). `then` is typed after, as ordinary input. */
export function cancelPending(view: EditorView, then = ''): boolean {
  if (!pendingOf(view.state)) return false;
  const trs = cancelTrs(view.state);
  if (then) {
    const s = trs[trs.length - 1].state;
    trs.push(s.update({
      changes: { from: s.selection.main.head, insert: then },
      selection: { anchor: s.selection.main.head + then.length },
      userEvent: 'input.type',
    }));
  }
  view.dispatch(trs);
  return true;
}

/** Removes the whole range, typed words included: Backspace on an insert with nothing typed. */
export function dropPending(view: EditorView): boolean {
  if (!pendingOf(view.state)) return false;
  view.dispatch(cancelTrs(view.state, true));
  return true;
}

/**
 * Replaces the pending range with the confirmed `text`. The range goes out of
 * the history and the text goes in, so one undo removes the text and none brings
 * the syntax back.
 */
export function commitPending(view: EditorView, text: string, caret = text.length): boolean {
  const p = pendingOf(view.state);
  if (!p) return false;
  const removed = view.state.update({
    changes: { from: p.from, to: p.to },
    effects: setPending.of(null),
    annotations: [OUTSIDE_HISTORY],
  });
  const confirmed = removed.state.update({
    changes: { from: p.from, insert: text },
    selection: { anchor: p.from + caret },
    userEvent: 'input.complete',
  });
  view.dispatch([removed, confirmed]);
  return true;
}

const interior = (p: Pending) => [p.from + p.open.length, p.to - p.close.length] as const;

/** Typing inside the range is not an undo step. */
const keepTypingOutOfHistory = EditorState.transactionExtender.of((tr) => {
  const p = pendingOf(tr.startState);
  if (!p || !tr.docChanged) return null;
  const [lo, hi] = interior(p);
  let inside = true;
  tr.changes.iterChangedRanges((fromA, toA) => { if (fromA < lo || toA > hi) inside = false; });
  return inside ? { annotations: OUTSIDE_HISTORY } : null;
});

/** A key that cannot belong to a name ends the insert; `]` at the end confirms what was typed. */
const nameKeys = EditorView.inputHandler.of((view, from, to, text) => {
  const p = pendingOf(view.state);
  if (!p || view.composing) return false;
  const [lo, hi] = interior(p);
  if (from < lo || to > hi) return false;
  if (text === ']' && KINDS[p.kind].confirms && to === hi) {
    return commitPending(view, p.open + pendingQuery(view.state) + p.close);
  }
  if (KINDS[p.kind].leaves(text, pendingQuery(view.state))) return cancelPending(view, text);
  return false;
});

// The insert menu's range leaves Escape and Enter to the menu.
const owns = (view: EditorView) => { const p = pendingOf(view.state); return !!p && KINDS[p.kind].ownsKeys; };
const pendingKeys = Prec.highest(keymap.of([
  { key: 'Escape', run: (view) => owns(view) && !view.composing && cancelPending(view) },
  {
    key: 'Backspace',
    run: (view) => {
      const p = pendingOf(view.state);
      return !!p && !view.composing && pendingQuery(view.state) === '' && dropPending(view);
    },
  },
  {
    // A row commits through its own accept; with none highlighted Enter does nothing.
    key: 'Enter',
    run: (view) => owns(view) && !view.composing && completionStatus(view.state) !== 'active',
  },
]));

/** The caret leaving the brackets ends the insert; never while an input method is composing. */
const caretLeaves = ViewPlugin.fromClass(class {
  update(update: ViewUpdate) {
    const p = pendingOf(update.state);
    if (!p || !update.selectionSet || update.view.composing) return;
    const [lo, hi] = interior(p);
    const { anchor, head } = update.state.selection.main;
    if (anchor >= lo && head <= hi && anchor <= hi && head >= lo) return;
    queueMicrotask(() => {
      const now = pendingOf(update.view.state);
      if (now?.id === p.id) cancelPending(update.view);
    });
  }
});

export const pendingInsertExtension: Extension = [
  pendingField,
  keepTypingOutOfHistory,
  nameKeys,
  pendingKeys,
  caretLeaves,
];
