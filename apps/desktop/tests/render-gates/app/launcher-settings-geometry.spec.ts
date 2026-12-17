import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { resolveCssImport } from '../../../../../scripts/asset-aliases.mjs';
import { importBundled } from '../../../scripts/node-bundle.mjs';
import { detect } from './harness/layout-audit';

// The real font-size presets and wordmark spellings, read rather than restated:
// a copy here would agree with itself while the app said something else, and
// `snapEditorFontSize` would quietly fold a dropped preset onto its neighbour.
const { EDITOR_FONT_SIZE_STEPS, UI_STRINGS } = await importBundled<
  typeof import('@symbiosis-lab/moss-ui/ui/shared/editor-font-size') &
  typeof import('@symbiosis-lab/moss-ui/ui/i18n/ui-strings')
>(`
  export { EDITOR_FONT_SIZE_STEPS } from '@symbiosis-lab/moss-ui/ui/shared/editor-font-size';
  export { UI_STRINGS } from '@symbiosis-lab/moss-ui/ui/i18n/ui-strings';
`);

/**
 * Render gate for the launcher window — the things about it that only a layout
 * engine can answer: the App Settings form, the title bar that has to stay
 * usable on top of it, and home (the site list, the actions, the drop overlay;
 * the `launcher home` block at the end).
 *
 * 1. THE FORM FITS THE WINDOW. Home and Settings share one non-resizable
 *    480x460 window, so a form that outgrows it meets the user with a
 *    scrollbar they cannot escape, and one that fits too snugly loses the air
 *    under its last row. Only a layout engine knows how tall the rows come out
 *    in each language.
 *
 * 2. "Aa" SITS ON THE SLIDER'S LINE. The preview is drawn AT the selected size
 *    (11px..18px), which is the whole point of the control — and a preview
 *    whose glyphs hang from the top of their box drifts further off the track
 *    the SMALLER the text gets, i.e. worst exactly where the user is looking
 *    hardest. The measurement is a Range over the text node, not the span's
 *    box: the box can be centred while the glyphs inside it are not.
 *
 * 3. THE SETTINGS GEAR STAYS CLICKABLE WITH THE PANEL OPEN. The panel is
 *    `position:absolute; inset:0`, so it covers the whole window; the gear is
 *    what closes it again. Nothing says so locally — `.launcher__gear` has no
 *    z-index of its own and inherits reachability from `.launcher__bar`'s —
 *    which is a cascade fact jsdom cannot see.
 *
 * 4. ONLY ONE TITLE IS DRAWN AT A TIME. The bar and the panel each centre a
 *    title in the window's top band, and the bar is deliberately painted over
 *    the panel (see 3), so the bar's has to withdraw. It does so through a
 *    `:has()` rule whose support floor is below moss's own — exactly the kind
 *    of claim that has to be asked of a real engine, in both of them.
 *
 * 5. THE WORDMARK IS SET IN THE HAND IT NAMES. In Chinese the bar says 青苔,
 *    in Long Cang, from a 1,188-byte two-glyph subset the stylesheet reaches
 *    by `url()` across into the site builder's assets. Whether that path
 *    resolves, whether the payload decodes into a face that covers both
 *    characters, and whether `:lang(zh)` matches the lang the app actually
 *    writes are three questions only a browser answers — and each of them
 *    fails silently, into a Latin-metrics fallback nobody notices in review.
 *
 * Both engines: moss's windows are WebKit, the CSS is authored in Chromium,
 * and both numbers are font-metric-dependent.
 *
 *   npx playwright test -c playwright/launcher-settings-geometry.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/** Mirrors ../../crates/moss-desktop/src/startup/launcher.rs. */
const LAUNCHER_WIDTH = 480;
const LAUNCHER_HEIGHT = 460;

/** The body's `padding-bottom` in launcher.css — the panel's closing edge.
 *  Asserted with half a px of slack for sub-pixel layout. */
const MIN_BOTTOM_AIR = 24;


/**
 * Do what Vite's build does to a relative `url()`: read the file and inline it.
 *
 * These sheets are injected with `addStyleTag` into a `setContent` page, so a
 * relative URL resolves against `about:blank` and fetches nothing — the font
 * would silently fall back and the gate would measure the wrong hand. Inlining
 * from disk also makes the path itself load-bearing: a `url()` that stops
 * pointing at a real file throws here rather than degrading quietly.
 */
function assetPath(from: string, rel: string): string {
  const target = resolveCssImport(resolve(ROOT, from), rel);
  if (!target) throw new Error(`${from}: ${rel} resolves nowhere`);
  return target;
}
const inlineUrls = (css: string, from: string): string =>
  css.replace(/url\(["']([^"')]+\.woff2)["']\)/g, (_m, rel: string) => {
    const bytes = readFileSync(assetPath(from, rel));
    return `url("data:font/woff2;base64,${bytes.toString('base64')}")`;
  });

/**
 * Read a sheet and follow its `@import`s from disk, depth first, the way Vite
 * flattens them at build time — an `@import` inside an injected `<style>` would
 * need a server.
 *
 * Following them rather than hand-listing the sheets is what makes each import
 * line load-bearing. A hand-written list beside a
 * `stripImports` that deletes the statements would let `mark.css` be dropped
 * from `launcher.css` while this gate went on measuring a mark it had loaded
 * itself, while the shipped launcher lost the mark's ink and the Chinese face.
 * Now deleting the import deletes it from the page under test too.
 */
const readSheet = (p: string): string =>
  inlineUrls(readFileSync(resolve(ROOT, p), 'utf8'), p).replace(
    /@import\s+["']([^"']+)["'];/g,
    (_m, rel: string) => readSheet(assetPath(p, rel)),
  );

const sheets = [readSheet('app/launcher/launcher.css')];

/**
 * Stub the Tauri IPC boundary and nothing else — the three stub modules under
 * `harness/tauri-stub/` stand in for the commands, the cross-webview event bus
 * and the two plugins. Everything inside that boundary (the form, the
 * setting-row primitives, i18n, the font-size dial) is the shipped module, and
 * `alias` rather than a plugin because `buildSync` refuses plugins.
 */
