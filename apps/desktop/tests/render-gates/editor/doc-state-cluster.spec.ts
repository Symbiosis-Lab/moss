import { test, expect, type Page } from '../../support/browser-test';
import { mountEditorChrome } from './harness/mount';

/**
 * RENDER GATE — the bottom band holds two things and they do not touch.
 *
 * The insert-bar pill is centred on the editor pane; the doc-state cluster sits
 * at the pane's left edge in the same band. They are two items in one CSS grid,
 * and how the row divides between them is decided by track sizing — so "do they
 * overlap", "is the pill still centred", "which of them yields when the pane is
 * too narrow for both" are all questions only a layout engine can answer.
 *
 * The widths involved are glyph metrics (two icon buttons plus a variable-width
 * save badge) and therefore differ between engines, which is why every gate here
 * runs in both. jsdom reports 0 for every rect involved, implements no track
 * sizing at all, and can only assert that the elements exist. The subject is the
 * shipped DocStateCluster and the shipped insertBarExtension in a real
 * CodeMirror view.
 *
 * One number still crosses from CSS into JavaScript: the pill's width is set in
 * pixels so it can be TRANSITIONED between pages. That is what the ordering and
 * containment gates below are about — a pixel width computed against a row that
 * has since changed is exactly the kind of staleness the grid cannot correct.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts
 */

const band = (page: Page) =>
  page.evaluate(() => {
    const q = (s: string) => document.querySelector(s) as HTMLElement | null;
    const pill = q('.insert-bar-pill')!.getBoundingClientRect();
    const cl = q('.doc-state-cluster')?.getBoundingClientRect() ?? null;
    const pane = document.getElementById('moss-editor-cm')!.getBoundingClientRect();
    return {
      pillLeft: pill.left,
      pillRight: pill.right,
      pillWidth: pill.width,
      clusterRight: cl?.right ?? null,
      clusterWidth: cl?.width ?? null,
      clusterBottom: cl ? pane.bottom - cl.bottom : null,
      pillBottom: pane.bottom - pill.bottom,
      paneLeft: pane.left,
      paneRight: pane.right,
      // Centring is the invariant the reservation preserves; assert it directly
      // rather than inferring it from "no overlap", which a pill shoved right
      // would also satisfy.
      pillCentreOffset: (pill.left + pill.right) / 2 - (pane.left + pane.right) / 2,
    };
  });

/** The pill's width fit lands a frame after a layout change. */
async function settle(page: Page): Promise<void> {
  await page.waitForFunction(
    () =>
      new Promise<boolean>((done) => {
        const pill = document.querySelector('.insert-bar-pill') as HTMLElement;
        const a = pill.getBoundingClientRect().width;
        requestAnimationFrame(() =>
          requestAnimationFrame(() => done(pill.getBoundingClientRect().width === a && a > 0)),
        );
      }),
  );
}

