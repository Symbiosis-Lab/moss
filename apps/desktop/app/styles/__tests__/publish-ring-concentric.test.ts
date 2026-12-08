// The rings around the publish button must stay concentric with it.
//
// `CompositionRing` and `ShipRing` append their `<svg>` as a CHILD of
// `.moss-publish-button`, so they are caught by any descendant selector aimed
// at the button's glyphs. That is what went wrong once: an optical
// nudge written for the 16px paper-plane —
//
//   .moss-publish-button svg { transform: translate(-0.5px, 0.5px); }
//
// — also moved both rings. Half a pixel is not subtle at this size. The ring
// is r=20 in a 44-unit viewBox rendered at exactly 44px (36px pill + 8px from
// `inset: -4px`), so one viewBox unit is one pixel and the clearance between
// the pill's edge (r=18) and the ring's inner edge (r=20-1.25/2=19.375, less
// the stroke) is well under a pixel — a 0.5px translate turns an even gap into
// a visibly lopsided one.
//
// A string test is the right level here precisely because the failure mode is
// a selector that is too BROAD. A jsdom render sees no cascade, and a real
// browser would have to be told to look for a sub-pixel asymmetry; the
// stylesheet says it plainly.

import { packageDir } from "../../../../../scripts/asset-aliases.mjs";
import { describe, it, expect } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


const root = path.resolve(__dirname, '../..');
// Comments stripped first: they sit between rules, so a selector capture that
// kept them would read `/* … */ .moss-composition-ring` and match nothing.
const style = fs.readFileSync(UI + "/style.css", 'utf-8').replace(/\/\*[\s\S]*?\*\//g, '');

/** Every top-level `selector { body }` pair in the sheet, crudely but enough. */
function rules(): Array<{ selector: string; body: string }> {
  const out: Array<{ selector: string; body: string }> = [];
  const re = /([^{}]+)\{([^{}]*)\}/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(style))) {
    out.push({ selector: m[1]!.trim(), body: m[2]! });
  }
  return out;
}

/** `.moss-publish-button svg`, `... > svg`, `...:hover svg` — any bare-element reach. */
const REACHES_ALL_SVG = /\.moss-publish-button[^,{]*\s>?\s*svg\s*$/;

describe('publish-button ring geometry', () => {
  it('has no rule that reaches every svg child of the publish button', () => {
    // Not just `transform` — anything positional (margin, translate, inset)
    // would shift the rings the same way. Nothing has a legitimate reason to
    // select the button's svg children as a group: the glyphs have classes and
    // so do the rings.
    const offenders = rules()
      .filter((r) => r.selector.split(',').some((s) => REACHES_ALL_SVG.test(s.trim())))
      .map((r) => r.selector);
    expect(offenders).toEqual([]);
  });

  it('keeps the optical nudge on the glyph classes, where it belongs', () => {
    // The other half of the fix: deleting the nudge instead of scoping it
    // would leave the paper-plane off-centre in the pill. Both icons carry it
    // — the loader swaps in mid-publish and must not jump.
    const glyphs = rules().find((r) =>
      r.selector.includes('.moss-publish-icon-send') &&
      r.selector.includes('.moss-publish-icon-loader'),
    );
    expect(glyphs, 'no rule styling both publish glyphs').toBeDefined();
    expect(glyphs!.body).toMatch(/transform:\s*translate\(-0\.5px,\s*0\.5px\)/);
  });

  it('leaves the ring hosts untranslated, so viewBox units are window pixels', () => {
    // Both rings size themselves off the pill (`inset: -4px` + `calc(100% + 8px)`)
    // and draw at cx/cy = 22 in a 44-unit box. A transform on either host would
    // break the identity that makes the circle concentric by construction.
    for (const cls of ['.moss-composition-ring', '.moss-ship-ring']) {
      const rule = rules().find((r) => r.selector === cls);
      expect(rule, `no rule for ${cls}`).toBeDefined();
      expect(rule!.body).not.toMatch(/transform:/);
      expect(rule!.body).toMatch(/inset:\s*-4px/);
    }
  });

  it('lets the ring paint outside its own viewport, or the hairline is cropped', () => {
    // The restyle hairline is drawn OUTSIDE the 44-unit viewBox: HAIRLINE_R
    // 22.6 with a 1.2 stroke spans 22.0–23.2, and the box's half-extent is 22.
    // An svg clips to its viewport by default, so without this the band is cut
    // away at the four cardinal points and the circle reads as broken — visible
    // only toward the diagonals, where the corner is 22√2 ≈ 31.1 away.
    //
    // jsdom cannot catch this: it is a clip, and there is no layout. The `r`
    // and `stroke-width` attributes composition-ring.test.ts asserts are, and
    // always were, correct.
    for (const cls of ['.moss-composition-ring', '.moss-ship-ring']) {
      expect(rules().find((r) => r.selector === cls)!.body).toMatch(/overflow:\s*visible/);
    }
  });
});
