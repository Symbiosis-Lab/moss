/**
 * `sections` and `block_width` as a reader's browser lays them out.
 *
 * A sectioned page wraps each `##` run in `<section class="moss-section" data-width="screen">`. The
 * section is a band as wide as the window, and its text must sit exactly where
 * the same text sits on the page built without sections; a margin note, a
 * float placed from its paragraph, must keep its box too. `block_width: wide`
 * widens a top-level grid and its pictures' `sizes` without leaving the
 * default column, so the notes stay in the margin. The stylesheet's
 * direct-child rules were rewritten to reach a section's children; on a page
 * without sections they must compute as before.
 *
 * Site: tests/e2e/helpers/section-bands-site.ts → SECTION_BANDS_GATE.
 */
import { test, expect, type Page } from '../../support/browser-test';
import { gatePort } from '../../../playwright/gate-ports';

type Box = { left: number; right: number; top: number; bottom: number; width: number };

const boxes = (page: Page, sel: string): Promise<Box[]> =>
  page.locator(sel).evaluateAll((els) =>
    els.map((el) => {
      const r = el.getBoundingClientRect();
      return { left: r.left, right: r.right, top: r.top, bottom: r.bottom, width: r.width };
    }),
  );

/** The article's content box: where the text column runs. */
const column = (page: Page): Promise<Box> =>
  page.locator('article.container').evaluate((el) => {
    const r = el.getBoundingClientRect();
    const s = getComputedStyle(el);
    const left = r.left + parseFloat(s.paddingLeft);
    const right = r.right - parseFloat(s.paddingRight);
    return { left, right, top: r.top, bottom: r.bottom, width: right - left };
  });

/** A length resolved inside `main`, where the escape resolves its own. */
const lengthInMain = (page: Page, value: string): Promise<number> =>
  page.evaluate((value) => {
    const probe = document.createElement('div');
    probe.style.inlineSize = value;
    document.querySelector('main')!.appendChild(probe);
    const w = probe.getBoundingClientRect().width;
    probe.remove();
    return w;
  }, value);

const close = (a: number, b: number, what: string) => expect(Math.abs(a - b), `${what}: ${a} vs ${b}`).toBeLessThanOrEqual(1);

// 390: a phone. 1280: a desktop under the margin-note threshold (76rem).
// 1440: notes in the margin.
for (const width of [390, 1280, 1440]) {
  test(`${width}px: each section spans the window and its paragraphs sit where the unsectioned page puts them`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/plain/');
    const plain = await boxes(page, 'article.container > p');
    await page.goto('/sectioned/');
    const sections = await boxes(page, 'article.container > section.moss-section');
    expect(sections.length).toBe(3);
    const viewport = await page.evaluate(() => document.documentElement.clientWidth);
    for (const s of sections) {
      close(s.left, 0, 'section left');
      close(s.width, viewport, 'section width');
    }
    const sectioned = await boxes(page, 'article.container > section[data-width] > p');
    expect(sectioned.length).toBe(plain.length);
    sectioned.forEach((p, i) => {
      close(p.left, plain[i].left, `paragraph ${i} left`);
      close(p.width, plain[i].width, `paragraph ${i} width`);
    });
    const overflow = await page.evaluate(() => document.scrollingElement!.scrollWidth - window.innerWidth);
    expect(overflow).toBeLessThanOrEqual(0);
  });
}

test('1440px: a margin note inside a section has the box of the same note on the unsectioned page', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/plain/');
  await page.locator('.moss-sidenote').first().waitFor();
  const [plainNote] = await boxes(page, '.moss-sidenote');
  expect(plainNote, 'the unsectioned page draws its note in the margin').toBeDefined();
  expect(plainNote.width).toBeGreaterThan(0);
  await page.goto('/sectioned/');
  await page.locator('.moss-sidenote').first().waitFor();
  const [note] = await boxes(page, 'article.container > section[data-width] .moss-sidenote');
  expect(note, 'the sectioned page draws the note inside its section').toBeDefined();
  close(note.left, plainNote.left, 'note left');
  close(note.right, plainNote.right, 'note right');
  close(note.top, plainNote.top, 'note top');
  close(note.bottom, plainNote.bottom, 'note bottom');
});