// Two widths, not three: 1200 is roomy, 390 is MIN_PANEL_WIDTH — the divider's
// own clamp, the narrowest pane a user can produce and the only place the
// reservation actually BINDS. At 600 the insert page is 241px wide and fits
// either way, so that iteration cost a full mount in two engines to re-assert
// what 1200 already covers.
//
// The badge is populated deliberately: an empty save anchor measures the two
// buttons alone (~68px), and the widest cluster the app ever has is a failure
// badge — which is exactly the extra width that decides whether the pill still
// fits at 390.
for (const width of [1200, 390]) {
  test(`the cluster and the pill share the band without touching at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 800 });
    await mountEditorChrome(page);
    await settle(page);
    const before = await band(page);

    await page.evaluate(() => window.__chrome.mountCluster('Failed: disk full'));
    await settle(page);
    const after = await band(page);

    // The premise: the cluster is really there. How much of the badge it can
    // show is the pane's business — at 1200 all of it, at the 390px clamp none
    // of it, because the leftover after a whole toolbar is less than the two
    // buttons already take. `--band-cluster-min` is that floor, and asserting
    // anything above it here would be asserting the badge is allowed to starve
    // the toolbar, which is the trade this band exists to refuse.
    expect(after.clusterWidth).toBeGreaterThanOrEqual(72);
    if (width === 1200) expect(after.clusterWidth).toBeGreaterThan(110);
    // The pill got out of the way...
    expect(after.pillLeft).toBeGreaterThanOrEqual(after.clusterRight! - 0.5);
    if (width === 1200) {
      // ...without giving up the centring, which is what the symmetric
      // reservation buys. A one-sided reserve would show up here as an offset
      // of roughly half the cluster's width.
      expect(Math.abs(after.pillCentreOffset)).toBeLessThanOrEqual(1);
    } else {
      // At the 390px clamp centring is not available to be kept: reserving a
      // populated cluster at BOTH edges asks for more width than the pane has,
      // and the pill would be clamped into the negative leftover and deleted
      // (it is overflow: hidden). So it slides right of the cluster instead —
      // and the slide is bounded, which is the assertion that distinguishes a
      // deliberate fallback from a bar shoved off the pane.
      //
      // This branch is not a relaxed version of the one above. It was written
      // when the harness started building the badge markup that actually ships
      // (`.moss-inline-status__label`, which is what the truncation is scoped
      // to) instead of a bare text node: the narrower stand-in was the only
      // reason the centring assertion ever held here.
      expect(after.pillCentreOffset).toBeGreaterThan(0);
      expect(after.pillWidth).toBeGreaterThan(150);
    }
    // It paid for the room by narrowing, not by sliding off the pane.
    expect(after.pillWidth).toBeLessThanOrEqual(before.pillWidth + 0.5);
    expect(after.pillRight).toBeLessThanOrEqual(after.paneRight + 0.5);
    // Both sit on the same baseline: two occupants of one band, not two bands.
    expect(after.clusterBottom).toBeCloseTo(after.pillBottom, 0);
  });
}

test('a real backend error does not delete the insert bar', async ({ page }) => {
  // The badge's 24ch truncation, if scoped to the titlebar,
  // does not reach the cluster: the label grows to whatever the
  // backend said — and the cluster's width is reserved at BOTH edges, so ~250px
  // of error subtracted ~500px from a 390px pane. `avail` went negative, the
  // pill was clamped to 0, and `.insert-bar-pill` is `overflow: hidden`: the
  // entire toolbar vanished at the moment a save failed.
  //
  // The gate above could not see it. It used the string 'Failed: disk full' and
  // asserted only `after.pillWidth <= before.pillWidth + 0.5` — which a pill
  // clamped to zero satisfies more easily than a correctly narrowed one, and
  // `pillCentreOffset` and `pillRight` stay valid for a 0-width box. So the
  // length of the string was doing load-bearing work nobody had written down.
  await page.setViewportSize({ width: 390, height: 800 });
  await mountEditorChrome(page);
  await settle(page);

  await page.evaluate(() =>
    window.__chrome.mountCluster(
      'Failed: Permission denied (os error 13) while writing /Users/someone/Sites/a-fairly-long-project-name/content/posts/2026-08-19-a-long-post-slug.md',
    ),
  );
  await settle(page);
  const after = await band(page);

  // The badge is bounded wherever its anchor lands, so an unbounded error
  // cannot turn into an unbounded reserve.
  expect(after.clusterWidth!).toBeLessThan(390 / 2);
  // And the bar is still a bar. The fully-shed insert page is ~190px; the floor
  // keeps the pill at its shed content width rather than letting the reserve
  // clamp it away. Overlapping the cluster would be legible and obviously
  // wrong; this is the failure that reads as a missing feature.
  expect(after.pillWidth).toBeGreaterThan(150);
  expect(after.pillRight).toBeLessThanOrEqual(after.paneRight + 0.5);

  // At this width that is the whole of it: 358px of band minus a 241px toolbar
  // and two 8px gaps leaves 101px, and the two undo/redo buttons already take
  // 72 of it. So the badge has no room to say anything here, and the trade is
  // explicit rather than emergent — a failure message the user cannot read is
  // worth less than a formatting bar they cannot see is missing. Where the
  // badge DOES get room, it truncates; that is the test below.
  expect(after.clusterWidth!).toBeCloseTo(72, 0);
});

test('--band-cluster-min is what the buttons alone actually measure', async ({ page }) => {
  // The band's left track floors at this number and the insert bar subtracts it
  // to know what it may take, so it is a contract between a stylesheet and a
  // module — and it is a plain length, not the `2*28px + 2px + 12px` it stands
  // for, because a custom property is not computed and would reach the module
  // as an unparsed string. This is the drift protection that arithmetic would
  // have given: change a button's size or a gap and the two stop agreeing here.
  await page.setViewportSize({ width: 1200, height: 800 });
  await mountEditorChrome(page);
  await page.evaluate(() => window.__chrome.mountCluster()); // no badge
  await settle(page);

  const m = await page.evaluate(() => {
    const band = document.querySelector('.editor-band') as HTMLElement;
    const cl = document.querySelector('.doc-state-cluster') as HTMLElement;
    return {
      declared: parseFloat(getComputedStyle(band).getPropertyValue('--band-cluster-min')),
      measured: cl.getBoundingClientRect().width,
    };
  });
  expect(m.measured).toBeCloseTo(m.declared, 0);
});

test('a bounded error message truncates rather than being scissored', async ({ page }) => {
  // Bounding the cluster's width
  // does not by itself make an ellipsis appear: `.moss-inline-status` ships as
  // `inline-flex`, whose width floors at its own min-content — the 24ch label —
  // so under the cap the badge kept full width, hung ~104px past its anchor,
  // and the `overflow: hidden` that bounds the cluster cut it at a hard edge,
  // mid-glyph, with nothing to say text was missing. Reading the cluster's
  // width alone cannot see that: the width was honest the whole time.
  //
  // 700px, not the 390px clamp: the badge has to have SOME room for "does it
  // end in an ellipsis" to be a question at all. The band gives it the leftover
  // after the toolbar, which is nothing at 390 and ~130px here.
  await page.setViewportSize({ width: 700, height: 800 });
  await mountEditorChrome(page);
  await page.evaluate(() =>
    window.__chrome.mountCluster(
      'Failed: Permission denied (os error 13) while writing /Users/someone/Sites/a-fairly-long-project-name/content/posts/2026-08-19-a-long-post-slug.md',
    ),
  );
  await settle(page);

  const badge = await page.evaluate(() => {
    const label = document.querySelector('.moss-inline-status__label') as HTMLElement;
    const anchor = document.getElementById('moss-save-status') as HTMLElement;
    return {
      labelRight: label.getBoundingClientRect().right,
      anchorRight: anchor.getBoundingClientRect().right,
      overflowing: label.scrollWidth > label.clientWidth + 0.5,
      textOverflow: getComputedStyle(label).textOverflow,
    };
  });
  // There IS more text than room — otherwise the ellipsis proves nothing.
  expect(badge.overflowing).toBe(true);
  expect(badge.textOverflow).toBe('ellipsis');
  // …and the place it runs out is inside the box the user can see, which is
  // what puts the ellipsis where the truncation happens.
  expect(badge.labelRight).toBeLessThanOrEqual(badge.anchorRight + 0.5);
});

test('the band does not swallow clicks meant for the text under it', async ({ page }) => {
  // The band spans the pane and is ~36px tall over the document's last lines, so
  // without `pointer-events: none` it eats every click and drag there — the user
  // cannot place a caret or select text at the bottom of their document, and
  // nothing about that looks like a layout bug. Both slack regions are checked:
  // the empty right-hand counterweight track, and the gap left of the pill.
  await page.setViewportSize({ width: 1200, height: 800 });
  await mountEditorChrome(page);
  await page.evaluate(() => window.__chrome.mountCluster('Saved'));
  await settle(page);

  const hits = await page.evaluate(() => {
    const b = document.querySelector('.editor-band')!.getBoundingClientRect();
    const at = (x: number) => document.elementFromPoint(x, b.top + b.height / 2)?.className ?? '';
    return {
      // Right of the pill (the empty counterweight) and between cluster and pill.
      right: at(b.right - 20),
      middleLeft: at(
        (document.querySelector('.doc-state-cluster')!.getBoundingClientRect().right +
          document.querySelector('.insert-bar-pill')!.getBoundingClientRect().left) /
          2,
      ),
      // …and the occupants themselves DO take their clicks back.
      onCluster: at(document.querySelector('.doc-state-cluster')!.getBoundingClientRect().left + 4),
      onPill: at(document.querySelector('.insert-bar-pill')!.getBoundingClientRect().left + 4),
    };
  });

  expect(hits.right).not.toContain('editor-band');
  expect(hits.middleLeft).not.toContain('editor-band');
  expect(hits.onCluster).toContain('doc-state');
  expect(hits.onPill).toContain('insert-bar');
});

// The format page is the bar's only page, so the only thing a pill narrower
// than its content can do is squash and cut the row.
//
// The band below is where that happened. The shed's `fits` verdict was measured
// against the room a CENTRED pill would have, and crossing it withheld the
// slide: at 590px the pill was its full 241px, at 600px it was 193px, and it
// climbed back to 241 by 650 — so *widening* the pane by ten pixels took
// 48px off the toolbar while ~180px of room sat unused beside the cluster.
// Non-monotonic in the pane width, which is the shape of the bug and the reason
// a single width could never have caught it.
//
// The assertion is flatly that the pill is as wide as its content — at every
// width, with no `min(natural, room)` escape. That escape was the first version
// of this gate and it could not fail where it mattered: `room` is computed from
// the same quantities the source computes `avail` from, so wherever the content
// was being cut the expectation reduced to `avail >= avail`. The rule the bar
// actually holds to now is stronger and simpler — the CLUSTER yields, so the
// format page keeps its natural width down to the divider's own 390px clamp —
// and stating it that way is what makes the band below able to go red.
//
// Not "nothing overflows the pill", though: these are flex children with
// shrinkable icons, so they squash before they overflow and `overflow: hidden`
// never gets the chance to prove anything. Width is the observable.
for (const width of [390, 420, 460, 560, 590, 600, 610, 620, 640, 650]) {
  test(`the format bar is as wide as its content beside a failed save at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 800 });
    await mountEditorChrome(page);
    await page.evaluate(() => window.__chrome.mountCluster('Failed: disk full'));
    await settle(page);

    const m = await page.evaluate(() => {
      const pill = document.querySelector('.insert-bar-pill')!.getBoundingClientRect();
      const pg = document.querySelector('.insert-bar-page.active') as HTMLElement;
      const cl = document.querySelector('.doc-state-cluster')!.getBoundingClientRect();
      const pane = document.getElementById('moss-editor-cm')!.getBoundingClientRect();
      return {
        pillWidth: pill.width,
        // `.insert-bar-page` is inset 5px inside the pill at both ends.
        natural: pg.scrollWidth + 10,
        // What is left to the right of the cluster: its 8px gap plus the pill's
        // own 16px inset from the pane's right edge.
        room: pane.right - cl.right - 8 - 16,
        clusterWidth: cl.width,
        paneWidth: pane.width,
      };
    });

    expect(m.pillWidth).toBeGreaterThanOrEqual(m.natural - 0.5);
    // …and the room it needed came out of the cluster, not out of the pane's
    // right margin. Below ~466px a 40%-capped cluster is what starved it.
    expect(m.room).toBeGreaterThanOrEqual(m.natural - 0.5);
    if (m.paneWidth < 466) expect(m.clusterWidth).toBeLessThan(0.4 * m.paneWidth);
  });
}

