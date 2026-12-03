import { test, expect } from '@playwright/test';
import { ARTICLE_URL } from '../mock-site';

// ── An embed card's cursor must not promise a click it does not handle ───────
//
// `.cm-media-embed-card` carried an unconditional `cursor: pointer` while
// `MediaEmbedBlockWidget` registered no click handler at all, so a folder-embed
// card showed a hand and did nothing: the click fell through to CM6 and placed
// the caret, which is the REVEAL gesture (the raw `![[ … ]]` appears above the
// card — see the reveal contract atop cm-live-preview.ts).
//
// moss's rule is "the cursor is the
// affordance" — and the editor's single owner of a followable cursor is
// `.cm-editor.cm-meta-held .cm-link-clickable` (editor.css), i.e. a pointer
// appears only while Cmd/Ctrl is held over something that actually resolves.
//
// This has to be a render gate: `cursor` is a computed style, jsdom implements
// no cascade, and the emitted-text tests can only prove which classes moss
// writes — not what the engine paints for them. The sibling gate for the same
// class of question is edge-restore.spec.ts, which asserts the opposite
// direction (a resting `cursor: pointer` IS the affordance for a collapsed
// pane's edge strip).
const HARNESS = process.env.MOSS_HARNESS_URL ?? ARTICLE_URL;

test('a card shows no pointer at rest, and one only where following works', async ({ page }) => {
  await page.goto(HARNESS);
  await page.waitForFunction(() => Boolean((window as { __harness?: unknown }).__harness));

  // Three cards: a folder that resolves to an index source, a folder whose
  // index the build synthesizes (nothing to open), and a pdf.
  await page.evaluate(
    (d) => (window as { __harness?: { setContent: (t: string) => void } }).__harness!.setContent(d),
    'intro\n\n![[notes/|style:grid,sort:weight]]\n\n![[unindexed/]]\n\n![[docs/paper.pdf]]\n',
  );

  const cards = page.locator('.cm-media-embed-card');
  await expect(cards).toHaveCount(3);
  const followable = cards.nth(0);
  const unfollowable = cards.nth(1);
  const pdf = cards.nth(2);

  // Guard the fixture: a card that rendered no detail would satisfy the cursor
  // assertions for the wrong reason.
  await expect(followable.locator('.cm-media-embed-chip')).toHaveCount(2);
  await expect(followable).toHaveClass(/cm-link-clickable/);
  await expect(unfollowable).not.toHaveClass(/cm-link-clickable/);

  // At rest NOTHING claims to be clickable, followable or not. The card
  // inherits the I-beam from `.cm-content`'s `cursor: text` (editor.css), which
  // is the sibling `.cm-lp-image-block` behaviour: a plain click belongs to the
  // caret, and the caret is what reveals the raw `![[ … ]]` above the card.
  for (const c of [followable, unfollowable, pdf]) {
    await expect(c).toHaveCSS('cursor', 'text');
  }

  // Holding the follow modifier turns the hand on — but only over a card that
  // has somewhere to go. `cm-meta-held` is toggled by a CM6 keydown handler on
  // the editor's own contentDOM (cm-link-nav.ts), so the view must be focused
  // first; without the click below the class never lands and everything after
  // it would pass while proving nothing. The positive assertion keeps it that
  // way.
  await page.locator('.cm-content').click({ position: { x: 5, y: 5 } });
  // Meta, not Control: `isChordKey` (cm-link-nav.ts) rejects Control on macOS,
  // where it is the secondary click — so a Control-armed gate would fail on a
  // Mac developer's box while passing in Linux CI. Meta arms the chord on both.
  await page.keyboard.down('Meta');
  await expect(page.locator('.cm-editor.cm-meta-held')).toHaveCount(1);
  await expect(followable).toHaveCSS('cursor', 'pointer');
  await expect(pdf).toHaveCSS('cursor', 'pointer');
  await expect(unfollowable).toHaveCSS('cursor', 'text');
  await page.keyboard.up('Meta');

  // …and it goes away again.
  await expect(followable).toHaveCSS('cursor', 'text');
});

