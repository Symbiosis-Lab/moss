/**
 * What kind of value a stylesheet's custom property holds, and the choices the
 * same stylesheet offers for it. Every choice is another token the file itself
 * declares: its font stacks, its size and spacing steps. A value with nothing
 * to choose from is just a value; no step is ever made up.
 */

import { parseColour } from './colour.js';

/** A custom property as the file first declares it. */
export interface Declared { value: string }

/** One choice: the token that holds it and what it holds. */
export interface TokenChoice { name: string; label: string; value: string }

/** A palette swatch: the choice, and the colour literal it stands for. */
export interface PaletteChoice extends TokenChoice { css: string }

/** What the widget under a colour value on a rule line offers: the site's colour tokens, written as `var()`. */
export interface PaletteKind { kind: 'palette'; choices: PaletteChoice[]; byVar: true }

export type TokenKind =
  | { kind: 'colour' }
  /** `byVar`: the line names its choice as `var(--name)` rather than writing the value out. */
  | { kind: 'font'; choices: TokenChoice[]; byVar: boolean }
  | { kind: 'steps'; choices: TokenChoice[]; byVar: boolean }
  | { kind: 'value' };

const VAR = /^var\(\s*(--[\w-]+)\s*(?:,\s*([^]*))?\)$/;
const MAX_DEPTH = 8;

/** The token a `var()` value names, or null for any other value. */
export function varName(value: string): string | null {
  return VAR.exec(value.trim())?.[1] ?? null;
}

/** Follow `var()` through the file's declarations (or its fallback) to the value it stands for. */
export function followVar(text: string, defs: ReadonlyMap<string, Declared>, depth = 0): string | null {
  const m = VAR.exec(text.trim());
  if (!m) return text;
  const next = defs.get(m[1])?.value ?? m[2];
  return next === undefined || depth >= MAX_DEPTH ? null : followVar(next, defs, depth + 1);
}

const GENERIC_FAMILY = /^(?:serif|sans-serif|monospace|cursive|fantasy|system-ui|math|emoji|fangsong|ui-(?:serif|sans-serif|monospace|rounded))$/i;
const SYSTEM_ALIAS = /^(?:-apple-system|BlinkMacSystemFont|system-ui)$/i;
const FAMILY = /^(?:"[^"]+"|'[^']+'|-?[a-z][\w-]*(?:\s+-?[a-z][\w-]*)*)$/i;

/**
 * A font stack: a comma list of family names that ends in a generic family
 * or quotes a face, so `320`, `normal` and `currentColor` are not one.
 */
