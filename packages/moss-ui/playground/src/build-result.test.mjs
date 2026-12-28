import assert from 'node:assert/strict';
import { test } from 'vitest';
import { pageCount } from './build-result.js';

const unchanged = { code: 0, log: '[WARN] fingerprint\nUnchanged since the last build.\nOutput: /site' };

test('an unchanged pass shows the newest generation even when its preview was deferred', () => {
  const initial = pageCount({ code: 0, log: 'Built 1 page' });
  const queued = pageCount({ code: 0, log: 'Built 2 pages (0 skipped)' }, initial);
  assert.equal(initial, 1);
  assert.equal(pageCount(unchanged, queued), 2);
});

test('a missing generation, an error and an unknown result cannot reuse a successful count', () => {
  assert.equal(pageCount(unchanged), undefined);
  assert.equal(pageCount({ ...unchanged, code: 4 }, 2), undefined);
  assert.equal(pageCount({ code: 0, log: '' }, 2), undefined);
  assert.equal(pageCount({ code: 1, log: 'Built 2 pages' }, 2), undefined);
});
