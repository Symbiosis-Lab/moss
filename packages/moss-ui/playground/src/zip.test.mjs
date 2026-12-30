// usage: node --test src/zip.test.mjs   The system's own tools read what the playground downloads.
import { test } from 'vitest';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { zip } from './zip.js';

test('every file comes back whole, names and text in any script, dotfiles included', async () => {
  const texts = { 'index.md': '# Garden\n', 'posts/春天.md': '第一行\n', '.moss/config.toml': 'x = 1\n', 'empty.md': '' };
  const dir = mkdtempSync(join(tmpdir(), 'zip-'));
  writeFileSync(join(dir, 'site.zip'), Buffer.from(await zip(texts, 'site').arrayBuffer()));
  execFileSync('/usr/bin/unzip', ['-tq', join(dir, 'site.zip')]);
  // Finder unpacks with ditto; the Mac's unzip cannot write names like 春天.
  if (process.platform === 'darwin') execFileSync('/usr/bin/ditto', ['-xk', join(dir, 'site.zip'), dir]);
  else execFileSync('python3', ['-m', 'zipfile', '-e', join(dir, 'site.zip'), dir]);
  for (const [f, t] of Object.entries(texts)) assert.equal(readFileSync(join(dir, 'site', f), 'utf8'), t);
});
