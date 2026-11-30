import { describe, it, expect, vi, beforeEach } from 'vitest';

import { host } from "../../../host";
import { sourceTargetPosition, deliverEditorPosition, EditorHandshake } from '../editor-position';

const emit = vi.fn();
host.bus = { ...host.bus, emit };

describe('sourceTargetPosition', () => {
  it('maps a nav frontmatter target to a seeded field position', () => {
    expect(sourceTargetPosition({ kind: 'frontmatter', field: 'nav' }))
      .toStrictEqual({ kind: 'field', field: 'nav', seed: true });
  });

  it('maps any other frontmatter target to an unseeded field position', () => {
    expect(sourceTargetPosition({ kind: 'frontmatter', field: 'title' }))
      .toStrictEqual({ kind: 'field', field: 'title' });
  });
});

describe('deliverEditorPosition', () => {
  beforeEach(() => emit.mockClear());

  it('emits editor:open-field carrying the seed', () => {
    deliverEditorPosition({ kind: 'field', field: 'nav', seed: true });
    expect(emit).toHaveBeenCalledWith('editor:open-field', { field: 'nav', seed: true });
  });

  it('emits editor:goto-rule carrying the selector', () => {
    deliverEditorPosition({ kind: 'rule', selector: '.moss-hero h1' });
    expect(emit).toHaveBeenCalledWith('editor:goto-rule', { selector: '.moss-hero h1' });
  });

  it('carries a pick that leaves the keyboard where it is from the target to goto-line', () => {
    const at = sourceTargetPosition({ kind: 'body-line', line: 6, focus: false })!;
    deliverEditorPosition(at);
    expect(emit).toHaveBeenCalledWith('editor:goto-line', { line: 6, focus: false });
  });

  it('reveals a field for a pick that leaves the keyboard where it is, rather than opening its editor', () => {
    deliverEditorPosition(sourceTargetPosition({ kind: 'frontmatter', field: 'nav', focus: false })!);
    expect(emit.mock.calls).toStrictEqual([['editor:reveal-field', { field: 'nav' }]]);
  });

  it('omits the seed key when the position has none', () => {
    deliverEditorPosition({ kind: 'field', field: 'title' });
    expect(emit.mock.calls[0][1]).toStrictEqual({ field: 'title' });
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
