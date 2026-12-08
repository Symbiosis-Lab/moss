import { test, expect, type Page } from '@playwright/test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the main shell's own Windows caption.
 *
 * Everything here is cascade-blind to jsdom — computed positions, computed
 * `background-color` on hover, and which element a real click actually hits
 * — so it belongs at this layer.
 *
 * Three claims:
 *
 * 1. THE ROW ONLY DRAWS WHERE MOSS OWNS THE WHOLE WINDOWS CAPTION. Hidden on
 *    the macOS case (own-titlebar alone); visible, right-ordered, and flush
 *    at the window's top the moment `controls-trailing` joins it — the
 *    predicate the shared caption rules read, as `body.own-titlebar.controls-trailing`
 *    rule reads.
 *
 * 2. MINIMIZE AND CLOSE GET REAL `:hover`/`:active`; MAXIMIZE DOES NOT AND
 *    CANNOT. Nothing covers the first two, so the browser's own cascade
 *    answers a real `page.hover()`. Maximize sits under the Snap Layouts
 *    overlay HWND on a real Windows build — this harness cannot recreate
 *    that native window, so it drives the SAME synthetic event
 *    (SnapOverlayHover) `platform/windows.rs`'s overlay forwards, through the
 *    SHIPPED utils/fullscreen-class.ts, and asserts the paint it produces is
 *    identical to a real `:hover`.
 *
 * 3. EVERY BUTTON REACHES THE WINDOW-CONTROL SEAM. Minimize/close via a
 *    direct click (nothing else could ever reach them); maximize via BOTH a
 *    direct click (the defence-in-depth path) and the overlay-forwarded
 *    SnapOverlayClick (the primary path once the real overlay exists) — see
 *    utils/fullscreen-class.ts's module doc for why both exist.
 *
 * 4. NOTHING OVERLAPS THE WINDOW BUTTONS, AND THE NAV PILL STAYS WHOLE AND ON THE
 *    PREVIEW'S CENTRE LINE, AT EVERY WINDOW WIDTH WITH THE EDITOR OPEN OR CLOSED
 *    The
 *    rail (device toggle, control panel, publish button) and the edit button
 *    are lifted from index.html beside the title row, so the sweep measures the
 *    shipped chrome; the pill must also stay clear of the editor's edge. The
 *    history of the pill check: `--moss-safe-center-x` used to resolve against :root's un-widened
 *    `--moss-control-column-width` no matter which body class widened it
 *    (CSS custom properties resolve a nested `var()` using the scope where
 *    the OUTER property is declared, not where it's used), so the pill
 *    centered as if the 138px caption zone didn't exist. At 390 and 484
 *    such a pill collides with the caption row and at 800 and 1920 it clears
 *    it, so this sweep pins both cases.
 *
 *   npx playwright test -c playwright/main-shell-caption.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/**
 * Lift `<div class="moss-titlebar" id="moss-titlebar" ...>...</div>` whole
 * out of index.html, the same reason `launcher-settings-geometry.spec.ts`
 * lifts `<header class="launcher__bar">`: a hand-built likeness of the
 * titlebar could drift from what moss actually ships and this gate would
 * measure the drift's absence rather than the real thing. `.moss-titlebar`
 * nests several `<div>`s (traffic-light space, plugin section, pill cluster),
 * so — unlike the launcher's flat `<header>` — the matching close tag can't
 * be found with a bare `indexOf('</header>')`; this walks div open/close
 * tags with a running depth count instead, which is exact regardless of how
 * deep the nesting goes.
 */
function extractBalancedDiv(html: string, openTagNeedle: string): string {
  const start = html.indexOf(openTagNeedle);
  if (start < 0) throw new Error(`extractBalancedDiv: not found: ${openTagNeedle}`);
  const tagRe = /<div\b[^>]*>|<\/div>/g;
  tagRe.lastIndex = start;
  let depth = 0;
  let m: RegExpExecArray | null;
  while ((m = tagRe.exec(html))) {
    depth += m[0].startsWith('</') ? -1 : 1;
    if (depth === 0) return html.slice(start, m.index + m[0].length);
  }
  throw new Error('extractBalancedDiv: unbalanced div nesting');
}

const indexHtml = readFileSync(resolve(ROOT, 'app/index.html'), 'utf8');
const titlebarHtml = extractBalancedDiv(indexHtml, '<div class="moss-titlebar moss-glass-surface"');

/** The rail's occupants, lifted the same way: the device toggle and the publish
 *  button are flat `<button>`s, the control panel a nested `<div>`. */
const buttonHtml = (needle: string): string => {
  const start = indexHtml.lastIndexOf('<button', indexHtml.indexOf(needle));
  return indexHtml.slice(start, indexHtml.indexOf('</button>', start) + '</button>'.length);
};
const railHtml = [
  buttonHtml('moss-device-toggle moss-glass-pill'),
  extractBalancedDiv(indexHtml, '<div class="moss-control-panel moss-glass-surface"'),
  buttonHtml('class="moss-publish-button'),
].join('\n');

const inlineUrls = (css: string, from: string): string =>
  css.replace(/url\(["']([^"')]+\.woff2)["']\)/g, (_m, rel: string) => {
    const bytes = readFileSync(resolve(ROOT, dirname(from), rel));
    return `url("data:font/woff2;base64,${bytes.toString('base64')}")`;
  });

const readSheet = (p: string): string =>
  inlineUrls(readFileSync(resolve(ROOT, p), 'utf8'), p).replace(
    /@import\s+["']([^"']+)["'];/g,
    (_m, rel: string) => readSheet(join(dirname(p), rel)),
  );

// tokens.css and primitives.css loaded on their own first
// (fullscreen-inset.spec.ts's pattern); style.css's OWN @import of them (and
// of a dozen partials this gate's CSS never touches — modal.css, toast.css,
// ctx-menu.css, …) is stripped rather than followed: an `@import` inside an
// injected <style> resolves against `about:blank` with no server behind it
// and would just silently drop those rules anyway. The
// `.moss-caption-btn*` rules out of style.css into the shared primitives.css
// (so editor.css can import the same rules rather than duplicating them,
// reusing the file both already import rather than adding a third) —
// loading it explicitly here, the same way tokens.css already is, is what
// keeps this gate seeing them at all; the titlebar-positioning rules under
// test are still in style.css itself.
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');

const sheets = [
  readSheet('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  readSheet('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/style.css"), 'utf8')),
];

const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'main-shell-caption-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  define: { __TITLEBAR_HTML__: JSON.stringify(titlebarHtml), __RAIL_HTML__: JSON.stringify(railHtml) },
  alias: {
    '@tauri-apps/api/core': STUB('core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/api/window': STUB('window.ts'),
    '@tauri-apps/plugin-log': STUB('plugin.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

const PAGE = `<!doctype html><html lang="en"><head><meta charset="utf-8">
  <style>html,body{margin:0;padding:0}</style>
</head><body></body></html>`;

type WindowStub = {
  calls: { minimize: number; close: number; toggleMaximize: number };
  maximized: boolean;
};
type HarnessApi = {
  fireSnapOverlayHover(hovering: boolean): void;
  fireSnapOverlayClick(): void;
  fireFullscreenChanged(): void;
  hoverClass: string;
  windowStub: WindowStub;
};
declare global {
  interface Window {
    __mainShellCaption: HarnessApi;
  }
}

async function mount(page: Page, bodyClasses: string[]): Promise<void> {
  await page.setContent(PAGE);
  for (const content of sheets) await page.addStyleTag({ content });
  // .moss-caption-btn transitions background-color over 0.1s — without this,
  // a computed-style read taken right after hover()/a fired event lands
  // mid-transition rather than at its resolved value.
  await page.addStyleTag({ content: '*,*::before,*::after{transition:none!important;animation:none!important}' });
  await page.evaluate((classes) => document.body.classList.add(...classes), bodyClasses);
  await page.addScriptTag({ content: bundle });
  await page.waitForSelector('body[data-mounted="yes"]');
}

type Box = { top: number; bottom: number; left: number; right: number; width: number; height: number };
const boxOf = (page: Page, sel: string): Promise<Box> =>
  page.locator(sel).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height };
  });

// The topmost element at a caption button's center is its own inline SVG
// glyph (no id), same as the launcher's own equivalent test in
// launcher-settings-geometry.spec.ts — `.closest('button')` is "what does a
// click at that point hit", not "what does elementFromPoint literally name".
const elementIdAt = (page: Page, x: number, y: number): Promise<string> =>
  page.evaluate(
    ([px, py]) => document.elementFromPoint(px, py)?.closest('button')?.id ?? 'nothing',
    [x, y],
  );

/** Vertical centre of each control's box and of its glyph (the first visible
 *  svg inside it), plus the box height, relative to the title bar's midline. */
const midlineOffsets = (page: Page, barSel: string, sels: string[]) =>
  page.evaluate(
    ([bar, list]) => {
      const b = document.querySelector(bar)!.getBoundingClientRect();
      const mid = b.top + b.height / 2;
      return list.map((sel) => {
        const el = document.querySelector(sel)!;
        const r = el.getBoundingClientRect();
        const svg = [...el.querySelectorAll('svg')].find((s) => s.getBoundingClientRect().height > 0);
        const g = (svg ?? el).getBoundingClientRect();
        return { sel, box: r.top + r.height / 2 - mid, glyph: g.top + g.height / 2 - mid, height: r.height, glyphSize: g.width + 'x' + g.height };
      });
    },
    [barSel, sels] as [string, string[]],
  );

test.describe('main shell caption', () => {
  test('macOS: the nav pill stays centred on the preview and clear of the device toggle', async ({ page }) => {
    await mount(page, ['own-titlebar']);
    for (const [width, editor] of [[1024, 0], [1920, 0], [1920, 600], [800, 390]] as const) {
      await page.setViewportSize({ width, height: 600 });
      await page.evaluate((px) => document.documentElement.style.setProperty('--action-panel-width', `${px}px`), editor);
      const pill = await boxOf(page, '.moss-nav-pill');
      const toggle = await boxOf(page, '.moss-device-toggle');
      const at = `window=${width} editor=${editor}`;
      expect(pill.right, `pill clear of the toggle (${at})`).toBeLessThanOrEqual(toggle.left - 8);
      expect(pill.left, `pill clear of the editor (${at})`).toBeGreaterThanOrEqual(editor + 8);
      expect(Math.abs((pill.left + pill.right) / 2 - (editor + width - 48) / 2), `pill centred on the preview (${at})`).toBeLessThan(1);
    }
  });

  test('macOS (own-titlebar alone): the row never renders', async ({ page }) => {
    await mount(page, ['own-titlebar']);
    for (const id of ['moss-caption-minimize', 'moss-caption-maximize', 'moss-caption-close']) {
      await expect(page.locator(`#${id}`)).toBeHidden();
    }
  });

  test.describe('Windows (own-titlebar + controls-trailing)', () => {
    test.beforeEach(async ({ page }) => {
      // + owns-caption: the preview webview owns the caption at boot unless
      // full-width editor mode is active (app.ts's syncCaptionOwner(), called
      // right after wireMainShellCaptionButtons()) — this suite never toggles
      // full-width, so it's the constant state here, the same way
      // editor-caption.spec.ts sets it for the editor's owning case.
      // wireMainShellCaptionButtons gates SnapOverlayHover/SnapOverlayClick on
      // this class (fullscreen-class.ts) precisely to stop the split-mode
      // double-toggle between sibling webviews — without it here, the harness
      // fires the events into a webview the gate believes doesn't own them.
      await mount(page, ['own-titlebar', 'controls-trailing', 'owns-caption']);
    });

    test('all three buttons render, flush at the window top, right-ordered close/maximize/minimize', async ({ page }) => {
      for (const id of ['moss-caption-minimize', 'moss-caption-maximize', 'moss-caption-close']) {
        await expect(page.locator(`#${id}`)).toBeVisible();
      }
      const minimize = await boxOf(page, '#moss-caption-minimize');
      const maximize = await boxOf(page, '#moss-caption-maximize');
      const close = await boxOf(page, '#moss-caption-close');

      // Flush at the window's top-right corner — the anchor
      // platform::sync_overlay's overlay_rect assumes (y always 0).
      for (const box of [minimize, maximize, close]) {
        expect(box.top).toBe(0);
        expect(box.height).toBe(48); // --moss-caption-btn-h
        expect(box.width).toBe(46); // --moss-caption-btn-w
      }
      // Close rightmost, tiling exactly with no gap — the same contiguous
      // ordering overlay_rect's Rust test (maximize_slot_sits_between_minimize_and_close_not_on_either) pins.
      const viewport = page.viewportSize()!;
      expect(close.right).toBe(viewport.width);
      expect(maximize.right).toBe(close.left);
      expect(minimize.right).toBe(maximize.left);
    });

    test('the window buttons and the title row share one midline and one box height, restored and maximized', async ({ page }) => {
      const sels = ['#moss-caption-minimize', '#moss-caption-maximize', '#moss-caption-close', '.moss-nav-pill'];
      for (const maximized of [false, true]) {
        await page.locator('#moss-caption-maximize').evaluate((el, m) => el.setAttribute('data-maximized', String(m)), maximized);
        const rows = await midlineOffsets(page, '.moss-titlebar', sels);
        const caption = rows.filter((r) => r.sel.includes('caption'));
        for (const r of rows) {
          expect.soft(Math.abs(r.box), `${r.sel} box centre off the midline (maximized=${maximized})`).toBeLessThanOrEqual(0.5);
          expect.soft(Math.abs(r.glyph), `${r.sel} glyph centre off the midline (maximized=${maximized})`).toBeLessThanOrEqual(0.5);
        }
        expect(new Set(caption.map((r) => r.height)).size, 'caption buttons share one box height').toBe(1);
        expect(new Set(caption.map((r) => r.glyphSize)).size, 'caption glyphs share one size, restore included').toBe(1);
      }
    });

    test('every button is the real hit-test target at its own center (nothing covers it)', async ({ page }) => {
      for (const id of ['moss-caption-minimize', 'moss-caption-maximize', 'moss-caption-close']) {
        const box = await boxOf(page, `#${id}`);
        const hit = await elementIdAt(page, box.left + box.width / 2, box.top + box.height / 2);
        expect(hit).toBe(id);
      }
    });

    test('minimize gets a real :hover from the browser itself', async ({ page }) => {
      const before = await page.locator('#moss-caption-minimize').evaluate((el) => getComputedStyle(el).backgroundColor);
      await page.hover('#moss-caption-minimize');
      const during = await page.locator('#moss-caption-minimize').evaluate((el) => getComputedStyle(el).backgroundColor);
      expect(during).not.toBe(before);
      expect(during).toBe('rgba(0, 0, 0, 0.06)'); // --moss-hover-overlay
    });

    test('close gets its own red hover, not the shared hover token', async ({ page }) => {
      await page.hover('#moss-caption-close');
      const bg = await page.locator('#moss-caption-close').evaluate((el) => getComputedStyle(el).backgroundColor);
      expect(bg).toBe('rgb(196, 43, 28)'); // --moss-caption-close-hover: #C42B1C
    });

    // NOT tested here: "a real cursor over maximize produces no :hover paint
    // because the Snap Layouts overlay HWND steals the pointer event before
    // WebView2 ever sees it." This page has no real native overlay window to
    // steal anything, so `page.hover()` here DOES paint — correctly, for
    // THIS environment, which proves nothing about the real one. Whether the
    // real overlay actually wins the hit-test over the webview is exactly
    // the class of fact that belongs at the VM layer;
    // asserting it here would be a render gate answering a question about
    // native window input routing it cannot see, which is the same failure
    // shape as a jsdom test asserting a cascade fact.

    test('SnapOverlayHover paints maximize with the SAME background a real :hover gives minimize', async ({ page }) => {
      const restBg = await page.locator('#moss-caption-maximize').evaluate((el) => getComputedStyle(el).backgroundColor);
      await page.evaluate(() => window.__mainShellCaption.fireSnapOverlayHover(true));
      const hoverBg = await page.locator('#moss-caption-maximize').evaluate((el) => getComputedStyle(el).backgroundColor);
      expect(hoverBg).toBe('rgba(0, 0, 0, 0.06)'); // same --moss-hover-overlay minimize's real :hover resolves to
      expect(hoverBg).not.toBe(restBg);
      await page.evaluate(() => window.__mainShellCaption.fireSnapOverlayHover(false));
      const afterBg = await page.locator('#moss-caption-maximize').evaluate((el) => getComputedStyle(el).backgroundColor);
      expect(afterBg).toBe(restBg);
    });

    test('minimize/close clicks reach the window-control seam directly', async ({ page }) => {
      await page.click('#moss-caption-minimize');
      await page.click('#moss-caption-close');
      const calls = await page.evaluate(() => window.__mainShellCaption.windowStub.calls);
      expect(calls.minimize).toBe(1);
      expect(calls.close).toBe(1);
      expect(calls.toggleMaximize).toBe(0);
    });

    test('a direct maximize click reaches the seam (the defence-in-depth path)', async ({ page }) => {
      await page.click('#moss-caption-maximize');
      const calls = await page.evaluate(() => window.__mainShellCaption.windowStub.calls);
      expect(calls.toggleMaximize).toBe(1);
    });

    test('SnapOverlayClick reaches the seam and flips the glyph (the overlay-forwarded path)', async ({ page }) => {
      expect(await page.locator('#moss-caption-maximize').getAttribute('data-maximized')).toBe('false');
      await page.evaluate(() => window.__mainShellCaption.fireSnapOverlayClick());
      // toggleMaximize() no longer refreshes the glyph itself — a real
      // maximize/restore always fires a native Resized, which the harness's
      // fireFullscreenChanged() replays; asserting data-maximized WITHOUT it
      // would still pass against the deleted post-toggle poll and prove
      // nothing about the new wiring.
      await page.evaluate(() => window.__mainShellCaption.fireFullscreenChanged());
      await expect(page.locator('#moss-caption-maximize')).toHaveAttribute('data-maximized', 'true');
      const calls = await page.evaluate(() => window.__mainShellCaption.windowStub.calls);
      expect(calls.toggleMaximize).toBe(1);
    });

    test('the maximize glyph swaps from square outline to restore on data-maximized', async ({ page }) => {
      const squareVisible = () =>
        page.locator('.moss-caption-maximize-icon').evaluate((el) => getComputedStyle(el).display !== 'none');
      const restoreVisible = () =>
        page.locator('.moss-caption-restore-icon').evaluate((el) => getComputedStyle(el).display !== 'none');
      expect(await squareVisible()).toBe(true);
      expect(await restoreVisible()).toBe(false);
      await page.evaluate(() => window.__mainShellCaption.fireSnapOverlayClick());
      await page.evaluate(() => window.__mainShellCaption.fireFullscreenChanged());
      await expect(page.locator('#moss-caption-maximize')).toHaveAttribute('data-maximized', 'true');
      expect(await squareVisible()).toBe(false);
      expect(await restoreVisible()).toBe(true);
    });

    test('double-click/Snap/drag-to-top — anything that fires FullscreenChanged without toggleMaximize() — still refreshes the glyph', async ({
      page,
    }) => {
      // Wiring that only refreshes on
      // toggleMaximize()'s own poll, so an OS-driven maximize that never
      // calls it (double-click, Win+Up, drag-to-top, real Snap Layouts) left
      // the glyph stale. Flip the stub's state directly — no
      // toggleMaximize()/SnapOverlayClick call at all — then fire
      // FullscreenChanged alone and confirm the glyph still catches up.
      expect(await page.locator('#moss-caption-maximize').getAttribute('data-maximized')).toBe('false');
      await page.evaluate(() => {
        window.__mainShellCaption.windowStub.maximized = true;
      });
      await page.evaluate(() => window.__mainShellCaption.fireFullscreenChanged());
      await expect(page.locator('#moss-caption-maximize')).toHaveAttribute('data-maximized', 'true');
      const calls = await page.evaluate(() => window.__mainShellCaption.windowStub.calls);
      expect(calls.toggleMaximize).toBe(0);
    });

    // Window widths from the Snap-half of a 1280 px screen to a wide monitor;
    // editor widths from closed through MIN_PANEL_WIDTH (390, geometry.rs) to a
    // wide editor, skipped where the preview would fall under its own 390 floor.
    const WINDOWS = [640, 800, 1024, 1366, 1920];
    const EDITORS = [0, 390, 600];
    const RAIL = ['.moss-device-toggle', '#moss-panel', '.moss-publish-button', '.moss-nav-pill'];
    const overlaps = (a: Box, b: Box): boolean =>
      a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;

    test('nothing overlaps the window buttons and the nav pill stays whole, at every width, editor open or closed', async ({ page }) => {
      for (const width of WINDOWS) {
        for (const editor of EDITORS) {
          if (editor > 0 && width - editor < 390) continue;
          await page.setViewportSize({ width, height: 600 });
          await page.evaluate((px) => {
            document.documentElement.style.setProperty('--action-panel-width', `${px}px`);
            // The edit button lives in the shell only while the editor is closed.
            (document.getElementById('moss-edit-button') as HTMLElement).style.display = px ? 'none' : '';
          }, editor);
          const at = `window=${width} editor=${editor}`;
          const caption = await boxOf(page, '#moss-caption-minimize');
          const zone = { ...caption, right: width };
          const pill = await boxOf(page, '.moss-nav-pill');
          for (const sel of [...RAIL, ...(editor ? [] : ['#moss-edit-button'])]) {
            const box = await boxOf(page, sel);
            expect(box.width, `${sel} renders (${at})`).toBeGreaterThan(0);
            expect(overlaps(box, zone), `${sel} overlaps the window buttons (${at})`).toBe(false);
            if (sel !== '.moss-nav-pill' && sel !== '.moss-publish-button') {
              expect(overlaps(box, pill), `${sel} overlaps the nav pill (${at})`).toBe(false);
            }
          }
          expect(pill.left, `nav pill enters the editor (${at})`).toBeGreaterThanOrEqual(editor + 8);
          expect(pill.right, `nav pill too close to the window buttons (${at})`).toBeLessThanOrEqual(caption.left - 8);
          // The preview's centre line, which the phone frame shares: the pill
          // narrows rather than leave it.
          expect(Math.abs((pill.left + pill.right) / 2 - (editor + width - 48) / 2), `nav pill off the preview's centre line (${at})`).toBeLessThan(1);
        }
      }
    });

    test('the rail is 48 px wide and starts just below the window buttons', async ({ page }) => {
      await page.setViewportSize({ width: 1024, height: 600 });
      const caption = await boxOf(page, '#moss-caption-close');
      const toggle = await boxOf(page, '.moss-device-toggle');
      expect(1024 - toggle.right).toBe(6);
      expect(toggle.top).toBe(caption.bottom + 6);
    });
  });
});