const STUB = (f: string): string => resolve(HERE, 'harness', 'tauri-stub', f);

/**
 * The title bar the app ships, lifted whole out of launcher.html.
 *
 * The harness used to build one by hand — a bare span reading `moss` — so the
 * gate measured a bar with no mark in it and could not have seen the wordmark
 * go English in a Chinese window. Read here rather than in the harness because
 * the harness runs in the browser and has no disk.
 */
const barHtml = ((): string => {
  const html = readFileSync(resolve(ROOT, 'app/launcher/launcher.html'), 'utf8');
  const open = html.indexOf('<header class="launcher__bar"');
  const close = html.indexOf('</header>', open);
  if (open < 0 || close < 0) throw new Error('launcher.html has no <header class="launcher__bar">');
  return html.slice(open, close + '</header>'.length);
})();

const bundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'launcher-settings-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  define: { __LAUNCHER_BAR_HTML__: JSON.stringify(barHtml) },
  alias: {
    '@tauri-apps/api/core': STUB('core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/plugin-log': STUB('plugin.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

const PAGE = `<!doctype html><html lang="en"><head><meta charset="utf-8">
  <style>html,body{margin:0;padding:0;height:100%;overflow:hidden}</style>
</head><body></body></html>`;

/**
 * Mount the launcher as the platform `platform` (a `navigator.platform`
 * value) runs it. Windows by default: its form is the tallest, with the
 * terminal switch and the About section. Pinned rather than read from the
 * machine, so a Mac and Linux CI measure the same form.
 */
async function mount(page: Page, platform = 'Win32'): Promise<void> {
  await page.setContent(PAGE);
  await page.evaluate((p) => {
    Object.defineProperty(navigator, 'platform', { get: () => p, configurable: true });
    Object.defineProperty(navigator, 'userAgentData', { get: () => ({ platform: p }), configurable: true });
  }, platform);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: bundle });
  await page.waitForSelector('body[data-mounted="yes"]');
}

/**
 * How far the "Aa" INK sits from the slider track's midline, in px — negative
 * is above. This measures the painted glyphs, not the span and not the em box:
 * a box can be centred while the letters inside it are not, and the em box
 * carries descender space that "Aa" does not use.
 *
 *   - `Range.getBoundingClientRect()` over the text node gives the FONT box
 *     (ascent+descent), whose top is a fixed `fontBoundingBoxAscent` above the
 *     baseline — so it locates the baseline without touching the DOM. A probe
 *     element cannot: appended into the preview it becomes a second FLEX item
 *     and reports its own alignment rather than the text's.
 *   - `measureText().actualBoundingBox*` then gives the real ink extent of
 *     "Aa" for the preview's computed font at its current size.
 */
const inkOffsetFromTrack = (page: Page): Promise<number> =>
  page.evaluate(() => {
    const preview = document.querySelector('.moss-font-slider__preview') as HTMLElement;
    const track = document.querySelector('.moss-font-slider__range') as HTMLElement;
    const textRange = document.createRange();
    textRange.selectNodeContents(preview);
    const fontBox = textRange.getBoundingClientRect();
    const cs = getComputedStyle(preview);
    const ctx = document.createElement('canvas').getContext('2d')!;
    ctx.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    const m = ctx.measureText(preview.textContent ?? 'Aa');
    const baseline = fontBox.top + m.fontBoundingBoxAscent;
    const inkMid =
      (baseline - m.actualBoundingBoxAscent + (baseline + m.actualBoundingBoxDescent)) / 2;
    const t = track.getBoundingClientRect();
    return inkMid - (t.top + t.height / 2);
  });

/** Every language moss ships. The form's height is language-dependent — the
 *  labels and hints wrap differently — so a floor cleared in en says nothing
 *  about zh, which is where the copy is shortest and the form is tightest. */
const LOCALES = ['en', 'de', 'zh-hans', 'zh-hant'] as const;

/** Switch language and wait for the re-render's fresh height report.
 *
 *  Returns immediately when the page is already in that language: `setLocale`
 *  early-returns on the same locale, so no re-render and no fresh report ever
 *  arrive and the poll below would wait out its entire timeout. That cost ~5s
 *  per en test — about 40s of this gate's runtime — before it was measured. */
async function switchLocale(page: Page, locale: string): Promise<void> {
  const current = await page.evaluate(
    () => (window as unknown as { __launcherSettings: { locale(): string } }).__launcherSettings.locale(),
  );
  if (current === locale) return;
  await page.evaluate(
    (l) => (window as unknown as { __launcherSettings: { setLocale(x: string): void } }).__launcherSettings.setLocale(l),
    locale,
  );
  // The panel re-renders synchronously; wait for the new labels' fonts.
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
}

/** Drag the slider to a preset the way a pointer does (a real `input` event). */
const setFontSize = (page: Page, px: number): Promise<void> =>
  page.evaluate(
    (v) => (window as unknown as { __launcherSettings: { setFontSize(n: number): void } }).__launcherSettings.setFontSize(v),
    px,
  );

const boxOf = (page: Page, sel: string) =>
  page.locator(sel).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height, mid: r.top + r.height / 2 };
  });

