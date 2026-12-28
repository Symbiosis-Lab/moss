/**
 * Render gate: typing in the browser editor `moss edit --serve` serves never
 * reloads, shifts or restyles the preview while the page can be morphed. The
 * spec starts the server itself, so there is no webServer here.
 *
 *   npx playwright test -c playwright/preview-morph.config.ts
 *
 * Prereq: `bash scripts/build-moss-cli.sh` (or MOSS_BIN).
 */
import './localhost-no-proxy';
import { defineGateConfig } from './define-gate-config';

export default defineGateConfig({
  gate: 'preview-morph',
  timeout: 240_000,
});
