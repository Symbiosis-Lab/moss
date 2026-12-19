// list-pane.ts — a list open over the page it was reached from. The page stays mounted
// underneath; the list has its own document, history and save.

import { redo, undo } from '@codemirror/commands';
import type { EditorView } from '@codemirror/view';
import type { ParsedFrontmatter } from '@symbiosis-lab/moss-ui';
import type { Deleted, SaveResult } from '../../../engine.generated';
import { CmEditor } from '../../editor/cm-editor';
import { DeleteConfirmModal } from '../../editor/delete-confirm-modal';
import { baseFrom, isClean, mergeExternal, type DocumentBase } from '../../editor/external-merge';
import { toAbsolute } from '../../editor/path-domain';
import { t } from '../../i18n/index';
import { openCtxMenu } from '../../shared/ui/ctx-menu';
import { showToast } from '../../shared/ui/toast/toast-manager';
import { selectWholeDocument } from '../../editor/cm/select-all';
import { csvOpenFailure } from '../csv-view';
import { attachListOf, pagesOf, type AttachListOptions, type Reply } from './attach';
import { pageLinks } from './list-file';
import { listKey, listPath } from './list-path';

const SAVE_DELAY_MS = 800;
/** A writer that keeps rewriting the file must not spin the save. */
const MAX_RETRIES = 3;
/** Rows named in a notice before the rest is a count. */
const MAX_ROWS_NAMED = 5;

/** The first address of each row: one after it is in a note, and lets nobody in. */
const addressesOf = (text: string): string[] =>
  text.split(/\r?\n/).flatMap((row) => /[^\s,;"<>]+@[^\s,;"<>]+/.exec(row)?.[0].toLowerCase() ?? []);

export interface ListPaneOptions {
  /** Holds the open page; the pane covers it. */
  host: HTMLElement;
  name: string;
  pageTitle: string;
  projectRoot: string;
  engine: AttachListOptions['engine'] & {
    parseFrontmatter(path: string): Promise<Reply<ParsedFrontmatter>>;
    saveEditorContent(path: string, frontmatter: Record<string, never>, body: string, hash: string, keep: boolean, order: string[]): Promise<Reply<SaveResult>>;
    createList(name: string): Promise<Reply<null>>;
    deleteList(name: string): Promise<Reply<Deleted>>;
  };
  /** Write the open page, whose access may have changed; false when it could not be. */
  savePage(): Promise<boolean>;
  openPage(path: string): void;
  onBack(): void;
  /** The list is in the Trash: close the pane without a save. */
  onDeleted(): void;
  /** The page the list was asked for from is no longer the one open. */
  stale(): boolean;
}

export interface ListPane {
  readonly el: HTMLElement;
  view(): EditorView;
  /** Edit ▸ Select All, answered when the list's own table or text has the keyboard. */
  selectAll(): boolean;
  /** False when text is left that could not be written. */
  save(): Promise<boolean>;
  /** Save to go elsewhere: a cell still being typed in counts. */
  leave(): Promise<boolean>;
  /** One step of the list's own history; false when the focused field has its own. */
  history(direction: 'undo' | 'redo'): boolean;
  /** Take the pane down. What is unsaved is dropped, so `leave` first. */
  close(): void;
}

