/**
 * Render gate: a picture whose author marked an area is positioned in each frame by the
 * property written for that frame, in the hero (with and without words over it, closing
 * with `align=top`), a card in a narrow grid, the lead card, a grid cell and a theme's own cover shape.
 *
 *   npx playwright test -c playwright/frame-area.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { FRAME_AREA_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('frame-area');
const serveDir = buildScratchSite(FRAME_AREA_GATE);

export default defineGateConfig({
  gate: 'frame-area',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
