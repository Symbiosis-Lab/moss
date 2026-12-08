// Stopping the `moss` command stops moss: the shim passes a signal on to the
// binary it runs, and ends the way the binary did.

'use strict';

const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { test } = require('node:test');

const shim = path.join(__dirname, '..', 'bin', 'moss.js');
const { HANDLED, forwards } = require('../lib/signals.js');

// A stand-in binary that records its pid and then waits, as a server does.
function standIn(dir, body) {
  const file = path.join(dir, 'moss');
  fs.writeFileSync(file, `#!${process.execPath}\n${body}`, { mode: 0o755 });
  return file;
}

const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

async function until(check, what) {
  for (let i = 0; i < 100; i++) {
    if (check()) return;
    await new Promise((r) => setTimeout(r, 50));
  }
  assert.fail(what);
}

test('a signal sent to the shim reaches the binary, and the shim ends by it', { skip: process.platform === 'win32' }, async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'moss-npm-signal-'));
  const pidFile = path.join(dir, 'pid');
  const binary = standIn(dir, `require('node:fs').writeFileSync(${JSON.stringify(pidFile)}, String(process.pid)); setInterval(() => {}, 1000);`);
  const run = spawn(process.execPath, [shim, 'build', '--serve'], { env: { ...process.env, MOSS_BINARY_PATH: binary }, stdio: 'ignore' });
  const ended = new Promise((resolve) => run.on('exit', (code, signal) => resolve({ code, signal })));

  await until(() => fs.existsSync(pidFile) && fs.readFileSync(pidFile, 'utf8') !== '', 'the binary never started');
  const pid = Number(fs.readFileSync(pidFile, 'utf8'));
  // A failing run must not leave the stand-in behind.
  t.after(() => alive(pid) && process.kill(pid, 'SIGKILL'));
  run.kill('SIGTERM');

  assert.deepStrictEqual(await ended, { code: null, signal: 'SIGTERM' });
  await until(() => !alive(pid), 'the binary outlived the shim');
});

test('the shim exits with the binary\'s own exit code', { skip: process.platform === 'win32' }, async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'moss-npm-signal-'));
  const binary = standIn(dir, 'process.exit(3);');
  const run = spawn(process.execPath, [shim], { env: { ...process.env, MOSS_BINARY_PATH: binary }, stdio: 'ignore' });
  const code = await new Promise((resolve) => run.on('exit', resolve));
  assert.strictEqual(code, 3);
});

test('on Windows a Ctrl+C is waited out, not passed on, so moss finishes its own shutdown', () => {
  assert.ok(HANDLED.includes('SIGINT'));
  assert.strictEqual(forwards('SIGINT', 'win32'), false);
  assert.strictEqual(forwards('SIGINT', 'darwin'), true);
  assert.deepStrictEqual(HANDLED.filter((s) => forwards(s, 'win32')), ['SIGTERM', 'SIGHUP']);
});
