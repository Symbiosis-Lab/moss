// Tests for scripts/arch-measure.mjs. Run: node --test scripts/__tests__/arch-measure.test.mjs
//
// arch-measure must read every crate under crates/: a crate left out is
// invisible to the size, dependency and twin counts.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { stripRustCfgTest } from '../ratchet.mjs';
import { FN_HEAD, twinScan } from '../arch-measure.mjs';

const script = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', 'arch-measure.mjs');

test('measures every crate under crates/ and names a crate by its [lib] name', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'arch-measure-'));
  for (const c of ['moss-core', 'moss-desktop', 'moss-extra']) {
    fs.mkdirSync(path.join(root, 'crates', c, 'src'), { recursive: true });
    const lib = c === 'moss-desktop' ? '\n[lib]\nname = "moss"\n' : '';
    fs.writeFileSync(path.join(root, 'crates', c, 'Cargo.toml'), `[package]\nname = "${c}"\n${lib}\n[dependencies]\nserde.workspace = true\n`);
    fs.writeFileSync(path.join(root, 'crates', c, 'src', 'lib.rs'), 'pub fn one() {}\n');
  }
  fs.writeFileSync(path.join(root, 'crates/moss-extra/src/lib.rs'), 'use moss::thing::X;\npub fn one() {}\n');
  fs.writeFileSync(path.join(root, 'crates/moss-desktop/src/thing.rs'), 'pub struct X;\n');
  const out = path.join(root, 'out.json');
  execFileSync('node', [script, '--no-cargo', '--root', root, '--json', out], { stdio: 'ignore' });
  const data = JSON.parse(fs.readFileSync(out, 'utf8'));
  assert.deepEqual(Object.keys(data.crates).sort(), ['moss-core', 'moss-desktop', 'moss-extra']);
  assert.equal(data.crates['moss-extra'].deps.prod, 1);
  const extra = data.crates['moss-extra'].modules.find((m) => m.module === '(root)');
  assert.deepEqual(extra.fanOutCrates, ['moss-desktop']);
});

test('reports production and test lines separately across Rust and TypeScript roots', (t) => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'arch-mixed-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const body = 'function run() {\n  let x = 0;\n  x++;\n  x++;\n  x++;\n  x++;\n  return x;\n}\n';
  for (const [file, text] of Object.entries({
    'crates/a/Cargo.toml': '[package]\nname = "a"\n',
    'crates/a/src/thing.rs': '// comment\npub struct Thing;\n#[cfg(test)]\nfn check() {}\n',
    'crates/a/src/thing_tests.rs': 'fn another() {}\n',
    'plugins/example/src/main.ts': '// comment\n' + body,
    'plugins/example/src/main.test.ts': body,
    'packages/example/src/index.ts': body,
    'packages/example/src/__generated__/copy.ts': body,
    'apps/desktop/site/__tests__/palette.test.ts': 'check();\n',
    'apps/desktop/app/index.ts': 'export const x = 1;\n',
  })) {
    const target = path.join(root, file);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, text);
  }
  const out = path.join(root, 'out.json');
  execFileSync(process.execPath, [script, '--no-cargo', '--root', root, '--json', out], {
    env: { ...process.env, DEPCRUISE_BIN: path.join(root, 'missing') },
  });
  const { crates, ts, twinsTs } = JSON.parse(fs.readFileSync(out, 'utf8'));
  assert.deepEqual([crates.a.prod, crates.a.test, crates.a.tree], [1, 3, null]);
  assert.deepEqual([ts.plugins.prod, ts.plugins.test], [8, 8]);
  assert.deepEqual([ts.packages.prod, ts.packages.files], [8, 1]);
  assert.equal(ts['apps/desktop/app'].prod, 1);
  const site = ts['apps/desktop/site'];
  assert.deepEqual([site.prod, site.test], [0, 1]);
  assert.ok(ts.plugins.depcruise.error);
  assert.deepEqual([twinsTs.groups, twinsTs.top[0].copies.length], [1, 2]);
});

const FN = (name) => `fn ${name}() {\n    let a = 1;\n    let b = 2;\n    let c = a + b;\n    let d = c * 2;\n    let e = d - a;\n    println!("{e}");\n}\n`;

function scan(files) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'arch-twins-'));
  const entries = Object.entries(files).map(([rel, text]) => {
    fs.writeFileSync(path.join(dir, rel), text);
    return [path.join(dir, rel), rel];
  });
  return twinScan([{ name: 'c', head: FN_HEAD, read: (f) => stripRustCfgTest(fs.readFileSync(f, 'utf8')), files: entries }]);
}

test('twinScan reports two identical six-line function bodies', () => {
  const r = scan({ 'a.rs': FN('one'), 'b.rs': FN('two') });
  assert.equal(r.groups, 1);
  assert.deepEqual(r.top[0].copies.map((c) => c.fn).sort(), ['one', 'two']);
});

test('twinScan ignores a copy under #[cfg(test)]', () => {
  const r = scan({ 'a.rs': FN('one'), 'b.rs': `#[cfg(test)]\nmod t {\n${FN('two')}}\n` });
  assert.equal(r.groups, 0);
});

test('--compare prints a delta against an earlier --json run', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'arch-measure-'));
  fs.mkdirSync(path.join(root, 'crates/a/src'), { recursive: true });
  fs.writeFileSync(path.join(root, 'crates/a/Cargo.toml'), '[package]\nname = "a"\n');
  fs.writeFileSync(path.join(root, 'crates/a/src/lib.rs'), 'pub fn one() {}\n');
  const prev = path.join(root, 'prev.json');
  execFileSync('node', [script, '--no-cargo', '--root', root, '--json', prev], { stdio: 'ignore' });
  const out = execFileSync('node', [script, '--no-cargo', '--root', root, '--compare', prev], { encoding: 'utf8' });
  assert.match(out, /DELTA against/);
  assert.match(out, /a: prod 1 -> 1;/);
});
