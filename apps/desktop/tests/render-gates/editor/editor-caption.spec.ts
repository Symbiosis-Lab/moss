import { test, expect, type Page } from '../../support/browser-test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Render gate for the editor webview's OWN Windows caption.
 *
 * Split and preview-only leave the caption to the preview webview's row
 * (main-shell-caption.spec.ts). Full-width editor and document
 * mode have no preview to draw one, so this webview draws the SAME three
 * buttons itself — gated on body.own-titlebar.controls-trailing.owns-caption,
 * where owns-caption is the STATE half (utils/fullscreen-class.ts's
 * applyCaptionOwnerClass) layered on the PLATFORM half every Windows boot
 * already carries.
 *
 * Two claims, both cascade-blind to jsdom — computed positions and computed
 * `display` under a class predicate:
 *
 * 1. THE ROW ONLY DRAWS WHERE THIS WEBVIEW OWNS THE CAPTION. Hidden on macOS
 *    (own-titlebar alone), hidden on Windows SPLIT mode (own-titlebar +
 *    controls-trailing, no owns-caption — the preview owns it there), visible
 *    and flush at the window's top-right the moment owns-caption joins them.
 *
 * 2. THE CAPTION ROW NEVER PAINTS OVER .nav-right. It sits BESIDE it in the
 *    same 48px band, not stacked above it — the same collision as
 *    main-shell-caption.spec.ts proves for the nav pill.
 *
 * Button click/hover wiring is NOT re-tested here: wireMainShellCaptionButtons
 * is the SAME function main-shell-caption.spec.ts already proves against
 * index.html's identical ids.
 *
 *   npx playwright test -c playwright/editor-caption.config.ts
 *
 * Runs in CI as part of `pnpm run test:render-gates`.
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');

/**
 * Lift `<div class="nav-surface" id="nav-surface">...</div>` whole out of
 * editor.html — same reasoning as main-shell-caption.spec.ts's
 * extractBalancedDiv: a hand-built likeness of the row could drift from what
 * moss actually ships, and this gate would measure the drift's absence
 * rather than the real thing.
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

const navSurfaceHtml = ((): string => {
  const html = readFileSync(resolve(ROOT, 'app/editor/editor.html'), 'utf8');
  return extractBalancedDiv(html, '<div class="nav-surface" id="nav-surface">');
})();

// Same stylesheet-loading shape as main-shell-caption.spec.ts: tokens.css and
// primitives.css loaded on their own (an `@import` inside an injected <style>
// resolves against `about:blank` with no server behind it) — primitives.css
// is where the shared `.moss-caption-btn*` button rules the three
// button ids need (reusing the file both style.css and editor.css already
// import, rather than adding a third); the dozen OTHER partials editor.css
// imports (file-tree.css, modal.css, cm-live-preview.css, …) are stripped —
// nav-surface/.nav-right/.nav-caption's OWN rules depend on neither them nor
// primitives.css, only on tokens custom properties.
const stripImports = (css: string): string => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const readSheet = (p: string): string => readFileSync(resolve(ROOT, p), 'utf8');

const sheets = [
  readSheet('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'),
  readSheet('node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/primitives.css'),
  stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"), 'utf8')),
];

const PAGE = `<!doctype html><html lang="en"><head><meta charset="utf-8">
  <style>html,body{margin:0;padding:0}</style>
</head><body></body></html>`;

async function mount(page: Page, bodyClasses: string[]): Promise<void> {
  await page.setContent(PAGE);
  for (const content of sheets) await page.addStyleTag({ content });
  await page.addStyleTag({ content: '*,*::before,*::after{transition:none!important;animation:none!important}' });
  await page.evaluate((classes) => document.body.classList.add(...classes), bodyClasses);
  await page.evaluate((html) => document.body.insertAdjacentHTML('afterbegin', html), navSurfaceHtml);
}

const boxOf = (page: Page, sel: string) =>
  page.locator(sel).evaluate((el) => {
    const r = el.getBoundingClientRect();
    return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, width: r.width, height: r.height };
  });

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

/** True when two axis-aligned boxes overlap at all (touching edges are not an overlap). */
function intersects(
  a: { top: number; bottom: number; left: number; right: number },
  b: { top: number; bottom: number; left: number; right: number },
): boolean {
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}

