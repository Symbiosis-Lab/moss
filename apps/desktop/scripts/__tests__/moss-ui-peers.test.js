// Every moss-ui peer must reach the browser harness pre-bundled. A peer nobody
// names is found by vite only while the first page loads, and the re-bundle
// reloads that page mid-test.
import { describe, it, expect } from 'vitest';
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';
import { CM_PEERS } from '../esbuild-cm-peers.mjs';
import { MOSS_UI_ONLY_PEERS } from '../../playwright/mock-app-modules.ts';

const here = path.dirname(fileURLToPath(import.meta.url));
const readJson = (rel) => JSON.parse(fs.readFileSync(path.resolve(here, rel), 'utf8'));

/** `@scope/pkg/sub/path` → `@scope/pkg`; `pkg/sub` → `pkg`. */
const packageRoot = (spec) => spec.split('/').slice(0, spec.startsWith('@') ? 2 : 1).join('/');

describe('moss-ui peers in the browser harness', () => {
  it('names every moss-ui peer in CM_PEERS, the app deps or MOSS_UI_ONLY_PEERS', () => {
    const peers = Object.keys(readJson('../../../../packages/moss-ui/package.json').peerDependencies);
    const app = readJson('../../package.json');
    const covered = new Set([
      ...CM_PEERS,
      ...Object.keys(app.dependencies ?? {}),
      ...Object.keys(app.devDependencies ?? {}),
      ...MOSS_UI_ONLY_PEERS.map(packageRoot),
    ]);
    const missing = peers.filter((p) => !p.startsWith('@symbiosis-lab/') && !covered.has(p));
    expect(missing).toEqual([]);
  });
});
