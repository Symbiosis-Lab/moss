#!/usr/bin/env node
// Install the docs playground (moss built for the browser: engine wasm, data packs, page, worker
// and service worker) into site/docs/playground/ from the release scripts/playground-pin.json names.
//
//   node scripts/sync-playground.mjs           fetch, verify the sha256, unpack, stamp
//   node scripts/sync-playground.mjs --check   no network: red unless the stamp matches the pin; prints the engine's age
//
// The folder is gitignored: its 40-odd MB live in the dist repo's release, not in moss's history.
// predeploy-landing.mjs runs --check, so a deploy never ships a missing or stale playground.
// `source` in the pin is what the engine was built from: a moss commit plus a patch, which is an asset of the same release.
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = fileURLToPath(new URL('..', import.meta.url));
export const PIN_FILE = join(repo, 'scripts', 'playground-pin.json');
export const DEST = join(repo, 'site', 'docs', 'playground');
// Inside the folder, a dotfile, so moss leaves it out of the built site.
const STAMP = '.pin.json';

export const readPin = (file = PIN_FILE) => JSON.parse(readFileSync(file, 'utf8'));
export const assetURL = (pin) => `https://github.com/${pin.repo}/releases/download/${pin.tag}/${pin.asset}`;
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');

// The engine is older than the window around it, so its age is shown. It never fails the check.
export function engineLine(pin, now = new Date()) {
  const days = Math.floor((now - new Date(pin.built)) / 86_400_000);
  return `engine built ${pin.built} (${days} days ago) from moss ${pin.source.commit.slice(0, 12)} plus ${pin.source.patch}`;
}

// Null when the folder holds exactly the pinned release, else what is wrong and how to fix it.
export function stampProblem(pin, dest = DEST) {
  const stamp = join(dest, STAMP);
  const fix = 'run node scripts/sync-playground.mjs';
  if (!existsSync(stamp)) return `${dest} holds no installed playground; ${fix}.`;
  const installed = JSON.parse(readFileSync(stamp, 'utf8'));
  if (installed.sha256 !== pin.sha256) return `${dest} holds ${installed.tag}, not the pinned ${pin.tag}; ${fix}.`;
  return null;
}

// Unpacks beside the destination and swaps it in, so a failed unpack leaves the old folder whole.
export function install(tarball, pin, dest = DEST) {
  const got = sha256(tarball);
  if (got !== pin.sha256) throw new Error(`${pin.asset} has sha256 ${got}, the pin says ${pin.sha256}; not installed.`);
  const work = mkdtempSync(join(dirname(dest), '.playground-'));
  try {
    const archive = join(work, pin.asset);
    writeFileSync(archive, tarball);
    const unpacked = join(work, 'out');
    mkdirSync(unpacked);
    execFileSync('tar', ['-xzf', archive, '-C', unpacked]);
    writeFileSync(join(unpacked, STAMP), `${JSON.stringify({ tag: pin.tag, sha256: pin.sha256 })}\n`);
    rmSync(dest, { recursive: true, force: true });
    renameSync(unpacked, dest);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const pin = readPin();
  const problem = stampProblem(pin);
  if (process.argv.includes('--check')) {
    if (problem) { console.error(`sync-playground: ${problem}`); process.exit(1); }
    console.log(`sync-playground: ${engineLine(pin)}`);
  } else if (problem) {
    const url = assetURL(pin);
    const res = await fetch(url);
    if (!res.ok) { console.error(`sync-playground: ${url}: ${res.status}`); process.exit(1); }
    install(Buffer.from(await res.arrayBuffer()), pin);
    console.log(`sync-playground: installed ${pin.tag} into ${DEST}`);
  }
}
