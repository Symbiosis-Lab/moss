/**
 * Render gate for the editor webview's chrome geometry — the two rows that host
 * something besides themselves:
 *
 *   bottom-chrome-pinning     the insert bar is absolutely positioned inside
 *                             #moss-editor-cm, which carries `overflow-y: auto`;
 *                             the pinning only holds because that box never
 *                             overflows. Asserted against a 400-line document.
 *   breadcrumb-nav-clearance  `.nav-right` is absolutely positioned over the
 *                             breadcrumb row, so the spine allocator has to
 *                             reserve its measured width or the last crumb
 *                             paints underneath it.
 *   asset-browse-strip        moss adds a node to the completion tooltip, which
 *                             is library-owned DOM with no header API — so
 *                             where its box lands, and whether the list's
 *                             scrolling or overflow eats it, is a question only
 *                             an engine answers.
 *   completion-row-glyphs     the kind glyph on each completion row is a CSS
 *                             `::after` on library-owned DOM, so whether it
 *                             paints at all, and whether a folder, a file and
 *                             a generated page look different, is an engine
 *                             question.
 *   focus-probe               whether a click SHOULD have placed the caret is a
 *                             hit-testing question: the inline title is
 *                             re-parented into `.cm-scroller` and the undo/redo
 *                             cluster is its sibling, so only an engine can say
 *                             which of them was under the pointer. Asserts the
 *                             probe stays silent on both, still reports a caret
 *                             that did not move and an overlay that ate the
 *                             click, and cannot be silenced by a chrome selector
 *                             matching an ancestor of the pane.
 *   tooltip-edge-margin       a portal tooltip near the editor webview's own
 *                             edge has no canvas past it to bleed into — this
 *                             asserts the tooltip's real PAINTED extent (arrow
 *                             + box-shadow included, neither counted by
 *                             offsetWidth/offsetHeight) stays inside the
 *                             EDGE_MARGIN the fix reserves.
 *
 * Both mount the SHIPPED code (a real EditorView with the real
 * insertBarExtension; the real `navReserve`/`allocateSpine`) through one esbuild
 * bundle, and read the branch's real stylesheets off disk. Self-contained: no
 * dev server, no moss binary, nothing left on a port for a sibling worktree to
 * collide with.
 *
 *   npx playwright test -c playwright/editor-chrome-geometry.config.ts
 *
 * Both engines, because both questions are engine questions: the buttons' width
 * is glyph metrics and differs between them, and WebKit is what the real moss
 * webview runs.
 *
 * Test-artifact policy: outputDir inside the repo under target/test-tmp/ (gitignored).
 */
import './localhost-no-proxy';
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: '../tests/render-gates/editor',
  // Anchored on a path separator on purpose: unanchored, this also matches any
  // file ENDING in one of these names, so a scratch copy left beside a spec
  // silently doubles the gate instead of being ignored.
  testMatch:
    /(?:^|\/)(bottom-chrome-pinning|breadcrumb-nav-clearance|insert-bar-containment|doc-state-cluster|focus-probe|asset-browse-strip|completion-row-glyphs|tooltip-edge-margin|chip-bar-union|channel-status-band)\.spec\.ts$/,
  fullyParallel: true,
  reporter: 'list',
  outputDir: '../../../target/test-tmp/playwright-editor-chrome-geometry',
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
