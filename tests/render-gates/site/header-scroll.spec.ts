/**
 * The header that returns as a row: below the top, the header's own
 * `.main-nav` turns into a fixed row of 48 px on any scroll up while the
 * header keeps its height in the flow, so the page never moves.
 *
 * Fixture: playwright/header-scroll.config.ts → tests/e2e/helpers/header-scroll-site.ts
 * Run via: bash scripts/render-gates.sh header-scroll
 */
import { test, expect, type Page } from '../../support/browser-test';
import { gatePort } from '../../../playwright/gate-ports';
import { COVER_PATH, PATH_PAGE, SHAPE_LANGS, SHAPE_PAGE, TARGET_ID, TRAIL_PAGE, TRANSLATED_PAGE } from '../../e2e/helpers/header-scroll-site';

const WIDTHS = [390, 768, 1100, 1440];
const STICKY = `http://localhost:${gatePort('header-scroll:sticky')}`;
const HOSTILE = `http://localhost:${gatePort('header-scroll:hostile')}`;
const TRAIL = `http://localhost:${gatePort('header-scroll:trail')}${TRAIL_PAGE}`;

async function open(page: Page, path: string, width = 1100): Promise<void> {
  await page.setViewportSize({ width, height: 800 });
  await page.goto(path);
  await page.evaluate(() => document.fonts.ready);
  await settle(page);
}

/** Two frames and the 0.2 s slide. */
async function settle(page: Page): Promise<void> {
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
  await page.waitForTimeout(300);
}

async function scrollTo(page: Page, y: number): Promise<void> {
  await page.evaluate((to) => window.scrollTo(0, to), y);
  await settle(page);
}

const row = (page: Page) => page.evaluate(() => document.querySelector('body > header')?.getAttribute('data-row') ?? null);
/** The top of `main` in the page, not the window. */
const mainTop = (page: Page) => page.evaluate(() => document.querySelector('main')!.getBoundingClientRect().top + window.scrollY);
const navBox = (page: Page) =>
  page.evaluate(() => {
    const nav = document.querySelector('body > header > .main-nav')!;
    const r = nav.getBoundingClientRect();
    return { top: r.top, height: r.height, bottom: r.bottom, position: getComputedStyle(nav).position };
  });