test.describe('launcher App Settings geometry', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: LAUNCHER_WIDTH, height: LAUNCHER_HEIGHT });
    await mount(page);
  });

  test('the form is measured at its tallest: five rows, the terminal switch among them, the update line and the About section', async ({ page }) => {
    await mount(page);
    await expect(page.locator('.launcher__settings-row')).toHaveCount(5);
    await expect(page.locator('.launcher__settings .launcher__update')).toHaveText('moss 0.15.21 · Suche nach Updates fehlgeschlagen · Erneut versuchen');
    await expect(page.locator('.launcher__about button')).toHaveText(['Über moss', 'Nach Updates suchen…', 'Tastaturkurzbefehle', 'moss beenden']);
  });

  test('the About section sits under the update line, inside the window, every action reachable', async ({ page }) => {
    const line = await boxOf(page, '.launcher__settings .launcher__update');
    const about = await boxOf(page, '.launcher__about');
    const panel = await boxOf(page, '.launcher__settings');
    expect(about.top).toBeGreaterThanOrEqual(line.bottom);
    expect(panel.bottom - about.bottom).toBeGreaterThanOrEqual(MIN_BOTTOM_AIR - 0.5);
    for (const b of await page.locator('.launcher__about button').all()) {
      const hit = await b.evaluate((el) => {
        const r = el.getBoundingClientRect();
        return el.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
      });
      expect(hit).toBe(true);
    }
  });

  test('macOS draws no About section: its app menu holds those items', async ({ page }) => {
    await mount(page, 'MacIntel');
    await expect(page.locator('.launcher__about')).toBeHidden();
    await expect(page.locator('.launcher__about button')).toHaveCount(0);
  });

  for (const [action, title] of [['Über moss', 'moss'], ['Tastaturkurzbefehle', 'Tastaturkurzbefehle']] as const) {
    test(`${action} opens a dialog that fits the window, nothing clipped or overlapping`, async ({ page }) => {
      await switchLocale(page, 'de');
      await page.locator('.launcher__about button', { hasText: action }).click();
      const dialog = page.locator('.moss-modal.visible');
      await expect(dialog.locator('.moss-modal-title')).toHaveText(title);
      await page.waitForFunction(() => {
        const m = document.querySelector('.moss-modal.visible');
        return !!m && getComputedStyle(m).opacity === '1';
      });
      const box = await boxOf(page, '.moss-modal.visible');
      expect(box.top).toBeGreaterThanOrEqual(0);
      expect(box.left).toBeGreaterThanOrEqual(0);
      expect(box.bottom).toBeLessThanOrEqual(LAUNCHER_HEIGHT);
      expect(box.right).toBeLessThanOrEqual(LAUNCHER_WIDTH);
      const audit = await page.evaluate(detect);
      expect(audit.findings).toEqual([]);
    });
  }

  for (const locale of LOCALES) {
    test(`the update line sits under the last row, on one line, with real air under it (${locale})`, async ({ page }) => {
      await switchLocale(page, locale);
      const rows = page.locator('.launcher__settings-row');
      const last = await rows.nth((await rows.count()) - 1).boundingBox();
      const line = await boxOf(page, '.launcher__settings .launcher__update');
      const panel = await boxOf(page, '.launcher__settings');
      expect(last).not.toBeNull();
      expect(line.top).toBeGreaterThanOrEqual(last!.y + last!.height);
      expect(line.height).toBeLessThanOrEqual(20);
      expect(panel.bottom - line.bottom).toBeGreaterThanOrEqual(MIN_BOTTOM_AIR - 0.5);
    });

    test(`nothing scrolls in the window (${locale})`, async ({ page }) => {
      // The launcher is not resizable, so a scrollable body has no way out.
      await switchLocale(page, locale);
      const overflow = await page.locator('.launcher__settings-body').evaluate(
        (el) => el.scrollHeight - el.clientHeight,
      );
      expect(overflow).toBeLessThanOrEqual(1);
    });

    test(`the bar says moss's name in the hand that language writes it in (${locale})`, async ({ page }) => {
      await switchLocale(page, locale);
      // The title only draws with the panel closed (claim 4), and this is the
      // one test that measures the title rather than its absence.
      await page.evaluate(() =>
        document.getElementById('launcher-app-settings')!.setAttribute('hidden', ''),
      );
      const expected = UI_STRINGS[locale]['launcher.wordmark'];
      const title = page.locator('.launcher__title');
      const name = title.locator('.moss-wordmark');
      await expect(name).toHaveText(expected);
      // The pair declares its language, in the same write as the text.
      // Asserted separately because `:lang()` inherits: with this attribute
      // dropped the rules below still match, off the <html> lang, and every
      // other assertion here passes while the pairing the CSS comment rests on
      // is gone. Verified by removing the write and watching only this fail.
      await expect(title).toHaveAttribute('lang', locale);
      // The mark is sized to the name's full-letter band (mark.css): 14px
      // beside `moss`, 18px beside 青苔. The box is what the CSS sets; the ink
      // it yields is the measured table's business.
      const mark = await title
        .locator('.moss-mark svg')
        .evaluate((el) => el.getBoundingClientRect().height);
      // Keyed the way the CSS is — on `zh`, not on `en` — so a fourth locale
      // arriving later is sized as Latin by both, or by neither.
      const chinese = locale.startsWith('zh');
      expect(mark).toBe(chinese ? 18 : 14);

      const type = await name.evaluate((el) => {
        const cs = getComputedStyle(el);
        return { family: cs.fontFamily, size: cs.fontSize, weight: cs.fontWeight };
      });

      if (!chinese) {
        // The Chinese arm must not reach the Latin name: 16px of a brush face
        // is the wrong size AND the wrong hand for `moss`.
        expect(type.family).not.toContain('Moss Long Cang');
        expect(type.size).toBe('12px');
        expect(type.weight).toBe('600');
        return;
      }

      // `:lang(zh)` matched, and the arm it selects is the whole treatment.
      expect(type.family).toContain('Moss Long Cang');
      expect(type.size).toBe('16px');
      // 400 against the bar's 600: the face ships one weight, and a webview
      // asked for a heavier one synthesizes it by thickening the strokes.
      expect(type.weight).toBe('400');

      // And the face is really there. A broken `url()`, a payload that fails
      // to decode, or a `unicode-range` that misses a character all leave the
      // rule above intact and the text set in the fallback.
      const loaded = await page.evaluate(async (text) => {
        await document.fonts.load('16px "Moss Long Cang"', text);
        return document.fonts.check('16px "Moss Long Cang"', text);
      }, expected);
      expect(loaded, 'the Long Cang subset did not load, or does not cover 青苔').toBe(true);
    });
  }

  // Every preset, not just the extremes: the failure this replaced scaled with
  // the font, so a gate that only checked 18px would have called it fixed.
  for (const px of EDITOR_FONT_SIZE_STEPS) {
    test(`"Aa" sits on the slider's line at ${px}px`, async ({ page }) => {
      await setFontSize(page, px);
      // 1.5px: under half a device pixel of visible drift at 2x, and clear of
      // the ~0.8px worst case the two engines' font metrics actually produce.
      expect(Math.abs(await inkOffsetFromTrack(page))).toBeLessThanOrEqual(1.5);
    });
  }

  test('the preview stays a fixed box under the thumb being dragged', async ({ page }) => {
    // The preview is redrawn at every preset, so neither the track's x nor the
    // row's height may follow it — otherwise the control moves under the
    // pointer that is currently changing it.
    const lefts: number[] = [];
    const heights: number[] = [];
    for (const px of [11, 13, 18]) {
      await setFontSize(page, px);
      lefts.push((await boxOf(page, '.moss-font-slider__range')).left);
      heights.push((await boxOf(page, '.moss-font-slider__preview')).height);
    }
    expect(Math.max(...lefts) - Math.min(...lefts)).toBeLessThanOrEqual(0.5);
    expect(Math.max(...heights) - Math.min(...heights)).toBeLessThanOrEqual(0.5);
  });

  test('the settings gear stays reachable over the open settings panel', async ({ page }) => {
    // The panel is `position:absolute; inset:0`, so it covers the gear unless
    // the title bar wins on stacking — and the gear is the only pointer way
    // back out of the panel. Asked as "what does a click at that point hit",
    // which is the only form of the question the user can feel.
    const gear = await boxOf(page, '#launcher-settings-button');
    const hit = await page.evaluate(
      ([x, y]) => document.elementFromPoint(x, y)?.closest('button')?.id ?? 'nothing',
      [gear.left + gear.width / 2, gear.top + gear.height / 2],
    );
    expect(hit).toBe('launcher-settings-button');
  });

  test('the settings gear position mirrors the native window controls', async ({ page }) => {
    // macOS: own-titlebar class set, no controls-trailing,
    // gear at right; Windows: both own-titlebar and controls-trailing,
    // gear moves to left (opposite corner from native caption buttons).
    const gear = await boxOf(page, '#launcher-settings-button');
    const bar = await boxOf(page, '.launcher__bar');

    // Check macOS case: own-titlebar should be present, controls-trailing absent, gear at right edge
    const hasOwnTitlebar = await page.evaluate(() => document.body.classList.contains('own-titlebar'));
    if (hasOwnTitlebar) {
      expect(gear.right).toBeLessThan(bar.right + 1); // at right edge (12px from right + width)
      expect(gear.left).toBeGreaterThan(bar.left + bar.width / 2); // clearly on right side
    }

    // Neither own-titlebar nor controls-trailing: the gear stays at right
    await page.evaluate(() => document.body.classList.remove('own-titlebar'));
    const gearLinux = await boxOf(page, '#launcher-settings-button');
    const barLinux = await boxOf(page, '.launcher__bar');
    expect(gearLinux.right).toBeLessThan(barLinux.right + 1);

    // Check Windows case: both own-titlebar and controls-trailing set, gear at left edge
    await page.evaluate(() => {
      document.body.classList.add('own-titlebar');
      document.body.classList.add('controls-trailing');
    });
    const gearWin = await boxOf(page, '#launcher-settings-button');
    const barWin = await boxOf(page, '.launcher__bar');
    expect(gearWin.left).toBeLessThan(barWin.left + 50); // at left edge
    expect(gearWin.left).toBeGreaterThanOrEqual(barWin.left); // not past left edge
  });

  test('the caption buttons draw only where moss owns the whole Windows caption, and the title stays centered', async ({ page }) => {
    // Default mount is the macOS case: own-titlebar, no controls-trailing.
    // decorations(false) never ran there, so the buttons must not even paint.
    await expect(page.locator('#launcher-caption-minimize')).toBeHidden();
    await expect(page.locator('#launcher-caption-close')).toBeHidden();

    // Flip to the Windows case (both classes), and close the
    // settings panel the harness mounts open by default: `.launcher__title`
    // is hidden while it's up (see "the bar's title yields to the panel's
    // own" below), which would zero out the box this test measures.
    await page.evaluate(() => {
      document.body.classList.add('controls-trailing');
      document.getElementById('launcher-app-settings')!.setAttribute('hidden', '');
    });

    const bar = await boxOf(page, '.launcher__bar');
    const title = await boxOf(page, '.launcher__title');
    const minimize = await boxOf(page, '#launcher-caption-minimize');
    const close = await boxOf(page, '#launcher-caption-close');

    await expect(page.locator('#launcher-caption-minimize')).toBeVisible();
    await expect(page.locator('#launcher-caption-close')).toBeVisible();

    // THE REGRESSION THIS GATE EXISTS FOR: position:absolute siblings of
    // .launcher__gear must not disturb .launcher__bar's centering of
    // .launcher__title. A flex child in their place would widen the flex line
    // and pull the title off-center — exactly what this design exists to fix.
    const barCenter = bar.left + bar.width / 2;
    const titleCenter = title.left + title.width / 2;
    expect(Math.abs(titleCenter - barCenter)).toBeLessThan(1);

    // Close is rightmost (the universal caption convention); minimize is its
    // trailing-adjacent neighbour, both inside the bar's own box.
    expect(close.right).toBeLessThanOrEqual(bar.right + 0.5);
    expect(minimize.right).toBeLessThanOrEqual(close.left + 0.5);
    expect(minimize.left).toBeGreaterThanOrEqual(bar.left);

    // Reachable, the same "what does a click at that point hit" question the
    // settings-gear test above asks — a caption button under an invisible
    // overlapping layer would be exactly as useless as a mispositioned one.
    const hit = await page.evaluate(
      ([x, y]) => document.elementFromPoint(x, y)?.closest('button')?.id ?? 'nothing',
      [close.left + close.width / 2, close.top + close.height / 2],
    );
    expect(hit).toBe('launcher-caption-close');
  });

  test("the bar's title yields to the panel's own", async ({ page }) => {
    // Two titles centred a pixel apart (44px bar, 46px panel titlebar, both
    // pinned to the top). The bar cannot be the one to
    // move — it is the drag region and it holds the gear — so the title inside
    // it is hidden while the panel is open.
    await expect(page.locator('.launcher__settings-title')).toBeVisible();
    await expect(page.locator('.launcher__title')).toBeHidden();

    // Closed, the same title must be drawn — otherwise this test passes just as
    // well with `.launcher__title` deleted, or with `own-titlebar` never set.
    await page.evaluate(() =>
      document.getElementById('launcher-app-settings')!.setAttribute('hidden', ''),
    );
    await expect(page.locator('.launcher__title')).toBeVisible();
  });
});

