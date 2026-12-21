import assert from 'node:assert/strict';
import test from 'node:test';
import { decorationFor, hintLabel, pageLine, parseRootJson, publishLabel } from '../src/moss-root.js';

test('moss root gives the site and its address; an engine that does not print the address reads as unknown', () => {
  assert.deepEqual(parseRootJson('{"address":"garden.example","root":"/s"}'), { root: '/s', address: 'garden.example' });
  assert.deepEqual(parseRootJson('{"address":null,"root":null}'), { root: null, address: null });
  assert.deepEqual(parseRootJson('{"root":"/s"}'), { root: '/s', address: undefined });
  assert.deepEqual(parseRootJson('{"root":3,"address":7}'), { root: undefined, address: undefined });
  assert.throws(() => parseRootJson('not json'));
});

// Recorded from `cli::root` tests: a page the last build made, published, with one posted copy.
const heron = '{"address":"garden.example","root":"/s","page":{"path":"/posts/heron/","draft":false,"published":true,"changed":false,"channels":["bluesky","mastodon"],"copies":{"bluesky":"https://bsky.app/profile/her/post/1"}}}';
const page = parseRootJson(heron).page!;

test('moss root gives a page its facts; a file no build made a page of has none', () => {
  assert.deepEqual(page, { path: '/posts/heron/', draft: false, published: true, changed: false, channels: ['bluesky', 'mastodon'], copies: { bluesky: 'https://bsky.app/profile/her/post/1' }, inherited: [] });
  assert.equal(parseRootJson('{"address":null,"root":"/s"}').page, undefined);
  assert.equal(parseRootJson('{"root":"/s","page":{"draft":true}}').page, undefined);
  assert.deepEqual(parseRootJson('{"root":"/s","page":{"path":"/a/","channels":[1],"copies":{"x":2}}}').page, { path: '/a/', draft: false, published: undefined, changed: undefined, channels: [], copies: {}, inherited: [] });
});

test('the state label says Draft, Not published, Changed since publish, or nothing', () => {
  assert.equal(publishLabel({ ...page, draft: true, published: false }), 'Draft');
  assert.equal(publishLabel({ ...page, published: false }), 'Not published');
  assert.equal(publishLabel({ ...page, changed: true }), 'Changed since publish');
  assert.equal(publishLabel(page), '');
  assert.equal(publishLabel({ ...page, published: undefined, changed: undefined }), '', 'an unread deploy record says nothing');
});

test('the line above a page: its address opening the preview, its state, its channels with their copies, Copy address', () => {
  assert.deepEqual(pageLine('garden.example', { ...page, changed: true }), [
    { title: '$(globe) garden.example/posts/heron/', preview: true },
    { title: 'Changed since publish' },
    { title: 'On bluesky', open: 'https://bsky.app/profile/her/post/1' },
    { title: 'On mastodon' },
    { title: 'Copy address', copy: 'https://garden.example/posts/heron/' },
  ]);
  assert.deepEqual(pageLine(null, { ...page, published: false, channels: [], copies: {} }), [
    { title: '$(globe) /posts/heron/', preview: true },
    { title: 'Not published' },
  ]);
});

test('a copy stays on the line after the page stops naming its channel', () => {
  const parts = pageLine('garden.example', { ...page, channels: ['substack'], copies: { mastodon: 'https://social.example/@her/1' } });
  assert.deepEqual(parts.filter((p) => p.title.startsWith('On ')), [{ title: 'On substack' }, { title: 'On mastodon', open: 'https://social.example/@her/1' }]);
});

test('a page not yet published has no address to copy, even when the site has one', () => {
  assert.deepEqual(pageLine('garden.example', { ...page, published: false, channels: [], copies: {} }).map((p) => p.title), ['$(globe) garden.example/posts/heron/', 'Not published']);
});

test('the Explorer marks drafts D, changed pages with a dot, others not at all', () => {
  assert.deepEqual(decorationFor({ ...page, draft: true, changed: true }), { badge: 'D', tooltip: 'Draft', muted: true });
  assert.deepEqual(decorationFor({ ...page, changed: true }), { badge: '●', tooltip: 'Changed since publish', muted: false });
  assert.equal(decorationFor(page), undefined);
  assert.equal(decorationFor(undefined), undefined);
  assert.equal(decorationFor({ ...page, changed: undefined }), undefined);
});

test('moss root gives the settings a page inherits, each with the folder it comes from; a list shows as its items; malformed entries are dropped', () => {
  const root = (inherited: string) => parseRootJson(`{"root":"/s","page":{"path":"/posts/a/","inherited":${inherited}}}`).page!.inherited;
  const found = root('[{"name":"author","value":"Ada Park","from":"/posts/"},{"name":"toc","value":true,"from":"/"},{"name":"tags","value":["birds","notes"],"from":"/posts/"},{"name":"x"},{"name":"y","value":{},"from":"/"}]');
  assert.deepEqual(found, [{ name: 'author', value: 'Ada Park', from: '/posts/' }, { name: 'toc', value: 'true', from: '/' }, { name: 'tags', value: 'birds, notes', from: '/posts/' }]);
  assert.equal(hintLabel(found[0]), 'author: Ada Park  ← /posts/');
  assert.deepEqual(root('"nope"'), []);
  assert.deepEqual(parseRootJson('{"root":"/s","page":{"path":"/a/"}}').page!.inherited, []);
});
