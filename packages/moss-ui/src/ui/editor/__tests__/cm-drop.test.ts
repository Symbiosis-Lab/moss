/**
 * Unit tests for cm-drop.ts.
 *
 * Asserts:
 *   (a) Dropping `application/x-moss-entries` inserts an embed per entry at
 *       the position returned by `posAtCoords`, in the form the engine
 *       answers; `![[name]]` where the backend refuses the file.
 *   (b) A drop event whose dataTransfer types include `Files` returns false
 *       and does not insert anything (OS drop handled by Tauri path).
 *
 * DataTransfer shim copied from file-tree-multiselect.test.ts:79-92 (jsdom
 * lacks a real DataTransfer implementation).
 */

import { describe, test, expect, vi } from 'vitest';
import { EditorState, StateEffect } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { dropExtension, insertEntryEmbedsAtCoords, embedFor, type RefFor } from '../cm-drop';
import { pickedRef } from './mock-data';

/** Lets the async insert (it asks for destinations first) land. */
const flush = () => new Promise((r) => setTimeout(r, 0));

/** The engine's answer (`asset_ref_for_path`) for each target these tests drop, from a page in `posts/`. */
const EMBEDS: Record<string, string> = {
  'posts/img-7.png': '![](img-7.png)',
  'posts/img-9.png': '![](img-9.png)',
  'posts/file-1.md': '![[file-1]]',
  'posts/file-2.md': '![[file-2]]',
  'posts/fallback.png': '![](fallback.png)',
  'posts/a.png': '![](a.png)',
  'posts/b.jpg': '![](b.jpg)',
  'tools/webapp/': '![[/tools/webapp/]]',
  'webapp/': '![[/webapp/]]',
};
const refFor: RefFor = async (t) => (t in EMBEDS ? pickedRef(t, EMBEDS[t]) : null);

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function makeView(doc: string, resolveEntries: (ids: number[]) => string[] = () => []): EditorView {
  const container = document.createElement('div');
  document.body.appendChild(container);
  return new EditorView({
    state: EditorState.create({
      doc,
      extensions: [dropExtension({ resolveEntries, refFor })],
    }),
    parent: container,
  });
}

