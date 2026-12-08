/**
 * Render gate: in a `:::grid 1` a cell that opens with an uncaptioned picture
 * sets the picture beside its words; every other grid cell keeps it above.
 *
 *   npx playwright test -c playwright/grid-one-beside.config.ts
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { GRID_ONE_BESIDE_GATE } from '../tests/e2e/helpers/grid-one-beside-site';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('grid-one-beside');

export default defineGateConfig({
  gate: 'grid-one-beside',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: [{ serveDir: buildScratchSite(GRID_ONE_BESIDE_GATE), port: PORT }],
});
