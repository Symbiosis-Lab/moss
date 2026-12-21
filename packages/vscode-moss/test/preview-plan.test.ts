import assert from 'node:assert/strict';
import test from 'node:test';
import { planPreview, siteServerSpawn, statusItem } from '../src/preview-plan.js';

const md = { engine: true, parent: '/w', markdown: true } as const;

test('a file in a site previews the site', () => {
  assert.deepEqual(planPreview({ ...md, site: '/w/notes', workspaceFolder: '/w' }), { kind: 'site', root: '/w/notes' });
});

test('a plain workspace folder is offered as a new site instead of a dead end', () => {
  assert.deepEqual(planPreview({ ...md, site: null, workspaceFolder: '/w' }), { kind: 'offer-site', folder: '/w', page: true });
});

test('a plain folder from the Explorer is offered itself, with no page-only render of a folder', () => {
  assert.deepEqual(planPreview({ ...md, markdown: false, site: null, workspaceFolder: '/w', folder: '/w/drafts' }), { kind: 'offer-site', folder: '/w/drafts', page: false });
  assert.deepEqual(planPreview({ ...md, markdown: false, site: null, workspaceFolder: undefined, folder: '/elsewhere' }), { kind: 'offer-site', folder: '/elsewhere', page: false });
});

test('a loose Markdown file outside every workspace folder gets its own render', () => {
  assert.deepEqual(planPreview({ ...md, site: null, workspaceFolder: undefined }), { kind: 'document' });
});

test('a file that is not Markdown is never offered as a page render', () => {
  assert.deepEqual(planPreview({ ...md, markdown: false, site: null, workspaceFolder: '/w' }), { kind: 'offer-site', folder: '/w', page: false });
  assert.deepEqual(planPreview({ ...md, markdown: false, parent: '/tmp/x', site: null, workspaceFolder: undefined }), { kind: 'offer-site', folder: '/tmp/x', page: false });
});

test('when moss cannot say where the site is, the plan reports it instead of offering a new site', () => {
  assert.deepEqual(planPreview({ ...md, site: { error: 'moss root failed: timed out' }, workspaceFolder: '/w' }), { kind: 'error', message: 'moss root failed: timed out' });
});

test('a missing engine says so, rather than calling the folder not a site', () => {
  assert.deepEqual(planPreview({ ...md, engine: false, site: null, workspaceFolder: '/w' }), { kind: 'no-engine' });
});

test('the status bar names the folder, says when it is previewing, and is absent without a site', () => {
  assert.equal(statusItem(undefined, false), null);
  assert.equal(statusItem('Field Notes', false)?.text, '$(globe) Field Notes');
  assert.equal(statusItem('Field Notes', true)?.text, '$(radio-tower) Previewing Field Notes');
});

test('the site server is started so that it stops with the extension host', () => {
  const { args, options } = siteServerSpawn('/w/notes', { PATH: '/bin' }, 'darwin');
  assert.deepEqual(args, ['build', '/w/notes', '--serve', '--watch', '--no-plugins']);
  assert.equal(options.stdio[0], 'pipe');
  assert.deepEqual(options.env, { PATH: '/bin', MOSS_STOP_ON_STDIN_CLOSE: '1' });
  assert.deepEqual(siteServerSpawn('/w/notes', { PATH: '/bin' }, 'win32').options.env, { PATH: '/bin' });
});
