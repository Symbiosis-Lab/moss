import { test, expect, type Page } from '../../support/browser-test';
import { mountCaretMotion } from './harness/mount-caret-motion';

/**
 * RENDER GATE: a reference responds to the pointer over its DESTINATION only
 * — a link's URL, a wikilink's page, an embed's path — never over its
 * brackets, visible text, label or alt text
 * The link is where it goes; the words around it are just
 * words. With ⌘ held the hand appears exactly where ⌘-click follows. A card
 * opens there only when it has something the line does not show: a page's
 * description, a picture's details; never an external URL, which is already
 * on the line.
 *
 * Needs the real stylesheet (the hand is `cursor` on a span nested inside
 * moss-syntax's whole-node `cm-link-clickable`, so only an engine's cascade can
 * say which one wins) and real pointer events (the card opens off `mousemove`
 * dwell). Runs with caret-motion.config.ts, Chromium and WebKit.
 */
const DOC = [
  'Prose first.',
  '',
  'A [link text](https://example.com/x) and [[Some Page]] and [[Other|Shown label]] and ![alt words](pic.png) end.',
  '',
  'See [the page](other.md) now.',
  '',
].join('\n');

/** The box the browser drew for the character at `pos` (what a reader points at), in viewport coordinates. */
async function boxOf(page: Page, pos: number): Promise<Box> {
  return page.evaluate((p) => {
    const v = window.__view;
    const { node, offset } = v.domAtPos(p, 1);
    const walker = document.createTreeWalker(v.contentDOM, NodeFilter.SHOW_TEXT);
    let text: Node | null = node.nodeType === 3 ? node : node.childNodes[offset] ?? null;
    let at = node.nodeType === 3 ? offset : 0;
    if (text) walker.currentNode = text;
    if (text && text.nodeType !== 3) text = walker.nextNode();
    while (text && at >= (text as Text).length) { text = walker.nextNode(); at = 0; }
    const r = document.createRange();
    r.setStart(text!, at);
    r.setEnd(text!, at + 1);
    const b = r.getBoundingClientRect();
    return { left: b.left, right: b.right, top: b.top, bottom: b.bottom };
  }, pos);
}
interface Box { left: number; right: number; top: number; bottom: number }
const centre = (b: Box) => ({ x: (b.left + b.right) / 2, y: (b.top + b.bottom) / 2 });
async function pointAt(page: Page, pos: number): Promise<{ x: number; y: number }> {
  return centre(await boxOf(page, pos));
}

const at = (needle: string, k = 0) => DOC.indexOf(needle) + k;

/** What the engine knows about a linked page; a page with no description has no card. */
const PAGE_CARD = {
  editor_reference_card: (body: Record<string, unknown>) => ({
    title: 'Page', description: String(body.target).startsWith('bare') ? null : 'What the page is about.', source_path: null, generated: false, heading: null,
  }),
};

// [what it is, a position over it, whether the pointer is on the reference there, whether hover opens a card (default: the same)]
const PROBES: [string, number, boolean, boolean?][] = [
  ['link text', at('link text', 2), false],
  ['link opening bracket', at('[link text]'), false],
  ['link closing bracket', at('](https://example.com/x)'), false],
  ['link opening paren', at('(https://example.com/x)'), false],
  ['link URL', at('example.com', 3), true, false],
  ['link closing paren', at('/x)', 2), false],
  ['wikilink page', at('Some Page', 2), true],
  ['wikilink brackets', at('[[Some'), false],
  ['aliased wikilink label', at('Shown label', 2), false],
  ['aliased wikilink page', at('Other|', 2), true],
  ['image path', at('pic.png', 2), true, false],
  ['image alt text', at('alt words', 2), false],
  ['image brackets', at('![alt'), false],
];

/** Mounts `doc` and waits for the resolver's answer, so a card that must not open has had its chance to. */
async function mountResolved(page: Page, doc: string): Promise<void> {
  const answered = page.waitForResponse((r) => r.url().includes('editor_resolve_references'));
  await mountCaretMotion(page, doc, undefined, undefined, PAGE_CARD);
  await answered;
  await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))));
}

async function armed(page: Page): Promise<void> {
  await mountResolved(page, DOC);
  await page.locator('.cm-content').click({ position: { x: 4, y: 4 } }); // focus, caret on the first prose line
}

