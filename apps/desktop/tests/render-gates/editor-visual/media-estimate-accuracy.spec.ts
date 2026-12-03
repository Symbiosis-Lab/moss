import { test, expect } from '@playwright/test';
import { ARTICLE_URL } from '../mock-site';

// ── estimatedHeight must match the height the widget really renders ──────────
//
// CM6 lays out off-viewport blocks from `WidgetType.estimatedHeight` and swaps
// in the measured height when the block scrolls in. Every pixel of divergence
// is a scroll jump: the document height changes under the user with no input —
// the "CM6 layout shifted with no user action" churn.
//
// Covered widget: MediaEmbedBlockWidget (audio renders 62px, video and cards differ;
// a flat estimate adds phantom height per embed). Tables are styled source now,
// not a block widget, so they carry no estimate.
//
// Sibling gate: widget-height-drift.spec.ts, which covers the complementary
// failure — rendered heights the height map records wrongly.
//
// HOW THIS MEASURES, and why not by reading widgets: a whole-range block
// replace exposes a `BlockType` enum in `viewportLineBlocks`, not a widget
// instance, so there is no widget to ask in general. Instead this drives the
// invariant end to end — take a block deep below the fold, read the height CM6
// assigned it from the estimate, scroll the whole document so every block gets
// measured, and read it again. Those two numbers are exactly what the estimate
// promised and what the DOM delivered, for any widget, with no attribution
// step that could pair a row with the wrong widget.

const HARNESS = process.env.MOSS_HARNESS_URL ?? ARTICLE_URL;

/** Repeats per document — enough to put the probe far below the fold, and to
 *  make a small per-instance error visible in the aggregate. */
const N = 30;

// Every block shape whose height this module estimates. A table is no longer
// one of them — it is styled source (faint pipes), not a block widget — so it carries no entry here.
//
// NOT covered: the block image. Its estimate is driven by intrinsic dimensions
// the harness cannot supply — a `moss-source://` image never loads here, so the
// element falls back to alt-text sizing and "measured" would be meaningless.
// The image path is exercised by image-source-render.spec.ts instead.
const SHAPES: Record<string, string> = {
  audio: '![[audio/track.mp3]]',
  video: '![[video/clip.mp4]]',
  card: '![[docs/paper.pdf]]',
};

// Tight on purpose. An earlier draft allowed 16px and therefore could NOT see
// the regression this module exists to prevent — dropping a root's own 8px
// padding from a shape passed cleanly.
const PER_BLOCK_TOLERANCE = 2;
/** Aggregate budget: the whole document may not shift more than this per
 *  instance. 8px/instance (a dropped root padding) must fail here. */
const PER_INSTANCE_DRIFT = 1;

for (const [shape, unit] of Object.entries(SHAPES)) {
  test(`${shape}: estimated height matches the height it renders`, async ({ page }) => {
    // A FRESH page per shape on purpose: the chrome-height sampler calibrates
    // itself from live layout, so a previous document would pre-warm it and
    // hide exactly the first-sight error this is checking.
    await page.goto(HARNESS);
    await page.waitForFunction(() => Boolean((window as { __harness?: unknown }).__harness));

    const doc = Array.from({ length: N }, (_, i) => `paragraph ${i}\n\n${unit}`).join('\n\n') + '\n';
    await page.evaluate(
      (d) => (window as { __harness?: { setContent: (t: string) => void } }).__harness!.setContent(d),
      doc,
    );
    await page.waitForTimeout(500);

    const r = await page.evaluate(async () => {
      const view = (window as { __harness?: { view: any } }).__harness!.view;
      // A block deep below the fold — never rendered, so its height is purely
      // what estimatedHeight promised.
      const probe = view.state.doc.length - 5;
      const estimated = view.lineBlockAt(probe).height;
      const docBefore = view.contentHeight;

      const scroller = view.scrollDOM;
      for (let y = 0; y <= scroller.scrollHeight; y += 300) {
        scroller.scrollTop = y;
        await new Promise((res) => requestAnimationFrame(() => requestAnimationFrame(res)));
      }
      await new Promise((res) => setTimeout(res, 150));

      return {
        estimated,
        measured: view.lineBlockAt(probe).height,
        docBefore,
        docAfter: view.contentHeight,
        rendered: (view.contentDOM.querySelector('.cm-lp-image-row') as HTMLElement)
          ?.offsetHeight,
      };
    });

    console.log(
      `${shape}: estimated ${r.estimated.toFixed(2)} vs measured ${r.measured.toFixed(2)} `
      + `(row renders ${r.rendered}px) · document ${r.docBefore.toFixed(2)} → ${r.docAfter.toFixed(2)}`,
    );

    // Guard the fixture: if the shape stopped rendering, "measured" would be a
    // bare line height and the comparison would pass vacuously.
    expect(r.rendered, `${shape} rendered a block row`).toBeGreaterThan(40);

    expect(
      Math.abs(r.estimated - r.measured),
      `${shape}: estimated ${r.estimated.toFixed(2)}px for an off-screen block that renders `
      + `${r.measured.toFixed(2)}px`,
    ).toBeLessThanOrEqual(PER_BLOCK_TOLERANCE);

    // The user-visible form of the same defect: scrolling must not move the
    // document out from under you.
    expect(
      Math.abs(r.docAfter - r.docBefore),
      `${shape}: scrolling ${N} blocks into view shifted the document by `
      + `${(r.docAfter - r.docBefore).toFixed(2)}px`,
    ).toBeLessThanOrEqual(N * PER_INSTANCE_DRIFT);
  });
}

