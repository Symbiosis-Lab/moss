import { test, expect, type Page } from '../../support/browser-test';
import { buildSync } from 'esbuild';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { resolveCssImport, assetAliases } from '../../../../../scripts/asset-aliases.mjs';

/**
 * Render gate for the shape rule: every standalone button in the app shell is a capsule — a corner
 * radius of at least half its own smaller dimension. jsdom has no layout
 * engine, so "half of THIS element's actual rendered box" is not a question
 * it can answer; a bare `4px` literal and `9999px` read identically to a DOM
 * with no boxes.
 *
 * Three webviews, three stylesheets, three documents. The main shell loads
 * `style.css`; the editor webview (`editor.html`) loads only `editor.css`
 * (which `@import`s versions.css/file-tree.css/folder-mode.css) plus `find-pill.css` as a JS side-effect import from
 * cm-find.ts; the launcher webview (`launcher.html`) loads only
 * `launcher.css`. Neither editor.html nor launcher.html imports style.css, so
 * a button whose radius rule lives only in editor.css or launcher.css is
 * invisible to a gate that only opens the design-system showcase (which links
 * style.css). editor-buttons.html and launcher-buttons.html (this directory's
 * siblings) link the real editor.css/launcher.css exactly the way their real HTML
 * entry points do, so those classes are checked against the same cascade the app ships.
 *
 * The showcase's APP tab (`#tab-app`) covers what style.css owns. The SITE
 * tab there renders the published site's own design system (a different
 * token set entirely — its `.moss-btn` is a same-named but unrelated site
 * class), and the CARDS tab is more site preview surface; neither is this
 * rule's subject, so both are out of scope by construction (this gate never opens `#tab-site` or `#tab-cards`).
 *
 * Exemptions, each matched against real markup on its real stylesheet in one
 * of the three documents (see EXEMPT_SELECTORS and DOCS below):
 *   - `.moss-surface-handle` — asymmetric weld shape, kept by design.
 *   - `.moss-toast-action:not(.moss-toast-action--primary)` — a plain-text
 *     action with no visible fill or border; a radius on an invisible box is
 *     not a shape claim.
 *   - `.launcher__caption-btn` — Windows' own minimize/close caption
 *     convention, square by platform rule, not moss's.
 *
 * A note on what "computed radius" actually proves: `getComputedStyle(...)
 * .borderTopLeftRadius` reports the SPECIFIED length, not the box's clamped
 * paint — verified directly (both engines): a 100×32px box with
 * `border-radius: 9999px` reads back `9999px`, not the 16px that is actually
 * painted. The check below is sound anyway, for a different reason: CSS's
 * own corner-overlap algorithm can only ever shrink an author's radius, never
 * grow it, so a SPECIFIED value that already clears `min(width,height)/2` is
 * a guarantee the PAINTED corner does too. A literal `4px` on a 32px-tall
 * button fails this assertion honestly — it is both the specified and the
 * painted radius, and it is short of half the height either way.
 *
 *   npx playwright test -c playwright/button-shape.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const DESIGN_SYSTEM = resolve(HERE, '../../../design-system');

/** Selectors this gate does not hold to the capsule rule, each with why. */
const EXEMPT_SELECTORS: Array<{ selector: string; reason: string }> = [
  {
    selector: '.moss-surface-handle',
    reason:
      'asymmetric concentric shape by design — square top (welded flush under its panel), ' +
      'rounded bottom matching the panel\'s own pill radius',
  },
  {
    selector: '.moss-toast-action:not(.moss-toast-action--primary)',
    reason:
      'a plain-text action (the base class and its --secondary variant carry no background or ' +
      'border at rest or on hover) — a corner radius on an invisible box is not a shape claim, ' +
      'same treatment as .moss-link. Only --primary is a filled pill and reads the capsule token.',
  },
  {
    selector: '.launcher__caption-btn',
    reason:
      "Windows' own minimize/close caption convention — square by platform rule, not moss's " +
      '(launcher.css carries the same one-line comment).',
  },
];

interface Doc {
  /** Label for test names and failure messages. */
  name: string;
  /** Absolute file path to the fixture/showcase HTML. */
  file: string;
  /** Container the query is scoped to (avoids the showcase's SITE/CARDS tabs). */
  rootSelector: string;
  /** Every class this document must render at least one instance of. */
  requiredClasses: string[];
  /** Exempt selectors (from EXEMPT_SELECTORS) this document is expected to exercise. */
  expectedExemptSelectors: string[];
  /** Extra setup after navigation — e.g. activating the showcase's APP tab. */
  activate?: (page: Page) => Promise<void>;
}

