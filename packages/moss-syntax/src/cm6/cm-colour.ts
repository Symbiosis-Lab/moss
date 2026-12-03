/**
 * The style aid for CSS in the editor: a swatch before every colour value, a
 * picker that writes the chosen colour back in the value's own syntax, the
 * colour a `var(--token)` resolves to, a quiet contrast mark on a rule whose
 * text colour is too faint for its background, and under a custom property's
 * line the control for its kind (`cm-token-widget`), of which the swatch and
 * picker are the colour one.
 *
 * Everything reads the CSS syntax tree, so it works in a `.css` file, in an
 * HTML file's `<style>`, and in any nested CSS the host's languages parse.
 * The aid is a view of the text: the swatch is drawn from the literal, the
 * picker's only output is an ordinary edit of that literal, and nothing is
 * written until a colour is actually picked.
 *
 * The native `<input type="color">` is the picker: it is the platform's own
 * (the system colour panel with its wheel on macOS), keyboard-reachable, and
 * needs no code here. It speaks sRGB `#rrggbb` only, so alpha is kept from
 * the literal and an oklch value outside sRGB is written back inside it.
 */

import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { Facet, RangeSetBuilder, type EditorState, type Extension, type TransactionSpec } from '@codemirror/state';
import { syntaxTree } from '@codemirror/language';
import { COLOUR_FUNCTIONS, contrastRatio, formatColour, isNamedColour, parseColour, toHex, type ParsedColour } from '../colour.js';
import { followVar, seeded, tableColours, varName } from '../style-tokens.js';
import { definitions, escapable, focusTokenWidget, tokenLineAt, tokenWidgets, type Definition, type TokenScrub, type TokenWidgetHost, type TokenWidgetStrings, type TreeNode } from './cm-token-widget.js';

export interface StyleAidStrings extends TokenWidgetStrings {
  /** Label of a swatch that opens the picker. */
  pick: () => string;
  /** Label of a token's swatch: what it resolves to. */
  token: (name: string, value: string) => string;
  /** The same, for a token this file defines more than once (a dark-mode override, say): the swatch shows the first. */
  tokenFirstOf: (name: string, value: string, count: number) => string;
  /** The contrast ratio as the mark shows it (`4.4`; a host formats it for its locale). */
  ratio: (value: number) => string;
  /** Label of the contrast mark, given the ratio as `ratio` formats it. */
  contrast: (ratio: string) => string;
}

const DEFAULT_STRINGS: StyleAidStrings = {
  pick: () => 'Pick a colour',
  token: (name, value) => `${name} is ${value}`,
  tokenFirstOf: (name, value, count) => `${name} is ${value} where it is first defined, one of ${count} definitions in this file`,
  ratio: (value) => value.toFixed(1),
  contrast: (ratio) => `Text contrast ${ratio}:1 against this rule's background; body text needs 4.5:1`,
  faces: (name) => `Face for ${name}`,
  steps: (name) => `Step for ${name}`,
  value: (name) => `Value of ${name}`,
  palette: () => 'Palette',
};

export type { TokenScrub };

export interface StyleAidOptions {
  /** Annotations for the aid's edits, e.g. the host's history isolation so one pick is one undo step. */
  writeAnnotations?: () => TransactionSpec['annotations'];
  /** A token line's value as a gesture moves it (the picker, the step slider), and the value the aid writes there. */
  onScrub?: (view: EditorView, scrub: TokenScrub) => void;
  strings?: Partial<StyleAidStrings>;
  /** The build's token table: its spacing scale is offered as steps for a token the file declares none of, and its colours as the palette. */
  tokenTable?: TokenWidgetHost['tokenTable'];
}

/** A colour value in the document: a literal, or a `var()` that resolves to one. */
export interface ColourValue {
  from: number;
  to: number;
  colour: ParsedColour;
  /** Set for a `var()`: the property's name, where this file first defines it (null when only the host knows it), and how often. */
  token?: Token;
}

