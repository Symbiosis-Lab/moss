import { packageDir } from "../../../../../scripts/asset-aliases.mjs";
import { describe, test, expect } from 'vitest';
import * as fs from 'node:fs';
import * as path from 'node:path';

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


const TOKENS_CSS = fs.readFileSync(
  UI + "/styles/shared/tokens.css",
  'utf-8'
);

const EDITOR_CSS = fs.readFileSync(
  UI + "/editor/editor.css",
  'utf-8'
);

const FILE_TREE_CSS = fs.readFileSync(
  UI + "/editor/file-tree.css",
  'utf-8'
);

const EDITOR_TOKENS_CSS = fs.readFileSync(
  UI + "/styles/editor-tokens.css",
  'utf-8'
);

const LAUNCHER_CSS = fs.readFileSync(
  path.resolve(__dirname, '../../launcher/launcher.css'),
  'utf-8'
);

const STYLE_CSS = fs.readFileSync(
  UI + "/style.css",
  'utf-8'
);

/**
 * Extract the value of a CSS custom property from a specific block.
 * blockPattern matches the selector/rule context (e.g., '[data-theme="dark"]').
 */
function getTokenValue(css: string, blockPattern: string, property: string): string | null {
  // Find the block matching the pattern
  const blockRegex = new RegExp(
    blockPattern.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '\\s*\\{([^}]+)\\}',
    's'
  );
  const blockMatch = css.match(blockRegex);
  if (!blockMatch) return null;

  const block = blockMatch[1];
  const propRegex = new RegExp(`${property.replace(/[.*+?^${}()|[\]\\-]/g, '\\$&')}\\s*:\\s*([^;]+);`);
  const propMatch = block.match(propRegex);
  return propMatch ? propMatch[1].trim() : null;
}

describe('Dark mode text tokens', () => {
  test('--moss-color-text is #c8c3bc in dark mode (softer than #e8e6e3)', () => {
    const value = getTokenValue(TOKENS_CSS, '[data-theme="dark"]', '--moss-color-text');
    expect(value).toBe('#c8c3bc');
  });

  test('--moss-color-text-secondary is #a8a39c in dark mode', () => {
    const value = getTokenValue(TOKENS_CSS, '[data-theme="dark"]', '--moss-color-text-secondary');
    expect(value).toBe('#a8a39c');
  });

  test('light mode --moss-color-text is unchanged (#2c2825)', () => {
    // Verify light mode tokens are NOT affected
    const rootBlock = TOKENS_CSS.match(/:root\s*\{([^}]+)\}/s);
    expect(rootBlock).not.toBeNull();
    const textMatch = rootBlock![1].match(/--moss-color-text\s*:\s*([^;]+);/);
    expect(textMatch).not.toBeNull();
    expect(textMatch![1].trim()).toBe('#2c2825');
  });
});

