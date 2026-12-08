/**
 * Render gate: plain listings of rows — an event row on a phone, text after an
 * embedded list — and the guide's recipe for centring a card grid's short last row.
 *
 *   npx playwright test -c playwright/listing-rows.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { LISTING_ROWS_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('listing-rows');
const serveDir = buildScratchSite(LISTING_ROWS_GATE);

export default defineGateConfig({
  gate: 'listing-rows',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
