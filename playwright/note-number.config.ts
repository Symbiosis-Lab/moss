/**
 * Render gate: pressing the number beside an endnote returns to its first
 * reference in the text — in the endnote list, in the lifted phone sheet
 * (leaving the sheet up), and with scripts off — while keeping the visual
 * look, a 24x24px press area with no neighbour overlap, non-paragraph notes
 * numbered, and the vertical-typesetting return arrow working.
 *
 *   npx playwright test -c playwright/note-number.config.ts
 *
 * Prereq: `cargo build -p moss-cli` must have produced target/debug/moss-cli (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { NOTE_NUMBER_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('note-number');
const serveDir = buildScratchSite(NOTE_NUMBER_GATE);

export default defineGateConfig({
  gate: 'note-number',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir, port: PORT },
});
