/**
 * The contents ruler and the contents button in the header's returning row —
 * the assertions that need a real engine, on a site the moss CLI built.
 *
 * The ruler is a column of 20px rows in the left margin, so almost every claim
 * about it is geometry: which link is under the pointer, how far a label may
 * reach, whether a truncated title still fits its box, which of two controls
 * is on screen. jsdom (the nav vitest files) covers the wiring; this
 * covers what only layout can answer, in chromium and webkit.
 *
 * Fixture: playwright/contents-ruler.config.ts → tests/e2e/helpers/contents-ruler-site.ts
 * Run via: bash scripts/render-gates.sh contents-ruler
 */
import { test, expect, type Page, newPage } from '../../support/browser-test';
import { gatePort } from '../../../playwright/gate-ports';
import { LEVELS, SECTIONS, SHORT_SECTIONS, LONG_CJK_TITLE, LONG_LATIN_TITLE, OPEN_SECTIONS, OPEN_WITH_IMAGE } from '../../e2e/helpers/contents-ruler-site';

const ARTICLE = '/essays/reading/long/';
const SHORT = '/essays/reading/short/';
const OPEN = '/essays/reading/open/';
const LEVELS_PAGE = '/essays/reading/levels/';
const WIDENED = '/essays/reading/widened/';
const HOME = '/';
const OPEN_HOME = `http://localhost:${gatePort('contents-ruler:home')}/`;

/** Two frames: scroll and resize events are delivered per frame, and the ruler
 *  coalesces its own work into one more. */
async function frames(page: Page, n = 3): Promise<void> {
  await page.evaluate(
    (count) =>
      new Promise<void>((resolve) => {
        let left = count;
        const step = () => (--left <= 0 ? resolve() : requestAnimationFrame(step));
        requestAnimationFrame(step);
      }),
    n,
  );
}

async function open(page: Page, width: number, height: number, path = ARTICLE): Promise<void> {
  await page.setViewportSize({ width, height });
  await page.goto(path);
  await page.waitForSelector('.moss-contents-ruler', { state: 'attached' });
  await page.evaluate(() => document.fonts.ready);
  await frames(page);
}

async function resize(page: Page, width: number, height: number): Promise<void> {
  await page.setViewportSize({ width, height });
  await frames(page);
}

/** Park a section's heading where a fragment jump would, and let everything settle. */
async function jumpTo(page: Page, index: number): Promise<void> {
  await page.evaluate((i) => {
    // `scrollIntoView` honours the root's scroll-padding, as a fragment jump
    // does, and (unlike setting the same hash twice) always moves.
    document.querySelectorAll<HTMLElement>('main h2[id]')[i].scrollIntoView({ block: 'start' });
  }, index);
  await frames(page);
}

async function scrollTo(page: Page, y: number): Promise<void> {
  await page.evaluate((target) => window.scrollTo(0, target), y);
  await frames(page);
}

/** Mid-article, where the ruler belongs on screen. */
async function intoArticle(page: Page): Promise<void> {
  await jumpTo(page, 5);
  await expect.poll(() => isAway(page)).toBe(false);
}

const ruler = (page: Page) => page.locator('.moss-contents-ruler');

/** Whether the ruler has faded — an attribute presence, which `toHaveAttribute` cannot say. */
const isAway = (page: Page) => ruler(page).evaluate((el) => el.hasAttribute('data-away'));

/** The facts about the first heading and the ruler's rows that most claims need. */
async function geometry(page: Page) {
  return page.evaluate(() => {
    const rect = (el: Element) => el.getBoundingClientRect();
    const headings = [...document.querySelectorAll<HTMLElement>('main h2[id]')];
    const links = [...document.querySelectorAll<HTMLElement>('.moss-contents-ruler a')];
    return {
      textLeft: rect(headings[0]).left,
      ids: headings.map((h) => h.id),
      hrefs: links.map((a) => a.getAttribute('href')),
      dashes: links.map((a) => {
        const r = rect(a.querySelector('.moss-contents-ruler-dash')!);
        return { x: r.left, y: r.top + r.height / 2, left: r.left };
      }),
      rows: links.map((a) => ({ top: rect(a).top, height: rect(a).height })),
      labels: links.map((a) => {
        const r = rect(a.querySelector('.moss-contents-ruler-label')!);
        return { left: r.left, right: r.right, x: r.left + 24, y: r.top + r.height / 2 };
      }),
      list: rect(document.querySelector('.moss-contents-ruler ol')!),
      innerHeight: window.innerHeight,
    };
  });
}

/** The link under a point, as its href — what a click there would follow. */
function linkAt(page: Page, x: number, y: number): Promise<string | null> {
  return page.evaluate(
    ([px, py]) =>
      document.elementFromPoint(px, py)?.closest('.moss-contents-ruler a')?.getAttribute('href') ?? null,
    [x, y],
  );
}