for (const width of WIDTHS) {
  test.describe(`at ${width}`, () => {
    for (const path of ['/', PATH_PAGE, COVER_PATH]) {
      test(`${path}: the page doesn't move, and the row is one line of 48 px`, async ({ page }) => {
        await open(page, path, width);
        expect(await row(page)).toBeNull();
        const atTop = await mainTop(page);
        await scrollTo(page, 1400);
        expect(await row(page)).toBe('hidden');
        expect(await mainTop(page)).toBeCloseTo(atTop, 1);
        await scrollTo(page, 1380);
        expect(await row(page)).toBe('shown');
        expect(await mainTop(page)).toBeCloseTo(atTop, 1);
        const box = await navBox(page);
        expect(box.position).toBe('fixed');
        expect(box.top).toBeCloseTo(0, 0);
        expect(box.height).toBeCloseTo(48, 0);
        const past = await page.evaluate(() => {
          const right = document.querySelector('body > header .nav-content')!.getBoundingClientRect().right;
          return [...document.querySelectorAll('body > header .main-nav :is(a, button)')]
            .filter((e) => e.getClientRects().length && !e.closest('[hidden], .moss-nav-island-menu, .nav-links.mobile-open'))
            .some((e) => e.getBoundingClientRect().right > right + 13);
        });
        expect(past).toBe(false);
        await page.setViewportSize({ width: width + 37, height: 760 });
        await settle(page);
        expect(await row(page)).toBe('shown');
        await page.setViewportSize({ width, height: 800 });
        await settle(page);
        expect(await mainTop(page)).toBeCloseTo(atTop, 1);
      });
    }

    test('a theme that fights the row still gets one row of 48 px, fixed, with readable ink; the phone has no menu button', async ({ page }) => {
      await open(page, `${HOSTILE}/`, width);
      const atTop = await mainTop(page);
      await scrollTo(page, 1400);
      await scrollTo(page, 1380);
      expect(await row(page)).toBe('shown');
      const box = await navBox(page);
      expect(box.position).toBe('fixed');
      expect(box.top).toBeCloseTo(0, 0);
      expect(box.height).toBeCloseTo(48, 0);
      expect(await mainTop(page)).toBeCloseTo(atTop, 1);
      expect(await page.locator('body > header .mobile-menu-button').count()).toBe(0);
      await expect(page.locator('body > header .nav-search-btn')).toBeVisible();
      // The theme's 5rem logo is held to the row.
      const logo = await page.locator('body > header .site-logo').boundingBox();
      expect(logo).not.toBeNull();
      expect(logo!.y).toBeGreaterThanOrEqual(0);
      expect(logo!.y + logo!.height).toBeLessThanOrEqual(48.5);
      const ratio = await page.evaluate(() => {
        const rgb = (c: string) => c.match(/[\d.]+/g)!.slice(0, 3).map(Number);
        const lum = (c: string) => {
          const [r, g, b] = rgb(c).map((v) => {
            const s = v / 255;
            return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
          });
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        const ink = lum(getComputedStyle(document.querySelector('body > header .site-name')!).color);
        const ground = lum(getComputedStyle(document.querySelector('body > header > .main-nav')!).backgroundColor);
        return (Math.max(ink, ground) + 0.05) / (Math.min(ink, ground) + 0.05);
      });
      expect(ratio).toBeGreaterThanOrEqual(4.5);
    });
  });
}

/** Check 2: one row of 48 px for a menu, a path and both, in three languages
 *  and four widths. Nothing passes the column's end; what leaves, leaves in
 *  order (languages and theme, then the menu words, then the path's middle);
 *  search never leaves; the page's word keeps 7em or all it has. The last
 *  target may reach 12 px past the column, its icon ending with the text. The path
 *  alone is the path page with its menu cut from the response. */
for (const lang of SHAPE_LANGS) {
  const base = `http://localhost:${gatePort(`header-scroll:${lang}`)}`;
  for (const shape of ['menu', 'path', 'both'] as const) {
    test(`${lang}, ${shape}: one row at 320, 390, 768 and 1440, folding in order`, async ({ page }) => {
      if (shape === 'path') {
        await page.route(`${base}${SHAPE_PAGE}`, async (route) => {
          const res = await route.fetch();
          const body = (await res.text()).replace(/<div class="nav-links"[^>]*>[\s\S]*?<\/div>/, '');
          await route.fulfill({ response: res, body });
        });
      }
      for (const width of [320, 390, 768, 1440]) {
        await open(page, `${base}${shape === 'menu' ? '/' : SHAPE_PAGE}`, width);
        await scrollTo(page, 1400);
        await scrollTo(page, 1380);
        expect(await row(page), `${width}`).toBe('shown');
        const box = await navBox(page);
        expect(box.height, `${width}`).toBeCloseTo(48, 0);
        const r = await page.evaluate(() => {
          const header = document.querySelector('body > header')!;
          const content = header.querySelector<HTMLElement>('.nav-content')!;
          const end = content.getBoundingClientRect().right;
          const shown = (e: Element | null) => !!e && e.getClientRects().length > 0;
          const controls = [...header.querySelectorAll('.main-nav :is(a, button)')].filter((e) => shown(e) && !e.closest('[hidden], .moss-nav-island-menu, .nav-links.mobile-open'));
          const word = header.querySelector<HTMLElement>('.nav-left [aria-current=page]');
          const label = word?.querySelector<HTMLElement>('.breadcrumb-label');
          const em = word ? parseFloat(getComputedStyle(word).fontSize) : 16;
          return {
            fold: (header.getAttribute('data-fold') ?? '').split(' ').filter(Boolean),
            past: controls.some((e) => e.getBoundingClientRect().right > end + 13),
            overflow: content.scrollWidth > content.clientWidth + 13,
            more: shown(header.querySelector('.moss-breadcrumb-more')),
            search: shown(header.querySelector('.nav-search-btn')),
            menuWords: shown(header.querySelector('.nav-links a')),
            wordWidth: word ? word.getBoundingClientRect().width : null,
            wordNeeds: label ? Math.min(label.scrollWidth, 7 * em) : 0,
            name: shown(header.querySelector('.nav-left > .site-name')),
          };
        });
        const at = `${lang} ${shape} at ${width}`;
        expect(r.past, at).toBe(false);
        expect(r.overflow, at).toBe(false);
        expect(r.search, at).toBe(true);
        if (r.fold.includes('menu')) expect(r.fold, at).toContain('tools');
        if (r.more) expect(r.fold, at).toContain(shape === 'path' ? 'tools' : 'menu');
        if (shape !== 'menu') {
          expect(r.wordWidth, at).not.toBeNull();
          if (r.name) expect(r.wordWidth!, at).toBeGreaterThanOrEqual(r.wordNeeds - 1);
        }
        if (shape === 'path') expect(r.menuWords, at).toBe(false);
      }
    });
  }
}

test('a transform around the header holds no row, and the page is whole', async ({ page }) => {
  await open(page, `${HOSTILE}/`);
  await page.addStyleTag({ content: 'body { transform: translateZ(0); }' });
  const atTop = await mainTop(page);
  await scrollTo(page, 1400);
  await scrollTo(page, 1380);
  expect(await row(page)).toBeNull();
  expect(await mainTop(page)).toBeCloseTo(atTop, 1);
});

test('a theme with !important on the nav\'s position gets a true row or none', async ({ page }) => {
  await open(page, `${HOSTILE}/`);
  await page.addStyleTag({ content: 'header .main-nav { position: relative !important; }' });
  const atTop = await mainTop(page);
  await scrollTo(page, 1400);
  await scrollTo(page, 1380);
  const state = await row(page);
  if (state) {
    const box = await navBox(page);
    expect([box.position, Math.round(box.top), Math.round(box.height)]).toEqual(['fixed', 0, 48]);
  }
  expect(await mainTop(page)).toBeCloseTo(atTop, 1);
});

test('5 px of scroll does nothing, 6 px up shows it, 6 px down hides it, a reload in the middle starts hidden', async ({ page }) => {
  await open(page, '/');
  await scrollTo(page, 1400);
  expect(await row(page)).toBe('hidden');
  await scrollTo(page, 1395);
  expect(await row(page)).toBe('hidden');
  await scrollTo(page, 1389);
  expect(await row(page)).toBe('shown');
  // Measured from the turn at 1389, not from the last position.
  await scrollTo(page, 1392);
  await scrollTo(page, 1394);
  expect(await row(page)).toBe('shown');
  await scrollTo(page, 1395);
  expect(await row(page)).toBe('hidden');
  await page.reload();
  await settle(page);
  if ((await page.evaluate(() => window.scrollY)) > 0) expect(await row(page)).toBe('hidden');
});

test('focus: one search button, the same node across the change; Shift+Tab into the hidden row shows it', async ({ page, browserName }) => {
  await open(page, '/');
  expect(await page.locator('.nav-search-btn').count()).toBe(1);
  await page.locator('.nav-search-btn').focus();
  await page.evaluate(() => ((document.activeElement as HTMLElement & { mark?: number }).mark = 1));
  await scrollTo(page, 1400);
  await scrollTo(page, 1380);
  expect(await row(page)).toBe('shown');
  expect(await page.evaluate(() => (document.activeElement as HTMLElement & { mark?: number }).mark)).toBe(1);
  await page.evaluate(() => (document.activeElement as HTMLElement).blur());
  await scrollTo(page, 1800);
  expect(await row(page)).toBe('hidden');
  // The page's first link, next after the header in the focus order. It
  // stands at the top of the page: focus it where the reader is.
  await page.evaluate(() => document.querySelector<HTMLElement>('main a')!.focus({ preventScroll: true }));
  expect(await row(page)).toBe('hidden');
  // Safari's Tab reaches only fields; Option+Tab reaches links and buttons.
  await page.keyboard.press(browserName === 'webkit' ? 'Alt+Shift+Tab' : 'Shift+Tab');
  await settle(page);
  expect(await row(page)).toBe('shown');
  const inView = await page.evaluate(() => {
    const r = document.activeElement!.getBoundingClientRect();
    return document.querySelector('body > header')!.contains(document.activeElement) && r.top >= 0 && r.bottom <= 48;
  });
  expect(inView).toBe(true);
});

test('an anchor parks its heading clear of the row, from above and below', async ({ page }) => {
  await open(page, '/');
  for (const start of [0, 6000]) {
    await scrollTo(page, start);
    await page.evaluate((id) => document.getElementById(id)!.scrollIntoView(), TARGET_ID);
    await page.evaluate(() => window.scrollBy(0, -10));
    await settle(page);
    const { heading, rowBottom } = await page.evaluate((id) => ({
      heading: document.getElementById(id)!.getBoundingClientRect().top,
      rowBottom: document.querySelector('body > header > .main-nav')!.getBoundingClientRect().bottom,
    }), TARGET_ID);
    expect(heading).toBeGreaterThanOrEqual(Math.min(rowBottom, 48));
  }
});

/** Down past the header, then up: the row is shown. */
async function showRow(page: Page): Promise<void> {
  await scrollTo(page, 1400);
  await scrollTo(page, 1380);
  expect(await row(page)).toBe('shown');
}

test('the contents panel opens under the row, stays there while the page scrolls, scrolls inside when tall, and Escape gives focus back', async ({ page }) => {
  await open(page, '/', 390);
  await showRow(page);
  const button = page.locator('body > header .moss-nav-island-sections');
  const panel = page.locator('[data-island-menu="sections"]');
  await button.focus();
  await page.keyboard.press('Enter');
  await expect(panel).toBeVisible();
  const under = () =>
    page.evaluate(() => {
      const p = document.querySelector('[data-island-menu="sections"]')!.getBoundingClientRect();
      const r = document.querySelector('body > header > .main-nav')!.getBoundingClientRect();
      return { below: p.top >= r.bottom - 0.5, top: Math.round(p.top), inside: p.bottom <= innerHeight + 0.5 };
    });
  const first = await under();
  expect(first).toMatchObject({ below: true, inside: true });
  await page.evaluate(() => window.scrollBy(0, 400));
  await settle(page);
  expect(await row(page), 'an open panel keeps the row').toBe('shown');
  await expect(panel).toBeVisible();
  expect(await under()).toEqual(first);

  await page.setViewportSize({ width: 390, height: 150 });
  await settle(page);
  if (await panel.isVisible()) {
    const tall = await panel.evaluate((el) => ({ scrolls: el.scrollHeight > el.clientHeight, inside: el.getBoundingClientRect().bottom <= innerHeight + 0.5 }));
    expect(tall).toEqual({ scrolls: true, inside: true });
  } else {
    await button.focus();
    await page.keyboard.press('Enter');
    await expect(panel).toBeVisible();
    expect(await panel.evaluate((el) => ({ scrolls: el.scrollHeight > el.clientHeight, inside: el.getBoundingClientRect().bottom <= innerHeight + 0.5 }))).toEqual({ scrolls: true, inside: true });
  }
  await page.keyboard.press('Escape');
  await expect(panel).toBeHidden();
  await expect(button).toBeFocused();
});

// A themed masthead centres `.nav-links` in its row, which a fixed sheet must not inherit.
for (const [width, themed] of [[320, false], [768, false], [390, true]] as const) {
  test(`at ${width}${themed ? ', under a themed masthead,' : ''} the menu's sheet runs from the row's lower edge to the window's once the words fold`, async ({ page }) => {
    await open(page, '/', width);
    await showRow(page);
    await page.locator('body > header').evaluate((h, themed) => {
      if (themed) h.querySelector('.nav-content')!.setAttribute('data-nav-themed', '');
      // A menu of many words, so the row must fold them at any width.
      const links = h.querySelector('.nav-links')!;
      const word = links.querySelector('a')!;
      for (let i = 0; i < 12; i++) links.append(word.cloneNode(true));
      window.dispatchEvent(new Event('resize'));
    }, themed);
    await settle(page);
    await expect(page.locator('body > header')).toHaveAttribute('data-fold', /\bmenu\b/);
    await page.locator('body > header .mobile-menu-button').click();
    const sheet = await page.evaluate(() => {
      const el = document.querySelector<HTMLElement>('body > header .nav-links.mobile-open')!;
      const s = el.getBoundingClientRect();
      const r = document.querySelector('body > header > .main-nav')!.getBoundingClientRect();
      const word = el.querySelector('a')!.getBoundingClientRect();
      const start = s.left + parseFloat(getComputedStyle(el).paddingInlineStart);
      return { top: Math.abs(s.top - r.bottom), bottom: Math.abs(s.bottom - innerHeight), wordStart: Math.abs(word.left - start) };
    });
    expect(sheet.top).toBeLessThanOrEqual(1);
    expect(sheet.bottom).toBeLessThanOrEqual(1);
    expect(sheet.wordStart).toBeLessThanOrEqual(1);
  });
}

test('reduced motion: the row comes and goes without the slide', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await open(page, '/');
  await showRow(page);
  const durations = await page.evaluate(() => getComputedStyle(document.querySelector('body > header > .main-nav')!).transitionDuration);
  expect(durations.split(',').every((d) => parseFloat(d) === 0), durations).toBe(true);
  await scrollTo(page, 1800);
  expect(await row(page)).toBe('hidden');
});

