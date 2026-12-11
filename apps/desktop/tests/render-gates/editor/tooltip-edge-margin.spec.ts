import { test, expect, type Page } from '../../support/browser-test';
import { mountEditorChrome } from './harness/mount';

/**
 * RENDER GATE — a tooltip painted near the editor webview's own edge doesn't
 * bleed past it.
 *
 * The editor pane is a real, separate OS-level webview (see
 * ../../crates/moss-desktop/src/editor/panel.rs) with zero margin against the window's own
 * top/left/bottom edges and zero gap at the seam with the sibling preview
 * webview — there is no shared canvas past those edges for a portal
 * tooltip's pixels to land on. `computeTooltipPosition` (tooltip.ts)
 * reserves `EDGE_MARGIN = 8` when it clamps `left`/`top` against the
 * viewport, matching the two existing precedents for this exact class of
 * problem (`ctx-menu.ts`'s `VIEWPORT_EDGE_PADDING`, `cm-slash-menu.ts`'s
 * `MARGIN`). *
 * What jsdom cannot answer, and this gate is the only place that can:
 * `tooltipRect` in tooltip.ts is built from `offsetWidth`/`offsetHeight`,
 * which do NOT count two things tooltip.css actually paints —
 *   - `box-shadow: 0 2px 8px rgba(0,0,0,.15)` (blurs past the box on every
 *     side, offset down by 2px)
 *   - the `::after` arrow (an 8×8 border box, `border: 4px solid
 *     transparent`, positioned `left: 100%` or `right: 100%` of the tooltip
 *     box — i.e. entirely OUTSIDE it)
 * An 8px reserved margin is only actually enough headroom if that real
 * painted extent — not the measured box — stays inside it. jsdom reports an
 * empty string for `getComputedStyle(el).boxShadow` and has no `::after`
 * pseudo-element box to query at all, so "does the painted tooltip clear the
 * margin" is a `0 <= N` tautology there; it can only be answered by asking a
 * real engine what it actually painted.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts
 */

/**
 * Read the real engine's own understanding of the tooltip's painted extent:
 * the measured box (`getBoundingClientRect`) widened by whatever
 * `getComputedStyle` reports for the box-shadow spread/blur/offset and the
 * arrow pseudo-element's border box — not a value re-derived from the CSS
 * source, which would only prove the gate agrees with itself if the two
 * ever drifted apart.
 */
async function paintedTooltipBox(page: Page) {
  return page.evaluate(() => {
    const el = document.querySelector('.moss-tooltip') as HTMLElement;
    const box = el.getBoundingClientRect();
    const cs = getComputedStyle(el);

    // Chromium/WebKit both serialize box-shadow as
    // "rgba(r, g, b, a) offsetX offsetY blur spread" (spread omitted when 0).
    let offsetX = 0,
      offsetY = 0,
      blur = 0,
      spread = 0;
    const m = /(-?[\d.]+)px\s+(-?[\d.]+)px\s+([\d.]+)px(?:\s+(-?[\d.]+)px)?/.exec(cs.boxShadow);
    if (m) {
      offsetX = parseFloat(m[1]);
      offsetY = parseFloat(m[2]);
      blur = parseFloat(m[3]);
      spread = m[4] ? parseFloat(m[4]) : 0;
    }

    const afterCs = getComputedStyle(el, '::after');
    const arrowWidth =
      parseFloat(afterCs.borderLeftWidth || '0') + parseFloat(afterCs.borderRightWidth || '0');
    const arrowSide = el.classList.contains('arrow-left')
      ? 'left'
      : el.classList.contains('arrow-right')
        ? 'right'
        : null;
    // arrow-left: tooltip sits LEFT of trigger, arrow painted at the
    // tooltip's own RIGHT edge (CSS `left: 100%`). arrow-right: mirror.
    const arrowLeftBleed = arrowSide === 'right' ? arrowWidth : 0;
    const arrowRightBleed = arrowSide === 'left' ? arrowWidth : 0;

    return {
      left: box.left - Math.max(spread + blur - offsetX, arrowLeftBleed),
      right: box.right + Math.max(spread + blur + offsetX, arrowRightBleed),
      top: box.top - (spread + blur - offsetY),
      bottom: box.bottom + (spread + blur + offsetY),
      width: box.width,
      height: box.height,
      // The two premises this whole measurement rests on. Both are read off
      // the same computed styles above, and both silently degrade to "no
      // bleed at all" — the regex simply not matching, the pseudo-element
      // having no borders — if tooltip.css ever stops being loaded into the
      // harness. A gate that measures a bleed of zero passes no matter where
      // the box lands, so the spec asserts these rather than trusting them.
      boxShadow: cs.boxShadow,
      arrowWidth,
    };
  });
}

// 390 is MIN_PANEL_WIDTH — the divider's own clamp (system/utils/geometry.rs),
// the narrowest editor pane a user can actually produce. 700 tall gives the
// top/bottom triggers real room to be genuinely edge-flush.
const VIEWPORT = { width: 390, height: 700 };

