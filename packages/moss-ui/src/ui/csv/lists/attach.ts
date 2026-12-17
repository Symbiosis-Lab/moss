// attach.ts — gives the CSV view of a file in the lists folder its list band and marks.

import type { ListsRead, Report } from '../../../engine.generated';
import type { CsvEditor } from '../csv-view';
import { StateEffect } from '@codemirror/state';
import { type EditorView, ViewPlugin } from '@codemirror/view';
import { attachListFile } from './list-file';
import { listKeyOfPath } from './list-path';

export type Reply<T> = { status: 'ok'; data: T } | { status: 'error'; error: unknown };

/** Source paths of the pages the list is for; none when the lists could not be read. */
export async function pagesOf(engine: Pick<AttachListOptions['engine'], 'readLists'>, key: string): Promise<string[]> {
  const r = await engine.readLists();
  return r.status === 'ok' ? r.data.lists.find((l) => l.key === key)?.pages ?? [] : [];
}

export interface AttachListOptions {
  editor: { csv: CsvEditor | null; getView(): EditorView } | null;
  /** Absolute, or relative to the site. */
  filePath: string;
  projectRoot: string | null;
  engine: { checkList(text: string): Promise<Reply<Report>>; readLists(): Promise<Reply<ListsRead>> };
  openPage(path: string): void;
}

/** A list's file gets its band and marks, kept current as the text changes; any other file keeps the generic band. */
export function attachListOf(o: AttachListOptions): void {
  const root = o.projectRoot ?? '';
  const rel = root && o.filePath.startsWith(root) ? o.filePath.slice(root.length).replace(/^\/+/, '') : o.filePath;
  const key = listKeyOfPath(rel);
  if (!o.editor?.csv || key === null) return;
  const view = o.editor.getView();
  const file = attachListFile({
    csv: o.editor.csv,
    key,
    text: () => view.state.doc.toString(),
    insertAt: (at, text) => view.dispatch({ changes: { from: at, insert: text } }),
    api: {
      check: async (text) => { const r = await o.engine.checkList(text); return r.status === 'ok' ? r.data : null; },
      pagesOf: (k) => pagesOf(o.engine, k),
      openPage: o.openPage,
    },
  });
  view.dispatch({ effects: StateEffect.appendConfig.of(ViewPlugin.define(() => ({
    update: (u) => { if (u.docChanged) file.changed(); },
    destroy: file.destroy,
  }))) });
}