test('without scripting the header scrolls away, the name and every menu word reachable, and no contents button', async ({ holder, baseURL }) => {
  const context = await holder.newContext({ javaScriptEnabled: false, baseURL, viewport: { width: 1100, height: 800 } });
  const page = await context.newPage();
  await page.goto('/');
  await expect(page.locator('body > header .site-name')).toBeVisible();
  await expect(page.locator('body > header .nav-links a', { hasText: 'Ledger' })).toBeVisible();
  await expect(page.locator('.moss-nav-island-sections')).toBeHidden();
  await page.evaluate(() => window.scrollTo(0, 1400));
  expect(await page.evaluate(() => document.querySelector('body > header')!.getBoundingClientRect().bottom)).toBeLessThanOrEqual(0);
  await context.close();
});

// The contents button is filled and opened only by script, so without one
// it would open nothing.
test('"sticky" without scripting keeps the header and shows no contents button', async ({ holder }) => {
  const context = await holder.newContext({ javaScriptEnabled: false, viewport: { width: 390, height: 800 } });
  const page = await context.newPage();
  await page.goto(`${STICKY}/`);
  await expect(page.locator('body > header .site-name')).toBeVisible();
  await expect(page.locator('body > header .moss-nav-island-sections')).toHaveCount(1);
  await expect(page.locator('body > header .moss-nav-island-sections')).toBeHidden();
  await context.close();
});

