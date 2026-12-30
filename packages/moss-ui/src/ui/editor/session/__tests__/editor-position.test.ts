import { describe, it, expect, vi, beforeEach } from 'vitest';

import { host } from "../../../host";
import { sourceTargetPosition, deliverEditorPosition, EditorHandshake } from '../editor-position';

const emit = vi.fn();
host.bus = { ...host.bus, emit };

describe('sourceTargetPosition', () => {
  it('addresses the navigation checkbox on the opened page', () => {
    expect(sourceTargetPosition({ kind: 'frontmatter', field: 'nav' })).toEqual({ kind: 'field', field: 'nav' });
  });

  it('maps a style target to its rule, with the token the line is found by', () => {
    expect(sourceTargetPosition({ kind: 'style', selector: 'h1', token: '--moss-color-text' }))
      .toStrictEqual({ kind: 'rule', selector: 'h1', token: '--moss-color-text' });
    expect(sourceTargetPosition({ kind: 'style', selector: 'h1' })).toStrictEqual({ kind: 'rule', selector: 'h1' });
  });

  it('maps a tree target to the page row to reveal', () => {
    expect(sourceTargetPosition({ kind: 'tree', reveal: 'About.md' })).toStrictEqual({ kind: 'tree', path: 'About.md' });
  });

  it('maps any other frontmatter target to a field position', () => {
    expect(sourceTargetPosition({ kind: 'frontmatter', field: 'title' }))
      .toStrictEqual({ kind: 'field', field: 'title' });
  });
});

describe('deliverEditorPosition', () => {
  beforeEach(() => emit.mockClear());

  it('emits editor:reveal-in-tree carrying the path', () => {
    deliverEditorPosition({ kind: 'tree', path: 'About.md' });
    expect(emit).toHaveBeenCalledWith('editor:reveal-in-tree', { path: 'About.md' });
  });

  it('emits editor:goto-rule carrying the token the line is found by', () => {
    deliverEditorPosition({ kind: 'rule', selector: 'h1', token: '--moss-color-text' });
    expect(emit).toHaveBeenCalledWith('editor:goto-rule', { selector: 'h1', token: '--moss-color-text' });
  });

  it('emits editor:goto-rule carrying the selector', () => {
    deliverEditorPosition({ kind: 'rule', selector: '.moss-hero h1' });
    expect(emit).toHaveBeenCalledWith('editor:goto-rule', { selector: '.moss-hero h1' });
  });

  it('keeps the paragraph selection through a deferred file open', () => {
    const span = { block: 'red red', offset: 4, text: 'red', endLine: 6, findable: true };
    const handshake = new EditorHandshake(path => path);
    handshake.expect('about.md', sourceTargetPosition({ kind: 'body-line', line: 6, span }));
    handshake.ready('about.md');
    expect(emit).toHaveBeenCalledWith('editor:goto-line', { line: 6, span });
  });

  it('carries a pick that leaves the keyboard where it is from the target to goto-line', () => {
    const at = sourceTargetPosition({ kind: 'body-line', line: 6, focus: false })!;
    deliverEditorPosition(at);
    expect(emit).toHaveBeenCalledWith('editor:goto-line', { line: 6, focus: false });
  });

  it('reveals a field for a pick that leaves the keyboard where it is, rather than opening its editor', () => {
    deliverEditorPosition(sourceTargetPosition({ kind: 'frontmatter', field: 'date', focus: false })!);
    expect(emit.mock.calls).toStrictEqual([['editor:reveal-field', { field: 'date' }]]);
  });
});

describe('EditorHandshake', () => {
  beforeEach(() => emit.mockClear());

  it('delivers when the editor reports the awaited file under another Unicode spelling', () => {
    const handshake = new EditorHandshake((path) => path);
    handshake.expect('B\u00fcndnis.md', { kind: 'line', line: 4 });
    handshake.ready('Bu\u0308ndnis.md');
    expect(emit).toHaveBeenCalledWith('editor:goto-line', { line: 4 });
  });
});