test('with ⌘ held, the pointer is a hand over the destination and not over the rest', async ({ page }) => {
  await armed(page);
  await page.keyboard.down('Meta');
  await expect(page.locator('.cm-editor.cm-meta-held')).toHaveCount(1);
  for (const [what, pos, active] of PROBES) {
    const { x, y } = await pointAt(page, pos);
    const cursor = await page.evaluate(([px, py]) => getComputedStyle(document.elementFromPoint(px, py)!).cursor, [x, y]);
    expect(cursor, what).toBe(active ? 'pointer' : 'text');
  }
  await page.keyboard.up('Meta');
});

test('hovering a destination with more to tell opens the card; an external URL and the rest open none', async ({ page }) => {
  await armed(page);
  const card = page.locator('.cm-reference-card');
  // First the positive control: it also waits out the resolver's batch, so the
  // negatives below are quiet because of the range, not because nothing was loaded yet.
  const url = await pointAt(page, at('other.md', 2));
  await page.mouse.move(url.x, url.y);
  await expect(card).toHaveText('What the page is about.');
  for (const [what, pos, active, shows = active] of PROBES) {
    await page.mouse.move(2, 2); // leave: closes any card
    await expect(card).toHaveCount(0);
    const { x, y } = await pointAt(page, pos);
    await page.mouse.move(x, y);
    if (shows) await expect(card, what).toBeVisible();
    else {
      await page.waitForTimeout(450); // well past the 150ms dwell
      await expect(card, what).toHaveCount(0);
    }
  }
});

test('an external URL shows no card; ⌘ makes it a hand, and ⌘-click or ⌘↩ opens it', async ({ page }) => {
  await armed(page);
  await page.evaluate(() => {
    const w = window as unknown as { __opened: string[] };
    w.__opened = [];
    window.open = (u) => { w.__opened.push(String(u)); return window; };
  });
  const opened = () => page.evaluate(() => (window as unknown as { __opened: string[] }).__opened);
  const pos = at('example.com', 3);
  const { x, y } = await pointAt(page, pos);
  await page.mouse.move(x, y);
  await page.waitForTimeout(600); // well past the 150ms dwell and the resolver's batch
  await expect(page.locator('.cm-reference-card')).toHaveCount(0);
  await expect(page.locator('.moss-tooltip:visible')).toHaveCount(0);

  await page.keyboard.down('Meta');
  expect(await page.evaluate(([px, py]) => getComputedStyle(document.elementFromPoint(px, py)!).cursor, [x, y])).toBe('pointer');
  await page.mouse.click(x, y);
  await page.keyboard.up('Meta');
  await expect.poll(opened).toEqual(['https://example.com/x']);

  await page.evaluate((p) => { window.__view.dispatch({ selection: { anchor: p } }); window.__view.focus(); }, pos);
  await page.keyboard.press('ControlOrMeta+Enter');
  await expect.poll(opened).toEqual(['https://example.com/x', 'https://example.com/x']);

  // ⌘K is where the address is edited: its card keeps the heading and the controls.
  await page.keyboard.press('ControlOrMeta+k');
  const card = page.locator('.cm-reference-card');
  await expect(card.locator('.cm-reference-card-title')).toHaveText('https://example.com/x');
  await expect(card.locator('input')).toHaveValue('https://example.com/x');
  await expect(card.locator('button')).toHaveText(['Open', 'Unlink']);
});

test('in the dark theme the card is painted with the editor\'s own background, not the library\'s pale one', async ({ page }) => {
  await armed(page);
  await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'dark'));
  const p = await pointAt(page, at('other.md', 2));
  await page.mouse.move(p.x, p.y);
  const card = page.locator('.cm-reference-card');
  await expect(card).toBeVisible();
  const [cardBg, editorBg] = await page.evaluate(() => {
    const probe = document.body.appendChild(document.createElement('div'));
    probe.style.background = 'var(--moss-color-bg)';
    const out = [getComputedStyle(document.querySelector('.cm-reference-card')!).backgroundColor, getComputedStyle(probe).backgroundColor];
    probe.remove();
    return out;
  });
  expect(cardBg).toBe(editorBg);
});

test('a pointer already resting on a link gets its card once the resolver answers, with no further move', async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { __answer: () => void };
    const asked = new Promise<void>((r) => { w.__answer = r; });
    const real = window.fetch.bind(window);
    window.fetch = async (input, init) => {
      if (String(input instanceof Request ? input.url : input).includes('editor_resolve_references')) await asked;
      return real(input, init);
    };
  });
  await mountCaretMotion(page, DOC, undefined, undefined, PAGE_CARD);
  const { x, y } = await pointAt(page, at('other.md', 2));
  await page.mouse.move(x, y);
  await page.waitForTimeout(600); // well past the dwell
  const card = page.locator('.cm-reference-card');
  await expect(card).toHaveCount(0);
  await page.evaluate(() => (window as unknown as { __answer: () => void }).__answer());
  await expect(card).toContainText('What the page is about.');
});