for (const [width, height] of [
  [1600, 900],
  [1280, 720],
] as const) {
  test.describe(`at ${width}px`, () => {
    test.beforeEach(async ({ page }) => {
      await open(page, width, height);
      await intoArticle(page);
    });

    test('it sits 40px from the left edge, centred on the window, with no background', async ({ page }) => {
      const g = await geometry(page);
      expect(g.dashes[0].left).toBeCloseTo(40, 0);
      const middle = (g.list.top + g.list.bottom) / 2;
      expect(Math.abs(middle - g.innerHeight / 2)).toBeLessThanOrEqual(1);

      const background = () =>
        page.evaluate(() =>
          ['.moss-contents-ruler', '.moss-contents-ruler ol'].map(
            (s) => getComputedStyle(document.querySelector(s)!).backgroundColor,
          ),
        );
      expect(await background()).toEqual(['rgba(0, 0, 0, 0)', 'rgba(0, 0, 0, 0)']);
      await page.mouse.move(g.dashes[3].x + 4, g.dashes[3].y);
      expect(await background()).toEqual(['rgba(0, 0, 0, 0)', 'rgba(0, 0, 0, 0)']);
    });

    test('every row is a 24px target, the WCAG 2.5.8 minimum, at rest', async ({ page }) => {
      const links = await page.evaluate(() =>
        [...document.querySelectorAll('.moss-contents-ruler a')].map((a) => {
          const r = a.getBoundingClientRect();
          return { width: r.width, height: r.height };
        }),
      );
      expect(links.length).toBeGreaterThan(1);
      for (const [k, r] of links.entries()) {
        expect(r.height, `row ${k} height`).toBeGreaterThanOrEqual(24);
        expect(r.width, `row ${k} width`).toBeGreaterThanOrEqual(24);
      }
    });

    test('the link under the pointer is the section it points at, on the dash and on the label', async ({ page }) => {
      const g = await geometry(page);
      const n = g.ids.length;
      // Labels are hidden at rest, so only the dash column is hit-tested.
      const hiddenAtRest = await page.evaluate(
        () => getComputedStyle(document.querySelector('.moss-contents-ruler-label')!).visibility,
      );
      expect(hiddenAtRest).toBe('hidden');

      for (const k of [0, Math.floor(n / 2), n - 1]) {
        const want = `#${g.ids[k]}`;
        await page.mouse.move(g.dashes[k].x + 4, g.dashes[k].y);
        await frames(page, 2);
        expect(await linkAt(page, g.dashes[k].x + 4, g.dashes[k].y), `dash ${k}`).toBe(want);

        // Rows do not re-space when the labels open: the row under the pointer
        // must still be where it was.
        const open = await geometry(page);
        expect(open.rows, `rows at rest vs open, pointer on ${k}`).toEqual(g.rows);

        const label = open.labels[k];
        await page.mouse.move(label.x, label.y, { steps: 6 });
        await frames(page, 2);
        expect(await linkAt(page, label.x, label.y), `label ${k}`).toBe(want);
        await page.mouse.move(width - 10, height / 2);
        await frames(page, 2);
      }
    });

    test('labels open to the right of the dashes and stay clear of the text', async ({ page }) => {
      const g = await geometry(page);
      await page.mouse.move(g.dashes[2].x + 4, g.dashes[2].y);
      await frames(page, 2);
      const open = await geometry(page);
      for (const label of open.labels) {
        expect(label.left).toBeGreaterThan(open.dashes[0].left);
        expect(label.right, 'at least one gutter short of the text').toBeLessThanOrEqual(
          open.textLeft - 24 + 0.5,
        );
      }
    });

    test('every label holds its whole title, and a long one ends in an ellipsis', async ({ page }) => {
      const labels = await page.$$eval('.moss-contents-ruler-label', (els) =>
        els.map((el) => ({
          text: el.textContent ?? '',
          cut: el.scrollWidth > el.clientWidth,
          ellipsis: getComputedStyle(el).textOverflow,
        })),
      );
      expect(labels.map((l) => l.text)).toEqual(SECTIONS);
      labels.forEach((label, i) => expect(label.ellipsis, `label ${i}`).toBe('ellipsis'));
      if (width === 1280) {
        expect(labels[SECTIONS.indexOf(LONG_CJK_TITLE)].cut, 'the long title does not fit').toBe(true);
      }
    });

    test('the ruler and the contents panel agree on the current section', async ({ page }) => {
      for (const k of [0, 5, SECTIONS.length - 1]) {
        await jumpTo(page, k);
        const current = await page.evaluate(() => {
          // The panel is marked when it opens; the button is hidden while the
          // ruler is up, so open it the way its click handler would.
          const button = document.querySelector<HTMLButtonElement>('.moss-nav-island-sections')!;
          if (button.getAttribute('aria-expanded') !== 'true') button.click();
          const index = (sel: string) =>
            [...document.querySelectorAll(sel)].findIndex((a) => a.getAttribute('aria-current') === 'true');
          return {
            ruler: index('.moss-contents-ruler a'),
            panel: index('[data-island-menu="sections"] a'),
          };
        });
        expect(current, `after jumping to section ${k}`).toEqual({ ruler: k, panel: k });
      }
    });

    test('a scroll up brings the row beside the ruler without its contents button', async ({ page }) => {
      const header = () =>
        page.evaluate(() => {
          const el = document.querySelector<HTMLElement>('body > header')!;
          const nav = el.querySelector<HTMLElement>(':scope > .main-nav')!;
          const words = nav.querySelector<HTMLElement>('.nav-content')!;
          return {
            inWindow: Math.abs(nav.getBoundingClientRect().top) <= 1,
            shown: el.dataset.row,
            sections: el.querySelector<HTMLElement>('.moss-nav-island-sections')!.checkVisibility(),
            fits: words.scrollWidth <= words.clientWidth + 1,
          };
        });
      // The ruler is the page's one contents list; the row still answers a scroll up.
      await page.evaluate(() => window.scrollBy(0, -120));
      await frames(page);
      await expect.poll(() => isAway(page)).toBe(false);
      await expect.poll(header).toEqual({ inWindow: true, shown: 'shown', sections: false, fits: true });
    });

    test('keyboard focus brings a faded ruler up, and the row has no contents button either way', async ({ page }) => {
      await scrollTo(page, 0);
      await expect.poll(() => isAway(page)).toBe(true);
      const read = () =>
        page.evaluate(() => {
          const el = document.querySelector<HTMLElement>('body > header')!;
          return { ruler: el.dataset.ruler, sections: el.querySelector<HTMLElement>('.moss-nav-island-sections')!.checkVisibility() };
        });
      expect(await read()).toEqual({ ruler: 'away', sections: false });
      await page.evaluate(() => document.querySelector<HTMLElement>('.moss-contents-ruler a')!.focus({ preventScroll: true }));
      await frames(page);
      expect(await read()).toEqual({ ruler: 'on', sections: false });
    });
  });
}

