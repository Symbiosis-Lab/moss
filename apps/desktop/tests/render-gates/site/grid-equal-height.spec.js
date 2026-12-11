// @ts-check
// Home `:::grid` card cells must be equal height across a row.
//
// The `.moss-grid` container declares `align-items: flex-start` (so prose
// `.moss-grid-card` cells top-align), which overrides CSS-Grid's default
// `stretch`. Without a per-cell `align-self: stretch` on the resolved
// `.moss-card`, each card sizes to its own content and a row of cards with
// varying title lengths renders ragged. This spec injects the real
// `site.css` and asserts the three `.moss-grid > .moss-card` cells in one row
// are pairwise-equal height. The listing grid is NOT covered here — see the
// note at the foot of this file.
import { test, expect } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { assetAliases } from '../../../../../scripts/asset-aliases.mjs';

const CSS = fs.readFileSync(
  path.join(assetAliases()['@moss-build-assets'], 'css/site.css'), 'utf8');

// Tokens are normally generated from tokens.json and prepended at build time;
// site.css itself is rules-only. Supply the few the grid layout reads so the
// hermetic page lays out deterministically.
const TOKENS = `:root{
  --moss-space-2xs:4px; --moss-space-xs:6px; --moss-space-sm:8px;
  --moss-space-md:24px; --moss-space-lg:32px;
  --moss-color-surface:#f4f4f4; --moss-color-bg:#fff; --moss-color-text:#111;
  --moss-color-muted:#666; --moss-border-light:#ddd;
  /* 150px so 600px keeps all three cards in ONE row: auto-fill fits 3 columns
     of 150px with two 32px gaps (450+64=514<=600), but not 4. */
  --moss-card-min:150px;
}`;

// One `.moss-grid` row of three resolved cards with deliberately unequal
// title lengths (1 word / 3 words / long wrapping title). Covers are
// equal-height (`aspect-ratio: 4/3` at equal 1fr column widths), so any card
// height difference comes solely from the content band — which `align-self:
// stretch` is meant to equalize. The cover is a real image rather than the
// `.moss-card-no-cover` placeholder, so the fixture is markup grid_card.rs
// actually emits and no coverless-state rule applies to it.
function card(title) {
  return `<a href="#" class="moss-card">`
    + `<div class="moss-card-cover"><img src="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw==" alt=""></div>`
    + `<div class="moss-card-body moss-card-content">`
    + `<span class="moss-card-meta">2024</span>`
    + `<span class="moss-card-title">${title}</span>`
    + `</div></a>`;
}

function gridPage(layoutAttr, containerClass) {
  const cards =
    card('A')
    + card('Two Words Here')
    + card('This Is A Deliberately Very Long Multi Word Card Title That Wraps Across Several Lines');
  return `<!doctype html><html><head><meta charset="utf-8">
<style>${TOKENS}</style><style>${CSS}</style>
<style>body{margin:0}#wrap{width:600px}</style>
</head><body><div id="wrap">
<div class="${containerClass}"${layoutAttr}>${cards}</div>
</div></body></html>`;
}

async function rowHeights(page, cellSelector) {
  return page.locator(cellSelector).evaluateAll(
    els => els.map(el => el.getBoundingClientRect().height));
}

test('`:::grid` card cells in a row are equal height', async ({ page }) => {
  await page.setContent(gridPage(' data-columns="3"', 'moss-grid'));
  const heights = await rowHeights(page, '.moss-grid > .moss-card');
  expect(heights.length).toBe(3);
  const max = Math.max(...heights);
  const min = Math.min(...heights);
  expect(max - min).toBeLessThanOrEqual(1);
});

// The listing-grid half of this gate was retired. It guarded
// `align-self: stretch` against `align-items: flex-start` — a conflict that
// exists only inside `.moss-grid`, which the test above owns — and on the
// listing grid equal height now comes from the shared subgrid tracks anyway.
// tests/render-gates/site/card-media-track.spec.js asserts it there, with
// ragged titles, on both sides of the `@supports` gate.
