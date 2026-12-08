/**
 * Regression tests for the layout-zones invariants.
 *
 * These tests read the CSS
 * source files and assert structural properties that are easy to quietly
 * break (e.g. reintroducing `left: 50%` on the nav pill, or reviving the
 * mobile-mode `margin-right: 0` override).
 *
 * Pixel-level alignment is covered by the e2e tests in tests/e2e/; these
 * unit tests catch the class of mistake where someone refactors CSS and
 * inadvertently violates an invariant without running the app.
 */

import { packageDir } from "../../../../scripts/asset-aliases.mjs";
import { describe, test, expect } from 'vitest';
import { readFileSync } from 'node:fs';
import { GRID_SPACING } from '@symbiosis-lab/moss-blueprint-grid';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const UI = packageDir('@symbiosis-lab/moss-ui')! + '/src/ui';


const __dirname = dirname(fileURLToPath(import.meta.url));
const frontendRoot = resolve(__dirname, '..');
const styleCss = readFileSync(UI + "/style.css", 'utf8');
const tokensCss = readFileSync(UI + "/styles/shared/tokens.css", 'utf8');
const indexHtml = readFileSync(resolve(frontendRoot, 'index.html'), 'utf8');

/**
 * Extract a selector's declaration block from a CSS source.
 *
 * Comments are stripped BEFORE matching. The capture runs to the first `}`,
 * so a comment containing one — e.g. explaining the very rule it sits in,
 * `.moss-shell-frame body { padding-top: 48px }` — used to truncate the block
 * and fail assertions about declarations that were still perfectly present.
 * Two people hit that independently while writing the chrome-inset comments; it
 * reads as a real CSS regression and isn't one. Stripping first also stops a
 * commented-out declaration from satisfying a `toContain`.
 */
