/**
 * editor-position.ts — a place in a file the editor should put its caret, and
 * the events that take it there once the editor has loaded that file.
 */

import { host } from "../../host";
import { normalizePath } from '../path-domain';
import type { OpenFileInEditorEvent } from '../../context/event-bus';

/** What a preview menu row does to the picture reference at its line: replace it, put the keyboard on its focus point, select its description, show its file in the tree. */
export type PictureAct = 'replace' | 'focus' | 'description' | 'reveal';
/** An act on the `picture`th picture reference on a line, counted from 0. */
export interface PictureActRequest { act: PictureAct; picture: number }

export interface ParagraphSpan {
  block: string; text: string; offset: number; endLine: number;
  /** The page has one paragraph with these words, outside a list and a quote: only that is looked for when its line is out of date. */
  findable: boolean;
}

export type EditorPosition =
  | { kind: 'line'; line: number; span?: ParagraphSpan; act?: PictureActRequest; focus?: false }
  | { kind: 'field'; field: string; focus?: false }
  | { kind: 'rule'; selector: string; token?: string }
  | { kind: 'tree'; path: string }
  | { kind: 'preflight'; open: OpenFileInEditorEvent };

/** The position a preview source target maps to, or null for a bare page. */
export function sourceTargetPosition(target: { kind: string; span?: ParagraphSpan; line?: number; startLine?: number; field?: string; selector?: string; token?: string; reveal?: string; act?: PictureActRequest; focus?: false }): EditorPosition | null {
  const line = target.kind === 'body-line' ? target.line : target.kind === 'body-range' ? target.startLine : undefined;
  const keep = target.focus === false ? { focus: false as const } : {};
  if (typeof line === 'number') return { kind: 'line', line, ...(target.span && { span: target.span }), ...(target.act ? { act: target.act } : {}), ...keep };
  if (target.kind === 'frontmatter' && typeof target.field === 'string') return { kind: 'field', field: target.field, ...keep };
  if (target.kind === 'style' && target.selector) return { kind: 'rule', selector: target.selector, ...(target.token ? { token: target.token } : {}) };
  if (target.kind === 'tree' && target.reveal) return { kind: 'tree', path: target.reveal };
  return null;
}

export const EDITOR_GOTO_LINE = 'editor:goto-line';
/** After the caret is on the line: `{ line } & PictureActRequest`. */
export const EDITOR_PICTURE_ACT = 'editor:picture-act';
export const EDITOR_OPEN_FIELD = 'editor:open-field';
export const EDITOR_REVEAL_FIELD = 'editor:reveal-field';
export const EDITOR_GOTO_RULE = 'editor:goto-rule';
export const EDITOR_REVEAL_IN_TREE = 'editor:reveal-in-tree';
export const EDITOR_OPEN_PUBLISH_PREFLIGHT = 'editor:open-publish-preflight';

export function deliverEditorPosition(at: EditorPosition): void {
  if (at.kind === 'line') {
    host.bus.emit(EDITOR_GOTO_LINE, { line: at.line, ...(at.focus === false && { focus: false }), ...(at.span && { span: at.span }) });
    if (at.act) host.bus.emit(EDITOR_PICTURE_ACT, { line: at.line, ...at.act });
  }
  // Opening a field's editor takes the keyboard, so a position that keeps it only points at the field.
  else if (at.kind === 'field' && at.focus === false) host.bus.emit(EDITOR_REVEAL_FIELD, { field: at.field });
  else if (at.kind === 'field') host.bus.emit(EDITOR_OPEN_FIELD, { field: at.field });
  else if (at.kind === 'rule') host.bus.emit(EDITOR_GOTO_RULE, at.token ? { selector: at.selector, token: at.token } : { selector: at.selector });
  else if (at.kind === 'tree') host.bus.emit(EDITOR_REVEAL_IN_TREE, { path: at.path });
  else host.bus.emit(EDITOR_OPEN_PUBLISH_PREFLIGHT, at.open);
}

/**
 * One position waiting for the editor to report its file loaded
 * (`editor:file-ready`). Good for the next load only: any ready clears it.
 * `path` null means whichever file loads.
 */
export class EditorHandshake {
  private pending: { path: string | null; at: EditorPosition } | null = null;

  /** `normalize` maps either side to the same project-relative form. */
  constructor(private readonly normalize: (path: string) => string) {}

  expect(path: string | null, at: EditorPosition | null): void {
    this.pending = at ? { path, at } : null;
  }

  ready(path: string): void {
    const pending = this.pending;
    if (!pending) return;
    this.pending = null;
    if (pending.path !== null && normalizePath(this.normalize(pending.path)) !== normalizePath(this.normalize(path))) return;
    deliverEditorPosition(pending.at);
  }
}
