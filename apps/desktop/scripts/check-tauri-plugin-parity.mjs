#!/usr/bin/env node
// npm ↔ crate minor parity for Tauri plugins. `tauri build` refuses a
// @tauri-apps/plugin-* / tauri-plugin-* major.minor skew, but that preflight
// runs only in release.yml — post-merge.
// Reads both LOCKFILES (ranges lie); compares only pairs present on both
// sides; stdlib-only so pre-commit and pr.yml run it in ~50ms.

import { readFileSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const read = (p) => readFileSync(resolve(root, p), 'utf8');

// pnpm-lock.yaml: resolved package keys look like
//   '@tauri-apps/plugin-log@2.9.0':   (possibly with (peer) suffixes)
const npmVersions = new Map();
for (const m of read('pnpm-lock.yaml').matchAll(
  /'?@tauri-apps\/(plugin-[a-z-]+)@(\d+)\.(\d+)\.(\d+)[^':]*'?:/g
)) {
  const [, name, maj, min] = m;
  // First resolved entry wins; duplicates with peer-suffixes carry the same version.
  if (!npmVersions.has(name)) npmVersions.set(name, `${maj}.${min}`);
}

// Cargo.lock: [[package]] blocks.
const crateVersions = new Map();
for (const m of read('Cargo.lock').matchAll(
  /name = "tauri-(plugin-[a-z-]+)"\nversion = "(\d+)\.(\d+)\.(\d+)"/g
)) {
  const [, name, maj, min] = m;
  crateVersions.set(name, `${maj}.${min}`);
}

if (npmVersions.size === 0 || crateVersions.size === 0) {
  console.error(
    `check-tauri-plugin-parity: parse failure — found ${npmVersions.size} npm / ` +
    `${crateVersions.size} crate plugin entries; a lockfile format change ate the regexes.`
  );
  process.exit(1);
}

const skews = [];
let compared = 0;
for (const [name, npmMinor] of npmVersions) {
  const crateMinor = crateVersions.get(name);
  if (!crateMinor) continue; // npm-only helper without a Rust half
  compared++;
  if (crateMinor !== npmMinor) {
    skews.push(`  @tauri-apps/${name} ${npmMinor}.x (npm) vs tauri-${name} ${crateMinor}.x (crate)`);
  }
}

if (skews.length > 0) {
  console.error('check-tauri-plugin-parity: RED — npm/crate minor skew (release.yml WILL fail on this):');
  for (const line of skews) console.error(line);
  console.error('Fix: `cargo update -p tauri-<plugin> --precise <matching version>` (and raise the');
  console.error('Cargo.toml floor), or align the npm side — whichever direction the sweep intended.');
  process.exit(1);
}

console.log(`check-tauri-plugin-parity: OK — ${compared} npm↔crate pairs aligned`);
