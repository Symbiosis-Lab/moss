import { test, expect } from '../../support/browser-test';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * RENDER GATE: "moving the cursor never changes what you see". CM6's own
 * `.cm-activeLine` class is the one selection-driven class any decoration
 * builder is allowed to read, and only for colour-only suppression — never
 * for layout. This gate proves the layout half of that invariant against the
 * REAL shipped CSS: every `.cm-line`'s geometry must be identical whether or
 * not a line carries `.cm-activeLine`.
 *
 *   npx playwright test --config=playwright/caret-invariant-layout.config.ts
 */

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const stripImports = (css: string) => css.replace(/@import\s+['"][^'"]*['"];/g, '');
const CSS = [
  readFileSync(resolve(ROOT, 'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/shared/tokens.css'), 'utf8'),
  readFileSync(resolve(ROOT, 'node_modules/@symbiosis-lab/moss-ui/src/ui/styles/editor-tokens.css'), 'utf8'),
  stripImports(readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/editor.css"), 'utf8')),
  readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/cm-markdown-style.css"), 'utf8'),
  readFileSync((import.meta.dirname + "/../../../node_modules/@symbiosis-lab/moss-ui/src/ui/editor/cm-block-embeds.css"), 'utf8'),
].join('\n');

// One `.cm-line` per hung/styled construct the editor renders.
const LINES = [
  '<div class="cm-line cm-hung"><span class="cm-hang">## </span><span class="cm-lp-h2">Heading</span></div>',
  '<div class="cm-line cm-hung cm-lp-blockquote"><span class="cm-hang">&gt; </span>quoted text</div>',
  '<div class="cm-line cm-hung"><span class="cm-hang">- </span>a list item</div>',
  '<div class="cm-line">plain prose with <span class="cm-lp-link-dest">a link</span></div>',
];

function fixture(activeLineIndex: number | null): string {
  const body = LINES.map((l, i) =>
    activeLineIndex === i ? l.replace('cm-line', 'cm-line cm-activeLine') : l,
  ).join('\n');
  return `<!doctype html><html><head><meta charset="utf-8"><style>${CSS}</style></head>
    <body><div class="moss-editor"><div class="moss-editor-cm"><div class="cm-editor">
    <div class="cm-scroller"><div class="cm-content">${body}</div></div>
    </div></div></div></body></html>`;
}

async function lineRects(page: import('@playwright/test').Page) {
  return page.$$eval('.cm-line', (els) =>
    els.map((el) => {
      const r = el.getBoundingClientRect();
      return { top: r.top, left: r.left, width: r.width, height: r.height };
    }),
  );
}

test('CARET MOVES SHIFT NOTHING: no line rect changes when the active line changes', async ({ page }) => {
  await page.setContent(fixture(null));
  const baseline = await lineRects(page);
  for (let i = 0; i < LINES.length; i++) {
    await page.setContent(fixture(i));
    const withActive = await lineRects(page);
    expect(withActive, `line ${i} active must not move any line`).toEqual(baseline);
  }
});