const DOCS: Doc[] = [
  {
    name: 'main shell (style.css, design-system/index.html #tab-app)',
    file: resolve(DESIGN_SYSTEM, 'index.html'),
    rootSelector: '#tab-app',
    requiredClasses: [
      'moss-btn',
      'moss-icon-button',
      'moss-nav-button',
      'moss-glass-pill',
      'moss-close-button',
      'moss-settings-button',
      'moss-toast-action--primary',
      'moss-toast-close',
      'moss-subscribers__lang-pill',
    ],
    expectedExemptSelectors: ['.moss-surface-handle', '.moss-toast-action:not(.moss-toast-action--primary)'],
    activate: async (page) => {
      await page.evaluate(() => (window as unknown as { switchTab(name: string): void }).switchTab('app'));
      await expect(page.locator('#tab-app')).toHaveClass(/active/);
    },
  },
  {
    name: 'editor webview (editor.css, design-system/editor-buttons.html)',
    file: resolve(DESIGN_SYSTEM, 'editor-buttons.html'),
    rootSelector: 'body',
    requiredClasses: [
      'chip-unified-btn',
      'insert-bar-chip',
      'doc-state-btn',
      'moss-versions__save-toggle',
      'moss-versions__save-confirm',
      'find-pill__btn--prev',
      'find-pill__btn--replace',
    ],
    expectedExemptSelectors: [],
  },
  {
    name: 'launcher webview (launcher.css, design-system/launcher-buttons.html)',
    file: resolve(DESIGN_SYSTEM, 'launcher-buttons.html'),
    rootSelector: 'body',
    requiredClasses: ['launcher__gear', 'launcher__cta', 'launcher__caption-btn'],
    expectedExemptSelectors: ['.launcher__caption-btn'],
  },
];

interface ButtonBox {
  selectorPath: string;
  width: number;
  height: number;
  radii: [number, number, number, number]; // TL, TR, BR, BL
  exempt: boolean;
}

const SHEET_ALIASES = Object.fromEntries(
  Object.entries(assetAliases()).filter(([, dir]) => dir),
) as Record<string, string>;

/** A sheet with its `@import` tree inlined, resolved as Vite resolves it
 *  (package specifiers and the engine's asset aliases), fonts and images inline. */
const bundleSheet = (file: string): string =>
  buildSync({
    entryPoints: [file],
    bundle: true,
    write: false,
    alias: SHEET_ALIASES,
    loader: { '.woff2': 'dataurl', '.woff': 'dataurl', '.ttf': 'dataurl', '.svg': 'dataurl', '.png': 'dataurl' },
    logLevel: 'silent',
  }).outputFiles[0].text;

/** Open a copy of the document with each local stylesheet inlined as one
 *  bundle, since a `file://` page cannot follow the sheets' package
 *  `@import`s. Inlined before the page renders: a sheet swapped in afterwards
 *  starts the buttons' `transition: all` from the unstyled radius. */
async function mount(page: Page, doc: Doc): Promise<void> {
  const dir = dirname(doc.file);
  const html = readFileSync(doc.file, 'utf8')
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace('<head>', `<head><base href="${pathToFileURL(dir).href}/">`)
    .replace(/<link\b([^>]*)>/g, (tag, attrs: string) => {
      const href = attrs.match(/\bhref="([^"]+)"/)?.[1];
      const file = /\brel="stylesheet"/.test(attrs) && href
        ? resolveCssImport(doc.file, href) : null;
      if (!/\brel="stylesheet"/.test(attrs)) return tag;
      if (!file || !existsSync(file)) {
        throw new Error(`Stylesheet ${JSON.stringify(href)} in ${doc.file} does not resolve to a file: ${file}`);
      }
      const keep = attrs.replace(/\s*\b(?:rel|href)="[^"]*"/g, '');
      return `<style${keep}>${bundleSheet(file)}</style>`;
    });
  const copy = resolve(HERE, '../../../../../target/button-shape', basename(doc.file));
  mkdirSync(dirname(copy), { recursive: true });
  writeFileSync(copy, html);
  await page.goto(pathToFileURL(copy).href);
  if (doc.activate) await doc.activate(page);
}

