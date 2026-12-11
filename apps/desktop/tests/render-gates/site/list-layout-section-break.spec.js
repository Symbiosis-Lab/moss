// @ts-check
// Guard for the section break between a page's own content and its
// children listing. `.moss-cards-container:has(> .moss-cards[data-layout="list"])`
// gets a `--moss-space-2xl` top margin so a section break (prose ending,
// listing beginning) reads as a real break — but the margin lives on the
// CONTAINER, not the nested `.moss-cards[list]` element (see the CSS
// comment), and is cancelled out for several predecessors that already own
// their own separation. This spec injects the real site.css and drives
// real Chromium layout (margin collapsing + `:has()` can't be proven by a
// literal string check on the CSS source) across every DOM shape found in
// the fixture corpus:
//   - prose (<p>) before the list -> full 2xl gap
//   - a heading (h1/h2/h3) directly before the list -> tight heading bind
//     (heading's own bottom margin only, no added margin)
//   - a grid-layout listing directly before the list (folder-embed pages can
//     chain embeds back to back) -> grid already carries its own trailing
//     2xl margin (trapped inside its own containment box), so the new rule
//     must NOT add a second one on top
//   - a `.moss-collection-cover-row` (book-open folder-cover layout) before
//     the list -> the cover-row already carries its own lg margin and
//     embeds the folder-title heading one DOM level down
//   - the list container as the very first child of its parent (a bare
//     embed/listing page with nothing above it) -> no margin, since parent
//     `.container` has no padding-top and the margin would otherwise
//     collapse straight through into the page chrome above <article>
import { test, expect } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { assetAliases } from '../../../../../scripts/asset-aliases.mjs';

const CSS = fs.readFileSync(
  path.join(assetAliases()['@moss-build-assets'], 'css/site.css'), 'utf8');

// Tokens are normally generated from tokens.json and prepended at build
// time; site.css itself is rules-only. Use the real production values (not
// arbitrary stand-ins) so margin-collapse math below is exact.
const TOKENS = `:root{
  --moss-space-xs: 8px;
  --moss-space-sm: 16px;
  --moss-space-md: 24px;
  --moss-space-lg: 32px;
  --moss-space-xl: 48px;
  --moss-space-2xl: 64px;
}`;

const LIST_CARDS =
  `<div class="moss-cards-container"><div class="moss-cards" data-layout="list">`
  + `<a href="#" class="moss-card"><div class="moss-card-row"><div class="moss-card-body">`
  + `<h3 class="moss-card-title">Child</h3>`
  + `</div></div></a></div></div>`;

const GRID_CARDS =
  `<div class="moss-cards-container"><div class="moss-cards" data-layout="grid">`
  + `<a href="#" class="moss-card"><div class="moss-card-body moss-card-content"><span class="moss-card-title">Sibling</span></div></a>`
  + `</div></div>`;

// A FLAT (ungrouped) minimal listing: folder_embed.rs emits items directly
// under `.moss-cards[data-layout="minimal"]` with no
// `.moss-cards-minimal-year-group` wrapper whenever the listing isn't
// year-grouped (folders always render flat; articles go flat unless
// children_group is "year" — see children_style_list_always_emits_data_layout_minimal
// / no_group_skip_resort_stays_flat in folder_embed.rs). It has no margin of
// its own anywhere in site.css.
const MINIMAL_FLAT_CARDS =
  `<div class="moss-cards-container"><div class="moss-cards" data-layout="minimal">`
  + `<div class="moss-card">Flat Item</div>`
  + `</div></div>`;

// A year-grouped minimal listing: items are wrapped in
// `.moss-cards-minimal-year-group`, which carries its own margin-bottom (md).
const MINIMAL_YEARGROUP_CARDS =
  `<div class="moss-cards-container"><div class="moss-cards" data-layout="minimal">`
  + `<section class="moss-cards-minimal-year-group minimal"><h2>2024</h2>`
  + `<div class="moss-card">Grouped Item</div></section>`
  + `</div></div>`;

// The "More →" affordance a truncated listing appends after itself
// (folder_embed.rs, `.moss-embed-more`). It sits OUTSIDE
// `.moss-cards-container` as a plain sibling `<p>`, so its own margin-top is
// the entire gap above it — no container margin to collapse against.
const MORE_LINK = `<p class="moss-embed-more"><a href="/archive/">Archive →</a></p>`;