test('print: the row goes back into the flow and the header gives up its held height', async ({ page }) => {
  await open(page, '/');
  await showRow(page);
  await page.emulateMedia({ media: 'print' });
  const s = await page.evaluate(() => {
    const h = document.querySelector('body > header')!.getBoundingClientRect();
    const nav = document.querySelector('body > header > .main-nav')!;
    const n = nav.getBoundingClientRect();
    return { position: getComputedStyle(nav).position, inHeader: n.top >= h.top - 0.5 && n.bottom <= h.bottom + 0.5 };
  });
  expect(s).toEqual({ position: 'static', inHeader: true });
});

test('in a PDF of three pages or more, the header is on the first sheet only', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'page.pdf is Chromium only');
  await open(page, '/');
  await showRow(page);
  const href = await page.evaluate(() => (document.querySelector('body > header a[href="/"]') as HTMLAnchorElement).href);
  expect(await page.locator('main a[href="/"]').count(), "the name's link is the header's alone").toBe(0);
  const pdf = (await page.pdf({ format: 'A4' })).toString('latin1');
  // Each sheet the header is drawn on carries the name's link as an annotation.
  const pages = pdf.match(/\/Type\s*\/Page\b(?!s)/g)?.length ?? 0;
  const sheets = pdf.split(`/URI (${href})`).length - 1;
  expect(pages).toBeGreaterThanOrEqual(3);
  expect(sheets).toBe(1);
});