/* Where the contents go is the page's and the window's choice, never the
   scroll position's: at the foot of the page, the article long past, a scroll
   up brings the row, and the contents are still the ruler's. */
for (const width of [1280, 1440]) {
  test(`at ${width}px the contents stay beside the article to the foot of the page and the row takes none`, async ({ page }) => {
    await open(page, width, 900);
    await intoArticle(page);
    await scrollTo(page, 1e6);
    await page.evaluate(() => window.scrollBy(0, -120));
    await frames(page);
    await expect.poll(() => page.locator('body > header').getAttribute('data-row')).toBe('shown');
    const state = () => page.evaluate(() => {
      const nav = document.querySelector<HTMLElement>('.moss-contents-ruler')!;
      const header = document.querySelector<HTMLElement>('body > header')!;
      const box = nav.querySelector('ol')!.getBoundingClientRect();
      const article = (document.querySelector('main article') ?? document.querySelector('main'))!;
      return {
        footer: document.querySelector('footer')!.getBoundingClientRect().top < innerHeight,
        articleAboveMiddle: article.getBoundingClientRect().bottom < innerHeight / 2,
        rulerInWindow: !nav.hidden && box.top >= 0 && box.bottom <= innerHeight && box.height > 0,
        rulerOpacity: getComputedStyle(nav).opacity,
        ruler: header.dataset.ruler,
        rowSections: header.querySelector<HTMLElement>('.moss-nav-island-sections')!.checkVisibility(),
      };
    });
    // Polled: the ruler fades in over a few frames after the jump.
    await expect.poll(state).toEqual({
      footer: true,
      articleAboveMiddle: true,
      rulerInWindow: true,
      rulerOpacity: '1',
      ruler: 'on',
      rowSections: false,
    });
  });
}

/* A block the theme widens with CSS alone reaches into the margin as surely as
   one with `data-width`: while it sits beside the ruler, the titles stop one
   gutter short of it, or the ruler steps aside where that leaves them under
   the narrowest useful title. The fixture leaves about 60px beside the grid at
   1280 and about 158px at 1440, both far from the 96px threshold. */
for (const [width, mode] of [[1280, 'steps aside'], [1440, 'clamped']] as const) {
  test(`at ${width}px the titles stay clear of a grid the theme widens with CSS (${mode})`, async ({ page }) => {
    await open(page, width, 900, WIDENED);
    await page.evaluate(() => {
      const grid = document.querySelector('main .moss-grid')!.getBoundingClientRect();
      window.scrollBy(0, grid.top + grid.height / 2 - innerHeight / 2);
    });
    await frames(page);
    const before = await geometry(page);
    await page.mouse.move(before.dashes[0].x + 4, before.dashes[0].y);
    await frames(page, 2);
    const seen = await page.evaluate(() => {
      const nav = document.querySelector<HTMLElement>('.moss-contents-ruler')!;
      const list = nav.querySelector('ol')!.getBoundingClientRect();
      const cells = [...document.querySelectorAll('main .moss-grid > *')].map((c) => c.getBoundingClientRect());
      const beside = cells.filter((c) => c.top < list.bottom && c.bottom > list.top);
      const labels = [...nav.querySelectorAll<HTMLElement>('.moss-contents-ruler-label')];
      const boxes = labels.map((l) => l.getBoundingClientRect());
      return {
        cellLeft: Math.min(...beside.map((c) => c.left)),
        textLeft: document.querySelector('main h2[id]')!.getBoundingClientRect().left,
        labelRight: Math.max(...boxes.map((b) => b.right)),
        wholeRight: Math.max(...labels.map((l, i) => boxes[i].left + l.scrollWidth)),
        away: nav.hasAttribute('data-away'),
      };
    });
    expect(seen.cellLeft, 'the theme widens the grid past the text').toBeLessThan(seen.textLeft - 24);
    expect(seen.wholeRight, 'a whole title would reach the grid').toBeGreaterThan(seen.cellLeft - 24);
    if (mode === 'clamped') {
      expect(seen.away, 'the titles have room beside the grid').toBe(false);
      expect(seen.labelRight, 'one gutter short of the grid').toBeLessThanOrEqual(seen.cellLeft - 24 + 0.5);
    } else {
      expect(seen.away, 'too little room beside the grid: the ruler steps aside').toBe(true);
    }
  });
}

test('a header with no ruler state keeps its contents button', async ({ page }) => {
  await open(page, 1600, 900);
  await intoArticle(page);
  await page.evaluate(() => window.scrollBy(0, -120));
  await frames(page);
  // Read in the same task as the removal, before the next pass writes it back.
  const sections = await page.evaluate(() => {
    const header = document.querySelector<HTMLElement>('body > header')!;
    delete header.dataset.ruler;
    return header.querySelector<HTMLElement>('.moss-nav-island-sections')!.checkVisibility();
  });
  expect(sections).toBe(true);
});

