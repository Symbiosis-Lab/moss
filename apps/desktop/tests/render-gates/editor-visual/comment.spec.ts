import { test, expect } from '../../support/browser-test';
import { ARTICLE_URL } from '../mock-site';

// Boots the REAL CmEditor (full markdown + comment extension) and exposes
// window.__harness = { view, setContent }. Drives toolbar→comment create
// and the no-reflow gate.
const H = process.env.MOSS_HARNESS_URL ?? ARTICLE_URL;

// ── Test 1: create → render → edit → resolve ─────────────────────────────────
// Exercises the real toolbar→onComment wire end-to-end.
// Create path exercised: TOOLBAR (focus + text selection → insert bar format
// page → click on [data-fmt="comment"] → InsertBar.onClick → hooks.onComment →
// insertCommentAndEdit in cm-comment.ts).
//
// Gutter-render note: CM6 only paints gutter DOM elements after its layout measure
// phase, which requires either (a) a full initial render with the gutter already
// having width, or (b) a dispatch that includes `selection` + being the first
// thing on the document so CM6's scroll-into-view forces a measure pass.
// We therefore structure Test 1 as TWO phases:
//   Phase A – toolbar e2e: verify the doc gets `{==…==}{>><<}` via toolbar click.
//   Phase B – render assertions: verify highlight, collapsed markup, gutter glyph
//     by inserting a fresh comment at position 0 in a single dispatch with an
//     anchor inside the span (which triggers CM6's measure pass and gutter render).
test('create → render → edit → resolve a span comment', async ({ page }) => {
  await page.goto(H);
  await page.waitForFunction(() => Boolean((window as any).__harness));
  // Allow CM6 to fully initialize with the real file content.
  await page.waitForTimeout(800);

  // ── Phase A: toolbar e2e ────────────────────────────────────
  // Prepend plain text, select a word with a pointer event, click the toolbar
  // comment button via synthetic mousedown. This verifies the wire end-to-end.
  await page.evaluate(() => {
    const v = (window as any).__harness.view;
    v.focus();
    v.dispatch({ changes: { from: 0, to: 0, insert: 'the quick brown fox\n\n' } });
  });
  await page.waitForTimeout(60);

  // Select "quick" (positions 4–9). The persistent insert bar shows its
  // format page for any in-text caret or selection while the editor has focus.
  await page.evaluate(() => {
    const v = (window as any).__harness.view;
    v.dispatch({ selection: { anchor: 4, head: 9 }, userEvent: 'select.pointer' });
  });
  await page.waitForSelector('.insert-bar.visible .insert-bar-page.active', { timeout: 2000 });

  // Trigger the comment button via synthetic click (the bar wires click on
  // its root; synthetic events avoid fixed-position hit-testing flakes).
  await page.evaluate(() => {
    const btn = document.querySelector('.insert-bar button[data-fmt="comment"]') as HTMLElement | null;
    if (!btn) throw new Error('.insert-bar button[data-fmt="comment"] not found');
    btn.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
  });
  await page.waitForTimeout(60);

  // Phase A assertion: doc now contains the CriticMarkup span created by
  // insertCommentAndEdit.
  const docPhaseA = await page.evaluate(() =>
    (window as any).__harness.view.state.doc.toString(),
  );
  expect(docPhaseA).toContain('{==quick==}{>>');

  // ── Phase B: render assertions (fresh insert at pos 0) ──────────────────────
  // CM6 only renders gutter DOM elements after a layout measure pass triggered
  // by a selection-with-scroll. We verify rendering by inserting a known comment
  // at position 0 in a SINGLE dispatch that includes an anchor inside the span;
  // this guarantees CM6's scroll-into-view forces the gutter measure cycle.
  //
  // This is NOT a retest of the toolbar path — it tests the RENDERING behavior
  // (decorations, gutter) after a comment exists in the document.
  //
  // Capture the plain-prose content BEFORE injecting the comment markup so that
  // after resolve we can assert byte-identical restoration (resolve = unwrap span,
  // drop note, keep text).
  const PHASE_B_PLAIN = 'quick\nthe rest of the document\n';
  await page.evaluate(() => {
    const v = (window as any).__harness.view;
    // Replace the whole doc with a known span-comment doc and cursor inside the note.
    const insert = '{==quick==}{>><<}\nthe rest of the document\n';
    v.dispatch({
      changes: { from: 0, to: v.state.doc.length, insert },
      // Cursor inside {>>…<<} — this makes CM6 scroll-to-view, which forces
      // the gutter measure pass that renders the DOM element.
      selection: { anchor: '{==quick==}{>>'.length },
    });
  });
  await page.waitForTimeout(150);

  // Highlight decoration renders over "quick"; the markup stays on screen (faint).
  await page.waitForSelector('.cm-criticmarkup-highlight', { timeout: 2000 });
  expect(await page.locator('.cm-criticmarkup-highlight').first().textContent()).toBe('quick');
  const lineText = await page.locator('.cm-line').first().textContent();
  expect(lineText).toContain('{==quick==}{>>'); // nothing is hidden: the markup is styled text

  // Gutter glyph appears (CM6 gutter renders after measure pass).
  await page.waitForSelector('.cm-comment-gutter', { timeout: 2000 });
  expect(await page.locator('.cm-comment-gutter').count()).toBeGreaterThan(0);

  await page.screenshot({ path: 'target/test-tmp/comment-created.png' });

  // ── Edit the note via popover ─────────────────────────────────────────────
  // Click the gutter glyph to open the popover (the dispatch above does not
  // fire openCommentPopover — we open it here via the gutter click path).
  await page.locator('.cm-comment-gutter').first().click({ button: 'left' });
  await page.locator('.cm-comment-note').waitFor({ timeout: 2000 });
  await page.locator('.cm-comment-note').fill('revisit this');
  // Commit via Escape — closes popover and writes the note back to the doc.
  await page.keyboard.press('Escape');
  await page.waitForTimeout(60);

  const docAfterEdit = await page.evaluate(() =>
    (window as any).__harness.view.state.doc.toString(),
  );
  expect(docAfterEdit).toContain('{==quick==}{>>revisit this<<}');

  await page.screenshot({ path: 'target/test-tmp/comment-edited.png' });

  // ── Resolve via popover Resolve button ────────────────────────────────────
  // Re-open the popover by clicking the gutter glyph (mousedown handler in
  // commentGutter's domEventHandlers fires openCommentPopover).
  await page.locator('.cm-comment-gutter').first().click({ button: 'left' });
  await page.locator('.cm-comment-note').waitFor({ timeout: 2000 });

  const resolveBtn = page.locator('.cm-comment-popover button');
  await resolveBtn.click();
  await page.waitForTimeout(60);

  // Resolve = CriticMarkup "accept": span text is kept, ALL markup removed.
  // Assert byte-identical restoration: the doc must equal the plain-prose string
  // that existed before the comment markup was injected (PHASE_B_PLAIN). This is
  // stronger than toContain('quick') (which is vacuous inside {==quick==}) and
  // stronger than individual not.toContain checks (which allow stray chars).
  const docAfterResolve = await page.evaluate(() =>
    (window as any).__harness.view.state.doc.toString(),
  );
  expect(docAfterResolve).toBe(PHASE_B_PLAIN);

  await page.screenshot({ path: 'target/test-tmp/comment-resolved.png' });
});