test('right-click on a followable card opens the moss menu, not the native one', async ({ page }) => {
  await page.goto(HARNESS);
  await page.waitForFunction(() => Boolean((window as { __harness?: unknown }).__harness));
  await page.evaluate(
    (d) => (window as { __harness?: { setContent: (t: string) => void } }).__harness!.setContent(d),
    'intro\n\n![[notes/|style:grid]]\n\n![[unindexed/]]\n',
  );

  // The visible control the chord shadows. The card is `contenteditable=false`
  // (CM6 sets it on the block-widget row), so the exception
  // that keeps the NATIVE menu for text you can type into does not apply — this
  // is chrome, and "every surface owns its right-click" does.
  const followable = page.locator('.cm-media-embed-card').nth(0);
  await followable.click({ button: 'right' });

  const menu = page.locator('.ctx-menu');
  await expect(menu).toBeVisible();
  await expect(menu).toHaveAttribute('role', 'menu');
  await expect(menu.locator('.ctx-item')).toHaveCount(1);
  // The item states the accelerator it shadows, so the chord is discoverable
  // rather than folklore.
  await expect(menu.locator('.ctx-kbd')).toHaveCount(1);

  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);

  // A card with nothing to open offers no menu — the affordance and the
  // capability are one fact, checked here from the pointable side.
  await page.locator('.cm-media-embed-card').nth(1).click({ button: 'right' });
  await expect(page.locator('.ctx-menu')).toHaveCount(0);
});

// The other half of the same audit: the card must still show the ONE
// interaction it does have. A resizable card appends the drag handle to itself,
// so the `.cm-lp-image-block:hover` / `.cm-media-embed-player:hover` reveal
// rules never reached it and the handle sat at opacity 0 forever — a real
// affordance that was invisible, which is the same defect as an unreal one that
// was visible, pointing the other way. Only an engine can answer it: opacity
// comes from a hover-dependent cascade jsdom does not implement.
test('a resizable card reveals its resize handle on hover', async ({ page }) => {
  await page.goto(HARNESS);
  await page.waitForFunction(() => Boolean((window as { __harness?: unknown }).__harness));
  await page.evaluate(
    (d) => (window as { __harness?: { setContent: (t: string) => void } }).__harness!.setContent(d),
    'intro\n\n![[docs/paper.pdf]]\n\n![[notes/|style:grid,sort:weight]]\n',
  );

  const pdf = page.locator('.cm-media-embed-card:not(.cm-media-embed-card--folder)');
  const handle = pdf.locator('.cm-lp-image-handle');
  await expect(handle).toHaveCount(1);
  await expect(handle).toHaveCSS('opacity', '0');

  await pdf.hover();
  await expect(handle).toHaveCSS('opacity', '1');

  // Revealed is not the same as perceivable: the base handle is white with a
  // dark halo, which carries its own contrast over a photo but measured 1.2:1
  // on a flat light-theme card. Assert it takes the same ink as the kind label
  // on the SAME card — one background, one legibility question, and a
  // relational check that stays true if either token is retuned.
  const labelColor = await pdf
    .locator('.cm-media-embed-label')
    .evaluate((el) => getComputedStyle(el).color);
  await expect(handle).toHaveCSS('color', labelColor);

  // Pressing it still flashes the accent. The card's ink rule and the handle's
  // `:active` rule weigh the same, and the card's is declared later, so an
  // unqualified card rule silently takes the press feedback away — on cards
  // only, which is exactly where nobody would look for it.
  const accent = await pdf.evaluate((el) =>
    getComputedStyle(el).getPropertyValue('--moss-color-accent').trim(),
  );
  const box = (await handle.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  try {
    const pressed = await handle.evaluate((el) => getComputedStyle(el).color);
    expect(pressed).not.toBe(labelColor);
    // Resolve the token through the engine rather than string-matching it.
    const asAccent = await pdf.evaluate((el, a) => {
      const probe = document.createElement('span');
      probe.style.color = a;
      el.appendChild(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return c;
    }, accent);
    expect(pressed).toBe(asAccent);
  } finally {
    await page.mouse.up();
  }

  // A folder card is `resizable: false`, so it builds no handle to reveal —
  // stated here so a future reader does not read the rule above as universal.
  // Guard the fixture first: a count of 0 is also what a folder card that
  // stopped rendering would produce, and these tests are independent, so
  // test 1's guard does not carry over.
  await expect(page.locator('.cm-media-embed-card--folder')).toBeVisible();
  await expect(
    page.locator('.cm-media-embed-card--folder .cm-lp-image-handle'),
  ).toHaveCount(0);
});
