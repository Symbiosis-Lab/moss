import assert from 'node:assert/strict';
import test from 'node:test';
import { answerCache } from '../src/answer-cache.js';

test('an answer is asked once until forgotten; forgetting named keys leaves the others', async () => {
  const asked: string[] = [];
  const cache = answerCache<string>();
  const get = (key: string) => cache.get(key, async () => { asked.push(key); return key; });
  await Promise.all([get('a'), get('a'), get('b')]);
  assert.deepEqual(asked, ['a', 'b']);
  cache.forget(['a']);
  await Promise.all([get('a'), get('b')]);
  assert.deepEqual(asked, ['a', 'b', 'a']);
});

test('a rejected answer is asked again at the next get, and a settled one is not', async () => {
  const cache = answerCache<string>();
  let asked = 0;
  await assert.rejects(cache.get('a', async () => { asked++; throw new Error('no'); }));
  assert.equal(await cache.get('a', async () => { asked++; return 'ok'; }), 'ok');
  assert.equal(await cache.get('a', async () => { asked++; return 'again'; }), 'ok');
  assert.equal(asked, 2);
});