function makeDropEvent(dt: DataTransfer, x = 4, y = 4): Event {
  const ev = new Event('drop', { bubbles: true, cancelable: true });
  Object.defineProperty(ev, 'dataTransfer', { value: dt });
  Object.defineProperty(ev, 'clientX', { value: x });
  Object.defineProperty(ev, 'clientY', { value: y });
  return ev;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe('cm-drop — internal tree→editor drop', () => {
  test('dropping x-moss-entries inserts ![](path) image embeds at posAtCoords', async () => {
    const resolve = vi.fn((ids: number[]) => ids.map(i => `posts/img-${i}.png`));
    const view = makeView('abc', resolve);

    // Mock posAtCoords to return position 1
    vi.spyOn(view, 'posAtCoords').mockReturnValue(1);

    const dt = new DataTransfer();
    dt.setData('application/x-moss-entries', JSON.stringify({ entryIds: [7, 9] }));
    const ev = makeDropEvent(dt);

    view.contentDOM.dispatchEvent(ev);
    await flush();

    const doc = view.state.doc.toString();
    expect(doc).toContain('![](img-7.png)');
    expect(doc).toContain('![](img-9.png)');
    expect(resolve).toHaveBeenCalledWith([7, 9]);

    view.destroy();
  });

  test('dropping x-moss-entries inserts multiple page embeds on separate lines', async () => {
    const resolve = vi.fn((ids: number[]) => ids.map(i => `posts/file-${i}.md`));
    const view = makeView('hello\n', resolve);

    vi.spyOn(view, 'posAtCoords').mockReturnValue(0);

    const dt = new DataTransfer();
    dt.setData('application/x-moss-entries', JSON.stringify({ entryIds: [1, 2] }));
    const ev = makeDropEvent(dt);

    view.contentDOM.dispatchEvent(ev);
    await flush();

    const doc = view.state.doc.toString();
    // Both embeds on separate lines (each ends with \n)
    expect(doc).toContain('![[file-1]]\n![[file-2]]');

    view.destroy();
  });

  test('a Files-typed drop returns false and does not insert', () => {
    const resolve = vi.fn(() => ['should-not-appear.png']);
    const view = makeView('original doc', resolve);

    vi.spyOn(view, 'posAtCoords').mockReturnValue(0);

    const dt = new DataTransfer();
    // Add 'Files' type to simulate an OS file drop.
    // Cast through unknown because DOM lib types DataTransfer.types as readonly string[],
    // but our DataTransferPolyfill defines it as mutable string[].
    (dt as unknown as { types: string[] }).types.push('Files');

    const ev = makeDropEvent(dt);
    view.contentDOM.dispatchEvent(ev);

    // Document must be unchanged
    expect(view.state.doc.toString()).toBe('original doc');
    // resolveEntries should never have been called
    expect(resolve).not.toHaveBeenCalled();

    view.destroy();
  });

  test('unknown drop type (plain text drag) is ignored', () => {
    const resolve = vi.fn(() => ['nope.png']);
    const view = makeView('unchanged', resolve);

    const dt = new DataTransfer();
    dt.setData('text/plain', 'some text drag');
    const ev = makeDropEvent(dt);

    view.contentDOM.dispatchEvent(ev);

    expect(view.state.doc.toString()).toBe('unchanged');
    expect(resolve).not.toHaveBeenCalled();

    view.destroy();
  });

  test('drop with unresolvable entry IDs does not insert', () => {
    // resolveEntries returns empty array (no known entry)
    const resolve = vi.fn(() => []);
    const view = makeView('doc unchanged', resolve);

    vi.spyOn(view, 'posAtCoords').mockReturnValue(0);

    const dt = new DataTransfer();
    dt.setData('application/x-moss-entries', JSON.stringify({ entryIds: [999] }));
    const ev = makeDropEvent(dt);

    view.contentDOM.dispatchEvent(ev);

    expect(view.state.doc.toString()).toBe('doc unchanged');

    view.destroy();
  });

  test('posAtCoords null falls back to document end', async () => {
    const resolve = vi.fn(() => ['posts/fallback.png']);
    const view = makeView('abc', resolve);

    vi.spyOn(view, 'posAtCoords').mockReturnValue(null);

    const dt = new DataTransfer();
    dt.setData('application/x-moss-entries', JSON.stringify({ entryIds: [42] }));
    const ev = makeDropEvent(dt);

    view.contentDOM.dispatchEvent(ev);
    await flush();

    const doc = view.state.doc.toString();
    // Should insert at end (after 'abc')
    expect(doc).toBe('abc![](fallback.png)\n');

    view.destroy();
  });

  test('dropping a folder entry inserts ![[/tools/webapp/]]', async () => {
    // resolveEntries returns a trailing-slash name for a directory entry
    const resolve = vi.fn((_ids: number[]) => ['tools/webapp/']);
    const view = makeView('', resolve);

    vi.spyOn(view, 'posAtCoords').mockReturnValue(0);

    const dt = new DataTransfer();
    dt.setData('application/x-moss-entries', JSON.stringify({ entryIds: [3] }));
    const ev = makeDropEvent(dt);

    view.contentDOM.dispatchEvent(ev);
    await flush();

    const doc = view.state.doc.toString();
    expect(doc).toContain('![[/tools/webapp/]]');

    view.destroy();
  });
});

// ---------------------------------------------------------------------------
// insertEntryEmbedsAtCoords — the shared insert used by BOTH the DOM drop
// handler above (safety net) and editor-main.ts's Tauri onDragDropEvent
// routing (the production path for internal tree→editor drops).
// ---------------------------------------------------------------------------

describe('insertEntryEmbedsAtCoords — shared insert helper', () => {
  test('block-snaps the drop position and inserts joined embed lines with trailing newline', async () => {
    const view = makeView('abc');
    // Raw pos 1 is mid-word on the only line; snapToBlockBoundary snaps to
    // the line start (jsdom has no layout, so coordsAtPos yields no
    // bottom-half override) → insert lands at 0, on its own lines.
    vi.spyOn(view, 'posAtCoords').mockReturnValue(1);

    const inserted = await insertEntryEmbedsAtCoords(view, ['posts/a.png', 'posts/b.jpg'], refFor, 4, 4);

    expect(inserted).toBe(true);
    expect(view.state.doc.toString()).toBe('![](a.png)\n![](b.jpg)\nabc');

    view.destroy();
  });

  test('posAtCoords null falls back to document end', async () => {
    const view = makeView('abc');
    vi.spyOn(view, 'posAtCoords').mockReturnValue(null);

    const inserted = await insertEntryEmbedsAtCoords(view, ['posts/fallback.png'], refFor, -100, -100);

    expect(inserted).toBe(true);
    expect(view.state.doc.toString()).toBe('abc![](fallback.png)\n');

    view.destroy();
  });

  test('a read-only editor takes no embed and says so', async () => {
    const view = makeView('unchanged');
    view.dispatch({ effects: StateEffect.appendConfig.of(EditorState.readOnly.of(true)) });
    vi.spyOn(view, 'posAtCoords').mockReturnValue(0);

    expect(await insertEntryEmbedsAtCoords(view, ['posts/a.png'], refFor, 4, 4)).toBe(false);
    expect(view.state.doc.toString()).toBe('unchanged');

    view.destroy();
  });

  test('empty and falsy-only name lists insert nothing and return false', async () => {
    const view = makeView('unchanged');
    vi.spyOn(view, 'posAtCoords').mockReturnValue(0);

    expect(await insertEntryEmbedsAtCoords(view, [], refFor, 4, 4)).toBe(false);
    expect(await insertEntryEmbedsAtCoords(view, ['', ''], refFor, 4, 4)).toBe(false);
    expect(view.state.doc.toString()).toBe('unchanged');

    view.destroy();
  });

  test('folder destinations keep the trailing slash', async () => {
    const view = makeView('');
    vi.spyOn(view, 'posAtCoords').mockReturnValue(0);

    await insertEntryEmbedsAtCoords(view, ['webapp/'], refFor, 4, 4);

    expect(view.state.doc.toString()).toBe('![[/webapp/]]\n');

    view.destroy();
  });
});

// ---------------------------------------------------------------------------
// embedFor — the inserted text is the engine's embed (its kind decides the
// form: reference_parity.rs and completions_tests.rs check it).
// ---------------------------------------------------------------------------

describe('embedFor', () => {
  test.each([
    ['a picture', 'posts/photo.jpg', '![](photo.jpg)'],
    ['a page whose name another page shares', 'notes/intro.md', '![[notes/intro]]'],
    ['a table', 'data/table.csv', '![[table.csv]]'],
    ['a folder', 'tools/webapp/', '![[/tools/webapp/]]'],
  ])('%s takes the engine\'s embed', async (_label, target, embed) => {
    expect(await embedFor(target, async () => pickedRef('unused', embed))).toBe(embed);
  });

  test('a destination the backend refuses falls back to the wiki form', async () => {
    expect(await embedFor('posts/photo.jpg', async () => null)).toBe('![[photo.jpg]]');
    expect(await embedFor('notes/a.md', async () => null)).toBe('![[a.md]]');
    expect(await embedFor('tools/webapp/', async () => null)).toBe('![[webapp/]]');
  });
});
