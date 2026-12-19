// @ts-check
// `:::gallery N` must DIVIDE its container, never dictate its width.
//
// The old rule was one declaration for two different jobs:
//
//   .moss-gallery { grid-template-columns:
//       repeat(var(--moss-gallery-columns, auto-fill), minmax(200px, 1fr)); }
//
// With no author count that is correct — auto-fill picks a repetition count
// that fits, so the 200px floor only decides density. With an author count it
// is a hard `N × 200px + gaps` demand: a `:::gallery 8`
// asks for 1712px inside a 692px text column, and the overflow
// escapes `article.container` and gives the WHOLE document a horizontal
// scrollbar at every viewport, desktop included: a document-level scroll,
// not a defect in the `data-width` escape the cards use.
//
// site.css now splits the two jobs by selector (`.moss-gallery` vs
// `.moss-gallery[data-columns]`), which is why `crates/moss-core/src/ast/
// hooks.rs` emits `data-columns="N"` alongside `--moss-gallery-columns: N` —
// `repeat()` needs the value, the cascade needs a hook, and CSS cannot branch
// on "is this custom property set?".

import { test, expect } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { assetAliases } from '../../../../../scripts/asset-aliases.mjs';

const CSS = fs.readFileSync(
  path.join(assetAliases()['@moss-build-assets'], 'css/site.css'), 'utf8');

// Tokens are generated from tokens.json and prepended at build time; site.css
// is rules-only. `--moss-space-sm` is the gallery's gap AND the term the
// mobile equal-share calc subtracts, so it must match what production emits
// (1rem) or the share arithmetic under test is not the shipped arithmetic.
//
// Values are copied verbatim from the `spacing` group of
// crates/moss-core/src/contract/tokens.json. That is fussier than it looks: a
// token this block omits does NOT fall back to something sensible — `var()`
// with no fallback and no definition makes the whole declaration invalid at
// computed-value time, so the property silently reverts to its initial value.
// An omitted token therefore reads as "moss doesn't set this", which is the
// opposite of the truth and cannot fail a test. `--moss-space-xl` was missing
// here, which is why `article img { margin: var(--moss-space-xl) 0 }` — the
// declaration that put 96px of dead space into every gallery row on every
// shipped site — computed to 0 in this harness and had no symptom to catch.
const TOKENS = `:root{
  --moss-space-xs:0.5rem; --moss-space-sm:1rem; --moss-space-md:1.5rem;
  --moss-space-lg:2rem; --moss-space-xl:3rem; --moss-space-2xl:4rem;
  --moss-color-surface:#f4f4f4; --moss-color-bg:#fff; --moss-color-text:#111;
}`;
const GAP = 16; // --moss-space-sm at the default 16px root

/**
 * A gallery inside a fixed-width box standing in for `article.container`'s
 * text column. `count === null` is the count-less `:::gallery` form (no
 * data-columns, no custom property) — the auto-fill path.
 *
 * The `<article>` wrapper is load-bearing, not decoration. moss's prose rules
 * are scoped `article …`, so a fixture that omits the ancestor cannot see any
 * of them reach into a component — and this file's harness omitted it for a
 * year while `article img { margin: xl 0 }` put 96px of dead space into every
 * gallery row on every shipped site. A harness that is missing the ancestor
 * production always has is a harness that answers an easier question.
 */
function galleryPage({ count, items, boxWidth }) {
  const attrs = count === null
    ? ''
    : ` data-columns="${count}" style="--moss-gallery-columns: ${count}"`;
  const cells = Array.from({ length: items }, (_, i) =>
    `<div class="moss-gallery-item" id="item-${i}">`
    // 1×1 transparent GIF. `.moss-gallery-item img` is `width: 100%; height:
    // auto`, so a 1:1 source makes each cell exactly as tall as its track is
    // wide — which is what the vertical assertions below measure against.
    + `<img src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7" alt="">`
    + `</div>`).join('');
  return `<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>${TOKENS}</style><style>${CSS}</style>
<style>html,body{margin:0}#col{width:${boxWidth}px;margin:0 auto}</style>
</head><body><article class="container"><div id="col">
<div class="moss-gallery" id="g"${attrs}>${cells}</div>
</div></article></body></html>`;
}

