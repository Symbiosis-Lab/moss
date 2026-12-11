/**
 * @lezer/markdown fence-marker grammar for :::shortcode blocks.
 *
 * Emits the open and close fence lines as SEPARATE single-line marker nodes;
 * the body between is left to the normal markdown parser, so images/emphasis/
 * links become real nodes the live-preview layer renders. The decoration field
 * (cm-shortcode-block.ts) pairs Open↔Close markers with a stack.
 *
 * This is the single frontend parser for shortcode blocks — it replaces the
 * regex TS tokenizer and the async render-scan. Decorations read it from
 * syntaxTree(state), synchronously, so they never go stale (no edit glitches).
 *
 * NOT a composite block: composites are for prefix-marker blocks (Blockquote);
 * a fence-delimited composite infinite-loops because parse() can't advance past
 * the open line before the continuation re-examines it.
 */

import type { MarkdownConfig, BlockContext, Line } from '@lezer/markdown';
import { SHORTCODES, WIDTH_TOKENS } from './contract/shortcodes.generated.js';

// Opener: optional indent, >=3 colons, a name of letters, digits, `_` and `-` (the build's grammar), rest = attrs.
// The name is OPTIONAL — `:::{.class}` ("Pure-CSS region") has none, only
// an attrs block starting with `{`. A bare
// `:::` (no name, no `{`) is a close fence, not an opener — callers must
// still reject that case themselves (see `isOpenMatch`).
export const SHORTCODE_OPEN_RE = /^(\s*)(:{3,})([\p{L}\p{N}_-]+)?(.*)$/u;

/** True when `m` (a `SHORTCODE_OPEN_RE` match) is a real opener: either it
 *  has a name, or its remainder is an attrs block (starts with `{`). Shared
 *  by `parse` and `endLeaf` so the two can't drift on what counts as open. */
export function isOpenMatch(m: RegExpExecArray | null): boolean {
  if (!m) return false;
  if (m[3]) return true;
  return m[4].trim().startsWith('{');
}

/** A pure-colon line of arity >=3 is a close fence. */
export function isCloseFence(lineText: string): boolean {
  const t = lineText.trim();
  return t.length >= 3 && /^:+$/.test(t);
}

export const shortcodeBlockConfig: MarkdownConfig = {
  defineNodes: [
    'ShortcodeOpenLine',
    'ShortcodeName',
    'ShortcodeAttrs',
    'ShortcodeCloseLine',
  ],
  parseBlock: [
    {
      name: 'ShortcodeOpenLine',
      parse(cx: BlockContext, line: Line): boolean {
        const m = SHORTCODE_OPEN_RE.exec(line.text.slice(line.pos));
        if (!isOpenMatch(m)) return false;
        const arity = m![2].length;
        const wsLen = m![1].length;
        const from = cx.lineStart + line.pos + wsLen;
        const lineEnd = cx.lineStart + line.text.length;
        const nameFrom = from + arity;
        const nameTo = nameFrom + (m![3]?.length ?? 0);
        const children = m![3] ? [cx.elt('ShortcodeName', nameFrom, nameTo)] : [];
        if (m![4] && m![4].trim().length) {
          // Attrs node spans end-of-name..EOL, intentionally including the
          // leading space before `{` (consumers trim). When there's no name,
          // nameTo === nameFrom, so this spans the whole `{...}` block.
          children.push(cx.elt('ShortcodeAttrs', nameTo, lineEnd));
        }
        cx.addElement(cx.elt('ShortcodeOpenLine', from, lineEnd, children));
        cx.nextLine();
        return true;
      },
      endLeaf(_cx: BlockContext, line: Line): boolean {
        const m = SHORTCODE_OPEN_RE.exec(line.text.slice(line.pos));
        return isOpenMatch(m);
      },
      before: 'FencedCode',
    },
    {
      name: 'ShortcodeCloseLine',
      parse(cx: BlockContext, line: Line): boolean {
        if (!isCloseFence(line.text.slice(line.pos))) return false;
        cx.addElement(cx.elt('ShortcodeCloseLine', cx.lineStart + line.pos, cx.lineStart + line.text.length));
        cx.nextLine();
        return true;
      },
      endLeaf(_cx: BlockContext, line: Line): boolean {
        return isCloseFence(line.text.slice(line.pos));
      },
      before: 'FencedCode',
    },
  ],
};

