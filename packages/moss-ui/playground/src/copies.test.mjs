import { test } from 'vitest';
import assert from 'node:assert/strict';
import { asOwnPages } from './copies.js';

const uids = (texts) => { const own = asOwnPages(texts); return Object.keys(texts).map((f) => /^---\n(?:[\s\S]*?\n)??uid: (\w+)/.exec(own(f, texts[f]))?.[1]); };

test('both files of a numbered pair get a uid, each its own', () => {
  for (const copy of ['About 2.md', 'About (1).md']) {
    const [a, b] = uids({ 'About.md': 'One', [copy]: '---\ntitle: Two\n---\n\nTwo' });
    assert.ok(a && b && a !== b, copy);
  }
});
test('a name with no original beside it, or any other name, is left as it is', () => {
  for (const texts of [{ 'Chapter 2.md': 'x' }, { 'About.md': 'x', 'Recipe (vegan).md': 'y', 'About 2a.md': 'z' }, { 'a/About.md': 'x', 'About 2.md': 'y' }]) {
    const own = asOwnPages(texts);
    for (const [f, t] of Object.entries(texts)) assert.equal(own(f, t), t);
  }
});
test('a uid in the text is not the page’s, and one in its settings is kept', () => {
  const texts = { 'About.md': 'uid: not mine\n', 'About 2.md': '---\nuid: abcd1234\n---\n\nx' }, own = asOwnPages(texts);
  assert.match(own('About.md', texts['About.md']), /^---\nuid: [0-9a-f]{8}\n---\n\nuid: not mine/);
  assert.equal(own('About 2.md', texts['About 2.md']), texts['About 2.md']);
});
