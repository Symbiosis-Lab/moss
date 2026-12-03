/**
 * Render gate: a folder's word in the path opens the folder, in the header and
 * in the bar that comes back on scroll-up.
 *
 *   bash scripts/render-gates.sh path-menu
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { PATH_MENU_GATE, PATH_MENU_MOUNT_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('path-menu');

export default defineGateConfig({
  gate: 'path-menu',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: [
    { serveDir: buildScratchSite(PATH_MENU_GATE), port: PORT },
    { serveDir: buildScratchSite(PATH_MENU_MOUNT_GATE), port: gatePort('path-menu:mount') },
  ],
});