test.describe('when it shows', () => {
  test('titles beside the text down to the width that leaves them 96px, over it while the dashes stand two gutters clear, then the contents button', async ({ page }) => {
    await open(page, 1280, 720);
    await intoArticle(page);
    const state = () =>
      ruler(page).evaluate((el) => ((el as HTMLElement).hidden ? 'off' : el.hasAttribute('data-over') ? 'over' : 'beside'));
    expect(await state()).toBe('beside');

    // Narrowing the window passes through each state once, in this order.
    const seen: Record<string, number> = { beside: 1280 };
    let last = 'beside';
    const narrowTo = async (w: number) => {
      await resize(page, w, 720);
      const s = await state();
      expect(['beside', 'over', 'off'].indexOf(s), `${s} at ${w}px after ${last}`).toBeGreaterThanOrEqual(['beside', 'over', 'off'].indexOf(last));
      return s;
    };
    for (let w = 1240; w >= 680; w -= 40) {
      if (await narrowTo(w) === last) { seen[last] = w; continue; }
      // The state changed inside this step: find where, to 10px.
      for (let fine = w + 30; fine >= w; fine -= 10) {
        last = await narrowTo(fine);
        seen[last] = fine;
      }
    }
    // Beside down to about 1110px on a default page; anywhere near it is the claim.
    expect(seen.beside).toBeGreaterThan(1024);
    expect(seen.beside).toBeLessThanOrEqual(1200);
    expect(seen.over, 'titles open over the text below that').toBeLessThan(seen.beside);

    // At the smallest width beside, the room between the label column and the
    // text is exactly what the 96px rule is about.
    await resize(page, seen.beside, 720);
    let g = await geometry(page);
    expect(g.textLeft - 24 - g.labels[0].left, 'the room is at least 96px').toBeGreaterThanOrEqual(96);

    // At the smallest width over, the dashes stand two gutters clear of the
    // text, and an open title covers the text it crosses.
    await resize(page, seen.over, 720);
    g = await geometry(page);
    expect(g.textLeft - g.list.right, 'the dashes stand 48px clear').toBeGreaterThanOrEqual(48);
    // The fifth title is the long Latin one: the first is too short to reach the text.
    await page.mouse.move(g.dashes[4].x + 4, g.dashes[4].y);
    await frames(page, 2);
    // The title fades in: read it once it has settled.
    await expect.poll(() => ruler(page).evaluate((nav) =>
      getComputedStyle(nav.querySelectorAll<HTMLElement>('.moss-contents-ruler-label')[4]).opacity)).toBe('1');
    const opened = await ruler(page).evaluate((nav) => {
      const label = nav.querySelectorAll<HTMLElement>('.moss-contents-ruler-label')[4];
      const s = getComputedStyle(label);
      return { right: label.getBoundingClientRect().right, opacity: s.opacity, bg: s.backgroundColor };
    });
    expect(opened.right, 'the open title reaches over the text').toBeGreaterThan(g.textLeft);
    expect(opened.opacity).toBe('1');
    expect(opened.bg, 'on an opaque ground').not.toMatch(/^transparent$|rgba\(.*, 0\)$/);
    await page.mouse.move(0, 0);

    // A centred column at 768 leaves the dashes too little room: the contents
    // button, in the returning row, is the list there.
    await resize(page, 768, 720);
    await expect(ruler(page)).toBeHidden();
    expect(await page.evaluate(() => document.querySelector<HTMLElement>('body > header')!.dataset.ruler)).toBe('off');
  });

  // The header redesign's accepted widths are 390, 768, 1100 and 1440. A default page keeps its
  // titles beside the text at 1100, and where they must open over it (1000) the ruler stays up
  // with its dashes two gutters clear, so the returning row never takes the contents button.
  for (const [width, expected] of [[1100, 'beside'], [1000, 'over']] as const) {
    test(`at ${width}px the ruler is ${expected} the text and the returning row has no contents button`, async ({ page }) => {
      await open(page, width, 720);
      await intoArticle(page);
      const g = await geometry(page);
      const state = await ruler(page).evaluate((el) =>
        (el as HTMLElement).hidden ? 'off' : el.hasAttribute('data-over') ? 'over' : 'beside');
      expect(state).toBe(expected);
      if (expected === 'beside') {
        expect(g.textLeft - 24 - g.labels[0].left, 'the titles have at least 96px').toBeGreaterThanOrEqual(96);
      } else {
        expect(g.textLeft - g.list.right, 'the dashes stand 48px clear of the text').toBeGreaterThanOrEqual(48);
      }
      await page.evaluate(() => window.scrollBy(0, -120));
      await frames(page);
      await expect.poll(() => isAway(page)).toBe(false);
      const row = await page.evaluate(() => {
        const el = document.querySelector<HTMLElement>('body > header')!;
        return { ruler: el.dataset.ruler, sections: el.querySelector<HTMLElement>('.moss-nav-island-sections')!.checkVisibility() };
      });
      expect(row).toEqual({ ruler: 'on', sections: false });
    });
  }

  test('faded at the top over the cover, shown mid-article and to the foot of the page', async ({ page }) => {
    await open(page, 1600, 900);
    await expect.poll(() => isAway(page)).toBe(true);
    const opacity = () => ruler(page).evaluate((el) => getComputedStyle(el).opacity);
    await expect.poll(opacity).toBe('0');

    await intoArticle(page);
    await expect.poll(opacity).toBe('1');

    await scrollTo(page, await page.evaluate(() => document.documentElement.scrollHeight));
    const past = await page.evaluate(
      () => (document.querySelector('main article') ?? document.querySelector('main'))!.getBoundingClientRect().bottom < window.innerHeight * 0.5,
    );
    expect(past, 'the fixture can scroll the article above the middle').toBe(true);
    await expect.poll(opacity).toBe('1');
  });

  test('faded is not removed: its links stay in the tab order, and focus brings it back', async ({ page }) => {
    await open(page, 1600, 900);
    // Focus the last link in the article (which scrolls to it), then scroll back
    // to the top, so the ruler is faded while the key press happens. The ruler
    // follows `main` in the document, so the key after that link is the
    // ruler's first.
    // A heading's link has no width, so Playwright's :visible leaves it out.
    await page.locator('main').evaluate((main) => {
      [...main.querySelectorAll<HTMLElement>('a[href], button')].filter((el) => el.checkVisibility({ visibilityProperty: true })).at(-1)!.focus();
    });
    await scrollTo(page, 0);
    await expect.poll(() => isAway(page)).toBe(true);
    // Safari tabs to links only with Option held (its default preference);
    // chromium tabs to them plainly.
    await page.keyboard.press(test.info().project.name === 'webkit' ? 'Alt+Tab' : 'Tab');
    // The labels fade in over 150ms, so wait for them rather than sample once.
    await expect
      .poll(() =>
        page.evaluate(() => {
          const el = document.activeElement as HTMLElement;
          const label = el.querySelector('.moss-contents-ruler-label') as HTMLElement | null;
          return !!label && getComputedStyle(label).visibility === 'visible' && getComputedStyle(label).opacity === '1';
        }),
      )
      .toBe(true);
    const focused = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement;
      const outline = getComputedStyle(el);
      return {
        inRuler: !!el.closest('.moss-contents-ruler'),
        away: document.querySelector('.moss-contents-ruler')!.hasAttribute('data-away'),
        outlineWidth: outline.outlineWidth,
        outlineStyle: outline.outlineStyle,
      };
    });
    expect(focused.inRuler).toBe(true);
    expect(focused.away).toBe(false);
    expect(focused.outlineStyle).not.toBe('none');
    expect(focused.outlineWidth).toBe('2px');
  });

  test('under reduced motion it has no transitions', async ({ holder }) => {
    const context = await holder.newContext({ reducedMotion: 'reduce', viewport: { width: 1600, height: 900 } });
    const page = await newPage(context);
    await page.goto(ARTICLE);
    await page.waitForSelector('.moss-contents-ruler', { state: 'attached' });
    const durations = await page.evaluate(() =>
      ['.moss-contents-ruler', '.moss-contents-ruler-dash', '.moss-contents-ruler-label'].map((s) =>
        getComputedStyle(document.querySelector(s)!).transitionDuration,
      ),
    );
    expect(durations.map((d) => d.split(',').every((x) => parseFloat(x) === 0))).toEqual([true, true, true]);
    await context.close();
  });
});

