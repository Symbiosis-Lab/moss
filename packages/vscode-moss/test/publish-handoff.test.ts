import assert from 'node:assert/strict';
import test from 'node:test';
import { publishButton, publishInAppUrl, publishScope, urlOpener } from '../src/publish-handoff.js';

test('the publish link percent-encodes the whole site path, so the app reads it back exactly', () => {
  const folder = '/Users/me/My Site/潮汐&x?y#z';
  const url = publishInAppUrl(folder);
  assert.ok(url.startsWith('moss://deploy?path='));
  assert.equal(decodeURIComponent(url.slice('moss://deploy?path='.length)), folder);
});

test('the link goes to the OS opener unchanged on every platform', () => {
  const url = publishInAppUrl('/a b');
  for (const platform of ['darwin', 'win32', 'linux']) assert.deepEqual(urlOpener(platform, url)[1], [url]);
});

test('the button names where the site goes: its address, mosspub.com before the first publish, else the folder', () => {
  assert.equal(publishButton('Garden', 'garden.example'), 'Publish to garden.example');
  assert.equal(publishButton('Garden', null), 'Publish Garden to mosspub.com');
  assert.equal(publishButton('Garden', undefined), 'Publish Garden');
  assert.equal(publishScope('Garden'), 'Garden: every page except draft: true.');
});

