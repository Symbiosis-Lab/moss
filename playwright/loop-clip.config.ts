import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { loopClipGate } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

/** Render gate; see tests/render-gates/site/loop-clip.spec.ts. */
const PORT = gatePort('loop-clip');
const serveDir = buildScratchSite(loopClipGate());

export default defineGateConfig({
  gate: 'loop-clip',
  use: { baseURL: `http://localhost:${PORT}/` },
  webServer: { serveDir, port: PORT },
});