for (const width of [1280, 1440]) {
  test(`${width}px: block_width: wide widens a top-level grid past the column and declares its pictures for that width`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/wide/');
    expect(await page.locator('body').getAttribute('data-content-width')).toBeNull();
    const [grid] = await boxes(page, 'article.container > .moss-grid[data-width="wide"]');
    const col = await column(page);
    expect(grid.width).toBeGreaterThan(col.width + 1);
    close(grid.width, await lengthInMain(page, 'var(--moss-width-wide)'), 'grid width');
    const sizes = await page.locator('.moss-grid[data-width="wide"] :is(img, source)[sizes]').evaluateAll((els) => els.map((el) => el.getAttribute('sizes')!));
    expect(sizes.length).toBeGreaterThan(0);
    for (const s of sizes) expect(s).toContain('min(63rem, 100vw)');
    if (width >= 1216) {
      await page.locator('.moss-sidenote').first().waitFor();
      const [note] = await boxes(page, '.moss-sidenote');
      expect(note.width).toBeGreaterThan(0);
      expect(note.left).toBeGreaterThanOrEqual(col.right - 1);
    }
  });
}

// The date row is moss's own, not an author's band: `block_width` leaves it in
// the column, with the reading-size control right after the date.
for (const width of [390, 1280]) {
  test(`${width}px: block_width: wide keeps the date line in the column with the size control beside the date`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto('/wide/');
    const line = page.locator('article.container > .date-line');
    expect(await line.getAttribute('data-width')).toBeNull();
    const col = await column(page);
    const [row] = await boxes(page, 'article.container > .date-line');
    close(row.left, col.left, 'date line start');
    close(row.right, col.right, 'date line end');
    const [date] = await boxes(page, '.date-line > .date');
    const [control] = await boxes(page, '.date-line > .font-anchor');
    close(date.left, col.left, 'date start');
    expect(control.left).toBeGreaterThanOrEqual(date.right);
    expect(control.left - date.right).toBeLessThan(32);
  });
}

test('1280px: on a page without sections the rewritten direct-child rules compute as before', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto('/plain/');
  const clears = await page.locator('article.container > h2').evaluateAll((els) => els.map((el) => getComputedStyle(el).clear));
  expect(clears.length).toBe(2);
  const wide = await lengthInMain(page, 'var(--moss-width-wide)');
  const [grid] = await boxes(page, 'article.container > .moss-grid[data-width="wide"]');
  close(grid.width, wide, 'escaped grid width');
  const col = await column(page);
  close((grid.left + grid.right) / 2, (col.left + col.right) / 2, 'escaped grid centre');
  // The same rules under a section: the control the rewrite must match.
  await page.goto('/sectioned/');
  const sectionClears = await page.locator('article.container > section > h2').evaluateAll((els) => els.map((el) => getComputedStyle(el).clear));
  expect(sectionClears).toEqual(clears);
  const [sectionGrid] = await boxes(page, 'article.container > section > .moss-grid[data-width="wide"]');
  close(sectionGrid.width, grid.width, 'escaped grid width under a section');
  close(sectionGrid.left, grid.left, 'escaped grid left under a section');
});

test('a section written by hand takes no hero rule, and neither does a band inside a section of its own', async ({ page }) => {
  await page.goto('/handwritten/');
  const found = await page.evaluate(() => {
    const read = (el: Element) => ({
      wash: getComputedStyle(el, '::after').content,
      escape: getComputedStyle(el).getPropertyValue('--moss-escape').trim(),
    });
    return {
      direct: read(document.querySelector('article.container > section[data-width="screen"]')!),
      nested: read(document.querySelector('section.mine > [data-width="screen"]')!),
      title: getComputedStyle(document.querySelector('.moss-article-title')!).position,
    };
  });
  expect(found.direct.wash).toBe('none');
  expect(found.title).not.toBe('absolute');
  expect(found.nested).toEqual({ wash: 'none', escape: '' });
});