const tracks = (page) =>
  page.locator('#g').evaluate((el) =>
    getComputedStyle(el).gridTemplateColumns.split(' ').map(parseFloat));

// The overflow measurement is deliberately the ITEMS' right edge against the
// gallery's, not `scrollWidth` and not the document's:
//   - `el.scrollWidth` on the gallery reports the padding box (692) even while
//     a track sits at x=1886. It cannot see this bug at all.
//   - site.css carries `body { overflow-x: hidden }`, which clips
//     document-level overflow silently — the same trap the content-width
//     escape's comment calls out.
// Geometry is the only witness that survives both.
const boxes = (page) =>
  page.locator('#g').evaluate((el) => {
    const r = el.getBoundingClientRect();
    const rights = [...el.children].map((c) => c.getBoundingClientRect().right);
    return { width: r.width, right: r.right, itemsRight: Math.max(...rights) };
  });

test.describe('desktop: an author count is honoured exactly and still fits', () => {
  // 8 is a homepage portrait row; 2 and 4 are the ordinary cases. The
  // 692px box is the real `--moss-content-width` text column at 1440px.
  for (const count of [2, 4, 8]) {
    test(`:::gallery ${count} lays out ${count} tracks inside the column`, async ({ page }) => {
      await page.setViewportSize({ width: 1440, height: 900 });
      await page.setContent(galleryPage({ count, items: count, boxWidth: 692 }));

      const t = await tracks(page);
      expect(t, 'author count is the track count').toHaveLength(count);

      // Equal tracks that consume exactly the column, gaps included.
      const total = t.reduce((a, b) => a + b, 0) + GAP * (count - 1);
      expect(total).toBeCloseTo(692, 0);
      for (const w of t) expect(Math.abs(w - t[0])).toBeLessThanOrEqual(1);

      const b = await boxes(page);
      expect(b.itemsRight, 'no cell spills past the gallery box').toBeLessThanOrEqual(
        b.right + 1,
      );
    });
  }
});

test('the 200px track floor never applies to a counted gallery', async ({ page }) => {
  // The regression itself: 8 × 200px + 7 gaps = 1712px demanded of a 692px
  // column. Any track at/above 200px here means the floor leaked back in.
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.setContent(galleryPage({ count: 8, items: 8, boxWidth: 692 }));
  const t = await tracks(page);
  for (const w of t) expect(w).toBeLessThan(200);
  expect(t.reduce((a, b) => a + b, 0) + GAP * 7).toBeCloseTo(692, 0);
});

test('count-less gallery keeps auto-fill density', async ({ page }) => {
  // Unchanged behaviour, pinned so the selector split cannot quietly move it:
  // 200px floor + 16px gaps in 692px fits 3 columns (3×200+32=632<=692) and
  // not 4 (4×200+48=848).
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.setContent(galleryPage({ count: null, items: 6, boxWidth: 692 }));
  const t = await tracks(page);
  expect(t).toHaveLength(3);
  const b = await boxes(page);
  expect(b.itemsRight).toBeLessThanOrEqual(b.right + 1);
});

test('count-less gallery below its own 200px floor still fits', async ({ page }) => {
  // `min(200px, 100%)`: a 140px container cannot be handed a 200px track.
  await page.setViewportSize({ width: 375, height: 800 });
  await page.setContent(galleryPage({ count: null, items: 3, boxWidth: 140 }));
  const t = await tracks(page);
  expect(t).toHaveLength(1);
  expect(t[0]).toBeCloseTo(140, 0);
});

test.describe('below 48rem the count is a maximum, not a mandate', () => {
  test('8-up reflows to fewer, touch-sized tracks', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 800 });
    // 321px is the real text column at a 375px viewport.
    await page.setContent(galleryPage({ count: 8, items: 8, boxWidth: 321 }));
    const t = await tracks(page);
    expect(t.length, 'fewer than the authored 8').toBeLessThan(8);
    for (const w of t) {
      expect(w, 'every track clears the 88px touch floor').toBeGreaterThanOrEqual(87.5);
    }
    const b = await boxes(page);
    expect(b.itemsRight).toBeLessThanOrEqual(b.right + 1);
  });

  test('a gallery that already fits keeps its authored count', async ({ page }) => {
    // The reason the mobile rule carries the equal-share term instead of a
    // bare 88px floor: a bare floor would re-flow this 2-up into 3 tracks.
    await page.setViewportSize({ width: 375, height: 800 });
    await page.setContent(galleryPage({ count: 2, items: 2, boxWidth: 321 }));
    const t = await tracks(page);
    expect(t).toHaveLength(2);
    expect(t.reduce((a, b) => a + b, 0) + GAP).toBeCloseTo(321, 0);
  });
});