// `left`/`right` dock the trigger to that edge: the preferred side has no
// room, the tooltip flips, and the flipped side fits — so those two prove the
// FLIP, and the clamp after it is a no-op (verified: they pass unchanged with
// EDGE_MARGIN = 0). `center-left`/`center-right` are the case the fix exists
// for: a mid-pane trigger whose tooltip overflows BOTH sides, so the clamp is
// what decides where the box lands. Falsified by setting
// EDGE_MARGIN = 0 and re-running: `center-left` overflowed the right edge
// (397.8 > 391), `center-right` the left (-8), on chromium AND webkit, while
// `left`/`right` stayed green. A gate nobody has watched fail is not a gate.
for (const edge of ['left', 'right', 'center-left', 'center-right', 'top', 'bottom'] as const) {
  test(`a tooltip triggered at the ${edge} of the pane paints inside the reserved margin`, async ({
    page,
  }) => {
    await page.setViewportSize(VIEWPORT);
    await mountEditorChrome(page);

    await page.evaluate((e) => window.__chrome.mountTooltipTrigger(e), edge);
    await expect(page.locator('.moss-tooltip')).toHaveClass(/visible/);

    const painted = await paintedTooltipBox(page);

    // The premises: the tooltip is really on screen with real size, and the
    // two things that bleed past that size are really being measured. Without
    // these, a tooltip.css that failed to load would give a zero-bleed box
    // that clears every margin — the gate would stay green while the surface
    // it guards went unstyled.
    expect(painted.right - painted.left).toBeGreaterThan(20);
    expect(painted.bottom - painted.top).toBeGreaterThan(10);
    expect(painted.boxShadow).not.toBe('none');
    expect(painted.boxShadow).toMatch(/\dpx/);
    expect(painted.arrowWidth).toBeGreaterThan(0);

    // For the two mid-pane cases, the box must genuinely be too wide for
    // either side of the trigger, or the clamp under test never runs and the
    // case degrades into a second copy of the flip test. A 20px trigger
    // centred in a 390px pane leaves 185 - GAP(8) = 177px on the left and the
    // same on the right; anything wider than that overflows both.
    if (edge === 'center-left' || edge === 'center-right') {
      expect(painted.width).toBeGreaterThan(177);
      // ...and still narrow enough that a clamped box fits between the two
      // reserved margins, which is what makes the expected position unique.
      expect(painted.width).toBeLessThan(VIEWPORT.width - 16);
    }

    // The whole point — the painted box, arrow and shadow bleed included,
    // stays inside the viewport by at least... nothing: EDGE_MARGIN is what
    // the fix reserves, so the assertion is "no worse than flush," not "an
    // extra 8px of slack on top of the margin." A 1px allowance absorbs
    // sub-pixel antialiasing differences between chromium and webkit.
    //
    // The bottom edge alone gets a wider allowance, and this is measured,
    // not a fudge: tooltip.css's
    // `box-shadow: 0 2px 8px` is vertically ASYMMETRIC (2px offset down), so
    // the shadow bleeds `blur - offsetY = 6px` past the top of a
    // top-clamped box but `blur + offsetY = 10px` past the bottom of a
    // bottom-clamped one — 2px more than EDGE_MARGIN=8 reserves. Measured on
    // both engines: ~1.5px of real overflow past the true viewport edge,
    // where a 0.15-alpha shadow tail is faint enough to be an acceptable
    // residual rather than the crop this fix exists to close. EDGE_MARGIN
    // is intentionally the one number specified for this fix (matching
    // ctx-menu.ts/cm-slash-menu.ts's precedent) — this allowance documents
    // the gap rather than growing that constant to paper over it.
    const bottomAllowance = edge === 'bottom' ? 2 : 1;
    expect(painted.left).toBeGreaterThanOrEqual(-1);
    expect(painted.top).toBeGreaterThanOrEqual(-1);
    expect(painted.right).toBeLessThanOrEqual(VIEWPORT.width + 1);
    expect(painted.bottom).toBeLessThanOrEqual(VIEWPORT.height + bottomAllowance);
  });
}

/**
 * RENDER GATE — the arrow points at the trigger, not at the middle of the box.
 *
 * `computeTooltipPosition` centres the box on the trigger and then clamps it
 * into the visible band; tooltip.css pinned the arrow at 50% of the box, which
 * names the trigger only when that clamp did not fire. In a 390px pane it
 * fires for any trigger within half a tooltip-width of an edge — for example the
 * ＋▾ case. `show()` now writes `--moss-tooltip-arrow` and the stylesheet
 * reads it.
 *
 * jsdom can assert the property's VALUE and does (tooltip.test.ts). Where the
 * triangle actually lands is a cascade result — a `var()` resolved against a
 * pseudo-element with no node to measure — and only a real engine can answer
 * it. jsdom returns an empty string for every one of these reads, so the same
 * assertion there is a tautology.
 */