test("no published page carries the marker that ends the author's blocks", async ({ request }) => {
  for (const path of ['/', '/plain/', '/sectioned/', '/wide/', '/embed/', '/handwritten/']) {
    const html = await (await request.get(path)).text();
    expect(html, path).not.toContain('moss-sections-end');
  }
});

test('a top-level iframe embed inside a section gets the immersive wrapper', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto('/embed/');
  const wrapper = page.locator('main > article.container > section > .immersive-iframe-wrapper');
  await expect(wrapper).toHaveCount(1);
  await expect(wrapper.locator(':scope > iframe')).toHaveCount(1);
  await expect(wrapper.locator('.immersive-fullscreen-btn')).toHaveCount(1);
});

// A section centres each child in the column; a block with inline margins of
// its own (a quotation, a list) must keep them.
for (const width of [390, 1280]) {
  test(`${width}px: a quotation and a list inside a section keep their own box`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    for (const tag of ['blockquote', 'ul']) {
      await page.goto('/plain/');
      const [plain] = await boxes(page, `article.container > ${tag}`);
      const plainText = await boxes(page, `article.container > ${tag} > :first-child`);
      await page.goto('/sectioned/');
      const [sectioned] = await boxes(page, `article.container > section.moss-section > ${tag}`);
      const sectionedText = await boxes(page, `article.container > section.moss-section > ${tag} > :first-child`);
      expect(plain, `${tag} on the plain page`).toBeDefined();
      expect(sectioned, `${tag} in a section`).toBeDefined();
      close(sectioned.left, plain.left, `${tag} left`);
      close(sectioned.width, plain.width, `${tag} width`);
      close(sectionedText[0].left, plainText[0].left, `${tag} text left`);
    }
  });
}

// The selectors the guide teaches for a theme's alternating bands take the
// page's own sections and never the endnotes that stand after the last one.
test('the endnotes after three sections are not a section a theme paints', async ({ page }) => {
  await page.goto('/sectioned/');
  const found = await page.evaluate(() => {
    const classes = (sel: string) => [...document.querySelectorAll(sel)].map((el) => el.className);
    return {
      all: classes('article.container > .moss-section'),
      even: classes('article.container > .moss-section:nth-child(even of .moss-section)'),
      lead: classes('article.container > .moss-section:nth-child(1 of .moss-section)'),
      notes: document.querySelectorAll('article.container > section.moss-footnotes').length,
    };
  });
  expect(found.notes, 'the page has endnotes after its sections').toBe(1);
  expect(found.all).toEqual(['moss-section', 'moss-section', 'moss-section']);
  expect(found.even).toEqual(['moss-section']);
  expect(found.lead).toEqual(['moss-section']);
});

// The header controls stand on the title's first line (a `header = "none"`
// site); on a sectioned page the title is inside the lead section.
const PINNED = `http://localhost:${gatePort('section-bands:pinned')}`;
test('1280px: the controls stand on the title line of a sectioned page as on the plain one', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  const titleLine = () => page.evaluate(() => document.querySelector<HTMLElement>('body > header')!.style.getPropertyValue('--moss-nav-title-line'));
  await page.goto(`${PINNED}/plain/`);
  await expect.poll(titleLine, { message: 'the plain page places its controls on the title line' }).not.toBe('');
  const plain = parseFloat(await titleLine());
  await page.goto(`${PINNED}/sectioned/`);
  await expect.poll(titleLine, { message: 'the sectioned page finds its title' }).not.toBe('');
  close(parseFloat(await titleLine()), plain, 'title line');
});