test.describe('across a morph', () => {
  test('exactly one ruler remains and it lists the new page', async ({ page }) => {
    await open(page, 1600, 900);
    await intoArticle(page);
    expect(await page.locator('.moss-contents-ruler').count()).toBe(1);

    const morphTo = (path: string) =>
      page.evaluate(async (url) => {
        const html = await (await fetch(url)).text();
        const next = new DOMParser().parseFromString(html, 'text/html');
        // Only `main` and the header change, as a preview morph leaves the rest
        // of the document in place — the ruler sits outside both.
        document.querySelector('main')!.replaceWith(next.querySelector('main')!);
        document.querySelector('body > header')!.replaceWith(next.querySelector('body > header')!);
        window.scrollTo(0, 0);
        document.dispatchEvent(new CustomEvent('moss-morph-patched'));
      }, path);
    const titles = () => page.$$eval('.moss-contents-ruler a', (as) => as.map((a) => a.getAttribute('aria-label')));

    await morphTo(SHORT);
    await frames(page);
    expect(await page.locator('.moss-contents-ruler').count()).toBe(1);
    expect(await titles()).toEqual(SHORT_SECTIONS);

    await morphTo(ARTICLE);
    await frames(page);
    expect(await page.locator('.moss-contents-ruler').count()).toBe(1);
    expect(await titles()).toEqual(SECTIONS);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true });

  test('the sections panel ends long titles in an ellipsis, each row holding its whole title', async ({ page }) => {
    await page.goto(ARTICLE);
    await page.waitForSelector('.moss-nav-island-sections', { state: 'attached' });
    await page.evaluate(() => document.fonts.ready);
    await jumpTo(page, 3);
    await scrollTo(page, (await page.evaluate(() => window.scrollY)) + 80);
    await scrollTo(page, (await page.evaluate(() => window.scrollY)) - 80);
    await page.waitForFunction(() => document.querySelector('body > header')?.getAttribute('data-row') === 'shown');
    await page.tap('.moss-nav-island-sections');
    await expect(page.locator('[data-island-menu="sections"]')).toBeVisible();
    const rows = await page.$$eval('[data-island-menu="sections"] a', (as) =>
      as.map((a) => ({ text: a.textContent ?? '', cut: a.scrollWidth > a.clientWidth, ellipsis: getComputedStyle(a).textOverflow })),
    );
    expect(rows.map((row) => row.text)).toEqual(SECTIONS);
    rows.forEach((row, i) => expect(row.ellipsis, `row ${i}`).toBe('ellipsis'));
    for (const long of [LONG_CJK_TITLE, LONG_LATIN_TITLE]) {
      expect(rows[SECTIONS.indexOf(long)].cut, `${long} is cut`).toBe(true);
    }
  });

  test('the row stays inside the screen, folds, and the button is its glyph under its own label', async ({ page }) => {
    await page.goto(ARTICLE);
    await page.waitForSelector('.moss-nav-island-sections', { state: 'attached' });
    await page.evaluate(() => document.fonts.ready);
    await expect(page.locator('.moss-contents-ruler')).toBeHidden();

    const state = () =>
      page.evaluate(() => {
        const row = document.querySelector('body > header > .main-nav')!.getBoundingClientRect();
        const button = document.querySelector('.moss-nav-island-sections') as HTMLElement;
        return {
          innerWidth: window.innerWidth,
          scrollWidth: document.documentElement.scrollWidth,
          rowRight: row.right,
          folded: !(document.querySelector('body > header .moss-breadcrumb-more') as HTMLElement).hidden,
          text: (button.textContent ?? '').trim(),
          visible: button.checkVisibility(),
        };
      });

    for (const k of [1, 4]) {
      await jumpTo(page, k);
      await scrollTo(page, (await page.evaluate(() => window.scrollY)) + 80);
      await scrollTo(page, (await page.evaluate(() => window.scrollY)) - 80);
      await page.waitForFunction(() => document.querySelector('body > header')?.getAttribute('data-row') === 'shown');
      const s = await state();
      expect(s.innerWidth).toBe(390);
      expect(s.scrollWidth).toBeLessThanOrEqual(390);
      expect(s.rowRight).toBeLessThanOrEqual(390);
      expect(s.folded, 'the deep trail folds').toBe(true);
      expect({ text: s.text, visible: s.visible }, 'the glyph alone, no section name beside it').toEqual({ text: '', visible: true });
      await expect(page.locator('.moss-nav-island-sections')).toHaveAccessibleName('Sections on this page');
    }
  });
});