// ── Attribute blocks ────────────────────────────────────────────────────────
//
// Where a shortcode's asset lives on its opening line.
//
// `:::hero {image=photo.jpg}` names an image, but the name sits in an
// ATTRIBUTE, not in a markdown embed — so `cm-image-extract`'s Lezer walk
// (`Image` / `WikilinkEmbed` nodes) never sees it. `extractImageTargets`
// calls `shortcodeAssetRef` below so the reference resolver, hover popover
// and broken-asset cue cover shortcode attributes too.
//
// This lives beside the fence grammar rather than in a module of its own
// because it IS grammar: the same opening line, one level further in. The
// Lezer parse above says where the attrs are; this says what they mean.
//
// ## Port, not an approximation
//
// `parseAttrKvSpans` is a MIRROR of moss-core `ast::attrs::parse_attrs_spanned`
// (crates/moss-core/src/ast/attrs.rs), including the two quirks that decide
// what an author's typo does: an empty `.`/`#` bareword is skipped silently,
// and the FIRST malformed item aborts the whole block. Rust's callers write
// `.unwrap_or_default()` on that error, i.e. the block parses as empty; here
// the same case returns `null` and the caller reads no attrs. A looser reader
// would light a "missing asset" underline under a path the build never looks
// at, which is worse than staying quiet.
//
// ## Known limit: single line only
//
// moss-core absorbs a `{` that doesn't close on its opening line
// (`gather_multi_line_attrs`). The grammar above does not — `ShortcodeAttrs`
// ends at EOL — so neither does this, and a hero whose attrs wrap gets no
// thumbnail and no hover. It also gets no micro-tag params today, for the same
// reason: `SHORTCODE_OPEN_RE` is line-based.

/** One `key=value` item read off an attribute block. */
export interface AttrKvSpan {
  key: string;
  /** Decoded value: quotes stripped, `\"` and `\\` escapes applied. */
  value: string;
  /**
   * Raw value span within the parsed string, quotes EXCLUDED — so a hover
   * lands on the path an author would click, not on the punctuation around
   * it. (Rust's `KvSpan.value` includes the quotes; it is used for rewriting,
   * where they matter, and this is used for pointing, where they don't.)
   */
  from: number;
  to: number;
  /** Span of the key name within the parsed string (for token highlighting). */
  keyFrom: number;
  keyTo: number;
}

/** MIRROR of `attrs::is_key_start`. */
const isKeyStart = (c: string): boolean => /[A-Za-z]/.test(c);
/** MIRROR of `attrs::is_key_continue`. */
const isKeyContinue = (c: string): boolean => /[A-Za-z0-9_-]/.test(c);
/**
 * MIRROR of `attrs::is_bareword` — Unicode-alphanumeric, not ASCII, so a
 * `頭像.png` / `café.jpg` written unquoted reads the same here as in the
 * build. `\p{Alphabetic}` + `\p{N}` is Rust's `char::is_alphanumeric`.
 */
const isBareword = (c: string): boolean => /[:/._-]/.test(c) || /[\p{Alphabetic}\p{N}]/u.test(c);

/**
 * The bare keywords `attrs.rs` takes: the width words (generated from `attrs::WIDTH_TOKENS`) and,
 * MIRRORED by hand, the flags `scroll`, `collage`, `accordion` and the old `summary`. Any other
 * bare keyword is an error.
 */
const BARE_KEYWORDS = new Set([...WIDTH_TOKENS.map(([word]) => word), 'scroll', 'collage', 'accordion', 'summary']);

/** One `key=value` pair or bare flag in an attribute block, with the span of the whole item. */
export interface AttrItem {
  key: string;
  /** Null for a bare flag. */
  value: string | null;
  /** The item's span within the parsed string, quotes included. */
  from: number;
  to: number;
}

export interface AttrBlockScan {
  kv: AttrKvSpan[];
  /** Every pair and flag in written order; classes and the id are not items. */
  items: AttrItem[];
  /** Where `}` is. */
  close: number;
}

/**
 * Read every item out of an attribute block.
 *
 * `input` must start (after whitespace) with `{`. Returns `null` for any
 * structural error, which is the caller-visible spelling of Rust's
 * `Err(AttrError)` + `.unwrap_or_default()`: no attributes, not partial ones.
 *
 * Classes (`.foo`) and the id (`#bar`) are consumed and skipped: neither can
 * hold an asset path, and no editor rewrites them.
 */
