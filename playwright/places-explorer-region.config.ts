/**
 * Render gate: the explorer scoped to a region the site's shapes outline.
 *
 *   npx playwright test -c playwright/places-explorer-region.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { PLACES_EXPLORER_REGION_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('places-explorer-region');
const serveDir = buildScratchSite(PLACES_EXPLORER_REGION_GATE);

export default defineGateConfig({
  gate: 'places-explorer-region',
  use: { baseURL: `http://localhost:${PORT}/` },
  webServer: { serveDir, port: PORT },
});
