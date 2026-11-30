/**
 * Render gate for a writer's `[…](#search)` link: it opens moss's search,
 * unless the page has its own `#search`, which it then scrolls to.
 *
 * Runs tests/render-gates/site/search-link.spec.ts in BOTH chromium and
 * webkit against a scratch site built by the moss CLI.
 *
 *   npx playwright test -c playwright/search-link.config.ts
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { SEARCH_LINK_GATE } from '../tests/e2e/helpers/search-link-site';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('search-link');

export default defineGateConfig({
  gate: 'search-link',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: [{ serveDir: buildScratchSite(SEARCH_LINK_GATE), port: PORT }],
});
