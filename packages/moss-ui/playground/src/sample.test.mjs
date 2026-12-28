import assert from 'node:assert/strict';
import { test } from 'vitest';
import { samplePages } from './sample.js';

test('one-page and folder samples use the same relative page map', () => {
  assert.deepEqual(samplePages('A', false), { 'index.md': 'A' });
  const pages = { 'index.md': 'A', '畫/題跋.md': 'B' };
  assert.deepEqual(samplePages(pages, true), pages);
});

test('a folder needs a home page and only relative Markdown files', () => {
  for (const value of [undefined, {}, 'text', { 'index.md': 3 }]) assert.throws(() => samplePages(value, true));
  for (const path of ['/x.md', '../x.md', 'a/../b.md', 'a\\b.md', 'a//b.md', '.moss/config.json']) {
    assert.throws(() => samplePages({ 'index.md': 'A', [path]: 'B' }, true));
  }
});