function isFontStack(value: string): boolean {
  const families = value.split(',').map((f) => f.trim());
  if (!families.every((f) => FAMILY.test(f))) return false;
  return families.some((f) => GENERIC_FAMILY.test(f) || /^["']/.test(f));
}

/** A stack's name: its first face that is not the platform's alias for its own UI font. */
function faceLabel(stack: string): string {
  const families = stack.split(',').map((f) => f.trim().replace(/^["']|["']$/g, ''));
  return families.find((f) => !SYSTEM_ALIAS.test(f)) ?? families[0];
}

/** A step's name, the end of `--space-lg`, `--step--1` or `--read-h2`. */
const STEP = /^(--[\w-]*?[a-z\d])-(-?\d+|\d*x*[sml]|sm|md|lg|base|h[1-6])$/i;

const norm = (value: string) => value.trim().replace(/\s+/g, ' ').toLowerCase();

/** Families of two or more tokens named as steps of one scale, in file order. */
function scales(defs: ReadonlyMap<string, Declared>): Map<string, TokenChoice[]> {
  const out = new Map<string, TokenChoice[]>();
  for (const [name, { value }] of defs) {
    const m = STEP.exec(name);
    const resolved = followVar(value, defs);
    if (!m || resolved === null || parseColour(resolved) || isFontStack(resolved)) continue;
    const steps = out.get(m[1]) ?? [];
    steps.push({ name, label: m[2], value: value.trim() });
    out.set(m[1], steps);
  }
  for (const [prefix, steps] of out) if (steps.length < 2) out.delete(prefix);
  return out;
}

/** A build's token table: its tokens by group, names without the `--`. */
export type TokenTable = Readonly<Record<string, readonly { name: string; value: string }[]>>;

/** The table's spacing group as custom properties, smallest first: the group is listed alphabetically, which is not a scale. */
function spacingSteps(table: TokenTable): { name: string; value: string }[] {
  return (table.spacing ?? []).map((t) => ({ name: `--${t.name}`, value: t.value })).sort((a, b) => parseFloat(a.value) - parseFloat(b.value));
}

/** The table's tokens, then the file's: a token's value is the file's own definition, else the table's default; the table's order is kept. */
export function seeded(defs: ReadonlyMap<string, Declared>, entries: readonly { name: string; value: string }[]): Map<string, Declared> {
  const all = new Map<string, Declared>(entries.map((b) => [b.name, { value: b.value }]));
  for (const [name, def] of defs) all.set(name, def);
  return all;
}

/** The table's colour tokens as custom properties: the `--moss-color-*` ones. */
export function tableColours(table: TokenTable): { name: string; value: string }[] {
  return (table.color ?? []).filter((t) => t.name.startsWith('moss-color-')).map((t) => ({ name: `--${t.name}`, value: t.value }));
}

/**
 * The site's colour tokens the file can point a colour at: the table's `--moss-color-*` and every colour the file
 * defines itself, each with the colour it resolves to. A token that is not a colour is not offered.
 */
export function colourPalette(defs: ReadonlyMap<string, Declared>, table: TokenTable = {}): PaletteChoice[] {
  const own = tableColours(table);
  const all = seeded(defs, own);
  const choices: PaletteChoice[] = [];
  for (const name of new Set([...own.map((t) => t.name), ...defs.keys()])) {
    const value = all.get(name)!.value.trim();
    const css = followVar(value, all);
    if (css !== null && parseColour(css)) choices.push({ name, label: name.replace(/^--(?:moss-color-)?/, ''), value, css });
  }
  return choices;
}

/**
 * The kind of each token, and its choices, read from every declaration in its
 * file; the file's scales are read once. The host's `table` supplies the steps
 * of its spacing scale the file does not declare: the file's own value for a
 * step wins. A step's own line is a free value, as in a scale the file declares.
 */
export function tokenKinds(defs: ReadonlyMap<string, Declared>, table: TokenTable = {}): (name: string) => TokenKind {
  const all = seeded(defs, spacingSteps(table));
  const scaleMap = scales(all);
  return (name) => tokenKind(name, all, scaleMap);
}

function tokenKind(name: string, defs: ReadonlyMap<string, Declared>, scaleMap: Map<string, TokenChoice[]>): TokenKind {
  const value = defs.get(name)?.value.trim() ?? '';
  const resolved = followVar(value, defs);
  if (resolved !== null && parseColour(resolved)) return { kind: 'colour' };

  const named = varName(value);
  const scaleList = [...scaleMap.values()];
  // A step's own value is a free number: offering its neighbours would collapse the scale.
  if (scaleList.some((steps) => steps.some((s) => s.name === name))) return { kind: 'value' };
  const byName = scaleList.find((steps) => steps.some((s) => s.name === named));
  if (byName) return { kind: 'steps', choices: byName, byVar: true };

  if (resolved !== null && isFontStack(resolved)) {
    const seen = new Set<string>();
    const choices: TokenChoice[] = [];
    for (const [other, def] of defs) {
      const own = def.value.trim();
      if (varName(own) || !isFontStack(own) || seen.has(norm(own))) continue;
      seen.add(norm(own));
      choices.push({ name: other, label: faceLabel(own), value: own.replace(/\s+/g, ' ') });
    }
    return choices.length > 1 ? { kind: 'font', choices, byVar: named !== null } : { kind: 'value' };
  }

  // A written-out value is a step only of the scale the token is named into; the same `1rem` in another scale is a coincidence.
  const own = [...scaleMap].filter(([prefix]) => name.startsWith(`${prefix}-`)).sort(([a], [b]) => b.length - a.length)[0]?.[1];
  return own?.some((s) => norm(s.value) === norm(value)) ? { kind: 'steps', choices: own, byVar: false } : { kind: 'value' };
}

/** What a choice writes into a line of this kind. */
export function choiceText(choice: TokenChoice, byVar: boolean): string {
  return byVar ? `var(${choice.name})` : choice.value;
}

/** Which choice the line's value already is, or -1. */
export function chosenIndex(choices: readonly TokenChoice[], byVar: boolean, value: string): number {
  const named = varName(value);
  return choices.findIndex((c) => (byVar ? c.name === named : norm(c.value) === norm(value)));
}