/** Null when the list could not be read (a toast says why) or the page was left meanwhile. */
export async function openListPane(o: ListPaneOptions): Promise<ListPane | null> {
  const path = listPath(o.name);
  const file = toAbsolute(path, o.projectRoot);
  const read = await o.engine.parseFrontmatter(file);
  if (o.stale()) return null;
  if (read.status !== 'ok') {
    const error = String(read.error);
    showToast({ what: csvOpenFailure(path, error) ?? t('editor.open_failed', { file: o.name, error }), severity: 'Blocking' });
    return null;
  }
  if (read.data.still_arriving) {
    showToast({ what: t('dnd.import_still_downloading_one', { name: o.name }), severity: 'Blocking' });
    return null;
  }

  const covered = [...o.host.children].filter((c): c is HTMLElement => c instanceof HTMLElement && !c.inert);
  const el = document.createElement('section');
  el.className = 'moss-list-pane';
  el.setAttribute('aria-label', o.name);
  const body = document.createElement('div');
  body.className = 'moss-editor-cm';
  el.append(header(o, (more) => void askDelete(more)), body);
  o.host.appendChild(el);
  covered.forEach((c) => { c.inert = true; });

  let base: DocumentBase = baseFrom(read.data);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let saving: Promise<boolean> | null = null;
  /** A save would find the file gone and make the list again. */
  let deleting = false;
  /** Rows another program added that a merge left out. */
  let setAside: string[] = [];
  /** Addresses another program removed that a merge kept. */
  let putBack: string[] = [];
  const editor = new CmEditor({
    content: read.data.body,
    container: body,
    getFromFile: () => path,
    onChange: () => { clearTimeout(timer); timer = setTimeout(() => void save(), SAVE_DELAY_MS); },
  });
  attachListOf({ editor, filePath: path, projectRoot: o.projectRoot, engine: o.engine, openPage: o.openPage });
  editor.csv?.focus();

  function save(): Promise<boolean> {
    clearTimeout(timer);
    if (deleting) return Promise.resolve(true);
    saving ??= write().catch(notSaved).finally(() => { saving = null; });
    return saving;
  }

  function notSaved(cause: unknown): false {
    console.warn('[list-pane] not saved:', cause);
    showToast({ what: t('lists.not_saved', { name: o.name }), severity: 'Blocking' }, { id: 'list-not-saved' });
    return false;
  }

  /** Versions cannot be opened for a list, so each notice carries the rows. */
  function announceMerge(): void {
    const held = new Set(addressesOf(base.body));
    nameRows('lists.rows_set_aside', setAside.splice(0));
    nameRows('lists.rows_put_back', putBack.splice(0).filter((address) => held.has(address)));
  }

  function nameRows(message: 'lists.rows_set_aside' | 'lists.rows_put_back', rows: string[]): void {
    if (rows.length === 0) return;
    const named = rows.slice(0, MAX_ROWS_NAMED).join('; ');
    const more = rows.length > MAX_ROWS_NAMED ? ` ${t('tree.delete_ref_more', { n: rows.length - MAX_ROWS_NAMED })}` : '';
    showToast({ what: t(message, { name: o.name, rows: named + more }), severity: 'NeedsAction' }, { persistent: true });
  }

  /**
   * Runs until the file holds the text on screen, so a change made during a write is in the next.
   * Throws when it cannot be written; false when a notice has already said so.
   */
  async function write(): Promise<boolean> {
    for (let retries = 0; retries <= MAX_RETRIES;) {
      const text = editor.getContent();
      if (text === base.body) return true;
      const reply = await o.engine.saveEditorContent(file, {}, text, base.hash, base.keep === true, base.order);
      if (reply.status !== 'ok') throw reply.error;
      const result = reply.data;
      if (result.status === 'saved') {
        base = { hash: result.hash, body: text, frontmatter: {}, order: base.order };
        if (result.displaced) announceMerge();
      } else if (result.status === 'conflict') {
        retries++;
        merge(baseFrom(result.disk));
      } else if (result.status === 'gone') {
        retries++;
        const again = await o.engine.createList(o.name);
        if (again.status !== 'ok') throw again.error;
        const made = await o.engine.parseFrontmatter(file);
        if (made.status !== 'ok') throw made.error;
        base = baseFrom(made.data);
      } else {
        showToast({ what: t('editor.changed_outside_unsaved', { name: o.name }), severity: 'NeedsAction' });
        return false;
      }
    }
    throw new Error('the file kept changing');
  }

  function merge(disk: DocumentBase): void {
    const merged = mergeExternal(base, disk, { body: editor.getContent(), frontmatter: {} });
    editor.applyExternal(merged.changes);
    const held = new Set(`${base.body}\n${editor.getContent()}`.split(/\r?\n/));
    setAside.push(...disk.body.split(/\r?\n/).filter((row) => row.trim() !== '' && !held.has(row)));
    const before = new Set(addressesOf(base.body));
    const onDisk = new Set(addressesOf(disk.body));
    putBack.push(...addressesOf(editor.getContent()).filter((address) => before.has(address) && !onDisk.has(address)));
    if (base.keep || !isClean(merged)) disk.keep = true;
    base = disk;
  }

  function leave(): Promise<boolean> {
    const active = document.activeElement;
    if (active instanceof HTMLElement && body.contains(active)) active.blur();
    return save();
  }

  async function askDelete(more: HTMLElement): Promise<void> {
    const [listSaved, pageSaved] = await Promise.all([leave(), o.savePage()]);
    if (!el.isConnected || !listSaved) return;
    if (!pageSaved) {
      showToast({ what: t('lists.delete_unsaved', { name: o.name }), severity: 'Blocking' });
      return;
    }
    const pages = await pagesOf(o.engine, listKey(o.name));
    if (!el.isConnected) return;
    more.focus();
    if (pages.length > 0) return refuseDelete(pages);
    await new DeleteConfirmModal({ question: { title: t('lists.delete_title', { name: o.name }) }, onTrash: remove }).run();
  }

  async function remove(): Promise<void> {
    deleting = true;
    await saving;
    const reply = await o.engine.deleteList(o.name).catch((error: unknown) => ({ status: 'error' as const, error }));
    if (reply.status === 'ok' && reply.data.deleted) {
      if (el.isConnected) o.onDeleted();
      return;
    }
    deleting = false;
    if (el.isConnected) void save();
    if (reply.status === 'ok') refuseDelete(reply.data.pages);
    else showToast({ what: String(reply.error), severity: 'Blocking' });
  }

  function refuseDelete(pages: string[]): void {
    const detail = document.createDocumentFragment();
    const links = pageLinks(pages, (page) => { modal.close(); o.openPage(page); });
    detail.append(t(pages.length === 1 ? 'lists.in_use_body_one' : 'lists.in_use_body'), ' ', links);
    const modal = new DeleteConfirmModal({ question: { title: t('lists.in_use', { name: o.name }), detail } });
    void modal.run();
  }

  return {
    el,
    view: () => editor.getView(),
    selectAll: () => selectWholeDocument(editor),
    save,
    leave,
    history: (direction) => {
      const active = document.activeElement;
      if (el.contains(active) && active?.matches('input, textarea')) return false;
      (direction === 'undo' ? undo : redo)(editor.getView());
      return true;
    },
    close: () => {
      clearTimeout(timer);
      editor.destroy();
      el.remove();
      covered.forEach((c) => { c.inert = false; });
    },
  };
}