test('a vertical page gets no row', async ({ page }) => {
  await page.route('**/notes/long/', async (route) => {
    const response = await route.fetch();
    const body = (await response.text()).replace('<body', '<body style="writing-mode: vertical-rl"');
    await route.fulfill({ response, body });
  });
  await open(page, PATH_PAGE);
  for (const x of [-3000, -2900, 0]) {
    await page.evaluate((to) => window.scrollTo(to, 0), x);
    await settle(page);
    expect(await row(page)).toBeNull();
  }
});

// At 390, where no ruler stands beside the text to take the button's place.
test('"sticky" keeps the header whole, with the contents button and no row', async ({ page }) => {
  await open(page, `${STICKY}/`, 390);
  await scrollTo(page, 1400);
  await scrollTo(page, 1380);
  expect(await row(page)).toBeNull();
  expect(await page.evaluate(() => getComputedStyle(document.querySelector('body > header')!).position)).toBe('sticky');
  await expect(page.locator('body > header .moss-nav-island-sections')).toBeVisible();
});

// Fonts can finish loading after a morph has let the header go.
test('a header the script let go of keeps nothing the row wrote, even when the fonts load after', async ({ page }) => {
  await page.addInitScript(() => {
    let loaded!: () => void;
    const ready = new Promise<FontFaceSet>((r) => { loaded = () => r(document.fonts); });
    Object.defineProperty(document.fonts, 'ready', { get: () => ready });
    (window as unknown as { fontsLoaded: () => void }).fontsLoaded = loaded;
  });
  await page.setViewportSize({ width: 1100, height: 800 });
  await page.goto('/');
  await settle(page);
  await showRow(page);
  const written = () =>
    page.evaluate(() => {
      const header = document.querySelector<HTMLElement>('body > header')!;
      const props = [header.style, document.body.style, document.documentElement.style]
        .flatMap((style) => [...style])
        .filter((name) => name.startsWith('--moss-row-') || name.startsWith('--moss-nav-') || name === '--moss-header-height');
      return { row: header.getAttribute('data-row'), props };
    });
  // A morph to a page whose header stays where the build put it.
  await page.evaluate(() => {
    delete document.body.dataset.headerScroll;
    document.dispatchEvent(new CustomEvent('moss-morph-patched'));
  });
  expect.soft(await written()).toEqual({ row: null, props: [] });
  const rests = await page.evaluate(async () => {
    let count = 0;
    document.addEventListener('moss-header-rest', () => count++);
    (window as unknown as { fontsLoaded: () => void }).fontsLoaded();
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    return count;
  });
  expect.soft(rests).toBe(0);
  expect(await written()).toEqual({ row: null, props: [] });
});

/** The name's centre in the window, `null` when the header has no name shown. */
const nameCentre = (page: Page) =>
  page.evaluate(() => {
    const r = document.querySelector('body > header .site-name')!.getBoundingClientRect();
    return r.top + r.height / 2;
  });

test("check 3: the bounce past the page's end doesn't show the row", async ({ page }) => {
  await open(page, '/');
  const end = await page.evaluate(() => document.documentElement.scrollHeight - innerHeight);
  await scrollTo(page, end - 400);
  await scrollTo(page, end);
  expect(await row(page)).toBe('hidden');
  // A rubber band reports a position past the end, then settles back on it.
  await page.evaluate((end) => {
    for (const y of [end + 60, end + 30, end]) {
      Object.defineProperty(window, 'scrollY', { configurable: true, get: () => y });
      window.dispatchEvent(new Event('scroll'));
    }
    delete (window as { scrollY?: number }).scrollY;
  }, end);
  await settle(page);
  expect(await row(page)).toBe('hidden');
});

test("check 3: the name doesn't jump when the row is taken off near the top", async ({ page }) => {
  await open(page, '/');
  await showRow(page);
  // Walk up to the top in small steps; at the step where the row is taken
  // off, the name is where the row held it, within the step. On the way to
  // the top it moves at most twice the scroll, the steepest a part's path
  // takes (down first, to meet the header at rest).
  const step = 3;
  let before: number | null = null;
  let off = false;
  for (let y = 120; y >= 0; y -= step) {
    await page.evaluate((to) => window.scrollTo(0, to), y);
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    const state = await row(page);
    const centre = await nameCentre(page);
    if (state === null && !off) {
      expect(before, 'the row was shown on the way up').not.toBeNull();
      expect(Math.abs(centre - before!), `taken off at ${y}`).toBeLessThanOrEqual(step + 1);
      off = true;
    } else if (state !== null) {
      expect(off, `the row came back at ${y}`).toBe(false);
      expect(state).toBe('shown');
    } else {
      expect(Math.abs(centre - before!), `at ${y}`).toBeLessThanOrEqual(2 * step + 1);
    }
    before = centre;
  }
  expect(off, 'the row was taken off on the way to the top').toBe(true);
});

