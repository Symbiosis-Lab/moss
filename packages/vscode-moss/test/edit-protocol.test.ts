import assert from 'node:assert/strict';
import test from 'node:test';
import { normalizeForDocument, parseEditMessage, withinDirectory } from '../src/edit-protocol.js';
import { documentResourceRoots } from '../src/resource-roots.js';

test('edit messages reject malformed positions and payloads beyond the document budget', () => {
  assert.equal(parseEditMessage({ type: 'edit', version: 0, editId: 'a', changes: [{ from: { line: -1, character: 0 }, to: { line: 0, character: 0 }, text: '' }] }), undefined);
  assert.equal(parseEditMessage({ type: 'edit', version: 0, editId: 'a', changes: [{ from: { line: 0, character: 0 }, to: { line: 0, character: 0 }, text: 'x'.repeat(8 * 1024 * 1024 + 1) }] }), undefined);
  assert.equal(parseEditMessage({ type: 'edit', version: 0, editId: 'a', changes: [] })?.changes.length, 0);
});

test('document edits normalize all newline forms to the host document EOL', () => {
  assert.equal(normalizeForDocument('one\r\ntwo\rthree\n', '\r\n'), 'one\r\ntwo\r\nthree\r\n');
});

test('local resources must remain inside their document directory', () => {
  assert.equal(withinDirectory('/notes', '/notes/image.png'), true);
  assert.equal(withinDirectory('/notes', '/notes-elsewhere/image.png'), false);
  assert.equal(withinDirectory('/notes', '/notes/../secrets.txt'), false);
});

test('webview resources use the owning workspace and exclude adjacent paths', () => {
  assert.deepEqual(documentResourceRoots('/work/docs/README.md', '/work', '/extension/media'), ['/work', '/extension/media']);
  assert.deepEqual(documentResourceRoots('/notes/README.md', '/work', '/extension/media'), ['/notes', '/extension/media']);
});