/** AA for body text (WCAG 2, 1.4.3). */
const MIN_CONTRAST = 4.5;
/** A pick is written once the picker has been still this long, so a drag is one edit, not hundreds. */
export const PICK_SETTLE_MS = 400;

interface Token { name: string; definedAt: number | null; definitions: number }

type Resolver = (text: string) => { colour: ParsedColour; token?: Token } | null;

/** `colours` are the table's tokens: a `var()` to one the file does not define still resolves, to the build's default. */
function resolver(defs: ReadonlyMap<string, Definition>, colours: readonly { name: string; value: string }[] = []): Resolver {
  const known = colours.length ? seeded(defs, colours) : defs;
  return (text) => {
    const target = followVar(text, known);
    const colour = target === null ? null : parseColour(target);
    const name = varName(text);
    if (!colour || !name) return colour && { colour };
    const def = defs.get(name);
    return { colour, token: { name, definedAt: def?.at ?? null, definitions: def?.count ?? 0 } };
  };
}

/** Properties whose value can hold a colour; a colour name anywhere else (`font-family: Tan`) is just a word. */
const COLOUR_PROPERTY = /(?:^|-)colou?r$|^background|^border|^outline|shadow$|^fill$|^stroke$|^column-rule|^text-decoration|^text-emphasis/;

/** Functions whose arguments can be colours; a name inside any other (`paint(red)`, a worklet) is not one. */
const COLOUR_ARGUMENTS = /^(?:var|color-mix|light-dark|drop-shadow|(?:repeating-)?(?:linear|radial|conic)-gradient)$/;

/** A colour name counts where its declaration takes a colour, or as the whole value of a custom property. */
function nameIsColour(state: EditorState, node: TreeNode, text: string): boolean {
  if (!isNamedColour(text)) return false;
  let decl = node.parent;
  for (; decl && decl.name !== 'Declaration'; decl = decl.parent) {
    const callee = decl.name === 'CallExpression' ? decl.getChild('Callee') : null;
    if (callee && !COLOUR_ARGUMENTS.test(state.sliceDoc(callee.from, callee.to).toLowerCase())) return false;
  }
  const prop = decl?.firstChild;
  if (!decl || !prop) return false;
  if (prop.name === 'VariableName') {
    const colon = prop.nextSibling;
    return !!colon && state.sliceDoc(colon.to, decl.to).trim() === text;
  }
  return prop.name === 'PropertyName' && COLOUR_PROPERTY.test(state.sliceDoc(prop.from, prop.to).toLowerCase());
}

/** The colour a value node stands for, or null when it is not one. */
function colourAt(state: EditorState, node: TreeNode, resolve: Resolver): ColourValue | null {
  const text = state.sliceDoc(node.from, node.to);
  if (node.name === 'ValueName' && !nameIsColour(state, node, text)) return null;
  if (node.name === 'CallExpression') {
    const callee = node.getChild('Callee');
    const fn = callee ? state.sliceDoc(callee.from, callee.to).toLowerCase() : '';
    if (fn !== 'var' && !COLOUR_FUNCTIONS.has(fn)) return null;
  } else if (node.name !== 'ColorLiteral' && node.name !== 'ValueName') {
    return null;
  }
  const found = resolve(text);
  return found ? { from: node.from, to: node.to, ...found } : null;
}

/** The colour values between `from` and `to`. */
export function collectColourValues(state: EditorState, from = 0, to = state.doc.length): ColourValue[] {
  return collect(state, from, to, resolver(definitions(state)));
}

function collect(state: EditorState, from: number, to: number, resolve: Resolver): ColourValue[] {
  const out: ColourValue[] = [];
  syntaxTree(state).iterate({
    from,
    to,
    enter(node) {
      if (node.name !== 'ColorLiteral' && node.name !== 'ValueName' && node.name !== 'CallExpression') return;
      const value = colourAt(state, node.node, resolve);
      if (value) out.push(value);
      return node.name !== 'CallExpression' || !value;
    },
  });
  return out;
}

export interface ContrastMark { at: number; ratio: number }

