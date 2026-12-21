/**
 * Render gate for a refused press: every kind of moss form, and a form a plugin
 * draws after the page loads, pressed with nothing filled in, at phone and
 * desktop width in both engines.
 *
 *   npx playwright test -c playwright/refused-submit.config.ts
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { REFUSED_SUBMIT_GATE, SUBSCRIBE_ONLY_GATE } from '../tests/e2e/helpers/refused-submit-site';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

export default defineGateConfig({
  gate: 'refused-submit',
  webServer: [
    { serveDir: buildScratchSite(REFUSED_SUBMIT_GATE), port: gatePort('refused-submit') },
    { serveDir: buildScratchSite(SUBSCRIBE_ONLY_GATE), port: gatePort('refused-submit-subscribe-only') },
  ],
});
