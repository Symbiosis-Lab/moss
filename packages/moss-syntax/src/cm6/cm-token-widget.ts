/**
 * The style aid's widget under a custom property's line: the control for that
 * token's kind (`style-tokens`), which edits only the line's value. It shows
 * under the declaration that holds the caret, one at a time, as a block
 * widget; CodeMirror takes block widgets only from a state field.
 *
 * A colour's widget is the aid's own swatch and picker. Faces and steps write
 * the theme's own choice in the form the line already uses; a scrub over the
 * steps is reported, and only its release is written. Under a colour value on
 * a rule line the widget is instead the site's palette, which writes `var()`.
 */

import { Decoration, EditorView, WidgetType, runScopeHandlers, type DecorationSet } from '@codemirror/view';
import { EditorSelection, EditorState, StateField, type Extension } from '@codemirror/state';
import { syntaxTree } from '@codemirror/language';
import { choiceText, chosenIndex, colourPalette, tokenKinds, type PaletteChoice, type PaletteKind, type TokenKind, type TokenTable } from '../style-tokens.js';

/** A drag or pick in progress: `moving` once a value was shown since the last write; `dropped` once Escape ended it, so the rest of it is not written. */
export type Gesture = 'idle' | 'moving' | 'dropped';

/** The steps row (the slider and its ticks, with padding), in px; a choices row that wraps is taller, and falls short by its extra lines. */
const WIDGET_HEIGHT = 72;

/**
 * The gesture state of one control, and the document-wide Escape it listens for while `moving` (a native picker or a dragged slider
 * may not hold focus). `stale` says the control is gone: the listener then removes itself.
 */
export function escapable(doc: Document, onEscape: () => void, stale: () => boolean = () => false) {
  let state: Gesture = 'idle';
  const heard = (e: KeyboardEvent) => {
    if (stale()) to('idle');
    else if (e.key === 'Escape') { e.preventDefault(); onEscape(); }
  };
  const to = (next: Gesture) => {
    if (next === 'moving') doc.addEventListener('keydown', heard, true);
    else doc.removeEventListener('keydown', heard, true);
    state = next;
  };
  return { get state() { return state; }, to };
}

export interface Definition { value: string; at: number; count: number }

/** A custom property declaration: its name and the range of its value, without `!important`. */
interface TokenLine { name: string; from: number; to: number }

/** The slice of a Lezer node this package reads; it does not import `@lezer/common`. */
export interface TreeNode { name: string; from: number; to: number; parent: TreeNode | null; firstChild: TreeNode | null; nextSibling: TreeNode | null; getChild(name: string): TreeNode | null }

/** The custom property a `Declaration` node declares, or null for any other declaration. */
function tokenDeclaration(state: EditorState, node: TreeNode): (TokenLine & { colon: number }) | null {
  const prop = node.firstChild;
  const colon = prop?.nextSibling;
  if (prop?.name !== 'VariableName' || !colon) return null;
  const text = state.sliceDoc(colon.to, node.getChild('Important')?.from ?? node.to);
  const from = colon.to + (text.length - text.trimStart().length);
  return { name: state.sliceDoc(prop.from, prop.to), colon: colon.to, from, to: from + text.trim().length };
}

/**
 * Every custom property this document declares. The first declaration is the
 * one shown: a theme states its base values first and overrides them later
 * (a dark scheme, a breakpoint), and which override applies depends on the
 * page, which a source view cannot know. The count says there are others.
 */
export function definitions(state: EditorState): Map<string, Definition> {
  const defs = new Map<string, Definition>();
  syntaxTree(state).iterate({
    enter(node) {
      if (node.name !== 'Declaration') return;
      const token = tokenDeclaration(state, node.node);
      const seen = token && defs.get(token.name);
      if (seen) seen.count++;
      else if (token) defs.set(token.name, { value: state.sliceDoc(token.from, token.to), at: token.colon, count: 1 });
      return false;
    },
  });
  return defs;
}

export interface TokenWidgetStrings {
  /** Accessible name of a font token's faces. */
  faces: (name: string) => string;
  /** Accessible name of a token's step slider. */
  steps: (name: string) => string;
  /** Accessible name of a token's value field. */
  value: (name: string) => string;
  /** Accessible name of the palette under a colour value on a rule line. */
  palette: () => string;
}

