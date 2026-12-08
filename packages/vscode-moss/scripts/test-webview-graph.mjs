import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { buildWebview, PACKAGE } from './build.mjs';

const scratch = mkdtempSync(path.join(PACKAGE, 'src', '.host-guard-'));
const entry = path.join(scratch, 'injected-host-import.ts');
try {
  writeFileSync(entry, "import '../../../../apps/desktop/app/platform/fs.js';\n");
  await assert.rejects(buildWebview(entry, false), /desktop-only host code/);
  process.stdout.write('webview host-import guard rejected apps/desktop/app/platform/fs.ts\n');
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
