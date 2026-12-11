// @ts-check
// The content-width escape.
//
// `article.container > [data-width="wide|page|screen"]` breaks out of the
// --moss-content-width column. `main` is an inline-size query container so
// the escape clamps to 100cqw — the container's CONTENT box, which excludes
// a classic scrollbar's gutter. That is the load-bearing choice: the
// rejected `100vw + negative margin` variant includes the gutter, and with
// `body { overflow-x: hidden }` the ~15px excess is CLIPPED silently — it
// looks right on macOS overlay scrollbars and is off-centre on
// Windows/Linux. Chromium-on-Linux (this CI) has classic scrollbars, so the
// scrollbar tests here check the one thing a macOS machine structurally
// cannot.
//
// Also gated here: `container-type: inline-size` implies `contain: layout`,
// which makes `main` the containing block for position:fixed descendants —
// immersive fullscreen's iframe wrapper is exactly that. site.css carries
// `.immersive-fs-active main { container-type: normal }`; the immersive test
// below is the proof that override works. Do not delete it.

import { test, expect } from '../../support/browser-test';
import fs from 'node:fs';
import path from 'node:path';
import { assetAliases } from '../../../../../scripts/asset-aliases.mjs';

// Playwright headless passes --hide-scrollbars by default, which would void
// the classic-scrollbar checks below (the whole reason this spec runs on
// Linux). Re-enable real scrollbars for every test in this file.
test.use({ launchOptions: { ignoreDefaultArgs: ['--hide-scrollbars'] } });

const CSS = fs.readFileSync(
  path.join(assetAliases()['@moss-build-assets'], 'css/site.css'), 'utf8');

// Tokens are generated from tokens.json at build time; site.css is
// rules-only. Supply the layout tokens the escape reads, mirroring
// tokens.json values (test_css_width_wide_token_is_clamped in
// template_tests.rs pins the real token text). They MUST sit in @layer
// tokens under the production layer order — unlayered token declarations
// would beat site.css's layered rules (html.scale-xlarge) and silently
// invert the cascade this spec exists to check.
const TOKENS = `@layer reset, tokens, base, layout, shortcodes, plugins, themes;
@layer tokens { :root{
  --moss-reading-size-base:1.125rem;
  --moss-reading-size:var(--moss-reading-size-base);
  --moss-content-width:calc(42 * var(--moss-reading-size));
  --moss-site-max-width:1200px;
  --moss-width-wide:min(calc(56 * var(--moss-reading-size)), var(--moss-site-max-width));
  --moss-container-padding:clamp(1rem, 5vw, 2rem);
  --moss-space-2xs:4px; --moss-space-xs:6px; --moss-space-sm:8px;
  --moss-space-md:24px; --moss-space-lg:32px;
  --moss-color-surface:#f4f4f4; --moss-color-bg:#fff; --moss-color-text:#111;
  --moss-color-muted:#666; --moss-border-light:#ddd;
} }`;

/**
 * A realistic page skeleton: header/.container nav, main > article.container
 * with prose, the three escape bands, a page-width grid, and (outside main,
 * by DOM position — like the real emitter) a hero. `tall` appends filler so
 * a classic vertical scrollbar is present.
 */
function escapePage({ tall = true, immersive = false } = {}) {
  const band = (w) =>
    `<figure class="moss-image" data-width="${w}" id="band-${w}">`
    + `<img src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" alt="" style="width:100%;height:40px">`
    + `</figure>`;
  return `<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>${TOKENS}</style><style>${CSS}</style>
</head><body>
<section class="moss-hero" id="hero" data-width="screen"><h1>Hero</h1></section>
<header><div class="container"><nav id="nav">nav</nav></div></header>
<main>
<article class="container">
<p id="prose">prose paragraph</p>
${band('wide')}${band('page')}${band('screen')}
<div class="moss-grid" data-columns="3" data-width="page" id="grid">
  <div class="moss-grid-card">a</div>
  <div class="moss-grid-card">b</div>
  <div class="moss-grid-card">c</div>
</div>
${immersive
    ? '<div class="immersive-iframe-wrapper" id="ifw"><iframe id="ifr" src="about:blank" width="640" height="360"></iframe></div>'
    : ''}
${tall ? '<div style="height:3000px"></div>' : ''}
</article>
</main>
<footer class="container">footer</footer>
</body></html>`;
}

