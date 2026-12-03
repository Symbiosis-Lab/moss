import { describe, it, expect } from 'vitest';
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const TOML = fs.readFileSync(
  path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../../Cargo.toml'),
  'utf8',
);

/** The keys under one exact `[profile.<name>]` header, comments stripped. */
function block(name) {
  const lines = TOML.split('\n');
  const start = lines.findIndex((l) => l.trim() === `[profile.${name}]`);
  expect(start, `[profile.${name}] in Cargo.toml`).toBeGreaterThan(-1);
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((l) => l.trim().startsWith('['));
  return rest.slice(0, end === -1 ? undefined : end).map((l) => l.replace(/#.*/, '').trim()).join('\n');
}

describe('distribution profile', () => {
  // The app's download is built with release-optimized, which favours
  // build speed over download size, so it must resolve to cargo's built-in 3.
  it('compiles the app at opt-level 3', () => {
    const optimized = block('release-optimized');
    expect(optimized).toMatch(/^inherits = "release"$/m);
    expect(optimized).not.toMatch(/^opt-level/m);
    expect(block('release')).not.toMatch(/^opt-level\s*=\s*(?!3\s*$)/m);
  });
});