test('narrowing the pane re-divides it, rather than the bar keeping a stale share', async ({
  page,
}) => {
  // The pill's width is a pixel value, so a pane that narrows after the fit ran
  // leaves it too wide — and too wide, inside `overflow: hidden`, means buttons
  // scissored off the end rather than a visibly cramped toolbar. The grid
  // re-divides the row on its own; this asserts that the one number JavaScript
  // still owns re-divides with it.
  //
  // Mounting wide and then narrowing is the whole point; mounting at 390
  // directly passes with no observer at all.
  await page.setViewportSize({ width: 1200, height: 800 });
  await mountEditorChrome(page);
  await page.evaluate(() => window.__chrome.mountCluster('Failed: disk full'));
  await settle(page);

  await page.setViewportSize({ width: 390, height: 800 });
  await settle(page);

  const m = await page.evaluate(() => {
    const pill = document.querySelector('.insert-bar-pill')!.getBoundingClientRect();
    const pg = document.querySelector('.insert-bar-page.active') as HTMLElement;
    return { pillWidth: pill.width, natural: pg.scrollWidth + 10 };
  });
  expect(m.pillWidth).toBeGreaterThanOrEqual(m.natural - 0.5);
});

test('the band gives the room back when the cluster goes away', async ({ page }) => {
  // The mirror of the ordering gates above: the cluster's arrival is not the
  // only edit to the row, and a pill that never heard about its departure would
  // simply stay narrow and off-centre forever, with nothing beside it.
  // 390, not a roomy pane: the floor only BINDS where the pill's natural
  // width exceeds what is left. At 600 the insert page is 241px wide and fits
  // either way, so the pill would not move and the test would pass against a
  // reserve that was never given back.
  await page.setViewportSize({ width: 390, height: 800 });
  await mountEditorChrome(page);
  await settle(page);
  const before = await band(page);

  expect(Math.abs(before.pillCentreOffset)).toBeLessThanOrEqual(1); // centred alone

  await page.evaluate(() => window.__chrome.mountCluster());
  await settle(page);
  const withCluster = await band(page);
  // The bar MOVED, which is what proves it heard about the cluster. It moves by
  // sliding rather than by narrowing here, and that ordering is deliberate: the
  // pill gives up centring before it gives up content, because a format page
  // narrowed past its natural width does not become a smaller toolbar — it
  // becomes the same toolbar with buttons scissored off the end by
  // `overflow: hidden`.
  expect(withCluster.pillCentreOffset).toBeGreaterThan(1);
  expect(withCluster.pillLeft).toBeGreaterThanOrEqual(withCluster.clusterRight! - 0.5);

  await page.evaluate(() => window.__chrome.unmountCluster());
  await settle(page);
  const after = await band(page);

  expect(after.clusterWidth).toBeNull();
  expect(after.pillWidth).toBeCloseTo(before.pillWidth, 0);
  // …and back to centred. A stale reserve would leave it parked to the right.
  expect(Math.abs(after.pillCentreOffset)).toBeLessThanOrEqual(1);
});


