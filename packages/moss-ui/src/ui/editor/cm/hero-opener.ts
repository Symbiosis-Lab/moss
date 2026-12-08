/**
 * A `:::hero` opening line's `{…}` block: its `key=value` attributes as spans in that line, and
 * the `align=` attribute (absent is the start, `align=end` the inline end, `align=center` the
 * middle), the only one the hero's words change.
 */

import { parseAttrKvSpans } from '@symbiosis-lab/moss-syntax';
import type { HeroAlign } from '../session/instrument-events';

export interface HeroAttr {
  key: string;
  /** The span of `key=value` in the line, quotes included. */
  from: number;
  to: number;
  /** The value, unquoted. */
  value: string;
}

export interface HeroAttrs {
  /** Where `{` and `}` are; null when there is no block, or it does not close and parse on this line. */
  open: number | null;
  close: number | null;
  attrs: HeroAttr[];
}

export function heroAttrs(line: string): HeroAttrs {
  const open = line.indexOf('{');
  if (open < 0) return { open: null, close: null, attrs: [] };
  const kv = parseAttrKvSpans(line.slice(open));
  if (!kv) return { open, close: null, attrs: [] };
  const attrs = kv.map((a) => ({
    key: a.key,
    from: open + a.keyFrom,
    to: open + a.to + (line[open + a.to] === '"' ? 1 : 0),
    value: a.value,
  }));
  return { open, close: line.indexOf('}', attrs.at(-1)?.to ?? open), attrs };
}

/** `line` with `align` as the hero's alignment; unchanged when its attributes run over several lines. */
export function heroLineWithAlign(line: string, align: HeroAlign): string {
  const h = heroAttrs(line);
  if (h.open !== null && h.close === null) return line;
  const word = align === 'start' ? null : `align=${align}`;
  const [first, ...rest] = h.attrs.filter((a) => a.key === 'align');
  if (!first && !word) return line;

  // Edit from the end, so earlier offsets stay true; a removed attribute takes its following space with it.
  let out = line;
  for (const a of rest.reverse()) out = out.slice(0, a.from) + out.slice(a.to).trimStart();
  if (!first) out = h.open === null ? `${line.trimEnd()} {${word}}` : `${out.slice(0, h.close!)} ${word}${out.slice(h.close!)}`;
  else out = out.slice(0, first.from) + (word ? word + out.slice(first.to) : out.slice(first.to).trimStart());

  const r = heroAttrs(out);
  if (r.open === null || r.close === null) return out;
  const inner = out.slice(r.open + 1, r.close).trim();
  return inner ? `${out.slice(0, r.open + 1)}${inner}${out.slice(r.close)}` : out.slice(0, r.open).trimEnd() + out.slice(r.close + 1);
}