/** Every button-like element inside the document's root, with its box and
 *  the four corner radii `getComputedStyle` reports (the specified length —
 *  see the file header on why that is still the right thing to assert on). */
async function collectButtons(page: Page, doc: Doc): Promise<ButtonBox[]> {
  return page.evaluate(
    ({ rootSelector, exemptSelectors }) => {
      const root = document.querySelector(rootSelector)!;
      const nodes = Array.from(root.querySelectorAll('button, [role="button"], .moss-btn'));
      return nodes.map((el) => {
        const r = el.getBoundingClientRect();
        const cs = getComputedStyle(el);
        const px = (v: string) => parseFloat(v) || 0;
        const label =
          (el.getAttribute('class') || el.tagName.toLowerCase()) +
          (el.textContent ? `:"${el.textContent.trim().slice(0, 24)}"` : '');
        return {
          selectorPath: label,
          width: r.width,
          height: r.height,
          radii: [
            px(cs.borderTopLeftRadius),
            px(cs.borderTopRightRadius),
            px(cs.borderBottomRightRadius),
            px(cs.borderBottomLeftRadius),
          ] as [number, number, number, number],
          exempt: exemptSelectors.some((s) => el.matches(s)),
        };
      });
    },
    { rootSelector: doc.rootSelector, exemptSelectors: EXEMPT_SELECTORS.map((e) => e.selector) },
  );
}

for (const doc of DOCS) {
  test.describe(doc.name, () => {
    test.beforeEach(async ({ page }) => {
      await mount(page, doc);
    });

    test('renders every shell button class this gate checks', async ({ page }) => {
      // A gate that silently finds zero buttons passes for the wrong reason —
      // the ablation this pins is "remove the fixture's button markup", which
      // must fail LOUDLY (missing coverage), not pass quietly (nothing to
      // check).
      for (const cls of doc.requiredClasses) {
        const count = await page.locator(`${doc.rootSelector} .${cls}`).count();
        expect(count, `expected at least one ".${cls}" rendered in ${doc.rootSelector}`).toBeGreaterThan(0);
      }
    });

    test('every button is a capsule, or is a named exemption', async ({ page }) => {
      const buttons = await collectButtons(page, doc);
      expect(buttons.length).toBeGreaterThan(0);

      const failures: string[] = [];
      for (const b of buttons) {
        if (b.exempt) continue;
        if (b.width === 0 || b.height === 0) continue; // not laid out (e.g. a hidden variant) — nothing to measure
        const threshold = Math.min(b.width, b.height) / 2 - 0.5;
        const minRadius = Math.min(...b.radii);
        if (minRadius < threshold) {
          failures.push(
            `${b.selectorPath}: min corner radius ${minRadius.toFixed(2)}px < ${threshold.toFixed(2)}px ` +
              `(box ${b.width.toFixed(1)}x${b.height.toFixed(1)}, radii [${b.radii.map((n) => n.toFixed(1)).join(', ')}])`,
          );
        }
      }
      expect(failures, failures.join('\n')).toEqual([]);
    });

    if (doc.expectedExemptSelectors.length) {
      test('the named exemptions this document exercises are real, not dead weight', async ({ page }) => {
        // If nothing in the checked document ever matches an exempt selector,
        // that selector is not exercising anything here and would go stale
        // and silent.
        for (const selector of doc.expectedExemptSelectors) {
          const count = await page.locator(`${doc.rootSelector} ${selector}`).count();
          expect(count, `expected "${selector}" to appear in ${doc.rootSelector} (the exemption has nothing to exempt)`).toBeGreaterThan(
            0,
          );
        }
      });
    }
  });
}

test('every EXEMPT_SELECTORS entry is claimed by at least one document', () => {
  // A stale exemption that no document's expectedExemptSelectors names would
  // never be checked by the test above — this is the second half of that
  // guarantee, over the static list rather than the live DOM.
  const claimed = new Set(DOCS.flatMap((d) => d.expectedExemptSelectors));
  const unclaimed = EXEMPT_SELECTORS.map((e) => e.selector).filter((s) => !claimed.has(s));
  expect(unclaimed, `exemption(s) not claimed by any DOCS entry's expectedExemptSelectors: ${unclaimed.join(', ')}`).toEqual([]);
});