test('check 4: a mouse press on search, then Escape, then a scroll down hides the row', async ({ page }) => {
  await open(page, '/');
  await showRow(page);
  await page.locator('body > header .nav-search-btn').click();
  await page.keyboard.press('Escape');
  await settle(page);
  const y = await page.evaluate(() => window.scrollY);
  await scrollTo(page, y + 400);
  expect(await row(page)).toBe('hidden');
});

for (const width of [390, 768]) {
  test(`check 5: at ${width} the menu's sheet closes on Escape and gives focus back to its button`, async ({ page }) => {
    await open(page, '/', width);
    await showRow(page);
    await page.locator('body > header').evaluate((h) => {
      const links = h.querySelector('.nav-links')!;
      const word = links.querySelector('a')!;
      for (let i = 0; i < 12; i++) links.append(word.cloneNode(true));
      window.dispatchEvent(new Event('resize'));
    });
    await settle(page);
    const button = page.locator('body > header .mobile-menu-button');
    await button.click();
    await expect(page.locator('body > header .nav-links.mobile-open')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('body > header .nav-links.mobile-open')).toHaveCount(0);
    await expect(button).toBeFocused();
  });
}

/** The morph back into the header: every drawn place is a function of the
 *  scroll between the row's boxes and the header's at rest. */
const zoneOf = (page: Page) =>
  page.evaluate(() => {
    const h1 = document.querySelector('main > article h1')!;
    const range = document.createRange();
    range.selectNodeContents(h1);
    // A title stays in the row until its last line is out from under it.
    return [...range.getClientRects()].pop()!.bottom + window.scrollY - 48;
  });

async function frame(page: Page, y: number): Promise<void> {
  await page.evaluate((to) => new Promise((r) => { window.scrollTo(0, to); requestAnimationFrame(() => requestAnimationFrame(r)); }), y);
}

/** Up from the row in small steps, as a hand scrolls. */
async function walkUp(page: Page, from: number, to: number, step: number, each: (y: number) => Promise<void>): Promise<void> {
  for (let y = from; y >= to; y -= step) {
    await frame(page, y);
    await each(y);
  }
}

for (const [width, path] of [[1440, PATH_PAGE], [390, PATH_PAGE], [390, TRAIL]] as const) {
  test(`morph at ${width} on ${path}: the parts leave from the row and land at rest, and the page never moves`, async ({ page }) => {
    await open(page, path, width);
    await showRow(page);
    const zone = await zoneOf(page);
    await frame(page, Math.ceil(zone) + 2);
    expect(await row(page)).toBe('shown');
    const atRow = await nameCentre(page);
    await frame(page, Math.floor(zone) - 1);
    expect(await row(page)).toBeNull();
    expect(await page.locator('.moss-row-stand-in').count()).toBe(1);
    expect(Math.abs((await nameCentre(page)) - atRow)).toBeLessThanOrEqual(2);
    // Chromium's scroll anchoring must not move the page at the switch.
    expect(await page.evaluate(() => window.scrollY)).toBe(Math.floor(zone) - 1);
    await walkUp(page, Math.floor(zone) - 4, 1, 4, async (y) => {
      expect(await page.evaluate(() => window.scrollY), `at ${y}`).toBe(y);
    });
    await frame(page, 0);
    expect(await page.locator('.moss-row-stand-in').count()).toBe(0);
    expect(await page.evaluate(() => document.querySelector('body > header')!.getAnimations({ subtree: true }).length)).toBe(0);
  });
}

/** A part the row folds away (the language switch, the theme button) rides
 *  its neighbour while it fades; the shift that brings the neighbour to the
 *  row's end must not carry it past the window and make the page scroll
 *  sideways. */
for (const shape of ['menu', 'path'] as const) for (const width of [390, 768, 1100, 1280, 1440]) {
  test(`morph at ${width} on a translated page, ${shape}: no part drawn on the way widens the page`, async ({ page }) => {
    const url = `http://localhost:${gatePort('header-scroll:en')}${TRANSLATED_PAGE}`;
    if (shape === 'path') {
      await page.route(url, async (route) => {
        const res = await route.fetch();
        const body = (await res.text()).replace(/<div class="nav-links"[^>]*>[\s\S]*?<\/div>/, '');
        await route.fulfill({ response: res, body });
      });
    }
    await open(page, url, width);
    await showRow(page);
    const zone = await zoneOf(page);
    await frame(page, Math.ceil(zone) + 2);
    let morphed = false;
    await walkUp(page, Math.floor(zone) - 1, 0, 3, async (y) => {
      const s = await page.evaluate(() => {
        const w = document.documentElement.clientWidth;
        const past = [...document.querySelectorAll('body *')].filter((e) => e.getBoundingClientRect().right > w + 0.5);
        return {
          over: document.documentElement.scrollWidth - w,
          past: past.map((e) => `${e.tagName.toLowerCase()}.${[...e.classList].join('.')}`).join(' '),
          morph: document.querySelector('body > header')!.hasAttribute('data-row-morph'),
        };
      });
      morphed ||= s.morph;
      expect(s.over, `at ${y}: ${s.past}`).toBeLessThanOrEqual(0);
    });
    expect(morphed).toBe(true);
  });
}