test.describe('the row on a window with no ruler', () => {
  test('the sections panel leads every row with a dash: darker once read, 2px and accented for the current one, never bold', async ({ page }) => {
    await open(page, 900, 800);
    await jumpTo(page, 5);
    await scrollTo(page, (await page.evaluate(() => window.scrollY)) + 120);
    await scrollTo(page, (await page.evaluate(() => window.scrollY)) - 120);
    await page.waitForFunction(() => document.querySelector('body > header')?.getAttribute('data-row') === 'shown');
    await page.click('.moss-nav-island-sections');
    await expect(page.locator('[data-island-menu="sections"]')).toBeVisible();

    const rows = await page.$$eval('[data-island-menu="sections"] a', (as) =>
      as.map((a) => {
        const dash = getComputedStyle(a, '::before');
        const label = a.getBoundingClientRect();
        return {
          current: a.getAttribute('aria-current') === 'true',
          read: a.hasAttribute('data-read'),
          width: dash.width,
          height: dash.height,
          opacity: dash.opacity,
          dashColor: dash.backgroundColor,
          weight: getComputedStyle(a).fontWeight,
          color: getComputedStyle(a).color,
          // The text starts to the right of the dash, which ends at 14 + 18.
          textStart: (() => {
            const range = document.createRange();
            range.selectNodeContents(a);
            return range.getBoundingClientRect().left - label.left;
          })(),
        };
      }),
    );
    const current = rows.findIndex((r) => r.current);
    expect(current).toBe(5);
    rows.forEach((r, i) => {
      expect(r.weight, `row ${i} is not bold`).toBe(rows[0].weight);
      expect(r.textStart, `row ${i} text clears the longest dash`).toBeGreaterThanOrEqual(32);
      expect(r.textStart, `row ${i} text lines up with the others`).toBeCloseTo(rows[0].textStart, 0);
      if (i < current) {
        expect([r.width, r.height, r.opacity], `read row ${i}`).toEqual(['18px', '1px', '0.9']);
      } else if (i > current) {
        expect([r.width, r.height, r.opacity], `unread row ${i}`).toEqual(['18px', '1px', '0.45']);
      }
    });
    expect([rows[current].width, rows[current].height, rows[current].opacity]).toEqual(['18px', '2px', '1']);
    expect(rows[current].dashColor, 'the current dash is the accent').not.toBe(rows[0].dashColor);
    expect(rows[current].color, 'the current label is the full text colour').not.toBe(rows[0].color);
  });
});