/**
 * Rules that set both `color` and an opaque single background colour whose
 * contrast is under 4.5:1. The mark goes after the `color` value.
 */
export function collectContrastMarks(state: EditorState, from = 0, to = state.doc.length): ContrastMark[] {
  return contrastMarks(state, from, to, resolver(definitions(state)));
}

function contrastMarks(state: EditorState, from: number, to: number, resolve: Resolver): ContrastMark[] {
  const marks: ContrastMark[] = [];
  syntaxTree(state).iterate({
    from,
    to,
    enter(node) {
      if (node.name !== 'Block') return;
      let text: ColourValue | null = null;
      let background: ColourValue[] = [];
      for (let decl = node.node.firstChild; decl; decl = decl.nextSibling) {
        if (decl.name !== 'Declaration') continue;
        const prop = decl.firstChild;
        if (prop?.name !== 'PropertyName') continue;
        const name = state.sliceDoc(prop.from, prop.to).toLowerCase();
        if (name === 'color') {
          const values = collect(state, decl.from, decl.to, resolve);
          text = values.length === 1 ? values[0] : null;
        } else if (name === 'background-color' || name === 'background') {
          background = collect(state, decl.from, decl.to, resolve);
        }
      }
      const bg = background.length === 1 ? background[0].colour : null;
      if (text && bg && bg.alpha === 1) {
        const ratio = contrastRatio(text.colour, bg.rgb);
        if (ratio < MIN_CONTRAST) marks.push({ at: text.to, ratio });
      }
    },
  });
  return marks;
}

class SwatchWidget extends WidgetType {
  constructor(readonly css: string, readonly from: number, readonly label: string, readonly pickable: boolean) { super(); }

  eq(other: SwatchWidget): boolean {
    return other.css === this.css && other.from === this.from && other.label === this.label && other.pickable === this.pickable;
  }

  toDOM(): HTMLElement {
    const swatch = document.createElement('span');
    swatch.className = this.pickable ? 'cm-moss-swatch' : 'cm-moss-swatch cm-moss-swatch-token';
    swatch.dataset.from = String(this.from);
    swatch.setAttribute('aria-label', this.label);
    swatch.dataset.tooltip = this.label;
    if (this.pickable) swatch.setAttribute('role', 'button');
    const fill = document.createElement('span');
    fill.className = 'cm-moss-swatch-fill';
    fill.style.backgroundColor = this.css;
    swatch.append(fill);
    return swatch;
  }

  ignoreEvent(): boolean { return false; }
}

class ContrastWidget extends WidgetType {
  constructor(readonly ratio: string, readonly label: string) { super(); }

  eq(other: ContrastWidget): boolean { return other.ratio === this.ratio && other.label === this.label; }

  toDOM(): HTMLElement {
    const mark = document.createElement('span');
    mark.className = 'cm-moss-contrast';
    mark.textContent = `${this.ratio}:1`;
    mark.setAttribute('aria-label', this.label);
    mark.dataset.tooltip = this.label;
    return mark;
  }
}

/** The swatch's own colour: the literal itself, so the browser draws exactly what the theme will. */
function swatchCss(state: EditorState, v: ColourValue): string {
  return v.token ? toCss(v.colour) : state.sliceDoc(v.from, v.to);
}

function toCss(c: ParsedColour): string {
  return c.alpha === 1 ? toHex(c.rgb) : `color-mix(in srgb, ${toHex(c.rgb)} ${Math.round(c.alpha * 100)}%, transparent)`;
}

function swatchLabel(strings: StyleAidStrings, v: ColourValue): string {
  const t = v.token;
  return !t ? strings.pick() : t.definitions > 1 ? strings.tokenFirstOf(t.name, toHex(v.colour.rgb), t.definitions) : strings.token(t.name, toHex(v.colour.rgb));
}

