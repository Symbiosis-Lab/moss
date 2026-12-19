/**
 * Render gate: the script names the file the hero's picture loaded as
 * `--moss-hero-image`, so a theme painting that picture again downloads it once.
 * Which srcset candidate a browser picks, and whether a background reuses its
 * download, only a real browser can say.
 *
 *   npx playwright test -c playwright/hero-image-property.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { HERO_IMAGE_PROPERTY_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('hero-image-property');
const serveDir = buildScratchSite(HERO_IMAGE_PROPERTY_GATE);

export default defineGateConfig({
  gate: 'hero-image-property',
  use: { baseURL: `http://localhost:${PORT}/` },
  webServer: { serveDir, port: PORT },
});
