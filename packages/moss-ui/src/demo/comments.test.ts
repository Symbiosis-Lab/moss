import { expect, test } from 'vitest';
import { demoComments } from './comments';

const HOME = '/vault/site/site.md';
const hidden = (c: ReturnType<typeof demoComments>) => c.on(HOME).comments.filter((x) => x.hidden).map((x) => x.id);

test('only the home page has comments', () => {
  const c = demoComments(HOME, 'en');
  expect(c.on(HOME).comments).toHaveLength(3);
  expect(c.on('/vault/site/other.md').comments).toEqual([]);
});

test('Hide and Show act on the one comment', async () => {
  const c = demoComments(HOME, 'en');
  await c.moderation.hide('/vault/site', 'comments', '1');
  expect(hidden(c)).toEqual(['1']);
  await c.moderation.unhide('/vault/site', 'comments', '1');
  expect(hidden(c)).toEqual([]);
});

test('Spam blocks the host the comment links to, and its undo lifts exactly that', async () => {
  const c = demoComments(HOME, 'zh-hans');
  const done = await c.moderation.spam('/vault/site', 'comments', '3');
  expect(done).toEqual({ status: 'ok', data: { hidden: [['comments', '3']], blocked: ['watch-deals.example.net'], notBlocked: [], alsoHidden: 0 } });
  expect(hidden(c)).toEqual(['3']);
  if (done.status !== 'ok') throw new Error('spam failed');
  await c.moderation.undoSpam('/vault/site', done.data);
  expect(hidden(c)).toEqual([]);
});