/**
 * `at` is the start of the token line's value. `value` is null when the
 * gesture ends without a write, so the line's own value stands again; `written`
 * marks the value the aid has just written over it.
 */
export interface TokenScrub { at: number; value: string | null; written?: true }

/** What the style aid lends its widget: the file's tokens, its colour swatch and picker, its one write and its scrub. */
export interface TokenWidgetHost {
  swatch: (state: EditorState, from: number, to: number) => { css: string; label: string } | null;
  pickColour: (view: EditorView, from: number, to: number) => void;
  write: (view: EditorView, from: number, to: number, insert: string) => void;
  scrub: (view: EditorView, scrub: TokenScrub) => void;
  /** The colour value touching `pos` outside a custom property's own line: the palette's target. */
  ruleColour: (state: EditorState, pos: number, defs: ReadonlyMap<string, Definition>) => { from: number; to: number } | null;
  strings: TokenWidgetStrings;
  /** The build's token table, for the choices a file does not declare. */
  tokenTable?: TokenTable;
}

/** The token declaration on the caret's line (the one holding the caret, when there are several). */
export function tokenLineAt(state: EditorState, pos = state.selection.main.head): TokenLine | null {
  const line = state.doc.lineAt(pos);
  const found: TokenLine[] = [];
  syntaxTree(state).iterate({
    from: line.from,
    to: line.to,
    enter(node) {
      if (node.name !== 'Declaration') return;
      const token = tokenDeclaration(state, node.node);
      if (token) found.push(token);
      return false;
    },
  });
  return found.find((t) => t.from <= pos && pos <= t.to) ?? found[0] ?? null;
}

/** What the widget is open on: a token's line, or (no name) a colour value on a rule line. */
interface Target { name?: string; from: number; to: number }

interface Open { line: Target; kind: TokenKind | PaletteKind; value: string; swatch: { css: string; label: string } | null }

class TokenWidget extends WidgetType {
  constructor(readonly open: Open, readonly host: TokenWidgetHost, readonly field: StateField<WidgetState>) { super(); }

  /** Everything the controls are built from; a widget of the same shape is synced in place, keeping focus. */
  get shape(): string { return JSON.stringify([this.open.line.name, this.open.kind]); }

  eq(other: TokenWidget): boolean {
    return other.shape === this.shape && other.open.value === this.open.value && other.open.swatch?.css === this.open.swatch?.css;
  }

  /** Write `insert` over the value of this token's line as it is now; false when there was nothing to write. */
  private write(view: EditorView, insert: string): boolean {
    const line = view.state.field(this.field).open?.line;
    if (!line || line.name !== this.open.line.name || view.state.sliceDoc(line.from, line.to) === insert) return false;
    this.host.write(view, line.from, line.to, insert);
    return true;
  }

