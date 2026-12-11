// @ts-check
import { test, expect } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { assetAliases } from '../../../../../scripts/asset-aliases.mjs';

/**
 * Regression test for the link-preview card layout.
 *
 * Background: an earlier "friend-card" implementation rendered a tiny 16×16
 * favicon next to the domain. A global `img { max-width: 100%; height: auto;
 * margin: 2rem 0 }` rule caused 192×192 favicons (the typical size that sites
 * serve via <link rel="icon">) to stretch and fill the card width, producing a
 * "blurred horizontal strip." Unit tests passed because they only checked HTML
 * strings, not the cascade.
 *
 * This test executes the moss CSS in a real browser and asserts:
 *
 *  1. The favicon renders at exactly 16×16, even when its natural intrinsic
 *     size is much larger. This is the core regression.
 *  2. The card has at most two text rows (title + favicon/domain). The
 *     description span is intentionally absent in the new minimalist design.
 *  3. With no title (cold-cache fallback), the card collapses to a single
 *     domain row — no URL is duplicated as a fake title.
 *  4. The global `article img` rule does NOT bleed onto the favicon (specificity
 *     check: `img.link-preview-favicon` must win).
 */

// Read embedded site CSS straight from the source so the test catches drift
// between the test fixture and what's actually shipped.
const SITE_CSS = fs.readFileSync(
  path.resolve(assetAliases()['@moss-build-assets'], 'css/site.css'),
  'utf8',
);

// 192×192 PNG (real link[rel=icon] sizes are commonly 192×192 or 512×512).
// The body is meaningless; only the natural-size header matters for layout.
const BIG_FAVICON_DATA_URL =
  'data:image/svg+xml;utf8,' +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" width="192" height="192">' +
      '<rect width="192" height="192" fill="hotpink"/></svg>',
  );

function buildPage({ withTitle, withFavicon, theme }) {
  const titleSpan = withTitle
    ? '<span class="link-preview-title">Example Page</span>'
    : '';
  const faviconImg = withFavicon
    ? `<img class="link-preview-favicon" src="${BIG_FAVICON_DATA_URL}" width="16" height="16" alt="">`
    : '';
  const themeAttr = theme ? ` data-theme="${theme}"` : '';
  return `<!doctype html>
<html${themeAttr}><head><meta charset="utf-8"><style>${SITE_CSS}</style></head>
<body>
  <article class="container">
    <div class="moss-grid" data-columns="2">
      <a href="https://example.com" class="moss-grid-card link-preview" target="_blank" rel="noopener">
        ${titleSpan}<span class="link-preview-domain">${faviconImg}example.com</span>
      </a>
    </div>
  </article>
</body></html>`;
}