// ── Home: the site list, the actions and the drop overlay ──────────────────

const mainHtml = ((): string => {
  const html = readFileSync(resolve(ROOT, 'app/launcher/launcher.html'), 'utf8');
  const open = html.indexOf('<main class="launcher">');
  const close = html.indexOf('</main>', open);
  if (open < 0 || close < 0) throw new Error('launcher.html has no <main class="launcher">');
  const toasts = html.match(/<div id="moss-toast-container"[^>]*><\/div>/)?.[0];
  if (!toasts) throw new Error('launcher.html has no toast container');
  return html.slice(open, close + '</main>'.length) + toasts;
})();

const homeBundle = buildSync({
  entryPoints: [resolve(HERE, 'harness', 'launcher-home-harness.ts')],
  bundle: true,
  format: 'iife',
  platform: 'browser',
  target: 'safari15',
  define: { __LAUNCHER_MAIN_HTML__: JSON.stringify(mainHtml) },
  alias: {
    '@tauri-apps/api/core': STUB('core.ts'),
    '@tauri-apps/api/event': STUB('event.ts'),
    '@tauri-apps/api/window': STUB('window.ts'),
    '@tauri-apps/plugin-log': STUB('plugin.ts'),
    '@tauri-apps/plugin-opener': STUB('plugin.ts'),
  },
  write: false,
}).outputFiles[0].text;

