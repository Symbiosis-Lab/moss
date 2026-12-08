import { describe, test, expect } from 'vitest';
import { spawnSync } from 'node:child_process';
import path from 'node:path';

const WRAPPER = path.join(__dirname, '..', 'with-cargo.cjs');
const PRINT_ARGV = path.join(__dirname, 'support', 'print-argv.cjs');

describe('with-cargo', () => {
  // `pnpm run build --config '{"bundle":{...}}'` reached tauri as
  // `{bundle:{...}}` — the wrapper re-joined its arguments into a shell string.
  test.skipIf(process.platform === 'win32')('passes arguments through unchanged', () => {
    const args = ['--config', '{"bundle":{"createUpdaterArtifacts":false}}', 'two words'];
    const result = spawnSync(process.execPath, [WRAPPER, process.execPath, PRINT_ARGV, ...args], {
      encoding: 'utf8',
    });
    expect(result.status).toBe(0);
    expect(JSON.parse(result.stdout)).toEqual(args);
  });
});