function page(bodyHtml) {
  return `<!doctype html><html><head><meta charset="utf-8">
<style>${TOKENS}</style><style>${CSS}</style>
<style>body{margin:0}</style>
</head><body><article class="container">${bodyHtml}</article></body></html>`;
}

// Measures the gap above the LAST matching list container (not the first) —
// several tests here render two `.moss-cards-container[list]` back to back
// on purpose, and it's always the second one (the one with an actual
// previous sibling) whose margin is under test.
async function gapAboveList(pg) {
  return pg.evaluate(() => {
    const matches = document.querySelectorAll('.moss-cards-container:has(> .moss-cards[data-layout="list"])');
    const container = matches[matches.length - 1];
    const prev = container.previousElementSibling;
    if (!prev) return null; // first child - nothing to measure a gap FROM
    return Math.round(container.getBoundingClientRect().top - prev.getBoundingClientRect().bottom);
  });
}

test('prose before the list gets the full section-break gap (the bug fix)', async ({ page: pg }) => {
  await pg.setContent(page(`<p>Some body prose.</p>${LIST_CARDS}`));
  expect(await gapAboveList(pg)).toBe(64);
});

test('a ul before the list gets the full section-break gap', async ({ page: pg }) => {
  await pg.setContent(page(`<ul><li>one</li></ul>${LIST_CARDS}`));
  expect(await gapAboveList(pg)).toBe(64);
});

test('a folder-title h1 directly before the list keeps the tight heading bind (no added margin)', async ({ page: pg }) => {
  // The only heading level that ever actually carries .moss-folder-title in
  // production (folder_title::render always emits an h1) — its own
  // margin-bottom (md, 24px) is the only gap.
  await pg.setContent(page(`<h1 class="moss-folder-title">Title</h1>${LIST_CARDS}`));
  expect(await gapAboveList(pg)).toBe(24);
});

for (const [level, marginBottom] of [['h2', 16], ['h3', 8]]) {
  test(`a plain ${level} (author heading before an embedded listing) directly before the list keeps the tight bind`, async ({ page: pg }) => {
    // Realistic markup: an author's own heading above an embedded listing
    // shortcode carries no special class (unlike the auto-generated
    // folder-title, which is always h1) — this is the folder-embed-site
    // shape (`<h2 id="...">Recent journal...</h2>` directly above the
    // embedded `.moss-cards-container`).
    await pg.setContent(page(`<${level}>Title</${level}>${LIST_CARDS}`));
    expect(await gapAboveList(pg)).toBe(marginBottom);
  });
}

test('a grid listing directly before a list listing does not double the gap', async ({ page: pg }) => {
  await pg.setContent(page(`${GRID_CARDS}${LIST_CARDS}`));
  // Grid's own trailing 2xl margin is trapped inside its containment box
  // (verified separately below); the list container must add zero more.
  expect(await gapAboveList(pg)).toBe(0);
});

test('a FLAT (ungrouped) minimal listing directly before a list listing still gets the section-break gap', async ({ page: pg }) => {
  // Regression guard: an earlier version of this fix generalized the
  // grid-sibling cancel-rule to `:not([data-layout="list"])`, which also
  // matched a flat minimal listing — but flat minimal has NO margin of its
  // own anywhere (no .moss-cards-minimal-year-group wrapper), so cancelling
  // the section-break gap there silently reintroduced the original bug for
  // this shape. The cancel-rule must stay scoped to grid, and to minimal
  // ONLY when it actually ends in a year-group section (see the next test).
  await pg.setContent(page(`${MINIMAL_FLAT_CARDS}${LIST_CARDS}`));
  expect(await gapAboveList(pg)).toBe(64);
});

test('a YEAR-GROUPED minimal listing directly before a list listing does not double the gap', async ({ page: pg }) => {
  await pg.setContent(page(`${MINIMAL_YEARGROUP_CARDS}${LIST_CARDS}`));
  // The year-group section's own margin-bottom (md, 24px) is the sole gap.
  expect(await gapAboveList(pg)).toBe(0);
});

test('a list listing directly before another list listing gets one section-break gap (not doubled)', async ({ page: pg }) => {
  await pg.setContent(page(`${LIST_CARDS}${LIST_CARDS}`));
  expect(await gapAboveList(pg)).toBe(64);
});