test.describe('two heading levels', () => {
  const rows = (page: Page) =>
    page.$$eval('.moss-contents-ruler li', (items) =>
      items.map((li) => {
        const a = li.querySelector('a')!;
        const dash = a.querySelector('.moss-contents-ruler-dash')!.getBoundingClientRect();
        const label = a.querySelector('.moss-contents-ruler-label')!.getBoundingClientRect();
        return {
          shown: getComputedStyle(li).display !== 'none',
          sub: a.hasAttribute('data-sub'),
          current: a.getAttribute('aria-current') === 'true',
          title: a.getAttribute('aria-label'),
          top: a.getBoundingClientRect().top,
          dash: dash.width,
          dashLeft: dash.left,
          labelLeft: label.left,
        };
      }),
    );
  const titles = LEVELS.flatMap(([section, subs]) => [section, ...subs]);

  test('a section dash is 18px and a sub-section 8px; open, a sub-section steps in 12px and no row moves down', async ({ page }) => {
    await open(page, 1440, 900, LEVELS_PAGE);
    await page.evaluate(() => document.querySelectorAll<HTMLElement>('main h3[id]')[1].scrollIntoView({ block: 'start' }));
    await frames(page);
    await expect.poll(() => isAway(page)).toBe(false);

    const closed = await rows(page);
    expect(closed.map((r) => r.title), 'sections and sub-sections, the deeper level left out').toEqual(titles);
    for (const r of closed) {
      expect(r.shown).toBe(true);
      expect(r.dash, r.title!).toBeCloseTo(r.sub ? 8 : 18, 0);
    }
    expect(closed.findIndex((r) => r.current), 'the current row is the sub-section read').toBe(2);
    expect(closed[2].dash, 'the current dash keeps its level').toBeCloseTo(8, 0);

    await page.mouse.move(closed[0].dashLeft + 4, closed[0].top + 12);
    await frames(page, 12);
    const opened = await rows(page);
    opened.forEach((r, i) => {
      expect(r.top, `row ${i} keeps its top`).toBeCloseTo(closed[i].top, 0);
      const step = r.sub ? 12 : 0;
      expect(r.dashLeft - closed[i].dashLeft, `row ${i} dash`).toBeCloseTo(step, 0);
      expect(r.labelLeft - opened[0].labelLeft, `row ${i} title`).toBeCloseTo(step, 0);
    });
  });

  test('where the whole list does not fit, the sub-sections go and the current row is their section', async ({ page }) => {
    await open(page, 1440, 340, LEVELS_PAGE);
    await page.evaluate(() => document.querySelectorAll<HTMLElement>('main h3[id]')[4].scrollIntoView({ block: 'start' }));
    await frames(page);
    await expect.poll(() => isAway(page)).toBe(false);
    const list = await rows(page);
    expect(list.filter((r) => r.shown).map((r) => r.title)).toEqual(LEVELS.map(([section]) => section));
    expect(list.find((r) => r.current)?.title).toBe('Fish market');
    expect(await page.locator('.moss-nav-island-sections').isVisible(), 'the ruler is the list, not the button').toBe(false);
  });
});

test.describe('on a 330px window', () => {
  test.use({ viewport: { width: 330, height: 800 }, isMobile: true, hasTouch: true });

  test('the path fits beside the controls in the row', async ({ page }) => {
    await page.goto(ARTICLE);
    await page.waitForSelector('.moss-nav-island-sections', { state: 'attached' });
    await scrollTo(page, 3000);
    await scrollTo(page, 2900);
    await page.waitForFunction(() => document.querySelector('body > header')?.getAttribute('data-row') === 'shown');
    const m = await page.evaluate(() => {
      const trail = document.querySelector('body > header .nav-left') as HTMLElement;
      const end = trail.getBoundingClientRect().right;
      const shown = [...trail.querySelectorAll<HTMLElement>('*')].filter((c) => c.getClientRects().length > 0);
      return {
        overflow: Math.max(...shown.map((c) => c.getBoundingClientRect().right)) - end,
        scrollWidth: document.documentElement.scrollWidth,
      };
    });
    expect(m.overflow).toBeLessThanOrEqual(1);
    expect(m.scrollWidth).toBeLessThanOrEqual(330);
  });
});

test.describe('on a touch screen wide enough for the ruler', () => {
  test.use({ viewport: { width: 1280, height: 800 }, isMobile: true, hasTouch: true });

  test('the first tap opens the labels, the second follows the link', async ({ page }) => {
    await page.goto(ARTICLE);
    await page.waitForSelector('.moss-contents-ruler', { state: 'attached' });
    await page.evaluate(() => document.fonts.ready);
    await frames(page);
    expect(await page.evaluate(() => matchMedia('(hover: hover)').matches), 'the profile has no hover').toBe(false);
    await jumpTo(page, 5);
    await expect.poll(() => isAway(page)).toBe(false);

    const g = await geometry(page);
    const k = 8;
    const labelVisible = () =>
      page.evaluate(
        () => getComputedStyle(document.querySelector('.moss-contents-ruler-label')!).visibility === 'visible',
      );
    expect(await labelVisible()).toBe(false);

    const before = await page.evaluate(() => location.hash);
    await page.touchscreen.tap(g.dashes[k].x + 4, g.dashes[k].y);
    await frames(page);
    expect(await labelVisible(), 'first tap opens the labels').toBe(true);
    expect(await page.evaluate(() => location.hash), 'and does not follow the link').toBe(before);

    await page.touchscreen.tap(g.dashes[k].x + 4, g.dashes[k].y);
    await frames(page);
    expect(await page.evaluate(() => decodeURIComponent(location.hash.slice(1)))).toBe(g.ids[k]);
  });
});

/** What `contents: pictures` leaves alone: at rest it is the plain ruler. */
test.describe('a page that does not ask for pictures', () => {
  test('is unchanged: titles hidden at rest, no pictures, no data-contents', async ({ page }) => {
    await open(page, 1280, 720);
    await intoArticle(page);
    expect(await page.evaluate(() => document.body.dataset.contents)).toBeUndefined();
    expect(await ruler(page).getAttribute('data-contents')).toBeNull();
    const r = await page.$$eval('.moss-contents-ruler a', (as) =>
      as.map((a) => ({
        label: getComputedStyle(a.querySelector('.moss-contents-ruler-label')!).visibility,
        pic: a.querySelector('.moss-contents-ruler-pic'),
      })),
    );
    expect(r.every((row) => row.label === 'hidden' && row.pic === null)).toBe(true);
  });
});