test('a linked page with no description opens no card', async ({ page }) => {
  const doc = 'Prose first.\n\nSee [the page](bare.md) and [another](other.md) now.\n';
  await mountResolved(page, doc);
  await page.locator('.cm-content').click({ position: { x: 4, y: 4 } });
  const card = page.locator('.cm-reference-card');
  const other = await pointAt(page, doc.indexOf('other.md') + 2);
  await page.mouse.move(other.x, other.y);
  await expect(card).toBeVisible(); // the resolver has answered
  await page.mouse.move(2, 2);
  await expect(card).toHaveCount(0);
  const bare = await pointAt(page, doc.indexOf('bare.md') + 2);
  await page.mouse.move(bare.x, bare.y);
  await page.waitForTimeout(600);
  await expect(card).toHaveCount(0);
});

test('⌘-click follows from the URL and does nothing from its text', async ({ page }) => {
  await armed(page);
  await page.evaluate(() => {
    (window as unknown as { __followed: string[] }).__followed = [];
    document.addEventListener('editor:file-selected', (e) => (window as unknown as { __followed: string[] }).__followed.push((e as CustomEvent).detail.filePath));
  });
  const followed = () => page.evaluate(() => (window as unknown as { __followed: string[] }).__followed.length);
  await page.keyboard.down('Meta');
  const text = await pointAt(page, at('the page', 2));
  await page.mouse.click(text.x, text.y);
  await page.waitForTimeout(200);
  expect(await followed()).toBe(0);
  const url = await pointAt(page, at('other.md', 2));
  await page.mouse.click(url.x, url.y);
  await expect.poll(followed).toBe(1);
  await page.keyboard.up('Meta');
});

// ── Pointer geometry: where exactly a reference starts and stops ────────────
// `posAtCoords` answers the nearest boundary from anywhere, the hung margin and
// the gaps included, so only the real glyph boxes can say "off the text".

// A URL long enough to wrap: it breaks at any character (`overflow-wrap: anywhere`), so its own rows are what the geometry probes measure.
const LONG = Array.from({ length: 50 }, (_, i) => `seg${i}`).join('/');
const GEO = [
  '[Edge link](other.md) first.',
  '',
  `Wrapped paragraph with [words](${LONG}) and then more.`,
  '',
  `- list item with [words](${LONG}) end`,
  '',
  'Two lines: [one](one.md)',
  'second [two](two.md) here',
  '',
  'Linked [![pic alt](pic.png)](other.md) picture.',
  '',
  'שלום [קישור עברית](other.md) עולם',
  '',
].join('\n');
const g = (needle: string, k = 0) => GEO.indexOf(needle) + k;

/** Hover (card), ⌘ + move (hand) and ⌘-click (follow) at a point agree with `on`; `card` overrides the hover, for an embed's path. */
async function expectReference(page: Page, what: string, { x, y }: { x: number; y: number }, on: boolean, handToo = true, card = on): Promise<void> {
  const cardEl = page.locator('.cm-reference-card');
  const followed = () => page.evaluate(() => (window as unknown as { __followed: number }).__followed);
  await page.mouse.move(2, 2);
  await expect(cardEl).toHaveCount(0);
  await page.mouse.move(x, y);
  if (card) await expect(cardEl, `${what}: card`).toBeVisible();
  else {
    await page.waitForTimeout(450);
    await expect(cardEl, `${what}: card`).toHaveCount(0);
  }
  await page.mouse.move(2, 2);
  await page.keyboard.down('Meta');
  const hand = await page.evaluate(([px, py]) => getComputedStyle(document.elementFromPoint(px, py)!).cursor === 'pointer', [x, y]);
  const before = await followed();
  await page.mouse.click(x, y);
  if (on) await expect.poll(followed, { message: `${what}: follow` }).toBe(before + 1);
  else {
    await page.waitForTimeout(150);
    expect(await followed(), `${what}: follow`).toBe(before);
  }
  await page.keyboard.up('Meta');
  // The hand is the page's own cascade, so off the text it is a hand only where an element says so; on it it must be one.
  // `handToo` is off for the 1px edge probes: Chromium hit-tests inline boxes on whole pixels, so the element under a sub-pixel edge can be the neighbour's.
  if (on && handToo) expect(hand, `${what}: hand`).toBe(true);
}

