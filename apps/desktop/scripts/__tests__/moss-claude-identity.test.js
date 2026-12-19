import { describe, test, expect, beforeEach, afterEach } from 'vitest';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

// A release moss is single-instance per bundle identifier. A
// bench launch under the shipped identifier handed its `preview <vault>` to the
// user's running /Applications/moss.app. These run the real launcher, copied
// into a scratch repo, in its dry-run mode: nothing is built or launched.
const OFFICIAL = 'host.moss.publisher';
const SCRIPT = path.join(__dirname, '..', 'moss-claude.sh');

let repo;
beforeEach(() => {
  repo = fs.mkdtempSync(path.join(os.tmpdir(), 'mc-'));
  fs.mkdirSync(path.join(repo, '.git'));
  fs.mkdirSync(path.join(repo, 'scripts'));
  fs.copyFileSync(SCRIPT, path.join(repo, 'scripts/moss-claude.sh'));
  fs.chmodSync(path.join(repo, 'scripts/moss-claude.sh'), 0o755);
});
afterEach(() => {
  fs.rmSync(repo, { recursive: true, force: true });
});

function run(env) {
  const r = spawnSync(path.join(repo, 'scripts/moss-claude.sh'), [repo], {
    encoding: 'utf8',
    env: {
      ...process.env,
      MOSS_CLAUDE_DRY_RUN: '1',
      MOSS_VITE_PORT: '1499',
      ...env,
    },
  });
  return { status: r.status, stderr: r.stderr, plan: r.status === 0 ? JSON.parse(r.stdout) : null };
}

function fakeBinary(recordedIdentifier) {
  const bin = path.join(repo, 'target/release/moss');
  fs.mkdirSync(path.dirname(bin), { recursive: true });
  fs.writeFileSync(bin, 'not really moss');
  if (recordedIdentifier) {
    const { mtimeMs, size } = fs.statSync(bin);
    fs.writeFileSync(`${bin}.identifier`, `${recordedIdentifier} ${Math.floor(mtimeMs / 1000)} ${size}\n`);
  }
}

describe.skipIf(process.platform === 'win32')('moss-claude.sh release identity', () => {
  test('a release build bakes its own identifier, so its socket is not the shipped app\'s', () => {
    const { status, plan } = run({ MOSS_PROFILE: 'release' });
    expect(status).toBe(0);
    expect(plan.identifier).toMatch(/^host\.moss\.publisher\.wt[0-9a-f]{12}$/);
    expect(plan.tauri_config.identifier).toBe(plan.identifier);
    expect(plan.si_socket).not.toBe('/tmp/host_moss_publisher_si.sock');
  });

  test('refuses the shipped identifier outright', () => {
    const { status, stderr } = run({ MOSS_PROFILE: 'release', MOSS_IDENTIFIER: OFFICIAL });
    expect(status).not.toBe(0);
    expect(stderr).toContain('/Applications/moss.app');
  });

  // Refused whether or not moss.app runs: if it is not running, the binary
  // would take the shipped socket and the user's next launch would hand off to it.
  test('a reused binary of unknown identity is refused', () => {
    fakeBinary(null);
    const { status, stderr } = run({ MOSS_PROFILE: 'release', MOSS_SKIP_BUILD: '1' });
    expect(status).not.toBe(0);
    expect(stderr).toContain('REFUSING');
  });

  test('a reused binary this script built keeps the identifier it recorded', () => {
    fakeBinary(`${OFFICIAL}.bench`);
    const { status, plan } = run({ MOSS_PROFILE: 'release', MOSS_SKIP_BUILD: '1' });
    expect(status).toBe(0);
    expect(plan.identifier).toBe(`${OFFICIAL}.bench`);
  });
});
