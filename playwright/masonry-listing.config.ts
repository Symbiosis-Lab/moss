/**
 * Render gate: a `style:masonry` listing packs its cards into columns where
 * the browser has grid lanes, and is the plain grid where it has not.
 *
 *   npx playwright test -c playwright/masonry-listing.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { MASONRY_LISTING_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('masonry-listing');
const serveDir = buildScratchSite(MASONRY_LISTING_GATE);

export default defineGateConfig({
  gate: 'masonry-listing',
  // Firefox too: each engine takes the lanes or the plain-grid branch on its own.
  engines: ['chromium', 'webkit', 'firefox'],
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