function ruleOf(css: string, selector: string): string | null {
  const noComments = css.replace(/\/\*[\s\S]*?\*\//g, '');
  // Match the selector at the start of a line, capture everything up to the closing brace.
  // Handles selectors that contain special chars by escaping them for regex.
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const re = new RegExp(`(^|\\n)\\s*${escaped}\\s*\\{([^}]*)\\}`, 'm');
  const m = noComments.match(re);
  return m ? m[2] : null;
}

describe('layout-zones invariants', () => {
  describe('tokens are defined', () => {
    test('--moss-control-column-width is declared in tokens.css', () => {
      expect(tokensCss).toMatch(/--moss-control-column-width\s*:/);
    });

    test('--moss-safe-center-x is declared in tokens.css', () => {
      expect(tokensCss).toMatch(/--moss-safe-center-x\s*:/);
    });

    test('--moss-safe-center-x is derived from --moss-control-column-width', () => {
      const decl = tokensCss.match(/--moss-safe-center-x\s*:\s*([^;]+);/);
      expect(decl).not.toBeNull();
      // Derived token must reference the primitive so they stay in sync.
      expect(decl![1]).toContain('--moss-control-column-width');
      // Stable-shell geometry: the shell spans the full window, so the
      // preview midpoint = 50% + panel/2 (panel insets the left edge).
      expect(decl![1]).toContain('--action-panel-width');
      expect(decl![1]).toMatch(/50%\s*\+/);
    });

    test('--moss-safe-center-y is declared in tokens.css', () => {
      expect(tokensCss).toMatch(/--moss-safe-center-y\s*:/);
    });

    test('--moss-safe-center-y is derived from --moss-titlebar-height', () => {
      // The vertical midpoint of the region below the floating titlebar:
      // 50% + titlebar/2. Must reference the primitive so they stay in sync.
      const decl = tokensCss.match(/--moss-safe-center-y\s*:\s*([^;]+);/);
      expect(decl).not.toBeNull();
      expect(decl![1]).toContain('--moss-titlebar-height');
      expect(decl![1]).toMatch(/50%\s*\+/);
    });
  });

  describe('the shell owns the chrome offset', () => {
    // The preview iframe starts BELOW the floating titlebar, so the previewed
    // document never paints under the chrome and needs no clearance of its own.
    // Subtracting the titlebar height once, here, is what ends the recurring
    // "48px of dead space" family: a new
    // surface inside the page can no longer forget to compensate, because there
    // is nothing to compensate for.
    const desktopRules = ['#moss-preview-iframe', '#moss-preview-overlay'];

    for (const selector of desktopRules) {
      test(`${selector} is inset by --moss-titlebar-height, not top:0`, () => {
        const rule = ruleOf(styleCss, selector);
        expect(rule, `rule ${selector} must exist`).not.toBeNull();
        expect(rule!).toMatch(/top\s*:\s*var\(--moss-titlebar-height\)/);
        // `top: 0` would put content under the chrome.
        expect(rule!).not.toMatch(/top\s*:\s*0/);
      });

      test(`${selector} subtracts the titlebar height from its height`, () => {
        // Without this the iframe overflows the container by exactly the
        // titlebar height, pushing the document's footer below the viewport.
        const rule = ruleOf(styleCss, selector);
        expect(rule!).toMatch(
          /height\s*:\s*calc\(\s*\(?\s*100%\s*-\s*var\(--moss-titlebar-height\)\s*\)/
        );
      });
    }

    test('the titlebar height is never hardcoded as a bare 48px in these rules', () => {
      // The constant has moved before (48 -> 38 -> 52 -> 48). Referencing the
      // token keeps it single-sourced from Rust TITLEBAR_HEIGHT.
      for (const selector of desktopRules) {
        expect(ruleOf(styleCss, selector)!).not.toMatch(/\b48px\b/);
      }
    });
  });

  describe('mobile-mode preview frame clears the titlebar', () => {
    // Regression: the phone frame centered at raw `top: 50%` against the
    // full-height container (titlebar is position:absolute, out of flow) grew
    // into the titlebar on short windows.
    // Pixel proof lives in the render gate
    // (playwright/mobile-titlebar-clearance.config.ts); this guards the source.
    const mobileRules = [
      '.moss-preview-container.mobile-mode #moss-preview-iframe',
      '.moss-preview-container.mobile-mode #moss-preview-overlay',
      '.moss-preview-container.action-panel-open.mobile-mode #moss-preview-iframe',
      '.moss-preview-container.action-panel-open.mobile-mode #moss-preview-overlay',
    ];

    for (const selector of mobileRules) {
      test(`${selector} centers vertically at --moss-safe-center-y, not raw top:50%`, () => {
        const rule = ruleOf(styleCss, selector);
        expect(rule, `rule ${selector} must exist`).not.toBeNull();
        expect(rule!).toContain('var(--moss-safe-center-y)');
        // Raw `top: 50%` centers on the window (behind the titlebar) — the bug.
        expect(rule!).not.toMatch(/top\s*:\s*50%/);
      });
    }

    test('fake scrollbar starts at the titlebar bottom and is NOT pulled up in mobile mode', () => {
      // The base track starts below the titlebar so the thumb never enters the
      // glass region. A `top: 2px` mobile-mode override covered the
      // titlebar — the titlebar floats over the iframe in mobile mode too, so
      // there must be NO mobile override of the scrollbar top.
      const base = ruleOf(styleCss, '#moss-fake-scrollbar');
      expect(base).not.toBeNull();
      expect(base!).toContain('var(--moss-titlebar-height)');
      const mobileOverride = ruleOf(
        styleCss,
        '.moss-preview-container.mobile-mode #moss-fake-scrollbar',
      );
      expect(
        mobileOverride,
        'mobile-mode must NOT re-position the fake scrollbar (it inherits the titlebar-bottom start)',
      ).toBeNull();
    });
  });

  describe('the home gate opts out of the chrome inset', () => {
    // The wait/timeout screen is specified to own the WHOLE window, above the
    // titlebar. It gets there by sitting one step over the panel tier the
    // titlebar occupies — but a z-index cannot cover a region you do not
    // overlap. When the base overlay is inset to match the iframe, the
    // raise silently became a no-op and the glass titlebar stayed visible and
    // CLICKABLE over a "downloading…" screen. The z-index and the coverage
    // have to travel together.
    test('.home-gate-active spans the whole window so the raise has something to cover', () => {
      const rule = ruleOf(styleCss, '#moss-preview-overlay.home-gate-active');
      expect(rule, 'the home-gate rule must exist').not.toBeNull();
      // One above the panel tier, named — not the bare number 21, which is
      // what it said before the --z-* scale reached every webview.
      expect(rule!).toMatch(/z-index\s*:\s*calc\(\s*var\(--z-panel\)\s*\+\s*1\s*\)/);
      // Fixed, to escape the container's inset and clip; the render gate
      // (waiting-screen-grid.spec.ts) measures the result in real engines.
      expect(rule!).toMatch(/position\s*:\s*fixed/);
      expect(rule!).toMatch(/inset\s*:\s*0 0 0 var\(--action-panel-width\)/);
    });

    test('the overlay is its own compositing layer', () => {
      // WebKitGTK drew the overlay's background under the iframe's layer once
      // the page in it had painted: the site showed through the screen. Seen
      // in the real Linux app; no headless engine reproduces it.
      expect(ruleOf(styleCss, '#moss-preview-overlay')!).toMatch(/will-change\s*:\s*transform/);
    });

    test('the BASE overlay still carries the inset (only the gate opts out)', () => {
      // Guard the other direction: "fixing" the gate by un-insetting the base
      // overlay would put the loading/welcome state back under the chrome and
      // reintroduce a jump at hand-off to the iframe.
      const base = ruleOf(styleCss, '#moss-preview-overlay');
      expect(base).not.toBeNull();
      expect(base!).toContain('var(--moss-titlebar-height)');
    });
  });

  test('--moss-grid-spacing is the grid package\'s own pitch', () => {
    // style.css puts the waiting screen's axis on k × --moss-grid-spacing;
    // the canvas strokes its lines at k × GRID_SPACING. Two constants, so
    // one test holds them equal: a mark one pixel off a line looks deliberate.
    const m = tokensCss.match(/--moss-grid-spacing:\s*(\d+)px/);
    expect(m, '--moss-grid-spacing must be declared in px').not.toBeNull();
    expect(Number(m![1])).toBe(GRID_SPACING);
  });

  describe('I1c: the home gate removes the right-column chrome', () => {
    // The home gate covers the control column, but a covered button still
    // takes keyboard focus: a publish button for a build the gate exists to
    // call incomplete. The gate marks <body> (FullWindowScreen toggles
    // `home-gate-active` with the screen) and these rules remove the column
    // chrome for the gate's duration.
    test('body.home-gate-active hides the device toggle', () => {
      // Device toggle is home-gate-only: the starter picker
      // keeps it live over a developing starter, so it is NOT
      // folded into the shared :is() rule below.
      const rule = ruleOf(styleCss, 'body.home-gate-active .moss-device-toggle');
      expect(rule, 'a body.home-gate-active .moss-device-toggle rule must exist').not.toBeNull();
      expect(rule!).toMatch(/display\s*:\s*none/);
    });

    test('home-gate-active and starter-picker-active share one selector list for the channel panel (+shadow) and publish pill', () => {
      // The starter picker reuses this list
      // through :is() rather than copying it into a second rule, so both
      // body classes drive the SAME selectors for these three.
      const noComments = styleCss.replace(/\/\*[\s\S]*?\*\//g, '');
      const m = noComments.match(/(^|\n)\s*(body:is\(\.home-gate-active,\s*\.starter-picker-active\)[^{]*)\{([^}]*)\}/m);
      expect(m, 'a shared :is(.home-gate-active, .starter-picker-active) rule must exist').not.toBeNull();
      const selectors = m![2];
      const block = m![3];
      for (const chrome of ['.moss-control-panel', '.moss-control-panel-shadow', '.moss-publish-button']) {
        expect(selectors, `must cover ${chrome}`).toContain(`:is(.home-gate-active, .starter-picker-active) ${chrome}`);
      }
      expect(block).toMatch(/display\s*:\s*none/);
    });

  });

  describe('preview-centered elements use --moss-safe-center-x', () => {
    test('.moss-pill-cluster is absolutely positioned at --moss-safe-center-x', () => {
      // The cluster is the ONE anchored container: the pill, the seam, the
      // advisory dot, the rebuild hairline, and the progress dropdown all ride
      // it, so a divider change moves them together by pure CSS.
      const rule = ruleOf(styleCss, '.moss-pill-cluster');
      expect(rule).not.toBeNull();
      expect(rule!).toMatch(/position\s*:\s*absolute/);
      expect(rule!).toContain('var(--moss-safe-center-x)');
      expect(rule!).toMatch(/translateX\(-50%\)/);
    });

    test('.moss-pill-cluster does not use raw `left: 50%`', () => {
      // Raw 50% would center on the window, not the preview. Guard against a
      // naive refactor that drops the token.
      const rule = ruleOf(styleCss, '.moss-pill-cluster');
      expect(rule!).not.toMatch(/left\s*:\s*50%/);
    });

    test('.moss-nav-pill is a normal-flow cluster child (no own anchoring)', () => {
      // The pill must NOT re-anchor itself: double anchoring desyncs it from
      // the seam/hairline/dropdown that share the cluster.
      const rule = ruleOf(styleCss, '.moss-nav-pill');
      expect(rule).not.toBeNull();
      expect(rule!).not.toContain('var(--moss-safe-center-x)');
      expect(rule!).not.toMatch(/position\s*:\s*absolute/);
    });

    test('index.html wraps the nav pill in the cluster', () => {
      expect(indexHtml).toContain('moss-pill-cluster');
      const cluster = indexHtml.indexOf('moss-pill-cluster');
      const pill = indexHtml.indexOf('moss-nav-pill');
      expect(cluster).toBeGreaterThan(-1);
      expect(pill).toBeGreaterThan(cluster);
    });
  });

  describe('mobile preview frame centers on the preview midpoint', () => {
    test('.moss-preview-container.mobile-mode does NOT override margin-right', () => {
      // The override (margin-right: 0) was dropped in the nav-pill-center
      // change so that the phone frame's `left: 50%` resolves to the preview
      // midpoint, matching the nav pill. Reintroducing it would break that centering.
      const rule = ruleOf(styleCss, '.moss-preview-container.mobile-mode');
      expect(rule).not.toBeNull();
      expect(rule!).not.toMatch(/margin-right\s*:/);
    });

    test('.moss-preview-container reserves --moss-control-column-width on the right', () => {
      const rule = ruleOf(styleCss, '.moss-preview-container');
      expect(rule).not.toBeNull();
      expect(rule!).toContain('margin-right: var(--moss-control-column-width)');
    });
  });

  describe('titlebar chrome is absolute, not flex-centered', () => {
    test('.moss-titlebar-spacer is not referenced anywhere in style.css', () => {
      // The flex shims that centered the pill are removed. If they
      // come back, the pill is being flex-centered again — probably by
      // someone who didn't know the pill is centered on the preview.
      expect(styleCss).not.toMatch(/\.moss-titlebar-spacer/);
    });

    test('index.html does not contain .moss-titlebar-spacer elements', () => {
      expect(indexHtml).not.toContain('moss-titlebar-spacer');
    });

    test('.moss-device-toggle is absolutely positioned, window-invariant to the divider', () => {
      const rule = ruleOf(styleCss, '.moss-icon-button.moss-device-toggle');
      expect(rule).not.toBeNull();
      expect(rule!).toMatch(/position\s*:\s*absolute/);
      expect(rule!).toMatch(/top\s*:\s*calc\(6px \+ var\(--moss-caption-zone-height, 0px\)\)/);
      // Window-invariant: the preview webview's native origin is shifted right
      // by the panel width AND body is `width: calc(100% - inset)`, so body/
      // .moss-app's RIGHT edge is pinned at the window right edge. A plain
      // `right: 6px` therefore holds a constant 6px on-screen gap from the
      // window edge as the divider moves — WITHOUT subtracting the inset. The
      // old `calc(6px - inset)` double-counted the inset and pushed the pill
      // off-screen-right.
      // The caption-zone reserve widens this from a bare `6px` to
      // `calc(6px + var(--moss-caption-zone-width, 0px))` — still a constant
      // (the zone width is a token multiple, never window-size-derived), and
      // the 0px fallback keeps mac/linux at plain 6px. Either literal form is
      // accepted so this test doesn't re-couple to CSS authoring style; the
      // reserve's non-intersection with the caption row is its own test below.
      expect(rule!).toMatch(/right\s*:\s*(6px|calc\(6px \+ var\(--moss-caption-zone-width, 0px\)\))\s*;/);
      // The pill value is static, so there is no per-tick `right` change to
      // suppress — the rule must NOT pin `right` to 0s (it inherits the base
      // `.moss-icon-button` `transition: all 0.2s ease`).
      expect(rule!).not.toMatch(/right\s+0s/);
    });

    test('chrome pinned to the window edge does NOT subtract --preview-width-inset', () => {
      // Recurrence lock for the off-screen-control-panel regression: the native origin shift + body width:calc(100% -
      // inset) ALREADY pin body-right-edge elements to the window edge, so
      // re-subtracting the inset in `right` double-counts and pushes each pill
      // off-screen-right by `inset`. None of the three right-edge chrome rules
      // may subtract the inset from `right`.
      const chromeRules = [
        '.moss-control-panel',
        '.moss-icon-button.moss-device-toggle',
        '.moss-publish-button',
      ];
      for (const selector of chromeRules) {
        const rule = ruleOf(styleCss, selector);
        expect(rule, `rule ${selector} must exist`).not.toBeNull();
        // No `right: calc(... --preview-width-inset ...)`.
        expect(
          rule!,
          `${selector} must NOT subtract --preview-width-inset from right`,
        ).not.toMatch(/right\s*:\s*calc\([^)]*--preview-width-inset/);
      }
    });
  });

  describe('titlebar stays full-width', () => {
    test('.moss-titlebar right: 0 (no control-column shrink)', () => {
      // An earlier iteration shrunk `.moss-titlebar` to
      // `right: var(--moss-control-column-width)` and produced a visible
      // glass seam. Guard against that iteration being revived.
      const rule = ruleOf(styleCss, '.moss-titlebar');
      expect(rule).not.toBeNull();
      expect(rule!).toMatch(/right\s*:\s*0\s*;/);
      expect(rule!).not.toContain('right: var(--moss-control-column-width)');
    });
  });

  describe('the Windows window buttons reserve the title row only', () => {
    // Where the rail and the nav pill sit is measured by main-shell-caption.spec.ts (the
    // cascade jsdom cannot see); this pins the one consumer that gate does not
    // mount, the preview's right margin: the rail stays 48px on Windows.
    test('the Windows rule does not widen --moss-control-column-width', () => {
      const rule = ruleOf(tokensCss, 'body.own-titlebar.controls-trailing');
      expect(rule, 'the Windows-only predicate rule must exist').not.toBeNull();
      expect(rule!).not.toMatch(/--moss-control-column-width\s*:/);
      expect(rule!).toMatch(/--moss-caption-zone-height\s*:\s*var\(--moss-caption-btn-h\)/);
    });
  });
});
