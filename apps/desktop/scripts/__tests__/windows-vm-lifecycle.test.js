import { afterEach, describe, expect, it } from 'vitest';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const script = resolve(__dirname, '../windows-vm/e2e.sh');
let dir;
afterEach(() => {
  if (dir) rmSync(dir, { recursive: true, force: true });
});

// Fakes for the VM: $S/state is utmctl's status, $S/lock another session's lock file name.
const fakes = {
  utmctl: 'case $1 in status) cat "$S/state" ;; start) echo start >> "$S/calls"; [ -e "$S/refuse" ] && exit 1; echo started > "$S/state" ;; esac',
  ssh: `[ "$(cat "$S/state")" = started ] || exit 255
case "$*" in
  *hostname) echo moss-win11 ;;
  *Get-ChildItem*) cat "$S/lock" 2>/dev/null ;;
  *shutdown*) echo shutdown >> "$S/calls"; echo stopped > "$S/state" ;;
esac; exit 0`,
  scp: 'exit 1',
  curl: 'exit 1',
};

function run(state, files = {}, closed = true) {
  dir = mkdtempSync(join(tmpdir(), 'winvm-'));
  for (const [name, body] of Object.entries(fakes)) writeFileSync(join(dir, name), `#!/bin/sh\n${body}\n`, { mode: 0o755 });
  for (const [name, body] of Object.entries({ state, calls: '', 'setup.exe': '', ...files })) writeFileSync(join(dir, name), body);
  mkdirSync(join(dir, 'VMs/iso'), { recursive: true });
  if (closed) writeFileSync(join(dir, 'VMs/iso/moss-guest-tools.password'), 'x');
  const r = spawnSync('bash', [script, join(dir, 'setup.exe')], {
    env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, S: dir, HOME: dir, MOSS_VM_POLL_SEC: '0' },
    encoding: 'utf8',
  });
  return { status: r.status, calls: readFileSync(join(dir, 'calls'), 'utf8').split('\n').filter(Boolean) };
}

describe('the Windows VM during a check', { timeout: 30_000 }, () => {
  it('is started when stopped and shut down when the run ends, a failed one included', () => {
    expect(run('stopped')).toEqual({ status: 2, calls: ['start', 'shutdown'] });
  });
  it('stays up when it was up before', () => {
    expect(run('started')).toEqual({ status: 2, calls: [] });
  });
  it('stays up while another session holds it', () => {
    expect(run('stopped', { lock: 'LOCK-other.txt' })).toEqual({ status: 2, calls: ['start'] });
  });
  it('is not started without its password file', () => {
    expect(run('stopped', {}, false)).toEqual({ status: 2, calls: [] });
  });
  it('that does not start ends the run', () => {
    expect(run('stopped', { refuse: '' })).toEqual({ status: 2, calls: ['start'] });
  });
});

describe('the Windows VM setup', () => {
  const file = (name) => readFileSync(resolve(__dirname, '../windows-vm', name), 'utf8');
  it('carries no password, and is reached by key from this computer alone', () => {
    const passwords = [...file('Autounattend.xml').matchAll(/<Password>\s*<Value>(.*?)<\/Value>/g)].map((m) => m[1]);
    expect(passwords).toEqual(['@PASSWORD@', '@PASSWORD@']);
    expect(file('setup-ssh.ps1')).toMatch(/^PasswordAuthentication no$/m);
    expect(file('create-vm.applescript')).toContain('{host address:"127.0.0.1", host port:2222');
  });
});