export function scanAttrBlock(input: string): AttrBlockScan | null {
  const n = input.length;
  let i = 0;
  const skipWs = (): void => { while (i < n && /\s/.test(input[i])) i++; };

  skipWs();
  if (input[i] !== '{') return null; // MissingOpenBrace
  i++;

  const out: AttrKvSpan[] = [];
  const items: AttrItem[] = [];
  for (;;) {
    skipWs();
    if (i >= n) return null; // UnclosedBrace
    const c = input[i];

    if (c === '}') return { kv: out, items, close: i };

    if (c === '.' || c === '#') {
      i++;
      while (i < n && isBareword(input[i])) i++; // read_bareword, discarded
      continue;
    }

    if (!isKeyStart(c)) return null; // InvalidKey

    const keyFrom = i;
    i++;
    while (i < n && isKeyContinue(input[i])) i++;
    const keyTo = i;
    const key = input.slice(keyFrom, keyTo);

    skipWs();
    if (input[i] !== '=') {
      if (!BARE_KEYWORDS.has(key)) return null; // InvalidKey aborts the block
      items.push({ key, value: null, from: keyFrom, to: keyTo });
      continue;
    }
    i++;
    skipWs();

    if (input[i] === '"') {
      i++;
      const from = i;
      let value = '';
      for (;;) {
        if (i >= n) return null; // UnterminatedQuote
        const ch = input[i];
        if (ch === '"') {
          out.push({ key, value, from, to: i, keyFrom, keyTo });
          items.push({ key, value, from: keyFrom, to: i + 1 });
          i++;
          break;
        }
        if (ch === '\\') {
          i++;
          if (i >= n) return null; // UnterminatedQuote
          value += input[i];
          i++;
          continue;
        }
        value += ch;
        i++;
      }
      continue;
    }

    if (i >= n || !isBareword(input[i])) return null; // EmptyValue
    const from = i;
    while (i < n && isBareword(input[i])) i++;
    out.push({ key, value: input.slice(from, i), from, to: i, keyFrom, keyTo });
    items.push({ key, value: input.slice(from, i), from: keyFrom, to: i });
  }
}

/** The `key=value` items of an attribute block; see [`scanAttrBlock`]. */
export function parseAttrKvSpans(input: string): AttrKvSpan[] | null {
  return scanAttrBlock(input)?.kv ?? null;
}

/**
 * `line`, a fence's opening line, with every item keyed in `remove` taken out
 * of its `{…}` block and `add` written where the first of them stood, else
 * last. Every other item, class and word stays as written; an emptied block
 * goes. Unchanged when the block does not close and parse on this line.
 */
export function fenceLineWith(line: string, edit: { remove: readonly string[]; add?: string }): string {
  const open = line.indexOf('{');
  const scan = open < 0 ? null : scanAttrBlock(line.slice(open));
  if (!scan) {
    if (open >= 0 || !edit.add) return line;
    return `${line.trimEnd()} {${edit.add}}`;
  }
  const gone = scan.items.filter((it) => edit.remove.includes(it.key));
  // Cut from the end, so earlier offsets stay true; an item takes its following space with it.
  let block = line.slice(open, open + scan.close + 1);
  for (const it of [...gone].reverse()) block = block.slice(0, it.from) + block.slice(it.to).trimStart();
  if (edit.add) {
    const at = gone[0]?.from ?? block.length - 1;
    block = `${block.slice(0, at).trimEnd()} ${edit.add} ${block.slice(at).trimStart()}`;
  }
  const inner = block.slice(1, -1).trim();
  const head = line.slice(0, open);
  const tail = line.slice(open + scan.close + 1);
  return inner ? `${head}{${inner}}${tail}` : head.trimEnd() + tail;
}

/** Where a fence line's column count is written, and the count the build reads from it. */
export interface FenceCount {
  /** Null when what is written is not a count this block reads (a ratio on a gallery). */
  count: number | null;
  /** A count written before `{` (`:::grid 3`): its word and offset in the line. */
  positional: { word: string; from: number } | null;
  /** The count is the `per-line=` setting, which wins over a word before `{`. */
  keyed: boolean;
}

const FENCE_NAME = /^\s*:{3,}\s*([A-Za-z][\w-]*)/;

/**
 * The column count `line`, a fence's opening line, sets, read by the catalog's count spec as
 * the parser reads it; `fixtures/fence-counts.vectors.json` is the table both sides run. Null
 * when the block takes no count here: it has none, a layout word gives it its own layout
 * (`:::gallery rows`), or its settings do not close on this line.
 */
