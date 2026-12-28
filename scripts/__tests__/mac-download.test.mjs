import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const script = readFileSync(new URL('../../site/home/closing.js', import.meta.url), 'utf8');
const releases = 'https://github.com/Symbiosis-Lab/moss/releases/';
const universal = releases + 'latest/download/moss.dmg';

async function click(hints, asset, modifiers = {}) {
  let onClick, destination, requests = 0;
  const link = {
    dataset: { platform: 'macos' }, href: universal, prepend() {},
    addEventListener(event, fn) { if (event === 'click') onClick = fn; },
  };
  const document = {
    documentElement: { dataset: {} }, addEventListener() {}, createElement: () => ({ setAttribute() {} }),
    querySelector: key => key === '#downloads' ? { querySelectorAll: () => [link] } : null,
  };
  const navigator = { userAgentData: hints && { platform: 'macOS', getHighEntropyValues: async () => hints } };
  const fetch = async () => {
    requests++;
    if (asset === 'offline') throw Error('offline');
    return { ok: true, json: async () => ({ tag_name: 'v0.15.34', assets: [{ name: asset }] }) };
  };
  runInNewContext(script, { document, window: {}, navigator, fetch, AbortSignal,
    location: { assign(url) { destination = url; } } });
  assert.equal(requests, 0);
  let prevented = false;
  await onClick?.({ preventDefault() { prevented = true; }, ...modifiers });
  return prevented ? destination : link.href;
}

test('downloads only a confirmed installer for the reported Mac', async () => {
  for (const [architecture, name] of [['arm', 'apple-silicon'], ['x86', 'intel']]) {
    const asset = 'moss-' + name + '.dmg';
    const hints = { architecture, bitness: '64' };
    assert.equal(await click(hints, asset), releases + 'download/v0.15.34/' + asset);
    assert.equal(await click(hints, 'moss.dmg'), universal);
    assert.equal(await click(hints, 'offline'), universal);
    assert.equal(await click(hints, asset, { metaKey: true }), universal);
  }
});

test('unsupported browsers and withheld or unfamiliar hints keep the universal link', async () => {
  for (const hints of [null, {}, { architecture: 'arm' }, { architecture: 'other', bitness: '64' }]) {
    assert.equal(await click(hints, 'moss-apple-silicon.dmg'), universal);
  }
});