// ── One constant, two card kinds ────────────────────────────────────────────
//
// `mediaCardHeight` (block-row-height.ts) is ONE module-level constant,
// calibrated from the FIRST `.cm-media-embed-card` on screen — whatever kind it
// happens to be. So a folder card even a few pixels taller than a pdf card
// mis-estimates every off-viewport card in a document containing both, which is
// exactly the scroll-jump class this module exists to prevent.
//
// The SHAPES loop above cannot see this: it opens a fresh page per shape and
// repeats one shape, so the sampler calibrates from the same card it then
// estimates — self-consistent even if the two kinds disagreed. This needs a
// MIXED document, and it asserts the invariant directly as well.
test('folder and pdf cards render the same height (mediaCardHeight is one constant)', async ({ page }) => {
  await page.goto(HARNESS);
  await page.waitForFunction(() => Boolean((window as { __harness?: unknown }).__harness));

  const doc = Array.from(
    { length: 12 },
    (_, i) => `paragraph ${i}\n\n![[docs/paper.pdf]]\n\n![[notes/|style:grid,sort:weight]]`,
  ).join('\n\n') + '\n';
  await page.evaluate(
    (d) => (window as { __harness?: { setContent: (t: string) => void } }).__harness!.setContent(d),
    doc,
  );
  await page.waitForTimeout(500);

  const r = await page.evaluate(async () => {
    const view = (window as { __harness?: { view: any } }).__harness!.view;
    const probe = view.state.doc.length - 5;
    const estimated = view.lineBlockAt(probe).height;

    const scroller = view.scrollDOM;
    for (let y = 0; y <= scroller.scrollHeight; y += 300) {
      scroller.scrollTop = y;
      await new Promise((res) => requestAnimationFrame(() => requestAnimationFrame(res)));
    }
    await new Promise((res) => setTimeout(res, 150));

    const cards = [...view.contentDOM.querySelectorAll('.cm-media-embed-card')] as HTMLElement[];
    const folder = cards.find((c) => c.classList.contains('cm-media-embed-card--folder'));
    const pdf = cards.find((c) => !c.classList.contains('cm-media-embed-card--folder'));
    return {
      estimated,
      measured: view.lineBlockAt(probe).height,
      folderH: folder?.offsetHeight ?? 0,
      pdfH: pdf?.offsetHeight ?? 0,
      folderChips: folder?.querySelectorAll('.cm-media-embed-chip').length ?? 0,
    };
  });

  // Guard the fixture: both kinds must actually be on the page, and the folder
  // card must be carrying the meta group whose height this is about.
  expect(r.pdfH, 'a pdf card rendered').toBeGreaterThan(40);
  expect(r.folderH, 'a folder card rendered').toBeGreaterThan(40);
  expect(r.folderChips, 'the folder card rendered its chips').toBe(2);

  // The invariant, stated as itself.
  expect(r.folderH, `folder card ${r.folderH}px vs pdf card ${r.pdfH}px`).toBe(r.pdfH);

  // …and the sampler is not being fooled in a document containing both.
  expect(
    Math.abs(r.estimated - r.measured),
    `mixed document: estimated ${r.estimated.toFixed(2)}px for an off-screen block that `
    + `renders ${r.measured.toFixed(2)}px`,
  ).toBeLessThanOrEqual(PER_BLOCK_TOLERANCE);
});

// What this gate CANNOT cover, stated so a future reader does not mistake the
// green video row for coverage: the harness `src` is a moss-source:// URL the
// browser cannot load, so metadata never arrives and the video stays pinned at
// its 300x150 default box. In production metadata DOES arrive and the player
// takes its real aspect ratio — a 9:16 clip at a 300px player renders 541px.
// MediaEmbedBlockWidget feeds that ratio back via `recordVideoAspect` so every
// later layout is exact, but the FIRST layout of a never-seen video is still
// the 150px default. Closing that needs backend video-dimension probing;
// exercising it needs a real playable clip, which this harness has
// no way to serve. The unit tests in block-row-height.test.ts cover the
// ratio-known arithmetic.