function decorate(view: EditorView, strings: StyleAidStrings, resolve: Resolver): { decorations: DecorationSet; values: ColourValue[] } {
  const state = view.state;
  const values: ColourValue[] = [];
  const marks: ContrastMark[] = [];
  for (const { from, to } of view.visibleRanges) {
    values.push(...collect(state, from, to, resolve));
    marks.push(...contrastMarks(state, from, to, resolve));
  }
  const ranges: { at: number; side: number; deco: Decoration }[] = [];
  for (const v of values) {
    ranges.push({ at: v.from, side: -1, deco: Decoration.widget({ widget: new SwatchWidget(swatchCss(state, v), v.from, swatchLabel(strings, v), !v.token), side: -1 }) });
  }
  for (const m of marks) {
    // Rounded down, so a ratio just under 4.5 never reads as 4.5.
    const ratio = strings.ratio(Math.floor(m.ratio * 10) / 10);
    ranges.push({ at: m.at, side: 1, deco: Decoration.widget({ widget: new ContrastWidget(ratio, strings.contrast(ratio)), side: 1 }) });
  }
  ranges.sort((a, b) => a.at - b.at || a.side - b.side);
  const builder = new RangeSetBuilder<Decoration>();
  for (const r of ranges) builder.add(r.at, r.at, r.deco);
  return { decorations: builder.finish(), values };
}

/** The picker open on one value, its range mapped through other edits so a pick lands only on that value; `token` names the custom property it is the whole value of. */
interface Picking { from: number; to: number; colour: ParsedColour; hex: string; token: string | null }

/** The colour value under (or touching) the caret, if any. */
export function colourValueAtCaret(state: EditorState, head = state.selection.main.head, colours: readonly { name: string; value: string }[] = []): ColourValue | null {
  return colourTouching(state, head, resolver(definitions(state), colours));
}

function colourTouching(state: EditorState, head: number, resolve: Resolver): ColourValue | null {
  return collect(state, Math.max(0, head - 1), Math.min(state.doc.length, head + 1), resolve).find((v) => v.from <= head && head <= v.to) ?? null;
}