type Row = { path: string; name: string; location: string; lastOpened: string; status: { kind: string; volume?: string } };
const site = (name: string, location: string, status: Row['status'] = { kind: 'Ready' }): Row => ({
  path: `/Users/a/${location}/${name}`, name, location, lastOpened: '2026-10-20T10:00:00.000Z', status,
});
const MANY: Row[] = [
  site('garden-records', 'Sites › Gardens'),
  site('The Old Harbor', 'Nextcloud'),
  site('Harbor Theatre', 'iCloud Drive › Harbor Website'),
  site('site', 'Projects › live-check', { kind: 'Missing' }),
  site('An exceptionally long site name that cannot possibly fit on one row of the launcher', 'A very long parent folder name › and an even longer grandparent folder'),
  site('观星者手记', 'iCloud Drive › 观星者资料'),
  site('Archive', 'Archive › sites', { kind: 'Unmounted', volume: 'Archive' }),
  ...Array.from({ length: 7 }, (_, i) => site(`site-${i}`, 'Sites')),
];

async function mountHome(page: Page, rows: Row[], locale: string): Promise<void> {
  await page.setContent(PAGE);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addScriptTag({ content: homeBundle });
  await page.waitForSelector('body[data-mounted="yes"]');
  await page.evaluate(
    ([r, l]) => (window as unknown as { __home: { show(r: unknown, l: string): Promise<void> } }).__home.show(r, l),
    [rows, locale] as const,
  );
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
}

/** What Rust says on home for an update that is ready, in each language
 *  (`update_line_ready`, `update_line_restart` in app_strings.rs). */
type Line = { home: string | null; settings: string; action: { label: string; event: string; variant: null } | null };
const readyLine = (home: string, label: string): Line => ({ home, settings: '', action: { label, event: 'update:install', variant: null } });
const READY: Record<(typeof LOCALES)[number], Line> = {
  en: readyLine('moss update ready', 'Restart'),
  de: readyLine('moss-Update bereit', 'Neu starten'),
  'zh-hans': readyLine('青苔更新已就绪', '重启'),
  'zh-hant': readyLine('青苔更新已就緒', '重新啟動'),
};
const showLine = (page: Page, line: Line | null) =>
  page.evaluate((l) => (window as unknown as { __home: { update(l: unknown): Promise<void> } }).__home.update(l), line);