  toDOM(view: EditorView): HTMLElement {
    const { line, kind } = this.open;
    const name = line.name ?? '';
    const { strings } = this.host;
    // The row takes the text column's inset and owns the vertical gap: CodeMirror measures a block widget without its margins.
    const row = document.createElement('div');
    row.className = 'cm-moss-token-row';
    row.dataset.shape = this.shape;
    const box = document.createElement('div');
    box.className = 'cm-moss-token';
    box.dataset.kind = kind.kind;
    row.append(box);
    row.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { e.preventDefault(); view.focus(); return; }
      // Undo and the other editor keys still work from a button or the slider; a text field keeps its own.
      const typing = e.target instanceof HTMLInputElement && e.target.type === 'text';
      if (!typing && (e.metaKey || e.ctrlKey) && runScopeHandlers(view, e, 'editor')) e.preventDefault();
    });
    const live = () => view.state.field(this.field).open;

    if (kind.kind === 'colour') {
      const button = control('button', 'cm-moss-token-swatch');
      button.append(Object.assign(document.createElement('span'), { className: 'cm-moss-swatch-fill' }));
      button.addEventListener('click', () => {
        const open = live();
        if (open) this.host.pickColour(view, open.line.from, open.line.to);
      });
      box.append(button);
    } else if (kind.kind === 'palette') {
      const group = control('div', 'cm-moss-token-choices');
      group.setAttribute('role', 'group');
      group.setAttribute('aria-label', strings.palette());
      for (const choice of kind.choices) {
        const chip = control('button', 'cm-moss-token-chip');
        chip.title = choice.name;
        chip.setAttribute('aria-label', choice.name);
        chip.append(Object.assign(document.createElement('span'), { className: 'cm-moss-swatch-fill' }));
        chip.querySelector<HTMLElement>('.cm-moss-swatch-fill')!.style.backgroundColor = choice.css;
        chip.addEventListener('click', () => this.write(view, choiceText(choice, true)));
        group.append(chip);
      }
      box.append(group);
    } else if (kind.kind === 'font') {
      const group = control('div', 'cm-moss-token-choices');
      group.setAttribute('role', 'group');
      group.setAttribute('aria-label', strings.faces(name));
      for (const choice of kind.choices) {
        const button = control('button', 'cm-moss-token-face');
        button.textContent = choice.label;
        button.title = choice.name;
        button.style.fontFamily = choice.value;
        button.addEventListener('click', () => this.write(view, choiceText(choice, kind.byVar)));
        group.append(button);
      }
      box.append(group);
    } else if (kind.kind === 'steps') {
      const range = control('input', 'cm-moss-token-steps');
      Object.assign(range, { type: 'range', min: '0', max: String(kind.choices.length - 1), step: '1' });
      range.setAttribute('aria-label', strings.steps(name));
      const text = () => choiceText(kind.choices[Number(range.value)], kind.byVar);
      const gesture = escapable(range.ownerDocument, () => putBack('dropped'), () => !range.isConnected);
      const putBack = (then: Gesture) => {
        const open = live();
        if (open) showStep(range, kind, open.value);
        if (open && gesture.state === 'moving') this.host.scrub(view, { at: open.line.from, value: null });
        gesture.to(then);
      };
      for (const start of ['pointerdown', 'focus']) range.addEventListener(start, () => { if (gesture.state === 'dropped') gesture.to('idle'); });
      range.addEventListener('input', () => {
        const open = live();
        if (gesture.state === 'dropped' || !open) { putBack(gesture.state); return; }
        valueText(range, kind);
        gesture.to('moving');
        this.host.scrub(view, { at: open.line.from, value: text() });
      });
      range.addEventListener('change', () => {
        if (gesture.state === 'dropped' || !this.write(view, text())) putBack('idle'); else gesture.to('idle');
      });
      const ticks = control('div', 'cm-moss-token-ticks');
      ticks.setAttribute('aria-hidden', 'true');
      for (const choice of kind.choices) ticks.append(Object.assign(document.createElement('span'), { textContent: choice.label, title: choice.value }));
      box.append(range, ticks);
    } else {
      const field = control('input', 'cm-moss-token-value');
      Object.assign(field, { type: 'text', spellcheck: false, autocomplete: 'off' });
      field.setAttribute('aria-label', strings.value(name));
      field.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') { e.preventDefault(); field.dispatchEvent(new Event('change')); }
        if (e.key === 'Escape') field.value = live()?.value ?? field.value;
      });
      // A value that would close the declaration or its rule, or comment out the lines after it, is not a value.
      field.addEventListener('change', () => {
        const value = field.value.trim();
        if (value && !/[;{}]|\/\*/.test(value)) this.write(view, value);
        else field.value = live()?.value ?? '';
      });
      box.append(field);
    }
    this.sync(row);
    return row;
  }

  updateDOM(dom: HTMLElement): boolean {
    if (dom.dataset.shape !== this.shape) return false;
    this.sync(dom);
    return true;
  }

  /** Show the line's current value in controls built for this shape. */
  private sync(box: HTMLElement): void {
    const { kind, value, swatch } = this.open;
    if (kind.kind === 'colour') {
      const button = box.querySelector<HTMLElement>('.cm-moss-token-swatch')!;
      button.setAttribute('aria-label', swatch?.label ?? '');
      button.dataset.from = String(this.open.line.from);
      button.querySelector<HTMLElement>('.cm-moss-swatch-fill')!.style.backgroundColor = swatch?.css ?? '';
    } else if (kind.kind === 'palette') {
      const at = chosenIndex(kind.choices, true, value);
      box.querySelectorAll('.cm-moss-token-chip').forEach((b, i) => b.setAttribute('aria-pressed', String(i === at)));
    } else if (kind.kind === 'font') {
      const at = chosenIndex(kind.choices, kind.byVar, value);
      box.querySelectorAll('.cm-moss-token-face').forEach((b, i) => b.setAttribute('aria-pressed', String(i === at)));
    } else if (kind.kind === 'steps') {
      showStep(box.querySelector<HTMLInputElement>('.cm-moss-token-steps')!, kind, value);
    } else {
      const field = box.querySelector<HTMLInputElement>('.cm-moss-token-value')!;
      if (field.ownerDocument.activeElement !== field) field.value = value;
    }
  }
}