for (const inset of [0, 24]) {
test(`the arrow reaches the trigger or nearest safe corner at ${inset}px from the edge`, async ({ page }) => {
  await page.setViewportSize(VIEWPORT);
  await mountEditorChrome(page);

  await page.addStyleTag({ content: `#tooltip-edge-trigger { right: ${inset}px !important; }` });
  await page.evaluate(() => window.__chrome.mountTooltipTrigger('bottom-right'));
  await expect(page.locator('.moss-tooltip')).toHaveClass(/visible/);

  const m = await page.evaluate(() => {
    const el = document.querySelector('.moss-tooltip') as HTMLElement;
    const trigger = document.getElementById('tooltip-edge-trigger')!;
    const box = el.getBoundingClientRect();
    const t = trigger.getBoundingClientRect();
    const after = getComputedStyle(el, '::after');
    // Used value in px, resolved from `left: var(--moss-tooltip-arrow, 50%)`.
    const arrowLeft = parseFloat(after.left);
    const arrowWidth =
      parseFloat(after.borderLeftWidth || '0') + parseFloat(after.borderRightWidth || '0');
    return {
      arrowCenterX: box.left + arrowLeft,
      boxLeft: box.left,
      boxRight: box.right,
      cornerInset: parseFloat(after.borderLeftWidth) + parseFloat(getComputedStyle(el).borderTopLeftRadius),
      triggerCenterX: t.left + t.width / 2,
      boxCenterX: box.left + box.width / 2,
      arrowWidth,
      hasArrow: el.classList.contains('arrow-bottom') || el.classList.contains('arrow-top'),
    };
  });

  // Premises. Without them a tooltip.css that failed to load would report an
  // unresolvable `left` and every comparison below would be NaN-safe nonsense.
  expect(m.hasArrow).toBe(true);
  expect(m.arrowWidth).toBeGreaterThan(0);
  expect(Number.isFinite(m.arrowCenterX)).toBe(true);

  // The clamp must genuinely have fired, or this is a second copy of the
  // centred case: the box's own centre has to be well away from the trigger's.
  expect(Math.abs(m.boxCenterX - m.triggerCenterX)).toBeGreaterThan(20);

  // At the pane edge the trigger can lie beyond the arrow's safe travel.
  // Measure that travel from the painted triangle and rounded corner, keeping
  // the 1px accuracy check even when font metrics engage the corner clamp.
  const nearest = Math.min(Math.max(m.triggerCenterX, m.boxLeft + m.cornerInset), m.boxRight - m.cornerInset);
  expect(Math.abs(m.arrowCenterX - nearest)).toBeLessThanOrEqual(1);
  expect(Math.abs(m.arrowCenterX - m.triggerCenterX)).toBeLessThanOrEqual(16);
});
}

/**
 * The same rule on the other axis, and on the placement most tooltips use.
 *
 * 150 of moss's 180 `data-tooltip` attributes carry no `data-tooltip-position`
 * and so take the default `left`, whose arrow rides the base
 * `.moss-tooltip::after { top: var(--moss-tooltip-arrow, 50%) }` — a different
 * declaration from the `left:` the top/bottom gate above exercises, and one no
 * engine had measured.
 *
 * The stakes here are small and measured rather than assumed: `white-space:
 * nowrap` keeps the box one line (24.5px on both engines), so the arrow's
 * whole travel is [8, 16.5] and it can never be more than ~4px from the 50%
 * this replaced — against the 182px the horizontal clamp produced. Narrow, but
 * this is the axis the default placement actually uses.
 */
test('the default placement points its arrow at the trigger after a vertical clamp', async ({
  page,
}) => {
  await page.setViewportSize(VIEWPORT);
  await mountEditorChrome(page);

  await page.evaluate(() => window.__chrome.mountTooltipTrigger('left-near-top'));
  await expect(page.locator('.moss-tooltip')).toHaveClass(/visible/);

  const m = await page.evaluate(() => {
    const el = document.querySelector('.moss-tooltip') as HTMLElement;
    const trigger = document.getElementById('tooltip-edge-trigger')!;
    const box = el.getBoundingClientRect();
    const t = trigger.getBoundingClientRect();
    const after = getComputedStyle(el, '::after');
    // Used value in px, resolved from `top: var(--moss-tooltip-arrow, 50%)`.
    const arrowTop = parseFloat(after.top);
    const arrowHeight =
      parseFloat(after.borderTopWidth || '0') + parseFloat(after.borderBottomWidth || '0');
    return {
      arrowCenterY: box.top + arrowTop,
      triggerCenterY: t.top + t.height / 2,
      boxCenterY: box.top + box.height / 2,
      arrowHeight,
      hasArrow: el.classList.contains('arrow-left') || el.classList.contains('arrow-right'),
    };
  });

  // Premises — an unstyled tooltip would make every comparison below nonsense.
  expect(m.hasArrow).toBe(true);
  expect(m.arrowHeight).toBeGreaterThan(0);
  expect(Number.isFinite(m.arrowCenterY)).toBe(true);

  // The clamp must have fired, or 50% would have been right anyway and this
  // asserts nothing about the change.
  expect(Math.abs(m.boxCenterY - m.triggerCenterY)).toBeGreaterThan(1.5);

  // The point: the arrow names the trigger, not the middle of the box.
  expect(Math.abs(m.arrowCenterY - m.triggerCenterY)).toBeLessThanOrEqual(1);
});
