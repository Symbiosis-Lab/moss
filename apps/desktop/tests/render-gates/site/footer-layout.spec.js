// @ts-check
import { test, expect } from '../../support/browser-test';

// Visual-regression guards for the default footer:
// `<p class="footer-default">…</p>` immediately followed by
// `<form class="moss-subscribe-form" data-position="footer">…</form>`.
//
// These tests catch regressions that pure CSS-string-match Rust tests
// can't see — specifically layout bugs caused by container display-mode
// changes interacting with pseudo-elements and gap math.
//
// Adding `display: flex` to `footer.container` breaks three things at once:
//   1. The `::before` divider collapsed to 0 width and disappeared.
//   2. A phantom column-gap shifted the link list right of the
//      content edge.
//   3. The same column-gap reduced available row width and
//      stack-wrapped items that should have fit side-by-side.
// All three are fixed with
// a paired `::before { flex-basis: 100% }` override. These tests are
// the CI gate that catches a return of any of the three.
//
// Run order assumes the default-footer fixture is served on :8767 (same
// fixture as footer-active.spec.js — see tests/e2e/README.md).

const BASE = 'http://localhost:8767';

/**
 * @param {import('@playwright/test').Page} page
 */
async function measureFooter(page) {
  return page.evaluate(() => {
    const f = /** @type {HTMLElement} */ (
      document.querySelector('footer.container')
    );
    if (!f) throw new Error('footer.container not found');
    const p = /** @type {HTMLElement} */ (
      f.querySelector('p.footer-default')
    );
    const form = /** @type {HTMLElement} */ (
      f.querySelector('form.moss-subscribe-form[data-position="footer"]')
    );
    if (!p || !form) {
      throw new Error('default-shape footer requires both p.footer-default and form[data-position="footer"]');
    }
    const before = getComputedStyle(f, '::before');
    const fr = f.getBoundingClientRect();
    const pr = p.getBoundingClientRect();
    const formr = form.getBoundingClientRect();
    return {
      footer_x: fr.x,
      footer_w: fr.width,
      footer_paddingLeft: parseFloat(getComputedStyle(f).paddingLeft),
      pseudo_width: parseFloat(before.width),
      pseudo_borderTopWidth: parseFloat(before.borderTopWidth),
      p_x: pr.x,
      p_y: pr.y,
      p_width: pr.width,
      form_x: formr.x,
      form_y: formr.y,
      form_width: formr.width,
    };
  });
}

test.describe('Footer default-shape layout (links + auto-form)', () => {
  test('divider draws across full content width at desktop viewport', async ({
    page,
  }) => {
    // Regression: when `footer.container` becomes `display: flex`, the
    // `::before` pseudo-element becomes a flex item with `content: ""`
    // → 0 main-axis size → border-top draws on a 0-width box → divider
    // invisible. The fix pins `flex-basis: 100%` on the pseudo so its
    // border draws across a full row.
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`${BASE}/`);
    const m = await measureFooter(page);
    // Pseudo should span essentially the full content area (footer
    // width minus left+right padding). Allow a few px of slack for
    // sub-pixel rendering.
    const expectedContentWidth = m.footer_w - 2 * m.footer_paddingLeft;
    expect(m.pseudo_width).toBeGreaterThan(expectedContentWidth - 5);
    // Border-top must still be visible (not 0 due to e.g. `border: none`
    // sneaking in via cascade).
    expect(m.pseudo_borderTopWidth).toBeGreaterThan(0);
  });

  test('link list is left-anchored at the content edge', async ({ page }) => {
    // Regression: a 0-width `::before` flex-item left a column-gap
    // between itself and the link list, shifting the link list right
    // by `var(--moss-space-md)` (~24px). The fix removes the phantom
    // gap by taking the pseudo out of the row (flex-basis: 100% wraps
    // it to its own row).
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`${BASE}/`);
    const m = await measureFooter(page);
    // Link list's left edge must be within ~2px of the footer's
    // content-area start (footer.x + paddingLeft). If a phantom gap
    // returns, this fails by ~24px.
    const contentEdge = m.footer_x + m.footer_paddingLeft;
    expect(Math.abs(m.p_x - contentEdge)).toBeLessThan(3);
  });

  test('link list and form share a row when the viewport allows', async ({
    page,
  }) => {
    // Regression: phantom column-gap reduced available row width and
    // wrap-stacked items that should have fit side-by-side. At 1280px
    // viewport with a typical link list, the two items fit
    // comfortably within `--moss-content-width` (67ch).
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.goto(`${BASE}/`);
    const m = await measureFooter(page);
    // Same row: y-coordinates within a few px (allowing for baseline
    // alignment differences between text and form-input boxes).
    expect(Math.abs(m.p_y - m.form_y)).toBeLessThan(10);
    // And the form is to the right of the link list.
    expect(m.form_x).toBeGreaterThan(m.p_x + m.p_width);
  });

  test('items wrap cleanly at narrow viewport', async ({ page }) => {
    // At 600px the form expands to full width (email.css `max-width:
    // none` below 48rem) and the row can no longer hold both items.
    // Both should remain LEFT-anchored — no `space-between`-style
    // jumping to opposite edges across rows.
    await page.setViewportSize({ width: 600, height: 900 });
    await page.goto(`${BASE}/`);
    const m = await measureFooter(page);
    const contentEdge = m.footer_x + m.footer_paddingLeft;
    // Items wrapped to two rows.
    expect(Math.abs(m.p_y - m.form_y)).toBeGreaterThan(10);
    // Both still left-anchored.
    expect(Math.abs(m.p_x - contentEdge)).toBeLessThan(3);
    expect(Math.abs(m.form_x - contentEdge)).toBeLessThan(3);
    // Divider still visible at narrow widths.
    expect(m.pseudo_width).toBeGreaterThan(m.footer_w - 2 * m.footer_paddingLeft - 5);
    expect(m.pseudo_borderTopWidth).toBeGreaterThan(0);
  });
});