async function armedGeo(page: Page): Promise<void> {
  await mountResolved(page, GEO);
  await page.locator('.cm-content').click({ position: { x: 4, y: 4 } });
  await page.evaluate(() => {
    const w = window as unknown as { __followed: number };
    w.__followed = 0;
    document.addEventListener('editor:file-selected', () => w.__followed++);
  });
  // The positive control waits out the resolver: a hover before it answers opens nothing and is not retried, so hover again.
  await expect(async () => {
    await page.mouse.move(2, 2);
    const p = await pointAt(page, g('other.md', 2));
    await page.mouse.move(p.x, p.y);
    await expect(page.locator('.cm-reference-card')).toBeVisible({ timeout: 1000 });
  }).toPass();
}

/** The rows a wrapped link's characters are drawn on, each as its first and last character's box. */
async function rowsOf(page: Page, from: number, to: number): Promise<{ first: Box; last: Box }[]> {
  const rows: { first: Box; last: Box }[] = [];
  for (let p = from; p < to; p++) {
    const b = await boxOf(page, p);
    const row = rows[rows.length - 1];
    if (row && Math.abs(row.first.top - b.top) < 3) row.last = b;
    else rows.push({ first: b, last: b });
  }
  return rows;
}

test('one pixel inside the URL is on it, one pixel outside is not', async ({ page }) => {
  await armedGeo(page);
  const close = await boxOf(page, g(') first'));
  const open = await boxOf(page, g('other.md'));
  const y = (close.top + close.bottom) / 2;
  await expectReference(page, '1px inside the ) edge', { x: close.left - 1, y }, true, false);
  await expectReference(page, '1px outside the ) edge', { x: close.left + 1, y }, false);
  await expectReference(page, '1px inside the ( edge', { x: open.left + 1, y }, true, false);
  await expectReference(page, '1px outside the ( edge', { x: open.left - 1, y }, false);
});

test('the link text beside the URL answers nothing', async ({ page }) => {
  await armedGeo(page);
  await expectReference(page, 'link text', await pointAt(page, g('Edge link', 2)), false);
});

test('the margin left of a line and of a wrapped continuation row is off the text', async ({ page }) => {
  await armedGeo(page);
  const first = await boxOf(page, g('Edge link'));
  await expectReference(page, 'hung margin left of the line', { x: first.left - 6, y: (first.top + first.bottom) / 2 }, false);

  const rows = await rowsOf(page, g('seg0'), g('seg49'));
  expect(rows.length, 'the paragraph wraps').toBeGreaterThan(1);
  await expectReference(page, 'left of a wrapped continuation row', { x: rows[1].first.left - 8, y: (rows[1].first.top + rows[1].first.bottom) / 2 }, false);
});

test('the space beside a wrapped row\'s end is off the text', async ({ page }) => {
  await armedGeo(page);
  const rows = await rowsOf(page, g('seg0'), g('seg49'));
  expect(rows.length, 'the paragraph wraps').toBeGreaterThan(1);
  await expectReference(page, 'beside a wrapped row\'s end', { x: rows[0].last.right + 24, y: (rows[0].last.top + rows[0].last.bottom) / 2 }, false);
});

test('the gap between two lines is off the text', async ({ page }) => {
  await armedGeo(page);
  const one = await boxOf(page, g('one.md'));
  const two = await boxOf(page, g('two.md'));
  expect(two.top - one.bottom, 'the lines have leading between their glyph boxes').toBeGreaterThan(1);
  await expectReference(page, 'gap between two lines', { x: (one.left + one.right) / 2, y: (one.bottom + two.top) / 2 }, false);
});

test('a list item\'s wrapped link: its hung margin is off the text', async ({ page }) => {
  await armedGeo(page);
  const start = GEO.indexOf('- list item');
  const rows = await rowsOf(page, g('seg0', start), g('seg49', start));
  expect(rows.length, 'the list item wraps').toBeGreaterThan(1);
  await expectReference(page, 'left of a list continuation row', { x: rows[1].first.left - 6, y: (rows[1].first.top + rows[1].first.bottom) / 2 }, false);
  await expectReference(page, 'its URL still answers', await pointAt(page, g('seg1', start)), true);
});

test('a linked picture: its path is the embed\'s, with no card, and its outer URL is the link', async ({ page }) => {
  await armedGeo(page);
  const path = await pointAt(page, g('pic.png', 2));
  await expectReference(page, 'linked image path', path, true, true, false); // an embed's path follows; its popover, not a card, tells about it
  await expectReference(page, 'linked image alt text', await pointAt(page, g('pic alt', 2)), false);
  await expectReference(page, 'linked image outer URL', await pointAt(page, g('](other.md) picture', 4)), true);
  await expectReference(page, 'linked image outer bracket', await pointAt(page, g('[![pic')), false);
});