const rect = (page, sel) =>
  page.locator(sel).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { x: r.x, width: r.width, height: r.height };
  });

const layoutProbe = (page) =>
  page.evaluate(() => ({
    innerWidth: window.innerWidth,
    // content box of the root = viewport minus classic scrollbar
    clientWidth: document.documentElement.clientWidth,
    scrollWidth: document.documentElement.scrollWidth,
  }));

test.describe('band widths across viewports', () => {
  for (const vw of [1440, 1280, 1024]) {
    test(`bands hit their targets at ${vw}px`, async ({ page }) => {
      await page.setViewportSize({ width: vw, height: 900 });
      await page.setContent(escapePage());
      const { clientWidth } = await layoutProbe(page);

      const wide = await rect(page, '#band-wide');
      const pageBand = await rect(page, '#band-page');
      const screen = await rect(page, '#band-screen');

      // wide = min(56 × 18px = 1008px, 1200px, container)
      expect(wide.width).toBeCloseTo(Math.min(1008, clientWidth), 0);
      // page = min(1200px, container)
      expect(pageBand.width).toBeCloseTo(Math.min(1200, clientWidth), 0);
      // screen = the full container content box — NOT innerWidth (gutter)
      expect(screen.width).toBeCloseTo(clientWidth, 0);

      // Each band is centred on the container content box.
      for (const b of [wide, pageBand, screen]) {
        expect(Math.abs(b.x - (clientWidth - b.width) / 2)).toBeLessThanOrEqual(1);
      }

      // page band aligns with the nav .container (the whole point of
      // reusing --moss-site-max-width instead of a floating 92%).
      if (clientWidth >= 1200 + 64) {
        const nav = await rect(page, 'header .container');
        expect(Math.abs(pageBand.x - nav.x)).toBeLessThanOrEqual(33); // container padding
      }
    });
  }
});

test('no horizontal overflow at any width, sampled per-rAF', async ({ page }) => {
  for (const vw of [1440, 1280, 1024, 768, 480]) {
    await page.setViewportSize({ width: vw, height: 800 });
    await page.setContent(escapePage());
    // The motivating bug was a transient that snapped back — sample across
    // frames, not once at the end.
    const worst = await page.evaluate(
      () =>
        new Promise((resolve) => {
          let frames = 0;
          let worstOverflow = 0;
          const tick = () => {
            worstOverflow = Math.max(
              worstOverflow,
              document.documentElement.scrollWidth - window.innerWidth,
            );
            if (++frames < 30) requestAnimationFrame(tick);
            else resolve(worstOverflow);
          };
          requestAnimationFrame(tick);
        }),
    );
    expect(worst, `overflow at ${vw}px`).toBeLessThanOrEqual(0);
  }
});

test('classic scrollbar: bands stay centred inside the gutter-reduced box', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 700 });
  await page.setContent(escapePage({ tall: true }));
  const { innerWidth, clientWidth, scrollWidth } = await layoutProbe(page);

  // Precondition: this platform actually renders a classic scrollbar. If
  // this ever fails (overlay scrollbars in CI), the test silently loses its
  // teeth — fail loudly instead.
  expect(innerWidth - clientWidth, 'expected a classic scrollbar gutter').toBeGreaterThan(0);

  const screen = await rect(page, '#band-screen');
  // Sized to the content box (100cqw), not the viewport (100vw).
  expect(screen.width).toBeCloseTo(clientWidth, 0);
  expect(screen.width).toBeLessThan(innerWidth);
  // Centred, not shoved off-axis by half the gutter.
  expect(Math.abs(screen.x - (clientWidth - screen.width) / 2)).toBeLessThanOrEqual(1);
  // And nothing scrolls sideways.
  expect(scrollWidth).toBeLessThanOrEqual(innerWidth);
});