test('morph: the row\'s word and the page title are never drawn at once', async ({ page }) => {
  await open(page, PATH_PAGE, 1440);
  await showRow(page);
  const zone = await zoneOf(page);
  await frame(page, Math.ceil(zone) + 2);
  let both = 0;
  let titleSeen = false;
  await walkUp(page, Math.floor(zone) - 1, 1, 1, async (y) => {
    const o = await page.evaluate(() => ({
      word: Number(getComputedStyle(document.querySelector('.moss-row-stand-in [data-row-word]')!).opacity),
      title: Number(getComputedStyle(document.querySelector('main > article h1')!).opacity),
    }));
    if (Math.min(o.word, o.title) > 0.02) both++;
    if (o.title > 0.98) titleSeen = true;
    void y;
  });
  expect(both).toBe(0);
  expect(titleSeen).toBe(true);
});

test('morph at 390: the folders folded into … travel out of it, not from above', async ({ page }) => {
  const base = `http://localhost:${gatePort('header-scroll:en')}`;
  await open(page, `${base}${SHAPE_PAGE}`, 390);
  await showRow(page);
  const more = await page.evaluate(() => {
    const r = document.querySelector('body > header .moss-breadcrumb-more')!.getBoundingClientRect();
    return r.width ? { x: r.left, c: r.top + r.height / 2 } : null;
  });
  expect(more, 'the row folds the path into …').not.toBeNull();
  const zone = await zoneOf(page);
  const folded = () =>
    page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>('body > header .nav-left > [data-trail-crumb]')]
        .filter((e) => e.getClientRects().length && Number(getComputedStyle(e).opacity) < 1)
        .map((e) => { const r = e.getBoundingClientRect(); return { x: r.left, c: r.top + r.height / 2 }; }));
  await frame(page, Math.ceil(zone) + 2);
  await frame(page, Math.floor(zone) - 1);
  const start = await folded();
  expect(start.length).toBeGreaterThan(0);
  // As one line from `…`: the first where `…` is, the rest after it.
  for (const p of start) {
    expect(Math.abs(p.c - more!.c)).toBeLessThanOrEqual(2);
    expect(p.x).toBeGreaterThanOrEqual(more!.x - 2);
  }
  expect(Math.abs(Math.min(...start.map((p) => p.x)) - more!.x)).toBeLessThanOrEqual(2);
  await walkUp(page, Math.floor(zone) - 5, 1, 5, async (y) => {
    for (const p of await folded()) expect(p.c, `at ${y}`).toBeGreaterThanOrEqual(more!.c - 2);
  });
});

test('morph: a jump across the zone lands at rest without motion; a fast flick still morphs', async ({ page }) => {
  await open(page, PATH_PAGE, 390);
  await showRow(page);
  const zone = await zoneOf(page);
  // A jump from just past the zone to its middle: no stand-in, no motion.
  await frame(page, Math.ceil(zone) + 300);
  await frame(page, Math.ceil(zone) + 280);
  await frame(page, Math.floor(zone / 2));
  expect(await row(page)).toBeNull();
  expect(await page.locator('.moss-row-stand-in').count()).toBe(0);
  expect(await page.evaluate(() => document.querySelector('main > article h1')!.getAnimations().length)).toBe(0);
  // A flick moves less than the zone per frame: it morphs.
  await showRow(page);
  await frame(page, Math.ceil(zone) + 40);
  await frame(page, Math.floor(zone) - 60);
  expect(await page.locator('.moss-row-stand-in').count()).toBe(1);
});

test('morph under reduced motion: nothing travels; the row fades for 150 ms at the flip', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await open(page, PATH_PAGE, 1440);
  await showRow(page);
  const zone = await zoneOf(page);
  let fades = 0;
  await walkUp(page, Math.floor(zone) + 10, 0, 3, async () => {
    const r = await page.evaluate(() => ({
      moved: [...document.querySelectorAll('body > header *, main > article h1')].some((e) => e.getAnimations().length > 0),
      fade: document.getAnimations().filter((a) => {
        const t = (a.effect as KeyframeEffect).target as Element | null;
        return !!t?.matches('.moss-row-stand-in') && (a.effect as KeyframeEffect).getTiming().duration === 150;
      }).length,
    }));
    expect(r.moved).toBe(false);
    fades += r.fade;
  });
  expect(fades).toBeGreaterThan(0);
});

/** The path's words as drawn, `…` included. */
const trailWords = () =>
  [...document.querySelectorAll('body > header .nav-left > *')]
    .filter((e) => e.getClientRects().length)
    .map((e) => e.textContent!.trim())
    .join(' ');

