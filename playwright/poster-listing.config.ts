/**
 * Render gate: a `style:poster` listing keeps its words readable over an
 * all-white cover, and one poster spans the listing.
 *
 *   npx playwright test -c playwright/poster-listing.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { POSTER_LISTING_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('poster-listing');
const serveDir = buildScratchSite(POSTER_LISTING_GATE);

export default defineGateConfig({
  gate: 'poster-listing',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
