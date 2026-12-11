import { test, expect } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// Regression gate for the "huge blank gap above the editor content" bug.
//
// Root cause: the pinned article-heading is stacked above the body by forcing
// `.cm-scroller` to `flex-direction: column`. CM6's comment gutter
// (cm-comment.ts) is a flex child of the scroller; under the column override
// its intrinsic main-axis size is the WHOLE document height, so it stacks as a
// full-height empty block between the heading and the text — a screenful of
// blank above the body, with comment glyphs displaced ~1000px above their
// lines. Fix: collapse the gutter's column height to 0 (editor.css
// `.cm-gutters` rule) so it adds no vertical offset while its glyphs still
// paint on their source lines.
//
// These assertions FAIL on the pre-fix develop (offsetTop ≈ scrollerHeight,
// glyph ~1000px off its line) and PASS once the gutter is collapsed. Computed
// geometry only — string/jsdom CSS tests are blind to flex stacking.

test('heading-visible: content starts just below the heading, gutter does not stack a tall block', async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  await page.waitForTimeout(400);

  const m = await page.evaluate(() => {
    const q = (s: string) => document.querySelector(s) as HTMLElement | null;
    const scroller = q('.cm-scroller')!;
    const content = q('.cm-content')!;
    const gutters = q('.cm-gutters');
    const heading = q('#editor-heading')!;
    return {
      headingVisible: heading.getAttribute('data-empty') !== 'true',
      headingInsideScroller: scroller.contains(heading), // scroll-with-content invariant
      contentOffsetTop: content.offsetTop,
      gutterHeight: gutters ? Math.round(gutters.getBoundingClientRect().height) : 0,
      scrollerHeight: Math.round(scroller.getBoundingClientRect().height),
    };
  });

  expect(m.headingVisible).toBe(true);
  // The heading MUST remain inside the scroller (CM6 scroll model depends on it).
  expect(m.headingInsideScroller).toBe(true);
  // Content begins right below the heading (~heading height + padding), NOT a
  // screenful down. Pre-fix this was ≈ scrollerHeight (~1000px).
  expect(m.contentOffsetTop).toBeLessThan(200);
  // The gutter must not stack as a full-height block. It is collapsed to
  // `height: 0`, so it should measure ~0 (subpixel slack only) — NOT merely
  // "less than a screenful". Pre-fix this was ≈ scrollerHeight.
  expect(m.gutterHeight).toBeLessThan(5);
  expect(m.contentOffsetTop).toBeLessThan(m.scrollerHeight / 2);
});

test('heading-hidden (index page): the body starts directly under the chip bar', async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  await page.waitForTimeout(300);

  const m = await page.evaluate(async () => {
    // Index/home pages hide the heading (compute_heading_state → visible:false).
    const heading = document.querySelector('#editor-heading') as HTMLElement;
    heading.setAttribute('data-empty', 'true');
    (window as any).__harness.setContent('# Welcome\n\nThis is the home page body.\n');
    await new Promise((r) => setTimeout(r, 120));
    const content = document.querySelector('.cm-content') as HTMLElement;
    const chipBar = document.querySelector('#chip-bar') as HTMLElement | null;
    const gutters = document.querySelector('.cm-gutters');
    const scroller = document.querySelector('.cm-scroller')!;
    return {
      contentTop: Math.round(content.getBoundingClientRect().top),
      chipBarBottom: chipBar ? Math.round(chipBar.getBoundingClientRect().bottom) : Math.round(scroller.getBoundingClientRect().top),
      gutterHeight: gutters ? Math.round(gutters.getBoundingClientRect().height) : 0,
      scrollerHeight: Math.round(scroller.getBoundingClientRect().height),
    };
  });

  // With no heading, the chip bar is the only thing above the body — it is
  // document content inside the scroller, so the body begins directly under it
  // and nothing else stacks in between. Pre-fix the gutter added a screenful.
  expect(m.gutterHeight).toBeLessThan(5);
  expect(m.contentTop - m.chipBarBottom).toBeLessThan(10);
  expect(m.contentTop).toBeLessThan(m.scrollerHeight / 2);
});

test('comment glyph aligns with its source line (not displaced by the gutter block)', async ({ page }) => {
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  await page.waitForTimeout(400);

  // Insert a span comment at pos 0 with the cursor inside the note — this forces
  // CM6's scroll-into-view measure pass that renders the gutter glyph (same
  // technique as comment.spec.ts Phase B).
  await page.evaluate(() => {
    const v = (window as any).__harness.view;
    v.focus();
    v.dispatch({
      changes: { from: 0, to: v.state.doc.length, insert: '{==quick==}{>><<}\nthe rest of the document\n' },
      selection: { anchor: '{==quick==}{>>'.length },
    });
  });
  await page.waitForSelector('.cm-comment-gutter', { timeout: 2000 });
  await page.waitForTimeout(120);

  const delta = await page.evaluate(() => {
    const glyph = document.querySelector('.cm-comment-gutter') as HTMLElement;
    const firstLine = document.querySelector('.cm-content .cm-line') as HTMLElement; // the commented span lives on line 1
    return Math.round(glyph.getBoundingClientRect().top - firstLine.getBoundingClientRect().top);
  });

  // Glyph sits on its line (a few px of vertical centering). Pre-fix it was
  // ~-1000px (the gutter block floated near the scroller top while the line
  // was pushed a screenful down).
  expect(Math.abs(delta)).toBeLessThan(40);
});

test('comment glyph stays CLICKABLE after the gutter is collapsed (z-index + overflow)', async ({ page }) => {
  // Collapsing the gutter to height:0 makes `.cm-content` share its vertical
  // band; without the `z-index: 1` lift + `.cm-gutter { overflow: visible }`
  // un-clip, the content line would intercept the pointer and the glyph click
  // (→ open-comment-popover) would be silently dead. Assert it still fires.
  await page.goto(ARTICLE_URL);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  await page.waitForTimeout(400);

  await page.evaluate(() => {
    const v = (window as any).__harness.view;
    v.focus();
    v.dispatch({
      changes: { from: 0, to: v.state.doc.length, insert: '{==quick==}{>><<}\nthe rest of the document\n' },
      selection: { anchor: '{==quick==}{>>'.length },
    });
  });
  await page.waitForSelector('.cm-comment-gutter', { timeout: 2000 });

  // A real click on the glyph must open the comment popover.
  await page.locator('.cm-comment-gutter').first().click({ button: 'left' });
  await page.locator('.cm-comment-note').waitFor({ timeout: 2000 });
  expect(await page.locator('.cm-comment-note').count()).toBeGreaterThan(0);
});