test('back at rest from a row that folded the path into …, the path folds as at the top, in the same event', async ({ page }) => {
  await open(page, TRAIL, 390);
  const top = await page.evaluate(trailWords);
  expect(top).not.toContain('…');
  // Runs after the path's own fold, which the morph reads at once.
  await page.evaluate(() => {
    const seen: string[] = ((window as unknown as { rests: string[] }).rests = []);
    document.addEventListener('moss-header-rest', () =>
      seen.push([...document.querySelectorAll('body > header .nav-left > *')].filter((e) => e.getClientRects().length).map((e) => e.textContent!.trim()).join(' ')));
  });
  await showRow(page);
  expect(await page.evaluate(trailWords)).toContain('…');
  const zone = await zoneOf(page);
  await frame(page, Math.ceil(zone) + 2);
  await walkUp(page, Math.floor(zone) - 1, 0, 6, async () => {});
  await frame(page, 0);
  const rests = await page.evaluate(() => (window as unknown as { rests: string[] }).rests);
  expect(rests.length).toBeGreaterThan(0);
  for (const words of rests) expect(words).toBe(top);
});

for (const path of [TRAIL, `http://localhost:${gatePort('header-scroll:en')}${SHAPE_PAGE}`]) {
  test(`morph at 390 on ${path}: a separator is drawn only beside a crumb`, async ({ page }) => {
    await open(page, path, 390);
    await showRow(page);
    const zone = await zoneOf(page);
    await frame(page, Math.ceil(zone) + 2);
    await walkUp(page, Math.floor(zone) - 1, 1, 3, async (y) => {
      const lone = await page.evaluate(() => {
        const drawn = [...document.querySelectorAll('body > header .nav-left > *, .moss-row-stand-in .nav-left > *')]
          .filter((e) => e.getClientRects().length)
          .map((e) => {
            const b = e.getBoundingClientRect();
            const style = getComputedStyle(e);
            return { sep: e.matches('.breadcrumb-separator'), x0: b.left, x1: b.right, c: (b.top + b.bottom) / 2, o: style.visibility === 'hidden' ? 0 : Number(style.opacity) };
          });
        return drawn.filter((s) => s.sep && s.o > 0.5 && !drawn.some((n) => !n.sep && n.o > 0.05 && n.x0 >= s.x1 - 2 && n.x0 <= s.x1 + 30 && Math.abs(n.c - s.c) < 14)).length;
      });
      expect(lone, `at ${y}`).toBe(0);
    });
  });
}

for (const path of [TRAIL, `http://localhost:${gatePort('header-scroll:en')}${SHAPE_PAGE}`]) {
  test(`morph at 390 on ${path}: no two crumbs overlap as they come out of …`, async ({ page }) => {
    await open(page, path, 390);
    await showRow(page);
    const zone = await zoneOf(page);
    await frame(page, Math.ceil(zone) + 2);
    await walkUp(page, Math.floor(zone) - 1, 0, 3, async (y) => {
      const crossed = await page.evaluate(() => {
        const boxes = [...document.querySelectorAll<HTMLElement>('body > header .nav-left > [data-trail-crumb]')]
          .filter((e) => e.getClientRects().length && Number(getComputedStyle(e).opacity) > 0.05)
          .map((e) => ({ name: e.textContent!.trim(), r: e.getBoundingClientRect() }));
        const out: string[] = [];
        boxes.forEach((a, i) => boxes.slice(i + 1).forEach((b) => {
          const x = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
          const v = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
          if (x > 1 && v > 1) out.push(`${a.name} × ${b.name}`);
        }));
        return out;
      });
      expect(crossed, `at ${y}`).toEqual([]);
    });
  });
}

// The reading line stands on the row and fills with the share of the page read.
for (const width of WIDTHS) {
  test(`at ${width} the row stands on a reading line that fills as the page is read`, async ({ page }) => {
    await open(page, PATH_PAGE, width);
    const line = () =>
      page.evaluate(() => {
        const track = document.querySelector<HTMLElement>('body > header .moss-nav-island-progress')!;
        const fill = track.querySelector<HTMLElement>('.moss-nav-island-progress-fill')!;
        const t = track.getBoundingClientRect();
        const f = fill.getBoundingClientRect();
        const nav = document.querySelector('body > header > .main-nav')!.getBoundingClientRect();
        const root = document.documentElement;
        return {
          share: f.width / t.width,
          read: window.scrollY / (root.scrollHeight - root.clientHeight),
          drawn: t.height > 0 && f.height > 0 && getComputedStyle(fill).visibility !== 'hidden',
          onRow: Math.abs(t.bottom - nav.bottom) <= 2,
        };
      });
    const end = await page.evaluate(() => document.documentElement.scrollHeight - document.documentElement.clientHeight);
    await scrollTo(page, Math.round(end / 2) + 40);
    await scrollTo(page, Math.round(end / 2));
    expect(await row(page)).toBe('shown');
    const half = await line();
    expect(half.drawn).toBe(true);
    expect(half.onRow).toBe(true);
    expect(half.share).toBeCloseTo(half.read, 1);
    expect(half.share).toBeGreaterThan(0.2);
    expect(half.share).toBeLessThan(0.8);
    await scrollTo(page, end);
    await scrollTo(page, end - 30);
    await scrollTo(page, end - 10);
    const atEnd = await line();
    expect(atEnd.share).toBeCloseTo(atEnd.read, 1);
    expect(atEnd.share).toBeGreaterThan(0.95);
  });
}