// The band lives inside the text column, not over the margin where hung marks
// and block rails are drawn. At 390px the column's inset is more than the row
// can spare (cluster + pill need ~329px), so the row keeps the 16px spine there
// and the pill stays whole.
for (const width of [1200, 700]) {
  test(`the band starts at the text column's edge and clears the margin at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 800 });
    await mountEditorChrome(page);
    await page.evaluate(() => window.__chrome.mountCluster());
    await settle(page);

    const m = await page.evaluate(() => {
      const line = document.querySelector('.cm-line') as HTMLElement;
      const lr = line.getBoundingClientRect();
      const textLeft = lr.left + parseFloat(getComputedStyle(line).paddingLeft);
      const textRight = lr.right - parseFloat(getComputedStyle(line).paddingRight);
      const cl = document.querySelector('.doc-state-cluster')!.getBoundingClientRect();
      const pill = document.querySelector('.insert-bar-pill')!.getBoundingClientRect();
      const pane = document.getElementById('moss-editor-cm')!.getBoundingClientRect();
      return { textLeft, textRight, cl: cl.left, pillRight: pill.right, pane: pane.left };
    });
    // The text column really is inset from the pane; otherwise this proves nothing.
    expect(m.textLeft - m.pane).toBeGreaterThan(30);
    // Left edge on the column's edge, so the margin column [pane, textLeft) is free.
    // 4px: the line's `100%` is the scroller less a classic scrollbar, the band's is the pane.
    expect(Math.abs(m.cl - m.textLeft)).toBeLessThanOrEqual(4);
    expect(m.pillRight).toBeLessThanOrEqual(m.textRight + 0.5);
  });
}

test('a pane too narrow for the inset keeps the spine and a whole pill', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await mountEditorChrome(page);
  await page.evaluate(() => window.__chrome.mountCluster());
  await settle(page);
  const m = await page.evaluate(() => {
    const cl = document.querySelector('.doc-state-cluster')!.getBoundingClientRect();
    const pill = document.querySelector('.insert-bar-pill') as HTMLElement;
    const page_ = document.querySelector('.insert-bar-page') as HTMLElement;
    const pane = document.getElementById('moss-editor-cm')!.getBoundingClientRect();
    const band = document.querySelector('.editor-band') as HTMLElement;
    return {
      clLeft: cl.left - pane.left,
      pillW: pill.getBoundingClientRect().width,
      pageW: page_.scrollWidth,
      rowMin: parseFloat(getComputedStyle(band).getPropertyValue('--band-row-min')),
      clW: cl.width,
    };
  });
  expect(m.clLeft).toBeGreaterThanOrEqual(16 - 0.5);
  // Nothing scissored: the pill is as wide as its buttons plus the page inset.
  expect(m.pillW).toBeGreaterThanOrEqual(m.pageW + 10 - 0.5);
  // --band-row-min is what the row actually needs.
  expect(m.rowMin).toBeCloseTo(m.clW + 16 + m.pageW + 10, 0);
});