test.describe('launcher home', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: LAUNCHER_WIDTH, height: LAUNCHER_HEIGHT });
  });

  for (const locale of LOCALES) {
    test(`an update line sits at the foot, under the hint, on one line, and costs the list under half a row (${locale})`, async ({ page }) => {
      await mountHome(page, MANY, locale);
      await showLine(page, READY[locale]);
      const line = await boxOf(page, '#launcher-update');
      const hint = await boxOf(page, '.launcher__hint');
      expect(await page.locator('#launcher-update').textContent()).toBe(`${READY[locale].home} · ${READY[locale].action!.label}`);
      expect(line.top).toBeGreaterThanOrEqual(hint.bottom);
      expect(line.bottom).toBeLessThanOrEqual(LAUNCHER_HEIGHT - 8);
      expect(line.height).toBeLessThanOrEqual(20);
      const rows = await page.locator('.launcher__site-rows').evaluate((el) =>
        el.clientHeight / (el.firstElementChild as HTMLElement).getBoundingClientRect().height);
      // Six rows without it; the line is there only until the update is
      // installed, and a cut-off row says the list scrolls.
      expect(rows).toBeGreaterThanOrEqual(5.5);
    });
  }

  // One element draws every tooltip, the "Copied" answer among them, so its look is asked for once.
  const LONG = `Library/Mobile Documents/iCloud~com~example~notes/Documents/${'A Long Folder Name/'.repeat(8)}Vault`;
  for (const [trigger, path] of [['.launcher__site-open', 'Documents/Vault'], ['.launcher__site-open', LONG], ['#launcher-settings-button', 'Documents/Vault']]) {
    test(`the tooltip on ${trigger} for ${path.length} characters is a small filled label inside the window`, async ({ page }) => {
      await mountHome(page, [site('garden-records', path)], 'en');
      await page.locator(trigger).first().hover();
      const tip = page.locator('#moss-tooltip-singleton.visible');
      await expect(tip).toBeVisible();
      const look = await tip.evaluate((el) => {
        const s = getComputedStyle(el);
        const r = el.getBoundingClientRect();
        const range = document.createRange();
        range.selectNodeContents(el);
        const t = range.getBoundingClientRect();
        return { position: s.position, size: s.fontSize, filled: s.backgroundColor !== 'rgba(0, 0, 0, 0)', inside: r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight, cut: t.right > r.right + 0.5 || t.left < r.left - 0.5, w: r.width };
      });
      expect(look).toMatchObject({ position: 'fixed', size: '11px', filled: true, inside: true, cut: false });
    });
  }

  for (const [what, path] of [['short', 'Documents/Vault'], ['long', LONG]]) {
    test(`a real click on the middle of a site row opens it while its ${what} tooltip shows`, async ({ page }) => {
      await mountHome(page, [site('garden-records', path)], 'en');
      const row = page.locator('.launcher__site-open').first();
      await row.hover();
      await expect(page.locator('#moss-tooltip-singleton.visible')).toBeVisible();
      const box = (await page.locator('.launcher__site').first().boundingBox())!;
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
      expect(await page.evaluate(() => (window as unknown as { __opened?: number }).__opened)).toBe(1);
    });
  }

  test('the label after copying from a toast is a small filled label inside the window', async ({ page }) => {
    await mountHome(page, [], 'en');
    await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: { writeText: async () => {} }, configurable: true }));
    await page.evaluate(() => (window as unknown as { __home: { copyToast(v: string): void } }).__home.copyToast('3f9a1c'));
    const copy = page.locator('#moss-toast-container .moss-copy-btn');
    await copy.click();
    const tip = page.locator('#moss-tooltip-singleton.visible');
    await expect(tip).toHaveText('Copied');
    expect(await tip.evaluate((el) => {
      const r = el.getBoundingClientRect();
      return { position: getComputedStyle(el).position, filled: getComputedStyle(el).backgroundColor !== 'rgba(0, 0, 0, 0)', inside: r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight };
    })).toEqual({ position: 'fixed', filled: true, inside: true });
  });

  test('home shows nothing when no update waits', async ({ page }) => {
    await mountHome(page, MANY.slice(0, 3), 'en');
    await showLine(page, { home: null, settings: 'moss 0.15.19', action: null });
    expect(await page.locator('#launcher-update').isHidden()).toBe(true);
  });

  for (const locale of LOCALES) {
    test(`first run centres the actions near 55% of the window (${locale})`, async ({ page }) => {
      await mountHome(page, [], locale);
      const home = await boxOf(page, '.launcher__home');
      const share = home.mid / LAUNCHER_HEIGHT;
      expect(share).toBeGreaterThan(0.5);
      expect(share).toBeLessThan(0.62);
      expect(await page.locator('#launcher-sites').isHidden()).toBe(true);
    });

    test(`the list shows six rows before it scrolls, and nothing overflows sideways (${locale})`, async ({ page }) => {
      await mountHome(page, MANY, locale);
      const rows = page.locator('.launcher__site-rows');
      const { client, rowHeight, scrollW, clientW } = await rows.evaluate((el) => ({
        client: el.clientHeight,
        rowHeight: (el.firstElementChild as HTMLElement).getBoundingClientRect().height,
        scrollW: el.scrollWidth,
        clientW: el.clientWidth,
      }));
      expect(client / rowHeight).toBeGreaterThanOrEqual(5.9);
      expect(scrollW).toBeLessThanOrEqual(clientW);
      const card = await boxOf(page, '.launcher__sites');
      const actions = await boxOf(page, '.launcher__home');
      expect(card.bottom).toBeLessThanOrEqual(actions.top);
      expect(actions.bottom).toBeLessThanOrEqual(LAUNCHER_HEIGHT);
    });

    test(`a short list keeps the card to its rows, centres the actions, and sets the hint in the space below (${locale})`, async ({ page }) => {
      await mountHome(page, MANY.slice(0, 3), locale);
      const card = await boxOf(page, '.launcher__sites');
      const lastRow = await page.locator('.launcher__site').last().evaluate((el) => el.getBoundingClientRect().bottom);
      expect(card.bottom - lastRow).toBeLessThanOrEqual(12);
      const home = await boxOf(page, '.launcher__home');
      const actions = await boxOf(page, '.launcher__home > .launcher__actions');
      const status = await boxOf(page, '#launcher-status');
      const hint = await boxOf(page, '.launcher__hint');
      // The actions (with the status line under them) sit at the ground's centre.
      expect(Math.abs((actions.top + status.bottom) / 2 - home.mid)).toBeLessThanOrEqual(8);
      // The hint is centred in what is left below them, well clear of the buttons.
      expect(Math.abs(hint.mid - (status.bottom + home.bottom) / 2)).toBeLessThanOrEqual(8);
      expect(hint.top - actions.bottom).toBeGreaterThan(30);
    });

    test(`a long list keeps the hint close under the actions (${locale})`, async ({ page }) => {
      await mountHome(page, MANY, locale);
      const actions = await boxOf(page, '.launcher__home > .launcher__actions');
      const hint = await boxOf(page, '.launcher__hint');
      expect(hint.top - actions.bottom).toBeLessThanOrEqual(40);
      // No air is held above the actions for the hint's sake: its height counts once.
      const home = await boxOf(page, '.launcher__home');
      expect(actions.top - home.top).toBeLessThanOrEqual(1);
      expect(home.bottom - hint.bottom).toBeLessThanOrEqual(1);
      expect(hint.bottom).toBeLessThanOrEqual(LAUNCHER_HEIGHT);
    });

    for (const [list, rows] of [['first run', []], ['a short list', MANY.slice(0, 3)], ['a long list', MANY]] as const) {
      test(`the import door stands alone at the centre of the ground on ${list} (${locale})`, async ({ page }) => {
        await mountHome(page, [...rows], locale);
        await page.evaluate(() => (window as unknown as { __home: { offer(v: string): Promise<void> } }).__home.offer('example.com'));
        for (const sel of ['.launcher__home > .launcher__actions', '.launcher__below', '#launcher-status']) {
          expect(await page.locator(sel).isHidden(), sel).toBe(true);
        }
        const home = await boxOf(page, '.launcher__home');
        const door = await boxOf(page, '.launcher__import');
        expect(Math.abs(door.mid - home.mid)).toBeLessThanOrEqual(8);
        // Full measure (28rem, or the ground's width), not shrunk to its label.
        expect(door.width).toBeGreaterThanOrEqual(Math.min(448, home.width) - 1);
        expect(door.left).toBeGreaterThanOrEqual(0);
        expect(door.right).toBeLessThanOrEqual(LAUNCHER_WIDTH);
        expect(door.bottom).toBeLessThanOrEqual(LAUNCHER_HEIGHT);
      });
    }

    test(`the blueprint grid shows around the card, never through it (${locale})`, async ({ page }) => {
      await mountHome(page, MANY.slice(0, 3), locale);
      const alpha = await page.locator('.launcher__sites').evaluate((el) => {
        const m = getComputedStyle(el).backgroundColor.match(/rgba?\(([^)]+)\)/);
        const parts = m ? m[1].split(',').map(Number) : [];
        return parts.length === 4 ? parts[3] : 1;
      });
      expect(alpha).toBe(1);
    });

    test(`a long or CJK name truncates inside its row (${locale})`, async ({ page }) => {
      await mountHome(page, MANY, locale);
      const fits = await page.locator('.launcher__site').evaluateAll((items) =>
        items.every((li) => {
          const row = li.getBoundingClientRect();
          return [...li.querySelectorAll('.launcher__site-name, .launcher__site-loc, .launcher__site-when')].every((n) => {
            const r = n.getBoundingClientRect();
            return r.right <= row.right + 0.5 && r.left >= row.left - 0.5;
          });
        }),
      );
      expect(fits).toBe(true);
    });

    test(`every drop message fits inside the rim (${locale})`, async ({ page }) => {
      await mountHome(page, MANY, locale);
      const verdicts = [
        { kind: 'Site', name: 'Harbor Theatre', location: 'iCloud Drive › Harbor Website' },
        { kind: 'InsideSite', site: 'Harbor Theatre', folder: 'posts' },
        { kind: 'NewSite', name: 'Zine photos for the autumn issue' },
        { kind: 'Document', name: 'about.md' },
        { kind: 'DocumentInOpenSite', name: 'about.md', site: 'Harbor Theatre' },
        { kind: 'Unsupported', name: 'poster.pdf' },
        { kind: 'Several', count: 3 },
      ];
      for (const v of verdicts) {
        await page.evaluate((x) => (window as unknown as { __home: { hold(v: unknown): Promise<void> } }).__home.hold(x), v);
        // Drawn over the list, not under it: a later sibling with a lower tier
        // than the content's would measure fine and never be seen.
        await expect(page.locator('.launcher__drop')).toHaveCSS('opacity', '1');
        const [dropZ, contentZ] = await page.evaluate(() =>
          ['.launcher__drop', '.launcher__content'].map((s) => Number(getComputedStyle(document.querySelector(s)!).zIndex)),
        );
        expect(dropZ).toBeGreaterThan(contentZ);
        const overlay = await boxOf(page, '.launcher__drop');
        for (const sel of ['.launcher__drop-title', '.launcher__drop-detail']) {
          const b = await boxOf(page, sel);
          expect(b.left, `${v.kind} ${sel}`).toBeGreaterThanOrEqual(overlay.left + 12);
          expect(b.right, `${v.kind} ${sel}`).toBeLessThanOrEqual(overlay.right - 12);
          expect(b.bottom, `${v.kind} ${sel}`).toBeLessThanOrEqual(overlay.bottom - 12);
        }
      }
    });
  }

  for (const theme of ['light', 'dark']) {
    test(`the filter is 128 by 24 and menus clear both kinds of scrollbar (${theme})`, async ({ page }) => {
      await mountHome(page, MANY, 'en');
      await page.evaluate((theme) => document.documentElement.dataset.theme = theme, theme);
      await page.mouse.move(0, 0);
      const filter = page.locator('#launcher-site-filter');
      const box = await filter.boundingBox();
      expect(box!.width).toBe(128);
      expect(box!.height).toBe(24);
      await expect(filter).toHaveCSS('box-sizing', 'border-box');
      await expect(filter).toHaveCSS('box-shadow', 'none');
      const rows = page.locator('.launcher__site-rows');
      await expect(rows).toHaveCSS('scrollbar-gutter', 'stable');
      expect(await rows.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);

      const audit = await page.evaluate(detect);
      expect(audit.scrollers).toBe(1);
      expect(audit.findings.filter((f) => f.kind === 'scrollbar')).toEqual([]);

      const firstMenu = page.locator('.launcher__site-more').first();
      const firstRight = await firstMenu.evaluate((el) => el.getBoundingClientRect().right);
      for (const menu of [firstMenu, page.locator('.launcher__site-more').last()]) {
        await menu.scrollIntoViewIfNeeded();
        const reachable = await menu.evaluate((el) => {
          const box = el.getBoundingClientRect();
          return el.contains(document.elementFromPoint(box.right - 2, box.top + box.height / 2));
        });
        expect(reachable).toBe(true);
        await expect(menu).toHaveCSS('opacity', '1');
        await expect(menu).toHaveCSS('visibility', 'visible');
        await menu.click();
        await expect(menu).toHaveAttribute('aria-expanded', 'true');
        await page.keyboard.press('Escape');
        await expect(menu).toHaveAttribute('aria-expanded', 'false');
      }

      await filter.fill('garden-records');
      await expect(page.locator('.launcher__site')).toHaveCount(1);
      expect(await rows.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(false);
      const filteredRight = await firstMenu.evaluate((el) => el.getBoundingClientRect().right);
      expect(Math.abs(filteredRight - firstRight)).toBeLessThanOrEqual(0.5);
      await page.locator('.launcher__sites-label').click();
      await expect(filter).toBeFocused();
      await page.mouse.click(8, LAUNCHER_HEIGHT - 8);
      await expect(filter).not.toBeFocused();
      await page.keyboard.press('Meta+f');
      await expect(filter).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(filter).toHaveValue('');
      await expect(filter).not.toBeFocused();
      await expect(page.locator('.launcher__site')).toHaveCount(MANY.length);
    });
  }

  test('the row controls are visible at rest and big enough to hit', async ({ page }) => {
    await mountHome(page, MANY, 'en');
    for (const sel of ['.launcher__site-more', '.launcher__site-locate']) {
      const b = await page.locator(sel).first().evaluate((el) => el.getBoundingClientRect().toJSON() as DOMRect);
      expect(b.width, sel).toBeGreaterThanOrEqual(24);
      expect(b.height, sel).toBeGreaterThanOrEqual(24);
      const visible = await page.locator(sel).first().evaluate((el) => {
        const cs = getComputedStyle(el);
        return cs.visibility === 'visible' && cs.opacity === '1' && cs.display !== 'none';
      });
      expect(visible, sel).toBe(true);
    }
  });

  test("an address on the person's network is theirs when typed, and refused when a link filled it", async ({ page }) => {
    await mountHome(page, MANY.slice(0, 3), 'en');
    const status = page.locator('#launcher-import p');
    const submit = page.locator('#launcher-import button[type=submit]');
    await page.evaluate(() => (window as unknown as { __home: { offer(v: string, l: boolean): Promise<void> } }).__home.offer('http://192.168.1.5/', true));
    await submit.click();
    await expect(status).toHaveText('This address came from a link. Type it to import it.');
    await expect(submit).toHaveText('Continue');
    await page.screenshot({ path: test.info().outputPath('door-link-refused.png') });
    await page.locator('#launcher-import input').fill('http://192.168.1.5/');
    await submit.click();
    await expect(status).toHaveText('192.168.1.5 · Website · on your network');
    await expect(submit).toHaveText('Bring it in');
    await page.screenshot({ path: test.info().outputPath('door-typed-on-your-network.png') });
    await submit.click();
    await expect.poll(() => page.evaluate(() => (window as unknown as { __home: { started: unknown[] } }).__home.started))
      .toEqual([{ source: 'http://192.168.1.5/', typed: true }]);
  });
});

