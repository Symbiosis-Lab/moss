import { test, expect, type Page } from '../../support/browser-test';
import { mountEditorChrome } from './harness/mount';

/**
 * RENDER GATE — the kind glyph on every link-completion row.
 *
 * A row's kind is carried as CM6's `Completion.type`, which the library renders
 * as `.cm-completionIcon-<type>` on DOM moss does not own, and the glyph itself
 * is a `::after` pseudo-element in editor.css. jsdom has neither a cascade nor
 * pseudo-element boxes, so "a folder row shows a chevron and a generated page
 * shows a hollow ring" is only ever true in an engine. The rule under test:
 * completion rows carry the file tree's glyphs.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts
 */

const KINDS = ['page', 'asset', 'folder', 'generated', 'heading'] as const;

type Glyph = {
  box: { w: number; h: number };
  after: {
    w: number;
    h: number;
    content: string;
    bg: string;
    radius: string;
    borderRight: number;
    borderLeft: number;
  };
  labelLeft: number;
  iconRight: number;
};

async function readGlyphs(page: Page): Promise<Record<string, Glyph>> {
  await page.evaluate(() => window.__chrome.openAssetCompletion());
  await expect(page.locator('.cm-tooltip-autocomplete')).toBeVisible();
  return page.evaluate((kinds) => {
    const out: Record<string, unknown> = {};
    for (const kind of kinds) {
      const icon = document.querySelector(`.cm-completionIcon-${kind}`) as HTMLElement;
      const row = icon.closest('li')!;
      const label = row.querySelector('.cm-completionLabel')!;
      const r = icon.getBoundingClientRect();
      const a = getComputedStyle(icon, '::after');
      out[kind] = {
        box: { w: r.width, h: r.height },
        after: {
          w: parseFloat(a.width),
          h: parseFloat(a.height),
          content: a.content,
          bg: a.backgroundColor,
          radius: a.borderRadius,
          borderRight: parseFloat(a.borderRightWidth),
          borderLeft: parseFloat(a.borderLeftWidth),
        },
        labelLeft: label.getBoundingClientRect().left,
        iconRight: r.right,
      };
    }
    return out;
  }, KINDS) as Promise<Record<string, Glyph>>;
}

test.beforeEach(async ({ page }) => {
  await mountEditorChrome(page);
});

test('every kind paints a glyph inside one fixed icon box, ahead of the label', async ({
  page,
}) => {
  const g = await readGlyphs(page);
  for (const kind of KINDS) {
    expect(g[kind].box, kind).toEqual({ w: 18, h: 18 });
    // The label starts after the box; a collapsed or overlapping icon fails here.
    expect(g[kind].labelLeft, kind).toBeGreaterThanOrEqual(g[kind].iconRight - 1);
  }
  for (const kind of ['page', 'asset', 'folder', 'generated'] as const) {
    expect(g[kind].after.w, kind).toBeGreaterThan(0);
    expect(g[kind].after.h, kind).toBeGreaterThan(0);
  }
  expect(g.heading.after.content).toBe('"#"');
});

test('a file, a folder and a generated page are three different shapes', async ({ page }) => {
  const g = await readGlyphs(page);
  const transparent = (bg: string) => bg === 'rgba(0, 0, 0, 0)' || bg === 'transparent';
  // File: a filled dot.
  expect(transparent(g.page.after.bg)).toBe(false);
  expect(g.page.after.radius).toBe('50%');
  expect(g.asset.after).toEqual(g.page.after);
  // Generated page: a hollow ring — same round shape as the dot, but drawn as
  // a border with nothing inside, and larger.
  expect(transparent(g.generated.after.bg)).toBe(true);
  expect(g.generated.after.radius).toBe('50%');
  expect(g.generated.after.borderLeft).toBeGreaterThan(0);
  expect(g.generated.after.w).toBeGreaterThan(g.page.after.w);
  // Folder: a chevron — two edges of a square, no fill, no rounding.
  expect(transparent(g.folder.after.bg)).toBe(true);
  expect(g.folder.after.borderRight).toBeGreaterThan(0);
  expect(g.folder.after.borderLeft).toBe(0);
  expect(g.folder.after.radius).not.toBe('50%');
});
