/**
 * Render gate: moss's mark sits on the footer's line of words.
 *
 * Four scratch sites (links on one side, links at both ends, a last line that
 * reaches the middle, a vertical page) are built and served;
 * tests/render-gates/site/footer-mark-row.spec.ts measures the mark against
 * the text in light and dark, and checks where its name shows.
 *
 *   npx playwright test -c playwright/footer-mark-row.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli
 * (or set MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import {
  FOOTER_MARK_ROW_ONE_SIDE,
  FOOTER_MARK_ROW_BOTH_SIDES,
  FOOTER_MARK_ROW_LONG,
  FOOTER_MARK_ROW_VERTICAL,
} from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

export default defineGateConfig({
  gate: 'footer-mark-row',
  webServer: [
    { serveDir: buildScratchSite(FOOTER_MARK_ROW_ONE_SIDE), port: gatePort('footer-mark-row:one-side') },
    { serveDir: buildScratchSite(FOOTER_MARK_ROW_BOTH_SIDES), port: gatePort('footer-mark-row:both-sides') },
    { serveDir: buildScratchSite(FOOTER_MARK_ROW_LONG), port: gatePort('footer-mark-row:long') },
    { serveDir: buildScratchSite(FOOTER_MARK_ROW_VERTICAL), port: gatePort('footer-mark-row:vertical') },
  ],
});
