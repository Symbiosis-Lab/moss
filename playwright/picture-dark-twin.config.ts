import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { pictureDarkTwinGate } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

/** Render gate; see tests/render-gates/site/picture-dark-twin.spec.ts. */
const PORT = gatePort('picture-dark-twin');
const serveDir = buildScratchSite(pictureDarkTwinGate());

export default defineGateConfig({
  gate: 'picture-dark-twin',
  use: { baseURL: `http://localhost:${PORT}/` },
  webServer: { serveDir, port: PORT },
});
