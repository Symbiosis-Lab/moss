/**
 * Render gate: moving a section of a page changes no block's look, under
 * moss's own stylesheets, except where moss reads a neighbour on purpose.
 *
 * Shares the WCAG_OUTPUT scratch site; the pages it moves are listed beside
 * it in tests/e2e/helpers/gate-sites.ts. tests/render-gates/site/reorder-invariance.spec.ts.
 *
 *   npx playwright test -c playwright/reorder-invariance.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli
 * (or set MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { WCAG_OUTPUT } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('reorder-invariance');

export default defineGateConfig({
  gate: 'reorder-invariance',
  engines: ['chromium', 'webkit'],
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir: buildScratchSite(WCAG_OUTPUT), port: PORT },
});