test.describe('editor own caption', () => {
  test('macOS (own-titlebar alone): the row never renders', async ({ page }) => {
    await mount(page, ['own-titlebar']);
    await expect(page.locator('#nav-caption')).toBeHidden();
    for (const id of ['moss-caption-minimize', 'moss-caption-maximize', 'moss-caption-close']) {
      await expect(page.locator(`#${id}`)).toBeHidden();
    }
  });

  test('Windows split mode (own-titlebar + controls-trailing, no owns-caption): the row never renders', async ({
    page,
  }) => {
    // The preview webview owns the caption in split/preview-only, unchanged —
    // platform alone is not
    // enough, this webview must also be told it owns the caption right now.
    // Checked on the buttons themselves, not just #nav-caption: the wrapper's
    // own box is not a substitute — every button inside is position:absolute
    // (out of flow, for its own right:0/46/92 offset to work), so a wrapper
    // with no explicit width would report an empty box whether or not it was
    // actually hidden, and this check would pass for the wrong reason.
    await mount(page, ['own-titlebar', 'controls-trailing']);
    await expect(page.locator('#nav-caption')).toBeHidden();
    for (const id of ['moss-caption-minimize', 'moss-caption-maximize', 'moss-caption-close']) {
      await expect(page.locator(`#${id}`)).toBeHidden();
    }
  });

  test.describe('Windows, this webview owns the caption (own-titlebar + controls-trailing + owns-caption)', () => {
    test.beforeEach(async ({ page }) => {
      await mount(page, ['own-titlebar', 'controls-trailing', 'owns-caption']);
    });

    test('all three buttons render, flush at the window top, right-ordered close/maximize/minimize', async ({
      page,
    }) => {
      for (const id of ['moss-caption-minimize', 'moss-caption-maximize', 'moss-caption-close']) {
        await expect(page.locator(`#${id}`)).toBeVisible();
      }
      const minimize = await boxOf(page, '#moss-caption-minimize');
      const maximize = await boxOf(page, '#moss-caption-maximize');
      const close = await boxOf(page, '#moss-caption-close');

      // Flush at the window's top-right corner — same anchor the
      // preview's own row uses, and platform::sync_overlay's overlay_rect
      // assumes (y always 0) regardless of which webview is drawing it.
      for (const box of [minimize, maximize, close]) {
        expect(box.top).toBe(0);
        expect(box.height).toBe(48); // --moss-caption-btn-h
        expect(box.width).toBe(46); // --moss-caption-btn-w
      }
      const viewport = page.viewportSize()!;
      expect(close.right).toBe(viewport.width);
      expect(maximize.right).toBe(close.left);
      expect(minimize.right).toBe(maximize.left);
    });

    test('every title-row control and the window buttons share one midline and one box height, restored and maximized', async ({ page }) => {
      const sels = ['#moss-caption-minimize', '#moss-caption-maximize', '#moss-caption-close', '#editor-create-btn', '#editor-create-caret'];
      for (const maximized of [false, true]) {
        await page.locator('#moss-caption-maximize').evaluate((el, m) => el.setAttribute('data-maximized', String(m)), maximized);
        const rows = await midlineOffsets(page, '#nav-caption', sels);
        const caption = rows.filter((r) => r.sel.includes('caption'));
        for (const r of rows) {
          expect.soft(Math.abs(r.box), `${r.sel} box centre off the midline (maximized=${maximized})`).toBeLessThanOrEqual(0.5);
          expect.soft(Math.abs(r.glyph), `${r.sel} glyph centre off the midline (maximized=${maximized})`).toBeLessThanOrEqual(0.5);
        }
        expect(new Set(caption.map((r) => r.height)).size, 'caption buttons share one box height').toBe(1);
        expect(new Set(caption.map((r) => r.glyphSize)).size, 'caption glyphs share one size, restore included').toBe(1);
      }
    });

    test('the caption row never intersects .nav-right — it sits beside it, not stacked above it', async ({
      page,
    }) => {
      const navRight = await boxOf(page, '#nav-right');
      const navCaption = await boxOf(page, '#nav-caption');
      expect(intersects(navRight, navCaption)).toBe(false);
      // And it is a real retreat, not a coincidence of a wide viewport: .nav-right
      // must actually have moved off the caption zone's 138px, not merely fit
      // beside it by accident.
      expect(navRight.right).toBeLessThanOrEqual(navCaption.left);
    });
  });
});
