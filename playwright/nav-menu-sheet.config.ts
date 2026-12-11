/**
 * Render gate: a theme turns on moss's phone menu sheet at its own breakpoint
 * by setting `--moss-nav-menu: sheet` in its own media query, and gets the
 * whole sheet (button, open and close, inert closed links) with no copied
 * rules. The sheet is a `@container style()` block, so every engine that
 * ships style queries is run, firefox included.
 *
 *   npx playwright test -c playwright/nav-menu-sheet.config.ts
 *
 * Prereq: `bash scripts/build-moss-cli.sh` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { NAV_MENU_SHEET_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('nav-menu-sheet');
const serveDir = buildScratchSite(NAV_MENU_SHEET_GATE);

export default defineGateConfig({
  gate: 'nav-menu-sheet',
  engines: ['chromium', 'webkit', 'firefox'],
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
