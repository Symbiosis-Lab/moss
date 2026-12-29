import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const script = readFileSync(new URL('../../site/home/closing.js', import.meta.url), 'utf8');
const releases = 'https://github.com/Symbiosis-Lab/moss/releases/';
const universal = releases + 'latest/download/moss.dmg';

// The download block as the page has it: macOS first and primary.
function page() {
  const handlers = {};
  const choices = ['macos', 'windows', 'linux'].map(platform => {
    const choice = {};
    choice.link = {
      dataset: { platform, role: platform === 'macos' ? 'primary' : 'secondary' },
      href: platform === 'macos' ? universal : releases + 'latest/download/' + platform, prepend() {},
      addEventListener(event, fn) { if (event === 'click') handlers[platform] = fn; },
      closest: () => choice,
    };
    return choice;
  });
  const links = () => choices.map(choice => choice.link);
  const downloads = {
    querySelectorAll: links,
    querySelector: key => links().find(link => key === `a[data-platform="${link.dataset.platform}"]`
      || key === `[data-role="${link.dataset.role}"]`) ?? null,
    prepend(choice) { choices.unshift(...choices.splice(choices.indexOf(choice), 1)); },
  };
  const document = {
    documentElement: { dataset: {} }, addEventListener() {}, createElement: () => ({ setAttribute() {} }),
    querySelector: key => key === '#downloads' ? downloads : null, querySelectorAll: () => [],
  };
  return { document, handlers, links };
}

async function click(hints, asset, modifiers = {}) {
  let destination, requests = 0;
  const { document, handlers, links } = page();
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
  const onClick = handlers.macos;
  const link = links().find(link => link.dataset.platform === 'macos');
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

test('the visitor\'s own system comes first as the primary button; phones and unknown systems change nothing', () => {
  const order = navigator => {
    const { document, links } = page();
    runInNewContext(script, { document, window: {}, navigator });
    return links().map(link => link.dataset.platform + ':' + link.dataset.role).join(' ');
  };
  const untouched = 'macos:primary windows:secondary linux:secondary';
  const windows = 'windows:primary macos:secondary linux:secondary';
  const linux = 'linux:primary macos:secondary windows:secondary';
  for (const [navigator, expected] of [
    [{ userAgentData: { platform: 'Windows' } }, windows],
    [{ platform: 'Win32' }, windows],
    [{ platform: 'Linux x86_64', userAgent: 'X11; Linux x86_64' }, linux],
    [{ platform: 'MacIntel' }, untouched],
    [{ platform: 'Linux armv8l', userAgent: 'Linux; Android 15' }, untouched],
    [{ platform: 'iPhone', userAgent: 'iPhone; CPU iPhone OS 19_0' }, untouched],
    [{ platform: 'FreeBSD amd64' }, untouched],
    [{}, untouched],
  ]) assert.equal(order(navigator), expected, JSON.stringify(navigator));
});