// Compute relative luminance per WCAG 2.x. Inputs are CSS rgb()/rgba() strings.
function relativeLuminance(rgbStr) {
  const m = rgbStr.match(/rgba?\(([^)]+)\)/);
  if (!m) throw new Error(`unparseable color: ${rgbStr}`);
  const [r, g, b] = m[1].split(',').slice(0, 3).map((s) => {
    const v = Number(s.trim()) / 255;
    return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrastRatio(a, b) {
  const la = relativeLuminance(a);
  const lb = relativeLuminance(b);
  const [hi, lo] = la > lb ? [la, lb] : [lb, la];
  return (hi + 0.05) / (lo + 0.05);
}

test('favicon renders at exactly 16×16, never stretches to fill the card', async ({ page }) => {
  await page.setContent(buildPage({ withTitle: true, withFavicon: true }));

  const favicon = page.locator('.link-preview-favicon');
  await expect(favicon).toBeVisible();

  const box = await favicon.boundingBox();
  expect(box).not.toBeNull();
  expect(box.width).toBe(16);
  expect(box.height).toBe(16);
});

test('card has at most two text rows: title + domain (no description)', async ({ page }) => {
  await page.setContent(buildPage({ withTitle: true, withFavicon: true }));

  // Description span must not exist — removed from the design.
  await expect(page.locator('.link-preview-desc')).toHaveCount(0);
  // Legacy `.friend-card` class from the pre-rename design must not appear.
  await expect(page.locator('.friend-card')).toHaveCount(0);

  // Card height should be ~2 rows of text + padding. A stretched-favicon
  // regression pushes this well past 150px (the favicon's natural 192px
  // height bleeds into the row when the cascade fight is lost).
  const card = page.locator('.link-preview');
  const box = await card.boundingBox();
  expect(box).not.toBeNull();
  expect(box.height).toBeLessThan(120);
});

test('no-title card collapses to single domain row', async ({ page }) => {
  // Cold-cache fallback: no title, with favicon. Card should be a single,
  // short row showing only the domain — never duplicate the URL as a title.
  await page.setContent(buildPage({ withTitle: false, withFavicon: true }));

  await expect(page.locator('.link-preview-title')).toHaveCount(0);
  await expect(page.locator('.link-preview-domain')).toContainText('example.com');

  const card = page.locator('.link-preview');
  const box = await card.boundingBox();
  expect(box).not.toBeNull();
  // One row + padding. If the favicon stretched to its 192px natural size,
  // this would balloon past 200px.
  expect(box.height).toBeLessThan(80);
});

test('global article img rule does not stretch the favicon (specificity check)', async ({ page }) => {
  // The earlier bug was a global `img { max-width: 100%; height: auto }` rule
  // scoped only by its loose specificity. We've since scoped it to `article img`
  // AND raised the favicon selector to `.link-preview img.link-preview-favicon`
  // (specificity 0,2,1) so it beats the also-present `.moss-grid-card img`
  // (0,1,1) rule that sets `aspect-ratio: 1/1; object-fit: cover; border-radius: 8px`.
  await page.setContent(buildPage({ withTitle: true, withFavicon: true }));

  const computed = await page.locator('.link-preview-favicon').evaluate((el) => {
    const s = getComputedStyle(el);
    return {
      width: s.width,
      height: s.height,
      marginTop: s.marginTop,
      marginBottom: s.marginBottom,
      aspectRatio: s.aspectRatio,
      objectFit: s.objectFit,
      borderRadius: s.borderRadius,
    };
  });
  expect(computed.width).toBe('16px');
  expect(computed.height).toBe('16px');
  // 0 vertical margin — the `2rem` from the article-img rule must not apply.
  expect(computed.marginTop).toBe('0px');
  expect(computed.marginBottom).toBe('0px');
  // None of `.moss-grid-card img`'s declarations may leak through:
  // - aspect-ratio: 1/1 would fight width:16px on flex/auto-height layouts
  // - object-fit: cover would crop the favicon image
  // - border-radius: 8px is too rounded for a 16px icon
  expect(computed.aspectRatio).not.toBe('1 / 1');
  expect(computed.objectFit).toBe('contain');
  expect(computed.borderRadius).toBe('2px');
});

test('adversarial .moss-grid-card img rule does not engulf the favicon', async ({ page }) => {
  // Defense-in-depth: if a future change to `.moss-grid-card img` (or any
  // similar parent selector) tries to stretch images inside cards, the
  // favicon's `.link-preview img.link-preview-favicon` (0,2,1) selector
  // must still win over a hypothetical `.moss-grid-card img` (0,1,1).
  await page.setContent(buildPage({ withTitle: true, withFavicon: true }));
  // Inject an aggressive rule at the same specificity tier as the existing
  // .moss-grid-card img rule. It must NOT win over our favicon selector.
  await page.addStyleTag({ content: `
    .moss-grid-card img { width: 100% !important; height: auto !important; }
  `.replace(/!important/g, '') }); // !important would always win; fair test uses normal weight

  const box = await page.locator('.link-preview-favicon').boundingBox();
  expect(box).not.toBeNull();
  expect(box.width).toBe(16);
  expect(box.height).toBe(16);
});

// Dark-mode contrast guards.
//
// Originally caught after the redesign shipped: with only a domain row left on
// the card (no description, no hero), the cards became near-invisible in dark
// mode because `--moss-color-surface` is #252017 and `--moss-color-bg` #1c1914,
// which have ~1.5:1 contrast — below any usable card-vs-page separation. Light mode
// has the same low contrast but the cards' dark text gives them visual weight.
//
// The fix was a 1px border using `--moss-border-light`. These tests pin the
// invariants: card has a non-transparent border, edge contrast is meaningful,
// and the rules apply in BOTH themes.

test.describe('dark mode legibility', () => {
  for (const theme of ['light', 'dark']) {
    test(`card has a visible border in ${theme} mode`, async ({ page }) => {
      await page.setContent(buildPage({ withTitle: false, withFavicon: false, theme }));

      const data = await page.locator('.link-preview').evaluate((el) => {
        const cs = getComputedStyle(el);
        const body = getComputedStyle(document.body);
        return {
          borderTopWidth: cs.borderTopWidth,
          borderTopStyle: cs.borderTopStyle,
          borderTopColor: cs.borderTopColor,
          backgroundColor: cs.backgroundColor,
          bodyBg: body.backgroundColor,
        };
      });

      // Border must be present (not `0px` or `none`).
      expect(data.borderTopWidth).not.toBe('0px');
      expect(data.borderTopStyle).not.toBe('none');
      // Border color must not be transparent — that would defeat the purpose.
      expect(data.borderTopColor).not.toMatch(/^rgba\(0, 0, 0, 0\)$|^transparent$/);
      // Card-vs-body edge contrast: prefer the border to be more
      // distinguishable from the body bg than the card surface alone is.
      const surfaceVsBody = contrastRatio(data.backgroundColor, data.bodyBg);
      const borderVsBody = contrastRatio(data.borderTopColor, data.bodyBg);
      expect(borderVsBody).toBeGreaterThan(surfaceVsBody);
    });
  }
});
