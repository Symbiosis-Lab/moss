/**
 * Playwright config for the section-bands gate
 * (tests/render-gates/site/section-bands.spec.ts).
 *
 * Builds a scratch site with MOSS_BIN: the sections and the block width are
 * written by the build, and whether a section's text, its margin notes and a
 * widened grid land where the unsectioned page puts them is a layout question
 * only an engine answers. Both engines: margin notes are floats.
 *
 * Run via: bash scripts/render-gates.sh section-bands
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { SECTION_BANDS_GATE, SECTION_BANDS_PINNED_GATE } from '../tests/e2e/helpers/section-bands-site';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('section-bands');

export default defineGateConfig({
  gate: 'section-bands',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light', contextOptions: { reducedMotion: 'reduce' } },
  webServer: [
    { serveDir: buildScratchSite(SECTION_BANDS_GATE), port: PORT },
    { serveDir: buildScratchSite(SECTION_BANDS_PINNED_GATE), port: gatePort('section-bands:pinned') },
  ],
});
