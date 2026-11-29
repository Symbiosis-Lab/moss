/**
 * Render gate for an embed's authored height: a site-local page embedded at
 * `|100%x600` or `|100%x100vh` is drawn at that height, before and after the
 * immersive script wraps it, and an unsized one keeps its defaults.
 *
 * Runs tests/render-gates/site/embed-height.spec.ts in BOTH chromium and
 * webkit against a scratch site built by the moss CLI.
 *
 *   npx playwright test -c playwright/embed-height.config.ts
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { EMBED_HEIGHT_GATE } from '../tests/e2e/helpers/embed-height-site';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('embed-height');

export default defineGateConfig({
  gate: 'embed-height',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: [{ serveDir: buildScratchSite(EMBED_HEIGHT_GATE), port: PORT }],
});
