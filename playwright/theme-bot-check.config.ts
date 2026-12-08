/**
 * Playwright config for the theme-bot-check gate
 * (tests/render-gates/site/theme-bot-check.spec.ts).
 *
 * Builds two scratch sites with MOSS_BIN; the spec serves them at a virtual
 * https origin through request routing. No webServer. Both engines.
 *
 * Run via: pnpm run test:render-gates theme-bot-check
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { THEME_BOT_CHECK_GATE, THEME_BOT_CHECK_MOUNTED_GATE } from '../tests/e2e/helpers/theme-bot-check-site';
import { defineGateConfig } from './define-gate-config';

buildScratchSite(THEME_BOT_CHECK_GATE);
buildScratchSite(THEME_BOT_CHECK_MOUNTED_GATE);

export default defineGateConfig({ gate: 'theme-bot-check' });