function control<K extends 'button' | 'div' | 'input'>(tag: K, className: string): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  el.className = className;
  if (el instanceof HTMLButtonElement) el.type = 'button';
  return el;
}

/** Put the slider on the step `value` names. */
function showStep(range: HTMLInputElement, kind: Extract<TokenKind, { kind: 'steps' }>, value: string): void {
  range.value = String(Math.max(0, chosenIndex(kind.choices, kind.byVar, value)));
  valueText(range, kind);
}

function valueText(range: HTMLInputElement, kind: Extract<TokenKind, { kind: 'steps' }>): void {
  const choice = kind.choices[Number(range.value)];
  range.setAttribute('aria-valuetext', `${choice.label} · ${choice.value}`);
}

/** The file's tokens and their kinds are read once per parse; a caret move only reopens the widget. */
interface WidgetState { defs: ReadonlyMap<string, Definition>; kindOf: (name: string) => TokenKind; palette: () => PaletteChoice[]; open: Open | null; deco: DecorationSet }

/** The widget under the caret's token line, for the style aid to include, and the file's custom properties it keeps for the aid's other readers. */
export function tokenWidgets(host: TokenWidgetHost): { extension: Extension; definitionsOf: (state: EditorState) => ReadonlyMap<string, Definition> } {
  /** The palette is read from the table and the file's tokens once per parse, and only when a caret asks for it. */
  const paletteOf = (defs: ReadonlyMap<string, Definition>) => {
    let choices: PaletteChoice[] | null = null;
    return () => (choices ??= colourPalette(defs, host.tokenTable));
  };
  const build = (state: EditorState, defs: ReadonlyMap<string, Definition>, kindOf = tokenKinds(defs, host.tokenTable), palette = paletteOf(defs)): WidgetState => {
    const token = tokenLineAt(state);
    const colour = token ? null : host.ruleColour(state, state.selection.main.head, defs);
    const choices = colour ? palette() : [];
    const line: Target | null = token ?? (choices.length ? colour : null);
    if (!line) return { defs, kindOf, palette, open: null, deco: Decoration.none };
    const open: Open = {
      line,
      kind: colour ? { kind: 'palette', choices } : kindOf(line.name!),
      value: state.sliceDoc(line.from, line.to),
      swatch: host.swatch(state, line.from, line.to),
    };
    const widget = Decoration.widget({ widget: new TokenWidget(open, host, field), block: true, side: 1 });
    return { defs, kindOf, palette, open, deco: Decoration.set(widget.range(state.doc.lineAt(line.to).to)) };
  };

  const field: StateField<WidgetState> = StateField.define<WidgetState>({
    create: (state) => build(state, definitions(state)),
    update(prev, tr) {
      const reparsed = tr.docChanged || syntaxTree(tr.state) !== syntaxTree(tr.startState);
      if (!reparsed && !tr.selection) return prev;
      return reparsed ? build(tr.state, definitions(tr.state)) : build(tr.state, prev.defs, prev.kindOf, prev.palette);
    },
    provide: (f) => EditorView.decorations.from(f, (s) => s.deco),
  });

  // A widget opened on another line is scrolled into view, clear of the editor's scroll margins. CodeMirror
  // scrolls to a position's text and the widget has none, so the target is the start of the line after it.
  const reveal = EditorState.transactionExtender.of((tr) => {
    if (!tr.selection || tr.docChanged) return null;
    const head = tr.newSelection.main.head;
    const line = tokenLineAt(tr.startState, head) ?? host.ruleColour(tr.startState, head, tr.startState.field(field).defs);
    if (!line || line.from === tr.startState.field(field).open?.line.from) return null;
    const doc = tr.startState.doc;
    const below = Math.min(doc.lineAt(line.to).to + 1, doc.length);
    // On the file's last line there is no line after, so the margin is the widget's own height.
    const yMargin = below === doc.lineAt(line.to).to ? WIDGET_HEIGHT : undefined;
    return { effects: EditorView.scrollIntoView(EditorSelection.cursor(below, 1), { y: 'nearest', yMargin }) };
  });
  return { extension: [field, reveal, tokenWidgetTheme], definitionsOf: (state) => state.field(field).defs };
}