test.describe('the first-open question', () => {
  type Ask = { ask(saveMs: number, fails: boolean): Promise<void>; answers: boolean[] };
  const ask = (page: Page, saveMs = 0, fails = false) =>
    page.evaluate(([ms, f]) => (window as unknown as { __home: Ask }).__home.ask(ms, f), [saveMs, fails] as const);
  const answers = (page: Page) => page.evaluate(() => (window as unknown as { __home: Ask }).__home.answers);
  const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

  for (const width of [LAUNCHER_WIDTH, 520, 860])
    for (const theme of ['light', 'dark'] as const)
      for (const locale of LOCALES)
        test(`fits at ${width}, with two equal answers side by side (${theme}, ${locale})`, async ({ page }) => {
          await page.setViewportSize({ width, height: LAUNCHER_HEIGHT });
          await page.emulateMedia({ colorScheme: theme });
          await mountHome(page, [], locale);
          await page.evaluate((x) => { document.documentElement.dataset.theme = x; }, theme);
          await ask(page);
          await page.evaluate(() => document.fonts.ready.then(() => undefined));
          const box = await boxOf(page, '.first-open-consent');
          expect(box.top).toBeGreaterThanOrEqual(0);
          expect(box.bottom).toBeLessThanOrEqual(LAUNCHER_HEIGHT);
          expect(box.left).toBeGreaterThanOrEqual(0);
          expect(box.right).toBeLessThanOrEqual(width);
          const looks = await page.locator('.first-open-consent button').evaluateAll((els) => els.map((e) => {
            const { top, right, left, height } = e.getBoundingClientRect();
            const { backgroundColor, color, borderColor, outlineStyle } = getComputedStyle(e);
            return { left, right, same: { top, height, backgroundColor, color, borderColor, outlineStyle } };
          }));
          expect(looks).toHaveLength(2);
          expect(looks[0].same).toEqual(looks[1].same);
          expect(looks[0].right).toBeLessThan(looks[1].left);
          await page.screenshot({ path: resolve(ROOT, `target/test-tmp/first-open-consent/${test.info().project.name}-${width}-${theme}-${locale}.png`) });
        });

  test('a press is busy at once and the question leaves when it is saved', async ({ page }) => {
    await mountHome(page, [], 'en');
    await ask(page, 800);
    await button(page, 'Send').click();
    await expect(button(page, 'Send')).toHaveAttribute('aria-busy', 'true', { timeout: 100 });
    await expect(page.locator('.first-open-consent')).toHaveCount(0);
    expect(await answers(page)).toEqual([true]);
  });

  test('Return and a click outside answer nothing, and Escape is Don’t Send', async ({ page }) => {
    await mountHome(page, [], 'en');
    await ask(page);
    await page.keyboard.press('Enter');
    await page.mouse.click(4, LAUNCHER_HEIGHT - 4);
    expect(await answers(page)).toEqual([]);
    await page.keyboard.press('Tab');
    await page.keyboard.press('Escape');
    await expect(page.locator('.first-open-consent')).toHaveCount(0);
    expect(await answers(page)).toEqual([false]);
  });

  test('a yes that is not saved says so over the question, and a no still leaves', async ({ page }) => {
    await mountHome(page, [], 'en');
    await ask(page, 0, true);
    await button(page, 'Send').click();
    const toast = page.locator('#moss-toast-container > *').first();
    await expect(toast).toBeVisible();
    await expect(page.locator('.first-open-consent')).toBeVisible();
    const { x, y, width, height } = (await toast.boundingBox())!;
    expect(await page.evaluate(([px, py]) => !!document.elementFromPoint(px, py)?.closest('#moss-toast-container'),
      [x + width / 2, y + height / 2] as const), 'the toast is on top').toBe(true);
    await button(page, 'Don’t Send').click();
    await expect(page.locator('.first-open-consent')).toHaveCount(0);
  });
});
