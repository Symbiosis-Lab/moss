/**
 * Render gate: an embedded folder's cards in vertical text
 * (tests/render-gates/site/vertical-card-grid.spec.ts).
 *
 * Prereq: target/debug/moss-cli (bash scripts/build-moss-cli.sh) or MOSS_BIN.
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { VERTICAL_CARD_GRID_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('vertical-card-grid');
const serveDir = buildScratchSite(VERTICAL_CARD_GRID_GATE);

export default defineGateConfig({
  gate: 'vertical-card-grid',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