export function fenceCount(line: string): FenceCount | null {
  const name = FENCE_NAME.exec(line);
  const spec = name ? SHORTCODES.find((s) => s.name === name[1])?.count : undefined;
  if (!name || !spec) return null;
  const open = line.indexOf('{');
  const scan = open < 0 ? { items: [] as AttrItem[] } : scanAttrBlock(line.slice(open));
  if (!scan) return null;
  // Only the first word after the name is read, as a layout word or a count.
  const first = /\S+/.exec((open < 0 ? line : line.slice(0, open)).slice(name[0].length));
  if (first && spec.layoutWords.includes(first[0])) return null;
  const read = (word: string): number | null =>
    spec.ratio && word.includes(':') ? word.split(':').length : /^\d+$/.test(word) ? Number(word) : null;
  const positional = first && read(first[0]) !== null ? { word: first[0], from: name[0].length + first.index } : null;
  const keyed = scan.items.filter((it) => it.key === 'per-line').pop()?.value;
  if (keyed != null) return { count: read(keyed), positional, keyed: true };
  return { count: positional && read(positional.word), positional, keyed: false };
}

/** `line` with a column count of `n`, written where the count is read from; else in its settings. */
export function fenceLineWithCount(line: string, n: number): string {
  const at = fenceCount(line);
  const word = at && !at.keyed ? at.positional : null;
  if (word) return line.slice(0, word.from) + n + line.slice(word.from + word.word.length);
  return fenceLineWith(line, { remove: ['per-line'], add: `per-line=${n}` });
}

/**
 * The attribute each shortcode names an asset in, read off the generated
 * catalog (Rust SSOT: crates/moss-core/src/contract/shortcodes.rs). This used
 * to be a hand copy of a fact `SHORTCODE_CATALOG` also carried by hand;
 * both now derive from the same artifact, so there is nothing left to drift
 * (`cm-shortcode-lezer.test.ts` still asserts the derivation reads what the
 * artifact says).
 *
 * `gallery` has no `assetAttr` on purpose: its assets are markdown images in
 * the BODY, which the Lezer walk already sees.
 */
const ASSET_ATTR_BY_SHORTCODE: ReadonlyMap<string, string> = new Map(
  SHORTCODES.flatMap((s) => (s.assetAttr ? [[s.name, s.assetAttr] as const] : [])),
);

/** An asset path named on a shortcode's opening line. */
export interface ShortcodeAssetRef {
  /** The path, with any `|display attrs` suffix already split off. */
  target: string;
  /** Span of the path within the `args` string passed in. */
  from: number;
  to: number;
}

/**
 * MIRROR of moss-core `media::split_pipe`: everything before the first `|` is
 * the path, the rest is display attributes (`cover top`, `color=…`).
 */
function splitPipe(raw: string): string {
  const bar = raw.indexOf('|');
  return bar === -1 ? raw : raw.slice(0, bar);
}

/**
 * The asset a shortcode's opening line names, or null.
 *
 * `args` is everything after `:::name` on that line — exactly the
 * `ShortcodeAttrs` node's text. A MIRROR of moss-core `extract_hero::parse_hero`'s
 * image-source priority order:
 *
 *   1. the `image=` attribute inside `{…}` (canonical grammar);
 *   2. a bare path written before the `{…}` (`:::hero ./cover.jpg`) — the
 *      legacy directive-line form still parsed by the build.
 *
 * Its priority 3 — a media reference on the first body line — is deliberately
 * not read here: that one IS a markdown embed, so live preview already paints
 * it and the Lezer walk already resolves it. Reading it again would double
 * every hero's hover and lint.
 */
export function shortcodeAssetRef(name: string, args: string): ShortcodeAssetRef | null {
  const attr = ASSET_ATTR_BY_SHORTCODE.get(name);
  if (!attr) return null;

  const brace = args.indexOf('{');

  if (brace !== -1) {
    const kvs = parseAttrKvSpans(args.slice(brace));
    const hit = kvs?.find((kv) => kv.key === attr);
    if (hit) {
      const path = splitPipe(hit.value);
      const trimmed = path.trimStart();
      const lead = path.length - trimmed.length;
      const target = trimmed.trimEnd();
      if (!target) return null;
      const from = brace + hit.from + lead;
      return { target, from, to: from + target.length };
    }
  }

  // Priority 2: a bare path before the attribute block.
  const positionalRaw = brace === -1 ? args : args.slice(0, brace);
  const path = splitPipe(positionalRaw);
  const trimmed = path.trimStart();
  const target = trimmed.trimEnd();
  if (!target) return null;
  const from = path.length - trimmed.length;
  return { target, from, to: from + target.length };
}