// ── Test 2: no-reflow gate ────────────────────────────────────────────────────
// Moving the cursor onto a line that contains a comment must NOT change
// scrollDOM.scrollHeight — collapsed markup (Decoration.replace) must never
// expose raw chars on cursor entry and thereby push lines down.
test('no-reflow: typing near a comment does not change scrollHeight', async ({ page }) => {
  await page.goto(H);
  await page.waitForFunction(() => Boolean((window as any).__harness));

  await page.evaluate(() => {
    const lines = ['# T', ''];
    for (let i = 0; i < 20; i++) lines.push(`Filler ${i} with words to fill space.`);
    lines.push('a {==brown fox==}{>>revisit this phrasing, maybe leaps<<} z');
    for (let i = 0; i < 20; i++) lines.push(`Trailing ${i} with words to fill space.`);
    (window as any).__harness.setContent(lines.join('\n') + '\n');
  });
  await page.waitForTimeout(80);

  const h = () =>
    page.evaluate(
      () => Math.round(((window as any).__harness.view.scrollDOM as HTMLElement).scrollHeight),
    );

  // Place cursor far from the comment (near end of doc).
  await page.evaluate(() => {
    const v = (window as any).__harness.view;
    v.dispatch({ selection: { anchor: v.state.doc.length - 1 } });
  });
  await page.waitForTimeout(40);
  const before = await h();

  // Move cursor onto the commented span.
  await page.evaluate(() => {
    const v = (window as any).__harness.view;
    const pos = v.state.doc.toString().indexOf('brown fox');
    v.dispatch({ selection: { anchor: pos } });
  });
  await page.waitForTimeout(40);
  const after = await h();

  // Collapsed markup must never reflow: scrollHeight must be unchanged.
  expect(after).toBe(before);
});
