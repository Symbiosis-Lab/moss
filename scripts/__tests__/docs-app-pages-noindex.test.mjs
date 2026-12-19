import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import test from 'node:test';

// Each page under site/home/ui is a frame the docs embed, never a page a reader
// lands on: without noindex the build lists it in the sitemap, and the landing
// checks that open every sitemap page look for a header it does not have.
const uiDir = new URL('../../site/home/ui/', import.meta.url);

test('every docs app page is kept out of the sitemap', () => {
  const pages = readdirSync(uiDir).filter((name) => name.endsWith('.html'));
  assert.ok(pages.length > 0, 'no page found under site/home/ui');
  const listed = pages.filter((name) => !/<meta name="robots" content="noindex">/.test(readFileSync(new URL(name, uiDir), 'utf8')));
  assert.deepEqual(listed, []);
});
