/**
 * A press on a form's button counts though the page moves under it
 * (tests/render-gates/site/press-kept.spec.ts).
 *
 * Run via: pnpm run test:render-gates press-kept
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { PRESS_KEPT_GATE } from '../tests/e2e/helpers/press-kept-site';
import { defineGateConfig } from './define-gate-config';

buildScratchSite(PRESS_KEPT_GATE);

export default defineGateConfig({ gate: 'press-kept', fullyParallel: true });