test('a collection cover-row directly before the list keeps the cover-row tight bind', async ({ page: pg }) => {
  const coverRow = `<div class="moss-collection-cover-row"><div class="moss-collection-cover-body">`
    + `<h1 class="moss-folder-title">Title</h1></div></div>`;
  await pg.setContent(page(`${coverRow}${LIST_CARDS}`));
  // Cover-row's own margin (lg, 32px) is the only gap.
  expect(await gapAboveList(pg)).toBe(32);
});

test('a list listing that is the first thing in its parent gets no top margin', async ({ page: pg }) => {
  await pg.setContent(page(LIST_CARDS));
  const container = pg.locator('.moss-cards-container').first();
  await expect(container).toHaveCSS('margin-top', '0px');
});

test('the grid layout itself still carries its own trailing 2xl margin (sanity check)', async ({ page: pg }) => {
  await pg.setContent(page(`${GRID_CARDS}<p data-testid="after">after</p>`));
  const grid = pg.locator('.moss-cards[data-layout="grid"]');
  await expect(grid).toHaveCSS('margin-bottom', '64px');
});

// A truncated listing's "More →" link used to sit only --moss-space-sm (16px)
// below the listing, tighter than the list layout's OWN 32px inter-card gap
// — so under a summary (list-layout) listing it read as glued to the last
// card rather than as the exit from the section. It must clear the largest
// inter-item gap either listing shape produces.
async function gapAboveMoreLink(pg) {
  return pg.evaluate(() => {
    const more = document.querySelector('.moss-embed-more');
    const prev = more?.previousElementSibling;
    if (!more || !prev) return null;
    return Math.round(more.getBoundingClientRect().top - prev.getBoundingClientRect().bottom);
  });
}

test('a More link under a summary (list-layout) listing clears the 32px inter-card gap', async ({ page: pg }) => {
  await pg.setContent(page(`${LIST_CARDS}${MORE_LINK}`));
  const gap = await gapAboveMoreLink(pg);
  expect(gap).toBe(48);
  expect(gap).toBeGreaterThan(32);
});

test('a More link under a flat minimal listing still reads as a section exit', async ({ page: pg }) => {
  await pg.setContent(page(`${MINIMAL_FLAT_CARDS}${MORE_LINK}`));
  const gap = await gapAboveMoreLink(pg);
  expect(gap).toBe(48);
});

// folder_embed.rs inserts <hr class="moss-child-section-divider" /> as a
// direct sibling of the folder and article cards, INSIDE the same
// .moss-cards[data-layout="list"] flex container (not at the
// .moss-cards-container level) — so it already receives the container's
// --moss-space-lg (32px) flex `gap` on both sides. The divider's own margin
// must only top that up to --moss-space-xl (48px) total per side, not stack
// a second full --moss-space-lg on top of it (which would give 64px, double
// the 32px gap between two ordinary peer cards).
const FOLDER_CARD =
  `<a href="#" class="moss-card"><div class="moss-card-row"><div class="moss-card-body">`
  + `<h3 class="moss-card-title">Folder</h3>`
  + `</div></div></a>`;

const ARTICLE_CARD =
  `<a href="#" class="moss-card"><div class="moss-card-row"><div class="moss-card-body">`
  + `<h3 class="moss-card-title">Article</h3>`
  + `</div></div></a>`;

const SUMMARY_LIST_WITH_DIVIDER =
  `<div class="moss-cards-container"><div class="moss-cards" data-layout="list">`
  + FOLDER_CARD
  + `<hr class="moss-child-section-divider" />`
  + ARTICLE_CARD
  + `</div></div>`;

function gapAroundDivider(pg) {
  return pg.evaluate(() => {
    const cards = Array.from(document.querySelectorAll('.moss-card'));
    const folderCard = cards.find((c) => c.textContent.includes('Folder'));
    const articleCard = cards.find((c) => c.textContent.includes('Article'));
    const hr = document.querySelector('hr.moss-child-section-divider');
    return {
      above: Math.round(hr.getBoundingClientRect().top - folderCard.getBoundingClientRect().bottom),
      below: Math.round(articleCard.getBoundingClientRect().top - hr.getBoundingClientRect().bottom),
    };
  });
}

test('the child-section divider between folder cards and article cards totals one space step above the peer-card gap on each side', async ({ page: pg }) => {
  await pg.setContent(page(SUMMARY_LIST_WITH_DIVIDER));
  const { above, below } = await gapAroundDivider(pg);
  expect(above).toBe(48);
  expect(below).toBe(48);
});