test('right-to-left text: only the URL\'s own glyph boxes answer', async ({ page }) => {
  await armedGeo(page);
  const from = GEO.indexOf('other.md', g('שלום')), to = from + 'other.md'.length;
  for (const p of [from, from + 3, to - 1]) await expectReference(page, `RTL URL at ${p - from}`, await pointAt(page, p), true);
  for (const [what, p] of [['RTL link text', g('קישור', 2)], ['RTL ) paren', to], ['RTL prose after', g('עולם', 1)], ['RTL prose before', g('שלום', 1)]] as [string, number][]) {
    await expectReference(page, what, await pointAt(page, p), false);
  }
});


for (const platform of ['native', 'linux'] as const) test(
  `current article map hover explains its locations and follow reveals them without losing the caret (${platform})`, async ({ page }) => {
  if (platform === 'linux') await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { value: 'Linux x86_64' });
    Object.defineProperty(navigator, 'userAgentData', { value: { platform: 'Linux' } });
  });
  const doc = 'Prose first.\n\n![[#|style:map|align-right 50%]]\n';
  await mountCaretMotion(page, doc, { width: 900, height: 700 }, '尋找燈塔');
  await page.locator('.cm-content').click({ position: { x: 4, y: 4 } });
  const before = await page.evaluate(() => window.__view.state.selection.main.head);
  const point = await pointAt(page, doc.indexOf('#'));
  await page.mouse.move(point.x, point.y);
  const card = page.locator('.cm-reference-card');
  await expect(card).toBeVisible();
  await expect(card).toContainText('This map uses this article’s locations');
  await expect(card).toContainText('台北 · 京都');
  await expect(card).not.toContainText('not found');
  expect(await card.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.keyboard.down('Meta');
  await page.mouse.click(point.x, point.y);
  await page.keyboard.up('Meta');
  expect(await page.evaluate(() => window.__locationsRevealed)).toBe(1);
  expect(await page.evaluate(() => window.__view.state.selection.main.head)).toBe(before);
  expect(await page.evaluate(() => window.__editor.getContent())).toBe(doc);
  await page.evaluate((pos) => window.__view.dispatch({ selection: { anchor: pos } }), doc.indexOf('#'));
  // Playwright resolves ControlOrMeta on the host, not the simulated navigator.
  await page.keyboard.press(platform === 'linux' ? 'Control+Enter' : 'ControlOrMeta+Enter');
  expect(await page.evaluate(() => window.__locationsRevealed)).toBe(2);
});


test('an embed with nothing to preview opens no card: a folder and a page are already named on the line', async ({ page }) => {
  const doc = 'Prose first.\n\n![[Termine/|when:upcoming,style:summary]]\n\nThen ![[Some Page]] and [the page](other.md) end.\n';
  await mountResolved(page, doc);
  await page.locator('.cm-content').click({ position: { x: 4, y: 4 } });
  const card = page.locator('.cm-reference-card');
  // The positive control waits out the resolver: a hover before it answers opens nothing and is not retried, so hover again.
  await expect(async () => {
    await page.mouse.move(2, 2);
    const link = await pointAt(page, doc.indexOf('other.md') + 2);
    await page.mouse.move(link.x, link.y);
    await expect(card).toBeVisible({ timeout: 1000 });
  }).toPass();
  // A folder embed is its line alone: nothing is drawn under it.
  await expect(page.locator('.cm-lp-image-row')).toHaveCount(0);
  for (const needle of ['Termine/', 'Some Page']) {
    await page.mouse.move(2, 2);
    await expect(card).toHaveCount(0);
    const { x, y } = await pointAt(page, doc.indexOf(needle) + 2);
    await page.mouse.move(x, y);
    await page.waitForTimeout(450); // well past the 150ms dwell
    await expect(card, needle).toHaveCount(0);
  }
});

test('ordinary current-document images and embeds do not claim map locations', async ({ page }) => {
  const doc = 'Prose first.\n\n![](#)\n\n![[#]]\n\n![[#|style:list]]\n';
  await mountCaretMotion(page, doc);
  await page.locator('.cm-content').click({ position: { x: 4, y: 4 } });
  for (const match of doc.matchAll(/#/g)) {
    const point = await pointAt(page, match.index!);
    await page.mouse.move(point.x, point.y);
    await page.waitForTimeout(200);
    await expect(page.locator('.cm-reference-card')).toHaveCount(0);
    await page.keyboard.down('Meta');
    await page.mouse.click(point.x, point.y);
    await page.keyboard.up('Meta');
  }
  expect(await page.evaluate(() => window.__locationsRevealed)).toBe(0);
});