describe('Editor font size', () => {
  test('CM6 scroller font-size is the token the measure is a multiple of', () => {
    // Asserts the INVARIANT (body text and reading measure scale together), not
    // the provisional value — same discipline as the --moss-traffic-light-inset
    // test below. A content column must be a font-stable multiple of
    // a single inherited reading size; if the scroller were re-hard-coded to a
    // px value, --moss-editor-measure (42 x --moss-editor-reading-size) would
    // silently stop tracking the text and the column would drift on any size
    // change. The resolved px value is covered by the render gate
    // (tests/render-gates/editor/editor-measure.spec.ts).
    const match = EDITOR_CSS.match(/\.moss-editor-cm\s+\.cm-scroller\s*\{[^}]*font-size:\s*([^;]+);/s);
    expect(match).not.toBeNull();
    expect(match![1].trim()).toBe('var(--moss-editor-reading-size)');
  });

  test('--moss-editor-measure is a font-stable multiple of the reading size', () => {
    // Never `ch`: ch is font-relative and resolves against each element's own
    // font-size, so the heading, the body, and an image widget would each get a
    // different "same" column. This is the exact defect this rule prevents.
    const value = getTokenValue(EDITOR_TOKENS_CSS, ':root', '--moss-editor-measure');
    expect(value).toMatch(/^calc\(\s*\d+\s*\*\s*var\(--moss-editor-reading-size\)\s*\)$/);
  });

  test('the reading inset floors at the chrome spine plus the hang gutter', () => {
    // max(spine + hang-gutter, slack/2): the gutter is folded in for EVERY
    // consumer so the title, body text, headings, lists and quotes share one
    // text column and a hung prefix always has margin room to its left.
    // Below the measure threshold the inset is exactly that sum.
    const match = EDITOR_CSS.match(/\.moss-editor\s*\{[^}]*--moss-editor-line-inset:\s*([^;]+);/s);
    expect(match).not.toBeNull();
    expect(match![1]).toMatch(/max\(/);
    expect(match![1]).toMatch(/calc\(\s*var\(--moss-editor-spine\)\s*\+\s*var\(--moss-editor-hang-gutter\)\s*\)/);
    expect(match![1]).toMatch(/var\(--moss-editor-measure\)/);
  });

  test('hung lines add no padding of their own: one text column', () => {
    expect(EDITOR_CSS).not.toMatch(/\.cm-line\.cm-hung\s*\{/);
  });
});

describe('Breadcrumb positioning', () => {
  test('nav-grid aliases --ft-tl to the shared --moss-traffic-light-inset token', () => {
    // Fixed-indent model: the spine origin --ft-tl is now a one-line alias of the
    // shared traffic-light inset, so it collapses to 0 in fullscreen along with the
    // shell. .nav-bc-strip and .nav-body .seg keep reading var(--ft-tl); the JS
    // spine allocator reads the concrete --moss-traffic-light-inset (see below).
    const match = EDITOR_CSS.match(/\.nav-grid\s*\{([^}]*)\}/s);
    expect(match).not.toBeNull();
    expect(match![1]).toMatch(/--ft-tl:\s*var\(--moss-traffic-light-inset\)/);
  });

  test('--moss-traffic-light-inset is a CONCRETE px in tokens :root (file-tree.ts parseFloats it)', () => {
    // Must NOT be an aliased var(): getComputedStyle().getPropertyValue() returns
    // the unsubstituted token stream for unregistered custom props, so a var()
    // value would parseFloat to NaN and the spine would silently fall back.
    // Asserts the invariant (concrete px), not the provisional value (render-gated).
    const value = getTokenValue(TOKENS_CSS, ':root', '--moss-traffic-light-inset');
    expect(value).toMatch(/^\d+px$/);
  });

  test('body.fullscreen-mode collapses --moss-traffic-light-inset to 0px', () => {
    // Native fullscreen hides the traffic lights → the inset is dead space. 0px
    // (not 0) so it stays valid inside the .nav-body .seg calc().
    const value = getTokenValue(TOKENS_CSS, 'body.fullscreen-mode', '--moss-traffic-light-inset');
    expect(value).toBe('0px');
  });

  test('body.own-titlebar restores --moss-traffic-light-inset to 76px (macOS)', () => {
    // Platform-scoped override: own-titlebar alone (macOS) gets the 76px
    // reserved for the traffic lights.
    const value = getTokenValue(TOKENS_CSS, 'body.own-titlebar', '--moss-traffic-light-inset');
    expect(value).toBe('76px');
  });

  test('body.own-titlebar.controls-trailing overrides back to 0px (Windows)', () => {
    // Windows also gets own-titlebar (it draws icon+moss itself) but has no
    // traffic lights to reserve space for. NOT `body.own-titlebar:not(.controls-trailing)`
    // on the 76px rule above — `:not()` counts its argument's specificity, which
    // would make that rule (0,2,1), beating body.fullscreen-mode's (0,1,1) and
    // silently pinning fullscreen macOS windows at 76px. Same-specificity
    // (0,2,1) two-rule pair instead, decided by source order, so fullscreen-mode
    // keeps winning its (0,1,1) tie against the plain 76px rule above.
    const value = getTokenValue(TOKENS_CSS, 'body.own-titlebar.controls-trailing', '--moss-traffic-light-inset');
    expect(value).toBe('0px');
  });

  test('nav-body has no padding shorthand (insets moved to .nav-body .seg in fixed-indent model)', () => {
    // In the old subgrid model, .nav-body carried padding: 0 8px so subgrid
    // columns were inset. In the fixed-indent model, insets are applied
    // per-row via padding-left on .nav-body .seg — .nav-body itself carries no
    // padding shorthand so the flex container fills edge-to-edge.
    const match = EDITOR_CSS.match(/\.nav-body\s*\{[^}]*\bpadding:\s*([^;]+);/s);
    expect(match).toBeNull();
  });

  test('nav-bc-strip uses padding-inline-start var(--ft-tl) (RTL-safe, aligns with tree rows)', () => {
    // Full-bleed strip: insets are logical padding-inline-start/end separately so
    // border-bottom spans the full panel width. padding-inline-start: var(--ft-tl)
    // keeps the bc content co-located with tree-row origins at depth 0, and is
    // RTL-safe (adaptive-spine migration to logical properties).
    const match = FILE_TREE_CSS.match(/\.nav-bc-strip\s*\{([^}]*)\}/s);
    expect(match).not.toBeNull();
    expect(match![1]).toMatch(/padding-inline-start:\s*var\(--ft-tl\)/);
    // No legacy shorthand padding: 0 8px
    expect(match![1]).not.toMatch(/\bpadding:\s*0\s*8px/);
  });
});

describe('Font stacks', () => {
  test('tokens.css includes Segoe UI Variable Text in body font stack', () => {
    // Windows uses Segoe UI Variable Text (the real shell font) instead of
    // classic Segoe UI from the system-ui fallback.
    expect(TOKENS_CSS).toContain('"Segoe UI Variable Text"');
  });

  test('launcher.css reads the body font token instead of restating a stack', () => {
    expect(LAUNCHER_CSS).toMatch(/^body\s*\{[^}]*font-family:\s*var\(--moss-font-body\)/m);
  });

  test('style.css reads the body font token instead of restating a stack', () => {
    expect(STYLE_CSS).toMatch(/^body,\s*html\s*\{[^}]*font-family:\s*var\(--moss-font-body\)/m);
  });
});

// The caption button's width and height are pinned against the Rust overlay
// by overlay_rect_pins_the_dip_metrics_tokens_css_ships (window_chrome.rs).
describe('Windows caption button tokens', () => {
  test('--moss-caption-close-hover is defined as #C42B1C (literal)', () => {
    const value = getTokenValue(TOKENS_CSS, ':root', '--moss-caption-close-hover');
    expect(value).toBe('#C42B1C');
  });

  test('--moss-caption-close-pressed is defined as color-mix (literal)', () => {
    const value = getTokenValue(TOKENS_CSS, ':root', '--moss-caption-close-pressed');
    expect(value).toContain('color-mix');
    expect(value).toContain('#C42B1C');
  });
});