/** Move focus into the open widget's control (the chosen one, among several); false when there is none. */
export function focusTokenWidget(view: EditorView): boolean {
  const box = view.contentDOM.querySelector('.cm-moss-token');
  const target = box?.querySelector<HTMLElement>('[aria-pressed="true"]') ?? box?.querySelector<HTMLElement>('button, input');
  target?.focus();
  return !!target;
}

/** A checkerboard under a swatch's fill shows a translucent colour as translucent. */
const CHECKER = 'repeating-conic-gradient(#c8c8c8 0% 25%, #fff 0% 50%) 50% / 8px 8px content-box';

const tokenWidgetTheme = EditorView.baseTheme({
  '.cm-moss-token-row': { padding: '4px var(--moss-editor-line-inset, 0) 8px' },
  '.cm-moss-token': {
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '6px',
    padding: '8px',
    maxWidth: '28rem',
    boxSizing: 'border-box',
    fontFamily: 'var(--moss-font-body, system-ui, sans-serif)',
    fontSize: '13px',
    lineHeight: '1.3',
    color: 'var(--moss-color-text, inherit)',
    background: 'var(--moss-color-surface, transparent)',
    border: '1px solid var(--moss-border-light, color-mix(in srgb, currentColor 18%, transparent))',
    borderRadius: '8px',
  },
  '.cm-moss-token button, .cm-moss-token input': { font: 'inherit', color: 'inherit', margin: '0' },
  '.cm-moss-token button': {
    minHeight: '28px',
    padding: '3px 10px',
    cursor: 'pointer',
    background: 'var(--moss-color-bg, Canvas)',
    border: '1px solid var(--moss-border-medium, color-mix(in srgb, currentColor 30%, transparent))',
    borderRadius: '6px',
  },
  '.cm-moss-token button:hover': { background: 'var(--moss-hover-overlay, color-mix(in srgb, currentColor 8%, transparent))' },
  '.cm-moss-token button[aria-pressed="true"]': {
    background: 'var(--moss-color-text, CanvasText)',
    color: 'var(--moss-color-bg, Canvas)',
    borderColor: 'var(--moss-color-text, CanvasText)',
  },
  '.cm-moss-token :focus-visible': { outline: '2px solid var(--moss-focus-ring, Highlight)', outlineOffset: '1px' },
  '.cm-moss-token-choices': { display: 'flex', flexWrap: 'wrap', gap: '4px' },
  '.cm-moss-token .cm-moss-token-chip': {
    width: '32px',
    padding: '3px',
    background: CHECKER,
  },
  '.cm-moss-token .cm-moss-token-chip[aria-pressed="true"]': {
    background: CHECKER,
    borderColor: 'var(--moss-color-text, CanvasText)',
    boxShadow: '0 0 0 1px var(--moss-color-text, CanvasText)',
  },
  '.cm-moss-token-chip .cm-moss-swatch-fill': { display: 'block', height: '20px', borderRadius: '3px' },
  '.cm-moss-token .cm-moss-token-swatch': {
    width: '44px',
    padding: '3px',
    background: CHECKER,
  },
  '.cm-moss-token-swatch .cm-moss-swatch-fill': { display: 'block', height: '20px', borderRadius: '3px' },
  '.cm-moss-token-steps': { flex: '1 1 100%', accentColor: 'var(--moss-color-accent, auto)' },
  '.cm-moss-token-ticks': {
    flex: '1 1 100%',
    display: 'flex',
    justifyContent: 'space-between',
    fontFamily: 'var(--moss-font-mono, ui-monospace, monospace)',
    fontSize: '11px',
    color: 'var(--moss-color-text-secondary, inherit)',
  },
  '.cm-moss-token .cm-moss-token-value': {
    flex: '1 1 auto',
    minWidth: '0',
    padding: '4px 8px',
    fontFamily: 'var(--moss-font-mono, ui-monospace, monospace)',
    background: 'var(--moss-color-bg, Canvas)',
    border: '1px solid var(--moss-border-medium, color-mix(in srgb, currentColor 30%, transparent))',
    borderRadius: '6px',
  },
});