test('below 48rem the escape collapses to the column', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 800 });
  await page.setContent(escapePage());
  const prose = await rect(page, '#prose');
  for (const w of ['wide', 'page', 'screen']) {
    const b = await rect(page, `#band-${w}`);
    expect(Math.abs(b.width - prose.width), `${w} at 480px`).toBeLessThanOrEqual(1);
    expect(Math.abs(b.x - prose.x), `${w} x at 480px`).toBeLessThanOrEqual(1);
  }
});

test('reader font-scale xlarge: wide band stays clamped to site max', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.setContent(escapePage());
  await page.evaluate(() => document.documentElement.classList.add('scale-xlarge'));
  // site.css scales --moss-reading-size ×1.25 → 56 × 22.5px = 1260px raw;
  // the token's min() must clamp it to --moss-site-max-width.
  const wide = await rect(page, '#band-wide');
  expect(wide.width).toBeCloseTo(1200, 0);
});

test('immersive fullscreen still fills the viewport (containment override)', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.setContent(escapePage({ immersive: true, tall: false }));

  // Sanity: with container-type active on main, a position:fixed child
  // would size against main if the override were missing.
  await page.evaluate(() => document.body.classList.add('immersive-fs-active'));
  const wrapper = await rect(page, '#ifw');
  expect(wrapper.x).toBe(0);
  expect(wrapper.width).toBe(1280);
  expect(wrapper.height).toBe(720);
  const iframe = await rect(page, '#ifr');
  expect(iframe.width).toBe(1280);
  expect(iframe.height).toBe(720);
});

// `#grid` — a `:::grid N {… page}` block — has been in `escapePage()` since
// this spec was written but nothing asserted on it, so "the grid escape is
// broken" stayed an open question when a homepage was reported as
// overflowing on mobile. It was not: the real culprit was `:::gallery N`'s
// track floor (tests/render-gates/site/gallery-track-sizing.spec.js). These
// two tests close the gap so the next such report can be triaged by running
// them.
test('a page-width grid escapes to the site max, not past the container', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.setContent(escapePage());
  const { clientWidth } = await layoutProbe(page);
  const grid = await rect(page, '#grid');
  const band = await rect(page, '#band-page');

  // Identical treatment to the figure band — `article.container > [data-width]`
  // is shape-agnostic, and a `.moss-grid` IS a direct child (the emitter puts
  // no wrapper between them; verified against a real site build).
  expect(grid.width).toBeCloseTo(band.width, 0);
  expect(grid.x).toBeCloseTo(band.x, 0);
  expect(grid.width).toBeCloseTo(Math.min(1200, clientWidth), 0);

  // Tracks divide the escaped width; no cell spills out of it.
  const cellsRight = await page
    .locator('#grid')
    .evaluate((el) =>
      Math.max(...[...el.children].map((c) => c.getBoundingClientRect().right)));
  expect(cellsRight).toBeLessThanOrEqual(grid.x + grid.width + 1);
});

test('below 48rem a page-width grid collapses onto the prose column', async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await page.setContent(escapePage());
  const prose = await rect(page, '#prose');
  const grid = await rect(page, '#grid');
  expect(Math.abs(grid.width - prose.width)).toBeLessThanOrEqual(1);
  expect(Math.abs(grid.x - prose.x)).toBeLessThanOrEqual(1);
  // And the columns collapse with it (`.moss-grid[data-columns]` at
  // max-width:768px), so three cells stack rather than shrink to a third of a
  // phone each.
  const cols = await page
    .locator('#grid')
    .evaluate((el) => getComputedStyle(el).gridTemplateColumns.split(' ').length);
  expect(cols).toBe(1);
});

test('the hero is untouched — it escapes by DOM position, not by these rules', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.setContent(escapePage());
  const transform = await page
    .locator('#hero')
    .evaluate((el) => getComputedStyle(el).transform);
  // The escape rule applies translateX(-50%); the hero (outside
  // article.container) must never match it.
  expect(transform).toBe('none');
  const hero = await rect(page, '#hero');
  const { clientWidth } = await layoutProbe(page);
  expect(hero.x).toBe(0);
  expect(hero.width).toBeCloseTo(clientWidth, 0);
});
