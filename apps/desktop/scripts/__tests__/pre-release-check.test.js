import { describe, test, expect } from 'vitest';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

const sourceRoot = process.cwd();
const sha = 'a'.repeat(40);

function runPreflight({ args = [], ownTarget = false } = {}) {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'moss-preflight-')));
  const app = path.join(root, 'apps/desktop');
  const bin = path.join(root, 'bin');
  const log = path.join(root, 'events');
  fs.mkdirSync(bin);
  fs.mkdirSync(path.join(root, 'scripts'));
  fs.mkdirSync(path.join(app, 'scripts'), { recursive: true });
  fs.writeFileSync(path.join(root, 'Cargo.toml'), '[workspace.package]\nversion = "0.15.32-dev"\n');
  fs.writeFileSync(path.join(app, 'package.json'), '{}');
  fs.writeFileSync(path.join(app, 'scripts/generated-artifacts.json'), '[]');
  fs.copyFileSync(path.join(sourceRoot, 'scripts/pre-release-check.sh'), path.join(app, 'scripts/pre-release-check.sh'));
  fs.writeFileSync(path.join(root, 'scripts/render-gates.sh'), '#!/bin/bash\nprintf "engine-render %s\\n" "$*" >> "$PREFLIGHT_LOG"\n[ "$1" = --check ] || [ -x "$MOSS_BIN" ] || printf "missing-binary %s\\n" "$MOSS_BIN" >> "$PREFLIGHT_LOG"\n');
  fs.writeFileSync(path.join(root, 'scripts/build-moss-cli.sh'), '#!/bin/bash\nprintf "engine-build-cli %s\\n" "$*" >> "$PREFLIGHT_LOG"\nd="${CARGO_TARGET_DIR:-$PWD/target}/debug"; case " $* " in *" --release "*) d="${CARGO_TARGET_DIR:-$PWD/target}/release";; esac\nmkdir -p "$d" && printf "#!/bin/sh\\n" > "$d/moss-cli" && chmod +x "$d/moss-cli"\n');
  fs.writeFileSync(path.join(app, 'scripts/render-gates.sh'), '#!/bin/bash\nprintf "app-render %s\\n" "$*" >> "$PREFLIGHT_LOG"\n[ "$1" = --check ] && exit 0\nfor b in "$MOSS_BIN" "$MOSS_CLI_BIN" "$MOSS_SERVER_BIN"; do [ -x "$b" ] || printf "missing-binary %s\\n" "$b" >> "$PREFLIGHT_LOG"; done\n');
  const stub = `#!${process.execPath}
const fs = require('node:fs'), path = require('node:path'), cp = require('node:child_process');
const name = path.basename(process.argv[1]), args = process.argv.slice(2), cwd = process.cwd();
fs.appendFileSync(process.env.PREFLIGHT_LOG, JSON.stringify({name,args,cwd,mossHome:process.env.MOSS_HOME,tmpdir:process.env.TMPDIR})+'\\n');
if (name === 'node' && args[0] === '-p') {
  const r = cp.spawnSync(${JSON.stringify(process.execPath)}, args, {stdio:'inherit'}); process.exit(r.status ?? 1);
} else if (name === 'git' && args[0] === 'rev-parse') {
  console.log('${sha}');
} else if (name === 'cargo' && args[0] === 'build') {
  if (args.includes('moss-server') && !fs.existsSync(path.join(cwd,'dist-browser/editor-main.js'))) process.exit(19);
  const dir = path.join(process.env.CARGO_TARGET_DIR || path.join(process.env.PREFLIGHT_ROOT,'target'),args.includes('--release')?'release':'debug'); fs.mkdirSync(dir,{recursive:true});
  for (const name of ['moss','moss-server']) {fs.writeFileSync(path.join(dir,name),'#!/bin/sh\\nexit 0\\n');fs.chmodSync(path.join(dir,name),0o755);}
} else if (name === 'pnpm' && args.join(' ') === 'run build:browser') {
  fs.mkdirSync(path.join(cwd,'dist-browser'),{recursive:true});fs.writeFileSync(path.join(cwd,'dist-browser/editor-main.js'),'built');
}
`;
  for (const name of ['node', 'git', 'cargo', 'pnpm', 'npx']) {
    fs.writeFileSync(path.join(bin, name), stub, { mode: 0o755 });
  }
  // The stub cargo writes binaries into CARGO_TARGET_DIR when it is set: the caller's would overwrite real ones.
  const { CARGO_TARGET_DIR: _callersTarget, ...callerEnv } = process.env;
  try {
    const result = spawnSync('/bin/bash', ['scripts/pre-release-check.sh', ...args], {
      cwd: app, encoding: 'utf8', timeout: 30000,
      env: { ...callerEnv, PATH: `${bin}:${process.env.PATH}`, MOSS_HOME: '/renderer-only-home', TMPDIR: root, PREFLIGHT_LOG: log, PREFLIGHT_ROOT: root, ...(ownTarget ? { CARGO_TARGET_DIR: path.join(root, 'elsewhere') } : {}) },
    });
    const lines = fs.readFileSync(log, 'utf8').trim().split('\n');
    const events = lines.filter((line) => line.startsWith('{')).map((line) => JSON.parse(line));
    return { result, events, lines, root };
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

const isServerBuild = (e) => e.name === 'cargo' && e.args[0] === 'build' && e.args.includes('moss-server');
const engineSuite = 'test --workspace --exclude moss-desktop --exclude moss-server --all-features --no-fail-fast';

describe('release preflight orchestration', () => {
  test('the engine legs run in-tree from the repo root, in both engines', () => {
    const { result, events, lines, root } = runPreflight();
    expect(result.status, result.stdout + result.stderr).toBe(0);
    const rust = events.find((e) => e.name === 'cargo' && e.args.join(' ') === engineSuite);
    expect(rust.cwd).toBe(root);
    expect(rust.mossHome).toBeUndefined();
    expect(rust.tmpdir).toBeUndefined();
    expect(lines).toContain('engine-render --check');
    expect(lines).toContain('engine-render ');
    expect(events.find((e) => e.name === 'pnpm' && e.args.join(' ') === 'exec playwright install chromium webkit').cwd).toBe(root);
    expect(events.some((e) => e.name === 'git' && e.args[0] === 'clone')).toBe(false);
    expect(events.find((e) => isServerBuild(e)).mossHome).toBe('/renderer-only-home');
    expect(events.find((e) => isServerBuild(e)).tmpdir).toBe(root);
  }, 30000);

  test('the engine Rust leg works alone, with no build and no renderer environment', () => {
    const { result, events } = runPreflight({ args: ['--only', 'engine-rust-tests'] });
    expect(result.status, result.stdout + result.stderr).toBe(0);
    expect(events.filter((e) => e.name === 'cargo' && e.args[0] === 'test').map((e) => e.args.join(' '))).toEqual([engineSuite]);
    expect(events.some((e) => e.name === 'cargo' && e.args[0] === 'build')).toBe(false);
  }, 30000);

  test('engine render gates run on a moss-cli built with the browser editor', () => {
    const { result, lines } = runPreflight({ args: ['--only', 'engine-render-gates'] });
    expect(result.status, result.stdout + result.stderr).toBe(0);
    expect(lines).toContain('engine-build-cli --locked');
    expect(lines.filter((l) => l.startsWith('missing-binary'))).toEqual([]);
  }, 30000);

  test('the app Rust leg runs every test binary even after one fails', () => {
    const { result, events } = runPreflight({ args: ['--only', 'rust-tests'] });
    expect(result.status, result.stdout + result.stderr).toBe(0);
    expect(events.some((e) => e.name === 'cargo' && e.args.join(' ') === 'test -p moss-desktop --tests --all-features --no-fail-fast')).toBe(true);
  }, 30000);

  test('builds fresh browser assets before building the preview server', () => {
    const { result, events } = runPreflight();
    expect(result.status, result.stdout + result.stderr).toBe(0);
    const browser = events.findIndex((e) => e.name === 'pnpm' && e.args.join(' ') === 'run build:browser');
    const server = events.findIndex((e) => isServerBuild(e));
    expect(browser).toBeGreaterThan(-1);
    expect(server).toBeGreaterThan(browser);
  }, 30000);

  test.each([false, true])('render gates get built binaries (CARGO_TARGET_DIR set: %s)', (ownTarget) => {
    const { result, lines } = runPreflight({ ownTarget, args: ['--only', 'render-gates'] });
    expect(result.status, result.stdout + result.stderr).toBe(0);
    expect(lines).toContain('engine-build-cli --locked --release');
    expect(lines.filter((l) => l.startsWith('missing-binary'))).toEqual([]);
  }, 30000);
});
