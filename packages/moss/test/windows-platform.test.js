// Platform-specific asset resolution for Windows.
// Run with `npm test` (node's built-in runner, no dependencies).

'use strict';

const assert = require('node:assert');
const { execFileSync } = require('node:child_process');
const { test } = require('node:test');
const path = require('node:path');

const packageRoot = path.join(__dirname, '..');
const fetchLib = path.join(packageRoot, 'lib', 'fetch.js');

// Run code in a child process with mocked platform/arch, isolated from inherited env.
function resolveOnPlatform(platform, arch, version) {
  const code = `
    Object.defineProperty(process, 'platform', { value: '${platform}' });
    Object.defineProperty(process, 'arch', { value: '${arch}' });
    const fetch = require(${JSON.stringify(fetchLib)});
    console.log(JSON.stringify({
      asset: fetch.resolveAsset(${JSON.stringify(version)}),
      vendorPath: fetch.vendorBinary()
    }));
  `;
  const out = execFileSync(process.execPath, ['-e', code], {
    env: { PATH: process.env.PATH },
    encoding: 'utf8'
  });
  return JSON.parse(out.trim().split('\n').pop());
}

test('resolveAsset names the CLI asset of each platform from 0.15.28 on', () => {
  assert.equal(resolveOnPlatform('win32', 'x64', '0.15.28').asset, 'moss-cli-windows-x86_64.exe');
  assert.equal(resolveOnPlatform('darwin', 'arm64', '0.16.0').asset, 'moss-cli-mac');
  assert.equal(resolveOnPlatform('linux', 'x64', '1.0.0').asset, 'moss-cli-linux-x86_64');
});

test('resolveAsset names the Linux arm64 asset from the release that first ships it', () => {
  assert.equal(resolveOnPlatform('linux', 'arm64', '0.15.33').asset, 'moss-cli-linux-aarch64');
  assert.throws(() => resolveOnPlatform('linux', 'arm64', '0.15.32'), /no moss binary is published for linux-arm64/);
});

test('resolveAsset keeps the old names for releases that published them', () => {
  assert.equal(resolveOnPlatform('win32', 'x64', '0.15.27').asset, 'moss-windows-x86_64.exe');
  assert.equal(resolveOnPlatform('darwin', 'x64', '0.15.27').asset, 'moss-darwin-universal');
  assert.equal(resolveOnPlatform('linux', 'x64', '0.11.2').asset, 'moss-linux-x86_64');
});

test('vendorBinary path ends with moss.exe on win32', () => {
  const { vendorPath } = resolveOnPlatform('win32', 'x64');
  assert(vendorPath.endsWith('moss.exe'), `expected path to end with moss.exe, got ${vendorPath}`);
});