test.describe('a gallery cell is exactly as tall as its picture', () => {
  // The vertical companion to everything above, and the reason the fixture now
  // sits inside `<article>`.
  //
  // moss gives prose images a full-bandwidth gap (`article img { margin: xl
  // 0 }`) so a lone standalone image breathes. That rule reaches every image
  // in the document by descendant selector, so each component that lays images
  // out ITSELF has to opt back out — `.moss-image img`, `.moss-grid-card img`
  // and `.moss-gallery-item img` all carry `margin: 0` for exactly this
  // reason. The gallery was the one that forgot, and nothing could catch it:
  // the rule is a specificity question between two stylesheet selectors, which
  // jsdom cannot answer, and this file's harness had no `<article>` for the
  // losing selector to match.
  //
  // Without the rule, at a 390px viewport, a portrait strip (`:::gallery 8`, reflowed to 3 columns × 3 rows) occupied
  // 630px to show 341px of avatars. The gap is not a gap — it is 96px per row
  // of nothing, and it grows with every wrap.
  const dead = (page) =>
    page.locator('#g').evaluate((el) => {
      const rows = new Map();
      for (const cell of el.children) {
        const img = cell.querySelector('img');
        const c = cell.getBoundingClientRect(), i = img.getBoundingClientRect();
        const key = Math.round(c.top);
        if (!rows.has(key)) rows.set(key, { cell: c.height, img: i.height });
      }
      const r = [...rows.values()];
      return {
        rows: r.length,
        worst: Math.max(...r.map((x) => x.cell - x.img)),
        total: el.getBoundingClientRect().height,
      };
    });

  test('a single desktop row carries no band above or below', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.setContent(galleryPage({ count: 4, items: 4, boxWidth: 692 }));
    const d = await dead(page);
    expect(d.rows).toBe(1);
    expect(d.worst, 'cell height is the image height').toBeLessThanOrEqual(1);
  });

  test('a wrapped mobile gallery costs only its gaps', async ({ page }) => {
    // the homepage case: 8 avatars in a 321px column reflow to 3
    // columns × 3 rows. Total height must be 3 tracks plus 2 gaps and nothing
    // else — with the leak this measured 3 tracks + 2 gaps + 288px.
    await page.setViewportSize({ width: 375, height: 800 });
    await page.setContent(galleryPage({ count: 8, items: 8, boxWidth: 321 }));

    const t = await tracks(page);
    const d = await dead(page);
    expect(d.worst, 'no dead band in any row').toBeLessThanOrEqual(1);

    // Square source + `width: 100%` ⇒ a row is exactly one track tall.
    const expected = d.rows * t[0] + GAP * (d.rows - 1);
    expect(d.total).toBeCloseTo(expected, 0);
  });
});

test('no track overflow at any viewport, counted or not', async ({ page }) => {
  // Swept rather than spot-checked because the two rules hand off at 48rem
  // and the mobile one is an inequality between a fixed floor and a
  // percentage share — the seam is where a track floor would reappear.
  //
  for (const width of [1440, 1280, 1024, 768, 480, 375, 320]) {
    for (const count of [null, 2, 4, 8, 12]) {
      await page.setViewportSize({ width, height: 800 });
      // Box tracks the viewport so the gallery is always asked to fit
      // something real rather than a fixed desktop column.
      await page.setContent(
        galleryPage({ count, items: 12, boxWidth: Math.min(692, width - 48) }),
      );
      const b = await boxes(page);
      expect(
        b.itemsRight,
        `overflow at ${width}px with count=${count}`,
      ).toBeLessThanOrEqual(b.right + 1);
    }
  }
});
