// @ts-check
import { test, expect } from '../../support/browser-test';

/**
 * Regression test: nav wraps based on actual content fit, not a viewport heuristic.
 *
 * Before this fix, the nav hard-switched to a 2-row CSS Grid at any viewport
 * ≤ 64rem (1024px), forcing "Site Name" onto row 1 and "nav-links + toggle"
 * onto row 2 — even when there was plenty of horizontal room for a single row
 * (e.g., 960px viewport with a short site name + one nav link). A long site
 * name ("Center for Coastal Weather Observation") with 3 short nav items at
 * ~1060px has room for a single row but was still forced onto two rows by
 * the viewport media query.
 *
 * The fix: content-aware flex-wrap on .nav-content + clamp() squeeze on
 * .nav-links gap and font-size.
 *
 * Serve crates/moss-build/tests/fixtures/snapshot-sites/basic-site/expected on port 8765 before running:
 *   cd ../../crates/moss-build/tests/fixtures/snapshot-sites/basic-site/expected && python3 -m http.server 8765
 *   npx playwright test tests/e2e/nav-single-row.spec.js
 *
 * basic-site has: site-name "Basic Site Homepage" + 1 nav link "About" +
 * theme toggle. Intrinsic width is short, so its nav should fit a single row
 * down to roughly 400px. Long-name tests mutate the site-name text via
 * page.evaluate() to exercise the long-site-name regression without needing
 * a separate fixture.
 */

const BASE = 'http://localhost:8765/';
const LONG_SITE_NAME = 'Center for Coastal Weather Observation';

// Single-row invariant: nav-left and nav-links share the same baseline (same
// vertical-center y), within a small tolerance. Tolerance is ~8px because
// clamp()'d font-size changes line-box height slightly at different widths.
async function assertSingleRow(page, tolerancePx = 8) {
  const left = await page.locator('.nav-left').boundingBox();
  const links = await page.locator('.nav-links').boundingBox();
  expect(left).not.toBeNull();
  expect(links).not.toBeNull();
  const leftCenter = left.y + left.height / 2;
  const linksCenter = links.y + links.height / 2;
  expect(Math.abs(leftCenter - linksCenter)).toBeLessThanOrEqual(tolerancePx);
}

// Icons-aligned invariant: .nav-icons shares the same row as .nav-links.
// Regression: .nav-right { flex-wrap: wrap } allowed nav-icons to drop below
// nav-links when many nav items (e.g. 5) filled the row — the theme toggle
// appeared on a second line. Fixed by flex-wrap: nowrap on .nav-right.
async function assertIconsAligned(page, tolerancePx = 8) {
  const icons = await page.locator('.nav-icons').boundingBox();
  const links = await page.locator('.nav-links').boundingBox();
  expect(icons).not.toBeNull();
  expect(links).not.toBeNull();
  const iconsCenter = icons.y + icons.height / 2;
  const linksCenter = links.y + links.height / 2;
  expect(Math.abs(iconsCenter - linksCenter)).toBeLessThanOrEqual(tolerancePx);
}

// Two-row invariant: nav-links sits strictly below nav-left.
async function assertTwoRows(page) {
  const left = await page.locator('.nav-left').boundingBox();
  const links = await page.locator('.nav-links').boundingBox();
  expect(left).not.toBeNull();
  expect(links).not.toBeNull();
  // nav-links must start at or below nav-left's bottom (small tolerance for
  // sub-pixel rounding).
  expect(links.y).toBeGreaterThanOrEqual(left.y + left.height - 2);
}

async function setLongSiteName(page) {
  await page.locator('.site-name').evaluate((el, text) => {
    el.textContent = text;
  }, LONG_SITE_NAME);
}

test.describe('Nav single-row regression — short site name', () => {
  // basic-site: short name + 1 nav link should never wrap until very narrow.
  for (const width of [1200, 960, 800, 700]) {
    test(`nav is single row at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 600 });
      await page.goto(BASE);
      await assertSingleRow(page);
    });
  }
});

test.describe('Nav single-row regression — long site name (long-name scenario)', () => {
  // Long name + nav link at viewport widths that previously triggered the
  // ≤64rem grid switch.
  for (const width of [1200, 1060, 960, 800]) {
    test(`long site-name stays single row at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 600 });
      await page.goto(BASE);
      await setLongSiteName(page);
      await assertSingleRow(page);
    });
  }
});