test.describe('the sections panel of a page with pictures in its contents', () => {
  test.use({ viewport: { width: 390, height: 800 }, isMobile: true, hasTouch: true });

  test('shows the same pictures, and every title starts in one column', async ({ page }) => {
    await page.goto(OPEN);
    await page.waitForSelector('.moss-nav-island-sections', { state: 'attached' });
    await page.evaluate(() => document.fonts.ready);
    await jumpTo(page, 2);
    await scrollTo(page, (await page.evaluate(() => window.scrollY)) + 80);
    await scrollTo(page, (await page.evaluate(() => window.scrollY)) - 80);
    await page.waitForFunction(() => document.querySelector('body > header')?.getAttribute('data-row') === 'shown');
    await page.tap('.moss-nav-island-sections');
    await expect(page.locator('[data-island-menu="sections"]')).toBeVisible();

    const panel = () =>
      page.$$eval('[data-island-menu="sections"] a', (as) =>
        as.map((a) => {
          const img = a.querySelector('img');
          const title = a.querySelector('.moss-nav-island-section-title') ?? a;
          const range = document.createRange();
          range.selectNodeContents(title);
          return {
            text: a.getAttribute('aria-label') ?? title.textContent,
            img: img && { loaded: img.complete && img.naturalWidth > 0, size: img.getBoundingClientRect().width },
            textLeft: range.getBoundingClientRect().left,
            fits: a.scrollWidth <= a.clientWidth,
          };
        }),
      );
    await expect.poll(async () => (await panel()).filter((row) => row.img?.loaded).length).toBe(3);
    const rows = await panel();
    expect(rows.map((row) => row.text)).toEqual(OPEN_SECTIONS);
    rows.forEach((row, i) => {
      expect(row.img !== null, `row ${i} has a picture iff its section has an image`).toBe(OPEN_WITH_IMAGE[i]);
      expect(row.textLeft, `title ${i} lines up`).toBeCloseTo(rows[0].textLeft, 0);
      expect(row.fits, `row ${i} fits`).toBe(true);
    });
  });
});

/** The home page has no breadcrumb trail, which once kept the contents off it:
 *  with the key, the header returns on every page, and so do the contents. */
test.describe('the home page', () => {
  test('without the field gets the plain ruler, with no pictures', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto(HOME);
    await page.evaluate(() => document.fonts.ready);
    await frames(page);
    expect(await page.locator('.moss-contents-ruler').count()).toBe(1);
    expect(await ruler(page).getAttribute('data-contents')).not.toBe('pictures');
    expect(await page.locator('.moss-contents-ruler-pic').count()).toBe(0);
  });

  test('with the field gets the ruler with a picture for each section that has an image, titles hidden at rest', async ({ page }) => {
    await open(page, 1280, 800, OPEN_HOME);
    await jumpTo(page, 1);
    await expect.poll(() => isAway(page)).toBe(false);
    expect(await ruler(page).getAttribute('data-contents')).toBe('pictures');
    const r = await page.$$eval('.moss-contents-ruler a', (as) =>
      as.map((a) => ({
        text: a.getAttribute('aria-label'),
        visible: getComputedStyle(a.querySelector('.moss-contents-ruler-label')!).visibility,
        pic: a.querySelector('.moss-contents-ruler-pic img') !== null,
      })),
    );
    expect(r.map((row) => row.text)).toEqual(OPEN_SECTIONS);
    expect(r.map((row) => row.pic)).toEqual(OPEN_WITH_IMAGE);
    expect(r.every((row) => row.visible === 'hidden')).toBe(true);
  });

  for (const height of [700, 1000])
  test(`at ${height}px tall the list comes up when the first section reaches its own top, not before`, async ({ page }) => {
    await open(page, 1280, height, OPEN_HOME);
    // An opening tall enough to leave the first section below the window's foot.
    await page.evaluate(() => {
      document.querySelector('main')!.insertAdjacentHTML('afterbegin', '<div style="block-size:1400px"></div>');
    });
    await frames(page);
    const place = async (offset: number) => {
      await page.evaluate((off) => {
        const list = document.querySelector('.moss-contents-ruler ol')!.getBoundingClientRect();
        const first = document.querySelector('main h2[id]')!.getBoundingClientRect();
        scrollTo(0, scrollY + first.top - (list.top + off));
      }, offset);
      await frames(page);
    };
    // Heading 30px below the list's top: the list is still away, though the heading is in the window.
    await place(30);
    await expect.poll(() => isAway(page)).toBe(true);
    await place(-30);
    await expect.poll(() => isAway(page)).toBe(false);
  });

  test.describe('on a phone', () => {
    test.use({ viewport: { width: 390, height: 800 }, isMobile: true, hasTouch: true });

    test('with the field gets the sections panel with pictures', async ({ page }) => {
      await page.goto(OPEN_HOME);
      await page.waitForSelector('.moss-nav-island-sections', { state: 'attached' });
      await page.evaluate(() => document.fonts.ready);
      await jumpTo(page, 2);
      await scrollTo(page, (await page.evaluate(() => window.scrollY)) + 80);
      await scrollTo(page, (await page.evaluate(() => window.scrollY)) - 80);
      await page.waitForFunction(() => document.querySelector('body > header')?.getAttribute('data-row') === 'shown');
      await page.tap('.moss-nav-island-sections');
      await expect(page.locator('[data-island-menu="sections"]')).toBeVisible();
      const rows = await page.$$eval('[data-island-menu="sections"] a', (as) =>
        as.map((a) => ({ text: a.getAttribute('aria-label') ?? a.textContent, pic: a.querySelector('img') !== null })),
      );
      expect(rows.map((row) => row.text)).toEqual(OPEN_SECTIONS);
      expect(rows.map((row) => row.pic)).toEqual(OPEN_WITH_IMAGE);
    });
  });
});

test('a page is never shifted and carries no inline style on the body', async ({ page }) => {
  await open(page, 1280, 720);
  expect(await page.evaluate(() => document.body.getAttribute('style'))).toBeNull();
  expect(await page.evaluate(() => getComputedStyle(document.body).paddingLeft)).toBe('0px');
});
