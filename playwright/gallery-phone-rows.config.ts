/**
 * Render gate: photo sets on a phone (tests/render-gates/site/gallery-phone-rows.spec.ts).
 *
 * Prereq: target/debug/moss-cli (bash scripts/build-moss-cli.sh) or MOSS_BIN.
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { GALLERY_PHONE_ROWS_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('gallery-phone-rows');
const serveDir = buildScratchSite(GALLERY_PHONE_ROWS_GATE);

export default defineGateConfig({
  gate: 'gallery-phone-rows',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