function header(o: ListPaneOptions, onDelete: (more: HTMLElement) => void): HTMLElement {
  const head = document.createElement('header');
  head.className = 'moss-list-head';
  const back = document.createElement('button');
  back.type = 'button';
  back.className = 'moss-list-back';
  back.setAttribute('aria-label', t('ctx.back_to', { label: o.pageTitle }));
  const arrow = document.createElement('span');
  arrow.setAttribute('aria-hidden', 'true');
  arrow.textContent = '‹ ';
  back.append(arrow, o.pageTitle);
  back.addEventListener('click', o.onBack);
  const title = document.createElement('h2');
  title.textContent = o.name;
  const more = document.createElement('button');
  more.type = 'button';
  more.className = 'moss-list-more';
  more.textContent = '⋯';
  more.setAttribute('aria-label', t('lists.more'));
  more.setAttribute('aria-haspopup', 'menu');
  more.addEventListener('click', (e) => {
    openCtxMenu({
      entries: [{ id: 'delete-list', label: t('lists.delete_list'), danger: true, action: () => onDelete(more) }],
      position: { kind: 'below', anchor: more, align: 'right' },
      outsideAnchor: more,
      ariaLabel: t('lists.more'),
      focusFirst: e.detail === 0,
      logSurface: 'list',
      logTarget: `list:${o.name}`,
    });
  });
  const row = document.createElement('div');
  row.className = 'moss-list-title';
  row.append(title, more);
  head.append(back, row);
  return head;
}
