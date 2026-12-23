/**
 * Render gate for the header that returns as a row (`floating_nav`, and
 * `header_scroll = "hide"` read as it), `"sticky"` on a second port, and a
 * theme that fights the row on a third, a path that folds only in the row
 * on a fourth, and the row's three shapes in
 * English, German and Simplified Chinese on three more.
 *
 * Runs tests/render-gates/site/header-scroll.spec.ts in BOTH chromium and
 * webkit against a scratch site built by the moss CLI.
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli.
 *
 *   npx playwright test -c playwright/header-scroll.config.ts
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { HEADER_SCROLL_GATE, HEADER_SCROLL_HOSTILE_GATE, HEADER_SCROLL_STICKY_GATE, HEADER_SCROLL_TRAIL_GATE, SHAPE_LANGS, shapeSite } from '../tests/e2e/helpers/header-scroll-site';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('header-scroll');
const STICKY_PORT = gatePort('header-scroll:sticky');
const HOSTILE_PORT = gatePort('header-scroll:hostile');

export default defineGateConfig({
  gate: 'header-scroll',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: [
    { serveDir: buildScratchSite(HEADER_SCROLL_GATE), port: PORT },
    { serveDir: buildScratchSite(HEADER_SCROLL_STICKY_GATE), port: STICKY_PORT },
    { serveDir: buildScratchSite(HEADER_SCROLL_HOSTILE_GATE), port: HOSTILE_PORT },
    { serveDir: buildScratchSite(HEADER_SCROLL_TRAIL_GATE), port: gatePort('header-scroll:trail') },
    ...SHAPE_LANGS.map((lang) => ({ serveDir: buildScratchSite(shapeSite(lang)), port: gatePort(`header-scroll:${lang}`) })),
  ],
});
