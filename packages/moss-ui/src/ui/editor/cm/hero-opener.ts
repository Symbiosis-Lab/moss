/**
 * A `:::hero` opening line's `{…}` block: its `key=value` attributes as spans in that line, and
 * the `align=` attribute (absent is the start, `align=end` the inline end, `align=center` the
 * middle), the only one the hero's words change.
 */

import { fenceLineWith, scanAttrBlock } from '@symbiosis-lab/moss-syntax';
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
  const scan = scanAttrBlock(line.slice(open));
  if (!scan) return { open, close: null, attrs: [] };
  const attrs = scan.items.flatMap((a) => (a.value === null ? [] : [{ key: a.key, from: open + a.from, to: open + a.to, value: a.value }]));
  return { open, close: open + scan.close, attrs };
}

/** `line` with `align` as the hero's alignment; unchanged when its attributes run over several lines. */
export function heroLineWithAlign(line: string, align: HeroAlign): string {
  return fenceLineWith(line, { remove: ['align'], add: align === 'start' ? undefined : `align=${align}` });
}
