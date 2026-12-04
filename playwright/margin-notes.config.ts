/**
 * Render gate: margin notes against section breaks, wrap pictures, wide
 * bands and the article's end (tests/render-gates/site/margin-notes.spec.ts).
 * The notes are made by the site script, so this builds a real site.
 *
 *   npx playwright test -c playwright/margin-notes.config.ts
 *
 * Prereq: `bash scripts/build-moss-cli.sh` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { MARGIN_NOTES_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('margin-notes');
const serveDir = buildScratchSite(MARGIN_NOTES_GATE);

export default defineGateConfig({
  gate: 'margin-notes',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
