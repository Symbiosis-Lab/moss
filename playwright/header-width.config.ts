/**
 * Playwright config for the header-width gate: the header stands in one
 * place, at one width, on every kind of page.
 *
 * Site: tests/e2e/helpers/header-width-site.ts
 * Run via: bash scripts/render-gates.sh header-width
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { HEADER_WIDTH_GATE, HEADER_WIDTH_NOTES_GATE } from '../tests/e2e/helpers/header-width-site';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('header-width');

export default defineGateConfig({
  gate: 'header-width',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: [
    { serveDir: buildScratchSite(HEADER_WIDTH_GATE), port: PORT },
    { serveDir: buildScratchSite(HEADER_WIDTH_NOTES_GATE), port: gatePort('header-width:notes') },
  ],
});