export function styleAid(options: StyleAidOptions = {}): Extension {
  const strings: StyleAidStrings = { ...DEFAULT_STRINGS, ...options.strings };
  const colours = tableColours(options.tokenTable ?? {});
  const resolverFor = (defs: ReadonlyMap<string, Definition>) => resolver(defs, colours);
  /** The colour value touching `pos` on a line that is not a custom property's own: the one the palette serves. */
  const ruleColourAt = (state: EditorState, pos: number, defs: ReadonlyMap<string, Definition> = definitions(state)) => (tokenLineAt(state, pos) ? null : colourTouching(state, pos, resolverFor(defs)));
  // The aid's one write: a pick, a face, a step or a typed value is one instrument edit.
  const scrub = (view: EditorView, s: TokenScrub) => options.onScrub?.(view, s);
  const write = (view: EditorView, from: number, to: number, insert: string) => {
    view.dispatch({
      changes: { from, to, insert },
      userEvent: 'input.instrument',
      annotations: options.writeAnnotations?.(),
    });
    const line = tokenLineAt(view.state, from);
    if (line?.from === from && line.to === from + insert.length) scrub(view, { at: from, value: insert, written: true });
  };

  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      values: ColourValue[];
      input: HTMLInputElement | null = null;
      picking: Picking | null = null;
      settle: ReturnType<typeof setTimeout> | null = null;
      // Escape is heard from the whole document while moving: the native picker takes focus.
      gesture = escapable(document, () => this.drop(), () => !this.picking);

      constructor(readonly view: EditorView) {
        ({ decorations: this.decorations, values: this.values } = decorate(view, strings, resolverFor(widgets.definitionsOf(view.state))));
      }

      update(u: ViewUpdate): void {
        const p = this.picking;
        // Follow the open value through other edits; an edit to the value itself closes the pick.
        if (p && u.docChanged) {
          this.picking = u.changes.touchesRange(p.from, p.to) ? null : { ...p, from: u.changes.mapPos(p.from), to: u.changes.mapPos(p.to, -1) };
          if (!this.picking) this.gesture.to('idle');
        }
        if (u.docChanged || u.viewportChanged || syntaxTree(u.state) !== syntaxTree(u.startState)) {
          ({ decorations: this.decorations, values: this.values } = decorate(u.view, strings, resolverFor(widgets.definitionsOf(u.state))));
        }
      }

      /** Open the picker on a value; a token's swatch moves the caret to its definition instead, and a rule line's value puts the caret in it, which opens the palette. */
      open(v: ColourValue): void {
        const head = this.view.state.selection.main.head;
        if (v.token) {
          if (v.token.definedAt !== null) this.view.dispatch({ selection: { anchor: v.token.definedAt }, scrollIntoView: true });
          return;
        }
        if (ruleColourAt(this.view.state, v.from)) {
          if (head < v.from || head > v.to) this.view.dispatch({ selection: { anchor: v.from }, scrollIntoView: true });
          return;
        }
        const hex = toHex(v.colour.rgb);
        const line = tokenLineAt(this.view.state, v.from);
        const token = line?.from === v.from && line.to === v.to ? line.name : null;
        this.picking = { from: v.from, to: v.to, colour: v.colour, hex, token };
        this.gesture.to('idle');
        const input = this.pickerInput();
        input.value = hex;
        // The native picker opens beside its input, so the input sits under the swatch.
        const at = this.view.coordsAtPos(v.from);
        if (at) Object.assign(input.style, { left: `${at.left}px`, top: `${at.bottom}px` });
        try {
          if (typeof input.showPicker === 'function') input.showPicker(); else input.click();
        } catch {
          input.click();
        }
      }

      pickerInput(): HTMLInputElement {
        if (this.input) return this.input;
        const input = document.createElement('input');
        input.type = 'color';
        input.className = 'cm-moss-colour-input';
        input.tabIndex = -1;
        input.setAttribute('aria-hidden', 'true');
        input.addEventListener('input', () => {
          const p = this.picking;
          if (!p || this.gesture.state === 'dropped') return;
          this.preview(input.value);
          this.clearSettle();
          if (input.value.toLowerCase() !== p.hex) this.settle = setTimeout(() => this.commit(input.value), PICK_SETTLE_MS);
        });
        input.addEventListener('change', () => this.commit(input.value));
        this.view.dom.append(input);
        this.input = input;
        return input;
      }

      clearSettle(): void {
        if (this.settle) { clearTimeout(this.settle); this.settle = null; }
      }

      drop(): void {
        const p = this.picking;
        if (!p) return;
        this.clearSettle();
        this.paint(p.hex);
        if (this.input) this.input.value = p.hex;
        if (p.token) scrub(this.view, { at: p.from, value: null });
        this.gesture.to('dropped');
      }

      /** The inline swatch and the token widget's, which carry the value's start. */
      paint(hex: string): void {
        if (!this.picking) return;
        this.view.contentDOM.querySelectorAll<HTMLElement>(`[data-from="${this.picking.from}"] .cm-moss-swatch-fill`).forEach((fill) => { fill.style.backgroundColor = hex; });
      }

      /** Recolour the open swatch while the picker moves, without touching the text. */
      preview(hex: string): void {
        const p = this.picking;
        const picked = parseColour(hex);
        if (!p || !picked) return;
        this.paint(hex);
        this.gesture.to('moving');
        if (!p.token) return;
        scrub(this.view, { at: p.from, value: formatColour(p.colour, picked.rgb) });
      }

      commit(hex: string): void {
        this.clearSettle();
        const p = this.picking;
        const picked = parseColour(hex);
        if (!p || !picked || this.gesture.state === 'dropped') return;
        if (hex.toLowerCase() === p.hex) {
          // Back where it started (the picker cancelled): nothing is written, so the line's own value stands.
          if (this.gesture.state === 'moving' && p.token) scrub(this.view, { at: p.from, value: null });
          this.gesture.to('idle');
          return;
        }
        this.gesture.to('idle');
        const insert = formatColour(p.colour, picked.rgb);
        write(this.view, p.from, p.to, insert);
        // Set after the dispatch: the update above closes a pick whose value changed, this one included.
        this.picking = { ...p, to: p.from + insert.length, hex: hex.toLowerCase(), colour: parseColour(insert) ?? p.colour };
      }

      destroy(): void {
        this.clearSettle();
        this.gesture.to('idle');
        this.input?.remove();
      }
    },
    {
      decorations: (v) => v.decorations,
      eventHandlers: {
        mousedown(e) {
          const swatch = (e.target as Element | null)?.closest?.('.cm-moss-swatch');
          if (!(swatch instanceof HTMLElement) || e.button !== 0) return false;
          const from = Number(swatch.dataset.from);
          const value = this.values.find((v) => v.from === from);
          if (!value) return false;
          e.preventDefault();
          this.open(value);
          return true;
        },
      },
    },
  );

  const valueAt = (state: EditorState, from: number, to: number) => collect(state, from, to, resolverFor(definitions(state))).find((v) => v.from === from && v.to === to);

  const widgets = tokenWidgets({
    swatch: (state, from, to) => {
      const v = valueAt(state, from, to);
      return v ? { css: swatchCss(state, v), label: swatchLabel(strings, v) } : null;
    },
    pickColour: (view, from, to) => {
      const v = valueAt(view.state, from, to);
      if (v) view.plugin(plugin)?.open(v);
    },
    write,
    scrub,
    ruleColour: ruleColourAt,
    strings,
    tokenTable: options.tokenTable,
  });

  const openAtCaret = (view: EditorView): boolean => {
    const instance = view.plugin(plugin);
    const value = colourValueAtCaret(view.state, view.state.selection.main.head, colours);
    if (!instance || !value) return focusTokenWidget(view);
    const onRule = !value.token && ruleColourAt(view.state, value.from);
    instance.open(value);
    return !onRule || focusTokenWidget(view);
  };

  return [plugin, widgets.extension, colourAidTheme, styleAidCommand.of(openAtCaret)];
}