test.describe('Nav wraps when content genuinely overflows', () => {
  // At very narrow viewports, the nav must actually wrap to row 2 — the fix
  // shouldn't silently trade premature-wrap for never-wrap.
  test('nav wraps to 2 rows at 340px (above hamburger threshold)', async ({ page }) => {
    // 340px is above the 20rem (320px) hamburger threshold so nav-links is
    // still a visible flex row, just on row 2.
    await page.setViewportSize({ width: 340, height: 600 });
    await page.goto(BASE);
    await setLongSiteName(page);
    await assertTwoRows(page);
  });
});

test.describe('Nav stays single-row below 32rem when content fits (regression)', () => {
  // Regression: v2 of the mobile edge-alignment rule used `flex: 1 1 100%` on
  // .nav-right, which silently *forced* a wrap to row 2 below 32rem regardless
  // of content size. That broke minimal-nav sites (short title +
  // theme toggle) which had everything on one row pre-fix. The v3 fix uses
  // `flex: 1 1 auto` (grow when there's room, wrap only when content demands)
  // + `margin-inline-start: auto` on .nav-icons to keep edge alignment
  // without forcing wrap.
  //
  // basic-site has the minimal-nav profile (short name + 1 link + toggle), so
  // its nav must stay single-row across the entire <32rem band.
  for (const width of [510, 480, 414, 375, 360, 340]) {
    test(`short-content nav is single row at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 700 });
      await page.goto(BASE);
      await assertSingleRow(page);
    });
  }
});

test.describe('Nav icons anchor to right gutter below 32rem (regression)', () => {
  // The other half of the v3 fix: when nav-right is grown by `flex: 1 1 auto`,
  // `.nav-icons { margin-inline-start: auto }` must push the icons cluster to
  // the inline-end (right) gutter. Catches if the margin-auto trick is broken
  // by future changes (e.g. a `justify-content` override that supersedes it).
  //
  // Tolerance is generous because the icon button has internal padding and
  // we're asserting the cluster sits within ~12px of the container right edge.
  async function assertIconsRightAnchored(page, tolerancePx = 12) {
    const icons = await page.locator('.nav-icons').boundingBox();
    const container = await page.locator('.nav-content').boundingBox();
    expect(icons).not.toBeNull();
    expect(container).not.toBeNull();
    expect(container.x + container.width - icons.x - icons.width).toBeLessThanOrEqual(tolerancePx);
  }

  for (const width of [510, 414, 375, 340]) {
    test(`nav-icons flush right at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 700 });
      await page.goto(BASE);
      await assertIconsRightAnchored(page);
    });
  }
});

test.describe('Nav icons stay on same row as nav-links (regression)', () => {
  // Regression: .nav-right { flex-wrap: wrap } let nav-icons (theme toggle)
  // drop below nav-links when many links filled the row width of .nav-right.
  // Observed on a site with 5 nav items. Fixed by flex-wrap: nowrap on .nav-right.
  // basic-site has only 1 nav link, which never triggers the wrap, so we inject
  // extra links via evaluate() to simulate a 5-item nav.
  async function addManyNavLinks(page) {
    await page.locator('.nav-links').evaluate((el) => {
      for (let i = 0; i < 4; i++) {
        const a = document.createElement('a');
        a.href = '#';
        a.textContent = `Item ${i + 2}`;
        el.appendChild(a);
      }
    });
  }

  for (const width of [1200, 960, 800, 700, 600]) {
    test(`icons aligned with nav-links at ${width}px (many links)`, async ({ page }) => {
      await page.setViewportSize({ width, height: 600 });
      await page.goto(BASE);
      await addManyNavLinks(page);
      await assertIconsAligned(page);
    });
  }
});
