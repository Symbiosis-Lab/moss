import path from 'node:path';

export const MAX_DOCUMENT_BYTES = 8 * 1024 * 1024;
export const MAX_CHANGES_PER_EDIT = 10_000;

export interface Position { line: number; character: number }
export interface SourceChange { from: Position; to: Position; text: string }
export interface EditMessage {
  type: 'edit';
  version: number;
  editId: string;
  changes: SourceChange[];
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value);
}

export function isPosition(value: unknown): value is Position {
  return isRecord(value)
    && Number.isInteger(value.line) && (value.line as number) >= 0
    && Number.isInteger(value.character) && (value.character as number) >= 0;
}

export function parseEditMessage(value: unknown): EditMessage | undefined {
  if (!isRecord(value) || value.type !== 'edit' || !Number.isSafeInteger(value.version)
    || !Number.isInteger(value.version) || (value.version as number) < 0
    || typeof value.editId !== 'string' || value.editId.length < 1 || value.editId.length > 128
    || !Array.isArray(value.changes) || value.changes.length > MAX_CHANGES_PER_EDIT) return;
  const changes: SourceChange[] = [];
  let bytes = 0;
  for (const change of value.changes) {
    if (!isRecord(change) || !isPosition(change.from) || !isPosition(change.to) || typeof change.text !== 'string') return;
    bytes += Buffer.byteLength(change.text, 'utf8');
    if (bytes > MAX_DOCUMENT_BYTES) return;
    changes.push({ from: change.from, to: change.to, text: change.text });
  }
  return { type: 'edit', version: value.version as number, editId: value.editId, changes };
}

export function normalizeForDocument(text: string, eol: '\n' | '\r\n'): string {
  return text.replace(/\r\n?/g, '\n').replace(/\n/g, eol);
}

export function withinDirectory(parent: string, candidate: string): boolean {
  const relative = path.relative(parent, candidate);
  return relative === '' || (!relative.startsWith(`..${path.sep}`) && relative !== '..' && !path.isAbsolute(relative));
}