/** The "act at the caret" command, for the host to bind to a key and a menu. */
export const styleAidCommand = Facet.define<(view: EditorView) => boolean, ((view: EditorView) => boolean) | null>({
  combine: (values) => values[0] ?? null,
});

/** Open the picker for the colour at the caret, or else move into the token widget under its line; false when there is neither (so a keymap falls through). */
export function openStyleAid(view: EditorView): boolean {
  return view.state.facet(styleAidCommand)?.(view) ?? false;
}

const colourAidTheme = EditorView.baseTheme({
  '.cm-moss-swatch': {
    display: 'inline-block',
    width: '0.8em',
    height: '0.8em',
    marginInlineEnd: '0.3em',
    verticalAlign: '-0.05em',
    borderRadius: '2px',
    cursor: 'pointer',
    overflow: 'hidden',
    // A checkerboard under the fill shows a translucent colour as translucent.
    background: 'repeating-conic-gradient(#c8c8c8 0% 25%, #fff 0% 50%) 50% / 0.4em 0.4em',
    boxShadow: '0 0 0 1px color-mix(in srgb, currentColor 35%, transparent)',
  },
  '.cm-moss-swatch-token': { cursor: 'default', borderRadius: '50%' },
  '.cm-moss-swatch-fill': { display: 'block', width: '100%', height: '100%' },
  '.cm-moss-contrast': {
    marginInlineStart: '0.4em',
    padding: '0 0.3em',
    borderRadius: '3px',
    fontSize: '0.8em',
    fontVariantNumeric: 'tabular-nums',
  },
  '&light .cm-moss-contrast': { color: '#8a4b00', backgroundColor: '#fff1dc' },
  '&dark .cm-moss-contrast': { color: '#ffd28a', backgroundColor: '#4a3311' },
  '.cm-moss-colour-input': {
    position: 'fixed',
    width: '1px',
    height: '1px',
    opacity: '0',
    border: '0',
    padding: '0',
    pointerEvents: 'none',
  },
});
