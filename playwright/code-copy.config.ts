/**
 * Render gate: the Copy button on a code block and on a line of code that
 * stands alone, and what it puts on the clipboard.
 *
 *   bash scripts/render-gates.sh code-copy
 */
import './localhost-no-proxy';
import { buildScratchSite } from '../tests/e2e/helpers/scratch-site';
import { CODE_COPY_GATE } from '../tests/e2e/helpers/gate-sites';
import { defineGateConfig } from './define-gate-config';
import { gatePort } from './gate-ports';

const PORT = gatePort('code-copy');

export default defineGateConfig({
  gate: 'code-copy',
  use: { baseURL: `http://localhost:${PORT}/`, colorScheme: 'light' },
  webServer: { serveDir: buildScratchSite(CODE_COPY_GATE), port: PORT },
});
