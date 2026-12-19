// @vitest-environment node
import { afterEach, beforeEach, expect, test } from 'vitest';
import * as fs from 'node:fs';
import { join } from 'node:path';
import { PassThrough } from 'node:stream';
import { discoverCarrierToken } from './carrier-token';

let root: string;
let stdout: PassThrough;
let stderr: PassThrough;
beforeEach(() => {
  root = fs.mkdtempSync(join(process.cwd(), '.carrier-token-'));
  stdout = new PassThrough();
  stderr = new PassThrough();
});
afterEach(() => {
  stdout.destroy();
  stderr.destroy();
  fs.rmSync(root, { recursive: true, force: true });
});

test.each(['stdout', 'stderr'] as const)(
  'reads an announced per-computer token after readiness and chunked %s output',
  async (pipe) => {
    const vault = join(root, 'vault');
    fs.mkdirSync(vault);
    const tokenPath = join(root, 'computer records', 'folder "雪"\nrecord', 'http-token');
    fs.mkdirSync(join(tokenPath, '..'), { recursive: true });
    const token = 'fixture-session-secret';
    fs.writeFileSync(tokenPath, `  ${token}\n`);
    expect(fs.existsSync(join(vault, '.moss/build.nosync/http-token'))).toBe(false);

    const readToken = discoverCarrierToken(stdout, stderr);
    stdout.write('Access at http://localhost:63800\nPress Ctrl+C to stop the server\n');
    expect(readToken()).toBeUndefined();
    // Readiness has already been consumed before the announcement arrives.
    await Promise.resolve();
    const announced = pipe === 'stdout' ? stdout : stderr;
    const other = pipe === 'stdout' ? stderr : stdout;
    const line = Buffer.from(`HTTP carrier token file: ${JSON.stringify(tokenPath)}`);
    // Split inside the prefix, JSON escapes and a multibyte UTF-8 character.
    for (const byte of line) {
      announced.write(Buffer.from([byte]));
      other.write('unrelated progress\n');
    }
    expect(readToken()).toBeUndefined();
    announced.write('\r\n');
    // Boolean assertion keeps token bytes out of failure diagnostics.
    expect(readToken() === token).toBe(true);
  },
);

test('waits for a nonempty announced file and never falls back to the vault path', () => {
  const oldPath = join(root, '.moss/build.nosync/http-token');
  fs.mkdirSync(join(oldPath, '..'), { recursive: true });
  fs.writeFileSync(oldPath, 'stale-fixture-token');
  const readToken = discoverCarrierToken(stdout, stderr);
  expect(readToken()).toBeUndefined();
  const tokenPath = join(root, 'announced-token');
  stderr.write(`HTTP carrier token file: ${JSON.stringify(tokenPath)}\n`);
  expect(readToken()).toBeUndefined();
  fs.writeFileSync(tokenPath, ' \n');
  expect(readToken()).toBeUndefined();
  fs.writeFileSync(tokenPath, 'fresh-fixture-token\n');
  expect(readToken() === 'fresh-fixture-token').toBe(true);
});

test.each(['"relative/http-token"', '{"path":"/tmp/token"}', 'not-json'])(
  'rejects an invalid announcement without echoing its payload (%s)',
  (payload) => {
    const readToken = discoverCarrierToken(stdout, stderr);
    stderr.write(`HTTP carrier token file: ${payload}\n`);
    expect(readToken).toThrowError(/^Invalid HTTP carrier token file announcement$/);
  },
);

test('reports read failures without file contents or the announcement', () => {
  const readToken = discoverCarrierToken(stdout, stderr);
  stderr.write(`HTTP carrier token file: ${JSON.stringify(root)}\n`);
  expect(readToken).toThrowError(/^Unable to read announced HTTP carrier token file$/);
});
